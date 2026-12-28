//! Bounded pip-to-source mana ratio scoring, deterministic Commander mana-curve
//! gap auditing, and lapidary gem-upgrade priority ranking (`0..=10_000` bps).
//!
//! Pure integer math, zero `unsafe`, zero unordered maps, zero wall-clock APIs,
//! zero PRNG, zero floats, `wasm32`-clean, and 100% pure ASCII.

use serde::{Deserialize, Serialize};

use crate::digest::Fnv1a64;
use crate::lapidary_and_ante_advisor::{
    ADVISOR_BPS_SCALE, ColorPipDemand, GemCutTier, IntaglioVariant,
};

/// Number of deterministic mana-value curve buckets (`0, 1, 2, 3, 4, 5, 6, 7+`).
pub const CURVE_BUCKET_COUNT: usize = 8;

/// Maximum deck size cap used for Commander curve bucket validation.
pub const MAX_CURVE_CARD_COUNT: u16 = 100;

/// Default Commander non-land mana-curve target counts across buckets `0..=7+`.
pub const DEFAULT_COMMANDER_CURVE_TARGETS: [u16; CURVE_BUCKET_COUNT] = [2, 8, 16, 16, 12, 6, 3, 2];

/// Maximum engraving headroom bonus contribution in basis points (`5_500`).
const MAX_INTAGLIO_BONUS_BPS: u16 = 5_500;

/// Commander slot priority bonus in basis points.
const COMMANDER_PRIORITY_BONUS_BPS: u32 = 1_500;

/// Count of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const MANA_CURVE_GEM_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Pure-integer pip-to-source coverage ratio in `0..=10_000` bps with a safe
/// zero-source floor (no division by zero).
///
/// - When `pip_count == 0`, returns `10_000` (no demand, trivially satisfied).
/// - When `source_count == 0` and `pip_count > 0`, returns `0`.
/// - Otherwise returns `min(10_000, source_count * 10_000 / pip_count)`.
#[must_use]
pub const fn pip_to_source_ratio_bps_pure(pip_count: u32, source_count: u32) -> u16 {
    if pip_count == 0 {
        return ADVISOR_BPS_SCALE;
    }
    if source_count == 0 {
        return 0;
    }
    let scaled = (source_count as u128) * (ADVISOR_BPS_SCALE as u128);
    let ratio = scaled / (pip_count as u128);
    if ratio >= (ADVISOR_BPS_SCALE as u128) {
        ADVISOR_BPS_SCALE
    } else {
        ratio as u16
    }
}

/// Maps any mana value onto a valid curve bucket index in `0..CURVE_BUCKET_COUNT`.
#[must_use]
pub const fn curve_bucket_index_pure(mana_value: u32) -> usize {
    let max_idx = (CURVE_BUCKET_COUNT - 1) as u32;
    if mana_value >= max_idx {
        CURVE_BUCKET_COUNT - 1
    } else {
        mana_value as usize
    }
}

/// Returns the non-negative deficit (`max(0, target - actual)`) for one curve bucket.
#[must_use]
pub const fn curve_gap_deficit_pure(actual: u16, target: u16) -> u16 {
    target.saturating_sub(actual)
}

/// Computes overall mana-curve health in `0..=10_000` bps from actual vs target bucket counts.
#[must_use]
pub const fn score_curve_health_bps_pure(
    actual: &[u16; CURVE_BUCKET_COUNT],
    target: &[u16; CURVE_BUCKET_COUNT],
) -> u16 {
    let mut total_target: u128 = 0;
    let mut total_deficit: u128 = 0;
    let mut i = 0;
    while i < CURVE_BUCKET_COUNT {
        let t = target[i];
        let a = actual[i];
        total_target += t as u128;
        total_deficit += t.saturating_sub(a) as u128;
        i += 1;
    }
    if total_target == 0 {
        return ADVISOR_BPS_SCALE;
    }
    let covered = total_target.saturating_sub(total_deficit);
    let score = (covered * (ADVISOR_BPS_SCALE as u128)) / total_target;
    if score >= (ADVISOR_BPS_SCALE as u128) {
        ADVISOR_BPS_SCALE
    } else {
        score as u16
    }
}

