//! Multi-format offline MTG set parsers and JSON shape auto-detection.

use std::collections::BTreeMap;

use ef_hsr_sets::{CardRole, HsrCardSpec};
use ef_mtg_oracle::{CardLayout, ingest_atomic_cards_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::ImporterError;

/// Supported offline JSON input formats for set ingestion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportFormat {
    /// MTGJSON v5 set envelope (`{"data":{"code":...,"cards":[...]}}`) or bare set object.
    MtgJsonSet,
    /// MTGJSON v5 `AtomicCards` map (`{"data":{"Card Name":[...]}}`).
    MtgJsonAtomic,
    /// Scryfall list envelope (`{"object":"list","data":[...]}`) or raw array of card objects.
    ScryfallList,
    /// Custom HSR planetary set JSON (`{"set_code":...,"cards":[...]}`) or array of [`HsrCardSpec`].
    CustomHsrSet,
}

impl ImportFormat {
    /// Canonical snake_case identifier for this format.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MtgJsonSet => "mtg_json_set",
            Self::MtgJsonAtomic => "mtg_json_atomic",
            Self::ScryfallList => "scryfall_list",
            Self::CustomHsrSet => "custom_hsr_set",
        }
    }
}

/// Normalized face data extracted from any supported import format.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawImportFace {
    /// Printed face name.
    pub name: String,
    /// Optional brace-delimited mana cost string (for example, `"{2}{U}{U}"`).
    #[serde(default)]
    pub mana_cost: Option<String>,
    /// Printed type line text.
    pub type_line: String,
    /// Oracle rules text for this face.
    #[serde(default)]
    pub oracle_text: String,
    /// Optional printed power string.
    #[serde(default)]
    pub power: Option<String>,
    /// Optional printed toughness string.
    #[serde(default)]
    pub toughness: Option<String>,
    /// Optional starting loyalty string.
    #[serde(default)]
    pub loyalty: Option<String>,
    /// Optional starting defense string.
    #[serde(default)]
    pub defense: Option<String>,
    /// Extracted keyword ability names for this face.
    #[serde(default)]
    pub keywords: Vec<String>,
    /// Color identity codes (`"W"`, `"U"`, `"B"`, `"R"`, `"G"`).
    #[serde(default)]
    pub color_identity: Vec<String>,
}

/// Normalized card entry extracted from any supported import format.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawImportCard {
    /// Canonical card display name.
    pub name: String,
    /// Uppercase or canonical set code.
    pub set_code: String,
    /// Collector number or stable card identifier within the set.
    #[serde(default)]
    pub collector_number: String,
    /// Universal card layout variant.
    pub layout: CardLayout,
    /// Combined WUBRG color identity codes.
    #[serde(default)]
    pub color_identity: Vec<String>,
    /// Combined keyword ability names across all faces.
    #[serde(default)]
    pub keywords: Vec<String>,
    /// Ordered faces (front/primary face first).
    pub faces: Vec<RawImportFace>,
}

impl RawImportCard {
    /// Concatenates non-empty oracle text across all faces separated by newlines.
    #[must_use]
    pub fn combined_oracle_text(&self) -> String {
        self.faces
            .iter()
            .map(|face| face.oracle_text.trim())
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Returns the front face's type line, or an empty string if no faces exist.
    #[must_use]
    pub fn primary_type_line(&self) -> &str {
        self.faces.first().map_or("", |f| f.type_line.as_str())
    }

    /// Returns the front face's mana cost string, if present.
    #[must_use]
    pub fn primary_mana_cost(&self) -> Option<&str> {
        self.faces.first().and_then(|f| f.mana_cost.as_deref())
    }
}

/// Format-independent imported set payload consumed by the rule synthesizer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizedSetImport {
    /// Canonical set code.
    pub set_code: String,
    /// Human-readable set name.
    pub set_name: String,
    /// Original JSON format parsed into this normalized set.
    pub source_format: ImportFormat,
    /// Normalized imported cards in deterministic order.
    pub cards: Vec<RawImportCard>,
}

