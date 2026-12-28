//! Conflict-free modular card sets, 100-card Commander precons, multi-phase
//! boss encounters, and Simulated Universe relics for Herta Space Station (`HSS`)
//! and Jarilo-VI / Belobog (`BLB`).

#![forbid(unsafe_code)]

pub mod belobog;
mod helpers;
pub mod herta_station;
pub mod set_collector_number_and_rarity_bounds;
pub mod showcase;

pub use belobog::belobog_jarilo_pack;
pub use herta_station::herta_space_station_pack;
pub use set_collector_number_and_rarity_bounds::{
    BPS_SCALE, CollectorBoundsError, MAX_SET_COLLECTOR_SIZE, RarityDistribution,
    SET_BOUNDS_KANI_HARNESS_COUNT, contains_no_gated_v4_token_pure, parse_collector_number_pure,
    rarity_share_bps_pure, validate_collector_number_in_bounds_pure,
    validate_sequential_collector_numbers, validate_sequential_collector_strings,
};
pub use showcase::{
    HertaBelobogShowcase, export_precons_moxfield, export_precons_mtga,
    showcase_herta_belobog_sets, showcase_herta_belobog_sets_json,
};
