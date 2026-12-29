//! Probability-driven competitive Commander policy wired to `ef-mtg-bot-ai::probability`.
//!
//! Strictly consumes redacted [`PlayerTableView`] (`RedactedTableSnapshot`) views and
//! public zone observations (`OpponentSeenTracker`), guaranteeing zero hidden-information
//! peeking while driving:
//! - Hypergeometric London Mulligan keep EV across turns `1..=4`
//! - Play-to-outs candidate line ranking (behind vs ahead posture)
//! - Public-info-only opponent instant-interaction threat estimation

use ef_commander_live_session::CardView;
use ef_mtg_bot_ai::{
    BPS_SCALE, CardCategory, DEFAULT_COMMANDER_DECK_SIZE, DEFAULT_COMMANDER_INTERACTION_PRIOR,
    DeckOddsSnapshot, OpponentSeenTracker, PublicZoneSource, combine_independent_any_bps,
    format_bps_percent, hypergeom_at_least_k_bps, next_n_draws_odds_bps,
};
use ef_mtg_rules::{
    AbilityEffectKind, CardKind, PlayerId, PlayerStatus, SpellTiming, TargetRequirement,
};
use serde::{Deserialize, Serialize};

use crate::personality::BotPersonality;
use crate::threat::{PlayerTableView, estimate_open_mana};

/// London Mulligan evaluation backed by exact hypergeometric turn `1..=4` land-drop odds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MulliganOddsReport {
    /// Recommended keep (`true`) or ship (`false`) decision.
    pub should_keep: bool,
    /// Estimated expected value (bps, `0..=10_000`) of keeping the current hand.
    pub keep_ev_bps: u32,
    /// Baseline expected value (bps, `0..=10_000`) of taking the next London Mulligan.
    pub mulligan_ev_bps: u32,
    /// Exact probability (bps) of hitting land drops on turns 1, 2, 3, and 4.
    pub land_drop_odds_bps: [u32; 4],
    /// Exact probability (bps) of having an early play (`MV <= 2` or ramp) by turn 2.
    pub early_play_odds_bps: u32,
    /// Number of lands in the evaluated opening hand.
    pub hand_lands: u32,
    /// Number of early plays (`MV <= 2` non-land spells or ramp) in the opening hand.
    pub hand_early_plays: u32,
    /// Pure-ASCII rationale summarizing the keep/ship comparison.
    pub rationale: String,
}

/// Candidate tactical play line scored by [`evaluate_play_to_outs_line`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidateLine {
    /// Stable deterministic line identifier (used for tie-breaking).
    pub line_id: u32,
    /// Pure-ASCII human-readable description.
    pub label: String,
    /// Immediate board/tempo/card-advantage value in integer basis points.
    pub immediate_value_bps: i64,
    /// Number of live outs remaining in library that this line draws toward or unlocks.
    pub outs_unlocked: u32,
    /// Remaining cards in the acting bot's library.
    pub remaining_library: u32,
    /// Number of draws seen by this line over the next critical turn cycle.
    pub draws_available: u32,
    /// Whether committing to this line exposes a key spell/permanent to instant interaction.
    pub exposes_to_interaction: bool,
}

/// Scored evaluation for a single [`CandidateLine`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayToOutsEvaluation {
    /// Matching candidate line identifier.
    pub line_id: u32,
    /// Pure-ASCII label copied from the candidate.
    pub label: String,
    /// Exact probability (bps) of drawing at least one out within `draws_available`.
    pub draw_out_bps: u32,
    /// Positive equity added from live outs (higher when behind).
    pub out_bonus_bps: i64,
    /// Risk discount subtracted for exposure to opponent instant interaction.
    pub interaction_penalty_bps: i64,
    /// Combined deterministic expected value (`immediate + out_bonus - interaction_penalty`).
    pub total_ev_bps: i64,
    /// Pure-ASCII diagnostic explanation.
    pub rationale: String,
}

/// Per-opponent public-info interaction threat estimate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatInteractionThreat {
    /// Evaluated opponent seat.
    pub player: PlayerId,
    /// Publicly observed interaction/removal cards seen for this opponent.
    pub seen_interaction_count: u32,
    /// Estimated remaining unseen interaction spells in opponent's hand + library.
    pub remaining_interaction_estimate: u32,
    /// Estimated unseen card pool size (`hand + library`).
    pub unseen_pool: u32,
    /// Public hand size used as hypergeometric sample count (never identities).
    pub hand_count: u32,
    /// Visible untapped mana plus floating pool.
    pub open_mana: u32,
    /// Probability (bps) the opponent holds at least one interaction spell in hand.
    pub hand_interaction_bps: u32,
    /// Probability (bps) the opponent can actually cast interaction with visible open mana.
    pub playable_interaction_bps: u32,
}

