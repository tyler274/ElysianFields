//! Unified universal decklist format detection, import, and export covering
//! all 8 standard MTG internet decklist formats (including MTGGoldfish `.txt`)
//! plus extended XML/CSV interchange formats.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::detect::detect_format;
use crate::export::export_decklist;
use crate::normalize::strip_bom;
use crate::parsers::mtggoldfish::{export_mtggoldfish_text, parse_mtggoldfish_text};
use crate::parsers::parse_with_format;
use crate::slots::{CommanderSlotReport, detect_commander_slots};
use crate::types::{DecklistFormat, ImportError, ImportedDecklist};

/// Universal format enum adding first-class `MtggoldfishText` alongside all legacy formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UniversalDeckFormat {
    MoxfieldText,
    MoxfieldJson,
    ArchidektText,
    ArchidektCsv,
    ArchidektJson,
    EdhrecText,
    MtggoldfishText,
    ScryfallJson,
    MtgaText,
    MtgoDek,
    MtgoText,
    TappedOutText,
    CockatriceCod,
    CsvGeneric,
}

impl UniversalDeckFormat {
    /// Canonical stable identifier for CLI/JSON reporting.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MoxfieldText => "moxfield_text",
            Self::MoxfieldJson => "moxfield_json",
            Self::ArchidektText => "archidekt_text",
            Self::ArchidektCsv => "archidekt_csv",
            Self::ArchidektJson => "archidekt_json",
            Self::EdhrecText => "edhrec_text",
            Self::MtggoldfishText => "mtggoldfish_text",
            Self::ScryfallJson => "scryfall_json",
            Self::MtgaText => "mtga_text",
            Self::MtgoDek => "mtgo_dek",
            Self::MtgoText => "mtgo_text",
            Self::TappedOutText => "tappedout_text",
            Self::CockatriceCod => "cockatrice_cod",
            Self::CsvGeneric => "csv_generic",
        }
    }

    /// Maps a legacy [`DecklistFormat`] into its [`UniversalDeckFormat`] counterpart.
    #[must_use]
    pub const fn from_legacy(fmt: DecklistFormat) -> Self {
        match fmt {
            DecklistFormat::MoxfieldText => Self::MoxfieldText,
            DecklistFormat::MoxfieldJson => Self::MoxfieldJson,
            DecklistFormat::ArchidektText => Self::ArchidektText,
            DecklistFormat::ArchidektCsv => Self::ArchidektCsv,
            DecklistFormat::ArchidektJson => Self::ArchidektJson,
            DecklistFormat::MtgaText => Self::MtgaText,
            DecklistFormat::MtgoDek => Self::MtgoDek,
            DecklistFormat::MtgoText => Self::MtgoText,
            DecklistFormat::EdhrecText => Self::EdhrecText,
            DecklistFormat::TappedOutText => Self::TappedOutText,
            DecklistFormat::CockatriceCod => Self::CockatriceCod,
            DecklistFormat::CsvGeneric => Self::CsvGeneric,
            DecklistFormat::ScryfallJson => Self::ScryfallJson,
        }
    }

    /// All supported universal formats in deterministic order.
    pub const ALL: &'static [Self] = &[
        Self::MoxfieldText,
        Self::MoxfieldJson,
        Self::ArchidektText,
        Self::ArchidektCsv,
        Self::ArchidektJson,
        Self::EdhrecText,
        Self::MtggoldfishText,
        Self::ScryfallJson,
        Self::MtgaText,
        Self::MtgoDek,
        Self::MtgoText,
        Self::TappedOutText,
        Self::CockatriceCod,
        Self::CsvGeneric,
    ];

    /// Representative variants covering the 8 standard internet MTG formats.
    pub const STANDARD_EIGHT: &'static [Self] = &[
        Self::MoxfieldText,
        Self::ArchidektText,
        Self::EdhrecText,
        Self::MtggoldfishText,
        Self::ScryfallJson,
        Self::MtgaText,
        Self::MtgoDek,
        Self::TappedOutText,
    ];
}

impl fmt::Display for UniversalDeckFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Format detection outcome for [`detect_universal_format`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UniversalFormatDetection {
    pub format: UniversalDeckFormat,
    pub confidence: u8,
    pub reasons: Vec<String>,
}

/// Parsed universal decklist bundle including format detection and commander slot analysis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UniversalImportResult {
    pub deck: ImportedDecklist,
    pub format: UniversalDeckFormat,
    pub confidence: u8,
    pub reasons: Vec<String>,
    pub slots: CommanderSlotReport,
}

/// Auto-detects format across all 14 [`UniversalDeckFormat`] variants, including MTGGoldfish `.txt`.
#[must_use]
pub fn detect_universal_format(input: &str) -> UniversalFormatDetection {
    let trimmed = strip_bom(input).trim();
    if trimmed.is_empty() {
        return UniversalFormatDetection {
            format: UniversalDeckFormat::MtgoText,
            confidence: 0,
            reasons: vec!["input is empty".to_string()],
        };
    }

    if let Some(goldfish) = detect_mtggoldfish_text(trimmed) {
        return goldfish;
    }

    let legacy = detect_format(trimmed);
    UniversalFormatDetection {
        format: UniversalDeckFormat::from_legacy(legacy.format),
        confidence: legacy.confidence,
        reasons: legacy.reasons,
    }
}

