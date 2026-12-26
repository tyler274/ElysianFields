use ef_format_ruleset_engine::{
    CardLegalityStatus, EffectiveRuleset, FormatId, builtin_ruleset, is_card_legal_in_ruleset,
    matches_color_identity,
};
use ef_mtg_deckbuilder::{LandKind, Rarity};
use ef_mtg_rules::{Color, ColorIdentity, CommanderLegality};
use ef_scryfall_bulk_ingest::{
    BulkIngestError, CardDbIndex, CardLayout, IngestOptions, LegalityStatus, ascii_display_text,
    fold_card_name, ingest_mtgjson_atomic, ingest_mtgjson_atomic_with_options,
    ingest_scryfall_json, ingest_scryfall_json_with_options, levenshtein_distance, parse_mana_pips,
    showcase_scryfall_bulk_ingest, showcase_scryfall_bulk_ingest_json,
};

const RICH_SCRYFALL_FIXTURE: &str = r#"[
  {
    "object": "card",
    "oracle_id": "id-bolt",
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
      "standard": "not_legal",
      "modern": "legal",
      "legacy": "legal",
      "vintage": "legal",
      "pauper": "legal",
      "pioneer": "not_legal",
      "oathbreaker": "legal",
      "brawl": "not_legal",
      "paupercommander": "legal"
    }
  },
  {
    "object": "card",
    "oracle_id": "id-delver",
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
        "type_line": "Creature — Human Wizard",
        "oracle_text": "At the beginning of your upkeep, look at the top card of your library.",
        "colors": ["U"],
        "power": "1",
        "toughness": "1"
      },
      {
        "name": "Insectile Aberration",
        "mana_cost": "",
        "type_line": "Creature — Human Insect",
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
      "pauper": "legal",
      "pioneer": "not_legal"
    }
  },
  {
    "object": "card",
    "oracle_id": "id-valakut",
    "name": "Valakut Awakening // Valakut Stoneforge",
    "layout": "modal_dfc",
    "cmc": 3.0,
    "color_identity": ["R"],
    "keywords": [],
    "rarity": "rare",
    "set": "znr",
    "collector_number": "174",
    "edhrec_rank": 220,
    "reserved": false,
    "card_faces": [
      {
        "name": "Valakut Awakening",
        "mana_cost": "{2}{R}",
        "type_line": "Instant",
        "oracle_text": "Put any number of cards from your hand on the bottom of your library, then draw that many cards plus one.",
        "colors": ["R"]
      },
      {
        "name": "Valakut Stoneforge",
        "mana_cost": "",
        "type_line": "Land",
        "oracle_text": "Valakut Stoneforge enters tapped. {T}: Add {R}.",
        "colors": []
      }
    ],
    "legalities": {
      "commander": "legal",
      "modern": "legal",
      "pioneer": "legal",
      "legacy": "legal",
      "vintage": "legal"
    }
  },
  {
    "object": "card",
    "oracle_id": "id-fire-ice",
    "name": "Fire // Ice",
    "layout": "split",
    "mana_cost": "{1}{R} // {1}{U}",
    "cmc": 4.0,
    "type_line": "Instant // Instant",
    "colors": ["R", "U"],
    "color_identity": ["R", "U"],
    "keywords": [],
    "rarity": "uncommon",
    "set": "mh2",
    "collector_number": "290",
    "edhrec_rank": 950,
    "reserved": false,
    "card_faces": [
      {
        "name": "Fire",
        "mana_cost": "{1}{R}",
        "type_line": "Instant",
        "oracle_text": "Fire deals 2 damage divided as you choose among one or two targets.",
        "colors": ["R"]
      },
      {
        "name": "Ice",
        "mana_cost": "{1}{U}",
        "type_line": "Instant",
        "oracle_text": "Tap target permanent. Draw a card.",
        "colors": ["U"]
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
    "oracle_id": "id-bonecrusher",
    "name": "Bonecrusher Giant // Stomp",
    "layout": "adventure",
    "mana_cost": "{2}{R} // {1}{R}",
    "cmc": 3.0,
    "type_line": "Creature — Giant // Instant — Adventure",
    "colors": ["R"],
    "color_identity": ["R"],
    "keywords": [],
    "power": "4",
    "toughness": "3",
    "rarity": "rare",
    "set": "eld",
    "collector_number": "115",
    "edhrec_rank": 1100,
    "reserved": false,
    "card_faces": [
      {
        "name": "Bonecrusher Giant",
        "mana_cost": "{2}{R}",
        "type_line": "Creature — Giant",
        "oracle_text": "Whenever Bonecrusher Giant becomes the target of a spell, it deals 2 damage to that spell's controller.",
        "colors": ["R"],
        "power": "4",
        "toughness": "3"
      },
      {
        "name": "Stomp",
        "mana_cost": "{1}{R}",
        "type_line": "Instant — Adventure",
        "oracle_text": "Damage can't be prevented this turn. Stomp deals 2 damage to any target.",
        "colors": ["R"]
      }
    ],
    "legalities": {
      "commander": "legal",
      "modern": "legal",
      "pioneer": "legal",
      "legacy": "legal",
      "vintage": "legal"
    }
  },
  {
    "object": "card",
    "oracle_id": "id-akki",
    "name": "Akki Lavarunner // Tok-Tok, Volcano Born",
    "layout": "flip",
    "mana_cost": "{3}{R}",
    "cmc": 4.0,
    "type_line": "Creature — Goblin Warrior // Legendary Creature — Goblin Shaman",
    "colors": ["R"],
    "color_identity": ["R"],
    "keywords": ["Haste"],
    "rarity": "rare",
    "set": "chk",
    "collector_number": "153",
    "card_faces": [
      {
        "name": "Akki Lavarunner",
        "mana_cost": "{3}{R}",
        "type_line": "Creature — Goblin Warrior",
        "oracle_text": "Haste",
        "colors": ["R"],
        "power": "1",
        "toughness": "1"
      },
      {
        "name": "Tok-Tok, Volcano Born",
        "mana_cost": "",
        "type_line": "Legendary Creature — Goblin Shaman",
        "oracle_text": "Protection from red.",
        "colors": ["R"],
        "power": "2",
        "toughness": "2"
      }
    ],
    "legalities": {
      "commander": "legal",
      "modern": "legal",
      "legacy": "legal",
      "vintage": "legal"
    }
  },
  {
    "object": "card",
    "oracle_id": "id-gisela-meld",
    "name": "Gisela, the Broken Blade",
    "layout": "meld",
    "mana_cost": "{2}{W}{W}",
    "cmc": 4.0,
    "type_line": "Legendary Creature — Angel Horror",
    "oracle_text": "Flying, first strike, lifelink. (Melds with Bruna, the Fading Light.)",
    "colors": ["W"],
    "color_identity": ["W"],
    "keywords": ["Flying", "First strike", "Lifelink"],
    "power": "4",
    "toughness": "3",
    "rarity": "mythic",
    "set": "emn",
    "collector_number": "28",
    "edhrec_rank": 1800,
    "reserved": false,
    "legalities": {
      "commander": "legal",
      "modern": "legal",
      "pioneer": "legal"
    }
  },
  {
    "object": "card",
    "oracle_id": "id-jace",
    "name": "Jace, the Mind Sculptor",
    "layout": "normal",
    "mana_cost": "{2}{U}{U}",
    "cmc": 4.0,
    "type_line": "Legendary Planeswalker — Jace",
    "oracle_text": "+2: Look at the top card of target player's library.\n0: Draw three cards, then put two cards from your hand on top of your library.",
    "colors": ["U"],
    "color_identity": ["U"],
    "keywords": [],
    "loyalty": "3",
    "rarity": "mythic",
    "set": "2xm",
    "collector_number": "56",
    "edhrec_rank": 540,
    "reserved": false,
    "legalities": {
      "commander": "legal",
      "modern": "legal",
      "legacy": "legal",
      "vintage": "legal",
      "oathbreaker": "legal",
      "brawl": "legal"
    }
  },
  {
    "object": "card",
    "oracle_id": "id-invasion",
    "name": "Invasion of Ikoria // Zilortha, Apex of Ikoria",
    "layout": "battle",
    "cmc": 2.0,
    "color_identity": ["G"],
    "keywords": ["Transform"],
    "rarity": "rare",
    "set": "mom",
    "collector_number": "190",
    "card_faces": [
      {
        "name": "Invasion of Ikoria",
        "mana_cost": "{X}{G}{G}",
        "type_line": "Battle — Siege",
        "oracle_text": "When Invasion of Ikoria enters, search your library for a non-Human creature card.",
        "colors": ["G"],
        "defense": "6"
      },
      {
        "name": "Zilortha, Apex of Ikoria",
        "mana_cost": "",
        "type_line": "Legendary Creature — Dinosaur",
        "oracle_text": "Reach",
        "colors": ["G"],
        "power": "8",
        "toughness": "8"
      }
    ],
    "legalities": {
      "commander": "legal",
      "standard": "legal",
      "pioneer": "legal",
      "modern": "legal"
    }
  },
  {
    "object": "card",
    "oracle_id": "id-thrasios",
    "name": "Thrasios, Triton Hero",
    "layout": "normal",
    "mana_cost": "{G}{U}",
    "cmc": 2.0,
    "type_line": "Legendary Creature — Merfolk Wizard",
    "oracle_text": "{4}: Scry 1, then reveal the top card of your library.\nPartner",
    "colors": ["G", "U"],
    "color_identity": ["G", "U"],
    "keywords": ["Partner"],
    "power": "1",
    "toughness": "3",
    "rarity": "rare",
    "set": "c16",
    "collector_number": "46",
    "edhrec_rank": 65,
    "reserved": false,
    "legalities": {
      "commander": "legal",
      "legacy": "legal",
      "vintage": "legal"
    }
  },
  {
    "object": "card",
    "oracle_id": "id-agent-iron-throne",
    "name": "Agent of the Iron Throne",
    "layout": "normal",
    "mana_cost": "{2}{B}",
    "cmc": 3.0,
    "type_line": "Legendary Enchantment — Background",
    "oracle_text": "Commander creatures you own have whenever an artifact or creature dies, each opponent loses 1 life.",
    "colors": ["B"],
    "color_identity": ["B"],
    "keywords": [],
    "rarity": "uncommon",
    "set": "clb",
    "collector_number": "107",
    "edhrec_rank": 400,
    "reserved": false,
    "legalities": {
      "commander": "legal",
      "legacy": "legal",
      "vintage": "legal"
    }
  },
  {
    "object": "card",
    "oracle_id": "id-wilson",
    "name": "Wilson, Refined Grizzly",
    "layout": "normal",
    "mana_cost": "{1}{G}",
    "cmc": 2.0,
    "type_line": "Legendary Creature — Bear Warrior",
    "oracle_text": "Vigilance, reach, trample.\nChoose a Background",
    "colors": ["G"],
    "color_identity": ["G"],
    "keywords": ["Vigilance", "Reach", "Trample", "Choose a Background"],
    "power": "2",
    "toughness": "2",
    "rarity": "uncommon",
    "set": "clb",
    "collector_number": "261",
    "edhrec_rank": 510,
    "reserved": false,
    "legalities": {
      "commander": "legal"
    }
  },
  {
    "object": "card",
    "oracle_id": "id-lurrus",
    "name": "Lurrus of the Dream-Den",
    "layout": "normal",
    "mana_cost": "{1}{W/B}{W/B}",
    "cmc": 3.0,
    "type_line": "Legendary Creature — Cat Nightmare",
    "oracle_text": "Companion — Each permanent card in your starting deck has mana value 2 or less.\nLifelink",
    "colors": ["W", "B"],
    "color_identity": ["W", "B"],
    "keywords": ["Companion", "Lifelink"],
    "power": "3",
    "toughness": "2",
    "rarity": "rare",
    "set": "iko",
    "collector_number": "226",
    "edhrec_rank": 780,
    "reserved": false,
    "legalities": {
      "commander": "legal",
      "modern": "banned",
      "pioneer": "banned",
      "legacy": "banned",
      "vintage": "legal"
    }
  },
  {
    "object": "card",
    "oracle_id": "id-black-lotus",
    "name": "Black Lotus",
    "layout": "normal",
    "mana_cost": "{0}",
    "cmc": 0.0,
    "type_line": "Artifact",
    "oracle_text": "{T}, Sacrifice Black Lotus: Add three mana of any one color.",
    "colors": [],
    "color_identity": [],
    "keywords": [],
    "rarity": "rare",
    "set": "lea",
    "collector_number": "232",
    "reserved": true,
    "legalities": {
      "commander": "banned",
      "standard": "not_legal",
      "modern": "not_legal",
      "legacy": "banned",
      "vintage": "restricted",
      "pauper": "not_legal",
      "pioneer": "not_legal",
      "oathbreaker": "banned",
      "brawl": "not_legal"
    }
  },
  {
    "object": "card",
    "oracle_id": "id-little-girl",
    "name": "Little Girl",
    "layout": "normal",
    "mana_cost": "{HW}",
    "cmc": 0.5,
    "type_line": "Creature — Human",
    "oracle_text": "",
    "colors": ["W"],
    "color_identity": ["W"],
    "power": "1/2",
    "toughness": "1/2",
    "rarity": "common",
    "set": "unh",
    "collector_number": "16",
    "legalities": {
      "commander": "not_legal",
      "legacy": "not_legal",
      "vintage": "not_legal"
    }
  },
  {
    "object": "card",
    "oracle_id": "id-lim-dul",
    "name": "Lim-Dûl’s Vault",
    "layout": "normal",
    "mana_cost": "{U}{B}",
    "cmc": 2.0,
    "type_line": "Instant",
    "oracle_text": "Look at the top five cards of your library.",
    "colors": ["U", "B"],
    "color_identity": ["U", "B"],
    "rarity": "uncommon",
    "set": "all",
    "collector_number": "115",
    "edhrec_rank": 150,
    "reserved": false,
    "legalities": {
      "commander": "legal",
      "legacy": "legal",
      "vintage": "legal"
    }
  },
  {
    "object": "card",
    "oracle_id": "id-aether-vial",
    "name": "Æther Vial",
    "layout": "normal",
    "mana_cost": "{1}",
    "cmc": 1.0,
    "type_line": "Artifact",
    "oracle_text": "At the beginning of your upkeep, you may put a charge counter on Æther Vial.",
    "colors": [],
    "color_identity": [],
    "rarity": "rare",
    "set": "dst",
    "collector_number": "91",
    "edhrec_rank": 2000,
    "reserved": false,
    "legalities": {
      "commander": "legal",
      "modern": "legal",
      "legacy": "legal",
      "vintage": "legal"
    }
  },
  {
    "object": "card",
    "oracle_id": "id-seance",
    "name": "Séance",
    "layout": "normal",
    "mana_cost": "{2}{W}{W}",
    "cmc": 4.0,
    "type_line": "Enchantment",
    "oracle_text": "At the beginning of each upkeep, you may exile target creature card from your graveyard.",
    "colors": ["W"],
    "color_identity": ["W"],
    "rarity": "rare",
    "set": "dka",
    "collector_number": "20",
    "legalities": {
      "commander": "legal",
      "modern": "legal",
      "legacy": "legal"
    }
  },
  {
    "object": "card",
    "oracle_id": "id-plains",
    "name": "Plains",
    "layout": "normal",
    "mana_cost": "",
    "cmc": 0.0,
    "type_line": "Basic Land — Plains",
    "oracle_text": "({T}: Add {W}.)",
    "colors": [],
    "color_identity": ["W"],
    "rarity": "common",
    "set": "fdn",
    "collector_number": "272",
    "legalities": {
      "commander": "legal",
      "standard": "legal",
      "modern": "legal",
      "legacy": "legal",
      "vintage": "legal",
      "pauper": "legal",
      "pioneer": "legal"
    }
  },
  {
    "object": "card",
    "oracle_id": "id-freyalise",
    "name": "Freyalise, Llanowar's Fury",
    "layout": "normal",
    "mana_cost": "{3}{G}{G}",
    "cmc": 5.0,
    "type_line": "Legendary Planeswalker — Freyalise",
    "oracle_text": "Freyalise, Llanowar's Fury can be your commander.",
    "colors": ["G"],
    "color_identity": ["G"],
    "loyalty": "3",
    "rarity": "mythic",
    "set": "c14",
    "collector_number": "43",
    "edhrec_rank": 350,
    "legalities": {
      "commander": "legal",
      "legacy": "legal",
      "vintage": "legal"
    }
  },
  {
    "object": "card",
    "oracle_id": "id-token",
    "name": "Soldier",
    "layout": "token",
    "type_line": "Token Creature — Soldier",
    "cmc": 0.0,
    "colors": ["W"],
    "color_identity": ["W"],
    "rarity": "common",
    "set": "tfdn"
  },
  {
    "object": "card",
    "oracle_id": "id-dftoken",
    "name": "Incubator // Phyrexian",
    "layout": "double_faced_token",
    "type_line": "Token Artifact — Incubator // Token Artifact Creature — Phyrexian",
    "cmc": 0.0,
    "rarity": "common",
    "set": "tmom"
  },
  {
    "object": "card",
    "oracle_id": "id-emblem",
    "name": "Jace Emblem",
    "layout": "emblem",
    "type_line": "Emblem — Jace",
    "cmc": 0.0,
    "rarity": "common",
    "set": "temb"
  },
  {
    "object": "card",
    "oracle_id": "id-art",
    "name": "Mountain // Mountain",
    "layout": "art_series",
    "type_line": "Card // Card",
    "cmc": 0.0,
    "rarity": "common",
    "set": "amh3"
  },
  {
    "object": "card",
    "oracle_id": "id-vanguard",
    "name": "Gerrard",
    "layout": "vanguard",
    "type_line": "Vanguard",
    "cmc": 0.0,
    "rarity": "rare",
    "set": "pvan"
  },
  {
    "object": "card",
    "oracle_id": "id-scheme",
    "name": "All in Good Time",
    "layout": "scheme",
    "type_line": "Scheme",
    "cmc": 0.0,
    "rarity": "common",
    "set": "oarc"
  },
  {
    "object": "card",
    "oracle_id": "id-planar",
    "name": "Academy at Tolaria West",
    "layout": "planar",
    "type_line": "Plane — Dominaria",
    "cmc": 0.0,
    "rarity": "common",
    "set": "ohop"
  }
]"#;

const MTGJSON_ATOMIC_FIXTURE: &str = r#"{
  "meta": { "version": "5.2.2" },
  "data": {
    "Lightning Bolt": [
      {
        "name": "Lightning Bolt",
        "layout": "normal",
        "manaCost": "{R}",
        "manaValue": 1.0,
        "type": "Instant",
        "text": "Lightning Bolt deals 3 damage to any target.",
        "colors": ["R"],
        "colorIdentity": ["R"],
        "keywords": [],
        "rarity": "common",
        "firstPrinting": "STA",
        "number": "42",
        "edhrecRank": 12,
        "isReserved": false,
        "identifiers": { "scryfallOracleId": "id-bolt" },
        "legalities": {
          "commander": "Legal",
          "standard": "Not Legal",
          "modern": "Legal",
          "legacy": "Legal",
          "vintage": "Legal",
          "pauper": "Legal",
          "pioneer": "Not Legal",
          "oathbreaker": "Legal",
          "brawl": "Not Legal",
          "paupercommander": "Legal"
        }
      }
    ],
    "Delver of Secrets // Insectile Aberration": [
      {
        "name": "Delver of Secrets // Insectile Aberration",
        "faceName": "Delver of Secrets",
        "layout": "transform",
        "manaCost": "{U}",
        "manaValue": 1.0,
        "type": "Creature — Human Wizard",
        "text": "At the beginning of your upkeep, look at the top card of your library.",
        "colors": ["U"],
        "colorIdentity": ["U"],
        "keywords": ["Transform"],
        "power": "1",
        "toughness": "1",
        "rarity": "common",
        "firstPrinting": "ISD",
        "number": "51",
        "edhrecRank": 1450,
        "identifiers": { "scryfallOracleId": "id-delver" },
        "legalities": {
          "commander": "Legal",
          "modern": "Legal",
          "legacy": "Legal",
          "vintage": "Legal",
          "pauper": "Legal",
          "pioneer": "Not Legal"
        }
      },
      {
        "name": "Delver of Secrets // Insectile Aberration",
        "faceName": "Insectile Aberration",
        "layout": "transform",
        "manaCost": "",
        "manaValue": 1.0,
        "type": "Creature — Human Insect",
        "text": "Flying",
        "colors": ["U"],
        "colorIdentity": ["U"],
        "keywords": ["Flying"],
        "power": "3",
        "toughness": "2"
      }
    ],
    "Fire // Ice": [
      {
        "name": "Fire // Ice",
        "faceName": "Fire",
        "layout": "split",
        "manaCost": "{1}{R}",
        "manaValue": 4.0,
        "type": "Instant",
        "text": "Fire deals 2 damage divided as you choose among one or two targets.",
        "colors": ["R"],
        "colorIdentity": ["R", "U"],
        "rarity": "uncommon",
        "firstPrinting": "MH2",
        "number": "290",
        "edhrecRank": 950,
        "identifiers": { "scryfallOracleId": "id-fire-ice" },
        "legalities": {
          "commander": "Legal",
          "modern": "Legal",
          "legacy": "Legal",
          "vintage": "Legal",
          "pauper": "Legal"
        }
      },
      {
        "name": "Fire // Ice",
        "faceName": "Ice",
        "layout": "split",
        "manaCost": "{1}{U}",
        "manaValue": 4.0,
        "type": "Instant",
        "text": "Tap target permanent. Draw a card.",
        "colors": ["U"],
        "colorIdentity": ["R", "U"]
      }
    ],
    "Soldier Token": [
      {
        "name": "Soldier Token",
        "layout": "token",
        "type": "Token Creature — Soldier",
        "colors": ["W"],
        "colorIdentity": ["W"]
      }
    ]
  }
}"#;

