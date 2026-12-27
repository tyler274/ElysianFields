//! Offline parser and deck linker for Commander Spellbook combo-variant JSON records.

use std::collections::BTreeSet;

use ef_mtg_deckbuilder::ascii_safe_display_text;
use ef_mtg_importer::sha256_hex;
use serde::{Deserialize, Serialize};

use crate::error::HarvesterError;
use crate::schema::{
    HarvestedCommanderDeck, check_payload_size, is_color_identity_subset, parse_color_identity_str,
};

const SOURCE: &str = "commander_spellbook";

/// Required card participation inside a [`SpellbookComboVariant`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpellbookCardUse {
    /// Required card name.
    pub card_name: String,
    /// Minimum required copies (typically 1 in Commander).
    pub quantity: u32,
    /// Starting zone labels (e.g., `["B"]`, `["H"]`, `["C"]`).
    #[serde(default)]
    pub zone_locations: Vec<String>,
}

/// Normalized Commander Spellbook combo-variant record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpellbookComboVariant {
    /// Spellbook variant identifier.
    pub id: String,
    /// Canonical WUBRG color identity symbols required by the combo.
    pub identity: Vec<String>,
    /// Required card pieces.
    pub uses: Vec<SpellbookCardUse>,
    /// Human-readable prerequisites.
    #[serde(default)]
    pub prerequisites: Vec<String>,
    /// Result feature tags (e.g., `"Infinite colorless mana"`, `"Win the game"`).
    pub result_tags: Vec<String>,
    /// Optional Spellbook bracket tag (`"R"`, `"E"`, `"S"`, `"P"`, `"C"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bracket_tag: Option<String>,
    /// Optional mana cost string required to initiate the combo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mana_needed: Option<String>,
    /// Optional popularity score.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub popularity: Option<u64>,
    /// SHA-256 hex digest of the raw source payload.
    pub provenance_sha: String,
}

/// Summary of a Spellbook combo variant matched against a [`HarvestedCommanderDeck`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkedCombo {
    /// Matched Spellbook variant identifier.
    pub variant_id: String,
    /// Required card names matched in the deck.
    pub matched_cards: Vec<String>,
    /// Prerequisites inherited from the variant.
    pub prerequisites: Vec<String>,
    /// Result tags linked onto the deck.
    pub result_tags: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum SpellbookInput {
    Paginated { results: Vec<RawVariant> },
    List(Vec<RawVariant>),
    Single(Box<RawVariant>),
}