/// Table-wide opponent interaction estimate built strictly from public zones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InteractionThreatEstimate {
    /// Bot seat performing the estimate.
    pub viewer: PlayerId,
    /// Per-opponent breakdown sorted by ascending [`PlayerId`].
    pub opponents: Vec<SeatInteractionThreat>,
    /// Combined probability (bps) that *at least one* opponent holds playable interaction.
    pub any_opponent_holds_bps: u32,
    /// Opponent posing the highest playable interaction threat, if any.
    pub highest_threat_seat: Option<PlayerId>,
}

/// Classifies a publicly visible [`CardView`] into a [`CardCategory`].
#[must_use]
pub fn classify_public_card(card: &CardView) -> CardCategory {
    if card.kind == CardKind::Land {
        return CardCategory::Land;
    }
    if card.timing == SpellTiming::Instant {
        if card.target_requirement == TargetRequirement::StackItem {
            return CardCategory::Interaction;
        }
        if matches!(
            card.spell_effect,
            Some(AbilityEffectKind::DestroyTarget | AbilityEffectKind::DealDamage(_))
        ) {
            return CardCategory::Removal;
        }
        if matches!(card.spell_effect, Some(AbilityEffectKind::DrawCards(_))) {
            return CardCategory::Draw;
        }
        return CardCategory::Interaction;
    }
    if !card.mana_production.is_empty() {
        return CardCategory::Ramp;
    }
    if matches!(card.spell_effect, Some(AbilityEffectKind::DrawCards(_))) {
        return CardCategory::Draw;
    }
    if matches!(
        card.spell_effect,
        Some(AbilityEffectKind::DestroyTarget | AbilityEffectKind::DealDamage(_))
    ) {
        return CardCategory::Removal;
    }
    CardCategory::Threat
}