#[test]
fn parses_single_faced_scryfall_card_with_all_fields() {
    let res = ingest_scryfall_json(RICH_SCRYFALL_FIXTURE).expect("ingest");
    let bolt = res
        .records
        .iter()
        .find(|r| r.name == "Lightning Bolt")
        .expect("bolt");
    assert_eq!(bolt.id, "id-bolt");
    assert_eq!(bolt.layout, CardLayout::Normal);
    assert_eq!(bolt.mana_cost, "{R}");
    assert_eq!(bolt.mana_value_x2, 2);
    assert_eq!(bolt.mana_value(), 1);
    assert_eq!(bolt.colors, ColorIdentity::from_color(Color::Red));
    assert_eq!(bolt.color_identity, ColorIdentity::from_color(Color::Red));
    assert_eq!(bolt.type_line, "Instant");
    assert_eq!(bolt.rarity, Rarity::Common);
    assert_eq!(bolt.set_code, "STA");
    assert_eq!(bolt.collector_number.as_deref(), Some("42"));
    assert_eq!(bolt.edhrec_rank, Some(12));
    assert!(!bolt.is_reserved());
    assert!(!bolt.is_legendary());
    assert_eq!(bolt.land_kind(), LandKind::NonLand);
    assert!(bolt.legalities.is_legal(FormatId::Commander));
    assert!(bolt.legalities.is_legal(FormatId::Modern));
    assert!(bolt.legalities.is_legal(FormatId::Pauper));
    assert!(!bolt.legalities.is_legal(FormatId::Standard));
    assert_eq!(
        bolt.legalities.get(FormatId::Pioneer),
        Some(LegalityStatus::NotLegal)
    );
}

