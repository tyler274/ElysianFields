//! Multi-factor integer basis-point Commander threat evaluator.
//!
//! Strictly consumes ONLY the bot's redacted [`RedactedTableSnapshot`] (aliased as
//! [`PlayerTableView`]) plus optional public political tags (`ThreatContext`).
//! Never inspects hidden opponent hands or library order.

use std::collections::BTreeSet;

use ef_commander_live_session::{CardView, PublicSeatView, RedactedTableSnapshot};
use ef_mtg_rules::{
    CardKind, CommanderStatus, KeywordAbility, PlayerId, PlayerStatus, SummoningSickness,
};
use serde::{Deserialize, Serialize};

use crate::personality::BotPersonality;

/// Alias clarifying that smart bots read strictly redacted per-seat table views.
pub type PlayerTableView = RedactedTableSnapshot;

/// Commander damage threshold at which an opposing commander becomes an urgent threat.
pub const URGENT_COMMANDER_DAMAGE_THRESHOLD: u32 = 15;

/// Optional public table-politics metadata that is visible to the entire table.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreatContext {
    /// Current public Monarch holder, if any.
    pub monarch: Option<PlayerId>,
    /// Explicitly designated public Archenemy, if any.
    pub archenemy: Option<PlayerId>,
    /// Seats with whom the viewing bot currently has a non-aggression truce/deal.
    pub truce_partners: BTreeSet<PlayerId>,
}

/// Transparent breakdown of integer basis-point threat contributions for one opponent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreatFactorBreakdown {
    /// Contribution from life total.
    pub life_bps: i64,
    /// Contribution from creature power on battlefield.
    pub board_power_bps: i64,
    /// Contribution from creature toughness and defensive bulk.
    pub board_toughness_bps: i64,
    /// Contribution from evasive/combat keywords on battlefield.
    pub keyword_bps: i64,
    /// Contribution from commander presence (on board or poised in command zone).
    pub commander_presence_bps: i64,
    /// Contribution from cumulative commander combat damage dealt (`>= 15` spikes sharply).
    pub commander_damage_bps: i64,
    /// Contribution from public `hand_count` (never identities).
    pub hand_size_bps: i64,
    /// Contribution from untapped mana sources plus floating pool.
    pub mana_available_bps: i64,
    /// Bonus for holding the Monarch crown.
    pub monarch_bps: i64,
    /// Bonus for being the table Archenemy / runaway leader.
    pub archenemy_bps: i64,
    /// Bonus for being tapped out (`open_mana == 0`), exploited by opportunists.
    pub tapped_out_bonus_bps: i64,
    /// Bonus when an opponent is low enough to threaten elimination.
    pub finish_bonus_bps: i64,
    /// Negative adjustment for an active political truce partner.
    pub deal_discount_bps: i64,
}

/// Scored threat assessment for a single active opponent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatThreatScore {
    /// Opponent player ID.
    pub player: PlayerId,
    /// Total integer basis-point threat score.
    pub total_bps: i64,
    /// Whether this opponent's commander has dealt `>= 15` combat damage to any active player.
    pub urgent_commander_damage: bool,
    /// Highest commander combat damage dealt by any commander owned by this seat.
    pub max_commander_damage_dealt: u32,
    /// Highest commander combat damage dealt directly to the viewing bot.
    pub commander_damage_to_viewer: u32,
    /// Untapped mana sources plus current floating mana pool.
    pub open_mana: u32,
    /// Total creature power controlled by this opponent.
    pub board_power: i32,
    /// Total creature toughness controlled by this opponent.
    pub board_toughness: i32,
    /// Whether this opponent controls their commander on the battlefield.
    pub commander_on_battlefield: bool,
    /// Factor-by-factor basis-point breakdown.
    pub breakdown: ThreatFactorBreakdown,
}

/// Full redacted threat assessment report for one decision point.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableThreatReport {
    /// Bot seat performing the evaluation.
    pub viewer: PlayerId,
    /// Personality whose weights produced the ranking.
    pub personality: BotPersonality,
    /// Active opponents sorted descending by `total_bps` (ties broken by ascending `PlayerId`).
    pub scores: Vec<SeatThreatScore>,
    /// Top-ranked threat opponent, if at least one active opponent remains.
    pub highest_threat: Option<PlayerId>,
    /// Detected or declared table Archenemy seat, if any.
    pub archenemy: Option<PlayerId>,
    /// Opponents whose commander damage dealt has reached `>= 15`.
    pub urgent_commander_threats: Vec<PlayerId>,
}

/// Counts untapped mana sources plus unspent floating mana visible on a public seat view.
#[must_use]
pub fn estimate_open_mana(seat: &PublicSeatView) -> u32 {
    let untapped_sources = u32::try_from(
        seat.battlefield
            .iter()
            .filter(|card| is_untapped_mana_source(card))
            .count(),
    )
    .unwrap_or(u32::MAX);
    seat.mana_pool.total().saturating_add(untapped_sources)
}

