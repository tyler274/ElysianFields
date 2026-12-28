//! Pure-integer GemCAD light-return and reverse-intaglio relief scoring,
//! bounded card upgrade power bonus mapping, and learned-design permanence
//! guards against extraction loss.
//!
//! Zero floating-point math, zero `unsafe`, zero `HashMap`/`HashSet`, zero
//! wall-clock/RNG access, zero new hash helpers, `wasm32`-clean, pure ASCII.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::permanence_and_bounds::{OPTICAL_SCORE_MAX_BPS, QualityTier, ReliefCarvingFace};

/// Maximum valid reverse-intaglio relief depth in micrometers (`2.500 mm`).
pub const MAX_REVERSE_INTAGLIO_RELIEF_UM: u32 = 2_500;

/// Maximum normalized GemCAD light-return score in basis points (`100.00%`).
pub const MAX_LIGHT_RETURN_BPS: u16 = OPTICAL_SCORE_MAX_BPS;

/// Maximum normalized combined GemCAD + intaglio score in basis points (`100.00%`).
pub const MAX_COMBINED_SCORE_BPS: u16 = OPTICAL_SCORE_MAX_BPS;

/// Maximum bounded card upgrade power bonus granted by gem scoring.
pub const MAX_CARD_UPGRADE_POWER_BONUS: u16 = 12;

/// Weight applied to GemCAD light-return score for reverse-intaglio cuts (`65.00%`).
pub const REVERSE_LIGHT_RETURN_WEIGHT_BPS: u32 = 6_500;

/// Weight applied to relief score for reverse-intaglio cuts (`35.00%`).
pub const REVERSE_RELIEF_WEIGHT_BPS: u32 = 3_500;

/// Weight applied to GemCAD light-return score for front-table intaglio cuts (`75.00%`).
pub const TABLE_LIGHT_RETURN_WEIGHT_BPS: u32 = 7_500;

/// Weight applied to relief score for front-table intaglio cuts (`25.00%`).
pub const TABLE_RELIEF_WEIGHT_BPS: u32 = 2_500;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const INTAGLIO_SCORING_KANI_HARNESS_COUNT: usize = 2;

/// Validation errors returned by GemCAD/intaglio scoring and permanence guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum IntaglioScoringError {
    /// GemCAD light-return score exceeded `0..=10_000` basis points.
    #[error("light-return score {bps} bps outside [0, {MAX_LIGHT_RETURN_BPS}]")]
    LightReturnOutOfRange { bps: u16 },
    /// Reverse-intaglio relief depth exceeded `0..=2_500` micrometers.
    #[error(
        "reverse-intaglio relief depth {depth_um} um outside [0, {MAX_REVERSE_INTAGLIO_RELIEF_UM}]"
    )]
    ReliefDepthOutOfRange { depth_um: u32 },
    /// Extraction settlement or vault mutation attempted to drop learned design bits.
    #[error("learned-design permanence violated; lost design mask bits: 0x{lost_bits:016x}")]
    LearnedDesignLossBlocked { lost_bits: u64 },
    /// Append-only set update attempted to delete a previously learned design ID.
    #[error("learned-design permanence violated; attempted to delete design id {design_id}")]
    LearnedDesignIdDeletionBlocked { design_id: u64 },
}

/// Pure-integer scoring input combining GemCAD light-return and intaglio relief depth.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct IntaglioUpgradeInput {
    /// Normalized GemCAD light-return score (`0..=10_000` bps).
    pub light_return_bps: u16,
    /// Carving relief depth in micrometers (`0..=2_500` um).
    pub reverse_intaglio_depth_um: u32,
    /// Carved surface orientation (front table or pavilion reverse).
    pub face: ReliefCarvingFace,
    /// Craftsmanship quality tier contributing bounded base bonus (`0..=4`).
    pub tier: QualityTier,
}

