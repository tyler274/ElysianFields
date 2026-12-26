//! Core deterministic opening-hand evaluator and London mulligan bottom-card picker.

use std::collections::{BTreeMap, BTreeSet};

use crate::digest::{fnv1a_64, json_digest};
use crate::error::CoachError;
use crate::types::{
    BottomChoice, BottomRecommendation, ColorMask, EarlyCurveFlags, FactorId, FactorScore,
    FormatKind, HandCard, HandContext, HandEvaluation, LandTempo, ManaColor, MulliganCoachSnapshot,
    MulliganVerdict, SeatRole,
};

/// Minimum opening-hand size supported for scoring.
pub const MIN_HAND_SIZE: usize = 4;
/// Maximum opening-hand size supported for scoring.
pub const MAX_HAND_SIZE: usize = 7;
/// Maximum possible hand score in basis points.
pub const MAX_SCORE_BPS: u32 = 10_000;

const MAX_LAND_BPS: u32 = 3_000;
const MAX_COLOR_BPS: u32 = 2_200;
const MAX_CURVE_BPS: u32 = 2_200;
const MAX_RAMP_BPS: u32 = 1_000;
const MAX_INTERACTION_BPS: u32 = 1_000;
const MAX_MULLIGAN_BPS: u32 = 600;

const STRONG_KEEP_THRESHOLD_BPS: u32 = 8_000;
const KEEP_THRESHOLD_BPS: u32 = 6_200;
const BORDERLINE_THRESHOLD_BPS: u32 = 4_800;

/// Stateless, deterministic mulligan coach using pure integer basis-point math.
#[derive(Debug, Clone, Default)]
pub struct MulliganKeepCoach;

impl MulliganKeepCoach {
    /// Creates a new deterministic coach instance.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Evaluates a 4- to 7-card opening hand and returns a scored verdict and coaching tip.
    pub fn evaluate_hand(
        &self,
        hand: &[HandCard],
        context: &HandContext,
    ) -> Result<HandEvaluation, CoachError> {
        validate_hand_size(hand.len())?;
        validate_unique_ids(hand)?;

        let lands: Vec<&HandCard> = hand.iter().filter(|card| card.is_land()).collect();
        let spells: Vec<&HandCard> = hand.iter().filter(|card| !card.is_land()).collect();
        let land_count = lands.len();

        let land_colors = combined_land_colors(&lands);
        let source_counts = color_source_counts(&lands);
        let tapped_land_count = lands
            .iter()
            .filter(|land| land.land_tempo == LandTempo::Tapped)
            .count();

        let land_score = score_land_count(hand.len(), land_count, &spells);
        let (color_score, color_screw) = score_color_coverage(
            &lands,
            &spells,
            land_colors,
            source_counts,
            tapped_land_count,
        );
        let (curve_score, early_curve) = score_curve(land_count, &spells, land_colors);
        let (ramp_score, ramp_count) = score_ramp(&spells, land_colors, context.format);
        let (interaction_score, interaction_count) = score_interaction(&spells, land_colors);
        let mulligan_score = score_mulligan_context(context);

        let raw_total = land_score.score_bps
            + color_score.score_bps
            + curve_score.score_bps
            + ramp_score.score_bps
            + interaction_score.score_bps
            + mulligan_score.score_bps;

        let mut score_bps = raw_total.min(MAX_SCORE_BPS);

        // Apply structural sanity caps so unplayable 0-land, all-land, or fully
        // color-locked hands never slip into a keep verdict.
        let uncastable_all = !spells.is_empty()
            && land_count > 0
            && spells.iter().all(|spell| {
                let req = spell.pips.color_mask();
                !req.is_empty() && !land_colors.covers(req)
            });

        if land_count == 0 {
            score_bps = score_bps.min(2_400);
        } else if land_count == hand.len() {
            score_bps = score_bps.min(2_600);
        } else if hand.len() >= 6 && land_count == hand.len() - 1 {
            score_bps = score_bps.min(3_800);
        } else if uncastable_all {
            score_bps = score_bps.min(4_200);
        }

        let verdict = verdict_from_score(score_bps);
        let free_mulligan_available =
            matches!(context.format, FormatKind::Commander) && context.mulligan_count == 0;
        let expected_bottom_count = context.format.london_bottom_count(context.mulligan_count);

        let coaching_tip = build_coaching_tip(
            verdict,
            land_count,
            hand.len(),
            color_screw,
            early_curve,
            ramp_count,
            free_mulligan_available,
            context.seat,
        );

        let factors = vec![
            land_score,
            color_score,
            curve_score,
            ramp_score,
            interaction_score,
            mulligan_score,
        ];

        Ok(HandEvaluation {
            score_bps,
            verdict,
            hand_size: hand.len(),
            land_count,
            mulligan_count: context.mulligan_count,
            free_mulligan_available,
            expected_bottom_count,
            early_curve,
            ramp_count,
            interaction_count,
            color_screw,
            factors,
            coaching_tip,
        })
    }