/// Returns `true` if a public permanent can currently tap for mana.
#[must_use]
pub fn is_untapped_mana_source(card: &CardView) -> bool {
    if card.tapped || card.mana_production.is_empty() {
        return false;
    }
    if card.kind == CardKind::Creature
        && card.summoning_sickness == SummoningSickness::Sick
        && !card.keywords.contains(&KeywordAbility::Haste)
    {
        return false;
    }
    true
}

/// Evaluates all active opponents strictly from the bot's redacted [`PlayerTableView`].
#[must_use]
pub fn evaluate_table_threats(
    viewer: PlayerId,
    personality: BotPersonality,
    view: &PlayerTableView,
    context: &ThreatContext,
) -> TableThreatReport {
    let profile = personality.profile();

    // Map each commander object_id to its owner using only public zones.
    let active_opponents: Vec<&PublicSeatView> = view
        .seats
        .iter()
        .filter(|seat| seat.player != viewer && seat.status == PlayerStatus::Active)
        .collect();

    let is_one_v_one = active_opponents.len() == 1;

    // First pass: compute raw non-archenemy baseline so we can detect a runaway leader if needed.
    let mut raw_scores: Vec<SeatThreatScore> = Vec::with_capacity(active_opponents.len());
    for opp in &active_opponents {
        let mut board_power = 0i32;
        let mut board_toughness = 0i32;
        let mut keyword_bps = 0i64;
        let mut commander_on_battlefield = false;
        let mut commander_in_zone_ready = false;

        let open_mana = estimate_open_mana(opp);

        for card in &opp.battlefield {
            if card.kind == CardKind::Creature {
                let (p, t) = card.power_toughness.unwrap_or((0, 0));
                board_power = board_power.saturating_add(p.max(0));
                board_toughness = board_toughness.saturating_add(t.max(0));
                keyword_bps = keyword_bps.saturating_add(evasion_threat_bps(card));
            }
            if card.commander_status == CommanderStatus::Commander {
                commander_on_battlefield = true;
            }
        }

        for card in &opp.command_zone {
            if card.commander_status == CommanderStatus::Commander {
                let tax = opp
                    .commander_tax
                    .get(&card.object_id.0.to_string())
                    .copied()
                    .unwrap_or(0);
                let total_mv = card.mana_cost.mana_value().saturating_add(tax);
                if open_mana >= total_mv {
                    commander_in_zone_ready = true;
                }
            }
        }

        // Gather commander combat damage dealt BY this opponent's commander(s).
        let opp_commander_ids = public_commander_ids_for(opp);
        let mut max_cmd_dmg = 0u32;
        let mut cmd_dmg_to_viewer = 0u32;
        for entry in &view.commander_damage_entries {
            if opp_commander_ids.contains(&entry.commander_object_id) {
                max_cmd_dmg = max_cmd_dmg.max(entry.damage);
                if entry.defender == viewer {
                    cmd_dmg_to_viewer = cmd_dmg_to_viewer.max(entry.damage);
                }
            }
        }

        let urgent_commander_damage = max_cmd_dmg >= URGENT_COMMANDER_DAMAGE_THRESHOLD;

        let life_bps = i64::from(opp.life.max(0)).saturating_mul(profile.life_weight_bps);
        let board_power_bps =
            i64::from(board_power.max(0)).saturating_mul(profile.board_power_weight_bps);
        let board_toughness_bps =
            i64::from(board_toughness.max(0)).saturating_mul(profile.board_toughness_weight_bps);
        let commander_presence_bps = if commander_on_battlefield {
            profile.commander_on_board_bps
        } else if commander_in_zone_ready {
            profile.commander_on_board_bps / 3
        } else {
            0
        };

        let mut commander_damage_bps =
            i64::from(max_cmd_dmg).saturating_mul(profile.commander_damage_weight_bps);
        if urgent_commander_damage {
            commander_damage_bps =
                commander_damage_bps.saturating_add(profile.commander_damage_urgent_bps);
            if cmd_dmg_to_viewer >= URGENT_COMMANDER_DAMAGE_THRESHOLD {
                commander_damage_bps = commander_damage_bps.saturating_add(3_000);
            }
        }
        if max_cmd_dmg >= 19 {
            commander_damage_bps = commander_damage_bps.saturating_add(2_500);
        }

        let hand_size_bps = i64::try_from(opp.hand_count)
            .unwrap_or(i64::MAX)
            .saturating_mul(profile.hand_size_weight_bps);
        let mana_available_bps = i64::from(open_mana).saturating_mul(profile.open_mana_weight_bps);
        let monarch_bps = if context.monarch == Some(opp.player) {
            profile.monarch_bps
        } else {
            0
        };
        let tapped_out_bonus_bps = if open_mana == 0 && opp.life > 0 {
            profile.tapped_out_pressure_bps
        } else {
            0
        };
        let finish_bonus_bps = if opp.life > 0 && opp.life <= 10 {
            // Opportunists and aggro seats smell blood in the water.
            (11 - i64::from(opp.life)).saturating_mul(profile.aggression_bps / 40)
        } else {
            0
        };

        // Honor political deals unless 1v1 or opponent is urgently threatening commander lethal.
        let deal_discount_bps = if !is_one_v_one
            && !urgent_commander_damage
            && context.truce_partners.contains(&opp.player)
        {
            -profile.deal_discount_bps
        } else {
            0
        };

        let breakdown = ThreatFactorBreakdown {
            life_bps,
            board_power_bps,
            board_toughness_bps,
            keyword_bps,
            commander_presence_bps,
            commander_damage_bps,
            hand_size_bps,
            mana_available_bps,
            monarch_bps,
            archenemy_bps: 0,
            tapped_out_bonus_bps,
            finish_bonus_bps,
            deal_discount_bps,
        };
        let total_bps = sum_breakdown(&breakdown);

        raw_scores.push(SeatThreatScore {
            player: opp.player,
            total_bps,
            urgent_commander_damage,
            max_commander_damage_dealt: max_cmd_dmg,
            commander_damage_to_viewer: cmd_dmg_to_viewer,
            open_mana,
            board_power,
            board_toughness,
            commander_on_battlefield,
            breakdown,
        });
    }

    // Determine explicit or auto-detected Archenemy (clear leader across opponents).
    let archenemy = context.archenemy.filter(|pid| *pid != viewer).or_else(|| {
        if raw_scores.len() < 2 {
            return None;
        }
        let mut by_raw = raw_scores
            .iter()
            .map(|s| (s.total_bps, s.player))
            .collect::<Vec<_>>();
        by_raw.sort_by_key(|&(score, pid)| (std::cmp::Reverse(score), pid.0));
        let (lead_score, lead_pid) = by_raw[0];
        let second_score = by_raw[1].0;
        if lead_score >= second_score.saturating_add(1_800) {
            Some(lead_pid)
        } else {
            None
        }
    });

    if let Some(arch) = archenemy {
        for score in &mut raw_scores {
            if score.player == arch {
                score.breakdown.archenemy_bps = profile.archenemy_bps;
                score.total_bps = sum_breakdown(&score.breakdown);
            }
        }
    }

    raw_scores.sort_by_key(|s| (std::cmp::Reverse(s.total_bps), s.player.0));

    let highest_threat = raw_scores.first().map(|s| s.player);
    let urgent_commander_threats = raw_scores
        .iter()
        .filter(|s| s.urgent_commander_damage)
        .map(|s| s.player)
        .collect();

    TableThreatReport {
        viewer,
        personality,
        scores: raw_scores,
        highest_threat,
        archenemy,
        urgent_commander_threats,
    }
}

