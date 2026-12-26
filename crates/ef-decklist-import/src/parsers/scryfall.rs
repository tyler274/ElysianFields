use serde_json::Value;

use crate::normalize::{normalize_card_name, strip_bom};
use crate::parsers::csv_common::parse_foil_flags;
use crate::types::{
    DeckEntry, DeckSection, DecklistFormat, ImportError, ImportWarning, ImportedDecklist,
};

/// Parses a Scryfall deck JSON payload (`entries.{commanders,companions,mainboard,sideboard,outside}`).
pub fn parse_scryfall_json(input: &str) -> Result<ImportedDecklist, ImportError> {
    let value: Value = serde_json::from_str(strip_bom(input))
        .map_err(|err| ImportError::JsonParse(err.to_string()))?;
    let mut deck = ImportedDecklist::new(DecklistFormat::ScryfallJson, 0);

    if let Some(name) = value.get("name").and_then(Value::as_str) {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            deck.deck_name = Some(trimmed.to_string());
        }
    }

    let Some(entries_obj) = value.get("entries").and_then(Value::as_object) else {
        return Err(ImportError::JsonParse(
            "Scryfall JSON missing top-level 'entries' object".to_string(),
        ));
    };

    for (key, section) in [
        ("commanders", DeckSection::Commander),
        ("companions", DeckSection::Companion),
        ("mainboard", DeckSection::Mainboard),
        ("sideboard", DeckSection::Sideboard),
        ("outside", DeckSection::Maybeboard),
        ("maybeboard", DeckSection::Maybeboard),
    ] {
        let Some(items) = entries_obj.get(key).and_then(Value::as_array) else {
            continue;
        };
        for (idx, item) in items.iter().enumerate() {
            let Some(obj) = item.as_object() else {
                deck.warnings.push(ImportWarning::new(
                    None,
                    format!("Scryfall entries.{key}[{idx}] is not an object"),
                    Option::<&str>::None,
                ));
                continue;
            };

            let quantity = obj
                .get("count")
                .or_else(|| obj.get("quantity"))
                .and_then(Value::as_u64)
                .and_then(|q| u32::try_from(q).ok())
                .unwrap_or(1);
            if quantity == 0 {
                continue;
            }

            let digest = obj.get("card_digest").and_then(Value::as_object);
            let raw_name = digest
                .and_then(|d| d.get("name"))
                .and_then(Value::as_str)
                .or_else(|| obj.get("name").and_then(Value::as_str))
                .unwrap_or("")
                .trim()
                .to_string();
            if raw_name.is_empty() {
                deck.warnings.push(ImportWarning::new(
                    None,
                    format!("Scryfall entries.{key}[{idx}] missing card name"),
                    Option::<&str>::None,
                ));
                continue;
            }

            let set_code = digest
                .and_then(|d| d.get("set"))
                .and_then(Value::as_str)
                .or_else(|| obj.get("set").and_then(Value::as_str))
                .map(|s| s.trim().to_ascii_uppercase())
                .filter(|s| !s.is_empty());

            let collector_number = digest
                .and_then(|d| d.get("collector_number"))
                .and_then(Value::as_str)
                .or_else(|| obj.get("collector_number").and_then(Value::as_str))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());

            let (foil, etched) = obj
                .get("finish")
                .and_then(Value::as_str)
                .map(parse_foil_flags)
                .unwrap_or_else(|| {
                    (
                        obj.get("foil").and_then(Value::as_bool).unwrap_or(false),
                        obj.get("etched").and_then(Value::as_bool).unwrap_or(false),
                    )
                });

            deck.push_entry(
                section,
                DeckEntry {
                    quantity,
                    normalized_name: normalize_card_name(&raw_name),
                    raw_name,
                    set_code,
                    collector_number,
                    foil,
                    etched,
                    categories: Vec::new(),
                    line_number: None,
                },
            );
        }
    }

    Ok(deck)
}
