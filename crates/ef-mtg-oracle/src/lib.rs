//! Headless universal MTG card layout model, Oracle-to-IR compiler, and 26 wild showcase cards.

pub mod compiler;
pub mod layouts;
pub mod showcase_cards;

pub use compiler::{
    AtomicCardEntry, AtomicCardsDoc, CompiledOracleCard, CoverageMetrics, OracleError, OracleIr,
    compile_oracle_text, ingest_atomic_cards_json,
};
pub use layouts::{
    CardFace, CardLayout, CopyOverlay, DayNightGlobal, FaceDownCharacteristics, FaceDownState,
    MutateStack, PhasingState, UniversalCardDef,
};
pub use showcase_cards::wild_showcase_catalog;
