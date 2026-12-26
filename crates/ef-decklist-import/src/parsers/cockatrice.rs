use crate::normalize::{normalize_card_name, strip_bom};
use crate::types::{
    DeckEntry, DeckSection, DecklistFormat, ImportError, ImportWarning, ImportedDecklist,
};
use crate::xml::{extract_element_text, find_elements, find_start_tags, strip_xml_comments_and_pi};

/// Parses a Cockatrice `.cod` XML deck file.
pub fn parse_cockatrice_cod(input: &str) -> Result<ImportedDecklist, ImportError> {
    let cleaned = strip_xml_comments_and_pi(strip_bom(input));
    let zones = find_elements(&cleaned, "zone");
    if zones.is_empty() && find_start_tags(&cleaned, "cockatrice_deck").is_empty() {
        return Err(ImportError::XmlParse(
            "Cockatrice .cod XML missing <cockatrice_deck> or <zone> elements".to_string(),
        ));
    }

    let mut deck = ImportedDecklist::new(DecklistFormat::CockatriceCod, 0);
    if let Some(name) = extract_element_text(&cleaned, "deckname")
        && !name.trim().is_empty()
    {
        deck.deck_name = Some(name);
    }

    for (zone_tag, inner_xml) in zones {
        let zone_name = zone_tag
            .attr("name")
            .unwrap_or("main")
            .trim()
            .to_ascii_lowercase();
        let section = match zone_name.as_str() {
            "main" | "mainboard" | "deck" => DeckSection::Mainboard,
            "side" | "sideboard" => DeckSection::Sideboard,
            "commander" | "commanders" | "cmdr" => DeckSection::Commander,
            "companion" | "companions" => DeckSection::Companion,
            "maybe" | "maybeboard" | "considering" => DeckSection::Maybeboard,
            "tokens" | "token" => continue,
            other => {
                deck.warnings.push(ImportWarning::new(
                    None,
                    format!("unknown Cockatrice zone '{other}' mapped to mainboard"),
                    Option::<&str>::None,
                ));
                DeckSection::Mainboard
            }
        };

        for card_tag in find_start_tags(&inner_xml, "card") {
            let Some(raw_name) = card_tag
                .attr("name")
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                deck.warnings.push(ImportWarning::new(
                    None,
                    "Cockatrice <card> element missing name attribute",
                    Option::<&str>::None,
                ));
                continue;
            };
            let qty_str = card_tag.attr("number").unwrap_or("1");
            let quantity = match qty_str.trim().parse::<u32>() {
                Ok(q) if q > 0 => q,
                _ => {
                    deck.warnings.push(ImportWarning::new(
                        None,
                        format!("invalid Cockatrice card number '{qty_str}'"),
                        Some(raw_name),
                    ));
                    continue;
                }
            };
            let set_code = card_tag
                .attr("setShortName")
                .or_else(|| card_tag.attr("set"))
                .map(|s| s.trim().to_ascii_uppercase())
                .filter(|s| !s.is_empty());
            let collector_number = card_tag
                .attr("collectorNumber")
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());

            deck.push_entry(
                section,
                DeckEntry {
                    quantity,
                    raw_name: raw_name.to_string(),
                    normalized_name: normalize_card_name(raw_name),
                    set_code,
                    collector_number,
                    foil: false,
                    etched: false,
                    categories: Vec::new(),
                    line_number: None,
                },
            );
        }
    }

    Ok(deck)
}
