//! Deterministic multiplayer action policy respecting Goad and combo interaction holds.

use std::ops::{BitAnd, BitOr, BitOrAssign};

use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

use crate::archetypes::{DeckArchetype, archetype_profile};
use crate::threat::{SeatBoardSummary, evaluate_multiplayer_threats};

/// High-level action selected by the multiplayer bot AI policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BotActionChoice {
    /// Play a land card during a main phase.
    PlayLand,
    /// Cast a sorcery-speed or proactive spell.
    CastSpell,
    /// Attack the chosen target player.
    AttackTarget,
    /// Assign blockers against incoming aggression.
    DeclareBlockers,
    /// Keep open mana and instant-speed interaction up against a combo threat.
    HoldInteraction,
    /// Pass priority without committing further resources.
    PassPriority,
    /// Open or respond to a political deal/negotiation.
    NegotiatePolitics,
}

/// Compact bitmask describing which high-level actions are currently legal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct LegalActionFlags(u16);

impl LegalActionFlags {
    /// No legal actions flagged.
    pub const NONE: Self = Self(0);
    /// Playing a land is currently legal.
    pub const PLAY_LAND: Self = Self(1 << 0);
    /// Casting a proactive spell is currently legal.
    pub const CAST_SPELL: Self = Self(1 << 1);
    /// Declaring attackers is currently legal.
    pub const ATTACK: Self = Self(1 << 2);
    /// Declaring blockers is currently legal.
    pub const DECLARE_BLOCKERS: Self = Self(1 << 3);
    /// Holding instant-speed interaction is currently available.
    pub const HOLD_INTERACTION: Self = Self(1 << 4);
    /// Passing priority is currently legal.
    pub const PASS_PRIORITY: Self = Self(1 << 5);
    /// Initiating political negotiation is currently legal.
    pub const NEGOTIATE_POLITICS: Self = Self(1 << 6);

    /// Wraps raw bitmask flags.
    #[must_use]
    pub const fn from_bits(bits: u16) -> Self {
        Self(bits)
    }

    /// Returns the raw bitmask value.
    #[must_use]
    pub const fn bits(self) -> u16 {
        self.0
    }

    /// Returns `true` when no flags are set.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Returns `true` when every bit in `flag` is enabled in `self`.
    #[must_use]
    pub const fn contains(self, flag: Self) -> bool {
        (self.0 & flag.0) == flag.0
    }

    /// Returns the union of `self` and `other`.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Sets every bit in `flag` on `self`.
    pub const fn insert(&mut self, flag: Self) {
        self.0 |= flag.0;
    }
}

impl BitOr for LegalActionFlags {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        self.union(rhs)
    }
}

impl BitOrAssign for LegalActionFlags {
    fn bitor_assign(&mut self, rhs: Self) {
        self.insert(rhs);
    }
}

impl BitAnd for LegalActionFlags {
    type Output = Self;

    fn bitand(self, rhs: Self) -> Self::Output {
        Self(self.0 & rhs.0)
    }
}

/// Complete deterministic turn decision produced for one bot seat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BotTurnDecision {
    /// Acting bot seat.
    pub player: PlayerId,
    /// Archetype driving the bot's priorities.
    pub archetype: DeckArchetype,
    /// Selected action category.
    pub choice: BotActionChoice,
    /// Optional target opponent for attacks, holds, or deals.
    pub target_player: Option<PlayerId>,
    /// Threat score of `target_player` (or `0.0` if untargeted).
    pub threat_score: f32,
    /// Human-readable deterministic rationale string.
    pub rationale: String,
}