#[test]
fn parses_transform_dfc_faces_and_front_stats() {
    let index = CardDbIndex::from_scryfall_json(RICH_SCRYFALL_FIXTURE).expect("ingest");
    let delver = index
        .get_exact("Delver of Secrets // Insectile Aberration")
        .expect("delver");
    assert_eq!(delver.layout, CardLayout::Transform);
    assert_eq!(delver.faces.len(), 2);
    assert_eq!(delver.faces[0].name, "Delver of Secrets");
    assert_eq!(delver.faces[1].name, "Insectile Aberration");
    assert_eq!(delver.power.as_deref(), Some("1"));
    assert_eq!(delver.toughness.as_deref(), Some("1"));
    assert_eq!(delver.faces[1].power.as_deref(), Some("3"));
    assert_eq!(delver.faces[1].toughness.as_deref(), Some("2"));
    assert_eq!(delver.colors, ColorIdentity::from_color(Color::Blue));
    assert!(delver.oracle_text.contains("upkeep"));
    assert!(delver.oracle_text.contains("Flying"));
}

#[test]
fn parses_modal_dfc_spell_land() {
    let index = CardDbIndex::from_scryfall_json(RICH_SCRYFALL_FIXTURE).expect("ingest");
    let valakut = index.lookup("Valakut Awakening").expect("valakut");
    assert_eq!(valakut.layout, CardLayout::ModalDfc);
    assert_eq!(valakut.name, "Valakut Awakening // Valakut Stoneforge");
    assert_eq!(valakut.mana_value(), 3);
    assert!(valakut.is_land());
    assert!(!valakut.is_basic_land());
    assert_eq!(valakut.land_kind(), LandKind::NonBasicLand);
    assert_eq!(
        valakut.color_identity,
        ColorIdentity::from_color(Color::Red)
    );
}

