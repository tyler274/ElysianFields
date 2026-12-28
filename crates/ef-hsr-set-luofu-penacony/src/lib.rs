//! Playable Xianzhou Luofu (`XLF`) and Penacony (`PNC`) expansion packs built on
//! `ef-design-workbench`, each shipping 28 distinct card blueprints, a validated
//! 100-card Commander precon, a 3-phase boss encounter, and 4 Roguelike relics.

#![forbid(unsafe_code)]

mod helpers;
pub mod penacony;
pub mod set_collector_number_and_rarity_bounds;
pub mod xianzhou_luofu;

use ef_design_workbench::{DesignBalanceReport, DesignPack, SpoilerPolicy, merge_design_packs};
use serde::{Deserialize, Serialize};

pub use penacony::{
    PENACONY_PACK_ID, PENACONY_PRECON_ID, PENACONY_SET_CODE, penacony_reverie_pack,
};
pub use set_collector_number_and_rarity_bounds::{
    LUOFU_PENACONY_PACK_CARD_COUNT, MAX_SET_COLLECTOR_SIZE, RarityDistribution,
    SET_BOUNDS_KANI_HARNESS_COUNT, SetBoundsError, clamp_set_size_pure,
    parse_collector_number_ascii, validate_collector_number_pure,
    validate_pack_collector_and_rarity,
};
pub use xianzhou_luofu::{
    XIANZHOU_LUOFU_PACK_ID, XIANZHOU_LUOFU_PRECON_ID, XIANZHOU_LUOFU_SET_CODE, xianzhou_luofu_pack,
};

/// Returns both modular design packs (`XLF` and `PNC`) in canonical order.
#[must_use]
pub fn all_luofu_penacony_packs() -> Vec<DesignPack> {
    vec![xianzhou_luofu_pack(), penacony_reverie_pack()]
}

/// Exports every precon from both packs in MTGA plain-text decklist format as `(precon_id, text)`.
#[must_use]
pub fn export_precons_mtga() -> Vec<(String, String)> {
    all_luofu_penacony_packs()
        .into_iter()
        .flat_map(|pack| pack.precons)
        .map(|precon| {
            let text = precon.export_mtga();
            (precon.precon_id, text)
        })
        .collect()
}

/// Exports every precon from both packs in Moxfield plain-text format as `(precon_id, text)`.
#[must_use]
pub fn export_precons_moxfield() -> Vec<(String, String)> {
    all_luofu_penacony_packs()
        .into_iter()
        .flat_map(|pack| pack.precons)
        .map(|precon| {
            let text = precon.export_moxfield();
            (precon.precon_id, text)
        })
        .collect()
}

/// Deterministic summary snapshot covering merged `XLF` + `PNC` validation and analytics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LuofuPenaconyShowcase {
    /// Merged pack identifiers in sorted order.
    pub pack_ids: Vec<String>,
    /// Total distinct card blueprints across both packs.
    pub total_cards: usize,
    /// Total preconstructed Commander decks across both packs.
    pub total_precons: usize,
    /// Total multi-phase boss encounters across both packs.
    pub total_encounters: usize,
    /// Total Roguelike relics across both packs.
    pub total_relics: usize,
    /// `true` iff both packs merge cleanly with zero blocking validation errors.
    pub merge_valid: bool,
    /// `true` iff every precon passed 100-card Commander legality checks.
    pub all_precons_legal: bool,
    /// Deterministic merged balance report.
    pub balance_report: DesignBalanceReport,
    /// Rendered Markdown balance summary.
    pub markdown_summary: String,
    /// MTGA export line counts keyed by `precon_id`.
    pub mtga_line_counts: Vec<(String, usize)>,
}

/// Runs merged validation, balance analytics, and precon exports across `XLF` and `PNC`.
#[must_use]
pub fn showcase_luofu_penacony_sets() -> LuofuPenaconyShowcase {
    let packs = all_luofu_penacony_packs();
    let policy = SpoilerPolicy {
        max_allowed_book: 4,
        custom_blocked_terms: Vec::new(),
        enforce_clean_room: true,
    };
    let merged = merge_design_packs(&packs, &policy)
        .expect("Xianzhou Luofu and Penacony packs must merge without collisions");
    let all_precons_legal = merged.report.precon_reports.iter().all(|p| p.is_legal);
    let mtga_line_counts = merged
        .precons
        .iter()
        .map(|p| (p.precon_id.clone(), p.export_mtga().lines().count()))
        .collect();
    let markdown_summary = merged.report.balance.to_markdown();

    LuofuPenaconyShowcase {
        pack_ids: merged.pack_ids,
        total_cards: merged.cards.len(),
        total_precons: merged.precons.len(),
        total_encounters: merged.encounters.len(),
        total_relics: merged.relics.len(),
        merge_valid: merged.report.is_valid,
        all_precons_legal,
        balance_report: merged.report.balance,
        markdown_summary,
        mtga_line_counts,
    }
}
