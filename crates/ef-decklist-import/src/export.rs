use std::collections::BTreeMap;
use std::fmt::Write;

use serde_json::{Map, Value, json};

use crate::parsers::csv_common::escape_csv_field;
use crate::types::{DeckEntry, DeckSection, DecklistFormat, ImportedDecklist};
use crate::xml::escape_xml;

/// Deterministically exports a canonical `ImportedDecklist` into the requested format.
#[must_use]
pub fn export_decklist(deck: &ImportedDecklist, target: DecklistFormat) -> String {
    match target {
        DecklistFormat::MoxfieldText => export_moxfield_text(deck),
        DecklistFormat::MoxfieldJson => export_moxfield_json(deck),
        DecklistFormat::ArchidektText => export_archidekt_text(deck),
        DecklistFormat::ArchidektCsv => export_archidekt_csv(deck),
        DecklistFormat::ArchidektJson => export_archidekt_json(deck),
        DecklistFormat::MtgaText => export_mtga_text(deck),
        DecklistFormat::MtgoDek => export_mtgo_dek(deck),
        DecklistFormat::MtgoText => export_mtgo_text(deck),
        DecklistFormat::EdhrecText => export_edhrec_text(deck),
        DecklistFormat::TappedOutText => export_tappedout_text(deck),
        DecklistFormat::CockatriceCod => export_cockatrice_cod(deck),
        DecklistFormat::CsvGeneric => export_csv_generic(deck),
        DecklistFormat::ScryfallJson => export_scryfall_json(deck),
    }
}

fn push_printing_suffix(out: &mut String, entry: &DeckEntry) {
    if let Some(set) = &entry.set_code {
        let _ = write!(out, " ({})", set.to_ascii_uppercase());
        if let Some(cn) = &entry.collector_number {
            let _ = write!(out, " {cn}");
        }
    }
}

fn finish_label(entry: &DeckEntry) -> &'static str {
    if entry.etched {
        "etched"
    } else if entry.foil {
        "foil"
    } else {
        "nonfoil"
    }
}

fn export_moxfield_text(deck: &ImportedDecklist) -> String {
    let mut out = String::new();
    if let Some(name) = &deck.deck_name {
        let _ = writeln!(out, "Name: {name}");
        out.push('\n');
    }

    let sections = [
        ("COMMANDER:", &deck.commanders),
        ("COMPANION:", &deck.companions),
        ("DECK:", &deck.mainboard),
        ("SIDEBOARD:", &deck.sideboard),
        ("MAYBEBOARD:", &deck.maybeboard),
    ];

    let mut first = true;
    for (header, entries) in sections {
        if entries.is_empty() {
            continue;
        }
        if !first {
            out.push('\n');
        }
        first = false;
        let _ = writeln!(out, "{header}");
        for entry in entries {
            let _ = write!(out, "{} {}", entry.quantity, entry.export_name());
            push_printing_suffix(&mut out, entry);
            if entry.etched {
                out.push_str(" *E*");
            } else if entry.foil {
                out.push_str(" *F*");
            }
            for cat in &entry.categories {
                let tag = cat.replace(' ', "_");
                let _ = write!(out, " #{tag}");
            }
            out.push('\n');
        }
    }
    out
}

fn export_moxfield_json(deck: &ImportedDecklist) -> String {
    let build_board = |entries: &[DeckEntry]| -> Value {
        let mut cards = Map::new();
        for (idx, entry) in entries.iter().enumerate() {
            let mut key = entry.export_name().to_string();
            if cards.contains_key(&key) {
                key = format!("{}#{}", entry.export_name(), idx + 1);
            }
            let mut card_obj = Map::new();
            card_obj.insert("name".to_string(), json!(entry.export_name()));
            if let Some(set) = &entry.set_code {
                card_obj.insert("set".to_string(), json!(set.to_ascii_lowercase()));
            }
            if let Some(cn) = &entry.collector_number {
                card_obj.insert("cn".to_string(), json!(cn));
            }
            let mut item = Map::new();
            item.insert("quantity".to_string(), json!(entry.quantity));
            item.insert("finish".to_string(), json!(finish_label(entry)));
            item.insert("isFoil".to_string(), json!(entry.foil));
            item.insert("isEtched".to_string(), json!(entry.etched));
            item.insert("card".to_string(), Value::Object(card_obj));
            if !entry.categories.is_empty() {
                item.insert("tags".to_string(), json!(entry.categories));
            }
            cards.insert(key, Value::Object(item));
        }
        json!({ "cards": cards })
    };

    let mut root = Map::new();
    if let Some(name) = &deck.deck_name {
        root.insert("name".to_string(), json!(name));
    }
    root.insert(
        "boards".to_string(),
        json!({
            "commanders": build_board(&deck.commanders),
            "companions": build_board(&deck.companions),
            "mainboard": build_board(&deck.mainboard),
            "sideboard": build_board(&deck.sideboard),
            "maybeboard": build_board(&deck.maybeboard),
        }),
    );

    serde_json::to_string_pretty(&Value::Object(root)).unwrap_or_else(|_| "{}".to_string())
}