/// Evaluates whether to keep or take a London Mulligan using exact hypergeometric
/// land-drop odds for turns `1..=4` and early-play odds by turn 2.
#[must_use]
pub fn choose_mulligan_with_odds(
    hand: &[CardView],
    remaining_library: u32,
    remaining_lands: u32,
    remaining_early_plays: u32,
    mulligans_taken: usize,
    personality: BotPersonality,
) -> MulliganOddsReport {
    let hand_lands =
        u32::try_from(hand.iter().filter(|c| c.kind == CardKind::Land).count()).unwrap_or(u32::MAX);
    let hand_ramp = u32::try_from(
        hand.iter()
            .filter(|c| c.kind != CardKind::Land && !c.mana_production.is_empty())
            .count(),
    )
    .unwrap_or(u32::MAX);
    let hand_early_plays = u32::try_from(
        hand.iter()
            .filter(|c| {
                c.kind != CardKind::Land
                    && (c.mana_cost.mana_value() <= 2 || !c.mana_production.is_empty())
            })
            .count(),
    )
    .unwrap_or(u32::MAX);

    let clamped_lands = remaining_lands.min(remaining_library);
    let clamped_early = remaining_early_plays.min(remaining_library);

    let mut land_drop_odds_bps = [0u32; 4];
    for turn in 1u32..=4 {
        let idx = (turn - 1) as usize;
        if hand_lands >= turn {
            land_drop_odds_bps[idx] = BPS_SCALE;
        } else {
            let needed = turn - hand_lands;
            let draws = (turn - 1).min(remaining_library);
            land_drop_odds_bps[idx] =
                hypergeom_at_least_k_bps(remaining_library, clamped_lands, draws, needed);
        }
    }

    let early_play_odds_bps = if hand_early_plays >= 1 {
        BPS_SCALE
    } else {
        next_n_draws_odds_bps(remaining_library, clamped_early, 2)
    };

    // Weighted land consistency across turns 1..=4: [15%, 25%, 30%, 30%].
    let weighted_lands_bps = (u64::from(land_drop_odds_bps[0]) * 15
        + u64::from(land_drop_odds_bps[1]) * 25
        + u64::from(land_drop_odds_bps[2]) * 30
        + u64::from(land_drop_odds_bps[3]) * 30)
        / 100;

    // Personality adjustment: control wants turn 4 lands; aggro prizes turn 2 plays.
    let (land_weight, early_weight) = match personality {
        BotPersonality::HertaComboControl => (68u64, 22u64),
        BotPersonality::BronyaTempoMidrange => (62u64, 28u64),
        BotPersonality::JingYuanTokenAggro => (52u64, 38u64),
        BotPersonality::AventurineHighRollPolitics => (60u64, 28u64),
        BotPersonality::StelleTrashPandaOpportunist => (56u64, 32u64),
    };
    let synergy_bonus: u64 = if hand_ramp >= 1 && (2..=4).contains(&hand_lands) {
        1_000
    } else if (3..=4).contains(&hand_lands) && hand_early_plays >= 1 {
        900
    } else if hand_lands == 2 && hand_early_plays >= 2 {
        500
    } else {
        0
    };
    let extreme_penalty: u64 = if hand_lands == 0 {
        4_500
    } else if hand_lands >= 6 {
        3_200
    } else if hand_lands == 1 && hand_ramp == 0 {
        2_600
    } else {
        0
    };

    let raw_keep_ev =
        (weighted_lands_bps * land_weight + u64::from(early_play_odds_bps) * early_weight) / 100
            + synergy_bonus;
    let keep_ev_bps = raw_keep_ev
        .saturating_sub(extreme_penalty)
        .min(u64::from(BPS_SCALE)) as u32;

    // Commander grants a free first mulligan (CR 903.11), making marginal 7s easy to ship.
    let mulligan_ev_bps = match mulligans_taken {
        0 => 7_200,
        1 => 5_900,
        2 => 4_400,
        _ => 0,
    };

    let should_keep = mulligans_taken >= 3 || keep_ev_bps >= mulligan_ev_bps;
    let rationale = format!(
        "{} (EV {} vs mull {}, L1-L4=[{},{},{},{}], early={})",
        if should_keep { "Keep" } else { "Mulligan" },
        format_bps_percent(keep_ev_bps),
        format_bps_percent(mulligan_ev_bps),
        format_bps_percent(land_drop_odds_bps[0]),
        format_bps_percent(land_drop_odds_bps[1]),
        format_bps_percent(land_drop_odds_bps[2]),
        format_bps_percent(land_drop_odds_bps[3]),
        format_bps_percent(early_play_odds_bps),
    );

    MulliganOddsReport {
        should_keep,
        keep_ev_bps,
        mulligan_ev_bps,
        land_drop_odds_bps,
        early_play_odds_bps,
        hand_lands,
        hand_early_plays,
        rationale,
    }
}

/// Convenience wrapper deriving remaining deck counts strictly from `seat`'s redacted view.
#[must_use]
pub fn choose_mulligan_with_odds_from_view(
    seat: PlayerId,
    view: &PlayerTableView,
    personality: BotPersonality,
    estimated_deck_lands: u32,
    estimated_deck_early_plays: u32,
) -> MulliganOddsReport {
    let me = view.seats.iter().find(|s| s.player == seat);
    let mulligans_taken = me.map_or(0, |s| s.mulligans_taken);
    let seen_own_lands = u32::try_from(
        view.viewer_hand
            .iter()
            .filter(|c| c.kind == CardKind::Land)
            .count(),
    )
    .unwrap_or(u32::MAX);
    let seen_own_early = u32::try_from(
        view.viewer_hand
            .iter()
            .filter(|c| {
                c.kind != CardKind::Land
                    && (c.mana_cost.mana_value() <= 2 || !c.mana_production.is_empty())
            })
            .count(),
    )
    .unwrap_or(u32::MAX);

    let rem_lib = u32::try_from(view.viewer_library_count).unwrap_or(u32::MAX);
    let rem_lands = estimated_deck_lands
        .saturating_sub(seen_own_lands)
        .min(rem_lib);
    let rem_early = estimated_deck_early_plays
        .saturating_sub(seen_own_early)
        .min(rem_lib);

    choose_mulligan_with_odds(
        &view.viewer_hand,
        rem_lib,
        rem_lands,
        rem_early,
        mulligans_taken,
        personality,
    )
}