    /// Deterministically picks `bottom_count` cards to put on the bottom of the library
    /// under London mulligan rules, with a per-card rationale.
    pub fn recommend_bottom_cards(
        &self,
        hand: &[HandCard],
        bottom_count: usize,
        context: &HandContext,
    ) -> Result<BottomRecommendation, CoachError> {
        validate_unique_ids(hand)?;
        if bottom_count > hand.len() {
            return Err(CoachError::InvalidBottomCount {
                bottom_count,
                hand_size: hand.len(),
            });
        }

        let mut remaining: Vec<HandCard> = hand.to_vec();
        let mut bottomed: Vec<BottomChoice> = Vec::with_capacity(bottom_count);

        for _ in 0..bottom_count {
            let remaining_lands: Vec<&HandCard> =
                remaining.iter().filter(|card| card.is_land()).collect();
            let land_count = remaining_lands.len();
            let non_land_exists = remaining.iter().any(|card| !card.is_land());
            let land_colors = combined_land_colors(&remaining_lands);
            let source_counts = color_source_counts(&remaining_lands);

            let mut name_counts: BTreeMap<&str, usize> = BTreeMap::new();
            for card in &remaining {
                *name_counts.entry(card.name.as_str()).or_insert(0) += 1;
            }

            // Pick the card with the lowest keep_value (respecting land protection when <= 2 lands).
            let mut best_idx = 0usize;
            let mut best_key = (i32::MAX, 0i32, 0u32);
            let mut best_keep_value = i32::MAX;
            let mut best_rationale = String::new();

            for (idx, card) in remaining.iter().enumerate() {
                let protect_land = card.is_land() && land_count <= 2 && non_land_exists;
                let (keep_value, rationale) = score_card_keep_value(
                    card,
                    land_count,
                    land_colors,
                    source_counts,
                    &name_counts,
                    &remaining,
                    context.format,
                    protect_land,
                );

                // Tie-break deterministically: lowest keep_value, then highest mana value,
                // then non-land before land, then lowest card id.
                let tie_mv = -(i32::from(card.mana_value));
                let sort_key = (keep_value, tie_mv, card.id);
                if idx == 0 || sort_key < best_key {
                    best_idx = idx;
                    best_key = sort_key;
                    best_keep_value = keep_value;
                    best_rationale = rationale;
                }
            }

            let removed = remaining.remove(best_idx);
            let is_land = removed.is_land();
            bottomed.push(BottomChoice {
                card_id: removed.id,
                card_name: removed.name,
                mana_value: removed.mana_value,
                is_land,
                keep_value: best_keep_value,
                rationale: best_rationale,
            });
        }

        let remaining_land_count = remaining.iter().filter(|card| card.is_land()).count();
        let kept_card_ids: Vec<u32> = remaining.iter().map(|card| card.id).collect();
        let summary = if bottomed.is_empty() {
            "No cards need to be placed on the bottom.".to_string()
        } else {
            let names: Vec<&str> = bottomed
                .iter()
                .map(|choice| choice.card_name.as_str())
                .collect();
            format!(
                "Bottom {} ({}), leaving {} card(s) with {} land(s).",
                bottomed.len(),
                names.join(", "),
                kept_card_ids.len(),
                remaining_land_count
            )
        };

        Ok(BottomRecommendation {
            bottom_count,
            remaining_land_count,
            bottomed,
            kept_card_ids,
            summary,
        })
    }

