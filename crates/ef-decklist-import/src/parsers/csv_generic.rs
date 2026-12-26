use crate::normalize::{normalize_card_name, strip_bom, zone_from_label};
use crate::parsers::csv_common::{parse_csv_records, parse_foil_flags};
use crate::parsers::text_common::push_category_unique;
use crate::types::{
    DeckEntry, DeckSection, DecklistFormat, ImportError, ImportWarning, ImportedDecklist,
};

/// Flexible CSV parser supporting ManaBox, Deckbox, and Scryfall CSV exports.
pub fn parse_csv_generic(input: &str) -> Result<ImportedDecklist, ImportError> {
    let records = parse_csv_records(strip_bom(input));
    let Some((_, header)) = records.first() else {
        return Err(ImportError::CsvParse("missing CSV header row".to_string()));
    };

    let norm_header: Vec<String> = header
        .iter()
        .map(|h| h.trim().to_ascii_lowercase().replace(['_', '-'], " "))
        .collect();

    let col = |names: &[&str]| -> Option<usize> {
        norm_header
            .iter()
            .position(|h| names.iter().any(|n| h == n))
    };

    let qty_idx = col(&["count", "quantity", "qty", "number", "amount"])
        .ok_or_else(|| ImportError::CsvParse("CSV missing quantity/count column".to_string()))?;
    let name_idx = col(&["name", "card name", "cardname", "card"])
        .ok_or_else(|| ImportError::CsvParse("CSV missing name/card name column".to_string()))?;
    let set_idx = col(&[
        "set code",
        "setcode",
        "edition",
        "edition code",
        "set",
        "expansion",
    ]);
    let cn_idx = col(&[
        "collector number",
        "collectornumber",
        "cn",
        "card number",
        "number in set",
    ]);
    let foil_idx = col(&["foil", "finish", "is foil"]);
    let zone_idx = col(&[
        "section",
        "zone",
        "board",
        "categories",
        "category",
        "binder name",
        "binder",
        "deck zone",
    ]);

    let mut deck = ImportedDecklist::new(DecklistFormat::CsvGeneric, 0);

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
                    format!("invalid CSV quantity '{qty_str}'"),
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
        if let Some(raw_zone) = zone_idx.and_then(|i| row.get(i)) {
            for part in raw_zone.split([',', ';']) {
                let label = part.trim();
                if label.is_empty() {
                    continue;
                }
                if let Some(z) = zone_from_label(label) {
                    section = z;
                } else {
                    push_category_unique(&mut entry, label);
                }
            }
        }

        deck.push_entry(section, entry);
    }

    Ok(deck)
}
