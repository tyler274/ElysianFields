use crate::normalize::strip_bom;
use crate::parsers::text_common::{
    diagnose_unparseable_line, parse_commander_family_header, parse_rich_card_line,
    push_category_unique,
};
use crate::types::{DeckSection, DecklistFormat, ImportError, ImportWarning, ImportedDecklist};

/// Parses an MTG Arena plain-text decklist (`About`, `Commander`, `Companion`, `Deck`, `Sideboard`).
pub fn parse_mtga_text(input: &str) -> Result<ImportedDecklist, ImportError> {
    let mut deck = ImportedDecklist::new(DecklistFormat::MtgaText, 0);
    let mut current_section = DeckSection::Mainboard;
    let mut current_slot_tag: Option<&'static str> = None;
    let mut in_about = false;

    for (idx, raw_line) in strip_bom(input).lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() {
            in_about = false;
            continue;
        }
        if let Some((sec, slot_tag)) = parse_commander_family_header(line) {
            current_section = sec;
            current_slot_tag = slot_tag;
            in_about = false;
            continue;
        }
        if let Some(section) = mtga_header(line) {
            current_section = section;
            current_slot_tag = None;
            in_about = false;
            continue;
        }
        if line.eq_ignore_ascii_case("About") {
            in_about = true;
            continue;
        }
        if in_about {
            if let Some(name) = line
                .strip_prefix("Name ")
                .or_else(|| line.strip_prefix("name "))
            {
                let trimmed = name.trim();
                if !trimmed.is_empty() {
                    deck.deck_name = Some(trimmed.to_string());
                }
            }
            continue;
        }

        if let Some(mut parsed) = parse_rich_card_line(line, line_no) {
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
                format!("MTGA: {}", diagnose_unparseable_line(line)),
                Some(line),
            ));
        }
    }

    Ok(deck)
}

fn mtga_header(line: &str) -> Option<DeckSection> {
    match line.trim() {
        "Commander" | "Commanders" | "COMMANDER" => Some(DeckSection::Commander),
        "Companion" | "COMPANION" => Some(DeckSection::Companion),
        "Deck" | "DECK" | "Mainboard" => Some(DeckSection::Mainboard),
        "Sideboard" | "SIDEBOARD" => Some(DeckSection::Sideboard),
        "Maybeboard" | "MAYBEBOARD" => Some(DeckSection::Maybeboard),
        _ => None,
    }
}