/// Deterministic output produced by [`score_intaglio_upgrade`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct IntaglioUpgradeScore {
    /// Validated GemCAD light-return component (`0..=10_000` bps).
    pub light_return_bps: u16,
    /// Normalized relief-depth component (`0..=10_000` bps).
    pub relief_score_bps: u16,
    /// Weighted combined score (`0..=10_000` bps).
    pub combined_score_bps: u16,
    /// Bounded monotone card upgrade power bonus (`0..=12`).
    pub card_power_bonus: u16,
    /// Carved surface orientation used for weighting.
    pub face: ReliefCarvingFace,
    /// Quality tier used for base bonus calculation.
    pub tier: QualityTier,
}

/// Terminal extraction outcome governing pending shard settlement only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtractionOutcomeKind {
    /// Safe extraction: pending shards bank permanently; learned designs persist.
    ExtractedSafe,
    /// Raid death: pending shards forfeit only; learned designs persist.
    EliminatedInRaid,
    /// Betrayal wipe: pending shards forfeit only; learned designs persist.
    BetrayedInRaid,
    /// Disconnect/abort: pending shards forfeit only; learned designs persist.
    AbortedDisconnect,
}

/// Extraction-safe player design and shard snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ExtractionDesignState {
    /// Append-only bitmask of permanently acquired GemCAD/intaglio designs.
    pub learned_design_mask: u64,
    /// Safely banked crafting shards (never reduced by extraction loss).
    pub banked_shards: u64,
    /// Volatile shards carried inside the current extraction run.
    pub pending_extraction_shards: u64,
    /// Cumulative volatile shards lost on failed extractions.
    pub forfeited_shards: u64,
}

impl ExtractionDesignState {
    /// Constructs a fresh state with acquired designs and no pending shards.
    #[must_use]
    pub const fn new(learned_design_mask: u64, banked_shards: u64) -> Self {
        Self {
            learned_design_mask,
            banked_shards,
            pending_extraction_shards: 0,
            forfeited_shards: 0,
        }
    }
}

/// Maps reverse-intaglio relief depth (`0..=2_500` um) linearly onto `0..=10_000` bps.
///
/// # Errors
///
/// Returns [`IntaglioScoringError::ReliefDepthOutOfRange`] when `depth_um > 2_500`.
pub const fn relief_depth_to_bps_pure(depth_um: u32) -> Result<u16, IntaglioScoringError> {
    if depth_um > MAX_REVERSE_INTAGLIO_RELIEF_UM {
        return Err(IntaglioScoringError::ReliefDepthOutOfRange { depth_um });
    }
    let bps = (depth_um as u64) * (OPTICAL_SCORE_MAX_BPS as u64)
        / (MAX_REVERSE_INTAGLIO_RELIEF_UM as u64);
    Ok(bps as u16)
}

/// Computes weighted pure-integer GemCAD light-return + relief score in `0..=10_000` bps.
///
/// # Errors
///
/// Returns [`IntaglioScoringError`] if `light_return_bps > 10_000` or `depth_um > 2_500`.
pub const fn compute_combined_intaglio_score_bps_pure(
    light_return_bps: u16,
    depth_um: u32,
    face: ReliefCarvingFace,
) -> Result<u16, IntaglioScoringError> {
    if light_return_bps > MAX_LIGHT_RETURN_BPS {
        return Err(IntaglioScoringError::LightReturnOutOfRange {
            bps: light_return_bps,
        });
    }
    let relief_bps = match relief_depth_to_bps_pure(depth_um) {
        Ok(val) => val,
        Err(err) => return Err(err),
    };
    let (light_w, relief_w) = match face {
        ReliefCarvingFace::PavilionReverse => {
            (REVERSE_LIGHT_RETURN_WEIGHT_BPS, REVERSE_RELIEF_WEIGHT_BPS)
        }
        ReliefCarvingFace::TableSurface => (TABLE_LIGHT_RETURN_WEIGHT_BPS, TABLE_RELIEF_WEIGHT_BPS),
    };
    let weighted = (light_return_bps as u32) * light_w + (relief_bps as u32) * relief_w;
    let combined = weighted / (OPTICAL_SCORE_MAX_BPS as u32);
    Ok(combined as u16)
}