/// Computes a bounded lapidary gem-upgrade priority score in `0..=10_000` bps.
///
/// Returns `0` when the slot is already at `GemCutTier::PeakOptical` and
/// `IntaglioVariant::EssexCrystal`.
#[must_use]
pub const fn gem_upgrade_priority_bps_pure(
    cut_tier: GemCutTier,
    intaglio: IntaglioVariant,
    is_commander: bool,
    deck_role_weight_bps: u16,
) -> u16 {
    if cut_tier.next_upgrade().is_none() && intaglio.next_upgrade().is_none() {
        return 0;
    }

    let cut_headroom = (ADVISOR_BPS_SCALE.saturating_sub(cut_tier.score_bps())) as u32;
    let intaglio_headroom =
        (MAX_INTAGLIO_BONUS_BPS.saturating_sub(intaglio.bonus_bps()) / 2) as u32;
    let clamped_role = if deck_role_weight_bps > ADVISOR_BPS_SCALE {
        ADVISOR_BPS_SCALE as u32
    } else {
        deck_role_weight_bps as u32
    };
    let commander_bonus = if is_commander {
        COMMANDER_PRIORITY_BONUS_BPS
    } else {
        0
    };

    // Weighted pure-integer blend clamped to 0..=10_000 bps.
    let raw =
        (cut_headroom * 45 + intaglio_headroom * 20 + clamped_role * 35) / 100 + commander_bonus;
    if raw >= (ADVISOR_BPS_SCALE as u32) {
        ADVISOR_BPS_SCALE
    } else {
        raw as u16
    }
}

/// Per-color pip-to-source coverage entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipSourceRatioEntry {
    pub color: char,
    pub pip_count: u32,
    pub source_count: u32,
    pub ratio_bps: u16,
    pub needs_source_fix: bool,
}

/// Audits pip-to-source coverage ratios across all supplied colors.
#[must_use]
pub fn audit_pip_to_source_ratios(demands: &[ColorPipDemand]) -> Vec<PipSourceRatioEntry> {
    demands
        .iter()
        .map(|d| {
            let ratio_bps = pip_to_source_ratio_bps_pure(d.pip_count, d.source_count);
            let needs_source_fix = d.pip_count > 0 && ratio_bps < 5_000;
            PipSourceRatioEntry {
                color: d.color,
                pip_count: d.pip_count,
                source_count: d.source_count,
                ratio_bps,
                needs_source_fix,
            }
        })
        .collect()
}

/// Per-bucket mana-curve audit row (`bucket_mv = 7` represents `7+`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurveBucketAudit {
    pub bucket_mv: u8,
    pub actual_count: u16,
    pub target_count: u16,
    pub deficit: u16,
    pub surplus: u16,
}

/// Full deterministic mana-curve gap audit summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaCurveGapReport {
    pub buckets: [CurveBucketAudit; CURVE_BUCKET_COUNT],
    pub total_cards_counted: u16,
    pub total_deficit: u16,
    pub within_deck_cap: bool,
    pub curve_health_bps: u16,
    pub digest: u64,
}

/// Aggregates raw spell mana values into bounded curve buckets (`0..=7+`).
#[must_use]
pub fn bucket_mana_values(mana_values: &[u32]) -> [u16; CURVE_BUCKET_COUNT] {
    let mut counts = [0u16; CURVE_BUCKET_COUNT];
    for &mv in mana_values {
        let idx = curve_bucket_index_pure(mv);
        counts[idx] = counts[idx].saturating_add(1);
    }
    counts
}

/// Evaluates mana-curve deficits, surpluses, health score (`0..=10_000` bps),
/// and deterministic FNV-1a digest.
#[must_use]
pub fn evaluate_mana_curve_gaps(
    mana_values: &[u32],
    targets: [u16; CURVE_BUCKET_COUNT],
) -> ManaCurveGapReport {
    let actual = bucket_mana_values(mana_values);
    let mut buckets = [CurveBucketAudit {
        bucket_mv: 0,
        actual_count: 0,
        target_count: 0,
        deficit: 0,
        surplus: 0,
    }; CURVE_BUCKET_COUNT];

    let mut total_cards_counted: u16 = 0;
    let mut total_deficit: u16 = 0;
    let mut hasher = Fnv1a64::new();
    hasher.write_str("mana-curve-gap-report-v1");

    for (i, slot) in buckets.iter_mut().enumerate() {
        let a = actual[i];
        let t = targets[i];
        let deficit = curve_gap_deficit_pure(a, t);
        let surplus = a.saturating_sub(t);
        *slot = CurveBucketAudit {
            bucket_mv: i as u8,
            actual_count: a,
            target_count: t,
            deficit,
            surplus,
        };
        total_cards_counted = total_cards_counted.saturating_add(a);
        total_deficit = total_deficit.saturating_add(deficit);
        hasher.write_u64(i as u64);
        hasher.write_u64(a as u64);
        hasher.write_u64(t as u64);
    }

    let curve_health_bps = score_curve_health_bps_pure(&actual, &targets);
    let within_deck_cap = total_cards_counted <= MAX_CURVE_CARD_COUNT;
    hasher.write_u64(curve_health_bps as u64);

    ManaCurveGapReport {
        buckets,
        total_cards_counted,
        total_deficit,
        within_deck_cap,
        curve_health_bps,
        digest: hasher.finish(),
    }
}

