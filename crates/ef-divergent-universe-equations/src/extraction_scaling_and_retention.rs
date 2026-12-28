//! Bounded roguelike extraction run reward/hazard scaling equations and strict
//! failed-extraction isolation preserving unloseable starter decks, banked
//! stash, and append-only permanent learned GemCAD/Intaglio designs.
//!
//! Pure-integer, zero-Bevy, offline-only, `#![forbid(unsafe_code)]`,
//! `wasm32`-clean, and strictly pure ASCII. Reuses `ef_core::digest::fnv1a_64`.

use ef_core::digest::fnv1a_64;
use serde::{Deserialize, Serialize};

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const EXTRACTION_SAFETY_KANI_HARNESS_COUNT: usize = 2;

/// Base 1.0x multiplier in basis points (`10_000`).
pub const BASE_BPS: u32 = 10_000;

/// Hard upper bound on extraction reward multiplier (`50_000` == 5.00x).
pub const MAX_REWARD_MULTIPLIER_BPS: u32 = 50_000;

/// Hard upper bound on extraction hazard multiplier (`40_000` == 4.00x).
pub const MAX_HAZARD_MULTIPLIER_BPS: u32 = 40_000;

/// Maximum Ascension tier recognized by extraction scaling (`A20`).
pub const MAX_SCALING_ASCENSION: u8 = 20;

// ---------------------------------------------------------------------------
// 1. Bounded integer BPS reward & hazard scaling equations
// ---------------------------------------------------------------------------

/// Clamped reward and hazard scaling multipliers emitted for one extraction run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractionScalingResult {
    /// Clamped reward multiplier in `[10_000, MAX_REWARD_MULTIPLIER_BPS]`.
    pub reward_multiplier_bps: u32,
    /// Clamped hazard multiplier in `[10_000, MAX_HAZARD_MULTIPLIER_BPS]`.
    pub hazard_multiplier_bps: u32,
    /// Overflow-free scaled gem shard payout (`saturating_mul` bounded).
    pub scaled_reward_shards: u64,
}

/// Pure scalar bounded scaling calculation preventing exponential overflow
/// across arbitrary Ascension tiers, equation synergy stacks, and run depth.
#[must_use]
pub const fn compute_extraction_scaling(
    ascension_level: u8,
    equation_stacks: u16,
    depth_stage: u16,
    base_shards: u64,
) -> ExtractionScalingResult {
    let asc = if ascension_level > MAX_SCALING_ASCENSION {
        MAX_SCALING_ASCENSION as u32
    } else {
        ascension_level as u32
    };
    let eq_capped = if equation_stacks > 12 {
        12_u32
    } else {
        equation_stacks as u32
    };
    let depth_capped = if depth_stage > 20 {
        20_u32
    } else {
        depth_stage as u32
    };

    // Linear-plus-synergy bounded ramp (never exponential -> zero overflow risk).
    let raw_reward_bps = BASE_BPS
        .saturating_add(asc.saturating_mul(1_250))
        .saturating_add(eq_capped.saturating_mul(900))
        .saturating_add(depth_capped.saturating_mul(500));
    let reward_multiplier_bps = if raw_reward_bps > MAX_REWARD_MULTIPLIER_BPS {
        MAX_REWARD_MULTIPLIER_BPS
    } else {
        raw_reward_bps
    };

    let raw_hazard_bps = BASE_BPS
        .saturating_add(asc.saturating_mul(1_100))
        .saturating_add(depth_capped.saturating_mul(450));
    let hazard_multiplier_bps = if raw_hazard_bps > MAX_HAZARD_MULTIPLIER_BPS {
        MAX_HAZARD_MULTIPLIER_BPS
    } else {
        raw_hazard_bps
    };

    let scaled_u128 =
        (base_shards as u128).saturating_mul(reward_multiplier_bps as u128) / (BASE_BPS as u128);
    let scaled_reward_shards = if scaled_u128 > u64::MAX as u128 {
        u64::MAX
    } else {
        scaled_u128 as u64
    };

    ExtractionScalingResult {
        reward_multiplier_bps,
        hazard_multiplier_bps,
        scaled_reward_shards,
    }
}

// ---------------------------------------------------------------------------
// 2. Strict failed-extraction isolation & permanent design retention
// ---------------------------------------------------------------------------

/// Terminal outcome of an extraction run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtractionOutcomeKind {
    /// Player extracted cleanly: pending raid materials and bonus shards bank.
    Extracted,
    /// Player fell during extraction: pending raid materials forfeit only.
    Failed,
    /// Rival betrayed the truce: pending raid materials forfeit only.
    Betrayed,
}

/// Persistent vault + raid-satchel scalar ledger used by zero-escape Kani proofs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractionCarryoverLedger {
    /// Unloseable starter deck count (strictly non-decreasing; never forfeited).
    pub starter_decks_count: u32,
    /// Append-only bitset of permanently learned GemCAD/Intaglio designs (never shrinks).
    pub learned_design_mask: u64,
    /// Safely banked extraction materials (never forfeited).
    pub banked_materials: u64,
    /// Safely banked gem shards (never forfeited).
    pub banked_gem_shards: u64,
    /// Unbanked pending raid-satchel materials currently at risk.
    pub pending_raid_materials: u64,
    /// Cumulative pending raid materials forfeited across failed/betrayed runs.
    pub forfeited_raid_materials: u64,
    /// Count of successful extractions completed.
    pub extracted_runs: u32,
    /// Count of failed or betrayed runs survived with starters/designs intact.
    pub failed_runs: u32,
}

