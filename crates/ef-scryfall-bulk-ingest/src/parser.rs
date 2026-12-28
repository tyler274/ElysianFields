//! Offline parsers for Scryfall Bulk JSON (`oracle-cards`/`default-cards`) and MTGJSON `AtomicCards`.

use std::collections::HashMap;

use ef_format_ruleset_engine::FormatId;
use ef_mtg_rules::ColorIdentity;
use serde_json::{Map, Value};

use crate::normalize::{
    derive_commander_and_traits, fold_card_name, parse_color_identity_value, parse_mana_value_x2,
    parse_rarity, slugify_card_id,
};
use crate::types::{
    BulkCardRecord, BulkIngestError, CardFaceRecord, CardLayout, FormatLegalities, IngestOptions,
    IngestResult, IngestStats, LegalityStatus,
};

/// Maximum allowed offline bulk JSON/JSONL payload size in bytes (`256 MiB`).
pub const MAX_BULK_JSON_BYTES: usize = 256 * 1024 * 1024;

/// Parses a Scryfall `oracle-cards.json` or `default-cards.json` array using default options.
pub fn ingest_scryfall_json(json_str: &str) -> Result<IngestResult, BulkIngestError> {
    ingest_scryfall_json_with_options(json_str, &IngestOptions::default())
}

/// Parses a Scryfall bulk JSON array with explicit filtering and deduplication options.
pub fn ingest_scryfall_json_with_options(
    json_str: &str,
    options: &IngestOptions,
) -> Result<IngestResult, BulkIngestError> {
    if json_str.len() > MAX_BULK_JSON_BYTES {
        return Err(BulkIngestError::InvalidRoot {
            reason: format!(
                "bulk payload size {} exceeds maximum {MAX_BULK_JSON_BYTES} bytes",
                json_str.len()
            ),
        });
    }
    let root: Value = serde_json::from_str(json_str)?;
    let items = root
        .as_array()
        .ok_or_else(|| BulkIngestError::InvalidRoot {
            reason: "expected a JSON array of Scryfall card objects".to_owned(),
        })?;

    let mut stats = IngestStats {
        input_entries: items.len(),
        ..IngestStats::default()
    };
    let mut records: Vec<BulkCardRecord> = Vec::with_capacity(items.len());
    let mut seen: HashMap<String, usize> = HashMap::new();

    for (idx, item) in items.iter().enumerate() {
        let obj = item
            .as_object()
            .ok_or_else(|| BulkIngestError::InvalidRecord {
                name: format!("#{idx}"),
                reason: "expected JSON object element".to_owned(),
            })?;
        let layout = CardLayout::parse(get_str(obj, "layout").unwrap_or("normal"));
        if !options.include_non_playable && layout.is_non_playable() {
            stats.skipped_non_playable = stats.skipped_non_playable.saturating_add(1);
            continue;
        }
        let record = parse_scryfall_card(obj, layout, idx)?;
        insert_with_dedupe(record, options, &mut records, &mut seen, &mut stats);
    }

    finalize_stats(&records, &mut stats);
    Ok(IngestResult { records, stats })
}

/// Parses an MTGJSON `AtomicCards.json` payload (`{"data": {"Name": [faces...]}}`) using default options.
pub fn ingest_mtgjson_atomic(json_str: &str) -> Result<IngestResult, BulkIngestError> {
    ingest_mtgjson_atomic_with_options(json_str, &IngestOptions::default())
}