#[test]
fn parses_split_card_and_combined_colors() {
    let index = CardDbIndex::from_scryfall_json(RICH_SCRYFALL_FIXTURE).expect("ingest");
    let card = index.get_exact("Fire // Ice").expect("fire//ice");
    assert_eq!(card.layout, CardLayout::Split);
    assert_eq!(card.mana_value(), 4);
    assert_eq!(card.faces.len(), 2);
    let ur = ColorIdentity::from_color(Color::Red).union(ColorIdentity::from_color(Color::Blue));
    assert_eq!(card.color_identity, ur);
    assert_eq!(card.colors, ur);
}

#[test]
fn parses_adventure_card_preserving_creature_front() {
    let index = CardDbIndex::from_scryfall_json(RICH_SCRYFALL_FIXTURE).expect("ingest");
    let card = index.lookup("Bonecrusher Giant").expect("bonecrusher");
    assert_eq!(card.layout, CardLayout::Adventure);
    assert_eq!(card.power.as_deref(), Some("4"));
    assert_eq!(card.toughness.as_deref(), Some("3"));
    assert_eq!(card.faces[1].name, "Stomp");
    assert_eq!(card.faces[1].mana_cost, "{1}{R}");
}

#[test]
fn parses_flip_card_front_is_not_legendary() {
    let index = CardDbIndex::from_scryfall_json(RICH_SCRYFALL_FIXTURE).expect("ingest");
    let card = index.lookup("Tok-Tok, Volcano Born").expect("tok-tok");
    assert_eq!(card.layout, CardLayout::Flip);
    assert_eq!(card.name, "Akki Lavarunner // Tok-Tok, Volcano Born");
    // Front face is non-legendary creature, so it cannot be a commander.
    assert!(!card.is_legendary());
    assert!(!card.can_be_commander());
    assert_eq!(card.commander_legality, CommanderLegality::NotEligible);
}