impl ExtractionCarryoverLedger {
    /// Initializes a fresh ledger protecting `starter_decks_count` starter decks.
    #[must_use]
    pub const fn new(starter_decks_count: u32) -> Self {
        Self {
            starter_decks_count,
            learned_design_mask: 0,
            banked_materials: 0,
            banked_gem_shards: 0,
            pending_raid_materials: 0,
            forfeited_raid_materials: 0,
            extracted_runs: 0,
            failed_runs: 0,
        }
    }

    /// Number of distinct permanently learned gem designs (`learned_design_mask.count_ones()`).
    #[must_use]
    pub const fn learned_design_count(&self) -> u32 {
        self.learned_design_mask.count_ones()
    }

    /// Permanently learns design slot `design_slot` (`0..64`, strictly append-only).
    #[must_use]
    pub const fn with_learned_design(self, design_slot: u8) -> Self {
        let bit = if design_slot < 64 {
            1_u64 << design_slot
        } else {
            0
        };
        Self {
            learned_design_mask: self.learned_design_mask | bit,
            ..self
        }
    }

    /// Deterministic 16-hex FNV-1a digest reusing `ef_core::digest::fnv1a_64`.
    #[must_use]
    pub fn digest_hex(&self) -> String {
        let buf = format!(
            "EXT-LEDGER:{}:{:016x}:{}:{}:{}:{}:{}:{}",
            self.starter_decks_count,
            self.learned_design_mask,
            self.banked_materials,
            self.banked_gem_shards,
            self.pending_raid_materials,
            self.forfeited_raid_materials,
            self.extracted_runs,
            self.failed_runs
        );
        format!("{:016x}", fnv1a_64(buf.as_bytes()))
    }
}

/// Settles one extraction run without ever risking starter decks, banked stash,
/// or permanently learned GemCAD/Intaglio designs.
#[must_use]
pub const fn settle_extraction_outcome(
    ledger: ExtractionCarryoverLedger,
    outcome: ExtractionOutcomeKind,
    payout_shards: u64,
) -> ExtractionCarryoverLedger {
    match outcome {
        ExtractionOutcomeKind::Extracted => ExtractionCarryoverLedger {
            starter_decks_count: ledger.starter_decks_count,
            learned_design_mask: ledger.learned_design_mask,
            banked_materials: ledger
                .banked_materials
                .saturating_add(ledger.pending_raid_materials),
            banked_gem_shards: ledger.banked_gem_shards.saturating_add(payout_shards),
            pending_raid_materials: 0,
            forfeited_raid_materials: ledger.forfeited_raid_materials,
            extracted_runs: ledger.extracted_runs.saturating_add(1),
            failed_runs: ledger.failed_runs,
        },
        ExtractionOutcomeKind::Failed | ExtractionOutcomeKind::Betrayed => {
            ExtractionCarryoverLedger {
                starter_decks_count: ledger.starter_decks_count,
                learned_design_mask: ledger.learned_design_mask,
                banked_materials: ledger.banked_materials,
                banked_gem_shards: ledger.banked_gem_shards,
                pending_raid_materials: 0,
                forfeited_raid_materials: ledger
                    .forfeited_raid_materials
                    .saturating_add(ledger.pending_raid_materials),
                extracted_runs: ledger.extracted_runs,
                failed_runs: ledger.failed_runs.saturating_add(1),
            }
        }
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Zero-escape proof: failed/betrayed extraction preserves starter decks,
    /// banked stash, and permanently learned gem designs unconditionally.
    #[kani::proof]
    fn proof_failed_extraction_preserves_starters_and_designs() {
        let starters: u32 = kani::any();
        let learned: u64 = kani::any();
        let banked_mat: u64 = kani::any();
        let banked_shards: u64 = kani::any();
        let pending: u64 = kani::any();
        let forfeited: u64 = kani::any();
        let payout: u64 = kani::any();
        let betrayed: bool = kani::any();

        let before = ExtractionCarryoverLedger {
            starter_decks_count: starters,
            learned_design_mask: learned,
            banked_materials: banked_mat,
            banked_gem_shards: banked_shards,
            pending_raid_materials: pending,
            forfeited_raid_materials: forfeited,
            extracted_runs: 0,
            failed_runs: 0,
        };
        let outcome = if betrayed {
            ExtractionOutcomeKind::Betrayed
        } else {
            ExtractionOutcomeKind::Failed
        };
        let after = settle_extraction_outcome(before, outcome, payout);
        assert_eq!(after.starter_decks_count, before.starter_decks_count);
        assert_eq!(after.learned_design_mask, before.learned_design_mask);
        assert_eq!(after.banked_materials, before.banked_materials);
        assert_eq!(after.banked_gem_shards, before.banked_gem_shards);
        assert_eq!(after.pending_raid_materials, 0);
    }

    /// Zero-escape proof: scaled reward and hazard multipliers never overflow hard caps.
    #[kani::proof]
    fn proof_scaled_reward_multiplier_never_overflows_cap() {
        let asc: u8 = kani::any();
        let eq_stacks: u16 = kani::any();
        let depth: u16 = kani::any();
        let base_shards: u64 = kani::any();
        let res = compute_extraction_scaling(asc, eq_stacks, depth, base_shards);
        assert!(res.reward_multiplier_bps >= BASE_BPS);
        assert!(res.reward_multiplier_bps <= MAX_REWARD_MULTIPLIER_BPS);
        assert!(res.hazard_multiplier_bps >= BASE_BPS);
        assert!(res.hazard_multiplier_bps <= MAX_HAZARD_MULTIPLIER_BPS);
    }
}