/// Parses an MTGJSON `AtomicCards.json` payload with explicit filtering and deduplication options.
pub fn ingest_mtgjson_atomic_with_options(
    json_str: &str,
    options: &IngestOptions,
) -> Result<IngestResult, BulkIngestError> {
    if json_str.len() > MAX_BULK_JSON_BYTES {
        return Err(BulkIngestError::InvalidRoot {
            reason: format!(
                "bulk payload size {} exceeds maximum {MAX_BULK_JSON_BYTES} bytes",
                json_str.len()
            ),
        });
    }
    let root: Value = serde_json::from_str(json_str)?;
    let data = root.get("data").and_then(Value::as_object).ok_or_else(|| {
        BulkIngestError::InvalidRoot {
            reason: "expected top-level `data` object mapping card names to face arrays".to_owned(),
        }
    })?;

    let mut stats = IngestStats {
        input_entries: data.len(),
        ..IngestStats::default()
    };
    let mut records: Vec<BulkCardRecord> = Vec::with_capacity(data.len());
    let mut seen: HashMap<String, usize> = HashMap::new();

    for (card_name, face_val) in data {
        let faces_arr = face_val
            .as_array()
            .ok_or_else(|| BulkIngestError::InvalidRecord {
                name: card_name.clone(),
                reason: "expected array of card face objects".to_owned(),
            })?;
        if faces_arr.is_empty() {
            return Err(BulkIngestError::InvalidRecord {
                name: card_name.clone(),
                reason: "card face array is empty".to_owned(),
            });
        }
        let first_obj = faces_arr[0]
            .as_object()
            .ok_or_else(|| BulkIngestError::InvalidRecord {
                name: card_name.clone(),
                reason: "face entry must be a JSON object".to_owned(),
            })?;
        let layout = CardLayout::parse(get_str(first_obj, "layout").unwrap_or("normal"));
        if !options.include_non_playable && layout.is_non_playable() {
            stats.skipped_non_playable = stats.skipped_non_playable.saturating_add(1);
            continue;
        }
        let record = parse_mtgjson_card(card_name, faces_arr, layout)?;
        insert_with_dedupe(record, options, &mut records, &mut seen, &mut stats);
    }

    finalize_stats(&records, &mut stats);
    Ok(IngestResult { records, stats })
}

fn parse_scryfall_card(
    obj: &Map<String, Value>,
    layout: CardLayout,
    idx: usize,
) -> Result<BulkCardRecord, BulkIngestError> {
    let name = get_str(obj, "name")
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| BulkIngestError::MissingField {
            field: "name",
            context: format!("scryfall entry #{idx}"),
        })?
        .trim()
        .to_owned();

    let id = get_str(obj, "oracle_id")
        .or_else(|| get_str(obj, "id"))
        .filter(|s| !s.is_empty())
        .map_or_else(|| slugify_card_id(&name), str::to_owned);

    let mut faces: Vec<CardFaceRecord> = Vec::new();
    if let Some(raw_faces) = obj.get("card_faces").and_then(Value::as_array) {
        for face_v in raw_faces {
            if let Some(fobj) = face_v.as_object() {
                faces.push(CardFaceRecord {
                    name: get_str(fobj, "name").unwrap_or("").trim().to_owned(),
                    mana_cost: get_str(fobj, "mana_cost").unwrap_or("").to_owned(),
                    type_line: get_str(fobj, "type_line").unwrap_or("").to_owned(),
                    oracle_text: get_str(fobj, "oracle_text").unwrap_or("").to_owned(),
                    colors: parse_color_identity_value(fobj.get("colors")),
                    power: get_opt_str(fobj, "power"),
                    toughness: get_opt_str(fobj, "toughness"),
                    loyalty: get_opt_str(fobj, "loyalty"),
                    defense: get_opt_str(fobj, "defense"),
                });
            }
        }
    }

    let mana_cost = get_str(obj, "mana_cost")
        .map(str::to_owned)
        .unwrap_or_else(|| join_non_empty(faces.iter().map(|f| f.mana_cost.as_str()), " // "));

    let type_line = get_str(obj, "type_line")
        .map(str::to_owned)
        .unwrap_or_else(|| join_non_empty(faces.iter().map(|f| f.type_line.as_str()), " // "));

    let oracle_text = get_str(obj, "oracle_text")
        .map(str::to_owned)
        .unwrap_or_else(|| join_non_empty(faces.iter().map(|f| f.oracle_text.as_str()), "\n//\n"));

    let mut colors = parse_color_identity_value(obj.get("colors"));
    if colors.is_empty() && !faces.is_empty() {
        for face in &faces {
            colors = colors.union(face.colors);
        }
    }

    let color_identity = parse_color_identity_value(obj.get("color_identity"));
    let mana_value_x2 = parse_mana_value_x2(obj.get("cmc"));
    let keywords = parse_string_array(obj.get("keywords"));

    let power = get_opt_str(obj, "power").or_else(|| faces.first().and_then(|f| f.power.clone()));
    let toughness =
        get_opt_str(obj, "toughness").or_else(|| faces.first().and_then(|f| f.toughness.clone()));
    let loyalty =
        get_opt_str(obj, "loyalty").or_else(|| faces.first().and_then(|f| f.loyalty.clone()));
    let defense =
        get_opt_str(obj, "defense").or_else(|| faces.first().and_then(|f| f.defense.clone()));

    let rarity = parse_rarity(get_str(obj, "rarity"));
    let set_code = get_str(obj, "set")
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase();
    let collector_number = get_opt_str(obj, "collector_number");
    let legalities = parse_legalities(obj.get("legalities"));
    let edhrec_rank = obj
        .get("edhrec_rank")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok());
    let reserved = obj
        .get("reserved")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let (commander_legality, traits) =
        derive_commander_and_traits(&type_line, &oracle_text, &keywords, &faces, reserved);

    Ok(BulkCardRecord {
        id,
        name,
        layout,
        mana_cost,
        mana_value_x2,
        colors,
        color_identity,
        type_line,
        oracle_text,
        keywords,
        power,
        toughness,
        loyalty,
        defense,
        faces,
        rarity,
        set_code,
        collector_number,
        legalities,
        edhrec_rank,
        commander_legality,
        traits,
    })
}

