use crate::normalize::{normalize_card_name, strip_bom, zone_from_label};
use crate::parsers::text_common::parse_rich_card_line;
use crate::types::{
    DeckEntry, DeckSection, DecklistFormat, ImportError, ImportWarning, ImportedDecklist,
};
use crate::xml::{extract_element_text, find_start_tags, strip_xml_comments_and_pi};

/// Parses an MTGO `.dek` XML decklist.
pub fn parse_mtgo_dek(input: &str) -> Result<ImportedDecklist, ImportError> {
    let cleaned = strip_xml_comments_and_pi(strip_bom(input));
    let deck_tags = find_start_tags(&cleaned, "Deck");
    if deck_tags.is_empty() {
        return Err(ImportError::XmlParse(
            "MTGO .dek XML missing <Deck> root element".to_string(),
        ));
    }

    let mut deck = ImportedDecklist::new(DecklistFormat::MtgoDek, 0);
    if let Some(name) = deck_tags[0].attr("Name") {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            deck.deck_name = Some(trimmed.to_string());
        }
    } else if let Some(name) = extract_element_text(&cleaned, "Name")
        && !name.trim().is_empty()
    {
        deck.deck_name = Some(name);
    }

    for card_tag in find_start_tags(&cleaned, "Cards") {
        let Some(raw_name) = card_tag
            .attr("Name")
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            deck.warnings.push(ImportWarning::new(
                None,
                "MTGO .dek <Cards> element missing Name attribute",
                Option::<&str>::None,
            ));
            continue;
        };
        let qty_str = card_tag.attr("Quantity").unwrap_or("1");
        let quantity = match qty_str.trim().parse::<u32>() {
            Ok(q) if q > 0 => q,
            _ => {
                deck.warnings.push(ImportWarning::new(
                    None,
                    format!("invalid MTGO .dek Quantity '{qty_str}'"),
                    Some(raw_name),
                ));
                continue;
            }
        };

        let is_companion = card_tag
            .attr("Companion")
            .is_some_and(|v| v.eq_ignore_ascii_case("true") || v == "1")
            || card_tag
                .attr("Annotation")
                .is_some_and(|v| v.to_ascii_lowercase().contains("companion"));
        let is_sideboard = card_tag
            .attr("Sideboard")
            .is_some_and(|v| v.eq_ignore_ascii_case("true") || v == "1");
        let is_commander = card_tag
            .attr("Commander")
            .is_some_and(|v| v.eq_ignore_ascii_case("true") || v == "1")
            || card_tag
                .attr("Annotation")
                .is_some_and(|v| v.to_ascii_lowercase().contains("commander"));

        let section = if is_commander {
            DeckSection::Commander
        } else if is_companion {
            DeckSection::Companion
        } else if is_sideboard {
            DeckSection::Sideboard
        } else {
            DeckSection::Mainboard
        };

        let entry = DeckEntry {
            quantity,
            raw_name: raw_name.to_string(),
            normalized_name: normalize_card_name(raw_name),
            set_code: card_tag
                .attr("Set")
                .map(|s| s.trim().to_ascii_uppercase())
                .filter(|s| !s.is_empty()),
            collector_number: card_tag
                .attr("CollectorNumber")
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            foil: false,
            etched: false,
            categories: Vec::new(),
            line_number: None,
        };
        deck.push_entry(section, entry);
    }

    Ok(deck)
}

/// Parses an MTGO plain-text decklist where blank lines separate mainboard and sideboard/commander.
pub fn parse_mtgo_text(input: &str) -> Result<ImportedDecklist, ImportError> {
    let mut deck = ImportedDecklist::new(DecklistFormat::MtgoText, 0);
    let mut current_section = DeckSection::Mainboard;
    let mut saw_card = false;
    let mut saw_explicit_header = false;
    let mut blank_after_cards = false;

    for (idx, raw_line) in strip_bom(input).lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() {
            if saw_card && !saw_explicit_header {
                blank_after_cards = true;
            }
            continue;
        }
        if let Some(zone) = zone_from_label(line.trim_end_matches(':'))
            && !line.contains(' ')
        {
            current_section = zone;
            saw_explicit_header = true;
            blank_after_cards = false;
            continue;
        }
        if line.starts_with("//") {
            continue;
        }

        if let Some(parsed) = parse_rich_card_line(line, line_no) {
            if blank_after_cards && current_section == DeckSection::Mainboard {
                current_section = DeckSection::Sideboard;
                blank_after_cards = false;
            }
            saw_card = true;
            let target = parsed.section_override.unwrap_or(current_section);
            deck.push_entry(target, parsed.entry);
        } else {
            deck.warnings.push(ImportWarning::new(
                Some(line_no),
                "unrecognized MTGO text line skipped",
                Some(line),
            ));
        }
    }

    Ok(deck)
}
