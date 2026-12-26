//! Bundled offline JSON fixtures covering Moxfield v2/v3, Archidekt, EDHREC, and Commander Spellbook.

/// Offline Moxfield v2 single-commander JSON fixture (`Kinnan, Bonder Prodigy`, UG, 100 cards).
pub const MOXFIELD_V2_FIXTURE: &str = r#"{
  "id": "mox-v2-kinnan-001",
  "name": "Kinnan Bonder Combo (Offline Fixture)",
  "format": "commander",
  "bracket": 4,
  "tags": ["simic", "combo", "ramp"],
  "boards": {
    "commanders": {
      "cards": {
        "Kinnan, Bonder Prodigy": {
          "quantity": 1,
          "card": {
            "name": "Kinnan, Bonder Prodigy",
            "color_identity": ["U", "G"],
            "set": "IKO",
            "cn": "192",
            "scryfall_id": "63cda4a0-0dff-4edb-ae67-a2b7e2971350",
            "type_line": "Legendary Creature — Human Druid"
          }
        }
      }
    },
    "mainboard": {
      "cards": {
        "Basalt Monolith": { "quantity": 1, "card": { "name": "Basalt Monolith", "color_identity": [], "set": "2XM", "cn": "232", "type_line": "Artifact" } },
        "Freed from the Real": { "quantity": 1, "card": { "name": "Freed from the Real", "color_identity": ["U"], "set": "A25", "cn": "58", "type_line": "Enchantment — Aura" } },
        "Birds of Paradise": { "quantity": 1, "card": { "name": "Birds of Paradise", "color_identity": ["G"], "set": "RVR", "cn": "133", "type_line": "Creature — Bird" } },
        "Command Tower": { "quantity": 1, "card": { "name": "Command Tower", "color_identity": [], "set": "CMM", "cn": "400", "type_line": "Land" } },
        "Sol Ring": { "quantity": 1, "card": { "name": "Sol Ring", "color_identity": [], "set": "CMM", "cn": "410", "type_line": "Artifact" } },
        "Arcane Signet": { "quantity": 1, "card": { "name": "Arcane Signet", "color_identity": [], "set": "CMM", "cn": "365", "type_line": "Artifact" } },
        "Counterspell": { "quantity": 1, "card": { "name": "Counterspell", "color_identity": ["U"], "set": "CMM", "cn": "81", "type_line": "Instant" } },
        "Beast Within": { "quantity": 1, "card": { "name": "Beast Within", "color_identity": ["G"], "set": "CMM", "cn": "276", "type_line": "Instant" } },
        "Cultivate": { "quantity": 1, "card": { "name": "Cultivate", "color_identity": ["G"], "set": "CMM", "cn": "282", "type_line": "Sorcery" } },
        "Rhystic Study": { "quantity": 1, "card": { "name": "Rhystic Study", "color_identity": ["U"], "set": "WOT", "cn": "25", "type_line": "Enchantment" } },
        "Llanowar Elves": { "quantity": 1, "card": { "name": "Llanowar Elves", "color_identity": ["G"], "set": "FDN", "cn": "227", "type_line": "Creature — Elf Druid" } },
        "Fellwar Stone": { "quantity": 1, "card": { "name": "Fellwar Stone", "color_identity": [], "set": "CMM", "cn": "382", "type_line": "Artifact" } },
        "Talisman of Curiosity": { "quantity": 1, "card": { "name": "Talisman of Curiosity", "color_identity": ["U", "G"], "set": "MH1", "cn": "232", "type_line": "Artifact" } },
        "Simic Signet": { "quantity": 1, "card": { "name": "Simic Signet", "color_identity": ["U", "G"], "set": "MKC", "cn": "238", "type_line": "Artifact" } },
        "Mystical Tutor": { "quantity": 1, "card": { "name": "Mystical Tutor", "color_identity": ["U"], "set": "DMR", "cn": "60", "type_line": "Instant" } },
        "Worldly Tutor": { "quantity": 1, "card": { "name": "Worldly Tutor", "color_identity": ["G"], "set": "DMR", "cn": "185", "type_line": "Instant" } },
        "Sylvan Library": { "quantity": 1, "card": { "name": "Sylvan Library", "color_identity": ["G"], "set": "DMR", "cn": "179", "type_line": "Enchantment" } },
        "Elvish Mystic": { "quantity": 1, "card": { "name": "Elvish Mystic", "color_identity": ["G"], "set": "CMM", "cn": "284", "type_line": "Creature — Elf Druid" } },
        "Fyndhorn Elves": { "quantity": 1, "card": { "name": "Fyndhorn Elves", "color_identity": ["G"], "set": "CMR", "cn": "228", "type_line": "Creature — Elf Druid" } },
        "Crop Rotation": { "quantity": 1, "card": { "name": "Crop Rotation", "color_identity": ["G"], "set": "DMR", "cn": "154", "type_line": "Instant" } },
        "Swan Song": { "quantity": 1, "card": { "name": "Swan Song", "color_identity": ["U"], "set": "CMM", "cn": "124", "type_line": "Instant" } },
        "Cyclonic Rift": { "quantity": 1, "card": { "name": "Cyclonic Rift", "color_identity": ["U"], "set": "RVR", "cn": "40", "type_line": "Instant" } },
        "Seedborn Muse": { "quantity": 1, "card": { "name": "Seedborn Muse", "color_identity": ["G"], "set": "MKC", "cn": "183", "type_line": "Creature — Spirit" } },
        "Island": { "quantity": 38, "card": { "name": "Island", "color_identity": ["U"], "set": "FDN", "cn": "274", "type_line": "Basic Land — Island" } },
        "Forest": { "quantity": 38, "card": { "name": "Forest", "color_identity": ["G"], "set": "FDN", "cn": "280", "type_line": "Basic Land — Forest" } }
      }
    }
  }
}"#;