fn export_archidekt_text(deck: &ImportedDecklist) -> String {
    let mut out = String::new();
    let emit_entry = |out: &mut String, entry: &DeckEntry, zone_cat: Option<&str>| {
        let _ = write!(out, "{}x {}", entry.quantity, entry.export_name());
        push_printing_suffix(out, entry);
        if entry.etched {
            out.push_str(" *E*");
        } else if entry.foil {
            out.push_str(" *F*");
        }
        let mut cats = Vec::new();
        if let Some(zc) = zone_cat {
            cats.push(zc.to_string());
        } else {
            cats.extend(entry.categories.iter().cloned());
        }
        if !cats.is_empty() {
            let _ = write!(out, " [{}]", cats.join(","));
        } else if zone_cat.is_none() {
            out.push_str(" [Mainboard]");
        }
        out.push('\n');
    };

    for entry in &deck.commanders {
        emit_entry(&mut out, entry, Some("Commander{top}"));
    }
    for entry in &deck.companions {
        emit_entry(&mut out, entry, Some("Companion"));
    }
    for entry in &deck.mainboard {
        emit_entry(&mut out, entry, None);
    }
    for entry in &deck.sideboard {
        emit_entry(&mut out, entry, Some("Sideboard"));
    }
    for entry in &deck.maybeboard {
        emit_entry(&mut out, entry, Some("Maybeboard"));
    }
    out
}

fn export_archidekt_csv(deck: &ImportedDecklist) -> String {
    let mut out = String::from("Quantity,Name,Edition,Collector Number,Categories,Foil\n");
    for (section, zone_label) in [
        (DeckSection::Commander, Some("Commander")),
        (DeckSection::Companion, Some("Companion")),
        (DeckSection::Mainboard, None),
        (DeckSection::Sideboard, Some("Sideboard")),
        (DeckSection::Maybeboard, Some("Maybeboard")),
    ] {
        for entry in deck.section_entries(section) {
            let mut cats = Vec::new();
            if let Some(zl) = zone_label {
                cats.push(zl.to_string());
            }
            cats.extend(entry.categories.iter().cloned());
            let foil_str = if entry.etched {
                "etched"
            } else if entry.foil {
                "foil"
            } else {
                ""
            };
            let _ = writeln!(
                out,
                "{},{},{},{},{},{}",
                entry.quantity,
                escape_csv_field(entry.export_name()),
                escape_csv_field(entry.set_code.as_deref().unwrap_or("")),
                escape_csv_field(entry.collector_number.as_deref().unwrap_or("")),
                escape_csv_field(&cats.join(",")),
                foil_str
            );
        }
    }
    out
}

fn export_archidekt_json(deck: &ImportedDecklist) -> String {
    let mut cards = Vec::new();
    for (section, zone_label) in [
        (DeckSection::Commander, Some("Commander")),
        (DeckSection::Companion, Some("Companion")),
        (DeckSection::Mainboard, None),
        (DeckSection::Sideboard, Some("Sideboard")),
        (DeckSection::Maybeboard, Some("Maybeboard")),
    ] {
        for entry in deck.section_entries(section) {
            let mut categories = Vec::new();
            if let Some(zl) = zone_label {
                categories.push(zl.to_string());
            }
            categories.extend(entry.categories.iter().cloned());

            let mut card_obj = Map::new();
            card_obj.insert(
                "oracleCard".to_string(),
                json!({ "name": entry.export_name() }),
            );
            if let Some(set) = &entry.set_code {
                card_obj.insert(
                    "edition".to_string(),
                    json!({ "editioncode": set.to_ascii_lowercase() }),
                );
            }
            if let Some(cn) = &entry.collector_number {
                card_obj.insert("collectorNumber".to_string(), json!(cn));
            }
            let modifier = if entry.etched {
                "Etched"
            } else if entry.foil {
                "Foil"
            } else {
                "Normal"
            };
            cards.push(json!({
                "quantity": entry.quantity,
                "categories": categories,
                "modifier": modifier,
                "card": Value::Object(card_obj),
            }));
        }
    }

    let mut root = Map::new();
    if let Some(name) = &deck.deck_name {
        root.insert("name".to_string(), json!(name));
    }
    root.insert("deckFormat".to_string(), json!(3));
    root.insert("cards".to_string(), Value::Array(cards));

    serde_json::to_string_pretty(&Value::Object(root)).unwrap_or_else(|_| "{}".to_string())
}

