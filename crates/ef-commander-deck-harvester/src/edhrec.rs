//! Offline parser for EDHREC `json.edhrec.com` commander average-deck JSON payloads.

use ef_mtg_deckbuilder::parse_decklist;
use ef_mtg_importer::sha256_hex;
use serde::Deserialize;

use crate::error::HarvesterError;
use crate::schema::{
    HarvestSource, HarvestedCardEntry, HarvestedCardRole, HarvestedCommanderDeck,
    check_payload_size, normalize_color_identity, union_color_identities,
};

const SOURCE: &str = "edhrec";

#[derive(Debug, Deserialize)]
struct EdhrecPayload {
    #[serde(default)]
    header: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    bracket: Option<String>,
    #[serde(default)]
    container: Option<EdhrecContainer>,
    #[serde(default)]
    commanders: Vec<EdhrecCommanderEntry>,
    #[serde(default)]
    deck: Vec<String>,
    #[serde(default)]
    cardlists: Vec<EdhrecCardList>,
    #[serde(default)]
    tags: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct EdhrecContainer {
    #[serde(default)]
    json_dict: Option<EdhrecJsonDict>,
}

#[derive(Debug, Deserialize)]
struct EdhrecJsonDict {
    #[serde(default)]
    card: Option<EdhrecCommanderEntry>,
    #[serde(default)]
    commanders: Vec<EdhrecCommanderEntry>,
    #[serde(default)]
    cardlists: Vec<EdhrecCardList>,
    #[serde(default)]
    deck: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct EdhrecCommanderEntry {
    name: String,
    #[serde(default)]
    sanitized: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    color_identity: Vec<String>,
    #[serde(default)]
    primary_type: Option<String>,
}

#[derive(Debug, Deserialize)]
struct EdhrecCardList {
    #[serde(default)]
    header: Option<String>,
    #[serde(default)]
    cardviews: Vec<EdhrecCardView>,
}

#[derive(Debug, Deserialize)]
struct EdhrecCardView {
    name: String,
    #[serde(default = "default_one")]
    quantity: u32,
    #[serde(default)]
    color_identity: Vec<String>,
    #[serde(default)]
    primary_type: Option<String>,
}

const fn default_one() -> u32 {
    1
}

/// Parses an EDHREC `json.edhrec.com` average-deck JSON payload into a validated
/// [`HarvestedCommanderDeck`].
///
/// Supports both `cardlists` (`cardviews`) and plain-text `deck` line arrays (parsed via
/// `ef_mtg_deckbuilder::parse_decklist`).
///
/// # Errors
///
/// Returns [`HarvesterError`] on invalid JSON, missing commander metadata, malformed lines,
/// invalid deck size, singleton violations, or color-identity mismatches.
pub fn parse_edhrec_average_deck_json(
    raw_json: &str,
) -> Result<HarvestedCommanderDeck, HarvesterError> {
    check_payload_size(SOURCE, raw_json)?;
    let provenance_sha = sha256_hex(raw_json.as_bytes());
    let payload: EdhrecPayload =
        serde_json::from_str(raw_json).map_err(|source| HarvesterError::Json {
            source_site: SOURCE,
            source,
        })?;

    let nested = payload
        .container
        .as_ref()
        .and_then(|c| c.json_dict.as_ref());

    let mut commanders = Vec::new();
    if !payload.commanders.is_empty() {
        commanders.extend(payload.commanders.iter().cloned());
    } else if let Some(dict) = nested {
        if !dict.commanders.is_empty() {
            commanders.extend(dict.commanders.iter().cloned());
        } else if let Some(card) = &dict.card {
            commanders.push(card.clone());
        }
    }

    if commanders.is_empty() {
        return Err(HarvesterError::MalformedPayload {
            source_site: SOURCE,
            reason: "missing commander object in EDHREC payload".to_owned(),
        });
    }

    let source_id = commanders[0]
        .sanitized
        .clone()
        .or_else(|| commanders[0].url.clone())
        .unwrap_or_else(|| slugify_name(&commanders[0].name));

    let mut commander_names = Vec::new();
    let mut partner_names = Vec::new();
    let mut commander_identities = Vec::new();
    let mut cards = Vec::new();

    for (idx, cmd) in commanders.iter().enumerate() {
        let cid = normalize_color_identity(SOURCE, &cmd.color_identity)?;
        commander_identities.push(cid.clone());
        let role = if idx == 0 {
            commander_names.push(cmd.name.clone());
            HarvestedCardRole::Commander
        } else {
            partner_names.push(cmd.name.clone());
            HarvestedCardRole::Partner
        };
        cards.push(HarvestedCardEntry {
            name: cmd.name.clone(),
            quantity: 1,
            role,
            color_identity: cid,
            set_code: None,
            collector_number: None,
            oracle_id: None,
            type_hint: cmd.primary_type.clone(),
        });
    }

    let color_identity = union_color_identities(commander_identities.iter().map(Vec::as_slice));

    let cardlists = if !payload.cardlists.is_empty() {
        payload.cardlists.as_slice()
    } else {
        nested.map_or(&[][..], |d| d.cardlists.as_slice())
    };

    let deck_lines = if !payload.deck.is_empty() {
        payload.deck.as_slice()
    } else {
        nested.map_or(&[][..], |d| d.deck.as_slice())
    };

    if !cardlists.is_empty() {
        for list in cardlists {
            let header_hint = list.header.as_deref();
            for view in &list.cardviews {
                if view.quantity == 0 {
                    return Err(HarvesterError::InvalidQuantity {
                        source_site: SOURCE,
                        card_name: view.name.clone(),
                        quantity: 0,
                    });
                }
                let cid = normalize_color_identity(SOURCE, &view.color_identity)?;
                cards.push(HarvestedCardEntry {
                    name: view.name.clone(),
                    quantity: view.quantity,
                    role: HarvestedCardRole::Mainboard,
                    color_identity: cid,
                    set_code: None,
                    collector_number: None,
                    oracle_id: None,
                    type_hint: view
                        .primary_type
                        .clone()
                        .or_else(|| header_hint.map(str::to_owned)),
                });
            }
        }
    } else if !deck_lines.is_empty() {
        let joined = format!("Deck\n{}", deck_lines.join("\n"));
        let parsed = parse_decklist(&joined).map_err(|err| HarvesterError::DecklistParse {
            source_site: SOURCE,
            reason: err.to_string(),
        })?;
        for entry in parsed.deck {
            cards.push(HarvestedCardEntry {
                name: entry.name,
                quantity: entry.quantity,
                role: HarvestedCardRole::Mainboard,
                color_identity: Vec::new(),
                set_code: entry.set_code,
                collector_number: entry.collector_number,
                oracle_id: None,
                type_hint: None,
            });
        }
    } else {
        return Err(HarvesterError::MalformedPayload {
            source_site: SOURCE,
            reason: "EDHREC payload contains neither `cardlists` nor `deck` entries".to_owned(),
        });
    }

    let deck_name = payload
        .header
        .or(payload.description)
        .or_else(|| Some(format!("{} (EDHREC Average)", commander_names[0])));

    let deck = HarvestedCommanderDeck {
        source_site: HarvestSource::Edhrec,
        source_id,
        deck_name,
        commander_names,
        partner_names,
        color_identity,
        bracket_or_power: payload.bracket,
        cards,
        combo_tags: payload.tags,
        provenance_sha,
    };

    deck.validate()?;
    Ok(deck)
}

fn slugify_name(name: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
    }
    slug.trim_end_matches('-').to_owned()
}
