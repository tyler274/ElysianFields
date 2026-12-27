//! Offline parser for Archidekt public read-only `/api/decks/<id>/` JSON payloads.

use std::collections::BTreeSet;

use ef_mtg_importer::sha256_hex;
use serde::Deserialize;

use crate::error::HarvesterError;
use crate::schema::{
    HarvestSource, HarvestedCardEntry, HarvestedCardRole, HarvestedCommanderDeck,
    check_payload_size, normalize_color_identity, union_color_identities,
};

const SOURCE: &str = "archidekt";

#[derive(Debug, Deserialize)]
struct ArchidektDeckPayload {
    id: Option<serde_json::Value>,
    name: Option<String>,
    #[serde(default, alias = "deckFormat")]
    deck_format: Option<u32>,
    #[serde(default)]
    bracket: Option<serde_json::Value>,
    #[serde(default, alias = "powerLevel")]
    power_level: Option<serde_json::Value>,
    #[serde(default)]
    categories: Vec<ArchidektCategory>,
    #[serde(default)]
    cards: Vec<ArchidektCardSlot>,
    #[serde(default, alias = "deckTags")]
    deck_tags: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct ArchidektCategory {
    name: String,
    #[serde(default = "default_true", alias = "includedInDeck")]
    included_in_deck: bool,
}

const fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize)]
struct ArchidektCardSlot {
    quantity: u32,
    #[serde(default)]
    categories: Vec<String>,
    card: ArchidektCardObject,
}

#[derive(Debug, Deserialize)]
struct ArchidektCardObject {
    #[serde(default)]
    uid: Option<String>,
    #[serde(default, alias = "collectorNumber")]
    collector_number: Option<String>,
    #[serde(default)]
    edition: Option<ArchidektEdition>,
    #[serde(alias = "oracleCard")]
    oracle_card: ArchidektOracleCard,
}

#[derive(Debug, Deserialize)]
struct ArchidektEdition {
    #[serde(default)]
    editioncode: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ArchidektOracleCard {
    name: String,
    #[serde(default, alias = "colorIdentity")]
    color_identity: Vec<String>,
    #[serde(default)]
    types: Vec<String>,
}

/// Parses an Archidekt `/api/decks/<id>/` JSON payload into a validated [`HarvestedCommanderDeck`].
///
/// Categories marked `includedInDeck: false` as well as `Maybeboard`, `Sideboard`, and
/// `Considering` are ignored when assembling the 100-card deck.
///
/// # Errors
///
/// Returns [`HarvesterError`] on malformed JSON, missing ID, invalid format, empty
/// commanders, deck-size mismatch, singleton violations, or color-identity mismatches.
pub fn parse_archidekt_deck_json(raw_json: &str) -> Result<HarvestedCommanderDeck, HarvesterError> {
    check_payload_size(SOURCE, raw_json)?;
    let provenance_sha = sha256_hex(raw_json.as_bytes());
    let payload: ArchidektDeckPayload =
        serde_json::from_str(raw_json).map_err(|source| HarvesterError::Json {
            source_site: SOURCE,
            source,
        })?;

    let source_id = match payload.id {
        Some(serde_json::Value::Number(num)) => num.to_string(),
        Some(serde_json::Value::String(s)) if !s.trim().is_empty() => s.trim().to_owned(),
        _ => {
            return Err(HarvesterError::MalformedPayload {
                source_site: SOURCE,
                reason: "missing numeric or string `id` field".to_owned(),
            });
        }
    };

    // Archidekt format code 3 is Commander/EDH.
    if let Some(fmt) = payload.deck_format
        && fmt != 3
    {
        return Err(HarvesterError::MalformedPayload {
            source_site: SOURCE,
            reason: format!("expected Commander deckFormat=3, got {fmt}"),
        });
    }

    let mut excluded_categories: BTreeSet<String> = ["maybeboard", "sideboard", "considering"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    for cat in &payload.categories {
        if !cat.included_in_deck {
            excluded_categories.insert(cat.name.trim().to_ascii_lowercase());
        }
    }

    let mut commander_names = Vec::new();
    let mut partner_names = Vec::new();
    let mut commander_identities = Vec::new();
    let mut cards = Vec::new();

    for slot in payload.cards {
        let lower_cats: Vec<String> = slot
            .categories
            .iter()
            .map(|c| c.trim().to_ascii_lowercase())
            .collect();
        let is_commander = lower_cats
            .iter()
            .any(|c| c == "commander" || c == "commanders");
        if !is_commander
            && !lower_cats.is_empty()
            && lower_cats.iter().all(|c| excluded_categories.contains(c))
        {
            continue;
        }
        if slot.quantity == 0 {
            return Err(HarvesterError::InvalidQuantity {
                source_site: SOURCE,
                card_name: slot.card.oracle_card.name,
                quantity: 0,
            });
        }

        let cid = normalize_color_identity(SOURCE, &slot.card.oracle_card.color_identity)?;
        let role = if is_commander {
            commander_identities.push(cid.clone());
            if commander_names.is_empty() {
                commander_names.push(slot.card.oracle_card.name.clone());
                HarvestedCardRole::Commander
            } else {
                partner_names.push(slot.card.oracle_card.name.clone());
                HarvestedCardRole::Partner
            }
        } else {
            HarvestedCardRole::Mainboard
        };

        let type_hint = if slot.card.oracle_card.types.is_empty() {
            None
        } else {
            Some(slot.card.oracle_card.types.join(" "))
        };

        cards.push(HarvestedCardEntry {
            name: slot.card.oracle_card.name,
            quantity: slot.quantity,
            role,
            color_identity: cid,
            set_code: slot.card.edition.and_then(|ed| ed.editioncode),
            collector_number: slot.card.collector_number,
            oracle_id: slot.card.uid,
            type_hint,
        });
    }

    let color_identity = union_color_identities(commander_identities.iter().map(Vec::as_slice));
    let bracket_or_power = match payload.bracket.as_ref().or(payload.power_level.as_ref()) {
        Some(serde_json::Value::Number(n)) => Some(format!("bracket_{n}")),
        Some(serde_json::Value::String(s)) if !s.trim().is_empty() => Some(s.trim().to_owned()),
        _ => None,
    };

    let deck = HarvestedCommanderDeck {
        source_site: HarvestSource::Archidekt,
        source_id,
        deck_name: payload.name,
        commander_names,
        partner_names,
        color_identity,
        bracket_or_power,
        cards,
        combo_tags: payload.deck_tags,
        provenance_sha,
    };

    deck.validate()?;
    Ok(deck)
}
