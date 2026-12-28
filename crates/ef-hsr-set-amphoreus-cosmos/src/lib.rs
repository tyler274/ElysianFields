//! Modular design-pack expansion crate for **Amphoreus** (`AMP`) and
//! **Cosmic Paths & Astral Express** (`COS`).
//!
//! Exports two conflict-free, balance-validated [`DesignPack`] manifests built on
//! `ef-design-workbench`, each containing 28 card blueprints, a validated 100-card
//! Commander precon, a 3-phase boss encounter, and 4 Roguelike relics/equations.

#![forbid(unsafe_code)]

mod amphoreus;
mod builders;
mod cosmos;
pub mod set_collector_number_and_rarity_bounds;

use std::collections::BTreeMap;

use ef_design_workbench::{DesignBalanceReport, DesignPack, SpoilerPolicy, merge_design_packs};
use serde::{Deserialize, Serialize};

pub use amphoreus::{
    AMPHOREUS_PACK_ID, AMPHOREUS_PRECON_ID, AMPHOREUS_SET_CODE, amphoreus_flamechase_pack,
};
pub use cosmos::{
    COSMIC_PATHS_PACK_ID, COSMIC_PATHS_PRECON_ID, COSMIC_PATHS_SET_CODE, cosmic_paths_pack,
};
pub use set_collector_number_and_rarity_bounds::{
    GOVERNED_SET_CODES, MAX_SET_SIZE, MIN_SET_SIZE, RarityDistribution, SetCollectorBoundError,
    SetRarityTier, validate_collector_number_in_bounds_pure, validate_rarity_distribution_pure,
    validate_sequential_collector_numbers_pure, validate_set_rarity_summary_pure,
};

/// Deterministic showcase snapshot covering both `AMP` and `COS` design packs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AmphoreusCosmosShowcase {
    /// Set codes included in this showcase (`["AMP", "COS"]`).
    pub set_codes: Vec<String>,
    /// Number of cards authored in the `AMP` pack.
    pub amphoreus_card_count: usize,
    /// Number of cards authored in the `COS` pack.
    pub cosmic_paths_card_count: usize,
    /// Total cards across both merged packs.
    pub merged_card_count: usize,
    /// Total precon decks validated.
    pub precon_count: usize,
    /// Total boss encounters validated.
    pub encounter_count: usize,
    /// Total Roguelike relics and equations validated.
    pub relic_count: usize,
    /// `true` iff merged pack validation emitted zero blocking errors.
    pub merge_valid: bool,
    /// Number of validation warnings emitted across both packs.
    pub warning_count: usize,
    /// Deterministic balance analytics report across both packs.
    pub balance_report: DesignBalanceReport,
    /// MTGA export line counts keyed by `precon_id`.
    pub mtga_export_lines: BTreeMap<String, usize>,
    /// Moxfield export line counts keyed by `precon_id`.
    pub moxfield_export_lines: BTreeMap<String, usize>,
    /// Rendered Markdown summary of the balance report.
    pub markdown_summary: String,
}

/// Exports MTGA plain-text decklists for all `AMP` and `COS` Commander precons,
/// keyed by `precon_id`.
#[must_use]
pub fn export_precons_mtga() -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for pack in [amphoreus_flamechase_pack(), cosmic_paths_pack()] {
        for precon in &pack.precons {
            out.insert(precon.precon_id.clone(), precon.export_mtga());
        }
    }
    out
}

/// Exports Moxfield plain-text decklists for all `AMP` and `COS` Commander precons,
/// keyed by `precon_id`.
#[must_use]
pub fn export_precons_moxfield() -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for pack in [amphoreus_flamechase_pack(), cosmic_paths_pack()] {
        for precon in &pack.precons {
            out.insert(precon.precon_id.clone(), precon.export_moxfield());
        }
    }
    out
}

/// Returns both packs merged into a deterministic showcase summary.
#[must_use]
pub fn showcase_amphoreus_cosmos_sets() -> AmphoreusCosmosShowcase {
    let amp = amphoreus_flamechase_pack();
    let cos = cosmic_paths_pack();
    let amphoreus_card_count = amp.cards.len();
    let cosmic_paths_card_count = cos.cards.len();
    let set_codes = vec![amp.header.set_code.clone(), cos.header.set_code.clone()];
    let packs: Vec<DesignPack> = vec![amp, cos];
    let policy = SpoilerPolicy::default();
    let merged = merge_design_packs(&packs, &policy)
        .expect("built-in AMP and COS design packs must merge without collisions");

    let mut mtga_export_lines = BTreeMap::new();
    let mut moxfield_export_lines = BTreeMap::new();
    for precon in &merged.precons {
        mtga_export_lines.insert(
            precon.precon_id.clone(),
            precon.export_mtga().lines().count(),
        );
        moxfield_export_lines.insert(
            precon.precon_id.clone(),
            precon.export_moxfield().lines().count(),
        );
    }

    let warning_count = merged.report.issues.len();
    let markdown_summary = merged.report.balance.to_markdown();

    AmphoreusCosmosShowcase {
        set_codes,
        amphoreus_card_count,
        cosmic_paths_card_count,
        merged_card_count: merged.cards.len(),
        precon_count: merged.precons.len(),
        encounter_count: merged.encounters.len(),
        relic_count: merged.relics.len(),
        merge_valid: merged.report.is_valid,
        warning_count,
        balance_report: merged.report.balance,
        mtga_export_lines,
        moxfield_export_lines,
        markdown_summary,
    }
}

/// Returns [`showcase_amphoreus_cosmos_sets`] serialized as deterministic pretty JSON.
#[must_use]
pub fn showcase_amphoreus_cosmos_sets_json() -> String {
    serde_json::to_string_pretty(&showcase_amphoreus_cosmos_sets())
        .expect("showcase payload must serialize cleanly")
}
