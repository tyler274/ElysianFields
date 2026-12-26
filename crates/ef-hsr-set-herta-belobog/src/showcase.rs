//! Deck export helpers and deterministic showcase payload for the `HSS` and `BLB` packs.

use std::collections::BTreeMap;

use ef_design_workbench::{DesignBalanceReport, SpoilerPolicy, merge_design_packs};
use serde::{Deserialize, Serialize};

use crate::belobog::belobog_jarilo_pack;
use crate::herta_station::herta_space_station_pack;

/// Deterministic showcase snapshot covering both `HSS` and `BLB` design packs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HertaBelobogShowcase {
    /// Merged pack identifiers in deterministic sorted order.
    pub pack_ids: Vec<String>,
    /// Total distinct card blueprints across both packs.
    pub total_cards: usize,
    /// Total Commander precon decks validated.
    pub precon_count: usize,
    /// Total boss encounters validated.
    pub encounter_count: usize,
    /// Total Simulated Universe / Belobog relics validated.
    pub relic_count: usize,
    /// `true` iff merged validation passed with zero blocking errors.
    pub merge_valid: bool,
    /// Number of MTGA export lines per precon ID.
    pub mtga_line_counts: BTreeMap<String, usize>,
    /// Number of Moxfield export lines per precon ID.
    pub moxfield_line_counts: BTreeMap<String, usize>,
    /// Deterministic merged balance analytics report.
    pub balance_report: DesignBalanceReport,
    /// Rendered Markdown summary of the balance report.
    pub markdown_summary: String,
}

/// Exports both `HSS` and `BLB` Commander precons in canonical MTGA plain-text format,
/// keyed deterministically by `precon_id`.
#[must_use]
pub fn export_precons_mtga() -> BTreeMap<String, String> {
    let mut exports = BTreeMap::new();
    for pack in [herta_space_station_pack(), belobog_jarilo_pack()] {
        for precon in pack.precons {
            exports.insert(precon.precon_id.clone(), precon.export_mtga());
        }
    }
    exports
}

/// Exports both `HSS` and `BLB` Commander precons in canonical Moxfield plain-text format,
/// keyed deterministically by `precon_id`.
#[must_use]
pub fn export_precons_moxfield() -> BTreeMap<String, String> {
    let mut exports = BTreeMap::new();
    for pack in [herta_space_station_pack(), belobog_jarilo_pack()] {
        for precon in pack.precons {
            exports.insert(precon.precon_id.clone(), precon.export_moxfield());
        }
    }
    exports
}

/// Merges, validates, and summarizes both Herta Space Station (`HSS`) and
/// Jarilo-VI / Belobog (`BLB`) design packs into a deterministic showcase payload.
#[must_use]
pub fn showcase_herta_belobog_sets() -> HertaBelobogShowcase {
    let packs = vec![herta_space_station_pack(), belobog_jarilo_pack()];
    let policy = SpoilerPolicy::default();
    let merged = merge_design_packs(&packs, &policy)
        .expect("HSS and BLB packs must merge cleanly with zero collisions");

    let mtga_line_counts = export_precons_mtga()
        .into_iter()
        .map(|(k, v)| (k, v.lines().count()))
        .collect();
    let moxfield_line_counts = export_precons_moxfield()
        .into_iter()
        .map(|(k, v)| (k, v.lines().count()))
        .collect();
    let markdown_summary = merged.report.balance.to_markdown();

    HertaBelobogShowcase {
        pack_ids: merged.pack_ids,
        total_cards: merged.cards.len(),
        precon_count: merged.precons.len(),
        encounter_count: merged.encounters.len(),
        relic_count: merged.relics.len(),
        merge_valid: merged.report.is_valid,
        mtga_line_counts,
        moxfield_line_counts,
        balance_report: merged.report.balance,
        markdown_summary,
    }
}

/// Returns [`showcase_herta_belobog_sets`] serialized as deterministic pretty JSON.
#[must_use]
pub fn showcase_herta_belobog_sets_json() -> String {
    serde_json::to_string_pretty(&showcase_herta_belobog_sets())
        .expect("HSS/BLB showcase payload must serialize cleanly")
}
