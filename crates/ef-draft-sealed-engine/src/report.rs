//! Deterministic showcase runner for 8-player Booster Draft, 6-pack Sealed Pool,
//! HSR Planar Set Draft, and MTG archetype pack collation.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::draft::{BoosterDraftEngine, DraftConfig, PassDirection};
use crate::error::DraftEngineError;
use crate::pack::{CardPool, CollationPolicy, DraftColor, PackGenerator};
use crate::sealed::{
    SEALED_PACK_COUNT, build_recommended_sealed_deck, generate_standard_sealed_pool,
};

const SHOWCASE_SEED: u64 = 0x5EED_D4AF_7000_0001;
const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

/// Complete deterministic showcase summary across Draft, Sealed, and HSR planar sets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftSealedReport {
    /// Master seed driving the showcase run.
    pub seed: u64,
    /// Total cards drafted in the primary 8-player Booster Draft (`360`).
    pub total_pod_cards: usize,
    /// Number of seats in the primary draft pod (`8`).
    pub seat_count: usize,
    /// Number of packs opened per seat (`3`).
    pub packs_per_seat: usize,
    /// Number of cards per booster pack (`15`).
    pub pack_size: usize,
    /// Pass direction sequence across rounds (`[Left, Right, Left]`).
    pub pass_directions: Vec<PassDirection>,
    /// Total entries recorded in the pick log (`360`).
    pub draft_pick_count: usize,
    /// Number of wheeled picks detected across the pod.
    pub wheeled_card_count: usize,
    /// Number of hate-draft picks performed by bots.
    pub hate_draft_count: usize,
    /// Unique card instance UIDs observed across all 8 seats (`360`).
    pub unique_uid_count: usize,
    /// Duplicate card instance UIDs observed (always `0`).
    pub duplicate_uid_count: usize,
    /// Whether every drafted seat produced a legal 40-card Limited deck.
    pub draft_all_seats_legal: bool,
    /// Mainboard sizes for each of the 8 drafted decks.
    pub draft_deck_sizes: Vec<usize>,
    /// Number of packs opened for the Sealed Pool (`6`).
    pub sealed_pack_count: usize,
    /// Number of cards opened in the Sealed Pool (`90`).
    pub sealed_pool_size: usize,
    /// Mainboard card count for the built Sealed deck (`40`).
    pub sealed_deck_size: usize,
    /// Auto-suggested basic lands added to the Sealed deck.
    pub sealed_basic_land_count: u32,
    /// Whether the Sealed deck passed `DeckFormat::Limited40` validation.
    pub sealed_deck_legal: bool,
    /// Primary colors selected for the Sealed deck.
    pub sealed_primary_colors: Vec<DraftColor>,
    /// Label for the HSR planar expansion draft pool.
    pub hsr_planar_pool_label: String,
    /// Total cards drafted in the HSR planar expansion 8p draft (`360`).
    pub hsr_planar_draft_cards: usize,
    /// Whether all 8 seats in the HSR planar expansion draft built legal decks.
    pub hsr_planar_all_legal: bool,
    /// Card count in the verified MTG archetype sample pack (`15`).
    pub mtg_archetype_pack_cards: usize,
    /// Deterministic FNV-1a digest summarizing the showcase report.
    pub report_hash: u64,
}

/// Runs the full deterministic Draft & Sealed showcase.
#[must_use]
pub fn run_draft_sealed_showcase() -> DraftSealedReport {
    try_run_draft_sealed_showcase().expect("deterministic draft/sealed showcase should succeed")
}

