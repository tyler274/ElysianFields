//! Every-MTG-card (28k+) greedy set-cover multiplayer Commander pod generator,
//! pairwise `t=2` interaction covering array, and monotonic coverage ratchet.
//!
//! Pure-Rust, deterministic, `serde`-serializable, `#![forbid(unsafe_code)]`, and
//! `wasm32`-clean. Reuses `ef-mtg-catalog-scale`, `ef-mtg-corpus`,
//! `ef-mtg-tournament`, `ef-mtg-full-rules-audit`, and `ef-qa-corpus-extended`.

#![forbid(unsafe_code)]

pub mod commander_parity;
pub mod corpus_index_and_batch_bounds;
pub mod error;
pub mod pairwise;
pub mod ratchet;
pub mod report;
pub mod set_cover;

pub use commander_parity::{
    ArchetypeParityCase, ArchetypeParitySuiteReport, CommanderParityReport,
    CommanderTaxSuiteReport, LayerCycleParityCase, LayerCycleSuiteReport,
    MAX_VERIFIED_SUBGAME_DEPTH, MIN_COMMANDER_ARCHETYPES, SubgameDepthParityCase,
    SubgameDepthSuiteReport, run_28_archetype_differential_suite, run_commander_parity_report,
    run_commander_parity_report_json, run_cr613_layer_cycle_parity, run_cr727_depth_1_to_4_parity,
    run_cr903_commander_tax_parity,
};
pub use corpus_index_and_batch_bounds::{
    CORPUS_BOUNDS_KANI_HARNESS_COUNT, CorpusIndexBoundsError, CorpusPageSlice,
    MAX_CORPUS_BATCH_LEN, clamp_corpus_page_pure, corpus_coverage_bps_pure,
    effective_batch_limit_pure, validate_unique_corpus_batch,
};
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
    CommanderArchetypePair, CommanderDeckSlot, MAX_SET_COVER_CARD_COUNT, MechanicFamily,
    PodSummary, PoliticalMode, SeatOrder, SetCoverConfig, SetCoverPod, SetCoverReport,
    UncoveredCardDiagnostic, build_catalog_entries_from_scale, build_commander_set_cover,
    classify_mechanic_families, verify_set_cover_legality,
};
