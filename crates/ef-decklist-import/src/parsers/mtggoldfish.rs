//! MTGGoldfish plain-text decklist parser and deterministic exporter.

use std::fmt::Write;

use crate::normalize::strip_bom;
use crate::parsers::text_common::{
    diagnose_unparseable_line, parse_commander_family_header, parse_rich_card_line,
    push_category_unique,
};
use crate::types::{
    DeckEntry, DeckSection, DecklistFormat, ImportError, ImportWarning, ImportedDecklist,
};

/// Parses an MTGGoldfish `.txt` decklist export.
///
/// Supports:
/// - `Commander`, `Companion`, `Deck`, `Main`, `Main Deck`, `Sideboard`, `Maybeboard`
///   headers (with or without leading `//` or trailing `:`).
/// - Partner, Background, and Doctor's Companion section headers.
/// - MTGGoldfish printing syntax: `1 Sol Ring <263> [C21] (F)` and `(E)`.
/// - `// Name: <deck name>` metadata comments.
/// - Blank-line transition from `Commander` or `Mainboard` to `Sideboard` when no
///   explicit section header is present.
pub fn parse_mtggoldfish_text(input: &str) -> Result<ImportedDecklist, ImportError> {
    let mut deck = ImportedDecklist::new(DecklistFormat::MtgaText, 0);
    let mut current_section = DeckSection::Mainboard;
    let mut current_slot_tag: Option<&'static str> = None;
    let mut saw_explicit_main_or_side = false;
    let mut saw_commander_card = false;
    let mut saw_main_card = false;
    let mut blank_after_commander = false;
    let mut blank_after_main = false;

    for (idx, raw_line) in strip_bom(input).lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() {
            if saw_commander_card && current_section == DeckSection::Commander {
                blank_after_commander = true;
            } else if saw_main_card && !saw_explicit_main_or_side {
                blank_after_main = true;
            }
            continue;
        }

        if let Some(comment) = line.strip_prefix("//") {
            let text = comment.trim();
            if let Some(name) = text
                .strip_prefix("NAME:")
                .or_else(|| text.strip_prefix("Name:"))
            {
                let trimmed = name.trim();
                if !trimmed.is_empty() {
                    deck.deck_name = Some(trimmed.to_string());
                }
                continue;
            }
            if let Some((sec, slot_tag)) = mtggoldfish_header(text) {
                current_section = sec;
                current_slot_tag = slot_tag;
                blank_after_commander = false;
                if matches!(sec, DeckSection::Mainboard | DeckSection::Sideboard) {
                    saw_explicit_main_or_side = true;
                    blank_after_main = false;
                }
                continue;
            }
            continue;
        }

        if let Some(name) = line
            .strip_prefix("Name:")
            .or_else(|| line.strip_prefix("name:"))
        {
            let trimmed = name.trim();
            if !trimmed.is_empty() {
                deck.deck_name = Some(trimmed.to_string());
            }
            continue;
        }

        if let Some((sec, slot_tag)) = mtggoldfish_header(line) {
            current_section = sec;
            current_slot_tag = slot_tag;
            blank_after_commander = false;
            if matches!(sec, DeckSection::Mainboard | DeckSection::Sideboard) {
                saw_explicit_main_or_side = true;
                blank_after_main = false;
            }
            continue;
        }

        if let Some(mut parsed) = parse_rich_card_line(line, line_no) {
            if blank_after_commander && current_section == DeckSection::Commander {
                current_section = DeckSection::Mainboard;
                current_slot_tag = None;
                blank_after_commander = false;
            } else if blank_after_main && current_section == DeckSection::Mainboard {
                current_section = DeckSection::Sideboard;
                blank_after_main = false;
            }
            let target = parsed.section_override.unwrap_or(current_section);
            if target == DeckSection::Commander {
                saw_commander_card = true;
            } else if target == DeckSection::Mainboard {
                saw_main_card = true;
            }
            if let Some(tag) = current_slot_tag
                && matches!(target, DeckSection::Commander | DeckSection::Companion)
            {
                push_category_unique(&mut parsed.entry, tag);
            }
            deck.push_entry(target, parsed.entry);
        } else {
            deck.warnings.push(ImportWarning::new(
                Some(line_no),
                format!("MTGGoldfish: {}", diagnose_unparseable_line(line)),
                Some(line),
            ));
        }
    }

    if deck.total_cards() == 0 {
        return Err(ImportError::NoCardsFound);
    }
    deck.recompute_digest();
    Ok(deck)
}

fn mtggoldfish_header(line: &str) -> Option<(DeckSection, Option<&'static str>)> {
    if let Some(hit) = parse_commander_family_header(line) {
        return Some(hit);
    }
    let cleaned = line
        .trim()
        .trim_end_matches(':')
        .trim()
        .to_ascii_lowercase();
    match cleaned.as_str() {
        "deck" | "main" | "main deck" | "mainboard" => Some((DeckSection::Mainboard, None)),
        "sideboard" | "sb" => Some((DeckSection::Sideboard, None)),
        "maybeboard" | "maybe" | "considering" => Some((DeckSection::Maybeboard, None)),
        _ => None,
    }
}

/// Deterministically exports an `ImportedDecklist` into MTGGoldfish `.txt` format.
#[must_use]
pub fn export_mtggoldfish_text(deck: &ImportedDecklist) -> String {
    let mut out = String::new();
    let mut first = true;
    if let Some(name) = &deck.deck_name {
        let _ = writeln!(out, "// Name: {name}");
        first = false;
    }

    let write_entry = |buf: &mut String, entry: &DeckEntry| {
        let _ = write!(buf, "{} {}", entry.quantity, entry.export_name());
        if let Some(cn) = &entry.collector_number {
            let _ = write!(buf, " <{cn}>");
        }
        if let Some(set) = &entry.set_code {
            let _ = write!(buf, " [{}]", set.to_ascii_uppercase());
        }
        if entry.etched {
            buf.push_str(" (E)");
        } else if entry.foil {
            buf.push_str(" (F)");
        }
        buf.push('\n');
    };

    for (header, entries) in [
        ("Commander", &deck.commanders),
        ("Companion", &deck.companions),
        ("Deck", &deck.mainboard),
        ("Sideboard", &deck.sideboard),
        ("Maybeboard", &deck.maybeboard),
    ] {
        if entries.is_empty() {
            continue;
        }
        if !first {
            out.push('\n');
        }
        first = false;
        let _ = writeln!(out, "{header}");
        for entry in entries {
            write_entry(&mut out, entry);
        }
    }

    out
}