/// Offline Moxfield v3 partner-commanders JSON fixture (`Tymna` + `Thrasios`, WUBG, 100 cards).
pub const MOXFIELD_V3_PARTNER_FIXTURE: &str = r#"{
  "data": {
    "publicId": "mox-v3-tymna-thrasios",
    "name": "Tymna Thrasios Partner Control (Offline Fixture)",
    "format": "cedh",
    "bracketLevel": 5,
    "tags": ["partner", "cedh", "wubg"],
    "commanders": {
      "Tymna the Weaver": {
        "quantity": 1,
        "card": {
          "name": "Tymna the Weaver",
          "colorIdentity": ["W", "B"],
          "set": "C16",
          "collector_number": "48",
          "type_line": "Legendary Creature — Human Cleric"
        }
      },
      "Thrasios, Triton Hero": {
        "quantity": 1,
        "card": {
          "name": "Thrasios, Triton Hero",
          "colorIdentity": ["U", "G"],
          "set": "C16",
          "collector_number": "46",
          "type_line": "Legendary Creature — Merfolk Wizard"
        }
      }
    },
    "mainboard": {
      "Thassa's Oracle": { "quantity": 1, "card": { "name": "Thassa's Oracle", "colorIdentity": ["U"], "type_line": "Creature — Merfolk Wizard" } },
      "Demonic Consultation": { "quantity": 1, "card": { "name": "Demonic Consultation", "colorIdentity": ["B"], "type_line": "Instant" } },
      "Sol Ring": { "quantity": 1, "card": { "name": "Sol Ring", "colorIdentity": [], "type_line": "Artifact" } },
      "Arcane Signet": { "quantity": 1, "card": { "name": "Arcane Signet", "colorIdentity": [], "type_line": "Artifact" } },
      "Command Tower": { "quantity": 1, "card": { "name": "Command Tower", "colorIdentity": [], "type_line": "Land" } },
      "Swords to Plowshares": { "quantity": 1, "card": { "name": "Swords to Plowshares", "colorIdentity": ["W"], "type_line": "Instant" } },
      "Counterspell": { "quantity": 1, "card": { "name": "Counterspell", "colorIdentity": ["U"], "type_line": "Instant" } },
      "Rhystic Study": { "quantity": 1, "card": { "name": "Rhystic Study", "colorIdentity": ["U"], "type_line": "Enchantment" } },
      "Beast Within": { "quantity": 1, "card": { "name": "Beast Within", "colorIdentity": ["G"], "type_line": "Instant" } },
      "Llanowar Elves": { "quantity": 1, "card": { "name": "Llanowar Elves", "colorIdentity": ["G"], "type_line": "Creature — Elf Druid" } },
      "Demonic Tutor": { "quantity": 1, "card": { "name": "Demonic Tutor", "colorIdentity": ["B"], "type_line": "Sorcery" } },
      "Vampiric Tutor": { "quantity": 1, "card": { "name": "Vampiric Tutor", "colorIdentity": ["B"], "type_line": "Instant" } },
      "Enlightened Tutor": { "quantity": 1, "card": { "name": "Enlightened Tutor", "colorIdentity": ["W"], "type_line": "Instant" } },
      "Mystical Tutor": { "quantity": 1, "card": { "name": "Mystical Tutor", "colorIdentity": ["U"], "type_line": "Instant" } },
      "Swan Song": { "quantity": 1, "card": { "name": "Swan Song", "colorIdentity": ["U"], "type_line": "Instant" } },
      "Cyclonic Rift": { "quantity": 1, "card": { "name": "Cyclonic Rift", "colorIdentity": ["U"], "type_line": "Instant" } },
      "Assassin's Trophy": { "quantity": 1, "card": { "name": "Assassin's Trophy", "colorIdentity": ["B", "G"], "type_line": "Instant" } },
      "Noble Hierarch": { "quantity": 1, "card": { "name": "Noble Hierarch", "colorIdentity": ["W", "U", "G"], "type_line": "Creature — Human Druid" } },
      "Plains": { "quantity": 20, "card": { "name": "Plains", "colorIdentity": ["W"], "type_line": "Basic Land — Plains" } },
      "Island": { "quantity": 20, "card": { "name": "Island", "colorIdentity": ["U"], "type_line": "Basic Land — Island" } },
      "Swamp": { "quantity": 20, "card": { "name": "Swamp", "colorIdentity": ["B"], "type_line": "Basic Land — Swamp" } },
      "Forest": { "quantity": 20, "card": { "name": "Forest", "colorIdentity": ["G"], "type_line": "Basic Land — Forest" } }
    }
  }
}"#;