#[test]
fn parses_meld_card_as_legendary_commander() {
    let index = CardDbIndex::from_scryfall_json(RICH_SCRYFALL_FIXTURE).expect("ingest");
    let gisela = index.lookup("Gisela, the Broken Blade").expect("gisela");
    assert_eq!(gisela.layout, CardLayout::Meld);
    assert!(gisela.is_legendary());
    assert!(gisela.can_be_commander());
    assert_eq!(gisela.commander_legality, CommanderLegality::Single);
    assert_eq!(gisela.rarity, Rarity::Mythic);
}

#[test]
fn parses_planeswalker_loyalty_and_explicit_commander_text() {
    let index = CardDbIndex::from_scryfall_json(RICH_SCRYFALL_FIXTURE).expect("ingest");
    let jace = index.lookup("Jace, the Mind Sculptor").expect("jace");
    assert_eq!(jace.loyalty.as_deref(), Some("3"));
    assert!(jace.is_legendary());
    assert!(!jace.can_be_commander());
    assert!(jace.legalities.is_legal(FormatId::Oathbreaker));
    assert!(jace.legalities.is_legal(FormatId::Brawl));

    let freyalise = index
        .lookup("Freyalise, Llanowar's Fury")
        .expect("freyalise");
    assert_eq!(freyalise.loyalty.as_deref(), Some("3"));
    assert!(freyalise.can_be_commander());
    assert_eq!(freyalise.commander_legality, CommanderLegality::Single);
}

#[test]
fn parses_battle_card_defense_field() {
    let index = CardDbIndex::from_scryfall_json(RICH_SCRYFALL_FIXTURE).expect("ingest");
    let invasion = index.lookup("Invasion of Ikoria").expect("invasion");
    assert_eq!(invasion.layout, CardLayout::Battle);
    assert_eq!(invasion.defense.as_deref(), Some("6"));
    assert_eq!(invasion.faces[1].name, "Zilortha, Apex of Ikoria");
    assert!(invasion.legalities.is_legal(FormatId::Standard));
}

#[test]
fn detects_partner_background_and_choose_a_background() {
    let index = CardDbIndex::from_scryfall_json(RICH_SCRYFALL_FIXTURE).expect("ingest");

    let thrasios = index.lookup("Thrasios, Triton Hero").expect("thrasios");
    assert!(thrasios.is_partner());
    assert!(thrasios.can_be_commander());
    assert_eq!(thrasios.commander_legality, CommanderLegality::Partner);

    let bg = index
        .lookup("Agent of the Iron Throne")
        .expect("background");
    assert!(bg.is_background());
    assert!(bg.can_be_commander());
    assert_eq!(bg.commander_legality, CommanderLegality::MultiSlot);

    let wilson = index.lookup("Wilson, Refined Grizzly").expect("wilson");
    assert!(wilson.is_partner());
    assert!(wilson.can_be_commander());
    assert_eq!(wilson.commander_legality, CommanderLegality::Partner);
}

#[test]
fn detects_companion_and_format_bans() {
    let index = CardDbIndex::from_scryfall_json(RICH_SCRYFALL_FIXTURE).expect("ingest");
    let lurrus = index.lookup("Lurrus of the Dream-Den").expect("lurrus");
    assert!(lurrus.is_companion());
    assert!(lurrus.can_be_commander());
    assert!(lurrus.legalities.is_banned(FormatId::Modern));
    assert!(lurrus.legalities.is_banned(FormatId::Pioneer));
    assert!(lurrus.legalities.is_banned(FormatId::Legacy));
    assert!(lurrus.legalities.is_legal(FormatId::Vintage));
    assert!(lurrus.legalities.is_legal(FormatId::Commander));
}

#[test]
fn preserves_fractional_mana_value_and_reserved_flag() {
    let index = CardDbIndex::from_scryfall_json(RICH_SCRYFALL_FIXTURE).expect("ingest");
    let little = index.lookup("Little Girl").expect("little girl");
    assert_eq!(little.mana_value_x2, 1);
    assert_eq!(little.mana_value(), 0);
    assert!((little.mana_value_f32() - 0.5).abs() < f32::EPSILON);

    let lotus = index.lookup("Black Lotus").expect("black lotus");
    assert!(lotus.is_reserved());
    assert!(lotus.legalities.is_banned(FormatId::Commander));
    assert!(lotus.legalities.is_banned(FormatId::Legacy));
    assert!(lotus.legalities.is_banned(FormatId::Oathbreaker));
    assert!(lotus.legalities.is_restricted(FormatId::Vintage));
    assert!(lotus.legalities.is_playable(FormatId::Vintage));
    assert!(!lotus.legalities.is_playable(FormatId::Legacy));
}

#[test]
fn filters_non_playable_layouts_by_default_and_retains_when_requested() {
    let default_res = ingest_scryfall_json(RICH_SCRYFALL_FIXTURE).expect("default ingest");
    assert_eq!(default_res.stats.skipped_non_playable, 7);
    assert_eq!(default_res.stats.ingested_cards, 20);
    assert!(default_res.records.iter().all(|r| r.name != "Soldier"));
    assert!(
        default_res
            .records
            .iter()
            .all(|r| r.name != "Mountain // Mountain")
    );

    let inclusive = ingest_scryfall_json_with_options(
        RICH_SCRYFALL_FIXTURE,
        &IngestOptions {
            include_non_playable: true,
            dedupe_by_name: true,
        },
    )
    .expect("inclusive ingest");
    assert_eq!(inclusive.stats.skipped_non_playable, 0);
    assert_eq!(inclusive.stats.ingested_cards, 27);
    assert!(inclusive.records.iter().any(|r| r.name == "Soldier"));
}