/// Parses an offline JSON document using an explicitly selected [`ImportFormat`].
pub fn parse_set_import(
    format: ImportFormat,
    json: &str,
) -> Result<NormalizedSetImport, ImporterError> {
    match format {
        ImportFormat::MtgJsonSet => parse_mtgjson_set(json),
        ImportFormat::MtgJsonAtomic => parse_mtgjson_atomic(json),
        ImportFormat::ScryfallList => parse_scryfall_list(json),
        ImportFormat::CustomHsrSet => parse_custom_hsr_set(json),
    }
}

/// Inspects the top-level JSON shape and dispatches to the matching parser.
pub fn parse_auto_detect(json: &str) -> Result<NormalizedSetImport, ImporterError> {
    let value: Value = serde_json::from_str(json)?;
    match &value {
        Value::Object(map) => {
            if map.get("object").and_then(Value::as_str) == Some("list")
                && map.get("data").is_some_and(Value::is_array)
            {
                return parse_scryfall_list(json);
            }
            if let Some(data) = map.get("data")
                && let Some(data_obj) = data.as_object()
            {
                if data_obj.get("code").is_some_and(Value::is_string)
                    && data_obj.get("cards").is_some_and(Value::is_array)
                {
                    return parse_mtgjson_set(json);
                }
                if !data_obj.is_empty() && data_obj.values().all(Value::is_array) {
                    return parse_mtgjson_atomic(json);
                }
                if data_obj.is_empty() {
                    return Err(ImporterError::EmptyImport);
                }
            }
            if map.get("set_code").is_some_and(Value::is_string)
                && map.get("cards").is_some_and(Value::is_array)
            {
                return parse_custom_hsr_set(json);
            }
            if map.get("code").is_some_and(Value::is_string)
                && map.get("cards").is_some_and(Value::is_array)
            {
                return parse_mtgjson_set(json);
            }
            Err(ImporterError::UnrecognizedFormat {
                reason: "object does not match MTGJSON set, AtomicCards, Scryfall list, or custom HSR set envelopes".to_owned(),
            })
        }
        Value::Array(items) => {
            let Some(first) = items.first() else {
                return Err(ImporterError::EmptyImport);
            };
            let Some(obj) = first.as_object() else {
                return Err(ImporterError::UnrecognizedFormat {
                    reason: "top-level JSON array must contain card objects".to_owned(),
                });
            };
            if obj.contains_key("rules_summary")
                || (obj.contains_key("path") && obj.contains_key("rarity"))
            {
                parse_custom_hsr_set(json)
            } else if obj.contains_key("name")
                && (obj.contains_key("type_line")
                    || obj.contains_key("oracle_text")
                    || obj.contains_key("card_faces")
                    || obj.contains_key("object"))
            {
                parse_scryfall_list(json)
            } else {
                Err(ImporterError::UnrecognizedFormat {
                    reason: "array elements do not match Scryfall card or HsrCardSpec schemas"
                        .to_owned(),
                })
            }
        }
        _ => Err(ImporterError::UnrecognizedFormat {
            reason: "top-level JSON value must be an object or array".to_owned(),
        }),
    }
}

