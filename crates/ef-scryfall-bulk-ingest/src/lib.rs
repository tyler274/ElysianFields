//! Offline Scryfall Bulk JSON and MTGJSON `AtomicCards` ingestor, compact JSONL index,
//! multi-face alias resolver, fuzzy typo recovery, and `ef-format-ruleset-engine` catalog bridge.

#![forbid(unsafe_code)]

pub mod bulk_ingest_chunk_and_schema_bounds;
pub mod index;
pub mod normalize;
pub mod parser;
pub mod showcase;
pub mod types;

pub use bulk_ingest_chunk_and_schema_bounds::{
    DEFAULT_SCRYFALL_CHUNK_SIZE, MAX_SCRYFALL_CHUNK_SIZE, MIN_SCRYFALL_CHUNK_SIZE,
    SCRYFALL_BOUNDS_KANI_HARNESS_COUNT, ScryfallBoundsError, ScryfallCursorSlice,
    ScryfallIngestAccounting, clamp_scryfall_chunk_size_pure, slice_scryfall_cursor_checked_pure,
    slice_scryfall_cursor_clamped_pure, validate_ingest_stats_conservation,
};
pub use index::CardDbIndex;
pub use normalize::{
    ascii_display_text, derive_commander_and_traits, fold_card_name, levenshtein_distance,
    parse_color_identity_value, parse_color_letter, parse_mana_pips, parse_mana_value_x2,
    parse_rarity, slugify_card_id,
};
pub use parser::{
    MAX_BULK_JSON_BYTES, ingest_mtgjson_atomic, ingest_mtgjson_atomic_with_options,
    ingest_scryfall_json, ingest_scryfall_json_with_options,
};
pub use showcase::{
    ScryfallBulkShowcase, showcase_scryfall_bulk_ingest, showcase_scryfall_bulk_ingest_json,
};
pub use types::{
    BulkCardRecord, BulkIngestError, CardFaceRecord, CardLayout, CardTraitBits, FormatLegalities,
    IngestOptions, IngestResult, IngestStats, LegalityStatus,
};