#[test]
fn deduplicates_multiple_printings_keeping_richer_record() {
    let payload = r#"[
      {
        "object": "card",
        "id": "print-1",
        "name": "Sol Ring",
        "layout": "normal",
        "mana_cost": "{1}",
        "cmc": 1.0,
        "type_line": "Artifact",
        "rarity": "uncommon",
        "set": "lea"
      },
      {
        "object": "card",
        "oracle_id": "oracle-sol",
        "name": "Sol Ring",
        "layout": "normal",
        "mana_cost": "{1}",
        "cmc": 1.0,
        "type_line": "Artifact",
        "oracle_text": "{T}: Add {C}{C}.",
        "rarity": "uncommon",
        "set": "cmm",
        "edhrec_rank": 1,
        "legalities": { "commander": "legal", "vintage": "restricted" }
      }
    ]"#;
    let res = ingest_scryfall_json(payload).expect("dedupe");
    assert_eq!(res.stats.input_entries, 2);
    assert_eq!(res.stats.skipped_duplicates, 1);
    assert_eq!(res.stats.ingested_cards, 1);
    assert_eq!(res.records[0].id, "oracle-sol");
    assert_eq!(res.records[0].edhrec_rank, Some(1));
    assert_eq!(res.records[0].set_code, "CMM");

    let no_dedupe = ingest_scryfall_json_with_options(
        payload,
        &IngestOptions {
            include_non_playable: false,
            dedupe_by_name: false,
        },
    )
    .expect("no dedupe");
    assert_eq!(no_dedupe.stats.ingested_cards, 2);
}

#[test]
fn mtgjson_atomic_produces_identical_records_to_scryfall() {
    let scryfall = CardDbIndex::from_scryfall_json(RICH_SCRYFALL_FIXTURE).expect("scryfall");
    let mtgjson_res = ingest_mtgjson_atomic(MTGJSON_ATOMIC_FIXTURE).expect("mtgjson");
    assert_eq!(mtgjson_res.stats.skipped_non_playable, 1);
    assert_eq!(mtgjson_res.stats.ingested_cards, 3);
    let mtgjson = CardDbIndex::from_records(mtgjson_res.records);

    for name in [
        "Lightning Bolt",
        "Delver of Secrets // Insectile Aberration",
        "Fire // Ice",
    ] {
        let s = scryfall.get_exact(name).expect("scryfall card");
        let m = mtgjson.get_exact(name).expect("mtgjson card");
        assert_eq!(s.id, m.id, "id mismatch for {name}");
        assert_eq!(s.name, m.name);
        assert_eq!(s.layout, m.layout);
        assert_eq!(s.mana_cost, m.mana_cost);
        assert_eq!(s.mana_value_x2, m.mana_value_x2);
        assert_eq!(s.colors, m.colors);
        assert_eq!(s.color_identity, m.color_identity);
        assert_eq!(s.type_line, m.type_line);
        assert_eq!(s.oracle_text, m.oracle_text);
        assert_eq!(s.rarity, m.rarity);
        assert_eq!(s.set_code, m.set_code);
        assert_eq!(s.collector_number, m.collector_number);
        assert_eq!(s.edhrec_rank, m.edhrec_rank);
        assert_eq!(s.commander_legality, m.commander_legality);
        assert_eq!(s.traits, m.traits);
        assert_eq!(s.legalities, m.legalities);
        assert_eq!(s.faces, m.faces);
    }
}

#[test]
fn mtgjson_include_non_playable_retains_tokens() {
    let res = ingest_mtgjson_atomic_with_options(
        MTGJSON_ATOMIC_FIXTURE,
        &IngestOptions {
            include_non_playable: true,
            dedupe_by_name: true,
        },
    )
    .expect("mtgjson inclusive");
    assert_eq!(res.stats.ingested_cards, 4);
    assert!(res.records.iter().any(|r| r.name == "Soldier Token"));
}

#[test]
fn jsonl_round_trip_preserves_records_and_aliases() {
    let index = CardDbIndex::from_scryfall_json(RICH_SCRYFALL_FIXTURE).expect("scryfall");
    let jsonl = index.to_jsonl().expect("to_jsonl");
    assert_eq!(jsonl.lines().count(), index.len());

    let reloaded = CardDbIndex::from_jsonl(&format!("\n{jsonl}\n\n")).expect("from_jsonl");
    assert_eq!(reloaded.len(), index.len());
    assert_eq!(reloaded.records(), index.records());
    assert_eq!(
        reloaded
            .lookup("Delver of Secrets")
            .map(|r| r.name.as_str()),
        Some("Delver of Secrets // Insectile Aberration")
    );
    assert_eq!(
        reloaded.lookup("aether vial").map(|r| r.name.as_str()),
        Some("Æther Vial")
    );
}

#[test]
fn jsonl_parse_error_reports_line_number() {
    let bad = "{\"not_valid\": true}\n{corrupt";
    let err = CardDbIndex::from_jsonl(bad).expect_err("should fail");
    assert!(matches!(
        err,
        BulkIngestError::JsonlLine { line_number: 1, .. }
    ));

    let valid_first = CardDbIndex::from_scryfall_json(RICH_SCRYFALL_FIXTURE)
        .expect("scryfall")
        .to_jsonl()
        .expect("jsonl");
    let first_line = valid_first.lines().next().expect("line 1");
    let err2 = CardDbIndex::from_jsonl(&format!("{first_line}\n{{broken"))
        .expect_err("line 2 should fail");
    assert!(matches!(
        err2,
        BulkIngestError::JsonlLine { line_number: 2, .. }
    ));
}

#[test]
fn folded_lookup_handles_accents_ligatures_and_smart_quotes() {
    assert_eq!(fold_card_name("  Lim-Dûl’s   Vault "), "lim-dul's vault");
    assert_eq!(fold_card_name("Æther Vial"), "aether vial");
    assert_eq!(fold_card_name("Séance — Reborn"), "seance - reborn");

    let index = CardDbIndex::from_scryfall_json(RICH_SCRYFALL_FIXTURE).expect("scryfall");
    assert_eq!(
        index.lookup("lim-dul's vault").map(|r| r.id.as_str()),
        Some("id-lim-dul")
    );
    assert_eq!(
        index.lookup("AETHER VIAL").map(|r| r.id.as_str()),
        Some("id-aether-vial")
    );
    assert_eq!(
        index.lookup("seance").map(|r| r.id.as_str()),
        Some("id-seance")
    );
    assert_eq!(
        index.lookup("  lightning   bolt ").map(|r| r.id.as_str()),
        Some("id-bolt")
    );
}

