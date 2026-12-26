//! Every-MTG-card (28k+) greedy set-cover multiplayer Commander pod generator,
//! pairwise `t=2` interaction covering array, and monotonic coverage ratchet.
//!
//! Pure-Rust, deterministic, `serde`-serializable, `#![forbid(unsafe_code)]`, and
//! `wasm32`-clean. Reuses `ef-mtg-catalog-scale`, `ef-mtg-corpus`,
//! `ef-mtg-tournament`, `ef-mtg-full-rules-audit`, and `ef-qa-corpus-extended`.

#![forbid(unsafe_code)]

pub mod error;
pub mod pairwise;
pub mod ratchet;
pub mod report;
pub mod set_cover;

pub use error::FullCorpusError;
pub use pairwise::{
    COMMANDER_ARCHETYPE_PAIR_COUNT, MECHANIC_FAMILY_COUNT, POLITICAL_MODE_COUNT, PairwiseCase,
    PairwiseCoverageReport, PairwiseCoverageVerification, PairwiseFactor, PairwiseInteraction,
    SEAT_ORDER_COUNT, TOTAL_EXPECTED_PAIRS, generate_pairwise_t2_cases,
    generate_pairwise_t2_report, verify_pairwise_t2_coverage,
};
pub use ratchet::{
    BPS_SCALE, COMMITTED_COMMANDER_RATCHET_JSON, CommanderCorpusRatchet,
    CommanderRatchetCheckResult, CommanderRatchetMetrics, enforce_commander_ratchet,
    evaluate_commander_ratchet, load_committed_commander_ratchet, parse_commander_ratchet_json,
    ratio_bps,
};
pub use report::{
    FullCardCommanderCorpusReport, run_full_card_commander_corpus_showcase,
    run_full_card_commander_corpus_showcase_json,
};
pub use set_cover::{
    ALL_LAYOUT_KEYS, ALL_MECHANIC_FAMILIES, COMMANDER_POD_SEATS, CatalogCardEntry, ColorMask,
    CommanderArchetypePair, CommanderDeckSlot, MechanicFamily, PodSummary, PoliticalMode,
    SeatOrder, SetCoverConfig, SetCoverPod, SetCoverReport, UncoveredCardDiagnostic,
    build_catalog_entries_from_scale, build_commander_set_cover, classify_mechanic_families,
    verify_set_cover_legality,
};