/// Offline Archidekt `/api/decks/<id>/` JSON fixture (`Teysa Karlov`, WB, 100 cards + ignored boards).
pub const ARCHIDEKT_DECK_FIXTURE: &str = r#"{
  "id": 9042107,
  "name": "Teysa Aristocrats (Offline Fixture)",
  "deckFormat": 3,
  "bracket": 3,
  "deckTags": ["orzhov", "aristocrats"],
  "categories": [
    { "name": "Commander", "includedInDeck": true },
    { "name": "Combo", "includedInDeck": true },
    { "name": "Maybeboard", "includedInDeck": false },
    { "name": "Sideboard", "includedInDeck": false }
  ],
  "cards": [
    { "quantity": 1, "categories": ["Commander"], "card": { "uid": "teysa-uid", "collectorNumber": "134", "edition": { "editioncode": "RNA" }, "oracleCard": { "name": "Teysa Karlov", "colorIdentity": ["W", "B"], "types": ["Creature"] } } },
    { "quantity": 1, "categories": ["Combo"], "card": { "uid": "rev-uid", "oracleCard": { "name": "Reveillark", "colorIdentity": ["W"], "types": ["Creature"] } } },
    { "quantity": 1, "categories": ["Combo"], "card": { "uid": "karmic-uid", "oracleCard": { "name": "Karmic Guide", "colorIdentity": ["W"], "types": ["Creature"] } } },
    { "quantity": 1, "categories": ["Combo"], "card": { "uid": "seer-uid", "oracleCard": { "name": "Viscera Seer", "colorIdentity": ["B"], "types": ["Creature"] } } },
    { "quantity": 1, "categories": ["Ramp"], "card": { "oracleCard": { "name": "Sol Ring", "colorIdentity": [], "types": ["Artifact"] } } },
    { "quantity": 1, "categories": ["Ramp"], "card": { "oracleCard": { "name": "Arcane Signet", "colorIdentity": [], "types": ["Artifact"] } } },
    { "quantity": 1, "categories": ["Land"], "card": { "oracleCard": { "name": "Command Tower", "colorIdentity": [], "types": ["Land"] } } },
    { "quantity": 1, "categories": ["Removal"], "card": { "oracleCard": { "name": "Swords to Plowshares", "colorIdentity": ["W"], "types": ["Instant"] } } },
    { "quantity": 1, "categories": ["Boardwipe"], "card": { "oracleCard": { "name": "Wrath of God", "colorIdentity": ["W"], "types": ["Sorcery"] } } },
    { "quantity": 1, "categories": ["SacOutlet"], "card": { "oracleCard": { "name": "Ashnod's Altar", "colorIdentity": [], "types": ["Artifact"] } } },
    { "quantity": 1, "categories": ["SacOutlet"], "card": { "oracleCard": { "name": "Phyrexian Altar", "colorIdentity": [], "types": ["Artifact"] } } },
    { "quantity": 1, "categories": ["Draw"], "card": { "oracleCard": { "name": "Skullclamp", "colorIdentity": [], "types": ["Artifact"] } } },
    { "quantity": 1, "categories": ["Drain"], "card": { "oracleCard": { "name": "Blood Artist", "colorIdentity": ["B"], "types": ["Creature"] } } },
    { "quantity": 1, "categories": ["Drain"], "card": { "oracleCard": { "name": "Zulaport Cutthroat", "colorIdentity": ["B"], "types": ["Creature"] } } },
    { "quantity": 1, "categories": ["Drain"], "card": { "oracleCard": { "name": "Cruel Celebrant", "colorIdentity": ["W", "B"], "types": ["Creature"] } } },
    { "quantity": 1, "categories": ["Ramp"], "card": { "oracleCard": { "name": "Pitiless Plunderer", "colorIdentity": ["B"], "types": ["Creature"] } } },
    { "quantity": 1, "categories": ["Control"], "card": { "oracleCard": { "name": "Dictate of Erebos", "colorIdentity": ["B"], "types": ["Enchantment"] } } },
    { "quantity": 1, "categories": ["Draw"], "card": { "oracleCard": { "name": "Village Rites", "colorIdentity": ["B"], "types": ["Instant"] } } },
    { "quantity": 1, "categories": ["Removal"], "card": { "oracleCard": { "name": "Anguished Unmaking", "colorIdentity": ["W", "B"], "types": ["Instant"] } } },
    { "quantity": 1, "categories": ["Removal"], "card": { "oracleCard": { "name": "Path to Exile", "colorIdentity": ["W"], "types": ["Instant"] } } },
    { "quantity": 40, "categories": ["Land"], "card": { "oracleCard": { "name": "Plains", "colorIdentity": ["W"], "types": ["Land"] } } },
    { "quantity": 40, "categories": ["Land"], "card": { "oracleCard": { "name": "Swamp", "colorIdentity": ["B"], "types": ["Land"] } } },
    { "quantity": 1, "categories": ["Maybeboard"], "card": { "oracleCard": { "name": "Lightning Bolt", "colorIdentity": ["R"], "types": ["Instant"] } } },
    { "quantity": 1, "categories": ["Sideboard"], "card": { "oracleCard": { "name": "Counterspell", "colorIdentity": ["U"], "types": ["Instant"] } } }
  ]
}"#;