/// Fallible counterpart to [`run_draft_sealed_showcase`] returning typed errors.
pub fn try_run_draft_sealed_showcase() -> Result<DraftSealedReport, DraftEngineError> {
    // 1. Primary 8-player Booster Draft on the unified HSR combined catalog (416+ cards).
    let combined_pool = CardPool::from_hsr_combined();
    let config = DraftConfig::standard_8p(SHOWCASE_SEED);
    let mut engine = BoosterDraftEngine::new(combined_pool.clone(), config)?;
    let summary = engine.run_full_draft()?;

    let mut seen_uids = BTreeSet::new();
    let mut duplicate_uid_count = 0usize;
    let mut draft_deck_sizes = Vec::with_capacity(summary.seat_count);
    let mut draft_all_seats_legal = true;

    for seat in 0..summary.seat_count {
        for card in engine.seat_pool(seat)? {
            if !seen_uids.insert(card.uid) {
                duplicate_uid_count += 1;
            }
        }
        let build = engine.build_seat_deck(seat)?;
        draft_deck_sizes.push(build.legality.mainboard_count);
        draft_all_seats_legal &= build.legality.is_legal;
    }

    // 2. Standard 6-pack 90-card Sealed Pool + legal 40-card build.
    let sealed_catalog = combined_pool.to_catalog_snapshot()?;
    let sealed = generate_standard_sealed_pool(combined_pool, SHOWCASE_SEED ^ 0xA5A5_5A5A)?;
    let sealed_build = build_recommended_sealed_deck(&sealed, &sealed_catalog)?;

    // 3. HSR Planar Expansion 8-player draft (BLB / XZA / AMC / AEC).
    let planar_pool = CardPool::from_hsr_planar_expansion();
    let hsr_planar_pool_label = planar_pool.label.clone();
    let mut planar_engine =
        BoosterDraftEngine::new(planar_pool, DraftConfig::standard_8p(SHOWCASE_SEED + 7))?;
    let planar_summary = planar_engine.run_full_draft()?;
    let mut hsr_planar_all_legal = true;
    for seat in 0..planar_summary.seat_count {
        let build = planar_engine.build_seat_deck(seat)?;
        hsr_planar_all_legal &= build.legality.is_legal;
    }

    // 4. MTG staples + 23-layout archetype pack collation verification.
    let mtg_pool = CardPool::from_mtg_archetypes();
    let mut mtg_gen = PackGenerator::new(
        SHOWCASE_SEED + 19,
        mtg_pool,
        CollationPolicy::FallbackFromPool,
    );
    let mtg_pack = mtg_gen.generate_pack(0, 0, 0)?;

    let report_hash = compute_report_hash(
        SHOWCASE_SEED,
        summary.total_cards_drafted,
        summary.wheeled_card_count,
        summary.hate_draft_count,
        sealed.len(),
        sealed_build.legality.mainboard_count,
        planar_summary.total_cards_drafted,
        mtg_pack.len(),
    );

    Ok(DraftSealedReport {
        seed: SHOWCASE_SEED,
        total_pod_cards: summary.total_cards_drafted,
        seat_count: summary.seat_count,
        packs_per_seat: summary.packs_per_seat,
        pack_size: summary.pack_size,
        pass_directions: summary.pass_directions,
        draft_pick_count: summary.pick_log_len,
        wheeled_card_count: summary.wheeled_card_count,
        hate_draft_count: summary.hate_draft_count,
        unique_uid_count: seen_uids.len(),
        duplicate_uid_count,
        draft_all_seats_legal,
        draft_deck_sizes,
        sealed_pack_count: SEALED_PACK_COUNT,
        sealed_pool_size: sealed.len(),
        sealed_deck_size: sealed_build.legality.mainboard_count,
        sealed_basic_land_count: sealed_build.suggested_basics.total(),
        sealed_deck_legal: sealed_build.legality.is_legal,
        sealed_primary_colors: sealed_build.primary_colors,
        hsr_planar_pool_label,
        hsr_planar_draft_cards: planar_summary.total_cards_drafted,
        hsr_planar_all_legal,
        mtg_archetype_pack_cards: mtg_pack.len(),
        report_hash,
    })
}

/// Runs [`run_draft_sealed_showcase`] and returns its pretty-printed JSON payload.
#[must_use]
pub fn run_draft_sealed_showcase_json() -> String {
    let report = run_draft_sealed_showcase();
    serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".to_owned())
}

#[expect(
    clippy::too_many_arguments,
    reason = "flat deterministic FNV-1a digest inputs"
)]
fn compute_report_hash(
    seed: u64,
    total_pod_cards: usize,
    wheeled: usize,
    hate: usize,
    sealed_pool: usize,
    sealed_deck: usize,
    planar_cards: usize,
    mtg_pack: usize,
) -> u64 {
    let mut hash = FNV_OFFSET_BASIS;
    for value in [
        seed,
        total_pod_cards as u64,
        wheeled as u64,
        hate as u64,
        sealed_pool as u64,
        sealed_deck as u64,
        planar_cards as u64,
        mtg_pack as u64,
    ] {
        for byte in value.to_le_bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(FNV_PRIME);
        }
    }
    hash
}