fn detect_mtggoldfish_text(trimmed: &str) -> Option<UniversalFormatDetection> {
    if trimmed.starts_with('<') || trimmed.starts_with('{') {
        return None;
    }

    let mut has_angle_cn = false;
    let mut has_paren_finish = false;
    let mut has_comment_main = false;
    let mut has_comment_cmdr = false;
    let mut has_comment_side = false;
    let mut has_plain_commander = false;
    let mut has_plain_deck = false;
    let mut has_plain_sideboard = false;
    let mut has_tappedout_marker = false;
    let mut has_archidekt_marker = false;
    let mut has_moxfield_header = false;
    let mut has_mtga_set_cn = false;
    let mut has_edhrec_count = false;
    let mut has_one_x = false;

    for raw in trimmed.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if matches!(
            line,
            "COMMANDER:" | "DECK:" | "SIDEBOARD:" | "MAYBEBOARD:" | "COMPANION:"
        ) {
            has_moxfield_header = true;
            continue;
        }
        if let Some(comment) = line.strip_prefix("//") {
            let lower = comment.trim().trim_end_matches(':').to_ascii_lowercase();
            match lower.as_str() {
                "main" | "main deck" | "mainboard" => has_comment_main = true,
                "commander" | "commanders" => has_comment_cmdr = true,
                "sideboard" => has_comment_side = true,
                _ => {}
            }
            continue;
        }
        if line.eq_ignore_ascii_case("Commander") || line.eq_ignore_ascii_case("Commanders") {
            has_plain_commander = true;
            continue;
        }
        if line == "Deck" {
            has_plain_deck = true;
            continue;
        }
        if line == "Sideboard" {
            has_plain_sideboard = true;
            continue;
        }
        if line.starts_with("SB:")
            || line.starts_with("sb:")
            || line.contains("*CMDR*")
            || line.contains("*cmdr*")
        {
            has_tappedout_marker = true;
        }
        if line.contains('^') && line.contains(",#") {
            has_archidekt_marker = true;
        }
        if line.contains('{') && line.contains('}') && line.contains('[') {
            has_archidekt_marker = true;
        }
        if crate::parsers::text_common::parse_edhrec_category_header(line).is_some() {
            has_edhrec_count = true;
        }
        if line.contains('<') && line.contains('>') {
            let has_tok = line.split_whitespace().any(|tok| {
                tok.strip_prefix('<')
                    .and_then(|s| s.strip_suffix('>'))
                    .is_some_and(|inner| {
                        !inner.is_empty() && inner.bytes().any(|b| b.is_ascii_digit())
                    })
            });
            if has_tok {
                has_angle_cn = true;
            }
        }
        if line.split_whitespace().any(|tok| {
            matches!(
                tok.to_ascii_uppercase().as_str(),
                "(F)" | "(E)" | "(FOIL)" | "(ETCHED)"
            )
        }) {
            has_paren_finish = true;
        }
        if line.starts_with("1x ") || line.starts_with("1X ") {
            has_one_x = true;
        }
        if let Some(open) = line.rfind('(')
            && let Some(close_rel) = line[open + 1..].find(')')
        {
            let set = line[open + 1..open + 1 + close_rel].trim();
            let trailing = line[open + 1 + close_rel + 1..].trim();
            if (2..=6).contains(&set.len())
                && set.bytes().all(|b| b.is_ascii_alphanumeric())
                && trailing
                    .split_whitespace()
                    .next()
                    .is_some_and(|t| t.bytes().any(|b| b.is_ascii_digit()) && !t.starts_with('*'))
            {
                has_mtga_set_cn = true;
            }
        }
    }

    if has_tappedout_marker || has_archidekt_marker || has_moxfield_header {
        return None;
    }

    let mut reasons = Vec::new();
    let mut score = 0u8;
    if has_angle_cn {
        score = score.saturating_add(50);
        reasons.push("MTGGoldfish <collector_number> angle-bracket token".to_string());
    }
    if has_paren_finish {
        score = score.saturating_add(30);
        reasons.push("MTGGoldfish (F)/(E) finish marker".to_string());
    }
    if has_comment_main && (has_comment_cmdr || has_comment_side) {
        score = score.saturating_add(40);
        reasons.push("MTGGoldfish // Main Deck comment section headers".to_string());
    }
    if has_plain_commander && !has_plain_deck && !has_mtga_set_cn && !has_edhrec_count && !has_one_x
    {
        score = score.saturating_add(45);
        reasons.push("MTGGoldfish Commander header without Deck/EDHREC markers".to_string());
    }
    if has_plain_commander && has_plain_sideboard && !has_plain_deck && !has_mtga_set_cn {
        score = score.saturating_add(10);
    }

    if score >= 40 {
        return Some(UniversalFormatDetection {
            format: UniversalDeckFormat::MtggoldfishText,
            confidence: (50 + score).min(98),
            reasons,
        });
    }
    None
}

