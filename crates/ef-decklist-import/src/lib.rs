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

pub mod detect;
pub mod export;
pub mod normalize;
pub mod parsers;
pub mod showcase;
pub mod slots;
pub mod types;
pub mod universal;
pub mod xml;

pub use detect::detect_format;
pub use export::export_decklist;
pub use normalize::normalize_card_name;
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

/// Imports a raw MTG Commander decklist string into the canonical `ImportedDecklist` IR.
///
/// When `hint` is `None`, the format is auto-detected via [`detect_format`].
/// When `hint` is `Some(format)`, parsing runs directly with that format (`confidence = 100`).
pub fn import_decklist(
    input: &str,
    hint: Option<DecklistFormat>,
) -> Result<ImportedDecklist, ImportError> {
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
