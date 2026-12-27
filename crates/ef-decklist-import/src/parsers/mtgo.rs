use crate::normalize::{normalize_card_name, strip_bom, zone_from_label};
use crate::parsers::text_common::{
    diagnose_unparseable_line, parse_commander_family_header, parse_rich_card_line,
    push_category_unique,
};
use crate::types::{
    DeckEntry, DeckSection, DecklistFormat, ImportError, ImportWarning, ImportedDecklist,
};
use crate::xml::{
    blank_xml_comments_and_pi, extract_element_text, find_start_tags_with_offsets,
    line_number_at_offset,
};

/// Parses an MTGO `.dek` XML decklist.
pub fn parse_mtgo_dek(input: &str) -> Result<ImportedDecklist, ImportError> {
    let raw = strip_bom(input);
    let cleaned = blank_xml_comments_and_pi(raw);
    let deck_tags = find_start_tags_with_offsets(&cleaned, "Deck");
    if deck_tags.is_empty() {
        return Err(ImportError::XmlParse(
            "MTGO .dek XML missing <Deck> root element".to_string(),
        ));
    }

    let mut deck = ImportedDecklist::new(DecklistFormat::MtgoDek, 0);
    if let Some(name) = deck_tags[0].1.attr("Name") {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            deck.deck_name = Some(trimmed.to_string());
        }
    } else if let Some(name) = extract_element_text(&cleaned, "Name")
        && !name.trim().is_empty()
    {
        deck.deck_name = Some(name);
    }

    for (byte_offset, card_tag) in find_start_tags_with_offsets(&cleaned, "Cards") {
        let line_no = line_number_at_offset(raw, byte_offset);
        let Some(raw_name) = card_tag
            .attr("Name")
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            deck.warnings.push(ImportWarning::new(
                Some(line_no),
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
                    Some(line_no),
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
            line_number: Some(line_no),
        };
        deck.push_entry(section, entry);
    }

    Ok(deck)
}

/// Parses an MTGO plain-text decklist where blank lines separate mainboard and sideboard/commander.
pub fn parse_mtgo_text(input: &str) -> Result<ImportedDecklist, ImportError> {
    let mut deck = ImportedDecklist::new(DecklistFormat::MtgoText, 0);
    let mut current_section = DeckSection::Mainboard;
    let mut current_slot_tag: Option<&'static str> = None;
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
        if let Some((sec, slot_tag)) = parse_commander_family_header(line) {
            current_section = sec;
            current_slot_tag = slot_tag;
            saw_explicit_header = true;
            blank_after_cards = false;
            continue;
        }
        if let Some(zone) = zone_from_label(line.trim_end_matches(':'))
            && !line.contains(' ')
        {
            current_section = zone;
            current_slot_tag = None;
            saw_explicit_header = true;
            blank_after_cards = false;
            continue;
        }
        if line.starts_with("//") {
            continue;
        }

        if let Some(mut parsed) = parse_rich_card_line(line, line_no) {
            if blank_after_cards && current_section == DeckSection::Mainboard {
                current_section = DeckSection::Sideboard;
                blank_after_cards = false;
            }
            saw_card = true;
            let target = parsed.section_override.unwrap_or(current_section);
            if let Some(tag) = current_slot_tag
                && matches!(target, DeckSection::Commander | DeckSection::Companion)
            {
                push_category_unique(&mut parsed.entry, tag);
            }
            deck.push_entry(target, parsed.entry);
        } else {
            deck.warnings.push(ImportWarning::new(
                Some(line_no),
                format!("MTGO text: {}", diagnose_unparseable_line(line)),
                Some(line),
            ));
        }
    }

    Ok(deck)
}
