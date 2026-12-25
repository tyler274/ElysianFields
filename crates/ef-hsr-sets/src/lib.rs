//! Headless HSR extended MTG mechanics and playable planetary card sets.
//!
//! Couples strictly to `ef-mtg-rules` with zero rendering or windowing dependencies.

pub mod hss;
pub mod jvi;
pub mod mechanics;
pub mod penacony_draft;
pub mod penacony_full;
pub mod penacony_set2;
pub mod planar_catalogs;
pub mod sets;

pub use hss::{HERTA_SPACE_STATION_SET_SIZE, herta_space_station_set};
pub use jvi::{JARILO_VI_SET_SIZE, jarilo_vi_set};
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
pub use penacony_set2::{
    PENACONY_SET2_SIZE, PlanarSetId, penacony_set2, penacony_set2_designated_commanders,
};
pub use planar_catalogs::{
    ALL_HSR_RECORDS_SIZE, AMPHOREUS_SET_SIZE, PLANAR_EXPANSION_SIZE, PlanarExpansionStats,
    XIANZHOU_LUOFU_SET_SIZE, all_hsr_card_records, all_planar_expansion_records, amphoreus_set,
    planar_expansion_stats, records_for_planar_set, xianzhou_luofu_set,
};
pub use sets::{HsrCardSpec, full_catalog, hss_set, jarilo_set, penacony_designated_commanders};