/// Maps combined score (`0..=10_000` bps) and [`QualityTier`] to a bounded
/// card upgrade power bonus strictly within `0..=12`.
#[must_use]
pub const fn bounded_upgrade_power_bonus_pure(combined_score_bps: u16, tier: QualityTier) -> u16 {
    let clamped = if combined_score_bps > MAX_COMBINED_SCORE_BPS {
        MAX_COMBINED_SCORE_BPS
    } else {
        combined_score_bps
    };
    // 0..=8 from score + 0..=4 from tier = 0..=12 total.
    let score_bonus = clamped / 1_250;
    let tier_bonus = tier.base_power_bonus();
    let total = score_bonus + tier_bonus;
    if total > MAX_CARD_UPGRADE_POWER_BONUS {
        MAX_CARD_UPGRADE_POWER_BONUS
    } else {
        total
    }
}

/// Evaluates GemCAD light-return, reverse-intaglio relief score, and bounded
/// card upgrade power bonus in pure integer arithmetic.
///
/// # Errors
///
/// Returns [`IntaglioScoringError`] if either input metric exceeds its valid bound.
pub const fn score_intaglio_upgrade(
    input: IntaglioUpgradeInput,
) -> Result<IntaglioUpgradeScore, IntaglioScoringError> {
    if input.light_return_bps > MAX_LIGHT_RETURN_BPS {
        return Err(IntaglioScoringError::LightReturnOutOfRange {
            bps: input.light_return_bps,
        });
    }
    let relief_score_bps = match relief_depth_to_bps_pure(input.reverse_intaglio_depth_um) {
        Ok(val) => val,
        Err(err) => return Err(err),
    };
    let combined_score_bps = match compute_combined_intaglio_score_bps_pure(
        input.light_return_bps,
        input.reverse_intaglio_depth_um,
        input.face,
    ) {
        Ok(val) => val,
        Err(err) => return Err(err),
    };
    let card_power_bonus = bounded_upgrade_power_bonus_pure(combined_score_bps, input.tier);
    Ok(IntaglioUpgradeScore {
        light_return_bps: input.light_return_bps,
        relief_score_bps,
        combined_score_bps,
        card_power_bonus,
        face: input.face,
        tier: input.tier,
    })
}

/// Verifies that no previously learned design bit was removed between snapshots.
///
/// # Errors
///
/// Returns [`IntaglioScoringError::LearnedDesignLossBlocked`] if any bit set in
/// `before_mask` is cleared in `after_mask`.
pub const fn verify_learned_design_permanence_pure(
    before_mask: u64,
    after_mask: u64,
) -> Result<u64, IntaglioScoringError> {
    let lost_bits = before_mask & !after_mask;
    if lost_bits != 0 {
        return Err(IntaglioScoringError::LearnedDesignLossBlocked { lost_bits });
    }
    Ok(after_mask)
}

/// Applies an extraction outcome while unconditionally preserving every
/// learned GemCAD/intaglio design and every previously banked shard.
#[must_use]
pub const fn settle_extraction_preserving_designs_pure(
    state: ExtractionDesignState,
    outcome: ExtractionOutcomeKind,
) -> ExtractionDesignState {
    match outcome {
        ExtractionOutcomeKind::ExtractedSafe => ExtractionDesignState {
            learned_design_mask: state.learned_design_mask,
            banked_shards: state
                .banked_shards
                .saturating_add(state.pending_extraction_shards),
            pending_extraction_shards: 0,
            forfeited_shards: state.forfeited_shards,
        },
        ExtractionOutcomeKind::EliminatedInRaid
        | ExtractionOutcomeKind::BetrayedInRaid
        | ExtractionOutcomeKind::AbortedDisconnect => ExtractionDesignState {
            learned_design_mask: state.learned_design_mask,
            banked_shards: state.banked_shards,
            pending_extraction_shards: 0,
            forfeited_shards: state
                .forfeited_shards
                .saturating_add(state.pending_extraction_shards),
        },
    }
}

