//! Headless HSR extended MTG mechanics and playable planetary card sets.
//!
//! Couples strictly to `ef-mtg-rules` with zero rendering or windowing dependencies.

pub mod mechanics;
pub mod sets;

pub use mechanics::{
    BossPhaseSaga, BossPhaseSpec, BreakOutcome, BreakState, CardRarity, CardRole,
    DEFAULT_BREAK_STUN_TURNS, ElementalType, HsrMechanicError, HsrSetCode, PathIdentity,
    ToughnessBar, UltimateGauge,
};
pub use sets::{HsrCardSpec, full_catalog, hss_set, jarilo_set, penacony_designated_commanders};