/// Offline EDHREC `json.edhrec.com` average-deck JSON fixture (`Talrand, Sky Summoner`, U, 100 cards).
pub const EDHREC_AVG_DECK_FIXTURE: &str = r#"{
  "header": "Talrand, Sky Summoner Average Deck",
  "bracket": "bracket_2",
  "tags": ["mono_blue", "spellslinger"],
  "container": {
    "json_dict": {
      "card": {
        "name": "Talrand, Sky Summoner",
        "sanitized": "talrand-sky-summoner",
        "color_identity": ["U"],
        "primary_type": "Creature"
      },
      "cardlists": [
        {
          "header": "Combo & Ramp",
          "cardviews": [
            { "name": "Isochron Scepter", "quantity": 1, "color_identity": [], "primary_type": "Artifact" },
            { "name": "Dramatic Reversal", "quantity": 1, "color_identity": ["U"], "primary_type": "Instant" },
            { "name": "Sol Ring", "quantity": 1, "color_identity": [], "primary_type": "Artifact" },
            { "name": "Arcane Signet", "quantity": 1, "color_identity": [], "primary_type": "Artifact" },
            { "name": "Counterspell", "quantity": 1, "color_identity": ["U"], "primary_type": "Instant" },
            { "name": "Rhystic Study", "quantity": 1, "color_identity": ["U"], "primary_type": "Enchantment" }
          ]
        },
        {
          "header": "Instants & Sorceries",
          "cardviews": [
            { "name": "Ponder", "quantity": 1, "color_identity": ["U"], "primary_type": "Sorcery" },
            { "name": "Preordain", "quantity": 1, "color_identity": ["U"], "primary_type": "Sorcery" },
            { "name": "Brainstorm", "quantity": 1, "color_identity": ["U"], "primary_type": "Instant" },
            { "name": "Opt", "quantity": 1, "color_identity": ["U"], "primary_type": "Instant" },
            { "name": "Consider", "quantity": 1, "color_identity": ["U"], "primary_type": "Instant" },
            { "name": "Swan Song", "quantity": 1, "color_identity": ["U"], "primary_type": "Instant" },
            { "name": "Negate", "quantity": 1, "color_identity": ["U"], "primary_type": "Instant" },
            { "name": "Arcane Denial", "quantity": 1, "color_identity": ["U"], "primary_type": "Instant" },
            { "name": "Pongify", "quantity": 1, "color_identity": ["U"], "primary_type": "Instant" },
            { "name": "Rapid Hybridization", "quantity": 1, "color_identity": ["U"], "primary_type": "Instant" },
            { "name": "Mystical Tutor", "quantity": 1, "color_identity": ["U"], "primary_type": "Instant" },
            { "name": "High Tide", "quantity": 1, "color_identity": ["U"], "primary_type": "Instant" },
            { "name": "Cyclonic Rift", "quantity": 1, "color_identity": ["U"], "primary_type": "Instant" }
          ]
        },
        {
          "header": "Lands",
          "cardviews": [
            { "name": "Island", "quantity": 40, "color_identity": ["U"], "primary_type": "Land" },
            { "name": "Snow-Covered Island", "quantity": 40, "color_identity": ["U"], "primary_type": "Land" }
          ]
        }
      ]
    }
  }
}"#;