    /// Builds a complete serializable snapshot containing both evaluation and
    /// optional London bottom recommendation.
    pub fn build_snapshot(
        &self,
        hand: &[HandCard],
        context: &HandContext,
    ) -> Result<MulliganCoachSnapshot, CoachError> {
        let evaluation = self.evaluate_hand(hand, context)?;
        let bottom_count = usize::from(evaluation.expected_bottom_count);
        let bottom_recommendation = if bottom_count > 0 && bottom_count <= hand.len() {
            Some(self.recommend_bottom_cards(hand, bottom_count, context)?)
        } else {
            None
        };

        Ok(MulliganCoachSnapshot {
            hand: hand.to_vec(),
            context: *context,
            evaluation,
            bottom_recommendation,
        })
    }

    /// Serializes a snapshot to canonical compact JSON.
    pub fn to_snapshot_json(&self, snapshot: &MulliganCoachSnapshot) -> Result<String, CoachError> {
        Ok(serde_json::to_string(snapshot)?)
    }

    /// Deserializes a snapshot from JSON.
    pub fn from_snapshot_json(&self, json: &str) -> Result<MulliganCoachSnapshot, CoachError> {
        Ok(serde_json::from_str(json)?)
    }

    /// Computes the deterministic FNV-1a 64-bit digest of a snapshot.
    pub fn snapshot_digest(&self, snapshot: &MulliganCoachSnapshot) -> Result<u64, CoachError> {
        json_digest(snapshot)
    }

    /// Computes the deterministic FNV-1a 64-bit digest of raw JSON text.
    #[must_use]
    pub fn json_text_digest(json: &str) -> u64 {
        fnv1a_64(json.as_bytes())
    }
}

fn validate_hand_size(size: usize) -> Result<(), CoachError> {
    if !(MIN_HAND_SIZE..=MAX_HAND_SIZE).contains(&size) {
        return Err(CoachError::InvalidHandSize {
            size,
            min: MIN_HAND_SIZE,
            max: MAX_HAND_SIZE,
        });
    }
    Ok(())
}

fn validate_unique_ids(hand: &[HandCard]) -> Result<(), CoachError> {
    let mut seen = BTreeSet::new();
    for card in hand {
        if !seen.insert(card.id) {
            return Err(CoachError::DuplicateCardId { card_id: card.id });
        }
    }
    Ok(())
}

fn combined_land_colors(lands: &[&HandCard]) -> ColorMask {
    let mut mask = ColorMask::NONE;
    for land in lands {
        mask = mask.union(land.produces_colors);
    }
    mask
}

fn color_source_counts(lands: &[&HandCard]) -> [u8; 5] {
    let mut counts = [0u8; 5];
    for land in lands {
        for (idx, color) in ManaColor::ALL.iter().enumerate() {
            if land.produces_colors.contains(*color) {
                counts[idx] = counts[idx].saturating_add(1);
            }
        }
    }
    counts
}

fn score_land_count(hand_size: usize, land_count: usize, spells: &[&HandCard]) -> FactorScore {
    let has_cheap_ramp_or_draw = spells
        .iter()
        .any(|card| card.mana_value <= 1 && (card.role.is_ramp() || card.ramp_amount > 0));

    let base: u32 = match hand_size {
        7 => match land_count {
            0 => 0,
            1 => {
                if has_cheap_ramp_or_draw {
                    1_200
                } else {
                    900
                }
            }
            2 => 2_500,
            3 => 3_000,
            4 => 2_700,
            5 => 1_400,
            6 => 500,
            _ => 100,
        },
        6 => match land_count {
            0 => 0,
            1 => {
                if has_cheap_ramp_or_draw {
                    1_350
                } else {
                    1_000
                }
            }
            2 => 2_850,
            3 => 3_000,
            4 => 2_100,
            5 => 800,
            _ => 150,
        },
        5 => match land_count {
            0 => 0,
            1 => {
                if has_cheap_ramp_or_draw {
                    1_650
                } else {
                    1_300
                }
            }
            2 => 3_000,
            3 => 2_600,
            4 => 1_200,
            _ => 200,
        },
        _ => match land_count {
            0 => 0,
            1 => 2_400,
            2 => 3_000,
            3 => 1_600,
            _ => 300,
        },
    };

    let summary = match land_count {
        0 => "0 lands: cannot cast normal spells without drawing mana.".to_string(),
        1 => "1 land: risky mana screw unless paired with 1-mana acceleration.".to_string(),
        2..=4 => format!("{land_count} lands in a {hand_size}-card hand: solid mana base."),
        _ => format!("{land_count} lands in a {hand_size}-card hand: heavy land flood risk."),
    };

    FactorScore {
        factor: FactorId::LandCount,
        label: "Land Count".to_string(),
        score_bps: base.min(MAX_LAND_BPS),
        max_bps: MAX_LAND_BPS,
        summary,
    }
}