/// Ranks candidate play lines by combining immediate EV, exact hypergeometric draw-to-outs
/// probability (weighted higher when `behind`), and punishment risk against probable opponent
/// instant-speed interaction (weighted higher when ahead).
///
/// Returned evaluations are sorted descending by `total_ev_bps`, ties broken by ascending `line_id`.
#[must_use]
pub fn evaluate_play_to_outs_line(
    candidates: &[CandidateLine],
    behind: bool,
    interaction_threat_bps: u32,
    personality: BotPersonality,
) -> Vec<PlayToOutsEvaluation> {
    let profile = personality.profile();
    let clamped_threat = interaction_threat_bps.min(BPS_SCALE);

    let out_bias_pct: i64 = match personality {
        BotPersonality::HertaComboControl => 85,
        BotPersonality::AventurineHighRollPolitics => 80,
        BotPersonality::BronyaTempoMidrange => 65,
        BotPersonality::StelleTrashPandaOpportunist => 70,
        BotPersonality::JingYuanTokenAggro => 50,
    };

    let risk_aversion_pct: i64 = if behind {
        // When behind, accept higher variance to chase live outs.
        18
    } else {
        // When ahead, preserve board advantage against probable blowout interaction.
        match personality {
            BotPersonality::HertaComboControl => 55,
            BotPersonality::BronyaTempoMidrange => 48,
            BotPersonality::AventurineHighRollPolitics => 40,
            BotPersonality::StelleTrashPandaOpportunist => 30,
            BotPersonality::JingYuanTokenAggro => 28,
        }
    };

    let mut ranked: Vec<PlayToOutsEvaluation> = candidates
        .iter()
        .map(|line| {
            let draw_out_bps = next_n_draws_odds_bps(
                line.remaining_library,
                line.outs_unlocked,
                line.draws_available,
            );

            let out_bonus_bps = if behind {
                (i64::from(draw_out_bps) * (out_bias_pct + (profile.draw_priority_bps / 100))) / 100
            } else {
                (i64::from(draw_out_bps) * 20) / 100
            };

            let interaction_penalty_bps = if line.exposes_to_interaction {
                (i64::from(clamped_threat) * risk_aversion_pct) / 100
            } else {
                0
            };

            let total_ev_bps = line
                .immediate_value_bps
                .saturating_add(out_bonus_bps)
                .saturating_sub(interaction_penalty_bps);

            let rationale = format!(
                "{}: imm={} + outs={} ({}) - risk={}",
                line.label,
                line.immediate_value_bps,
                out_bonus_bps,
                format_bps_percent(draw_out_bps),
                interaction_penalty_bps
            );

            PlayToOutsEvaluation {
                line_id: line.line_id,
                label: line.label.clone(),
                draw_out_bps,
                out_bonus_bps,
                interaction_penalty_bps,
                total_ev_bps,
                rationale,
            }
        })
        .collect();

    ranked.sort_by(|left, right| {
        right
            .total_ev_bps
            .cmp(&left.total_ev_bps)
            .then_with(|| left.line_id.cmp(&right.line_id))
    });

    ranked
}

