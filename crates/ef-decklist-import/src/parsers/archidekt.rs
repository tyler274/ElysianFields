use serde_json::Value;

use crate::normalize::{normalize_card_name, strip_bom, zone_from_label};
use crate::parsers::csv_common::{parse_csv_records, parse_foil_flags};
use crate::parsers::text_common::{
    diagnose_unparseable_line, parse_rich_card_line, push_category_unique,
};
use crate::types::{
    DeckEntry, DeckSection, DecklistFormat, ImportError, ImportWarning, ImportedDecklist,
};

/// Parses an Archidekt plain-text decklist (`1x Name (SET) 123 [Commander{top}] #Tag ^Have,#hex^`).
pub fn parse_archidekt_text(input: &str) -> Result<ImportedDecklist, ImportError> {
    let mut deck = ImportedDecklist::new(DecklistFormat::ArchidektText, 0);
    let mut current_section = DeckSection::Mainboard;

    for (idx, raw_line) in strip_bom(input).lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let inner = &line[1..line.len() - 1];
            if let Some(zone) = zone_from_label(inner) {
                current_section = zone;
                continue;
            }
        }
        if let Some(zone) = zone_from_label(line.trim_end_matches(':'))
            && !line.contains(' ')
        {
            current_section = zone;
            continue;
        }

        if let Some(parsed) = parse_rich_card_line(line, line_no) {
            let target = parsed.section_override.unwrap_or(current_section);
            deck.push_entry(target, parsed.entry);
        } else {
            deck.warnings.push(ImportWarning::new(
                Some(line_no),
                format!("Archidekt: {}", diagnose_unparseable_line(line)),
                Some(line),
            ));
        }
    }

    Ok(deck)
}

/// Parses an Archidekt CSV export (`Quantity,Name,Edition,Collector Number,Categories,Foil`).
pub fn parse_archidekt_csv(input: &str) -> Result<ImportedDecklist, ImportError> {
    let records = parse_csv_records(strip_bom(input));
    let Some((_, header)) = records.first() else {
        return Err(ImportError::CsvParse("missing CSV header row".to_string()));
    };

    let col = |names: &[&str]| -> Option<usize> {
        header
            .iter()
            .position(|h| names.iter().any(|n| h.trim().eq_ignore_ascii_case(n)))
    };

    let qty_idx = col(&["quantity", "count", "qty"]).ok_or_else(|| {
        ImportError::CsvParse("Archidekt CSV missing Quantity column".to_string())
    })?;
    let name_idx = col(&["name", "card name"])
        .ok_or_else(|| ImportError::CsvParse("Archidekt CSV missing Name column".to_string()))?;
    let set_idx = col(&["edition", "set code", "set"]);
    let cn_idx = col(&["collector number", "collectornumber", "cn"]);
    let cat_idx = col(&["categories", "category"]);
    let foil_idx = col(&["foil", "finish"]);

    let mut deck = ImportedDecklist::new(DecklistFormat::ArchidektCsv, 0);

    for (line_no, row) in records.iter().skip(1) {
        let raw_name = row.get(name_idx).map(|s| s.trim()).unwrap_or("");
        if raw_name.is_empty() {
            deck.warnings.push(ImportWarning::new(
                Some(*line_no),
                "CSV row missing card name",
                Option::<&str>::None,
            ));
            continue;
        }
        let qty_str = row.get(qty_idx).map(|s| s.trim()).unwrap_or("1");
        let quantity = match qty_str.parse::<u32>() {
            Ok(q) if q > 0 => q,
            _ => {
                deck.warnings.push(ImportWarning::new(
                    Some(*line_no),
                    format!("invalid quantity '{qty_str}'"),
                    Some(raw_name),
                ));
                continue;
            }
        };

        let set_code = set_idx
            .and_then(|i| row.get(i))
            .map(|s| s.trim().to_ascii_uppercase())
            .filter(|s| !s.is_empty());
        let collector_number = cn_idx
            .and_then(|i| row.get(i))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let (foil, etched) = foil_idx
            .and_then(|i| row.get(i))
            .map(|s| parse_foil_flags(s))
            .unwrap_or((false, false));

        let mut entry = DeckEntry {
            quantity,
            raw_name: raw_name.to_string(),
            normalized_name: normalize_card_name(raw_name),
            set_code,
            collector_number,
            foil,
            etched,
            categories: Vec::new(),
            line_number: Some(*line_no),
        };

        let mut section = DeckSection::Mainboard;
        if let Some(raw_cats) = cat_idx.and_then(|i| row.get(i)) {
            for part in raw_cats.split([',', ';']) {
                let cat = part.split('{').next().unwrap_or(part).trim();
                if cat.is_empty() {
                    continue;
                }
                if let Some(zone) = zone_from_label(cat) {
                    section = zone;
                    if zone != DeckSection::Mainboard {
                        continue;
                    }
                }
                push_category_unique(&mut entry, cat);
            }
        }

        deck.push_entry(section, entry);
    }

    Ok(deck)
}