fn score_color_coverage(
    lands: &[&HandCard],
    spells: &[&HandCard],
    land_colors: ColorMask,
    source_counts: [u8; 5],
    tapped_land_count: usize,
) -> (FactorScore, bool) {
    let mut required_all = ColorMask::NONE;
    let mut max_pip_needed = [0u8; 5];
    let mut total_spell_colors: u32 = 0;
    let mut covered_spell_colors: u32 = 0;

    for spell in spells {
        let req = spell.pips.color_mask();
        required_all = required_all.union(req);
        for (idx, color) in ManaColor::ALL.iter().enumerate() {
            if req.contains(*color) {
                total_spell_colors += 1;
                if land_colors.contains(*color) {
                    covered_spell_colors += 1;
                }
                let needed = spell.pips.count_for(*color);
                if needed > max_pip_needed[idx] {
                    max_pip_needed[idx] = needed;
                }
            }
        }
    }

    if total_spell_colors == 0 {
        let penalty = (tapped_land_count as u32).saturating_mul(100).min(400);
        let score = 1_800u32.saturating_sub(penalty);
        return (
            FactorScore {
                factor: FactorId::ColorCoverage,
                label: "Color Coverage".to_string(),
                score_bps: score,
                max_bps: MAX_COLOR_BPS,
                summary: "No colored spell requirements in hand.".to_string(),
            },
            false,
        );
    }

    if lands.is_empty() || covered_spell_colors == 0 {
        return (
            FactorScore {
                factor: FactorId::ColorCoverage,
                label: "Color Coverage".to_string(),
                score_bps: 0,
                max_bps: MAX_COLOR_BPS,
                summary: "No lands in hand cover any colored spell pips.".to_string(),
            },
            true,
        );
    }

    let mut score = (covered_spell_colors.saturating_mul(2_000)) / total_spell_colors;

    let all_colors_covered = land_colors.covers(required_all);
    let double_pips_supported = (0..5).all(|idx| {
        if max_pip_needed[idx] >= 2 {
            source_counts[idx] >= 2
        } else {
            true
        }
    });

    if all_colors_covered && double_pips_supported {
        score = score.saturating_add(200);
    } else if !double_pips_supported {
        score = score.saturating_sub(150);
    }

    let tapped_penalty = (tapped_land_count as u32).saturating_mul(100).min(400);
    score = score.saturating_sub(tapped_penalty).min(MAX_COLOR_BPS);

    let color_screw = !all_colors_covered;
    let summary = if color_screw {
        format!(
            "Missing color source(s): only {covered_spell_colors}/{total_spell_colors} spell color requirements covered."
        )
    } else if tapped_land_count > 0 {
        format!("All colors covered ({tapped_land_count} tapped land(s) may slow early turns).")
    } else {
        "All required spell colors are covered cleanly by untapped lands.".to_string()
    };

    (
        FactorScore {
            factor: FactorId::ColorCoverage,
            label: "Color Coverage".to_string(),
            score_bps: score,
            max_bps: MAX_COLOR_BPS,
            summary,
        },
        color_screw,
    )
}

