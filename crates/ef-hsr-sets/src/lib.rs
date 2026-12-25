//! Headless HSR extended MTG mechanics and playable planetary card sets.
//!
//! Couples strictly to `ef-mtg-rules` with zero rendering or windowing dependencies.

pub mod mechanics;
pub mod penacony_draft;
pub mod penacony_full;
pub mod sets;

pub use mechanics::{
    BossPhaseSaga, BossPhaseSpec, BreakOutcome, BreakState, CardRarity, CardRole,
    DEFAULT_BREAK_STUN_TURNS, ElementalType, HsrMechanicError, HsrSetCode, PathIdentity,
    ToughnessBar, UltimateGauge,
};
pub use penacony_draft::{
    DraftConfig, DraftError, DraftPodReport, DraftSeatResult, PENACONY_DRAFT_DECK_SIZE,
    PENACONY_DRAFT_LEFTOVER_CARDS, PENACONY_DRAFT_PACK_COUNT, PENACONY_DRAFT_PACK_SIZE,
    PENACONY_DRAFT_PICKS_PER_TURN, PENACONY_DRAFT_SEAT_COUNT, simulate_penacony_draft,
    simulate_penacony_draft_with_config,
};
pub use penacony_full::{
    CardAssetDescriptor, CardFrameTheme, PENACONY_FACE_COUNT, PENACONY_SET_SIZE,
    PenaconyCardRecord, PenaconySetStats, RarityColorBreakdown, Summon3dArchetype,
    penacony_full_set, penacony_set_stats,
};
pub use sets::{HsrCardSpec, full_catalog, hss_set, jarilo_set, penacony_designated_commanders};