#[derive(Debug, Deserialize)]
struct RawVariant {
    id: Option<serde_json::Value>,
    #[serde(default)]
    identity: String,
    #[serde(default)]
    uses: Vec<RawCardUse>,
    #[serde(default, alias = "easyPrerequisites")]
    easy_prerequisites: Option<String>,
    #[serde(default, alias = "notablePrerequisites")]
    notable_prerequisites: Option<String>,
    #[serde(default)]
    prerequisites: Vec<String>,
    #[serde(default)]
    produces: Vec<RawResultItem>,
    #[serde(default, alias = "bracketTag")]
    bracket_tag: Option<String>,
    #[serde(default, alias = "manaNeeded")]
    mana_needed: Option<String>,
    #[serde(default)]
    popularity: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct RawCardUse {
    card: RawCardRef,
    #[serde(default = "default_one")]
    quantity: u32,
    #[serde(default, alias = "zoneLocations")]
    zone_locations: Vec<String>,
}

const fn default_one() -> u32 {
    1
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum RawCardRef {
    Object { name: String },
    Name(String),
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum RawResultItem {
    FeatureObj { feature: RawFeatureName },
    Text(String),
}

#[derive(Debug, Deserialize)]
struct RawFeatureName {
    name: String,
}

/// Parses Commander Spellbook combo-variant JSON (paginated envelope, array, or single object).
///
/// # Errors
///
/// Returns [`HarvesterError`] on invalid JSON, missing IDs, empty card uses, or invalid colors.
pub fn parse_spellbook_variants_json(
    raw_json: &str,
) -> Result<Vec<SpellbookComboVariant>, HarvesterError> {
    check_payload_size(SOURCE, raw_json)?;
    let provenance_sha = sha256_hex(raw_json.as_bytes());
    let parsed: SpellbookInput =
        serde_json::from_str(raw_json).map_err(|source| HarvesterError::Json {
            source_site: SOURCE,
            source,
        })?;

    let raw_variants = match parsed {
        SpellbookInput::Paginated { results } => results,
        SpellbookInput::List(items) => items,
        SpellbookInput::Single(item) => vec![*item],
    };

    if raw_variants.is_empty() {
        return Err(HarvesterError::MalformedPayload {
            source_site: SOURCE,
            reason: "no combo variants found in payload".to_owned(),
        });
    }

    let mut variants = Vec::with_capacity(raw_variants.len());
    for raw in raw_variants {
        let id = match raw.id {
            Some(serde_json::Value::String(s)) if !s.trim().is_empty() => s.trim().to_owned(),
            Some(serde_json::Value::Number(n)) => n.to_string(),
            _ => {
                return Err(HarvesterError::MalformedPayload {
                    source_site: SOURCE,
                    reason: "combo variant missing non-empty `id`".to_owned(),
                });
            }
        };

        if raw.uses.is_empty() {
            return Err(HarvesterError::MalformedPayload {
                source_site: SOURCE,
                reason: format!("combo variant `{id}` has empty `uses` list"),
            });
        }

        let identity = parse_color_identity_str(SOURCE, &raw.identity)?;
        let mut uses = Vec::with_capacity(raw.uses.len());
        for u in raw.uses {
            let card_name = match u.card {
                RawCardRef::Object { name } => name,
                RawCardRef::Name(name) => name,
            };
            if card_name.trim().is_empty() {
                return Err(HarvesterError::MalformedPayload {
                    source_site: SOURCE,
                    reason: format!("combo variant `{id}` contains an empty card name"),
                });
            }
            if u.quantity == 0 {
                return Err(HarvesterError::InvalidQuantity {
                    source_site: SOURCE,
                    card_name,
                    quantity: 0,
                });
            }
            uses.push(SpellbookCardUse {
                card_name,
                quantity: u.quantity,
                zone_locations: u.zone_locations,
            });
        }

        let mut prerequisites = raw.prerequisites;
        for extra in [raw.easy_prerequisites, raw.notable_prerequisites]
            .into_iter()
            .flatten()
        {
            for line in extra.lines() {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    prerequisites.push(trimmed.to_owned());
                }
            }
        }

        let result_tags: Vec<String> = raw
            .produces
            .into_iter()
            .map(|item| match item {
                RawResultItem::FeatureObj { feature } => feature.name,
                RawResultItem::Text(text) => text,
            })
            .filter(|tag| !tag.trim().is_empty())
            .collect();

        variants.push(SpellbookComboVariant {
            id,
            identity,
            uses,
            prerequisites,
            result_tags,
            bracket_tag: raw.bracket_tag,
            mana_needed: raw.mana_needed,
            popularity: raw.popularity,
            provenance_sha: provenance_sha.clone(),
        });
    }

    Ok(variants)
}

/// Links matching Commander Spellbook combo variants into `deck.combo_tags` and returns details.
///
/// A variant matches when its color identity fits within the deck's commander identity and
/// every required card in `uses` is present in `deck`.
pub fn link_combos_to_deck(
    deck: &mut HarvestedCommanderDeck,
    variants: &[SpellbookComboVariant],
) -> Vec<LinkedCombo> {
    let mut existing_tags: BTreeSet<String> = deck.combo_tags.iter().cloned().collect();
    let mut linked = Vec::new();

    for variant in variants {
        if !is_color_identity_subset(&variant.identity, &deck.color_identity) {
            continue;
        }
        let all_present = variant
            .uses
            .iter()
            .all(|u| deck_card_quantity(deck, &u.card_name) >= u.quantity);
        if !all_present {
            continue;
        }

        let matched_cards: Vec<String> = variant.uses.iter().map(|u| u.card_name.clone()).collect();
        for tag in &variant.result_tags {
            if existing_tags.insert(tag.clone()) {
                deck.combo_tags.push(tag.clone());
            }
        }
        let id_tag = format!("spellbook:{}", variant.id);
        if existing_tags.insert(id_tag.clone()) {
            deck.combo_tags.push(id_tag);
        }

        linked.push(LinkedCombo {
            variant_id: variant.id.clone(),
            matched_cards,
            prerequisites: variant.prerequisites.clone(),
            result_tags: variant.result_tags.clone(),
        });
    }

    linked
}

fn deck_card_quantity(deck: &HarvestedCommanderDeck, card_name: &str) -> u32 {
    let needle = card_name.trim().to_ascii_lowercase();
    let normalized_needle = ascii_safe_display_text(card_name.trim());
    deck.cards
        .iter()
        .filter(|entry| {
            let trimmed = entry.name.trim();
            trimmed.to_ascii_lowercase() == needle
                || ascii_safe_display_text(trimmed).eq_ignore_ascii_case(&normalized_needle)
        })
        .fold(0u32, |acc, entry| acc.saturating_add(entry.quantity))
}