fn export_mtga_text(deck: &ImportedDecklist) -> String {
    let mut out = String::new();
    let mut first = true;
    if let Some(name) = &deck.deck_name {
        let _ = writeln!(out, "About\nName {name}");
        first = false;
    }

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
            let _ = write!(out, "{} {}", entry.quantity, entry.export_name());
            push_printing_suffix(&mut out, entry);
            out.push('\n');
        }
    }
    out
}

fn export_mtgo_dek(deck: &ImportedDecklist) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    if let Some(name) = &deck.deck_name {
        let _ = writeln!(out, "<Deck Name=\"{}\">", escape_xml(name));
    } else {
        out.push_str("<Deck>\n");
    }
    for entry in &deck.commanders {
        let _ = writeln!(
            out,
            "  <Cards CatID=\"0\" Quantity=\"{}\" Sideboard=\"false\" Commander=\"true\" Name=\"{}\"/>",
            entry.quantity,
            escape_xml(entry.export_name())
        );
    }
    for entry in &deck.companions {
        let _ = writeln!(
            out,
            "  <Cards CatID=\"0\" Quantity=\"{}\" Sideboard=\"true\" Companion=\"true\" Name=\"{}\"/>",
            entry.quantity,
            escape_xml(entry.export_name())
        );
    }
    for entry in &deck.mainboard {
        let _ = writeln!(
            out,
            "  <Cards CatID=\"0\" Quantity=\"{}\" Sideboard=\"false\" Name=\"{}\"/>",
            entry.quantity,
            escape_xml(entry.export_name())
        );
    }
    for entry in &deck.sideboard {
        let _ = writeln!(
            out,
            "  <Cards CatID=\"0\" Quantity=\"{}\" Sideboard=\"true\" Name=\"{}\"/>",
            entry.quantity,
            escape_xml(entry.export_name())
        );
    }
    out.push_str("</Deck>\n");
    out
}

fn export_mtgo_text(deck: &ImportedDecklist) -> String {
    let mut out = String::new();
    for entry in deck.commanders.iter().chain(&deck.mainboard) {
        let _ = writeln!(out, "{} {}", entry.quantity, entry.export_name());
    }
    if !deck.sideboard.is_empty() {
        out.push('\n');
        for entry in &deck.sideboard {
            let _ = writeln!(out, "{} {}", entry.quantity, entry.export_name());
        }
    }
    out
}

fn export_edhrec_text(deck: &ImportedDecklist) -> String {
    let mut out = String::new();
    if !deck.commanders.is_empty() {
        out.push_str("Commander\n");
        for entry in &deck.commanders {
            let _ = writeln!(out, "{}x {}", entry.quantity, entry.export_name());
        }
        out.push('\n');
    }

    if !deck.companions.is_empty() {
        out.push_str("Companion\n");
        for entry in &deck.companions {
            let _ = writeln!(out, "{}x {}", entry.quantity, entry.export_name());
        }
        out.push('\n');
    }

    if !deck.mainboard.is_empty() {
        let mut grouped: BTreeMap<String, Vec<&DeckEntry>> = BTreeMap::new();
        for entry in &deck.mainboard {
            let cat = entry
                .categories
                .first()
                .cloned()
                .unwrap_or_else(|| "Cards".to_string());
            grouped.entry(cat).or_default().push(entry);
        }
        for (cat, entries) in grouped {
            let count: u32 = entries
                .iter()
                .fold(0_u32, |acc, e| acc.saturating_add(e.quantity));
            let _ = writeln!(out, "{cat} ({count})");
            for entry in entries {
                let _ = writeln!(out, "{}x {}", entry.quantity, entry.export_name());
            }
            out.push('\n');
        }
    }

    if !deck.sideboard.is_empty() {
        out.push_str("Sideboard\n");
        for entry in &deck.sideboard {
            let _ = writeln!(out, "{}x {}", entry.quantity, entry.export_name());
        }
    }
    out
}