fn parse_mtgjson_card(
    card_name: &str,
    faces_arr: &[Value],
    layout: CardLayout,
) -> Result<BulkCardRecord, BulkIngestError> {
    let first_obj = faces_arr[0]
        .as_object()
        .ok_or_else(|| BulkIngestError::InvalidRecord {
            name: card_name.to_owned(),
            reason: "face entry must be a JSON object".to_owned(),
        })?;

    let mut faces: Vec<CardFaceRecord> = Vec::new();
    let multi_face = faces_arr.len() > 1 || layout.is_multi_face();

    if multi_face {
        for (i, fv) in faces_arr.iter().enumerate() {
            let fobj = fv
                .as_object()
                .ok_or_else(|| BulkIngestError::InvalidRecord {
                    name: card_name.to_owned(),
                    reason: format!("face #{i} must be a JSON object"),
                })?;
            let face_name = get_str(fobj, "faceName")
                .or_else(|| get_str(fobj, "name"))
                .unwrap_or(card_name)
                .trim()
                .to_owned();
            faces.push(CardFaceRecord {
                name: face_name,
                mana_cost: get_str(fobj, "manaCost").unwrap_or("").to_owned(),
                type_line: get_str(fobj, "type").unwrap_or("").to_owned(),
                oracle_text: get_str(fobj, "text").unwrap_or("").to_owned(),
                colors: parse_color_identity_value(fobj.get("colors")),
                power: get_opt_str(fobj, "power"),
                toughness: get_opt_str(fobj, "toughness"),
                loyalty: get_opt_str(fobj, "loyalty"),
                defense: get_opt_str(fobj, "defense"),
            });
        }
    }

    let name = get_str(first_obj, "name")
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(card_name)
        .trim()
        .to_owned();

    let id = first_obj
        .get("identifiers")
        .and_then(Value::as_object)
        .and_then(|ids| get_str(ids, "scryfallOracleId").or_else(|| get_str(ids, "scryfallId")))
        .or_else(|| get_str(first_obj, "uuid"))
        .filter(|s| !s.is_empty())
        .map_or_else(|| slugify_card_id(&name), str::to_owned);

    let mana_cost = if multi_face {
        join_non_empty(faces.iter().map(|f| f.mana_cost.as_str()), " // ")
    } else {
        get_str(first_obj, "manaCost").unwrap_or("").to_owned()
    };

    let type_line = if multi_face {
        join_non_empty(faces.iter().map(|f| f.type_line.as_str()), " // ")
    } else {
        get_str(first_obj, "type").unwrap_or("").to_owned()
    };

    let oracle_text = if multi_face {
        join_non_empty(faces.iter().map(|f| f.oracle_text.as_str()), "\n//\n")
    } else {
        get_str(first_obj, "text").unwrap_or("").to_owned()
    };

    let colors = if multi_face {
        faces
            .iter()
            .fold(ColorIdentity::EMPTY, |acc, f| acc.union(f.colors))
    } else {
        parse_color_identity_value(first_obj.get("colors"))
    };

    let mut color_identity = parse_color_identity_value(first_obj.get("colorIdentity"));
    if multi_face {
        for fv in faces_arr {
            if let Some(fobj) = fv.as_object() {
                color_identity =
                    color_identity.union(parse_color_identity_value(fobj.get("colorIdentity")));
            }
        }
    }

    let mana_value_x2 = parse_mana_value_x2(
        first_obj
            .get("manaValue")
            .or_else(|| first_obj.get("convertedManaCost")),
    );

    let mut keywords = parse_string_array(first_obj.get("keywords"));
    if multi_face {
        for fv in &faces_arr[1..] {
            if let Some(fobj) = fv.as_object() {
                for kw in parse_string_array(fobj.get("keywords")) {
                    if !keywords
                        .iter()
                        .any(|existing| existing.eq_ignore_ascii_case(&kw))
                    {
                        keywords.push(kw);
                    }
                }
            }
        }
    }

    let power = get_opt_str(first_obj, "power");
    let toughness = get_opt_str(first_obj, "toughness");
    let loyalty = get_opt_str(first_obj, "loyalty");
    let defense = get_opt_str(first_obj, "defense");

    let rarity = parse_rarity(get_str(first_obj, "rarity"));
    let set_code = get_str(first_obj, "firstPrinting")
        .or_else(|| get_str(first_obj, "setCode"))
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase();
    let collector_number = get_opt_str(first_obj, "number");
    let legalities = parse_legalities(first_obj.get("legalities"));
    let edhrec_rank = first_obj
        .get("edhrecRank")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok());
    let reserved = first_obj
        .get("isReserved")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let (commander_legality, traits) =
        derive_commander_and_traits(&type_line, &oracle_text, &keywords, &faces, reserved);

    Ok(BulkCardRecord {
        id,
        name,
        layout,
        mana_cost,
        mana_value_x2,
        colors,
        color_identity,
        type_line,
        oracle_text,
        keywords,
        power,
        toughness,
        loyalty,
        defense,
        faces,
        rarity,
        set_code,
        collector_number,
        legalities,
        edhrec_rank,
        commander_legality,
        traits,
    })
}

