#![forbid(unsafe_code)]

//! Universal auto-detecting MTG Commander decklist importer and deterministic round-trip exporter.
//!
//! Supports standard internet decklist interchange formats:
//! - Moxfield (`.txt` and JSON)
//! - Archidekt (`.txt`, CSV, and JSON)
//! - MTG Arena (`.txt`)
//! - MTGGoldfish (`.txt`)
//! - MTGO (`.dek` XML and plain `.txt`)
//! - EDHREC copy-paste / average-deck `.txt`
//! - TappedOut / Apprentice / MWS (`.txt` / `.dec`)
//! - Cockatrice (`.cod` XML)
//! - ManaBox / Deckbox / Scryfall flexible CSV
//! - Scryfall deck JSON

pub mod commander_partner_and_gem_tags;
pub mod detect;
pub mod export;
pub mod normalize;
pub mod parser_bounds_and_preaudit;
pub mod parsers;
pub mod showcase;
pub mod slots;
pub mod types;
pub mod universal;
pub mod xml;

pub use commander_partner_and_gem_tags::{
    CI_ALL, CI_B, CI_G, CI_R, CI_U, CI_W, CardGemTagMetadata, ColorIdentityAuditReport,
    ColorIdentityViolation, CommanderImportEnhancementReport, EF_GEM_TAG_PREFIX, GemCutTierTag,
    ImporterPartnerKind, IntaglioTag, MAX_GEM_SOCKETS, PartnerPairVerdict,
    build_commander_import_report, card_within_partner_ci, parse_gem_tag_comments,
    partner_union_color_identity, precheck_deck_color_identity, roundtrip_gem_cut_tier_rank,
    validate_commander_pairing,
};
pub use detect::detect_format;
pub use export::export_decklist;
pub use normalize::normalize_card_name;
pub use parser_bounds_and_preaudit::{
    COMMANDER_IMPORT_DECK_SIZE, CommanderPreAuditReport, IMPORT_AUDIT_KANI_HARNESS_COUNT,
    ImportAuditCard, ImportBoundsError, ImportBoundsSummary, MAX_IMPORT_BYTES, MAX_IMPORT_LINES,
    MAX_LINE_QUANTITY, check_import_input_bounds_pure, fold_duplicate_entries,
    is_card_ci_within_commander_pure, is_valid_line_quantity_pure, preaudit_commander_import,
    validate_raw_decklist_bounds,
};
pub use parsers::mtggoldfish::{export_mtggoldfish_text, parse_mtggoldfish_text};
pub use showcase::{ShowcaseFormatSummary, ShowcaseReport, showcase_import_report};
pub use slots::{
    CommanderPairingVerdict, CommanderSlotKind, CommanderSlotReport, DetectedSlotEntry,
    SlotDetectionSource, classify_from_oracle, classify_from_tags, detect_commander_slots,
    detect_commander_slots_with_oracle,
};
pub use types::{
    DeckEntry, DeckSection, DecklistFormat, FormatDetection, ImportError, ImportWarning,
    ImportedDecklist, MAX_IMPORT_WARNINGS,
};
pub use universal::{
    UniversalDeckFormat, UniversalFormatDetection, UniversalImportResult, detect_universal_format,
    export_universal_decklist, import_universal_decklist,
};

/// Hard raw byte ceiling enforced by [`import_decklist`] and [`import_universal_decklist`].
pub const MAX_RAW_IMPORT_BYTES: usize = 4 * 1024 * 1024;

/// Hard raw line ceiling enforced by [`import_decklist`] and [`import_universal_decklist`].
pub const MAX_RAW_IMPORT_LINES: usize = 8_192;

pub(crate) fn check_raw_import_limits(input: &str) -> Result<(), ImportError> {
    if input.len() > MAX_RAW_IMPORT_BYTES {
        return Err(ImportError::UnsupportedFormat(format!(
            "decklist payload size {} exceeds max {MAX_RAW_IMPORT_BYTES} bytes",
            input.len()
        )));
    }
    let line_count = input.lines().take(MAX_RAW_IMPORT_LINES + 1).count();
    if line_count > MAX_RAW_IMPORT_LINES {
        return Err(ImportError::UnsupportedFormat(format!(
            "decklist line count exceeds max {MAX_RAW_IMPORT_LINES}"
        )));
    }
    Ok(())
}

/// Imports a raw MTG Commander decklist string into the canonical `ImportedDecklist` IR.
///
/// When `hint` is `None`, the format is auto-detected via [`detect_format`].
/// When `hint` is `Some(format)`, parsing runs directly with that format (`confidence = 100`).
pub fn import_decklist(
    input: &str,
    hint: Option<DecklistFormat>,
) -> Result<ImportedDecklist, ImportError> {
    check_raw_import_limits(input)?;
    if normalize::strip_bom(input).trim().is_empty() {
        return Err(ImportError::EmptyInput);
    }

    let (format, confidence) = match hint {
        Some(fmt) => (fmt, 100),
        None => {
            let detection = detect_format(input);
            (detection.format, detection.confidence)
        }
    };

    parsers::parse_with_format(input, format, confidence)
}