/// Candidate slot supplied to [`rank_gem_upgrade_priorities`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GemUpgradeCandidate {
    pub slot_id: String,
    pub card_name: String,
    pub cut_tier: GemCutTier,
    pub intaglio: IntaglioVariant,
    pub is_commander: bool,
    pub deck_role_weight_bps: u16,
}

/// Ranked gem-upgrade recommendation entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankedGemUpgrade {
    pub slot_id: String,
    pub card_name: String,
    pub next_cut: Option<GemCutTier>,
    pub next_intaglio: Option<IntaglioVariant>,
    pub priority_bps: u16,
    pub estimated_cut_cost_shards: u32,
}

/// Scores and deterministically ranks candidate slots for lapidary gem upgrades.
///
/// Fully maxed slots (`PeakOptical` + `EssexCrystal`) are omitted. Remaining slots
/// sort by `priority_bps` descending, then `slot_id` ascending.
#[must_use]
pub fn rank_gem_upgrade_priorities(candidates: &[GemUpgradeCandidate]) -> Vec<RankedGemUpgrade> {
    let mut ranked: Vec<RankedGemUpgrade> = candidates
        .iter()
        .filter_map(|c| {
            let next_cut = c.cut_tier.next_upgrade();
            let next_intaglio = c.intaglio.next_upgrade();
            if next_cut.is_none() && next_intaglio.is_none() {
                return None;
            }
            let priority_bps = gem_upgrade_priority_bps_pure(
                c.cut_tier,
                c.intaglio,
                c.is_commander,
                c.deck_role_weight_bps,
            );
            let estimated_cut_cost_shards = next_cut.map_or(0, GemCutTier::shard_cost);
            Some(RankedGemUpgrade {
                slot_id: c.slot_id.clone(),
                card_name: c.card_name.clone(),
                next_cut,
                next_intaglio,
                priority_bps,
                estimated_cut_cost_shards,
            })
        })
        .collect();

    ranked.sort_by(|a, b| {
        b.priority_bps
            .cmp(&a.priority_bps)
            .then_with(|| a.slot_id.cmp(&b.slot_id))
    });
    ranked
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally that pip-to-source ratio, bucket indexing, and mana-curve
    /// health scoring never panic or overflow and stay strictly bounded.
    #[kani::proof]
    fn proof_pip_ratio_and_curve_health_bounded() {
        let pips: u32 = kani::any();
        let sources: u32 = kani::any();
        let ratio = pip_to_source_ratio_bps_pure(pips, sources);
        assert!(ratio <= ADVISOR_BPS_SCALE);
        if pips == 0 {
            assert!(ratio == ADVISOR_BPS_SCALE);
        } else if sources == 0 {
            assert!(ratio == 0);
        }

        let mv: u32 = kani::any();
        assert!(curve_bucket_index_pure(mv) < CURVE_BUCKET_COUNT);

        let actual: [u16; CURVE_BUCKET_COUNT] = kani::any();
        let target: [u16; CURVE_BUCKET_COUNT] = kani::any();
        let health = score_curve_health_bps_pure(&actual, &target);
        assert!(health <= ADVISOR_BPS_SCALE);
    }

    /// Proves unconditionally that `gem_upgrade_priority_bps_pure` stays within
    /// `0..=10_000` bps and returns `0` when a slot is fully maxed.
    #[kani::proof]
    fn proof_gem_upgrade_priority_bounded_and_peak_zero() {
        let cut_idx: u8 = kani::any();
        let int_idx: u8 = kani::any();
        let is_commander: bool = kani::any();
        let role_weight: u16 = kani::any();

        let cut = match cut_idx % 5 {
            0 => GemCutTier::Unsocketed,
            1 => GemCutTier::Rough,
            2 => GemCutTier::Standard,
            3 => GemCutTier::Ideal,
            _ => GemCutTier::PeakOptical,
        };
        let intaglio = match int_idx % 4 {
            0 => IntaglioVariant::None,
            1 => IntaglioVariant::FrontTable,
            2 => IntaglioVariant::ReversePavilion,
            _ => IntaglioVariant::EssexCrystal,
        };

        let score = gem_upgrade_priority_bps_pure(cut, intaglio, is_commander, role_weight);
        assert!(score <= ADVISOR_BPS_SCALE);
        if cut == GemCutTier::PeakOptical && intaglio == IntaglioVariant::EssexCrystal {
            assert!(score == 0);
        }
    }
}