#[derive(Debug, Deserialize)]
struct MtgJsonSetEnvelope {
    data: MtgJsonSetBody,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MtgJsonSetBody {
    code: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    cards: Vec<MtgJsonSetCard>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MtgJsonSetCard {
    name: String,
    #[serde(default, alias = "face_name")]
    face_name: Option<String>,
    #[serde(default)]
    layout: Option<String>,
    #[serde(default, alias = "mana_cost")]
    mana_cost: Option<String>,
    #[serde(default, alias = "type", alias = "type_line")]
    type_line: String,
    #[serde(default, alias = "oracle_text")]
    text: Option<String>,
    #[serde(default, alias = "color_identity")]
    color_identity: Vec<String>,
    #[serde(default)]
    power: Option<String>,
    #[serde(default)]
    toughness: Option<String>,
    #[serde(default)]
    loyalty: Option<String>,
    #[serde(default)]
    defense: Option<String>,
    #[serde(default)]
    keywords: Vec<String>,
    #[serde(default, alias = "collectorNumber", alias = "collector_number")]
    number: Option<String>,
}

fn parse_mtgjson_set(json: &str) -> Result<NormalizedSetImport, ImporterError> {
    let body = if let Ok(env) = serde_json::from_str::<MtgJsonSetEnvelope>(json) {
        env.data
    } else {
        serde_json::from_str::<MtgJsonSetBody>(json)?
    };

    let set_code = body.code.trim().to_owned();
    if set_code.is_empty() {
        return Err(ImporterError::MissingField {
            field: "code",
            context: "MTGJSON set payload".to_owned(),
        });
    }
    let set_name = body
        .name
        .map(|n| n.trim().to_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| set_code.clone());

    let mut grouped: BTreeMap<String, RawImportCard> = BTreeMap::new();
    let mut order = Vec::new();

    for (idx, entry) in body.cards.into_iter().enumerate() {
        let card_name = entry.name.trim().to_owned();
        if card_name.is_empty() {
            return Err(ImporterError::MissingField {
                field: "name",
                context: format!("MTGJSON set card #{idx}"),
            });
        }
        let collector_number = entry
            .number
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map_or_else(|| (idx + 1).to_string(), ToOwned::to_owned);
        let layout = parse_layout_or_default(
            entry.layout.as_deref(),
            &entry.keywords,
            entry.text.as_deref(),
        );
        let face_name = entry
            .face_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&card_name)
            .to_owned();
        let face = RawImportFace {
            name: face_name,
            mana_cost: entry.mana_cost,
            type_line: entry.type_line,
            oracle_text: entry.text.unwrap_or_default(),
            power: entry.power,
            toughness: entry.toughness,
            loyalty: entry.loyalty,
            defense: entry.defense,
            keywords: entry.keywords.clone(),
            color_identity: entry.color_identity.clone(),
        };

        let group_key = format!("{collector_number}\0{card_name}");
        if let Some(existing) = grouped.get_mut(&group_key) {
            existing.faces.push(face);
            merge_unique(&mut existing.color_identity, &entry.color_identity);
            merge_unique(&mut existing.keywords, &entry.keywords);
        } else {
            order.push(group_key.clone());
            let _ = grouped.insert(
                group_key,
                RawImportCard {
                    name: card_name,
                    set_code: set_code.clone(),
                    collector_number,
                    layout,
                    color_identity: entry.color_identity,
                    keywords: entry.keywords,
                    faces: vec![face],
                },
            );
        }
    }

    let cards: Vec<RawImportCard> = order
        .into_iter()
        .filter_map(|key| grouped.remove(&key))
        .collect();

    if cards.is_empty() {
        return Err(ImporterError::EmptyImport);
    }

    Ok(NormalizedSetImport {
        set_code,
        set_name,
        source_format: ImportFormat::MtgJsonSet,
        cards,
    })
}

fn parse_mtgjson_atomic(json: &str) -> Result<NormalizedSetImport, ImporterError> {
    let compiled = ingest_atomic_cards_json(json)?;
    let mut cards = Vec::with_capacity(compiled.len());

    for (idx, item) in compiled.into_iter().enumerate() {
        let color_identity: Vec<String> = item
            .card
            .color_identity
            .colors()
            .map(|c| c.code().to_string())
            .collect();
        let mut keywords = Vec::new();
        let mut faces = Vec::with_capacity(item.card.faces.len());

        for face in item.card.faces {
            merge_unique(&mut keywords, &face.keywords);
            let (power, toughness) = match face.power_toughness {
                Some((p, t)) => (Some(p.to_string()), Some(t.to_string())),
                None => (None, None),
            };
            faces.push(RawImportFace {
                name: face.name,
                mana_cost: face.mana_cost,
                type_line: face.type_line,
                oracle_text: face.oracle_text,
                power,
                toughness,
                loyalty: face.loyalty,
                defense: face.defense,
                keywords: face.keywords,
                color_identity: color_identity.clone(),
            });
        }

        cards.push(RawImportCard {
            name: item.card.name,
            set_code: "ATOMIC".to_owned(),
            collector_number: (idx + 1).to_string(),
            layout: item.card.layout,
            color_identity,
            keywords,
            faces,
        });
    }

    if cards.is_empty() {
        return Err(ImporterError::EmptyImport);
    }

    Ok(NormalizedSetImport {
        set_code: "ATOMIC".to_owned(),
        set_name: "MTGJSON AtomicCards".to_owned(),
        source_format: ImportFormat::MtgJsonAtomic,
        cards,
    })
}

#[derive(Debug, Deserialize)]
struct ScryfallListEnvelope {
    data: Vec<ScryfallCard>,
}

#[derive(Debug, Deserialize)]
struct ScryfallCard {
    name: String,
    #[serde(default)]
    set: Option<String>,
    #[serde(default)]
    set_name: Option<String>,
    #[serde(default)]
    collector_number: Option<String>,
    #[serde(default)]
    layout: Option<String>,
    #[serde(default)]
    mana_cost: Option<String>,
    #[serde(default)]
    type_line: Option<String>,
    #[serde(default)]
    oracle_text: Option<String>,
    #[serde(default)]
    color_identity: Vec<String>,
    #[serde(default)]
    power: Option<String>,
    #[serde(default)]
    toughness: Option<String>,
    #[serde(default)]
    loyalty: Option<String>,
    #[serde(default)]
    defense: Option<String>,
    #[serde(default)]
    keywords: Vec<String>,
    #[serde(default)]
    card_faces: Vec<ScryfallCardFace>,
}

#[derive(Debug, Deserialize)]
struct ScryfallCardFace {
    name: String,
    #[serde(default)]
    mana_cost: Option<String>,
    #[serde(default)]
    type_line: Option<String>,
    #[serde(default)]
    oracle_text: Option<String>,
    #[serde(default)]
    power: Option<String>,
    #[serde(default)]
    toughness: Option<String>,
    #[serde(default)]
    loyalty: Option<String>,
    #[serde(default)]
    defense: Option<String>,
    #[serde(default)]
    colors: Vec<String>,
}

fn parse_scryfall_list(json: &str) -> Result<NormalizedSetImport, ImporterError> {
    let raw_cards = if let Ok(env) = serde_json::from_str::<ScryfallListEnvelope>(json) {
        env.data
    } else {
        serde_json::from_str::<Vec<ScryfallCard>>(json)?
    };

    let set_code = raw_cards
        .first()
        .and_then(|c| c.set.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map_or_else(|| "SCRY".to_owned(), str::to_ascii_uppercase);
    let set_name = raw_cards
        .first()
        .and_then(|c| c.set_name.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map_or_else(|| set_code.clone(), ToOwned::to_owned);

    let mut cards = Vec::with_capacity(raw_cards.len());
    for (idx, entry) in raw_cards.into_iter().enumerate() {
        let card_set = entry
            .set
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map_or_else(|| set_code.clone(), str::to_ascii_uppercase);
        let collector_number = entry
            .collector_number
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map_or_else(|| (idx + 1).to_string(), ToOwned::to_owned);
        let layout = parse_layout_or_default(
            entry.layout.as_deref(),
            &entry.keywords,
            entry.oracle_text.as_deref(),
        );

        let faces = if entry.card_faces.is_empty() {
            vec![RawImportFace {
                name: entry.name.clone(),
                mana_cost: entry.mana_cost,
                type_line: entry.type_line.unwrap_or_default(),
                oracle_text: entry.oracle_text.unwrap_or_default(),
                power: entry.power,
                toughness: entry.toughness,
                loyalty: entry.loyalty,
                defense: entry.defense,
                keywords: entry.keywords.clone(),
                color_identity: entry.color_identity.clone(),
            }]
        } else {
            entry
                .card_faces
                .into_iter()
                .map(|face| RawImportFace {
                    name: face.name,
                    mana_cost: face.mana_cost,
                    type_line: face.type_line.unwrap_or_default(),
                    oracle_text: face.oracle_text.unwrap_or_default(),
                    power: face.power,
                    toughness: face.toughness,
                    loyalty: face.loyalty,
                    defense: face.defense,
                    keywords: entry.keywords.clone(),
                    color_identity: if face.colors.is_empty() {
                        entry.color_identity.clone()
                    } else {
                        face.colors
                    },
                })
                .collect()
        };

        cards.push(RawImportCard {
            name: entry.name,
            set_code: card_set,
            collector_number,
            layout,
            color_identity: entry.color_identity,
            keywords: entry.keywords,
            faces,
        });
    }

    if cards.is_empty() {
        return Err(ImporterError::EmptyImport);
    }

    Ok(NormalizedSetImport {
        set_code,
        set_name,
        source_format: ImportFormat::ScryfallList,
        cards,
    })
}

#[derive(Debug, Deserialize)]
struct CustomHsrSetEnvelope {
    set_code: String,
    #[serde(default)]
    set_name: Option<String>,
    #[serde(default)]
    cards: Vec<HsrCardSpec>,
}

fn parse_custom_hsr_set(json: &str) -> Result<NormalizedSetImport, ImporterError> {
    let (set_code, set_name, specs) =
        if let Ok(env) = serde_json::from_str::<CustomHsrSetEnvelope>(json) {
            let code = env.set_code.trim().to_ascii_uppercase();
            if code.is_empty() {
                return Err(ImporterError::MissingField {
                    field: "set_code",
                    context: "custom HSR set payload".to_owned(),
                });
            }
            let name = env
                .set_name
                .map(|n| n.trim().to_owned())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| code.clone());
            (code, name, env.cards)
        } else {
            let specs: Vec<HsrCardSpec> = serde_json::from_str(json)?;
            let code = specs.first().map_or_else(
                || "HSR".to_owned(),
                |s| format!("{:?}", s.set).to_ascii_uppercase(),
            );
            let name = format!("HSR Set {code}");
            (code, name, specs)
        };

    let mut cards = Vec::with_capacity(specs.len());
    for spec in specs {
        let color_identity: Vec<String> = spec
            .color_identity
            .colors()
            .map(|c| c.code().to_string())
            .collect();
        let (power, toughness) = match spec.power_toughness {
            Some((p, t)) => (Some(p.to_string()), Some(t.to_string())),
            None => (None, None),
        };
        let type_line = build_hsr_type_line(&spec);
        let layout = if spec.boss_saga.is_some() {
            CardLayout::Saga
        } else {
            CardLayout::Normal
        };
        let face = RawImportFace {
            name: spec.name.clone(),
            mana_cost: None,
            type_line,
            oracle_text: spec.rules_summary,
            power,
            toughness,
            loyalty: None,
            defense: None,
            keywords: Vec::new(),
            color_identity: color_identity.clone(),
        };

        cards.push(RawImportCard {
            name: spec.name,
            set_code: format!("{:?}", spec.set).to_ascii_uppercase(),
            collector_number: spec.id.as_str().to_owned(),
            layout,
            color_identity,
            keywords: Vec::new(),
            faces: vec![face],
        });
    }

    if cards.is_empty() {
        return Err(ImporterError::EmptyImport);
    }

    Ok(NormalizedSetImport {
        set_code,
        set_name,
        source_format: ImportFormat::CustomHsrSet,
        cards,
    })
}

fn build_hsr_type_line(spec: &HsrCardSpec) -> String {
    let mut prefix = Vec::new();
    if spec.is_legendary {
        prefix.push("Legendary");
    }
    if spec.boss_saga.is_some() {
        prefix.push("Enchantment");
    } else if spec.power_toughness.is_some() {
        prefix.push("Creature");
    } else {
        match spec.role {
            CardRole::Location => prefix.push("Land"),
            CardRole::Relic => prefix.push("Artifact"),
            CardRole::Event => prefix.push("Sorcery"),
            CardRole::Trailblazer | CardRole::Companion | CardRole::Boss | CardRole::Support => {
                prefix.push("Creature");
            }
        }
    }
    let subtype = if spec.boss_saga.is_some() {
        "Saga".to_owned()
    } else {
        format!("{:?} {:?}", spec.role, spec.path)
    };
    format!("{} \u{2014} {subtype}", prefix.join(" "))
}

fn parse_layout_or_default(
    raw_layout: Option<&str>,
    keywords: &[String],
    text: Option<&str>,
) -> CardLayout {
    let layout = raw_layout
        .and_then(CardLayout::from_mtgjson_layout)
        .unwrap_or(CardLayout::Normal);
    if layout == CardLayout::Split
        && (keywords.iter().any(|kw| kw.eq_ignore_ascii_case("fuse"))
            || text.is_some_and(|t| t.to_ascii_lowercase().contains("fuse")))
    {
        return CardLayout::Fuse;
    }
    layout
}

fn merge_unique(target: &mut Vec<String>, values: &[String]) {
    for value in values {
        if !target.iter().any(|existing| existing == value) {
            target.push(value.clone());
        }
    }
}