/// Imports a decklist using [`UniversalDeckFormat`] detection (or explicit hint)
/// and runs Partner / Partner With / Background / Doctor's Companion / Companion slot detection.
pub fn import_universal_decklist(
    input: &str,
    hint: Option<UniversalDeckFormat>,
) -> Result<UniversalImportResult, ImportError> {
    crate::check_raw_import_limits(input)?;
    if strip_bom(input).trim().is_empty() {
        return Err(ImportError::EmptyInput);
    }

    let (format, confidence, reasons) = match hint {
        Some(fmt) => (fmt, 100, vec!["caller format hint".to_string()]),
        None => {
            let det = detect_universal_format(input);
            (det.format, det.confidence, det.reasons)
        }
    };

    let mut deck = match format {
        UniversalDeckFormat::MtggoldfishText => parse_mtggoldfish_text(input)?,
        UniversalDeckFormat::MoxfieldText => {
            parse_with_format(input, DecklistFormat::MoxfieldText, confidence)?
        }
        UniversalDeckFormat::MoxfieldJson => {
            parse_with_format(input, DecklistFormat::MoxfieldJson, confidence)?
        }
        UniversalDeckFormat::ArchidektText => {
            parse_with_format(input, DecklistFormat::ArchidektText, confidence)?
        }
        UniversalDeckFormat::ArchidektCsv => {
            parse_with_format(input, DecklistFormat::ArchidektCsv, confidence)?
        }
        UniversalDeckFormat::ArchidektJson => {
            parse_with_format(input, DecklistFormat::ArchidektJson, confidence)?
        }
        UniversalDeckFormat::EdhrecText => {
            parse_with_format(input, DecklistFormat::EdhrecText, confidence)?
        }
        UniversalDeckFormat::ScryfallJson => {
            parse_with_format(input, DecklistFormat::ScryfallJson, confidence)?
        }
        UniversalDeckFormat::MtgaText => {
            parse_with_format(input, DecklistFormat::MtgaText, confidence)?
        }
        UniversalDeckFormat::MtgoDek => {
            parse_with_format(input, DecklistFormat::MtgoDek, confidence)?
        }
        UniversalDeckFormat::MtgoText => {
            parse_with_format(input, DecklistFormat::MtgoText, confidence)?
        }
        UniversalDeckFormat::TappedOutText => {
            parse_with_format(input, DecklistFormat::TappedOutText, confidence)?
        }
        UniversalDeckFormat::CockatriceCod => {
            parse_with_format(input, DecklistFormat::CockatriceCod, confidence)?
        }
        UniversalDeckFormat::CsvGeneric => {
            parse_with_format(input, DecklistFormat::CsvGeneric, confidence)?
        }
    };
    deck.detected_confidence = confidence;
    let slots = detect_commander_slots(&deck);

    Ok(UniversalImportResult {
        deck,
        format,
        confidence,
        reasons,
        slots,
    })
}

/// Deterministically exports an [`ImportedDecklist`] into any [`UniversalDeckFormat`].
#[must_use]
pub fn export_universal_decklist(deck: &ImportedDecklist, target: UniversalDeckFormat) -> String {
    match target {
        UniversalDeckFormat::MtggoldfishText => export_mtggoldfish_text(deck),
        UniversalDeckFormat::MoxfieldText => export_decklist(deck, DecklistFormat::MoxfieldText),
        UniversalDeckFormat::MoxfieldJson => export_decklist(deck, DecklistFormat::MoxfieldJson),
        UniversalDeckFormat::ArchidektText => export_decklist(deck, DecklistFormat::ArchidektText),
        UniversalDeckFormat::ArchidektCsv => export_decklist(deck, DecklistFormat::ArchidektCsv),
        UniversalDeckFormat::ArchidektJson => export_decklist(deck, DecklistFormat::ArchidektJson),
        UniversalDeckFormat::EdhrecText => export_decklist(deck, DecklistFormat::EdhrecText),
        UniversalDeckFormat::ScryfallJson => export_decklist(deck, DecklistFormat::ScryfallJson),
        UniversalDeckFormat::MtgaText => export_decklist(deck, DecklistFormat::MtgaText),
        UniversalDeckFormat::MtgoDek => export_decklist(deck, DecklistFormat::MtgoDek),
        UniversalDeckFormat::MtgoText => export_decklist(deck, DecklistFormat::MtgoText),
        UniversalDeckFormat::TappedOutText => export_decklist(deck, DecklistFormat::TappedOutText),
        UniversalDeckFormat::CockatriceCod => export_decklist(deck, DecklistFormat::CockatriceCod),
        UniversalDeckFormat::CsvGeneric => export_decklist(deck, DecklistFormat::CsvGeneric),
    }
}