fn parse_legalities(value: Option<&Value>) -> FormatLegalities {
    let mut out = FormatLegalities::new();
    let Some(map) = value.and_then(Value::as_object) else {
        return out;
    };
    for (format_key, status_val) in map {
        let Some(status) = status_val.as_str().and_then(LegalityStatus::parse) else {
            continue;
        };
        if let Some(format_id) = FormatId::parse_slug(format_key) {
            out.set(format_id, status);
        }
    }
    out
}

fn parse_string_array(value: Option<&Value>) -> Vec<String> {
    let Some(items) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

fn get_str<'a>(obj: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    obj.get(key).and_then(Value::as_str)
}

fn get_opt_str(obj: &Map<String, Value>, key: &str) -> Option<String> {
    get_str(obj, key)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn join_non_empty<'a>(parts: impl Iterator<Item = &'a str>, sep: &str) -> String {
    let mut out = String::new();
    for part in parts {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push_str(sep);
        }
        out.push_str(trimmed);
    }
    out
}

fn record_richness(rec: &BulkCardRecord) -> u8 {
    let mut score = 0u8;
    if rec.edhrec_rank.is_some() {
        score += 2;
    }
    if !rec.oracle_text.is_empty() {
        score += 1;
    }
    if !rec.legalities.is_empty() {
        score += 1;
    }
    if !rec.faces.is_empty() {
        score += 1;
    }
    score
}

fn insert_with_dedupe(
    record: BulkCardRecord,
    options: &IngestOptions,
    records: &mut Vec<BulkCardRecord>,
    seen: &mut HashMap<String, usize>,
    stats: &mut IngestStats,
) {
    if !options.dedupe_by_name {
        records.push(record);
        return;
    }
    let key = fold_card_name(&record.name);
    if let Some(&existing_idx) = seen.get(&key) {
        stats.skipped_duplicates = stats.skipped_duplicates.saturating_add(1);
        if record_richness(&record) > record_richness(&records[existing_idx]) {
            records[existing_idx] = record;
        }
        return;
    }
    let idx = records.len();
    seen.insert(key, idx);
    records.push(record);
}

fn finalize_stats(records: &[BulkCardRecord], stats: &mut IngestStats) {
    stats.ingested_cards = records.len();
    stats.multi_face_cards = records
        .iter()
        .filter(|r| !r.faces.is_empty() || r.layout.is_multi_face())
        .count();
}