fn public_commander_ids_for(seat: &PublicSeatView) -> BTreeSet<ef_mtg_rules::ObjectId> {
    let mut ids = BTreeSet::new();
    for card in seat
        .command_zone
        .iter()
        .chain(seat.battlefield.iter())
        .chain(seat.graveyard.iter())
    {
        if card.owner == seat.player && card.commander_status == CommanderStatus::Commander {
            let _ = ids.insert(card.object_id);
        }
    }
    for key in seat.commander_tax.keys() {
        if let Ok(raw_id) = key.parse::<u64>() {
            let _ = ids.insert(ef_mtg_rules::ObjectId(raw_id));
        }
    }
    ids
}

fn evasion_threat_bps(card: &CardView) -> i64 {
    let mut score = 0i64;
    if card.keywords.contains(&KeywordAbility::Flying) {
        score += 400;
    }
    if card.keywords.contains(&KeywordAbility::Menace) {
        score += 320;
    }
    if card.keywords.contains(&KeywordAbility::FirstStrike) {
        score += 220;
    }
    if card.keywords.contains(&KeywordAbility::Deathtouch) {
        score += 300;
    }
    if card.keywords.contains(&KeywordAbility::Trample) {
        score += 280;
    }
    if card.keywords.contains(&KeywordAbility::Lifelink) {
        score += 280;
    }
    if card.keywords.contains(&KeywordAbility::Vigilance) {
        score += 200;
    }
    score
}

const fn sum_breakdown(b: &ThreatFactorBreakdown) -> i64 {
    b.life_bps
        .saturating_add(b.board_power_bps)
        .saturating_add(b.board_toughness_bps)
        .saturating_add(b.keyword_bps)
        .saturating_add(b.commander_presence_bps)
        .saturating_add(b.commander_damage_bps)
        .saturating_add(b.hand_size_bps)
        .saturating_add(b.mana_available_bps)
        .saturating_add(b.monarch_bps)
        .saturating_add(b.archenemy_bps)
        .saturating_add(b.tapped_out_bonus_bps)
        .saturating_add(b.finish_bonus_bps)
        .saturating_add(b.deal_discount_bps)
}
