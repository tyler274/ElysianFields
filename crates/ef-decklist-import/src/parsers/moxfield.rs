use serde_json::Value;

use crate::normalize::{normalize_card_name, strip_bom};
use crate::parsers::text_common::{
    diagnose_unparseable_line, parse_commander_family_header, parse_rich_card_line,
    push_category_unique,
};
use crate::types::{
    DeckEntry, DeckSection, DecklistFormat, ImportError, ImportWarning, ImportedDecklist,
};

/// Parses a Moxfield plain-text decklist (`COMMANDER:`, `DECK:`, `SIDEBOARD:`, `MAYBEBOARD:`, `COMPANION:`).
pub fn parse_moxfield_text(input: &str) -> Result<ImportedDecklist, ImportError> {
    let mut deck = ImportedDecklist::new(DecklistFormat::MoxfieldText, 0);
    let mut current_section = DeckSection::Mainboard;
    let mut current_slot_tag: Option<&'static str> = None;

    for (idx, raw_line) in strip_bom(input).lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(name) = line
            .strip_prefix("Name:")
            .or_else(|| line.strip_prefix("name:"))
        {
            let trimmed_name = name.trim();
            if !trimmed_name.is_empty() {
                deck.deck_name = Some(trimmed_name.to_string());
            }
            continue;
        }
        if line.eq_ignore_ascii_case("ABOUT") || line.eq_ignore_ascii_case("ABOUT:") {
            continue;
        }
        if let Some((sec, slot_tag)) = parse_commander_family_header(line) {
            current_section = sec;
            current_slot_tag = slot_tag;
            continue;
        }
        if let Some(section) = moxfield_header(line) {
            current_section = section;
            current_slot_tag = None;
            continue;
        }
        if line.starts_with("//") {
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
                format!("Moxfield: {}", diagnose_unparseable_line(line)),
                Some(line),
            ));
        }
    }

    Ok(deck)
}

fn moxfield_header(line: &str) -> Option<DeckSection> {
    let cleaned = line.trim().trim_end_matches(':').to_ascii_uppercase();
    if line.ends_with(':')
        || matches!(
            cleaned.as_str(),
            "COMMANDER" | "COMPANION" | "DECK" | "MAINBOARD" | "SIDEBOARD" | "MAYBEBOARD"
        )
    {
        match cleaned.as_str() {
            "COMMANDER" | "COMMANDERS" => Some(DeckSection::Commander),
            "COMPANION" | "COMPANIONS" => Some(DeckSection::Companion),
            "DECK" | "MAINBOARD" | "MAIN" => Some(DeckSection::Mainboard),
            "SIDEBOARD" => Some(DeckSection::Sideboard),
            "MAYBEBOARD" | "CONSIDERING" => Some(DeckSection::Maybeboard),
            _ => None,
        }
    } else {
        None
    }
}

/// Parses a Moxfield JSON export (`boards.{commanders,companions,mainboard,sideboard,maybeboard}.cards`).
pub fn parse_moxfield_json(input: &str) -> Result<ImportedDecklist, ImportError> {
    let value: Value = serde_json::from_str(strip_bom(input))
        .map_err(|err| ImportError::JsonParse(err.to_string()))?;
    let mut deck = ImportedDecklist::new(DecklistFormat::MoxfieldJson, 0);

    if let Some(name) = value.get("name").and_then(Value::as_str) {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            deck.deck_name = Some(trimmed.to_string());
        }
    }

    let Some(boards) = value.get("boards").and_then(Value::as_object) else {
        return Err(ImportError::JsonParse(
            "Moxfield JSON missing top-level 'boards' object".to_string(),
        ));
    };

    for (board_key, section) in [
        ("commanders", DeckSection::Commander),
        ("companions", DeckSection::Companion),
        ("mainboard", DeckSection::Mainboard),
        ("sideboard", DeckSection::Sideboard),
        ("maybeboard", DeckSection::Maybeboard),
    ] {
        let Some(board_obj) = boards.get(board_key).and_then(Value::as_object) else {
            continue;
        };
        let Some(cards_val) = board_obj.get("cards") else {
            continue;
        };
        match cards_val {
            Value::Object(cards_map) => {
                for (card_key, card_entry) in cards_map {
                    match parse_moxfield_card_entry(card_key, card_entry) {
                        Ok(entry) => deck.push_entry(section, entry),
                        Err(msg) => {
                            deck.warnings
                                .push(ImportWarning::new(None, msg, Some(card_key)))
                        }
                    }
                }
            }
            Value::Array(cards_arr) => {
                for (i, card_entry) in cards_arr.iter().enumerate() {
                    let fallback = format!("{board_key}[{i}]");
                    match parse_moxfield_card_entry(&fallback, card_entry) {
                        Ok(entry) => deck.push_entry(section, entry),
                        Err(msg) => {
                            deck.warnings
                                .push(ImportWarning::new(None, msg, Some(fallback)))
                        }
                    }
                }
            }
            _ => deck.warnings.push(ImportWarning::new(
                None,
                format!("unexpected type for boards.{board_key}.cards"),
                Option::<&str>::None,
            )),
        }
    }

    Ok(deck)
}

fn parse_moxfield_card_entry(key_name: &str, value: &Value) -> Result<DeckEntry, String> {
    let obj = value
        .as_object()
        .ok_or_else(|| "card entry is not a JSON object".to_string())?;
    let quantity = obj
        .get("quantity")
        .and_then(Value::as_u64)
        .and_then(|q| u32::try_from(q).ok())
        .unwrap_or(1);
    if quantity == 0 {
        return Err("card quantity must be >= 1".to_string());
    }

    let card_obj = obj.get("card").and_then(Value::as_object);
    let raw_name = card_obj
        .and_then(|c| c.get("name"))
        .and_then(Value::as_str)
        .or_else(|| obj.get("name").and_then(Value::as_str))
        .unwrap_or(key_name)
        .trim()
        .to_string();
    if raw_name.is_empty() {
        return Err("missing card name in Moxfield JSON entry".to_string());
    }

    let set_code = card_obj
        .and_then(|c| c.get("set"))
        .and_then(Value::as_str)
        .or_else(|| obj.get("set").and_then(Value::as_str))
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| !s.is_empty());

    let collector_number = card_obj
        .and_then(|c| c.get("cn").or_else(|| c.get("collector_number")))
        .and_then(Value::as_str)
        .or_else(|| obj.get("cn").and_then(Value::as_str))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let finish = obj
        .get("finish")
        .and_then(Value::as_str)
        .map(str::to_ascii_lowercase);
    let etched = obj
        .get("isEtched")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        || finish.as_deref() == Some("etched");
    let foil = obj.get("isFoil").and_then(Value::as_bool).unwrap_or(false)
        || finish.as_deref() == Some("foil");

    let mut categories = Vec::new();
    if let Some(tags) = obj.get("tags").and_then(Value::as_array) {
        for tag in tags.iter().filter_map(Value::as_str) {
            let clean = tag.trim();
            if !clean.is_empty() {
                categories.push(clean.to_string());
            }
        }
    }

    Ok(DeckEntry {
        quantity,
        normalized_name: normalize_card_name(&raw_name),
        raw_name,
        set_code,
        collector_number,
        foil,
        etched,
        categories,
        line_number: None,
    })
}
