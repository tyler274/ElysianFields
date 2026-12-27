//! Offline parser for Moxfield `api2.moxfield.com` v2/v3 Commander deck JSON payloads.

use std::collections::BTreeMap;

use ef_mtg_importer::sha256_hex;
use serde::Deserialize;

use crate::error::HarvesterError;
use crate::schema::{
    HarvestSource, HarvestedCardEntry, HarvestedCardRole, HarvestedCommanderDeck,
    check_payload_size, normalize_color_identity, union_color_identities,
};

const SOURCE: &str = "moxfield";

#[derive(Debug, Deserialize)]
struct MoxfieldEnvelope {
    data: Option<MoxfieldDeckPayload>,
    #[serde(flatten)]
    direct: Option<MoxfieldDeckPayload>,
}

#[derive(Debug, Deserialize)]
struct MoxfieldDeckPayload {
    #[serde(alias = "publicId")]
    id: Option<String>,
    name: Option<String>,
    format: Option<String>,
    #[serde(alias = "bracketLevel")]
    bracket: Option<serde_json::Value>,
    #[serde(alias = "powerLevel")]
    power_level: Option<serde_json::Value>,
    #[serde(default)]
    boards: BTreeMap<String, MoxfieldBoard>,
    #[serde(default)]
    commanders: BTreeMap<String, MoxfieldCardSlot>,
    #[serde(default)]
    mainboard: BTreeMap<String, MoxfieldCardSlot>,
    #[serde(default)]
    tags: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct MoxfieldBoard {
    #[serde(default)]
    cards: BTreeMap<String, MoxfieldCardSlot>,
}

#[derive(Debug, Deserialize)]
struct MoxfieldCardSlot {
    quantity: u32,
    card: MoxfieldCardMeta,
}

#[derive(Debug, Deserialize)]
struct MoxfieldCardMeta {
    name: String,
    #[serde(default, alias = "colorIdentity")]
    color_identity: Vec<String>,
    #[serde(default)]
    set: Option<String>,
    #[serde(default, alias = "collector_number")]
    cn: Option<String>,
    #[serde(default, alias = "scryfall_id")]
    oracle_id: Option<String>,
    #[serde(default)]
    type_line: Option<String>,
}

/// Parses a Moxfield v2 or v3 deck JSON payload into a validated [`HarvestedCommanderDeck`].
///
/// # Errors
///
/// Returns [`HarvesterError`] on invalid JSON, missing deck ID, empty commanders,
/// invalid size, singleton violations, or color-identity mismatches.
pub fn parse_moxfield_deck_json(raw_json: &str) -> Result<HarvestedCommanderDeck, HarvesterError> {
    check_payload_size(SOURCE, raw_json)?;
    let provenance_sha = sha256_hex(raw_json.as_bytes());
    let envelope: MoxfieldEnvelope =
        serde_json::from_str(raw_json).map_err(|source| HarvesterError::Json {
            source_site: SOURCE,
            source,
        })?;

    let payload =
        envelope
            .data
            .or(envelope.direct)
            .ok_or_else(|| HarvesterError::MalformedPayload {
                source_site: SOURCE,
                reason: "missing Moxfield deck object".to_owned(),
            })?;

    let source_id = payload
        .id
        .filter(|id| !id.trim().is_empty())
        .ok_or_else(|| HarvesterError::MalformedPayload {
            source_site: SOURCE,
            reason: "missing non-empty `id` or `publicId` field".to_owned(),
        })?;

    if let Some(format) = payload.format.as_deref() {
        let lower = format.trim().to_ascii_lowercase();
        if !matches!(lower.as_str(), "commander" | "edh" | "cedh") {
            return Err(HarvesterError::MalformedPayload {
                source_site: SOURCE,
                reason: format!("unsupported non-commander format `{format}`"),
            });
        }
    }

    let commanders_map = if let Some(board) = payload.boards.get("commanders") {
        &board.cards
    } else {
        &payload.commanders
    };

    let mainboard_map = if let Some(board) = payload.boards.get("mainboard") {
        &board.cards
    } else {
        &payload.mainboard
    };

    let mut commander_names = Vec::new();
    let mut partner_names = Vec::new();
    let mut commander_identities = Vec::new();
    let mut cards = Vec::new();

    for (idx, slot) in commanders_map.values().enumerate() {
        if slot.quantity == 0 {
            return Err(HarvesterError::InvalidQuantity {
                source_site: SOURCE,
                card_name: slot.card.name.clone(),
                quantity: 0,
            });
        }
        let cid = normalize_color_identity(SOURCE, &slot.card.color_identity)?;
        commander_identities.push(cid.clone());
        let role = if idx == 0 {
            commander_names.push(slot.card.name.clone());
            HarvestedCardRole::Commander
        } else {
            partner_names.push(slot.card.name.clone());
            HarvestedCardRole::Partner
        };
        cards.push(HarvestedCardEntry {
            name: slot.card.name.clone(),
            quantity: slot.quantity,
            role,
            color_identity: cid,
            set_code: slot.card.set.clone(),
            collector_number: slot.card.cn.clone(),
            oracle_id: slot.card.oracle_id.clone(),
            type_hint: slot.card.type_line.clone(),
        });
    }

    let color_identity = union_color_identities(commander_identities.iter().map(Vec::as_slice));

    for slot in mainboard_map.values() {
        if slot.quantity == 0 {
            return Err(HarvesterError::InvalidQuantity {
                source_site: SOURCE,
                card_name: slot.card.name.clone(),
                quantity: 0,
            });
        }
        let cid = normalize_color_identity(SOURCE, &slot.card.color_identity)?;
        cards.push(HarvestedCardEntry {
            name: slot.card.name.clone(),
            quantity: slot.quantity,
            role: HarvestedCardRole::Mainboard,
            color_identity: cid,
            set_code: slot.card.set.clone(),
            collector_number: slot.card.cn.clone(),
            oracle_id: slot.card.oracle_id.clone(),
            type_hint: slot.card.type_line.clone(),
        });
    }

    let bracket_or_power = format_bracket_or_power(payload.bracket.as_ref())
        .or_else(|| format_bracket_or_power(payload.power_level.as_ref()));

    let deck = HarvestedCommanderDeck {
        source_site: HarvestSource::Moxfield,
        source_id,
        deck_name: payload.name,
        commander_names,
        partner_names,
        color_identity,
        bracket_or_power,
        cards,
        combo_tags: payload.tags,
        provenance_sha,
    };

    deck.validate()?;
    Ok(deck)
}

fn format_bracket_or_power(value: Option<&serde_json::Value>) -> Option<String> {
    match value? {
        serde_json::Value::Number(n) => Some(format!("bracket_{n}")),
        serde_json::Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_owned()),
        _ => None,
    }
}
