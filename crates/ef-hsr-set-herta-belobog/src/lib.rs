//! Conflict-free modular card sets, 100-card Commander precons, multi-phase
//! boss encounters, and Simulated Universe relics for Herta Space Station (`HSS`)
//! and Jarilo-VI / Belobog (`BLB`).

#![forbid(unsafe_code)]

pub mod belobog;
mod helpers;
pub mod herta_station;
pub mod showcase;

pub use belobog::belobog_jarilo_pack;
pub use herta_station::herta_space_station_pack;
pub use showcase::{
    HertaBelobogShowcase, export_precons_moxfield, export_precons_mtga,
    showcase_herta_belobog_sets, showcase_herta_belobog_sets_json,
};