/// Parses an Archidekt JSON export (`cards[].{quantity, categories, card.oracleCard.name}`).
pub fn parse_archidekt_json(input: &str) -> Result<ImportedDecklist, ImportError> {
    let value: Value = serde_json::from_str(strip_bom(input))
        .map_err(|err| ImportError::JsonParse(err.to_string()))?;
    let mut deck = ImportedDecklist::new(DecklistFormat::ArchidektJson, 0);

    if let Some(name) = value.get("name").and_then(Value::as_str) {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            deck.deck_name = Some(trimmed.to_string());
        }
    }

    let Some(cards) = value.get("cards").and_then(Value::as_array) else {
        return Err(ImportError::JsonParse(
            "Archidekt JSON missing top-level 'cards' array".to_string(),
        ));
    };

    for (idx, item) in cards.iter().enumerate() {
        let Some(obj) = item.as_object() else {
            deck.warnings.push(ImportWarning::new(
                None,
                format!("Archidekt cards[{idx}] is not an object"),
                Option::<&str>::None,
            ));
            continue;
        };

        let quantity = obj
            .get("quantity")
            .and_then(Value::as_u64)
            .and_then(|q| u32::try_from(q).ok())
            .unwrap_or(1);
        if quantity == 0 {
            continue;
        }

        let card_obj = obj.get("card").and_then(Value::as_object);
        let oracle_card = card_obj
            .and_then(|c| c.get("oracleCard"))
            .and_then(Value::as_object);
        let raw_name = oracle_card
            .and_then(|o| o.get("name"))
            .and_then(Value::as_str)
            .or_else(|| card_obj.and_then(|c| c.get("name")).and_then(Value::as_str))
            .or_else(|| obj.get("name").and_then(Value::as_str))
            .unwrap_or("")
            .trim()
            .to_string();
        if raw_name.is_empty() {
            deck.warnings.push(ImportWarning::new(
                None,
                format!("Archidekt cards[{idx}] missing card.oracleCard.name"),
                Option::<&str>::None,
            ));
            continue;
        }

        let set_code = card_obj
            .and_then(|c| c.get("edition"))
            .and_then(Value::as_object)
            .and_then(|e| e.get("editioncode").or_else(|| e.get("editionCode")))
            .and_then(Value::as_str)
            .map(|s| s.trim().to_ascii_uppercase())
            .filter(|s| !s.is_empty());

        let collector_number = card_obj
            .and_then(|c| {
                c.get("collectorNumber")
                    .or_else(|| c.get("collector_number"))
            })
            .and_then(Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let modifier = obj.get("modifier").and_then(Value::as_str).unwrap_or("");
        let (foil, etched) = parse_foil_flags(modifier);

        let mut entry = DeckEntry {
            quantity,
            normalized_name: normalize_card_name(&raw_name),
            raw_name,
            set_code,
            collector_number,
            foil,
            etched,
            categories: Vec::new(),
            line_number: None,
        };

        let mut section = DeckSection::Mainboard;
        if let Some(cats) = obj.get("categories").and_then(Value::as_array) {
            for cat in cats.iter().filter_map(Value::as_str) {
                let clean = cat.split('{').next().unwrap_or(cat).trim();
                if clean.is_empty() {
                    continue;
                }
                if let Some(zone) = zone_from_label(clean) {
                    section = zone;
                    if zone != DeckSection::Mainboard {
                        continue;
                    }
                }
                push_category_unique(&mut entry, clean);
            }
        }

        deck.push_entry(section, entry);
    }

    Ok(deck)
}
