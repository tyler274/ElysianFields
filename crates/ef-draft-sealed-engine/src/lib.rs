//! 8-player Booster Draft, 6-pack Sealed Pool, and HSR Planar Set Draft simulation
//! with deterministic 15-card booster collation, L-R-L passing, wheeled-card tracking,
//! signal-reading and hate-drafting AI seats, pick timer, and Limited deck export.
//!
//! Pure, deterministic, `serde`-serializable, `#![forbid(unsafe_code)]`, and `wasm32`-clean.

#![forbid(unsafe_code)]

pub mod commander_draft_cube;
pub mod draft;
pub mod error;
pub mod pack;
pub mod pod_pick_and_pool_conservation;
pub mod report;
pub mod sealed;

pub use commander_draft_cube::{
    COMMANDER_DRAFT_SEATS, COMMANDER_LEGENDARY_SLOTS_PER_PACK, COMMANDER_LIMITED_MIN_DECK_SIZE,
    COMMANDER_MAX_LIMITED_COMMANDERS, COMMANDER_PACK_SIZE, COMMANDER_PACKS_PER_SEAT,
    COMMANDER_PICKS_PER_TURN, COMMANDER_POD_TOTAL_CARDS, COMMANDER_SEALED_PACK_COUNT,
    COMMANDER_SEALED_POOL_SIZE, CommanderBotProfile, CommanderDraftEngine, CommanderDraftFormat,
    CommanderDraftPhase, CommanderDraftSeat, CommanderDraftSummary, CommanderPack,
    CommanderPickRecommendation, CommanderPickRecord, CommanderSealedPool, ExtractionPackReward,
    HsrPlanarCube, build_hsr_planar_cube, build_singleton_cube_from_pool,
    compute_extraction_gem_rewards, generate_commander_packs, generate_commander_sealed_pool,
    is_eligible_limited_commander,
};
pub use draft::{
    BoosterDraftEngine, BotStrategy, DEFAULT_DRAFT_SEATS, DEFAULT_PACK_SIZE,
    DEFAULT_PACKS_PER_SEAT, DEFAULT_PICK_TIMER_SECONDS, DEFAULT_PICKS_PER_SEAT,
    DEFAULT_POD_TOTAL_CARDS, DraftConfig, DraftPhase, DraftSeatState, DraftSummary, PassDirection,
    PickRecord, PickTimerState, SeatSignalTracker, WheelEvent,
};
pub use error::DraftEngineError;
pub use pack::{
    BoosterPack, CardPool, CollationPolicy, ColorMask, DraftCardInstance, DraftCardTemplate,
    DraftColor, MYTHIC_ODDS_DENOMINATOR, PACK_COMMON_SLOTS, PACK_LAND_WILDCARD_SLOTS,
    PACK_RARE_MYTHIC_SLOTS, PACK_UNCOMMON_SLOTS, PackGenerator, PackSlot, PoolSource,
    STANDARD_PACK_SIZE,
};
pub use pod_pick_and_pool_conservation::{
    DraftRingGuard, POD_POOL_CONSERVATION_KANI_HARNESS_COUNT, PodConservationError,
    SealedPoolCounts, SealedPoolGuard, move_sealed_card_pure, pass_target_seat_pure,
    step_draft_pick_pure, validate_sealed_pool_counts_pure,
};
pub use report::{
    DraftSealedReport, run_draft_sealed_showcase, run_draft_sealed_showcase_json,
    try_run_draft_sealed_showcase,
};
pub use sealed::{
    BasicLandSuggestion, SEALED_MIN_DECK_SIZE, SEALED_PACK_COUNT, SEALED_POOL_SIZE,
    SEALED_RECOMMENDED_LANDS, SEALED_RECOMMENDED_NONLANDS, SealedDeckBuild, SealedPool,
    build_recommended_sealed_deck, generate_sealed_pool, generate_standard_sealed_pool,
    suggest_basic_lands, validate_sealed_deck,
};