/// Estimates opponent instant-speed interaction threat strictly from public zones in `view`.
///
/// Updates/populates a fresh [`OpponentSeenTracker`] using only battlefield, graveyard,
/// exile, command zone, and stack cards. Never accesses hidden opponent hands or libraries.
#[must_use]
pub fn estimate_opponent_interaction_threat(
    viewer: PlayerId,
    view: &PlayerTableView,
    existing_tracker: Option<&OpponentSeenTracker>,
) -> InteractionThreatEstimate {
    let mut tracker = existing_tracker.cloned().unwrap_or_default();

    for seat in &view.seats {
        if seat.player == viewer {
            continue;
        }
        // Record strictly public zones only (deduplicated by ObjectId).
        for card in &seat.battlefield {
            tracker.record_public_object(
                seat.player,
                card.object_id,
                card.name.clone(),
                PublicZoneSource::Battlefield,
                classify_public_card(card),
            );
        }
        for card in &seat.graveyard {
            tracker.record_public_object(
                seat.player,
                card.object_id,
                card.name.clone(),
                PublicZoneSource::Graveyard,
                classify_public_card(card),
            );
        }
        for card in &seat.command_zone {
            tracker.record_public_object(
                seat.player,
                card.object_id,
                card.name.clone(),
                PublicZoneSource::CommandZone,
                classify_public_card(card),
            );
        }
    }

    for card in &view.exile_zone {
        if card.owner != viewer {
            tracker.record_public_object(
                card.owner,
                card.object_id,
                card.name.clone(),
                PublicZoneSource::Exile,
                classify_public_card(card),
            );
        }
    }

    for item in &view.stack_top_to_bottom {
        if item.controller != viewer && item.is_spell {
            tracker.record_public_object(
                item.controller,
                item.source_object_id,
                item.name.clone(),
                PublicZoneSource::Stack,
                CardCategory::Interaction,
            );
        }
    }

    let mut opponents = Vec::new();
    let mut playable_probs = Vec::new();
    for seat in &view.seats {
        if seat.player == viewer || seat.status != PlayerStatus::Active {
            continue;
        }
        let hand_count = u32::try_from(seat.hand_count).unwrap_or(u32::MAX);
        let open_mana = estimate_open_mana(seat);
        let seen_interaction_count = tracker.seen_interaction_count(seat.player);
        let remaining_interaction_estimate = tracker.estimated_remaining_interaction(seat.player);
        let unseen_pool = tracker.estimated_unseen_pool(seat.player, hand_count);
        let hand_interaction_bps = tracker.interaction_in_hand_bps(seat.player, hand_count);
        let playable_interaction_bps =
            tracker.probability_holds_playable_interaction_bps(seat.player, hand_count, open_mana);

        playable_probs.push(playable_interaction_bps);
        opponents.push(SeatInteractionThreat {
            player: seat.player,
            seen_interaction_count,
            remaining_interaction_estimate,
            unseen_pool,
            hand_count,
            open_mana,
            hand_interaction_bps,
            playable_interaction_bps,
        });
    }

    opponents.sort_by_key(|o| o.player.0);
    let any_opponent_holds_bps = combine_independent_any_bps(&playable_probs);
    let highest_threat_seat = opponents
        .iter()
        .filter(|o| o.playable_interaction_bps > 0)
        .max_by(|a, b| {
            a.playable_interaction_bps
                .cmp(&b.playable_interaction_bps)
                .then_with(|| b.player.0.cmp(&a.player.0))
        })
        .map(|o| o.player);

    // Reference default constants so downstream callers share the same Commander prior baseline.
    let _ = (
        DEFAULT_COMMANDER_DECK_SIZE,
        DEFAULT_COMMANDER_INTERACTION_PRIOR,
    );

    InteractionThreatEstimate {
        viewer,
        opponents,
        any_opponent_holds_bps,
        highest_threat_seat,
    }
}

/// Builds a [`DeckOddsSnapshot`] for `viewer` using their known deck category totals minus
/// their own visible zones (hand, battlefield, graveyard, command zone, and own exile).
#[must_use]
pub fn build_deck_odds_snapshot_from_view(
    viewer: PlayerId,
    view: &PlayerTableView,
    deck_cards: Vec<(String, u32, Vec<CardCategory>)>,
) -> DeckOddsSnapshot {
    let mut seen_own_names: std::collections::BTreeMap<String, u32> =
        std::collections::BTreeMap::new();
    for card in &view.viewer_hand {
        let entry = seen_own_names.entry(card.name.clone()).or_insert(0);
        *entry = entry.saturating_add(1);
    }
    if let Some(me) = view.seats.iter().find(|s| s.player == viewer) {
        for card in me
            .battlefield
            .iter()
            .chain(me.graveyard.iter())
            .chain(me.command_zone.iter())
        {
            if card.owner == viewer {
                let entry = seen_own_names.entry(card.name.clone()).or_insert(0);
                *entry = entry.saturating_add(1);
            }
        }
    }
    for card in &view.exile_zone {
        if card.owner == viewer {
            let entry = seen_own_names.entry(card.name.clone()).or_insert(0);
            *entry = entry.saturating_add(1);
        }
    }

    let remaining_entries = deck_cards
        .into_iter()
        .filter_map(|(name, total, cats)| {
            let seen = seen_own_names.get(&name).copied().unwrap_or(0);
            let rem = total.saturating_sub(seen);
            (rem > 0).then_some((name, rem, cats))
        })
        .collect();

    DeckOddsSnapshot::from_remaining(
        u32::try_from(view.viewer_library_count).unwrap_or(u32::MAX),
        remaining_entries,
    )
}
