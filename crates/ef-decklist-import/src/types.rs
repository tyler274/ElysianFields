use serde::{Deserialize, Serialize};
use std::fmt;
use thiserror::Error;

use crate::normalize::fnv1a_deck_digest;

/// Supported internet MTG Commander decklist interchange formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum DecklistFormat {
    /// Moxfield plain-text export (`COMMANDER:`, `DECK:`, `SIDEBOARD:`, `MAYBEBOARD:`).
    MoxfieldText,
    /// Moxfield JSON export (`boards.commanders.cards`, `boards.mainboard.cards`, ...).
    MoxfieldJson,
    /// Archidekt plain-text export (`1x Name (SET) 123 [Commander{top}] #Tag ^Color,#hex^`).
    ArchidektText,
    /// Archidekt CSV export (`Quantity,Name,Edition,Collector Number,Categories,Foil`).
    ArchidektCsv,
    /// Archidekt JSON export (`cards[].{quantity, categories, card.oracleCard.name}`).
    ArchidektJson,
    /// MTG Arena plain-text format (`Commander`, `Deck`, `Companion`, `Sideboard`).
    MtgaText,
    /// MTGO `.dek` XML format (`<Deck><Cards CatID="..." Quantity="..." Sideboard="..." Name="..."/></Deck>`).
    MtgoDek,
    /// MTGO plain-text format (quantity + card name, blank line separating sections).
    MtgoText,
    /// EDHREC copy-paste / average-deck text (`Commander`, category headers like `Creatures (28)`).
    EdhrecText,
    /// TappedOut / Apprentice / MWS text (`.txt` / `.dec`, `*CMDR*`, `SB:`, `[SET]`, `//` comments).
    TappedOutText,
    /// Cockatrice `.cod` XML deck format.
    CockatriceCod,
    /// Generic flexible CSV (ManaBox, Deckbox, Scryfall CSV exports).
    CsvGeneric,
    /// Scryfall deck JSON (`entries.commanders`, `entries.mainboard`, `entries.sideboard`, `entries.outside`).
    ScryfallJson,
}

impl DecklistFormat {
    /// Stable short identifier suitable for CLI flags, logs, and JSON summaries.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MoxfieldText => "moxfield_text",
            Self::MoxfieldJson => "moxfield_json",
            Self::ArchidektText => "archidekt_text",
            Self::ArchidektCsv => "archidekt_csv",
            Self::ArchidektJson => "archidekt_json",
            Self::MtgaText => "mtga_text",
            Self::MtgoDek => "mtgo_dek",
            Self::MtgoText => "mtgo_text",
            Self::EdhrecText => "edhrec_text",
            Self::TappedOutText => "tappedout_text",
            Self::CockatriceCod => "cockatrice_cod",
            Self::CsvGeneric => "csv_generic",
            Self::ScryfallJson => "scryfall_json",
        }
    }

    /// All supported formats in canonical order.
    pub const ALL: &'static [Self] = &[
        Self::MoxfieldText,
        Self::MoxfieldJson,
        Self::ArchidektText,
        Self::ArchidektCsv,
        Self::ArchidektJson,
        Self::MtgaText,
        Self::MtgoDek,
        Self::MtgoText,
        Self::EdhrecText,
        Self::TappedOutText,
        Self::CockatriceCod,
        Self::CsvGeneric,
        Self::ScryfallJson,
    ];

    /// Whether this format is JSON-encoded.
    #[must_use]
    pub const fn is_json(self) -> bool {
        matches!(
            self,
            Self::MoxfieldJson | Self::ArchidektJson | Self::ScryfallJson
        )
    }

    /// Whether this format is XML-encoded.
    #[must_use]
    pub const fn is_xml(self) -> bool {
        matches!(self, Self::MtgoDek | Self::CockatriceCod)
    }

    /// Whether this format is CSV-encoded.
    #[must_use]
    pub const fn is_csv(self) -> bool {
        matches!(self, Self::ArchidektCsv | Self::CsvGeneric)
    }
}

