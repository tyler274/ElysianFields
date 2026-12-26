//! Deterministic showcase summary exercising Scryfall/MTGJSON ingest, indexing, and ruleset bridging.

use ef_format_ruleset_engine::{
    EffectiveRuleset, FormatId, builtin_ruleset, is_card_legal_in_ruleset,
};
use ef_mtg_rules::{Color, ColorIdentity};
use serde::{Deserialize, Serialize};

use crate::index::CardDbIndex;
use crate::types::LegalityStatus;

const SHOWCASE_SCRYFALL_JSON: &str = r#"[
  {
    "object": "card",
    "oracle_id": "showcase-bolt",
    "name": "Lightning Bolt",
    "layout": "normal",
    "mana_cost": "{R}",
    "cmc": 1.0,
    "type_line": "Instant",
    "oracle_text": "Lightning Bolt deals 3 damage to any target.",
    "colors": ["R"],
    "color_identity": ["R"],
    "keywords": [],
    "rarity": "common",
    "set": "sta",
    "collector_number": "42",
    "edhrec_rank": 12,
    "reserved": false,
    "legalities": {
      "commander": "legal",
      "modern": "legal",
      "legacy": "legal",
      "vintage": "legal",
      "pauper": "legal",
      "standard": "not_legal",
      "pioneer": "not_legal",
      "oathbreaker": "legal",
      "brawl": "not_legal"
    }
  },
  {
    "object": "card",
    "oracle_id": "showcase-delver",
    "name": "Delver of Secrets // Insectile Aberration",
    "layout": "transform",
    "cmc": 1.0,
    "color_identity": ["U"],
    "keywords": ["Transform", "Flying"],
    "rarity": "common",
    "set": "isd",
    "collector_number": "51",
    "edhrec_rank": 1450,
    "reserved": false,
    "card_faces": [
      {
        "name": "Delver of Secrets",
        "mana_cost": "{U}",
        "type_line": "Creature - Human Wizard",
        "oracle_text": "At the beginning of your upkeep, look at the top card of your library.",
        "colors": ["U"],
        "power": "1",
        "toughness": "1"
      },
      {
        "name": "Insectile Aberration",
        "mana_cost": "",
        "type_line": "Creature - Human Insect",
        "oracle_text": "Flying",
        "colors": ["U"],
        "power": "3",
        "toughness": "2"
      }
    ],
    "legalities": {
      "commander": "legal",
      "modern": "legal",
      "legacy": "legal",
      "vintage": "legal",
      "pauper": "legal"
    }
  },
  {
    "object": "card",
    "oracle_id": "showcase-urza",
    "name": "Urza, Lord High Artificer",
    "layout": "normal",
    "mana_cost": "{2}{U}{U}",
    "cmc": 4.0,
    "type_line": "Legendary Creature - Human Artificer",
    "oracle_text": "Tap an untapped artifact you control: Add {U}.",
    "colors": ["U"],
    "color_identity": ["U"],
    "keywords": [],
    "power": "1",
    "toughness": "4",
    "rarity": "mythic",
    "set": "mh1",
    "collector_number": "75",
    "edhrec_rank": 85,
    "reserved": false,
    "legalities": {
      "commander": "legal",
      "modern": "legal",
      "legacy": "legal",
      "vintage": "legal",
      "pauper": "not_legal"
    }
  },
  {
    "object": "card",
    "oracle_id": "showcase-crypt",
    "name": "Mana Crypt",
    "layout": "normal",
    "mana_cost": "{0}",
    "cmc": 0.0,
    "type_line": "Artifact",
    "oracle_text": "At the beginning of your upkeep, flip a coin. {T}: Add {C}{C}.",
    "colors": [],
    "color_identity": [],
    "keywords": [],
    "rarity": "mythic",
    "set": "2xm",
    "collector_number": "270",
    "edhrec_rank": 19,
    "reserved": false,
    "legalities": {
      "commander": "banned",
      "legacy": "banned",
      "vintage": "restricted"
    }
  },
  {
    "object": "card",
    "oracle_id": "showcase-token",
    "name": "Treasure",
    "layout": "token",
    "mana_cost": "",
    "cmc": 0.0,
    "type_line": "Token Artifact - Treasure",
    "oracle_text": "{T}, Sacrifice this artifact: Add one mana of any color.",
    "colors": [],
    "color_identity": [],
    "rarity": "common",
    "set": "txln"
  }
]"#;

/// Deterministic summary emitted by [`showcase_scryfall_bulk_ingest`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScryfallBulkShowcase {
    /// Number of playable cards indexed from the showcase Scryfall payload.
    pub indexed_cards: usize,
    /// Size in bytes of the compact JSONL index representation.
    pub jsonl_bytes: usize,
    /// Whether JSONL round-trip preserved exact record count.
    pub jsonl_round_trip_ok: bool,
    /// Full canonical name resolved from front-face alias `"Delver of Secrets"`.
    pub delver_alias_resolved: Option<String>,
    /// Top fuzzy suggestion for typo `"Lightening Blt"`.
    pub fuzzy_bolt_suggestion: Option<String>,
    /// Number of commander-eligible cards discovered.
    pub commander_count: usize,
    /// Number of cards banned in Commander inside the sample index.
    pub commander_banned_count: usize,
    /// Number of entries bridged to `ef-format-ruleset-engine`.
    pub ruleset_catalog_entries: usize,
    /// Result of validating `"Lightning Bolt"` inside mono-red Commander via `ef-format-ruleset-engine`.
    pub bolt_legal_in_mono_red_commander: bool,
}

/// Runs an offline end-to-end showcase of Scryfall ingest, indexing, lookup, JSONL persistence,
/// and `ef-format-ruleset-engine` bridging.
#[must_use]
pub fn showcase_scryfall_bulk_ingest() -> ScryfallBulkShowcase {
    let index =
        CardDbIndex::from_scryfall_json(SHOWCASE_SCRYFALL_JSON).expect("valid showcase payload");
    let jsonl = index.to_jsonl().expect("jsonl serialization");
    let reloaded = CardDbIndex::from_jsonl(&jsonl).expect("jsonl reload");
    let snapshot = reloaded.to_card_catalog_snapshot();
    let ruleset = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Commander));
    let mono_red = ColorIdentity::from_color(Color::Red);
    let bolt_check = is_card_legal_in_ruleset("Lightning Bolt", mono_red, &ruleset, &snapshot);

    ScryfallBulkShowcase {
        indexed_cards: index.len(),
        jsonl_bytes: jsonl.len(),
        jsonl_round_trip_ok: reloaded.len() == index.len() && reloaded.records() == index.records(),
        delver_alias_resolved: reloaded.lookup("Delver of Secrets").map(|r| r.name.clone()),
        fuzzy_bolt_suggestion: reloaded
            .did_you_mean("Lightening Blt", 3, 1)
            .first()
            .map(|(r, _)| r.name.clone()),
        commander_count: reloaded.query_commanders(None).len(),
        commander_banned_count: reloaded
            .query_by_format_legality(FormatId::Commander, LegalityStatus::Banned)
            .len(),
        ruleset_catalog_entries: snapshot.cards().len(),
        bolt_legal_in_mono_red_commander: bolt_check.is_legal,
    }
}

/// Runs [`showcase_scryfall_bulk_ingest`] and returns pretty-printed JSON.
#[must_use]
pub fn showcase_scryfall_bulk_ingest_json() -> String {
    serde_json::to_string_pretty(&showcase_scryfall_bulk_ingest())
        .expect("showcase serialization is infallible")
}