fn score_curve(
    land_count: usize,
    spells: &[&HandCard],
    land_colors: ColorMask,
) -> (FactorScore, EarlyCurveFlags) {
    let effective_t1_mana = usize::from(land_count >= 1);
    let effective_t2_mana = land_count.min(2);
    let effective_t3_mana = land_count.min(3);

    let is_castable = |spell: &&HandCard, turn_mana: usize| -> bool {
        usize::from(spell.mana_value) <= turn_mana && land_colors.covers(spell.pips.color_mask())
    };

    let has_t1 = spells
        .iter()
        .any(|spell| spell.mana_value <= 1 && is_castable(spell, effective_t1_mana));
    let has_t2 = spells
        .iter()
        .any(|spell| spell.mana_value == 2 && is_castable(spell, effective_t2_mana))
        || spells
            .iter()
            .filter(|spell| spell.mana_value <= 2 && is_castable(spell, effective_t2_mana))
            .count()
            >= 2;
    let has_t3 = spells
        .iter()
        .any(|spell| spell.mana_value == 3 && is_castable(spell, effective_t3_mana))
        || spells
            .iter()
            .any(|spell| spell.mana_value <= 3 && is_castable(spell, effective_t3_mana) && has_t2);

    let flags = EarlyCurveFlags::new(has_t1, has_t2, has_t3);

    let mut score = 0u32;
    if has_t1 {
        score += 500;
    }
    if has_t2 {
        score += 750;
    }
    if has_t3 {
        score += 650;
    }
    if flags.count() >= 2 {
        score += 300;
    }

    let clunky_count = spells.iter().filter(|spell| spell.mana_value >= 5).count();
    let has_ramp = spells
        .iter()
        .any(|spell| spell.role.is_ramp() || spell.ramp_amount > 0);
    if clunky_count >= 3 && !has_ramp {
        score = score.saturating_sub(350);
    }

    score = score.min(MAX_CURVE_BPS);

    let summary = format!(
        "Early curve plays: T1={}, T2={}, T3={} ({}/3 turns active).",
        if has_t1 { "yes" } else { "no" },
        if has_t2 { "yes" } else { "no" },
        if has_t3 { "yes" } else { "no" },
        flags.count()
    );

    (
        FactorScore {
            factor: FactorId::CurvePlayability,
            label: "Curve (T1-T3)".to_string(),
            score_bps: score,
            max_bps: MAX_CURVE_BPS,
            summary,
        },
        flags,
    )
}

fn score_ramp(
    spells: &[&HandCard],
    land_colors: ColorMask,
    format: FormatKind,
) -> (FactorScore, usize) {
    let ramp_spells: Vec<&&HandCard> = spells
        .iter()
        .filter(|spell| spell.role.is_ramp() || spell.ramp_amount > 0)
        .collect();
    let ramp_count = ramp_spells.len();

    let castable_fast = ramp_spells
        .iter()
        .filter(|spell| spell.mana_value <= 2 && land_colors.covers(spell.pips.color_mask()))
        .count();
    let castable_mid = ramp_spells
        .iter()
        .filter(|spell| spell.mana_value == 3 && land_colors.covers(spell.pips.color_mask()))
        .count();

    let score = if castable_fast >= 1 || castable_fast + castable_mid >= 2 {
        MAX_RAMP_BPS
    } else if castable_mid >= 1 {
        800
    } else if ramp_count >= 1 {
        if matches!(format, FormatKind::Commander) {
            500
        } else {
            400
        }
    } else if matches!(format, FormatKind::Commander) {
        150
    } else {
        250
    };

    let summary = if ramp_count == 0 {
        "No mana acceleration in opening hand.".to_string()
    } else {
        format!("{ramp_count} ramp piece(s) accelerate your mana curve.")
    };

    (
        FactorScore {
            factor: FactorId::RampAcceleration,
            label: "Ramp / Acceleration".to_string(),
            score_bps: score.min(MAX_RAMP_BPS),
            max_bps: MAX_RAMP_BPS,
            summary,
        },
        ramp_count,
    )
}

fn score_interaction(spells: &[&HandCard], land_colors: ColorMask) -> (FactorScore, usize) {
    let interaction_spells: Vec<&&HandCard> = spells
        .iter()
        .filter(|spell| spell.role.is_interaction())
        .collect();
    let interaction_count = interaction_spells.len();

    let castable_early = interaction_spells
        .iter()
        .filter(|spell| spell.mana_value <= 3 && land_colors.covers(spell.pips.color_mask()))
        .count();
    let castable_any = interaction_spells
        .iter()
        .filter(|spell| land_colors.covers(spell.pips.color_mask()))
        .count();

    let score = if interaction_count >= 2 && castable_early >= 1 {
        MAX_INTERACTION_BPS
    } else if castable_early >= 1 {
        750
    } else if castable_any >= 1 {
        500
    } else if interaction_count >= 1 {
        300
    } else {
        200
    };

    let summary = if interaction_count == 0 {
        "No removal or counterplay in opening hand.".to_string()
    } else {
        format!("{interaction_count} interactive spell(s) available to answer threats.")
    };

    (
        FactorScore {
            factor: FactorId::InteractionPresence,
            label: "Interaction".to_string(),
            score_bps: score.min(MAX_INTERACTION_BPS),
            max_bps: MAX_INTERACTION_BPS,
            summary,
        },
        interaction_count,
    )
}