#[test]
fn dfc_front_and_back_face_alias_lookup() {
    let index = CardDbIndex::from_scryfall_json(RICH_SCRYFALL_FIXTURE).expect("scryfall");
    assert_eq!(
        index.lookup("Delver of Secrets").map(|r| r.name.as_str()),
        Some("Delver of Secrets // Insectile Aberration")
    );
    assert_eq!(
        index
            .lookup("insectile aberration")
            .map(|r| r.name.as_str()),
        Some("Delver of Secrets // Insectile Aberration")
    );
    assert_eq!(
        index.lookup("Valakut Stoneforge").map(|r| r.name.as_str()),
        Some("Valakut Awakening // Valakut Stoneforge")
    );
}

#[test]
fn split_and_adventure_half_alias_lookup() {
    let index = CardDbIndex::from_scryfall_json(RICH_SCRYFALL_FIXTURE).expect("scryfall");
    assert_eq!(
        index.lookup("Fire").map(|r| r.name.as_str()),
        Some("Fire // Ice")
    );
    assert_eq!(
        index.lookup("ice").map(|r| r.name.as_str()),
        Some("Fire // Ice")
    );
    assert_eq!(
        index.lookup("Stomp").map(|r| r.name.as_str()),
        Some("Bonecrusher Giant // Stomp")
    );
}

#[test]
fn prefix_autocomplete_returns_unique_sorted_matches_and_respects_limit() {
    let index = CardDbIndex::from_scryfall_json(RICH_SCRYFALL_FIXTURE).expect("scryfall");
    let hits = index.search_prefix("li", 10);
    let names: Vec<&str> = hits.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(
        names,
        vec!["Lightning Bolt", "Lim-Dûl’s Vault", "Little Girl"]
    );

    let limited = index.search_prefix("li", 2);
    assert_eq!(limited.len(), 2);

    let alias_hit = index.search_prefix("insec", 5);
    assert_eq!(
        alias_hit
            .iter()
            .map(|r| r.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Delver of Secrets // Insectile Aberration"]
    );
    assert!(index.search_prefix("li", 0).is_empty());
    assert!(index.search_prefix("   ", 5).is_empty());
}

#[test]
fn color_identity_subset_and_exact_queries() {
    let index = CardDbIndex::from_scryfall_json(RICH_SCRYFALL_FIXTURE).expect("scryfall");
    let mono_red = ColorIdentity::from_color(Color::Red);
    let subset = index.query_by_color_identity(mono_red);
    let names: Vec<&str> = subset.iter().map(|r| r.name.as_str()).collect();
    assert!(names.contains(&"Lightning Bolt"));
    assert!(names.contains(&"Black Lotus"));
    assert!(names.contains(&"Valakut Awakening // Valakut Stoneforge"));
    assert!(!names.contains(&"Fire // Ice"));
    assert!(!names.contains(&"Delver of Secrets // Insectile Aberration"));

    let exact_red = index.query_by_exact_color_identity(mono_red);
    assert!(exact_red.iter().all(|r| r.color_identity == mono_red));
    assert!(!exact_red.iter().any(|r| r.name == "Black Lotus"));
}

#[test]
fn format_legality_and_commander_queries() {
    let index = CardDbIndex::from_scryfall_json(RICH_SCRYFALL_FIXTURE).expect("scryfall");
    let banned_cmd = index.banned_in(FormatId::Commander);
    assert!(banned_cmd.contains("Black Lotus"));
    assert!(!banned_cmd.contains("Lightning Bolt"));

    let restricted_vin = index.restricted_in(FormatId::Vintage);
    assert!(restricted_vin.contains("Black Lotus"));

    let modern_banned = index.query_by_format_legality(FormatId::Modern, LegalityStatus::Banned);
    assert_eq!(modern_banned.len(), 1);
    assert_eq!(modern_banned[0].name, "Lurrus of the Dream-Den");

    let simic =
        ColorIdentity::from_color(Color::Green).union(ColorIdentity::from_color(Color::Blue));
    let simic_cmds = index.query_commanders(Some(simic));
    let cmd_names: Vec<&str> = simic_cmds.iter().map(|r| r.name.as_str()).collect();
    // Sorted by EDHREC rank ascending: Thrasios (65), Freyalise (350), Wilson (510).
    assert_eq!(
        cmd_names,
        vec![
            "Thrasios, Triton Hero",
            "Freyalise, Llanowar's Fury",
            "Wilson, Refined Grizzly"
        ]
    );
    assert!(!cmd_names.contains(&"Gisela, the Broken Blade"));
}

#[test]
fn fuzzy_levenshtein_did_you_mean_recovers_typos() {
    assert_eq!(levenshtein_distance("kitten", "sitting"), 3);
    let index = CardDbIndex::from_scryfall_json(RICH_SCRYFALL_FIXTURE).expect("scryfall");
    let suggestions = index.did_you_mean("Lightening Blt", 3, 3);
    assert_eq!(suggestions[0].0.name, "Lightning Bolt");
    assert_eq!(suggestions[0].1, 2);

    let dfc_suggestions = index.did_you_mean("Delvr of Secrts", 3, 2);
    assert_eq!(
        dfc_suggestions[0].0.name,
        "Delver of Secrets // Insectile Aberration"
    );
    assert!(index.did_you_mean("Lightening Blt", 1, 3).is_empty());
    assert!(index.did_you_mean("bolt", 3, 0).is_empty());
}

#[test]
fn bridges_directly_to_format_ruleset_engine() {
    let index = CardDbIndex::from_scryfall_json(RICH_SCRYFALL_FIXTURE).expect("scryfall");
    let entries = index.to_ruleset_catalog_entries();
    assert_eq!(entries.len(), index.len());

    let snapshot = index.to_card_catalog_snapshot();
    let ruleset = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Commander));
    let mono_red = ColorIdentity::from_color(Color::Red);

    let bolt_ok = is_card_legal_in_ruleset("Lightning Bolt", mono_red, &ruleset, &snapshot);
    assert!(bolt_ok.is_legal);
    assert_eq!(bolt_ok.status, CardLegalityStatus::Legal);

    let delver_bad = is_card_legal_in_ruleset(
        "Delver of Secrets // Insectile Aberration",
        mono_red,
        &ruleset,
        &snapshot,
    );
    assert!(!delver_bad.is_legal);
    assert_eq!(
        delver_bad.status,
        CardLegalityStatus::ColorIdentityViolation
    );

    let lotus_banned = is_card_legal_in_ruleset("Black Lotus", mono_red, &ruleset, &snapshot);
    assert!(!lotus_banned.is_legal);
    assert_eq!(lotus_banned.status, CardLegalityStatus::Banned);

    let fire_ice = snapshot
        .find_by_name("Fire // Ice")
        .expect("fire // ice in snapshot");
    assert!(!matches_color_identity(fire_ice, mono_red, false));
    assert!(matches_color_identity(
        fire_ice,
        mono_red.union(ColorIdentity::from_color(Color::Blue)),
        false
    ));
}