impl fmt::Display for DecklistFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Logical zone/board inside an imported Commander decklist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DeckSection {
    Commander,
    Companion,
    Mainboard,
    Sideboard,
    Maybeboard,
}

/// Result of running format auto-detection on raw decklist input.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormatDetection {
    pub format: DecklistFormat,
    /// Confidence score in `0..=100`.
    pub confidence: u8,
    /// Human-readable heuristics that contributed to this decision.
    pub reasons: Vec<String>,
}

/// A single card entry in the canonical decklist IR.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckEntry {
    pub quantity: u32,
    pub raw_name: String,
    pub normalized_name: String,
    pub set_code: Option<String>,
    pub collector_number: Option<String>,
    pub foil: bool,
    pub etched: bool,
    pub categories: Vec<String>,
    pub line_number: Option<usize>,
}

impl DeckEntry {
    /// Constructs a new `DeckEntry` with `normalized_name` computed from `raw_name`.
    #[must_use]
    pub fn new(quantity: u32, raw_name: impl Into<String>) -> Self {
        let raw_name = raw_name.into();
        let normalized_name = crate::normalize::normalize_card_name(&raw_name);
        Self {
            quantity,
            raw_name,
            normalized_name,
            set_code: None,
            collector_number: None,
            foil: false,
            etched: false,
            categories: Vec::new(),
            line_number: None,
        }
    }

    /// Name preferred for export (raw if non-empty, otherwise normalized).
    #[must_use]
    pub fn export_name(&self) -> &str {
        if self.raw_name.trim().is_empty() {
            &self.normalized_name
        } else {
            &self.raw_name
        }
    }
}

/// Maximum number of individual [`ImportWarning`] entries retained per imported decklist.
/// Once this cap is reached, one concise truncation summary warning is appended and further
/// warnings are dropped to prevent unbounded growth on malformed inputs.
pub const MAX_IMPORT_WARNINGS: usize = 64;

/// Non-fatal issue encountered while importing a decklist line or record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportWarning {
    pub line_number: Option<usize>,
    pub message: String,
    pub raw_line: Option<String>,
}

impl ImportWarning {
    /// Helper for creating a warning with optional line context.
    #[must_use]
    pub fn new(
        line_number: Option<usize>,
        message: impl Into<String>,
        raw_line: Option<impl Into<String>>,
    ) -> Self {
        Self {
            line_number,
            message: message.into(),
            raw_line: raw_line.map(Into::into),
        }
    }
}

/// Fatal error returned when decklist input cannot be parsed at all.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ImportError {
    #[error("decklist input is empty")]
    EmptyInput,
    #[error("failed to parse JSON decklist: {0}")]
    JsonParse(String),
    #[error("failed to parse XML decklist: {0}")]
    XmlParse(String),
    #[error("failed to parse CSV decklist: {0}")]
    CsvParse(String),
    #[error("unsupported or unrecognized decklist format: {0}")]
    UnsupportedFormat(String),
    #[error("no valid card entries found in decklist")]
    NoCardsFound,
}

/// Canonical intermediate representation of an imported MTG Commander decklist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportedDecklist {
    pub source_format: DecklistFormat,
    pub detected_confidence: u8,
    pub deck_name: Option<String>,
    pub commanders: Vec<DeckEntry>,
    pub companions: Vec<DeckEntry>,
    pub mainboard: Vec<DeckEntry>,
    pub sideboard: Vec<DeckEntry>,
    pub maybeboard: Vec<DeckEntry>,
    pub warnings: Vec<ImportWarning>,
    pub digest: u64,
}

impl ImportedDecklist {
    /// Creates an empty decklist tagged with the given format and confidence.
    #[must_use]
    pub fn new(source_format: DecklistFormat, detected_confidence: u8) -> Self {
        Self {
            source_format,
            detected_confidence,
            deck_name: None,
            commanders: Vec::new(),
            companions: Vec::new(),
            mainboard: Vec::new(),
            sideboard: Vec::new(),
            maybeboard: Vec::new(),
            warnings: Vec::new(),
            digest: 0,
        }
    }