/// Offline Commander Spellbook combo-variant JSON fixture linking all 4 decks plus 1 unmatched combo.
pub const SPELLBOOK_COMBOS_FIXTURE: &str = r#"{
  "count": 5,
  "results": [
    {
      "id": "1001",
      "identity": "UG",
      "uses": [
        { "card": { "name": "Kinnan, Bonder Prodigy" }, "quantity": 1, "zoneLocations": ["B"] },
        { "card": { "name": "Basalt Monolith" }, "quantity": 1, "zoneLocations": ["B"] }
      ],
      "easyPrerequisites": "All permanents on the battlefield.",
      "produces": [
        { "feature": { "name": "Infinite colorless mana" } }
      ],
      "bracketTag": "S",
      "manaNeeded": "{3}",
      "popularity": 24800
    },
    {
      "id": "1002",
      "identity": "UB",
      "uses": [
        { "card": { "name": "Thassa's Oracle" }, "quantity": 1, "zoneLocations": ["H"] },
        { "card": { "name": "Demonic Consultation" }, "quantity": 1, "zoneLocations": ["H"] }
      ],
      "notablePrerequisites": "At most one card with the named card name in library.",
      "produces": [
        { "feature": { "name": "Win the game" } }
      ],
      "bracketTag": "P",
      "manaNeeded": "{U}{U}{B}",
      "popularity": 51200
    },
    {
      "id": "1003",
      "identity": "WB",
      "uses": [
        { "card": { "name": "Reveillark" }, "quantity": 1, "zoneLocations": ["B"] },
        { "card": { "name": "Karmic Guide" }, "quantity": 1, "zoneLocations": ["B"] },
        { "card": { "name": "Viscera Seer" }, "quantity": 1, "zoneLocations": ["B"] }
      ],
      "prerequisites": ["Reveillark and Karmic Guide loop via graveyard."],
      "produces": [
        { "feature": { "name": "Infinite death triggers" } },
        { "feature": { "name": "Infinite sacrifice" } }
      ],
      "bracketTag": "S",
      "manaNeeded": "{0}",
      "popularity": 18400
    },
    {
      "id": "1004",
      "identity": "U",
      "uses": [
        { "card": { "name": "Isochron Scepter" }, "quantity": 1, "zoneLocations": ["B"] },
        { "card": { "name": "Dramatic Reversal" }, "quantity": 1, "zoneLocations": ["E"] },
        { "card": { "name": "Sol Ring" }, "quantity": 1, "zoneLocations": ["B"] }
      ],
      "easyPrerequisites": "Dramatic Reversal imprinted on Isochron Scepter; nonland permanents produce at least 3 mana.",
      "produces": [
        { "feature": { "name": "Infinite storm count" } },
        { "feature": { "name": "Infinite untap" } }
      ],
      "bracketTag": "S",
      "manaNeeded": "{2}",
      "popularity": 32900
    },
    {
      "id": "1005",
      "identity": "R",
      "uses": [
        { "card": { "name": "Dualcaster Mage" }, "quantity": 1, "zoneLocations": ["H"] },
        { "card": { "name": "Twinflame" }, "quantity": 1, "zoneLocations": ["H"] }
      ],
      "easyPrerequisites": "You control a creature.",
      "produces": [
        { "feature": { "name": "Infinite hasty token copies" } }
      ],
      "bracketTag": "S",
      "manaNeeded": "{2}{R}{R}{R}",
      "popularity": 21500
    }
  ]
}"#;
