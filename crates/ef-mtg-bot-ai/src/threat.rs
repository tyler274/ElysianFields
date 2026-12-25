//! Deterministic multiplayer threat assessment and Goad restriction tracking.

use std::collections::BTreeSet;

use ef_mtg_politics::GoadTracker;
use ef_mtg_rules::{LETHAL_COMMANDER_DAMAGE, ObjectId, PlayerId};
use serde::{Deserialize, Serialize};

use crate::archetypes::{DeckArchetype, archetype_profile};

/// Observed public board summary for a single seated player.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatBoardSummary {
    /// Player occupying this seat.
    pub player: PlayerId,
    /// Current life total.
    pub life: i32,
    /// Highest cumulative combat damage dealt by any single commander from this seat.
    pub commander_damage_dealt_max: u32,
    /// Total power among creatures controlled by this seat.
    pub total_power: i32,
    /// Number of creatures controlled by this seat.
    pub creature_count: usize,
    /// Number of cards in this seat's hand.
    pub cards_in_hand: usize,
    /// Untapped or immediately available mana sources.
    pub open_mana: u32,
    /// Visible combo pieces currently in play for this seat.
    pub combo_pieces_in_play: usize,
    /// Whether this seat currently holds the Monarch designation (CR 724).
    pub is_monarch: bool,
    /// Whether this seat currently holds the Initiative designation (CR 725).
    pub has_initiative: bool,
    /// Player who has goaded this seat's attackers, if any (CR 701.15).
    pub is_goaded_by: Option<PlayerId>,
}

/// Computed threat score and dominant rationale for one opponent seat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThreatScore {
    /// Evaluated opponent seat.
    pub target: PlayerId,
    /// Deterministic threat magnitude (higher means more urgent).
    pub score: f32,
    /// Dominant reason code driving this seat's threat ranking.
    pub primary_reason: String,
}

/// Full ranked threat-assessment snapshot from one seat's perspective.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThreatAssessmentReport {
    /// Seat performing the evaluation (never present in `ranked_targets`).
    pub evaluator: PlayerId,
    /// Opponents ordered by descending threat score, ties broken by ascending [`PlayerId`].
    pub ranked_targets: Vec<ThreatScore>,
    /// Highest-ranked opponent, if any opponents are present.
    pub highest_threat: Option<PlayerId>,
    /// Non-goader attack targets required by CR 701.15 when `evaluator` is goaded.
    pub goad_forced_non_source_targets: Vec<PlayerId>,
}

/// Evaluates multiplayer threat scores from `evaluator`'s perspective.
///
/// The returned `ranked_targets` list never contains `evaluator`, breaks exact score
/// ties deterministically by ascending [`PlayerId`], heavily weights combo assembly and
/// commander damage approaching [`LETHAL_COMMANDER_DAMAGE`] (21), prices Monarch and
/// Initiative engines, and computes CR 701.15 non-goader attack restrictions via
/// [`GoadTracker`].
#[must_use]
pub fn evaluate_multiplayer_threats(
    evaluator: PlayerId,
    archetype: DeckArchetype,
    seats: &[SeatBoardSummary],
) -> ThreatAssessmentReport {
    let profile = archetype_profile(archetype);

    let mut seen_opponents = BTreeSet::new();
    let mut opponent_ids = Vec::new();
    let mut ranked_targets = Vec::new();

    for seat in seats {
        if seat.player == evaluator || !seen_opponents.insert(seat.player) {
            continue;
        }
        opponent_ids.push(seat.player);
        ranked_targets.push(score_opponent(seat, &profile));
    }

    ranked_targets.sort_by(|left, right| {
        right
            .score
            .total_cmp(&left.score)
            .then_with(|| left.target.cmp(&right.target))
    });

    let highest_threat = ranked_targets.first().map(|entry| entry.target);

    let evaluator_goader = seats
        .iter()
        .find(|seat| seat.player == evaluator)
        .and_then(|seat| seat.is_goaded_by)
        .filter(|&goader| goader != evaluator);

    let goad_forced_non_source_targets = if let Some(goader) = evaluator_goader {
        let mut tracker = GoadTracker::new();
        let sentinel = ObjectId(u64::from(evaluator.0));
        tracker.goad_creature(sentinel, goader, evaluator);
        tracker
            .valid_attack_targets(sentinel, evaluator, &opponent_ids)
            .into_iter()
            .filter(|&target| target != goader)
            .collect()
    } else {
        Vec::new()
    };

    ThreatAssessmentReport {
        evaluator,
        ranked_targets,
        highest_threat,
        goad_forced_non_source_targets,
    }
}

fn score_opponent(
    seat: &SeatBoardSummary,
    profile: &crate::archetypes::ArchetypeProfile,
) -> ThreatScore {
    let combo_interaction_scale = 0.85 + profile.interaction_hold * 0.45;
    let combo_score = {
        let base = (seat.combo_pieces_in_play as f32) * 18.0;
        let spike = if seat.combo_pieces_in_play >= 2 {
            45.0 + if seat.open_mana > 0 { 15.0 } else { 0.0 }
        } else {
            0.0
        };
        (base + spike) * combo_interaction_scale
    };

    let commander_score = {
        let dmg = seat.commander_damage_dealt_max;
        let base = (dmg as f32) * 1.6;
        let threshold = if dmg >= LETHAL_COMMANDER_DAMAGE {
            80.0
        } else if dmg >= 18 {
            50.0
        } else if dmg >= 15 {
            28.0
        } else {
            0.0
        };
        base + threshold
    };

    let board_power_score = (seat.total_power.max(0) as f32) * (1.2 + profile.aggression * 0.6)
        + (seat.creature_count as f32) * 1.4;

    let card_advantage_score = (seat.cards_in_hand as f32) * 2.0;
    let mana_score = (seat.open_mana as f32) * 1.1;
    let monarch_score = if seat.is_monarch {
        11.0 + (1.0 - profile.political_bias * 0.25) * 2.0
    } else {
        0.0
    };
    let initiative_score = if seat.has_initiative {
        13.0 + (1.0 - profile.political_bias * 0.20) * 2.0
    } else {
        0.0
    };
    let life_buffer_score = ((seat.life.max(0) - 20).max(0) as f32) * 0.25;

    let total_score = combo_score
        + commander_score
        + board_power_score
        + card_advantage_score
        + mana_score
        + monarch_score
        + initiative_score
        + life_buffer_score;

    let primary_reason = dominant_reason(
        seat,
        combo_score,
        commander_score,
        board_power_score,
        card_advantage_score,
        mana_score,
        monarch_score,
        initiative_score,
    );

    ThreatScore {
        target: seat.player,
        score: total_score,
        primary_reason: primary_reason.to_owned(),
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "direct comparison of threat score components"
)]
fn dominant_reason(
    seat: &SeatBoardSummary,
    combo_score: f32,
    commander_score: f32,
    board_power_score: f32,
    card_advantage_score: f32,
    mana_score: f32,
    monarch_score: f32,
    initiative_score: f32,
) -> &'static str {
    let mut best = ("passive_presence", 0.0_f32);

    let candidates = [
        (
            if seat.combo_pieces_in_play >= 2 {
                "lethal_combo_assembly"
            } else {
                "combo_development"
            },
            combo_score,
        ),
        ("commander_damage_clock", commander_score),
        ("initiative_engine", initiative_score),
        ("monarch_engine", monarch_score),
        ("board_power", board_power_score),
        ("card_advantage", card_advantage_score),
        ("mana_development", mana_score),
    ];

    for (label, value) in candidates {
        if value > best.1 {
            best = (label, value);
        }
    }

    best.0
}