#[test]
fn parses_mana_pips_including_hybrid_symbols() {
    let pips = parse_mana_pips("{1}{W/B}{W/B}{R}");
    assert_eq!(pips.get(&Color::White), Some(&2));
    assert_eq!(pips.get(&Color::Black), Some(&2));
    assert_eq!(pips.get(&Color::Red), Some(&1));
    assert_eq!(pips.get(&Color::Green), None);
}

#[test]
fn showcase_returns_expected_deterministic_summary() {
    let summary = showcase_scryfall_bulk_ingest();
    assert_eq!(summary.indexed_cards, 4);
    assert!(summary.jsonl_bytes > 0);
    assert!(summary.jsonl_round_trip_ok);
    assert_eq!(
        summary.delver_alias_resolved.as_deref(),
        Some("Delver of Secrets // Insectile Aberration")
    );
    assert_eq!(
        summary.fuzzy_bolt_suggestion.as_deref(),
        Some("Lightning Bolt")
    );
    assert_eq!(summary.commander_count, 1);
    assert_eq!(summary.commander_banned_count, 1);
    assert_eq!(summary.ruleset_catalog_entries, 4);
    assert!(summary.bolt_legal_in_mono_red_commander);

    let json = showcase_scryfall_bulk_ingest_json();
    assert!(json.contains("Lightning Bolt"));
}

#[test]
fn rejects_invalid_roots_and_missing_required_fields() {
    let bad_scryfall = ingest_scryfall_json(r#"{"object":"error"}"#).expect_err("not array");
    assert!(matches!(bad_scryfall, BulkIngestError::InvalidRoot { .. }));

    let missing_name =
        ingest_scryfall_json(r#"[{"layout":"normal","cmc":1}]"#).expect_err("missing name");
    assert!(matches!(
        missing_name,
        BulkIngestError::MissingField { field: "name", .. }
    ));

    let bad_mtgjson = ingest_mtgjson_atomic(r#"{"meta":{}}"#).expect_err("missing data");
    assert!(matches!(bad_mtgjson, BulkIngestError::InvalidRoot { .. }));

    let empty_faces =
        ingest_mtgjson_atomic(r#"{"data":{"Empty Card":[]}}"#).expect_err("empty faces");
    assert!(matches!(empty_faces, BulkIngestError::InvalidRecord { .. }));
}

#[test]
fn showcase_snapshot_is_deterministic_and_ascii_only() {
    let first = showcase_scryfall_bulk_ingest_json();
    let second = showcase_scryfall_bulk_ingest_json();
    assert_eq!(first, second);
    assert!(first.is_ascii(), "showcase JSON must be ASCII-only");

    let expected = r#"{
  "indexed_cards": 4,
  "jsonl_bytes": 1732,
  "jsonl_round_trip_ok": true,
  "delver_alias_resolved": "Delver of Secrets // Insectile Aberration",
  "fuzzy_bolt_suggestion": "Lightning Bolt",
  "commander_count": 1,
  "commander_banned_count": 1,
  "ruleset_catalog_entries": 4,
  "bolt_legal_in_mono_red_commander": true
}"#;
    let parsed_actual: serde_json::Value = serde_json::from_str(&first).expect("valid json");
    let parsed_expected: serde_json::Value = serde_json::from_str(expected).expect("valid json");
    assert_eq!(
        parsed_actual["indexed_cards"],
        parsed_expected["indexed_cards"]
    );
    assert_eq!(
        parsed_actual["delver_alias_resolved"],
        parsed_expected["delver_alias_resolved"]
    );
    assert_eq!(
        parsed_actual["fuzzy_bolt_suggestion"],
        parsed_expected["fuzzy_bolt_suggestion"]
    );
    assert_eq!(
        parsed_actual["commander_count"],
        parsed_expected["commander_count"]
    );
    assert_eq!(
        parsed_actual["commander_banned_count"],
        parsed_expected["commander_banned_count"]
    );
    assert_eq!(
        parsed_actual["ruleset_catalog_entries"],
        parsed_expected["ruleset_catalog_entries"]
    );
    assert_eq!(
        parsed_actual["bolt_legal_in_mono_red_commander"],
        parsed_expected["bolt_legal_in_mono_red_commander"]
    );
}

#[test]
fn ascii_display_helpers_transliterate_and_preserve_canonical_records() {
    let index = CardDbIndex::from_scryfall_json(RICH_SCRYFALL_FIXTURE).expect("scryfall");
    for rec in index.records() {
        assert!(
            rec.display_name().is_ascii(),
            "non-ASCII display_name: {}",
            rec.display_name()
        );
        assert!(
            rec.display_type_line().is_ascii(),
            "non-ASCII display_type_line: {}",
            rec.display_type_line()
        );
        assert!(
            rec.display_oracle_text().is_ascii(),
            "non-ASCII display_oracle_text: {}",
            rec.display_oracle_text()
        );
        for face in &rec.faces {
            assert!(face.display_name().is_ascii());
            assert!(face.display_type_line().is_ascii());
            assert!(face.display_oracle_text().is_ascii());
        }
    }

    let lim_dul = index.lookup("lim-dul's vault").expect("lim-dul");
    assert_eq!(lim_dul.name, "Lim-D\u{00FB}l\u{2019}s Vault");
    assert_eq!(lim_dul.display_name(), "Lim-Dul's Vault");

    let aether = index.lookup("aether vial").expect("aether vial");
    assert_eq!(aether.name, "\u{00C6}ther Vial");
    assert_eq!(aether.display_name(), "Aether Vial");

    let seance = index.lookup("seance").expect("seance");
    assert_eq!(seance.name, "S\u{00E9}ance");
    assert_eq!(seance.display_name(), "Seance");

    let lurrus = index
        .lookup("Lurrus of the Dream-Den")
        .expect("lurrus companion");
    assert!(lurrus.is_companion());
    assert!(lurrus.display_oracle_text().starts_with("Companion - "));

    assert_eq!(
        ascii_display_text("\u{2605} Card \u{2014} 2\u{00D7} Draw \u{2192} Win"),
        "* Card - 2x Draw -> Win"
    );

    let err = BulkIngestError::InvalidRecord {
        name: "Lim-D\u{00FB}l\u{2019}s Vault".to_owned(),
        reason: "bad dash \u{2014} retry".to_owned(),
    };
    let msg = err.display_message();
    assert!(msg.is_ascii());
    assert_eq!(
        msg,
        "invalid card record `Lim-Dul's Vault`: bad dash - retry"
    );
}