fn score_mulligan_context(context: &HandContext) -> FactorScore {
    let (score, summary) = match context.format {
        FormatKind::Commander => match context.mulligan_count {
            0 => (
                0,
                "First Commander mulligan is free (draw 7, bottom 0).".to_string(),
            ),
            1 => (
                200,
                "Free Commander mulligan used; keeping a solid 7 is rewarded.".to_string(),
            ),
            2 => (
                350,
                "Mulliganing to 6 cards; slightly lower bar to keep.".to_string(),
            ),
            _ => (
                600,
                "Deep mulligan; prioritize functional mana over perfection.".to_string(),
            ),
        },
        FormatKind::Constructed60 | FormatKind::Limited40 => match context.mulligan_count {
            0 => (
                200,
                "Opening 7 cards; plenty of room to ship weak hands.".to_string(),
            ),
            1 => (
                350,
                "Down 1 card (London mulligan to 6); keep workable hands.".to_string(),
            ),
            2 => (
                500,
                "Down 2 cards (London mulligan to 5); value early plays.".to_string(),
            ),
            _ => (
                600,
                "Deep mulligan; keep any hand with lands and a live play.".to_string(),
            ),
        },
    };

    FactorScore {
        factor: FactorId::MulliganContext,
        label: "Mulligan Context".to_string(),
        score_bps: score.min(MAX_MULLIGAN_BPS),
        max_bps: MAX_MULLIGAN_BPS,
        summary,
    }
}

const fn verdict_from_score(score_bps: u32) -> MulliganVerdict {
    if score_bps >= STRONG_KEEP_THRESHOLD_BPS {
        MulliganVerdict::StrongKeep
    } else if score_bps >= KEEP_THRESHOLD_BPS {
        MulliganVerdict::Keep
    } else if score_bps >= BORDERLINE_THRESHOLD_BPS {
        MulliganVerdict::Borderline
    } else {
        MulliganVerdict::Mulligan
    }
}