/// Validates an append-only learned-design ID transition rejecting any deletion.
///
/// # Errors
///
/// Returns [`IntaglioScoringError::LearnedDesignIdDeletionBlocked`] if any ID in
/// `before` is absent from `proposed_after`.
pub fn merge_learned_designs_append_only(
    before: &BTreeSet<u64>,
    proposed_after: &BTreeSet<u64>,
) -> Result<BTreeSet<u64>, IntaglioScoringError> {
    if let Some(&missing_id) = before.iter().find(|id| !proposed_after.contains(id)) {
        return Err(IntaglioScoringError::LearnedDesignIdDeletionBlocked {
            design_id: missing_id,
        });
    }
    Ok(proposed_after.clone())
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Unconditional proof (zero assumption escapes):
    /// invalid inputs fail closed; valid GemCAD + reverse-intaglio scores stay
    /// bounded within `0..=10_000` bps and `0..=MAX_CARD_UPGRADE_POWER_BONUS`,
    /// and never decrease when light-return or relief depth increases.
    #[kani::proof]
    fn proof_intaglio_scoring_bounded_and_monotone() {
        let light_a: u16 = kani::any();
        let depth_a: u32 = kani::any();
        let delta_light: u16 = kani::any();
        let delta_depth: u32 = kani::any();
        let tier_rank: u8 = kani::any();
        let is_reverse: bool = kani::any();
        let face = if is_reverse {
            ReliefCarvingFace::PavilionReverse
        } else {
            ReliefCarvingFace::TableSurface
        };
        let tier = QualityTier::from_rank(tier_rank);

        let score_a = score_intaglio_upgrade(IntaglioUpgradeInput {
            light_return_bps: light_a,
            reverse_intaglio_depth_um: depth_a,
            face,
            tier,
        });
        if light_a > MAX_LIGHT_RETURN_BPS {
            assert!(matches!(
                score_a,
                Err(IntaglioScoringError::LightReturnOutOfRange { .. })
            ));
        } else if depth_a > MAX_REVERSE_INTAGLIO_RELIEF_UM {
            assert!(matches!(
                score_a,
                Err(IntaglioScoringError::ReliefDepthOutOfRange { .. })
            ));
        } else {
            let sa = score_a.unwrap();
            assert!(sa.relief_score_bps <= MAX_COMBINED_SCORE_BPS);
            assert!(sa.combined_score_bps <= MAX_COMBINED_SCORE_BPS);
            assert!(sa.card_power_bonus <= MAX_CARD_UPGRADE_POWER_BONUS);

            let light_b = light_a.saturating_add(delta_light);
            let depth_b = depth_a.saturating_add(delta_depth);
            if light_b <= MAX_LIGHT_RETURN_BPS && depth_b <= MAX_REVERSE_INTAGLIO_RELIEF_UM {
                let sb = score_intaglio_upgrade(IntaglioUpgradeInput {
                    light_return_bps: light_b,
                    reverse_intaglio_depth_um: depth_b,
                    face,
                    tier,
                })
                .unwrap();
                assert!(sb.combined_score_bps >= sa.combined_score_bps);
                assert!(sb.card_power_bonus >= sa.card_power_bonus);
            }
        }
    }

    /// Unconditional proof (zero assumption escapes):
    /// no extraction outcome (including death, betrayal, or disconnect) can ever
    /// clear a learned design bit or reduce banked shards.
    #[kani::proof]
    fn proof_extraction_loss_never_removes_learned_designs() {
        let before = ExtractionDesignState {
            learned_design_mask: kani::any(),
            banked_shards: kani::any(),
            pending_extraction_shards: kani::any(),
            forfeited_shards: kani::any(),
        };
        let selector: u8 = kani::any();
        let outcome = match selector % 4 {
            0 => ExtractionOutcomeKind::ExtractedSafe,
            1 => ExtractionOutcomeKind::EliminatedInRaid,
            2 => ExtractionOutcomeKind::BetrayedInRaid,
            _ => ExtractionOutcomeKind::AbortedDisconnect,
        };
        let after = settle_extraction_preserving_designs_pure(before, outcome);
        assert!(
            verify_learned_design_permanence_pure(
                before.learned_design_mask,
                after.learned_design_mask
            )
            .is_ok()
        );
        assert!(after.learned_design_mask == before.learned_design_mask);
        assert!(after.banked_shards >= before.banked_shards);
        assert!(after.pending_extraction_shards == 0);
    }
}
