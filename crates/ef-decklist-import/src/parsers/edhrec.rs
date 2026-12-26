use crate::normalize::strip_bom;
use crate::parsers::text_common::{
    parse_edhrec_category_header, parse_rich_card_line, push_category_unique,
};
use crate::types::{DeckSection, DecklistFormat, ImportError, ImportWarning, ImportedDecklist};

/// Parses an EDHREC copy-paste or average-deck text list.
///
/// Recognizes `Commander` / `Commanders` / `Partner` headers and category headers
/// with counts such as `Creatures (28)`, `Artifacts (14)`, `Lands (36)`.
pub fn parse_edhrec_text(input: &str) -> Result<ImportedDecklist, ImportError> {
    let mut deck = ImportedDecklist::new(DecklistFormat::EdhrecText, 0);
    let mut current_section = DeckSection::Mainboard;
    let mut current_category: Option<String> = None;

    for (idx, raw_line) in strip_bom(input).lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }

        let lower = line.trim_end_matches(':').to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "commander" | "commanders" | "partner" | "background"
        ) {
            current_section = DeckSection::Commander;
            current_category = None;
            continue;
        }
        if matches!(lower.as_str(), "companion" | "companions") {
            current_section = DeckSection::Companion;
            current_category = None;
            continue;
        }
        if matches!(lower.as_str(), "sideboard" | "maybeboard") {
            current_section = if lower == "sideboard" {
                DeckSection::Sideboard
            } else {
                DeckSection::Maybeboard
            };
            current_category = None;
            continue;
        }
        if matches!(lower.as_str(), "deck" | "mainboard" | "average deck") {
            current_section = DeckSection::Mainboard;
            current_category = None;
            continue;
        }

        if let Some(cat_title) = parse_edhrec_category_header(line) {
            if cat_title.eq_ignore_ascii_case("commander")
                || cat_title.eq_ignore_ascii_case("commanders")
            {
                current_section = DeckSection::Commander;
                current_category = None;
            } else if cat_title.eq_ignore_ascii_case("companion")
                || cat_title.eq_ignore_ascii_case("companions")
            {
                current_section = DeckSection::Companion;
                current_category = None;
            } else if cat_title.eq_ignore_ascii_case("sideboard") {
                current_section = DeckSection::Sideboard;
                current_category = None;
            } else if cat_title.eq_ignore_ascii_case("maybeboard")
                || cat_title.eq_ignore_ascii_case("considering")
            {
                current_section = DeckSection::Maybeboard;
                current_category = None;
            } else {
                current_section = DeckSection::Mainboard;
                current_category = Some(cat_title);
            }
            continue;
        }

        if let Some(mut parsed) = parse_rich_card_line(line, line_no) {
            let target = parsed.section_override.unwrap_or(current_section);
            if target == DeckSection::Mainboard
                && let Some(cat) = &current_category
            {
                push_category_unique(&mut parsed.entry, cat);
            }
            deck.push_entry(target, parsed.entry);
        } else {
            deck.warnings.push(ImportWarning::new(
                Some(line_no),
                "unrecognized EDHREC line skipped",
                Some(line),
            ));
        }
    }

    Ok(deck)
}
