//! Compact deterministic deck share codes and decklist import diff viewer.
//!
//! Designed to be `wasm32-unknown-unknown`-clean, `#![forbid(unsafe_code)]`,
//! and strictly pure-integer (zero floating-point arithmetic).
//!
//! Core capabilities:
//! - Deterministic `EFDECK1:<base32>-<crc32hex>` share code encoding and decoding
//!   using pure-Rust RFC 4648 base32 (no padding) and IEEE 802.3 CRC-32 verification
//! - Canonical card sorting and per-section duplicate coalescing
//! - Structural bounds enforcement against oversized payloads and malformed inputs
//! - Decklist diff engine (`diff_decks`) classifying `Added`, `Removed`,
//!   `QuantityChanged`, and `MovedSection` across `Commander`, `Main`, `Sideboard`,
//!   and `Maybeboard`
//! - Mana-curve deltas (`MV 0..=7+`), color-pip deltas (`W/U/B/R/G/C`),
//!   average mana-value delta (`x100` integer), card count deltas, and
//!   legality / Bracket warning flags
//! - Structured line-by-line diff rows ready for desktop and browser rendering
//! - Pure FNV-1a 64-bit digests and lossless JSON round-trips

#![forbid(unsafe_code)]

pub mod base32;
pub mod codec;
pub mod crc32;
pub mod deck_diff_conservation_and_export_bounds;
pub mod diff;
pub mod digest;
pub mod error;
pub mod privacy_and_lapidary_export;
pub mod showcase;
pub mod types;

pub use codec::{
    MAX_CARD_NAME_BYTES, MAX_CARD_QUANTITY, MAX_DECK_NAME_BYTES, MAX_ENTRIES, MAX_PAYLOAD_BYTES,
    MAX_SHARE_CODE_LEN, SHARE_CODE_PREFIX, SHARE_CODE_VERSION, canonicalize_deck,
    decode_share_code, encode_share_code,
};
pub use deck_diff_conservation_and_export_bounds::{
    DIFF_EXPORT_KANI_HARNESS_COUNT, DeckExportTarget, DiffExportError, MAX_EXPORT_CARD_QTY,
    MAX_EXPORT_LINE_BYTES, MAX_EXPORT_LINES, SimpleDeckEntry, SymmetricDeckDiff,
    compute_symmetric_deck_diff, diff_qty_conservation_pure, format_bounded_deck_export,
    is_sanitized_export_safe_pure, sanitize_export_card_name,
};
pub use diff::{diff_decks, render_diff_text, verify_diff_digest};
pub use digest::{fnv1a_64, json_digest};
pub use error::ShareDiffError;
pub use privacy_and_lapidary_export::{
    DeckSharePrivacyMode, DeckTextExportFormat, ExportLegalityMode, GemCutTier, IntaglioGrade,
    LapidaryCardUpgrade, LapidaryDeckDiffSummary, LapidaryDiffKind, LapidaryUpgradeDiffBadge,
    MAX_ROGUELIKE_UPGRADE_BPS, PRIVACY_SHARE_PREFIX, PRIVACY_SHARE_VERSION, PrivacySafeDeckExport,
    PrivacyShareError, REDACTED_DECK_LABEL, compute_upgrade_power_delta_bps,
    decode_privacy_share_code, diff_lapidary_upgrades, effective_upgrade_power_bps,
    encode_privacy_share_code, filter_cards_for_privacy, format_deck_delta_text,
    format_privacy_deck_text, project_deck_for_privacy, should_include_card_in_export,
};
pub use showcase::{
    ShowcaseDeckShareDiff, showcase_deck_share_diff, showcase_deck_share_diff_json,
};
pub use types::{
    CARD_FLAG_BANNED, CARD_FLAG_BASIC_LAND, CARD_FLAG_GAME_CHANGER, CARD_FLAG_LAND,
    COLOR_IDENTITY_B, COLOR_IDENTITY_C, COLOR_IDENTITY_G, COLOR_IDENTITY_R, COLOR_IDENTITY_U,
    COLOR_IDENTITY_W, ColorPips, ColorPipsDelta, DeckCard, DeckDiffReport, DeckFormat, DeckSection,
    DeckSnapshot, DeckWarning, DiffKind, DiffRow, DiffSummary, MANA_CURVE_BUCKETS, SectionCounts,
    SectionDeltas, WarningCode, WarningSeverity, normalize_card_name,
};
