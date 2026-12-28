//! Deterministic Commander and roguelike QA soak harness.

#![forbid(unsafe_code)]

pub mod commander_soak;
pub mod roguelike_soak;
pub mod soak_duration_and_conservation_bounds;

pub use commander_soak::{
    CommanderSoakConfig, CommanderSoakReport, MAX_COMMANDER_SOAK_GAMES, run_commander_soak,
};
pub use roguelike_soak::{
    MAX_ROGUELIKE_SOAK_RUNS, RoguelikeSoakConfig, RoguelikeSoakReport, run_roguelike_soak,
};
pub use soak_duration_and_conservation_bounds::{
    DEFAULT_SOAK_TICKS, MAX_SOAK_TICKS, MIN_SOAK_TICKS, QA_SOAK_BOUNDS_KANI_HARNESS_COUNT,
    SOAK_BPS_SCALE, SoakBoundsError, SoakOutcomeAccounting, check_soak_outcome_conservation_pure,
    clamp_soak_ticks_pure, pass_rate_bps_pure, validate_soak_release_gate_pure,
    validate_soak_ticks_pure,
};

use ef_hsr_sets::full_catalog;
use ef_mtg_cards::evergreen_staples;
use serde::{Deserialize, Serialize};

/// Expected count of preloaded evergreen MTG/Commander staples.
const EXPECTED_STAPLE_CARDS: usize = 16;

/// Expected count of cards in the built-in HSR playable catalog.
const EXPECTED_HSR_CARDS: usize = 37;

/// Combined summary produced by [`run_full_soak_suite`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FullSoakSummary {
    /// Results of the multi-game 4-player Commander soak pass.
    pub commander: CommanderSoakReport,
    /// Results of the multi-run 3-plane Roguelike and Currency Wars soak pass.
    pub roguelike: RoguelikeSoakReport,
    /// Number of evergreen MTG/Commander staple blueprints audited.
    pub staple_cards_checked: usize,
    /// Number of HSR catalog cards audited for integrity and spoiler hygiene.
    pub hsr_cards_checked: usize,
    /// Total invariant violations across Commander, Roguelike, and card catalog checks.
    pub total_violations: usize,
}

/// Runs the full deterministic QA soak suite across Commander pods, Roguelike/Currency Wars runs,
/// and static card catalogs.
#[must_use]
pub fn run_full_soak_suite(
    commander_cfg: &CommanderSoakConfig,
    roguelike_cfg: &RoguelikeSoakConfig,
) -> FullSoakSummary {
    let commander = run_commander_soak(commander_cfg);
    let roguelike = run_roguelike_soak(roguelike_cfg);

    let (staple_cards_checked, staple_violations) = audit_staple_catalog();
    let (hsr_cards_checked, hsr_violations) = audit_hsr_catalog();

    let total_violations = commander
        .invariant_violations
        .len()
        .saturating_add(roguelike.invariant_violations.len())
        .saturating_add(staple_violations)
        .saturating_add(hsr_violations);

    FullSoakSummary {
        commander,
        roguelike,
        staple_cards_checked,
        hsr_cards_checked,
        total_violations,
    }
}

fn audit_staple_catalog() -> (usize, usize) {
    let registry = evergreen_staples();
    let count = registry.len();
    let mut violations = 0usize;

    if count != EXPECTED_STAPLE_CARDS {
        violations += 1;
    }

    for card in registry.all() {
        if card.id.as_str().is_empty() || card.name.is_empty() {
            violations += 1;
        }
    }

    (count, violations)
}

fn audit_hsr_catalog() -> (usize, usize) {
    let catalog = full_catalog();
    let count = catalog.len();
    let mut violations = 0usize;

    if count != EXPECTED_HSR_CARDS {
        violations += 1;
    }

    // Assembled from fragments to avoid embedding restricted early-volume terms directly.
    let restricted_lower = ["ni", "hi", "lux"].concat();

    for card in &catalog {
        if card.id.as_str().is_empty() || card.name.is_empty() {
            violations += 1;
        }
        let Ok(serialized) = serde_json::to_string(card) else {
            violations += 1;
            continue;
        };
        if serialized.to_ascii_lowercase().contains(&restricted_lower) {
            violations += 1;
        }
    }

    (count, violations)
}

/// Deterministic 64-bit FNV-1a hasher used to fingerprint soak outcomes.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Fnv1a(u64);

impl Fnv1a {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    pub(crate) fn new(seed: u64) -> Self {
        let mut hasher = Self(Self::OFFSET_BASIS);
        hasher.write_u64(seed);
        hasher
    }

    pub(crate) fn write_bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(Self::PRIME);
        }
    }

    pub(crate) fn write_u8(&mut self, value: u8) {
        self.write_bytes(&[value]);
    }

    pub(crate) fn write_u32(&mut self, value: u32) {
        self.write_bytes(&value.to_le_bytes());
    }

    pub(crate) fn write_u64(&mut self, value: u64) {
        self.write_bytes(&value.to_le_bytes());
    }

    pub(crate) fn write_usize(&mut self, value: usize) {
        self.write_u64(value as u64);
    }

    pub(crate) fn write_str(&mut self, value: &str) {
        self.write_usize(value.len());
        self.write_bytes(value.as_bytes());
    }

    pub(crate) const fn finish(self) -> u64 {
        self.0
    }
}

/// Deterministic SplitMix64 mixing function for deriving per-iteration seeds.
pub(crate) const fn mix_seed(base_seed: u64, index: u64) -> u64 {
    let mut z = base_seed.wrapping_add(index.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}