#[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
fn build_coaching_tip(
    verdict: MulliganVerdict,
    land_count: usize,
    hand_size: usize,
    color_screw: bool,
    early_curve: EarlyCurveFlags,
    ramp_count: usize,
    free_mulligan_available: bool,
    seat: SeatRole,
) -> String {
    if land_count == 0 {
        return "Zero lands! Send this hand back and look for 2-4 lands with early plays."
            .to_string();
    }
    if land_count == hand_size {
        return "All lands and no spells. Mulligan to find active threats and interaction."
            .to_string();
    }
    if color_screw {
        return "Your lands do not cover all spell colors in hand. Consider mulliganing unless you have fixing."
            .to_string();
    }
    if free_mulligan_available && matches!(verdict, MulliganVerdict::Borderline) {
        return "Borderline hand, and your first Commander mulligan is free - try drawing a fresh 7!"
            .to_string();
    }
    if free_mulligan_available && matches!(verdict, MulliganVerdict::Mulligan) {
        return "Weak opener with a free Commander mulligan available. Take a fresh 7 for free!"
            .to_string();
    }

    match verdict {
        MulliganVerdict::StrongKeep => {
            if ramp_count > 0 {
                "Snap keep! Balanced lands, strong early curve, and mana acceleration.".to_string()
            } else {
                "Snap keep! Healthy mana and reliable plays across your opening turns.".to_string()
            }
        }
        MulliganVerdict::Keep => {
            let seat_note = if matches!(seat, SeatRole::OnTheDraw) {
                " Drawing first gives you an extra card to smooth out turn 3."
            } else {
                ""
            };
            format!("Solid keep with a clear early plan.{seat_note}")
        }
        MulliganVerdict::Borderline => {
            if land_count == 1 {
                "Borderline 1-lander: only keep if you have cheap card draw or fast mana."
                    .to_string()
            } else if land_count >= 5 {
                "Land-heavy borderline hand: expect to flood unless the remaining spells are high impact."
                    .to_string()
            } else if early_curve.count() == 0 {
                "Balanced mana, but slow start. Keep only against slower matchups.".to_string()
            } else {
                "Playable but clunky hand. Weigh whether a 6-card hand improves your curve."
                    .to_string()
            }
        }
        MulliganVerdict::Mulligan => {
            if land_count >= hand_size.saturating_sub(1) {
                "Too many lands and not enough action. Mulligan for a balanced mix.".to_string()
            } else {
                "Low consistency hand. Mulliganing gives you a better shot at early plays."
                    .to_string()
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn score_card_keep_value(
    card: &HandCard,
    land_count: usize,
    land_colors: ColorMask,
    source_counts: [u8; 5],
    name_counts: &BTreeMap<&str, usize>,
    remaining: &[HandCard],
    format: FormatKind,
    protect_land: bool,
) -> (i32, String) {
    let copies = name_counts.get(card.name.as_str()).copied().unwrap_or(1);

    if card.is_land() {
        let mut value = 2_000i32;
        let mut rationale = "Keep land to maintain mana development".to_string();

        if protect_land {
            value += 10_000;
            rationale = "Protected land (2 or fewer lands remaining)".to_string();
        } else if land_count >= 4 {
            value -= 2_600;
            rationale = "Extra land beyond ideal count (4+ lands remaining)".to_string();
        } else if land_count == 3 {
            value += 300;
        }

        if card.land_tempo == LandTempo::Tapped && land_count >= 3 {
            value -= 500;
            rationale = "Enters-tapped extra land; bottom to keep faster mana".to_string();
        }

        // Protect sole source of a color needed by remaining spells.
        let sole_source_hits: usize = ManaColor::ALL
            .iter()
            .enumerate()
            .filter(|(idx, color)| {
                card.produces_colors.contains(**color)
                    && source_counts[*idx] == 1
                    && remaining
                        .iter()
                        .any(|other| !other.is_land() && other.pips.color_mask().contains(**color))
            })
            .count();

        if sole_source_hits > 0 {
            value += 4_000;
            rationale = "Sole mana source for a spell color in hand".to_string();
        } else if copies >= 2 && land_count >= 4 {
            value -= 400;
            rationale = "Duplicate extra land with color already covered".to_string();
        }

        return (value, rationale);
    }

    // Non-land spell scoring.
    let mut value = 1_000i32;
    let mut reasons: Vec<&str> = Vec::new();

    let required = card.pips.color_mask();
    let off_color = !required.is_empty() && !land_colors.covers(required);
    if off_color {
        value -= 3_500;
        reasons.push("off-color spell with no matching mana source");
    }

    // Curve weighting.
    match card.mana_value {
        0 | 1 => value += 900,
        2 => value += 700,
        3 => value += 200,
        4 => {
            value -= 800;
            reasons.push("mid-high mana value (4)");
        }
        5 => {
            value -= 1_600;
            reasons.push("high mana value (5)");
        }
        _ => {
            value -= 2_500;
            reasons.push("high mana value (6+)");
        }
    }

    // Duplicate penalties.
    if copies >= 2 && card.mana_value >= 4 {
        value -= 2_200;
        reasons.push("duplicate high-MV clunker");
    } else if copies >= 2 {
        value -= 700;
        reasons.push("duplicate card");
    }

    // Role bonuses.
    if card.role.is_ramp() || card.ramp_amount > 0 {
        if card.mana_value <= 2 {
            value += if matches!(format, FormatKind::Commander) {
                1_500
            } else {
                1_200
            };
        } else if card.mana_value == 3 {
            value += 700;
        }
    } else if card.role.is_interaction() && card.mana_value <= 3 {
        value += 650;
    } else if matches!(card.role, crate::types::CardRole::Draw) && card.mana_value <= 2 {
        value += 600;
    } else if matches!(card.role, crate::types::CardRole::Creature) && card.mana_value <= 2 {
        value += 500;
    }

    let rationale = if reasons.is_empty() {
        "Lowest early-turn impact compared to remaining cards".to_string()
    } else {
        let joined = reasons.join("; ");
        let mut chars = joined.chars();
        match chars.next() {
            Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
            None => joined,
        }
    };

    (value, rationale)
}