    /// Pushes an entry into the specified logical section.
    pub fn push_entry(&mut self, section: DeckSection, entry: DeckEntry) {
        match section {
            DeckSection::Commander => self.commanders.push(entry),
            DeckSection::Companion => self.companions.push(entry),
            DeckSection::Mainboard => self.mainboard.push(entry),
            DeckSection::Sideboard => self.sideboard.push(entry),
            DeckSection::Maybeboard => self.maybeboard.push(entry),
        }
    }

    /// Returns a slice of entries for the given section.
    #[must_use]
    pub fn section_entries(&self, section: DeckSection) -> &[DeckEntry] {
        match section {
            DeckSection::Commander => &self.commanders,
            DeckSection::Companion => &self.companions,
            DeckSection::Mainboard => &self.mainboard,
            DeckSection::Sideboard => &self.sideboard,
            DeckSection::Maybeboard => &self.maybeboard,
        }
    }

    /// Appends a non-fatal warning while enforcing [`MAX_IMPORT_WARNINGS`].
    ///
    /// Up to `MAX_IMPORT_WARNINGS` individual warnings are stored; when a further warning
    /// arrives, a single concise truncation summary warning is appended once.
    pub fn push_warning(&mut self, warning: ImportWarning) {
        if self.warnings.len() < MAX_IMPORT_WARNINGS {
            self.warnings.push(warning);
        } else if self.warnings.len() == MAX_IMPORT_WARNINGS {
            self.warnings.push(ImportWarning::new(
                None,
                format!("additional import warnings truncated after limit ({MAX_IMPORT_WARNINGS})"),
                Option::<&str>::None,
            ));
        }
    }

    /// Total card count across a single section (saturating on `u32` overflow).
    #[must_use]
    pub fn section_count(&self, section: DeckSection) -> u32 {
        self.section_entries(section)
            .iter()
            .fold(0_u32, |acc, e| acc.saturating_add(e.quantity))
    }

    /// Total card count in the playable Commander deck (`commanders + mainboard`, saturating).
    #[must_use]
    pub fn commander_deck_size(&self) -> u32 {
        self.section_count(DeckSection::Commander)
            .saturating_add(self.section_count(DeckSection::Mainboard))
    }

    /// Total card count across all zones (including companion, sideboard, maybeboard; saturating).
    #[must_use]
    pub fn total_cards(&self) -> u32 {
        self.section_count(DeckSection::Commander)
            .saturating_add(self.section_count(DeckSection::Companion))
            .saturating_add(self.section_count(DeckSection::Mainboard))
            .saturating_add(self.section_count(DeckSection::Sideboard))
            .saturating_add(self.section_count(DeckSection::Maybeboard))
    }

    /// Computes a deterministic FNV-1a 64-bit digest over canonical deck contents.
    #[must_use]
    pub fn compute_digest(&self) -> u64 {
        fnv1a_deck_digest(self)
    }

    /// Recomputes and stores `self.digest`.
    pub fn recompute_digest(&mut self) {
        self.digest = self.compute_digest();
    }

    /// Detects Partner, Partner With, Choose a Background, Doctor's Companion,
    /// and Companion slots from deck sections and inline tags.
    #[must_use]
    pub fn detect_slots(&self) -> crate::slots::CommanderSlotReport {
        crate::slots::detect_commander_slots(self)
    }

    /// Detects commander and companion slots using both deck metadata and oracle text lookup.
    #[must_use]
    pub fn detect_slots_with_oracle<F>(&self, oracle_lookup: F) -> crate::slots::CommanderSlotReport
    where
        F: Fn(&str) -> Option<&str>,
    {
        crate::slots::detect_commander_slots_with_oracle(self, oracle_lookup)
    }
}