/// Selects a deterministic multiplayer action for `evaluator`.
///
/// Policy invariants:
/// - Never targets `evaluator`.
/// - Holds instant-speed interaction when [`LegalActionFlags::HOLD_INTERACTION`] is legal
///   and any opponent shows `combo_pieces_in_play >= 2` with `open_mana > 0`.
/// - Respects CR 701.15 Goad restrictions by excluding the goader from attack targets
///   whenever at least one non-goader opponent remains.
/// - Otherwise favors highest-threat attacks, political negotiation for high-bias
///   archetypes, land drops, proactive spells, blocking, or passing priority.
#[must_use]
pub fn choose_multiplayer_action(
    evaluator: PlayerId,
    archetype: DeckArchetype,
    seats: &[SeatBoardSummary],
    legal_flags: LegalActionFlags,
    seed: u64,
) -> BotTurnDecision {
    let profile = archetype_profile(archetype);
    let report = evaluate_multiplayer_threats(evaluator, archetype, seats);
    let top_threat = report.ranked_targets.first();

    let lethal_combo_opponent = report.ranked_targets.iter().find(|entry| {
        seats.iter().any(|seat| {
            seat.player == entry.target && seat.combo_pieces_in_play >= 2 && seat.open_mana > 0
        })
    });

    if legal_flags.contains(LegalActionFlags::HOLD_INTERACTION)
        && let Some(combo_target) = lethal_combo_opponent
    {
        return BotTurnDecision {
            player: evaluator,
            archetype,
            choice: BotActionChoice::HoldInteraction,
            target_player: Some(combo_target.target),
            threat_score: combo_target.score,
            rationale: format!(
                "hold_interaction: lethal combo pieces with open mana on {} (seed_tag={})",
                combo_target.target,
                seed % 997
            ),
        };
    }

    let is_goaded = !report.goad_forced_non_source_targets.is_empty();
    let best_attack_target = if is_goaded {
        report.ranked_targets.iter().find(|entry| {
            report
                .goad_forced_non_source_targets
                .contains(&entry.target)
        })
    } else {
        top_threat
    };

    if is_goaded
        && legal_flags.contains(LegalActionFlags::ATTACK)
        && let Some(target) = best_attack_target
    {
        return BotTurnDecision {
            player: evaluator,
            archetype,
            choice: BotActionChoice::AttackTarget,
            target_player: Some(target.target),
            threat_score: target.score,
            rationale: format!(
                "goad_forced_attack: must attack non-goader {} ({})",
                target.target, target.primary_reason
            ),
        };
    }

    if profile.political_bias >= 0.75
        && legal_flags.contains(LegalActionFlags::NEGOTIATE_POLITICS)
        && let Some(target) = top_threat
    {
        return BotTurnDecision {
            player: evaluator,
            archetype,
            choice: BotActionChoice::NegotiatePolitics,
            target_player: Some(target.target),
            threat_score: target.score,
            rationale: format!(
                "political_negotiation: high bias archetype engages {} (seed_tag={})",
                target.target,
                seed % 997
            ),
        };
    }

    if legal_flags.contains(LegalActionFlags::ATTACK)
        && let Some(target) = best_attack_target
        && (profile.aggression >= 0.55
            || target.score >= 30.0
            || !legal_flags.contains(LegalActionFlags::CAST_SPELL))
    {
        return BotTurnDecision {
            player: evaluator,
            archetype,
            choice: BotActionChoice::AttackTarget,
            target_player: Some(target.target),
            threat_score: target.score,
            rationale: format!(
                "attack_highest_threat: target {} ({})",
                target.target, target.primary_reason
            ),
        };
    }

    if legal_flags.contains(LegalActionFlags::PLAY_LAND) {
        return BotTurnDecision {
            player: evaluator,
            archetype,
            choice: BotActionChoice::PlayLand,
            target_player: None,
            threat_score: 0.0,
            rationale: format!(
                "play_land: advance mana curve toward {:.1}",
                profile.mana_curve_target
            ),
        };
    }

    if legal_flags.contains(LegalActionFlags::CAST_SPELL) {
        let (target_player, threat_score, suffix) = match top_threat {
            Some(entry) => (Some(entry.target), entry.score, entry.target.to_string()),
            None => (None, 0.0, "board".to_owned()),
        };
        return BotTurnDecision {
            player: evaluator,
            archetype,
            choice: BotActionChoice::CastSpell,
            target_player,
            threat_score,
            rationale: format!("cast_spell: proactive play pressuring {suffix}"),
        };
    }

    if legal_flags.contains(LegalActionFlags::DECLARE_BLOCKERS) {
        let (target_player, threat_score) = match top_threat {
            Some(entry) => (Some(entry.target), entry.score),
            None => (None, 0.0),
        };
        return BotTurnDecision {
            player: evaluator,
            archetype,
            choice: BotActionChoice::DeclareBlockers,
            target_player,
            threat_score,
            rationale: "declare_blockers: mitigate incoming combat damage".to_owned(),
        };
    }

    if legal_flags.contains(LegalActionFlags::NEGOTIATE_POLITICS) {
        let (target_player, threat_score) = match top_threat {
            Some(entry) => (Some(entry.target), entry.score),
            None => (None, 0.0),
        };
        return BotTurnDecision {
            player: evaluator,
            archetype,
            choice: BotActionChoice::NegotiatePolitics,
            target_player,
            threat_score,
            rationale: "political_negotiation: seek temporary alliance".to_owned(),
        };
    }

    if legal_flags.contains(LegalActionFlags::HOLD_INTERACTION) {
        let (target_player, threat_score) = match top_threat {
            Some(entry) => (Some(entry.target), entry.score),
            None => (None, 0.0),
        };
        return BotTurnDecision {
            player: evaluator,
            archetype,
            choice: BotActionChoice::HoldInteraction,
            target_player,
            threat_score,
            rationale: "hold_interaction: retain instant-speed defense".to_owned(),
        };
    }

    BotTurnDecision {
        player: evaluator,
        archetype,
        choice: BotActionChoice::PassPriority,
        target_player: None,
        threat_score: 0.0,
        rationale: "pass_priority: no higher-value legal action".to_owned(),
    }
}