fn export_tappedout_text(deck: &ImportedDecklist) -> String {
    let mut out = String::new();
    if let Some(name) = &deck.deck_name {
        let _ = writeln!(out, "// NAME: {name}");
    }
    for entry in &deck.commanders {
        let _ = write!(out, "{}x {}", entry.quantity, entry.export_name());
        if let Some(set) = &entry.set_code {
            let _ = write!(out, " [{set}]");
        }
        if entry.etched {
            out.push_str(" *E*");
        } else if entry.foil {
            out.push_str(" *F*");
        }
        out.push_str(" *CMDR*\n");
    }
    for entry in &deck.companions {
        let _ = write!(out, "{}x {}", entry.quantity, entry.export_name());
        if let Some(set) = &entry.set_code {
            let _ = write!(out, " [{set}]");
        }
        out.push_str(" #Companion\n");
    }
    for entry in &deck.mainboard {
        let _ = write!(out, "{}x {}", entry.quantity, entry.export_name());
        if let Some(set) = &entry.set_code {
            let _ = write!(out, " [{set}]");
        }
        if entry.etched {
            out.push_str(" *E*");
        } else if entry.foil {
            out.push_str(" *F*");
        }
        out.push('\n');
    }
    for entry in &deck.sideboard {
        let _ = write!(out, "SB: {} {}", entry.quantity, entry.export_name());
        if let Some(set) = &entry.set_code {
            let _ = write!(out, " [{set}]");
        }
        out.push('\n');
    }
    if !deck.maybeboard.is_empty() {
        out.push_str("// Maybeboard\n");
        for entry in &deck.maybeboard {
            let _ = writeln!(out, "{}x {}", entry.quantity, entry.export_name());
        }
    }
    out
}

fn export_cockatrice_cod(deck: &ImportedDecklist) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str("<cockatrice_deck version=\"1\">\n");
    if let Some(name) = &deck.deck_name {
        let _ = writeln!(out, "  <deckname>{}</deckname>", escape_xml(name));
    }
    for (zone_name, entries) in [
        ("commander", &deck.commanders),
        ("companion", &deck.companions),
        ("main", &deck.mainboard),
        ("side", &deck.sideboard),
        ("maybe", &deck.maybeboard),
    ] {
        if entries.is_empty() {
            continue;
        }
        let _ = writeln!(out, "  <zone name=\"{zone_name}\">");
        for entry in entries {
            let _ = write!(
                out,
                "    <card number=\"{}\" name=\"{}\"",
                entry.quantity,
                escape_xml(entry.export_name())
            );
            if let Some(set) = &entry.set_code {
                let _ = write!(out, " setShortName=\"{}\"", escape_xml(set));
            }
            if let Some(cn) = &entry.collector_number {
                let _ = write!(out, " collectorNumber=\"{}\"", escape_xml(cn));
            }
            out.push_str("/>\n");
        }
        out.push_str("  </zone>\n");
    }
    out.push_str("</cockatrice_deck>\n");
    out
}

fn export_csv_generic(deck: &ImportedDecklist) -> String {
    let mut out = String::from("Count,Name,Set code,Collector number,Foil,Section\n");
    for (section, label) in [
        (DeckSection::Commander, "Commander"),
        (DeckSection::Companion, "Companion"),
        (DeckSection::Mainboard, "Mainboard"),
        (DeckSection::Sideboard, "Sideboard"),
        (DeckSection::Maybeboard, "Maybeboard"),
    ] {
        for entry in deck.section_entries(section) {
            let foil_str = if entry.etched {
                "etched"
            } else if entry.foil {
                "foil"
            } else {
                ""
            };
            let _ = writeln!(
                out,
                "{},{},{},{},{},{}",
                entry.quantity,
                escape_csv_field(entry.export_name()),
                escape_csv_field(entry.set_code.as_deref().unwrap_or("")),
                escape_csv_field(entry.collector_number.as_deref().unwrap_or("")),
                foil_str,
                label
            );
        }
    }
    out
}

fn export_scryfall_json(deck: &ImportedDecklist) -> String {
    let build_section = |entries: &[DeckEntry]| -> Value {
        let items: Vec<Value> = entries
            .iter()
            .map(|entry| {
                let mut digest = Map::new();
                digest.insert("name".to_string(), json!(entry.export_name()));
                if let Some(set) = &entry.set_code {
                    digest.insert("set".to_string(), json!(set.to_ascii_lowercase()));
                }
                if let Some(cn) = &entry.collector_number {
                    digest.insert("collector_number".to_string(), json!(cn));
                }
                json!({
                    "count": entry.quantity,
                    "finish": finish_label(entry),
                    "card_digest": Value::Object(digest),
                })
            })
            .collect();
        Value::Array(items)
    };

    let mut root = Map::new();
    if let Some(name) = &deck.deck_name {
        root.insert("name".to_string(), json!(name));
    }
    root.insert(
        "entries".to_string(),
        json!({
            "commanders": build_section(&deck.commanders),
            "companions": build_section(&deck.companions),
            "mainboard": build_section(&deck.mainboard),
            "sideboard": build_section(&deck.sideboard),
            "outside": build_section(&deck.maybeboard),
        }),
    );

    serde_json::to_string_pretty(&Value::Object(root)).unwrap_or_else(|_| "{}".to_string())
}
