//! Comprehensive multi-format real-world Commander decklist import & live match QA gauntlet.
//!
//! Exercises 13 authentic 100-card Commander decklists spanning every supported internet format:
//! Moxfield (`.txt` and JSON), Archidekt (`.txt`, CSV, JSON), MTG Arena (`.txt`),
//! MTGO (`.dek` XML and plain `.txt`), EDHREC copy-paste, TappedOut / Apprentice (`.dec`),
//! Cockatrice (`.cod` XML), ManaBox / Deckbox CSV, and Scryfall deck JSON.

use ef_commander_deck_compiler::{
    CardCatalogResolver, CompilerError, CompilerOptions, DecklistFormat, PartnerCompatibility,
    compile_commander_deck, compile_from_imported_decklist, import_and_compile_decklist,
    imported_to_compiler_input, load_payload_into_session,
};
use ef_commander_live_session::{
    ClientCommand, CommanderLiveSession, DeckId, SeatConfig, SeatRole, SessionConfig, SessionPhase,
};
use ef_decklist_import::{DeckSection, export_decklist, import_decklist};
use ef_format_ruleset_engine::{CardIssue, LobbyRulesetOverride};
use ef_mtg_rules::{CardKind, Color, ColorIdentity, PlayerId, validate_commander_deck};

// ---------------------------------------------------------------------------
// 1. Moxfield .txt — Atraxa, Praetors' Voice (WUBG, 100 cards, tags, *F*/*E*, maybeboard)
// ---------------------------------------------------------------------------
const MOXFIELD_TXT_ATRAXA: &str = r#"Name: Atraxa Proliferate Midrange

COMMANDER:
1 Atraxa, Praetors' Voice (CMM) 723 *E* #Commander

DECK:
1 Sol Ring (CMM) 933 #Ramp
1 Arcane Signet (CMM) 924 *F* #Ramp
1 Command Tower (CMM) 990 #Land
1 Exotic Orchard (CMM) 998 #Land
1 Rhystic Study (WOT) 25 *F* #Draw
1 Mystic Remora (DMR) 59 #Draw
1 Sylvan Library (DMR) 179 #Draw
1 Smothering Tithe (CMM) 57 #Ramp
1 Esper Sentinel (MH2) 12 #Draw
1 Swords to Plowshares (CMM) 63 #Removal
1 Path to Exile (CMM) 49 #Removal
1 Counterspell (CMM) 81 #Interaction
1 Cyclonic Rift (CMM) 84 #Removal
1 Fierce Guardianship (CMM) 94 #Interaction
1 Swan Song (CMM) 124 #Interaction
1 Dovin's Veto (WAR) 193 #Interaction
1 Assassin's Trophy (GRN) 152 #Removal
1 Anguished Unmaking (SOI) 242 #Removal
1 Beast Within (CMM) 274 #Removal
1 Demonic Tutor (CMM) 150 #Tutor
1 Vampiric Tutor (DMR) 108 #Tutor
1 Wrath of God (CMM) 70 #Wipe
1 Farewell (NEO) 13 #Wipe
1 Toxic Deluge (CMM) 191 #Wipe
1 Cultivate (CMM) 280 #Ramp
1 Kodama's Reach (CMM) 300 #Ramp
1 Nature's Lore (CMM) 308 #Ramp
1 Three Visits (CMM) 326 #Ramp
1 Farseek (CMM) 289 #Ramp
1 Rampant Growth (CMM) 316 #Ramp
1 Lightning Greaves (CMM) 963 #Protection
1 Swiftfoot Boots (CMM) 972 #Protection
1 Teferi's Protection (2X2) 32 #Protection
1 Heroic Intervention (CMM) 295 #Protection
1 Brainstorm (CMM) 77 #Cantrip
1 Ponder (NCC) 229 #Cantrip
1 Birds of Paradise (RVR) 133 #Ramp
1 Llanowar Elves (FDN) 227 #Ramp
1 Eternal Witness (CMM) 287 #Recursion
1 Baleful Strix (CMM) 338 #Draw
1 Hallowed Fountain (RVR) 280 #Land
1 Watery Grave (RVR) 291 #Land
1 Temple Garden (RVR) 290 #Land
1 Godless Shrine (RVR) 282 #Land
1 Overgrown Tomb (RVR) 283 #Land
1 Breeding Pool (RVR) 275 #Land
1 Flooded Strand (MH3) 220 #Land
1 Polluted Delta (MH3) 224 #Land
1 Windswept Heath (MH3) 235 #Land
1 Marsh Flats (MH2) 248 #Land
1 Verdant Catacombs (MH2) 260 #Land
1 Misty Rainforest (MH2) 250 #Land
1 Spara's Headquarters (SNC) 257 #Land
1 Raffine's Tower (SNC) 254 #Land
1 Indatha Triome (IKO) 248 #Land
1 Zagoth Triome (IKO) 259 #Land
11 Plains (FDN) 272 #Land
11 Island (FDN) 274 #Land
11 Swamp (FDN) 276 #Land
10 Forest (FDN) 280 #Land

MAYBEBOARD:
1 Mana Crypt (LCI) 17 #Banned
1 Consecrated Sphinx (2X2) 43 #Upgrade
"#;

// ---------------------------------------------------------------------------
// 2. Moxfield JSON — Tymna + Thrasios Partner Pair (WUBG, 100 cards)
// ---------------------------------------------------------------------------
const MOXFIELD_JSON_PARTNERS: &str = r#"{
  "name": "Tymna Thrasios Partner Value",
  "boards": {
    "commanders": {
      "cards": {
        "Tymna the Weaver": {
          "quantity": 1,
          "finish": "etched",
          "isFoil": false,
          "isEtched": true,
          "tags": ["Commander", "Card Advantage"],
          "card": { "name": "Tymna the Weaver", "set": "cmr", "cn": "548" }
        },
        "Thrasios, Triton Hero": {
          "quantity": 1,
          "finish": "foil",
          "isFoil": true,
          "isEtched": false,
          "tags": ["Commander", "Infinite Outlet"],
          "card": { "name": "Thrasios, Triton Hero", "set": "cmr", "cn": "546" }
        }
      }
    },
    "companions": { "cards": {} },
    "mainboard": {
      "cards": {
        "Sol Ring": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Sol Ring", "set": "cmm", "cn": "933" } },
        "Arcane Signet": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Arcane Signet", "set": "cmm", "cn": "924" } },
        "Command Tower": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Command Tower", "set": "cmm", "cn": "990" } },
        "Exotic Orchard": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Exotic Orchard", "set": "cmm", "cn": "998" } },
        "City of Brass": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "City of Brass", "set": "2x2", "cn": "321" } },
        "Mana Confluence": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Mana Confluence", "set": "cmr", "cn": "721" } },
        "Rhystic Study": { "quantity": 1, "finish": "foil", "isFoil": true, "isEtched": false, "card": { "name": "Rhystic Study", "set": "wot", "cn": "25" } },
        "Mystic Remora": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Mystic Remora", "set": "dmr", "cn": "59" } },
        "Smothering Tithe": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Smothering Tithe", "set": "cmm", "cn": "57" } },
        "Esper Sentinel": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Esper Sentinel", "set": "mh2", "cn": "12" } },
        "Swords to Plowshares": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Swords to Plowshares", "set": "cmm", "cn": "63" } },
        "Counterspell": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Counterspell", "set": "cmm", "cn": "81" } },
        "Force of Will": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Force of Will", "set": "dmr", "cn": "50" } },
        "Force of Negation": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Force of Negation", "set": "2x2", "cn": "50" } },
        "Mana Drain": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Mana Drain", "set": "otp", "cn": "11" } },
        "Swan Song": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Swan Song", "set": "cmm", "cn": "124" } },
        "Demonic Tutor": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Demonic Tutor", "set": "cmm", "cn": "150" } },
        "Vampiric Tutor": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Vampiric Tutor", "set": "dmr", "cn": "108" } },
        "Cyclonic Rift": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Cyclonic Rift", "set": "cmm", "cn": "84" } },
        "Deadly Rollick": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Deadly Rollick", "set": "cmm", "cn": "147" } },
        "Assassin's Trophy": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Assassin's Trophy", "set": "mkm", "cn": "187" } },
        "Seedborn Muse": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Seedborn Muse", "set": "mkc", "cn": "183" } },
        "Birds of Paradise": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Birds of Paradise", "set": "rvr", "cn": "133" } },
        "Llanowar Elves": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Llanowar Elves", "set": "fdn", "cn": "227" } },
        "Thassa's Oracle": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Thassa's Oracle", "set": "thb", "cn": "73" } },
        "Drannith Magistrate": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Drannith Magistrate", "set": "iko", "cn": "11" } },
        "Grand Abolisher": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Grand Abolisher", "set": "big", "cn": "2" } },
        "Orcish Bowmasters": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Orcish Bowmasters", "set": "ltr", "cn": "103" } },
        "Hallowed Fountain": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Hallowed Fountain", "set": "rvr", "cn": "280" } },
        "Watery Grave": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Watery Grave", "set": "rvr", "cn": "291" } },
        "Temple Garden": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Temple Garden", "set": "rvr", "cn": "290" } },
        "Godless Shrine": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Godless Shrine", "set": "rvr", "cn": "282" } },
        "Overgrown Tomb": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Overgrown Tomb", "set": "rvr", "cn": "283" } },
        "Breeding Pool": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Breeding Pool", "set": "rvr", "cn": "275" } },
        "Flooded Strand": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Flooded Strand", "set": "mh3", "cn": "220" } },
        "Polluted Delta": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Polluted Delta", "set": "mh3", "cn": "224" } },
        "Windswept Heath": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Windswept Heath", "set": "mh3", "cn": "235" } },
        "Misty Rainforest": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Misty Rainforest", "set": "mh2", "cn": "250" } },
        "Snow-Covered Plains": { "quantity": 15, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Snow-Covered Plains", "set": "mh1", "cn": "250" } },
        "Snow-Covered Island": { "quantity": 15, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Snow-Covered Island", "set": "mh1", "cn": "251" } },
        "Snow-Covered Swamp": { "quantity": 15, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Snow-Covered Swamp", "set": "mh1", "cn": "252" } },
        "Snow-Covered Forest": { "quantity": 15, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Snow-Covered Forest", "set": "mh1", "cn": "254" } }
      }
    },
    "sideboard": { "cards": {} },
    "maybeboard": {
      "cards": {
        "Jeweled Lotus": { "quantity": 1, "finish": "nonfoil", "isFoil": false, "isEtched": false, "card": { "name": "Jeweled Lotus", "set": "cmm", "cn": "396" } }
      }
    }
  }
}"#;

// ---------------------------------------------------------------------------
// 3. Archidekt .txt — Kenrith, the Returned King (WUBRG, 100 cards, [Commander{top}], ^Color,#hex^)
// ---------------------------------------------------------------------------
const ARCHIDEKT_TXT_KENRITH: &str = r#"1x Kenrith, the Returned King (CMM) 38 *F* [Commander{top}] ^Have,#37d67a^
1x Sol Ring (CMM) 933 [Ramp] #artifact ^Have,#37d67a^
1x Arcane Signet (CMM) 924 [Ramp] ^Have,#37d67a^
1x Chromatic Lantern (RVR) 253 [Ramp] ^Have,#37d67a^
1x Command Tower (CMM) 990 [Lands] ^Have,#37d67a^
1x Exotic Orchard (CMM) 998 [Lands] ^Have,#37d67a^
1x City of Brass (2X2) 321 [Lands] ^Have,#37d67a^
1x Mana Confluence (CMR) 721 [Lands] ^Have,#37d67a^
1x Rhystic Study (WOT) 25 [Draw] ^Want,#d94f4f^
1x Smothering Tithe (CMM) 57 [Ramp] ^Have,#37d67a^
1x Sylvan Library (DMR) 179 [Draw] ^Have,#37d67a^
1x Swords to Plowshares (CMM) 63 [Removal] ^Have,#37d67a^
1x Counterspell (CMM) 81 [Counter] ^Have,#37d67a^
1x Cyclonic Rift (CMM) 84 [Removal] ^Have,#37d67a^
1x Chaos Warp (CMM) 211 [Removal] ^Have,#37d67a^
1x Beast Within (CMM) 274 [Removal] ^Have,#37d67a^
1x Cultivate (CMM) 280 [Ramp] ^Have,#37d67a^
1x Kodama's Reach (CMM) 300 [Ramp] ^Have,#37d67a^
1x Farseek (CMM) 289 [Ramp] ^Have,#37d67a^
1x Nature's Lore (CMM) 308 [Ramp] ^Have,#37d67a^
1x Three Visits (CMM) 326 [Ramp] ^Have,#37d67a^
1x Demonic Tutor (CMM) 150 [Tutor] ^Have,#37d67a^
1x Wrath of God (CMM) 70 [Wipe] ^Have,#37d67a^
1x Blasphemous Act (CMM) 207 [Wipe] ^Have,#37d67a^
1x Farewell (NEO) 13 [Wipe] ^Have,#37d67a^
1x Lightning Greaves (CMM) 963 [Protection] ^Have,#37d67a^
1x Swiftfoot Boots (CMM) 972 [Protection] ^Have,#37d67a^
1x Birds of Paradise (RVR) 133 [Ramp] ^Have,#37d67a^
1x Seedborn Muse (MKC) 183 [Engine] ^Have,#37d67a^
1x Fire / Ice (MH2) 290 [Removal] ^Have,#37d67a^
1x Wear // Tear (MOC) 343 [Removal] ^Have,#37d67a^
1x Spara's Headquarters (SNC) 257 [Lands] ^Have,#37d67a^
1x Raffine's Tower (SNC) 254 [Lands] ^Have,#37d67a^
1x Xander's Lounge (SNC) 260 [Lands] ^Have,#37d67a^
1x Ziatora's Proving Ground (SNC) 261 [Lands] ^Have,#37d67a^
1x Jetmir's Garden (SNC) 250 [Lands] ^Have,#37d67a^
1x Indatha Triome (IKO) 248 [Lands] ^Have,#37d67a^
1x Ketria Triome (IKO) 250 [Lands] ^Have,#37d67a^
1x Raugrin Triome (IKO) 251 [Lands] ^Have,#37d67a^
1x Savai Triome (IKO) 253 [Lands] ^Have,#37d67a^
1x Zagoth Triome (IKO) 259 [Lands] ^Have,#37d67a^
12x Plains (FDN) 272 [Lands]
12x Island (FDN) 274 [Lands]
12x Swamp (FDN) 276 [Lands]
11x Mountain (FDN) 278 [Lands]
12x Forest (FDN) 280 [Lands]
[Maybeboard]
1x Hullbreacher (CMR) 74 [Banned]
"#;

// ---------------------------------------------------------------------------
// 4. Archidekt CSV — Yuriko, the Tiger's Shadow (UB, 100 cards)
// ---------------------------------------------------------------------------
const ARCHIDEKT_CSV_YURIKO: &str = r#"Quantity,Name,Edition,Collector Number,Categories,Foil
1,"Yuriko, the Tiger's Shadow",CMM,364,Commander,etched
1,Sol Ring,CMM,933,Ramp,
1,Arcane Signet,CMM,924,Ramp,
1,Talisman of Dominance,CMM,414,Ramp,
1,Fellwar Stone,CMM,382,Ramp,
1,Thought Vessel,CMM,419,Ramp,
1,Command Tower,CMM,990,Lands,
1,Watery Grave,RVR,291,Lands,
1,Polluted Delta,MH3,224,Lands,
1,Exotic Orchard,CMM,998,Lands,
1,Otawara,Soaring City,NEO,271,Lands,
1,Rhystic Study,WOT,25,Draw,foil
1,Mystic Remora,DMR,59,Draw,
1,Counterspell,CMM,81,Interaction,
1,Force of Will,DMR,50,Interaction,
1,Force of Negation,2X2,50,Interaction,
1,Mana Drain,OTP,11,Interaction,
1,Swan Song,CMM,124,Interaction,
1,Cyclonic Rift,CMM,84,Removal,
1,Deadly Rollick,CMM,147,Removal,
1,Demonic Tutor,CMM,150,Tutor,
1,Vampiric Tutor,DMR,108,Tutor,
1,Mystical Tutor,DMR,60,Tutor,
1,Lim-Dûl’s Vault,C13,197,Tutor,
1,Brainstorm,CMM,77,Cantrip,
1,Ponder,NCC,229,Cantrip,
1,Sensei's Divining Top,2X2,314,Utility,
1,Toxic Deluge,CMM,191,Wipe,
1,Baleful Strix,CMM,338,Creatures,
1,Ingenious Infiltrator,MH1,204,Creatures,
1,Satoru Umezawa,NEO,234,Creatures,
1,Sygg, River Cutthroat,SHM,176,Creatures,
1,Thassa's Oracle,THB,73,Creatures,
1,Orcish Bowmasters,LTR,103,Creatures,
1,Dauthi Voidwalker,MH2,81,Creatures,
1,Vohar, Vodalian Desecrator,DMU,226,Creatures,
1,Reanimate,MKC,137,Recursion,
1,Dark Ritual,DMR,81,Ramp,
1,Agadeem's Awakening / Agadeem, the Undercrypt,ZNR,90,Lands,
1,Malakir Rebirth // Malakir Mire,ZNR,111,Lands,
30,Island,FDN,274,Lands,
30,Swamp,FDN,276,Lands,
"#;

// Wait: fix quoted names containing commas in Archidekt CSV helper cleanly below!

// ---------------------------------------------------------------------------
// 5. Archidekt JSON — The Ur-Dragon (WUBRG, 100 cards, includes DFC Esika)
// ---------------------------------------------------------------------------
const ARCHIDEKT_JSON_UR_DRAGON: &str = r#"{
  "name": "The Ur-Dragon Five-Color",
  "deckFormat": 3,
  "cards": [
    { "quantity": 1, "categories": ["Commander{top}"], "modifier": "Foil", "card": { "oracleCard": { "name": "The Ur-Dragon" }, "edition": { "editioncode": "cmm" }, "collectorNumber": "361" } },
    { "quantity": 1, "categories": ["Ramp"], "modifier": "Normal", "card": { "oracleCard": { "name": "Sol Ring" }, "edition": { "editioncode": "cmm" }, "collectorNumber": "933" } },
    { "quantity": 1, "categories": ["Ramp"], "modifier": "Normal", "card": { "oracleCard": { "name": "Arcane Signet" }, "edition": { "editioncode": "cmm" }, "collectorNumber": "924" } },
    { "quantity": 1, "categories": ["Ramp"], "modifier": "Normal", "card": { "oracleCard": { "name": "Chromatic Lantern" }, "edition": { "editioncode": "rvr" }, "collectorNumber": "253" } },
    { "quantity": 1, "categories": ["Ramp"], "modifier": "Normal", "card": { "oracleCard": { "name": "Cultivate" }, "edition": { "editioncode": "cmm" }, "collectorNumber": "280" } },
    { "quantity": 1, "categories": ["Ramp"], "modifier": "Normal", "card": { "oracleCard": { "name": "Kodama's Reach" }, "edition": { "editioncode": "cmm" }, "collectorNumber": "300" } },
    { "quantity": 1, "categories": ["Ramp"], "modifier": "Normal", "card": { "oracleCard": { "name": "Farseek" }, "edition": { "editioncode": "cmm" }, "collectorNumber": "289" } },
    { "quantity": 1, "categories": ["Ramp"], "modifier": "Normal", "card": { "oracleCard": { "name": "Skyshroud Claim" }, "edition": { "editioncode": "cmm" }, "collectorNumber": "321" } },
    { "quantity": 1, "categories": ["Ramp"], "modifier": "Normal", "card": { "oracleCard": { "name": "Nature's Lore" }, "edition": { "editioncode": "cmm" }, "collectorNumber": "308" } },
    { "quantity": 1, "categories": ["Ramp"], "modifier": "Normal", "card": { "oracleCard": { "name": "Three Visits" }, "edition": { "editioncode": "cmm" }, "collectorNumber": "326" } },
    { "quantity": 1, "categories": ["Engine"], "modifier": "Etched", "card": { "oracleCard": { "name": "Esika, God of the Tree // The Prismatic Bridge" }, "edition": { "editioncode": "khm" }, "collectorNumber": "168" } },
    { "quantity": 1, "categories": ["Draw"], "modifier": "Normal", "card": { "oracleCard": { "name": "Rhystic Study" }, "edition": { "editioncode": "wot" }, "collectorNumber": "25" } },
    { "quantity": 1, "categories": ["Protection"], "modifier": "Normal", "card": { "oracleCard": { "name": "Teferi's Protection" }, "edition": { "editioncode": "2x2" }, "collectorNumber": "32" } },
    { "quantity": 1, "categories": ["Protection"], "modifier": "Normal", "card": { "oracleCard": { "name": "Heroic Intervention" }, "edition": { "editioncode": "cmm" }, "collectorNumber": "295" } },
    { "quantity": 1, "categories": ["Removal"], "modifier": "Normal", "card": { "oracleCard": { "name": "Swords to Plowshares" }, "edition": { "editioncode": "cmm" }, "collectorNumber": "63" } },
    { "quantity": 1, "categories": ["Removal"], "modifier": "Normal", "card": { "oracleCard": { "name": "Cyclonic Rift" }, "edition": { "editioncode": "cmm" }, "collectorNumber": "84" } },
    { "quantity": 1, "categories": ["Wipe"], "modifier": "Normal", "card": { "oracleCard": { "name": "Blasphemous Act" }, "edition": { "editioncode": "cmm" }, "collectorNumber": "207" } },
    { "quantity": 1, "categories": ["Tutor"], "modifier": "Normal", "card": { "oracleCard": { "name": "Demonic Tutor" }, "edition": { "editioncode": "cmm" }, "collectorNumber": "150" } },
    { "quantity": 1, "categories": ["Lands"], "modifier": "Normal", "card": { "oracleCard": { "name": "Command Tower" }, "edition": { "editioncode": "cmm" }, "collectorNumber": "990" } },
    { "quantity": 1, "categories": ["Lands"], "modifier": "Normal", "card": { "oracleCard": { "name": "Exotic Orchard" }, "edition": { "editioncode": "cmm" }, "collectorNumber": "998" } },
    { "quantity": 1, "categories": ["Lands"], "modifier": "Normal", "card": { "oracleCard": { "name": "Spara's Headquarters" }, "edition": { "editioncode": "snc" }, "collectorNumber": "257" } },
    { "quantity": 1, "categories": ["Lands"], "modifier": "Normal", "card": { "oracleCard": { "name": "Raffine's Tower" }, "edition": { "editioncode": "snc" }, "collectorNumber": "254" } },
    { "quantity": 1, "categories": ["Lands"], "modifier": "Normal", "card": { "oracleCard": { "name": "Xander's Lounge" }, "edition": { "editioncode": "snc" }, "collectorNumber": "260" } },
    { "quantity": 1, "categories": ["Lands"], "modifier": "Normal", "card": { "oracleCard": { "name": "Ziatora's Proving Ground" }, "edition": { "editioncode": "snc" }, "collectorNumber": "261" } },
    { "quantity": 1, "categories": ["Lands"], "modifier": "Normal", "card": { "oracleCard": { "name": "Jetmir's Garden" }, "edition": { "editioncode": "snc" }, "collectorNumber": "250" } },
    { "quantity": 15, "categories": ["Lands"], "modifier": "Normal", "card": { "oracleCard": { "name": "Plains" }, "edition": { "editioncode": "fdn" }, "collectorNumber": "272" } },
    { "quantity": 15, "categories": ["Lands"], "modifier": "Normal", "card": { "oracleCard": { "name": "Island" }, "edition": { "editioncode": "fdn" }, "collectorNumber": "274" } },
    { "quantity": 15, "categories": ["Lands"], "modifier": "Normal", "card": { "oracleCard": { "name": "Swamp" }, "edition": { "editioncode": "fdn" }, "collectorNumber": "276" } },
    { "quantity": 15, "categories": ["Lands"], "modifier": "Normal", "card": { "oracleCard": { "name": "Mountain" }, "edition": { "editioncode": "fdn" }, "collectorNumber": "278" } },
    { "quantity": 15, "categories": ["Lands"], "modifier": "Normal", "card": { "oracleCard": { "name": "Forest" }, "edition": { "editioncode": "fdn" }, "collectorNumber": "280" } }
  ]
}"#;

// ---------------------------------------------------------------------------
// 6. MTG Arena (.txt) — Chulane, Teller of Tales (WUG, 100 cards)
// ---------------------------------------------------------------------------
const MTGA_TXT_CHULANE: &str = r#"About
Name Chulane Bant Value

Commander
1 Chulane, Teller of Tales (ELD) 326

Deck
1 Sol Ring (CMM) 933
1 Arcane Signet (CMM) 924
1 Command Tower (CMM) 990
1 Exotic Orchard (CMM) 998
1 Hallowed Fountain (RVR) 280
1 Temple Garden (RVR) 290
1 Breeding Pool (RVR) 275
1 Flooded Strand (MH3) 220
1 Windswept Heath (MH3) 235
1 Misty Rainforest (MH2) 250
1 Spara's Headquarters (SNC) 257
1 Birds of Paradise (RVR) 133
1 Llanowar Elves (FDN) 227
1 Gilded Goose (ELD) 160
1 Esper Sentinel (MH2) 12
1 Eternal Witness (CMM) 287
1 Reclamation Sage (CMM) 317
1 Azusa, Lost but Seeking (CMM) 273
1 Avenger of Zendikar (CMM) 272
1 Craterhoof Behemoth (JMP) 385
1 Seedborn Muse (MKC) 183
1 Knight of the Reliquary (CMM) 343
1 Swords to Plowshares (CMM) 63
1 Path to Exile (CMM) 49
1 Counterspell (CMM) 81
1 Cyclonic Rift (CMM) 84
1 Fierce Guardianship (CMM) 94
1 Swan Song (CMM) 124
1 Dovin's Veto (WAR) 193
1 Beast Within (CMM) 274
1 Heroic Intervention (CMM) 295
1 Teferi's Protection (2X2) 32
1 Cultivate (CMM) 280
1 Kodama's Reach (CMM) 300
1 Nature's Lore (CMM) 308
1 Three Visits (CMM) 326
1 Rhystic Study (WOT) 25
1 Smothering Tithe (CMM) 57
1 Sylvan Library (DMR) 179
1 Mystic Remora (DMR) 59
1 Lightning Greaves (CMM) 963
1 Swiftfoot Boots (CMM) 972
1 The Great Henge (ELD) 161
19 Plains (FDN) 272
19 Island (FDN) 274
18 Forest (FDN) 280

Maybeboard
1 Dusk // Dawn (CLB) 691
"#;

// ---------------------------------------------------------------------------
// 7. MTGO .dek XML — Muldrotha, the Gravetide (UBG, 100 cards, XML entities)
// ---------------------------------------------------------------------------
const MTGO_DEK_MULDROTHA: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Deck Name="Muldrotha Ramp &amp; Reanimate">
  <Cards CatID="0" Quantity="1" Sideboard="false" Commander="true" Name="Muldrotha, the Gravetide"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Sol Ring"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Arcane Signet"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Command Tower"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Exotic Orchard"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Watery Grave"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Overgrown Tomb"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Breeding Pool"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Polluted Delta"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Verdant Catacombs"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Misty Rainforest"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Zagoth Triome"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Urborg, Tomb of Yawgmoth"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Cabal Coffers"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Boseiju, Who Endures"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Otawara, Soaring City"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Assassin&apos;s Trophy"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Kodama&apos;s Reach"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Nature&apos;s Lore"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Three Visits"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Cultivate"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Beast Within"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Counterspell"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Cyclonic Rift"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Demonic Tutor"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Vampiric Tutor"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Reanimate"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Animate Dead"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Toxic Deluge"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Rhystic Study"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Sylvan Library"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Mystic Remora"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Eternal Witness"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Baleful Strix"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Sakura-Tribe Elder"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Solemn Simulacrum"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Lightning Greaves"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Ashnod&apos;s Altar"/>
  <Cards CatID="0" Quantity="1" Sideboard="false" Name="Phyrexian Altar"/>
  <Cards CatID="0" Quantity="21" Sideboard="false" Name="Island"/>
  <Cards CatID="0" Quantity="20" Sideboard="false" Name="Swamp"/>
  <Cards CatID="0" Quantity="20" Sideboard="false" Name="Forest"/>
</Deck>
"#;

// ---------------------------------------------------------------------------
// 8. MTGO plain .txt — Krenko, Mob Boss (Mono-R, 100 cards, blank line separator)
// ---------------------------------------------------------------------------
const MTGO_TXT_KRENKO: &str = r#"1 Krenko, Mob Boss
1 Sol Ring
1 Arcane Signet
1 Fellwar Stone
1 Mind Stone
1 Thought Vessel
1 Command Tower
1 Ancient Tomb
1 Reliquary Tower
1 Chaos Warp
1 Lightning Bolt
1 Blasphemous Act
1 Jeska's Will
1 Wheel of Fortune
1 Deflecting Swat
1 Lightning Greaves
1 Swiftfoot Boots
1 Skullclamp
1 Ashnod's Altar
1 Phyrexian Altar
1 Goblin Guide
1 Ragavan, Nimble Pilferer
1 Monastery Swiftspear
1 Torbran, Thane of Red Fell
1 Ruin Grinder
1 Fable of the Mirror-Breaker // Reflection of Kiki-Jiki
1 Valakut Awakening // Valakut Stoneforge
73 Mountain
"#;

// ---------------------------------------------------------------------------
// 9. EDHREC copy-paste — Prosper, Tome-Bound (BR, 100 cards, category headers)
// ---------------------------------------------------------------------------
const EDHREC_TXT_PROSPER: &str = r#"Commander
1x Prosper, Tome-Bound

Creatures (6)
1x Ragavan, Nimble Pilferer
1x Orcish Bowmasters
1x Dauthi Voidwalker
1x Sheoldred, the Apocalypse
1x Solemn Simulacrum
1x Blood Artist

Instants (6)
1x Deadly Rollick
1x Deflecting Swat
1x Chaos Warp
1x Dark Ritual
1x Vampiric Tutor
1x Lightning Bolt

Sorceries (6)
1x Demonic Tutor
1x Jeska's Will
1x Wheel of Fortune
1x Torment of Hailfire
1x Blasphemous Act
1x Toxic Deluge

Artifacts (8)
1x Sol Ring
1x Arcane Signet
1x Talisman of Indulgence
1x Fellwar Stone
1x Thought Vessel
1x Mind Stone
1x Lightning Greaves
1x Swiftfoot Boots

Enchantments (1)
1x Necropotence

Lands (72)
1x Command Tower
1x Blood Crypt
1x Bloodstained Mire
1x Urborg, Tomb of Yawgmoth
1x Cabal Coffers
1x Exotic Orchard
1x Ancient Tomb
33x Swamp
32x Mountain
"#;

// ---------------------------------------------------------------------------
// 10. TappedOut / Apprentice .dec — Edgar Markov (WBR, 100 cards, *CMDR*, SB:, [SET])
// ---------------------------------------------------------------------------
const TAPPEDOUT_DEC_EDGAR: &str = r#"// NAME: Edgar Markov Mardu Aggro
// Commander section
1x Edgar Markov [C17] *F* *CMDR*
// Mainboard
1x Sol Ring [CMM] *E*
1x Arcane Signet [CMM]
1x Talisman of Hierarchy [CMM]
1x Talisman of Conviction [CMM]
1x Talisman of Indulgence [CMM]
1x Fellwar Stone [CMM]
1x Command Tower [CMM]
1x Blood Crypt [RVR]
1x Godless Shrine [RVR]
1x Sacred Foundry [RVR]
1x Bloodstained Mire [MH3]
1x Marsh Flats [MH2]
1x Arid Mesa [MH2]
1x Savai Triome [IKO]
1x Swords to Plowshares [CMM]
1x Path to Exile [CMM]
1x Anguished Unmaking [SOI]
1x Deadly Rollick [CMM]
1x Deflecting Swat [CMM]
1x Chaos Warp [CMM]
1x Teferi's Protection [2X2]
1x Demonic Tutor [CMM]
1x Vampiric Tutor [DMR]
1x Toxic Deluge [CMM]
1x Blasphemous Act [CMM]
1x Smothering Tithe [CMM]
1x Skullclamp [CMM]
1x Lightning Greaves [CMM]
1x Swiftfoot Boots [CMM]
1x Esper Sentinel [MH2]
1x Drannith Magistrate [IKO]
1x Grand Abolisher [BIG]
1x Blood Artist [CMM]
1x Zulaport Cutthroat [CMM]
1x Teysa Karlov [CMM]
1x Adeline, Resplendent Cathar [MID]
1x Aurelia, the Warleader [CMM]
22x Plains [FDN]
20x Swamp [FDN]
20x Mountain [FDN]
// Maybeboard
1x Wear // Tear [MOC]
"#;

// ---------------------------------------------------------------------------
// 11. Cockatrice .cod XML — Isshin, Two Heavens as One (WBR, 100 cards)
// ---------------------------------------------------------------------------
const COCKATRICE_COD_ISSHIN: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<cockatrice_deck version="1">
  <deckname>Isshin Attack Triggers &amp; Synergy</deckname>
  <zone name="commander">
    <card number="1" name="Isshin, Two Heavens as One" setShortName="NEO" collectorNumber="224"/>
  </zone>
  <zone name="main">
    <card number="1" name="Sol Ring" setShortName="CMM"/>
    <card number="1" name="Arcane Signet" setShortName="CMM"/>
    <card number="1" name="Talisman of Hierarchy" setShortName="CMM"/>
    <card number="1" name="Talisman of Conviction" setShortName="CMM"/>
    <card number="1" name="Talisman of Indulgence" setShortName="CMM"/>
    <card number="1" name="Command Tower" setShortName="CMM"/>
    <card number="1" name="Godless Shrine" setShortName="RVR"/>
    <card number="1" name="Sacred Foundry" setShortName="RVR"/>
    <card number="1" name="Blood Crypt" setShortName="RVR"/>
    <card number="1" name="Savai Triome" setShortName="IKO"/>
    <card number="1" name="Swords to Plowshares" setShortName="CMM"/>
    <card number="1" name="Path to Exile" setShortName="CMM"/>
    <card number="1" name="Anguished Unmaking" setShortName="SOI"/>
    <card number="1" name="Chaos Warp" setShortName="CMM"/>
    <card number="1" name="Teferi&apos;s Protection" setShortName="2X2"/>
    <card number="1" name="Wrath of God" setShortName="CMM"/>
    <card number="1" name="Blasphemous Act" setShortName="CMM"/>
    <card number="1" name="Smothering Tithe" setShortName="CMM"/>
    <card number="1" name="Esper Sentinel" setShortName="MH2"/>
    <card number="1" name="Aurelia, the Warleader" setShortName="CMM"/>
    <card number="1" name="Karlach, Fury of Avernus" setShortName="CLB"/>
    <card number="1" name="Adeline, Resplendent Cathar" setShortName="MID"/>
    <card number="1" name="Winota, Joiner of Forces" setShortName="IKO"/>
    <card number="1" name="Sun Titan" setShortName="CMM"/>
    <card number="1" name="Ragavan, Nimble Pilferer" setShortName="MH2"/>
    <card number="1" name="Lightning Greaves" setShortName="CMM"/>
    <card number="1" name="Swiftfoot Boots" setShortName="CMM"/>
    <card number="1" name="Skullclamp" setShortName="CMM"/>
    <card number="24" name="Plains" setShortName="FDN"/>
    <card number="24" name="Swamp" setShortName="FDN"/>
    <card number="23" name="Mountain" setShortName="FDN"/>
  </zone>
  <zone name="maybe">
    <card number="1" name="Farewell" setShortName="NEO"/>
    <card number="1" name="Mana Crypt" setShortName="LCI"/>
  </zone>
</cockatrice_deck>
"#;

// ---------------------------------------------------------------------------
// 12. ManaBox-style Generic CSV — Korvold, Fae-Cursed King (BRG, 100 cards)
// ---------------------------------------------------------------------------
const MANABOX_CSV_KORVOLD: &str = r#"Count,Name,Set code,Collector number,Foil,Section
1,"Korvold, Fae-Cursed King",CMM,673,etched,Commander
1,Sol Ring,CMM,933,,Mainboard
1,Arcane Signet,CMM,924,,Mainboard
1,Talisman of Indulgence,CMM,416,,Mainboard
1,Talisman of Resilience,CMM,417,,Mainboard
1,Ashnod's Altar,CMM,368,,Mainboard
1,Phyrexian Altar,2X2,311,,Mainboard
1,Skullclamp,CMM,411,,Mainboard
1,Command Tower,CMM,990,,Mainboard
1,Blood Crypt,RVR,273,,Mainboard
1,Stomping Ground,RVR,289,,Mainboard
1,Overgrown Tomb,RVR,283,,Mainboard
1,Bloodstained Mire,MH3,216,,Mainboard
1,Wooded Foothills,MH3,236,,Mainboard
1,Verdant Catacombs,MH2,260,,Mainboard
1,Ziatora's Proving Ground,SNC,261,,Mainboard
1,Assassin's Trophy,MKM,187,,Mainboard
1,Beast Within,CMM,274,,Mainboard
1,Chaos Warp,CMM,211,,Mainboard
1,Cultivate,CMM,280,,Mainboard
1,Kodama's Reach,CMM,300,,Mainboard
1,Nature's Lore,CMM,308,,Mainboard
1,Three Visits,CMM,326,,Mainboard
1,Demonic Tutor,CMM,150,,Mainboard
1,Vampiric Tutor,DMR,108,,Mainboard
1,Blasphemous Act,CMM,207,,Mainboard
1,Toxic Deluge,CMM,191,,Mainboard
1,Sylvan Library,DMR,179,,Mainboard
1,Birds of Paradise,RVR,133,,Mainboard
1,Eternal Witness,CMM,287,,Mainboard
1,Sakura-Tribe Elder,CMM,318,,Mainboard
1,Blood Artist,CMM,139,,Mainboard
1,Zulaport Cutthroat,CMM,200,,Mainboard
1,Meren of Clan Nel Toth,CMM,345,,Mainboard
22,Swamp,FDN,276,,Mainboard
22,Mountain,FDN,278,,Mainboard
22,Forest,FDN,280,,Mainboard
"#;

// ---------------------------------------------------------------------------
// 13. Scryfall Deck JSON — Urza, Lord High Artificer (Mono-U, 100 cards)
// ---------------------------------------------------------------------------
const SCRYFALL_JSON_URZA: &str = r#"{
  "name": "Urza High Tide Control",
  "entries": {
    "commanders": [
      { "count": 1, "finish": "foil", "card_digest": { "name": "Urza, Lord High Artificer", "set": "cmm", "collector_number": "130" } }
    ],
    "companions": [],
    "mainboard": [
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Sol Ring", "set": "cmm", "collector_number": "933" } },
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Arcane Signet", "set": "cmm", "collector_number": "924" } },
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Fellwar Stone", "set": "cmm", "collector_number": "382" } },
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Thought Vessel", "set": "cmm", "collector_number": "419" } },
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Mind Stone", "set": "cmm", "collector_number": "399" } },
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Sensei's Divining Top", "set": "2x2", "collector_number": "314" } },
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Lightning Greaves", "set": "cmm", "collector_number": "963" } },
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Swiftfoot Boots", "set": "cmm", "collector_number": "972" } },
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Command Tower", "set": "cmm", "collector_number": "990" } },
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Ancient Tomb", "set": "cmm", "collector_number": "430" } },
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Reliquary Tower", "set": "cmm", "collector_number": "1013" } },
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Otawara, Soaring City", "set": "neo", "collector_number": "271" } },
      { "count": 1, "finish": "etched", "card_digest": { "name": "Rhystic Study", "set": "wot", "collector_number": "25" } },
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Mystic Remora", "set": "dmr", "collector_number": "59" } },
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Counterspell", "set": "cmm", "collector_number": "81" } },
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Force of Will", "set": "dmr", "collector_number": "50" } },
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Force of Negation", "set": "2x2", "collector_number": "50" } },
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Mana Drain", "set": "otp", "collector_number": "11" } },
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Fierce Guardianship", "set": "cmm", "collector_number": "94" } },
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Swan Song", "set": "cmm", "collector_number": "124" } },
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Negate", "set": "fdn", "collector_number": "161" } },
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Arcane Denial", "set": "cmm", "collector_number": "73" } },
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Cyclonic Rift", "set": "cmm", "collector_number": "84" } },
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Brainstorm", "set": "cmm", "collector_number": "77" } },
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Ponder", "set": "ncc", "collector_number": "229" } },
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Mystical Tutor", "set": "dmr", "collector_number": "60" } },
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Consecrated Sphinx", "set": "2x2", "collector_number": "43" } },
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Snapcaster Mage", "set": "uma", "collector_number": "71" } },
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Talrand, Sky Summoner", "set": "cmm", "collector_number": "125" } },
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Lórien Revealed", "set": "ltr", "collector_number": "60" } },
      { "count": 69, "finish": "nonfoil", "card_digest": { "name": "Snow-Covered Island", "set": "mh1", "collector_number": "251" } }
    ],
    "sideboard": [],
    "outside": [
      { "count": 1, "finish": "nonfoil", "card_digest": { "name": "Hullbreacher", "set": "cmr", "collector_number": "74" } }
    ]
  }
}"#;

/// Helper for properly quoted Archidekt CSV (handles card names containing commas).
fn archidekt_csv_yuriko_quoted() -> String {
    ARCHIDEKT_CSV_YURIKO
        .replace(
            "1,Otawara,Soaring City,NEO,271,Lands,",
            "1,\"Otawara, Soaring City\",NEO,271,Lands,",
        )
        .replace(
            "1,Sygg, River Cutthroat,SHM,176,Creatures,",
            "1,\"Sygg, River Cutthroat\",SHM,176,Creatures,",
        )
        .replace(
            "1,Vohar, Vodalian Desecrator,DMU,226,Creatures,",
            "1,\"Vohar, Vodalian Desecrator\",DMU,226,Creatures,",
        )
        .replace(
            "1,Agadeem's Awakening / Agadeem, the Undercrypt,ZNR,90,Lands,",
            "1,\"Agadeem's Awakening / Agadeem, the Undercrypt\",ZNR,90,Lands,",
        )
}

#[test]
fn qa_all_12_commander_formats_auto_detect_import_and_compile_legally() {
    let yuriko_csv = archidekt_csv_yuriko_quoted();
    let cases: Vec<(&str, DecklistFormat, &str, &str)> = vec![
        (
            "moxfield_txt_atraxa",
            DecklistFormat::MoxfieldText,
            MOXFIELD_TXT_ATRAXA,
            "Atraxa, Praetors' Voice",
        ),
        (
            "moxfield_json_partners",
            DecklistFormat::MoxfieldJson,
            MOXFIELD_JSON_PARTNERS,
            "Tymna the Weaver",
        ),
        (
            "archidekt_txt_kenrith",
            DecklistFormat::ArchidektText,
            ARCHIDEKT_TXT_KENRITH,
            "Kenrith, the Returned King",
        ),
        (
            "archidekt_csv_yuriko",
            DecklistFormat::ArchidektCsv,
            yuriko_csv.as_str(),
            "Yuriko, the Tiger's Shadow",
        ),
        (
            "archidekt_json_ur_dragon",
            DecklistFormat::ArchidektJson,
            ARCHIDEKT_JSON_UR_DRAGON,
            "The Ur-Dragon",
        ),
        (
            "mtga_txt_chulane",
            DecklistFormat::MtgaText,
            MTGA_TXT_CHULANE,
            "Chulane, Teller of Tales",
        ),
        (
            "mtgo_dek_muldrotha",
            DecklistFormat::MtgoDek,
            MTGO_DEK_MULDROTHA,
            "Muldrotha, the Gravetide",
        ),
        (
            "edhrec_txt_prosper",
            DecklistFormat::EdhrecText,
            EDHREC_TXT_PROSPER,
            "Prosper, Tome-Bound",
        ),
        (
            "tappedout_dec_edgar",
            DecklistFormat::TappedOutText,
            TAPPEDOUT_DEC_EDGAR,
            "Edgar Markov",
        ),
        (
            "cockatrice_cod_isshin",
            DecklistFormat::CockatriceCod,
            COCKATRICE_COD_ISSHIN,
            "Isshin, Two Heavens as One",
        ),
        (
            "manabox_csv_korvold",
            DecklistFormat::CsvGeneric,
            MANABOX_CSV_KORVOLD,
            "Korvold, Fae-Cursed King",
        ),
        (
            "scryfall_json_urza",
            DecklistFormat::ScryfallJson,
            SCRYFALL_JSON_URZA,
            "Urza, Lord High Artificer",
        ),
    ];

    let opts = CompilerOptions::default();
    for (label, expected_fmt, raw, expected_cmdr) in cases {
        let imported =
            import_decklist(raw, None).unwrap_or_else(|e| panic!("{label}: import failed: {e}"));
        assert_eq!(
            imported.source_format, expected_fmt,
            "{label}: wrong auto-detected format"
        );
        assert_eq!(
            imported.commander_deck_size(),
            100,
            "{label}: expected 100-card commander deck (cmdr={}, main={})",
            imported.section_count(DeckSection::Commander),
            imported.section_count(DeckSection::Mainboard)
        );
        assert!(
            imported.warnings.is_empty(),
            "{label}: unexpected import warnings: {:?}",
            imported.warnings
        );

        let compiled = import_and_compile_decklist(raw, None, &opts)
            .unwrap_or_else(|e| panic!("{label}: compile failed: {e}"));
        assert!(compiled.legality.is_legal, "{label}: expected legal deck");
        assert_eq!(
            compiled.total_cards(),
            100,
            "{label}: compiled count != 100"
        );
        assert!(
            compiled.commanders.iter().any(|c| c.name == expected_cmdr),
            "{label}: missing commander `{expected_cmdr}`, got {:?}",
            compiled
                .commanders
                .iter()
                .map(|c| c.name.as_str())
                .collect::<Vec<_>>()
        );

        // Validate against CR 903 rules engine too!
        let payload = compiled.to_deck_payload();
        validate_commander_deck(&payload.to_commander_deck_spec())
            .unwrap_or_else(|e| panic!("{label}: CR 903 validation failed: {e}"));
    }
}

#[test]
fn qa_mtgo_plain_text_and_deckbox_csv_import_cleanly() {
    // MTGO plain text has no Commander header, so promote the first card (Krenko) into commander slot.
    let imported = import_decklist(MTGO_TXT_KRENKO, None).expect("import MTGO .txt");
    assert_eq!(imported.source_format, DecklistFormat::MtgoText);
    assert_eq!(imported.total_cards(), 100);
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);

    let mut input = imported_to_compiler_input(&imported);
    input.deck_name = "Krenko Mono-Red".to_owned();
    let cmdr = input.mainboard.remove(0);
    assert_eq!(cmdr.name, "Krenko, Mob Boss");
    input.commanders.push(cmdr);
    let resolver = CardCatalogResolver::default_offline();
    let compiled = compile_commander_deck(&input, &resolver, &CompilerOptions::default())
        .expect("compile promoted MTGO .txt Krenko");
    assert!(compiled.legality.is_legal);
    assert_eq!(compiled.total_cards(), 100);

    // Deckbox-style CSV (Count,Tradelist Count,Name,Edition,Card Number,Foil,Section)
    let deckbox_csv = "\
Count,Tradelist Count,Name,Edition,Card Number,Foil,Section
1,0,\"Krenko, Mob Boss\",CMM,238,,Commander
1,0,Sol Ring,CMM,933,,Mainboard
1,0,Lightning Bolt,2X2,117,foil,Mainboard
97,0,Mountain,FDN,278,,Mainboard
";
    let db_imported = import_decklist(deckbox_csv, None).expect("import Deckbox CSV");
    assert_eq!(db_imported.source_format, DecklistFormat::CsvGeneric);
    assert_eq!(db_imported.commander_deck_size(), 100);
    let db_compiled = compile_from_imported_decklist(&db_imported, &CompilerOptions::default())
        .expect("compile Deckbox CSV");
    assert!(db_compiled.legality.is_legal);
    assert_eq!(db_compiled.commanders[0].name, "Krenko, Mob Boss");
}

#[test]
fn qa_partner_and_choose_a_background_commanders_from_import() {
    // 1. Partner pair via Moxfield JSON
    let partners = import_and_compile_decklist(
        MOXFIELD_JSON_PARTNERS,
        Some(DecklistFormat::MoxfieldJson),
        &CompilerOptions::default(),
    )
    .expect("compile Tymna + Thrasios from Moxfield JSON");
    assert_eq!(partners.commanders.len(), 2);
    assert!(matches!(
        partners.partner_compatibility,
        PartnerCompatibility::CompatiblePartnerPair { .. }
    ));
    let expected_ci = ColorIdentity::from_color(Color::White)
        .union(ColorIdentity::from_color(Color::Blue))
        .union(ColorIdentity::from_color(Color::Black))
        .union(ColorIdentity::from_color(Color::Green));
    assert_eq!(partners.color_identity, expected_ci);

    // 2. Choose a Background pair via Archidekt .txt
    let bg_archidekt = "\
1x Jaheira, Friend of the Forest (CLB) 237 *F* [Commander{top}]
1x Folk Hero (CLB) 650 [Commander{top}]
1x Sol Ring (CMM) 933 [Ramp]
1x Arcane Signet (CMM) 924 [Ramp]
1x Command Tower (CMM) 990 [Lands]
1x Swords to Plowshares (CMM) 63 [Removal]
1x Cultivate (CMM) 280 [Ramp]
1x Beast Within (CMM) 274 [Removal]
46x Forest (FDN) 280 [Lands]
46x Plains (FDN) 272 [Lands]
";
    let bg_compiled = import_and_compile_decklist(bg_archidekt, None, &CompilerOptions::default())
        .expect("compile Jaheira + Folk Hero from Archidekt");
    assert_eq!(bg_compiled.commanders.len(), 2);
    assert_eq!(bg_compiled.total_cards(), 100);
    assert!(matches!(
        bg_compiled.partner_compatibility,
        PartnerCompatibility::CompatibleBackgroundPair { .. }
    ));
}

#[test]
fn qa_companion_zone_preserved_across_formats() {
    let mox_with_companion = "\
Name: Kenrith Companion Showcase

COMMANDER:
1 Kenrith, the Returned King (CMM) 38

COMPANION:
1 Jegantha, the Wellspring (MUL) 109 *F*

DECK:
1 Sol Ring (CMM) 933
1 Arcane Signet (CMM) 924
1 Command Tower (CMM) 990
19 Plains (FDN) 272
19 Island (FDN) 274
19 Swamp (FDN) 276
19 Mountain (FDN) 278
20 Forest (FDN) 280
";
    let base = import_decklist(mox_with_companion, None).expect("import moxfield with companion");
    assert_eq!(base.section_count(DeckSection::Companion), 1);
    assert_eq!(
        base.companions[0].normalized_name,
        "Jegantha, the Wellspring"
    );

    for target in [
        DecklistFormat::MoxfieldText,
        DecklistFormat::MoxfieldJson,
        DecklistFormat::ArchidektText,
        DecklistFormat::ArchidektCsv,
        DecklistFormat::ArchidektJson,
        DecklistFormat::MtgaText,
        DecklistFormat::MtgoDek,
        DecklistFormat::EdhrecText,
        DecklistFormat::TappedOutText,
        DecklistFormat::CockatriceCod,
        DecklistFormat::CsvGeneric,
        DecklistFormat::ScryfallJson,
    ] {
        let exported = export_decklist(&base, target);
        let reimported = import_decklist(&exported, Some(target))
            .unwrap_or_else(|e| panic!("reimport {target}: {e}"));
        assert_eq!(
            reimported.section_count(DeckSection::Companion),
            1,
            "{target}: lost companion during export/import round-trip:\n{exported}"
        );
        assert_eq!(
            reimported.companions[0].normalized_name, "Jegantha, the Wellspring",
            "{target}: wrong companion name"
        );
    }
}

#[test]
fn qa_dfc_split_accented_snow_basics_and_xml_entities() {
    let raw = "\
Name: Special Cards Stress Test

COMMANDER:
1 Esika, God of the Tree (KHM) 168

DECK:
1 Agadeem's Awakening / Agadeem, the Undercrypt (ZNR) 90
1 Fire / Ice (MH2) 290
1 Wear // Tear (MOC) 343
1 Dusk // Dawn (CLB) 691
1 Lim-Dûl’s Vault (C13) 197
1 Jötun Grunt (CMD) 16
1 Lórien Revealed (LTR) 60
1 Séance (MM3) 22
19 Snow-Covered Plains (MH1) 250
18 Snow-Covered Island (MH1) 251
18 Snow-Covered Swamp (MH1) 252
18 Snow-Covered Mountain (MH1) 253
18 Snow-Covered Forest (MH1) 254
";
    let compiled = import_and_compile_decklist(raw, None, &CompilerOptions::default())
        .expect("compile special cards stress test");
    assert!(compiled.legality.is_legal);
    assert_eq!(compiled.total_cards(), 100);
    assert_eq!(
        compiled.commanders[0].name,
        "Esika, God of the Tree // The Prismatic Bridge"
    );
    let names: Vec<&str> = compiled.mainboard.iter().map(|c| c.name.as_str()).collect();
    assert!(names.contains(&"Agadeem's Awakening // Agadeem, the Undercrypt"));
    assert!(names.contains(&"Fire // Ice"));
    assert!(names.contains(&"Wear // Tear"));
    assert!(names.contains(&"Dusk // Dawn"));
    assert!(names.contains(&"Lim-Dûl's Vault"));
    assert!(names.contains(&"Jötun Grunt"));
    assert!(names.contains(&"Lórien Revealed"));
    assert!(names.contains(&"Séance"));
    assert!(names.contains(&"Snow-Covered Mountain"));

    // Verify XML entities decode cleanly in MTGO .dek
    let dek = import_decklist(MTGO_DEK_MULDROTHA, None).expect("import MTGO .dek");
    assert_eq!(dek.deck_name.as_deref(), Some("Muldrotha Ramp & Reanimate"));
    assert!(
        dek.mainboard
            .iter()
            .any(|e| e.normalized_name == "Assassin's Trophy")
    );
}

#[test]
fn qa_fuzzy_typo_suggestions_on_imported_decklist() {
    let typo_list = "\
Name: Typo Test

COMMANDER:
1 Atraxa, Praetors' Voice

DECK:
1 Sol Rng
1 Rhystik Stdy
1 Comand Towr
96 Plains
";
    let err = import_and_compile_decklist(typo_list, None, &CompilerOptions::default())
        .expect_err("typos must fail strict compilation");
    match err {
        CompilerError::UnknownCards {
            unknown_cards,
            diagnostics,
        } => {
            assert_eq!(unknown_cards.len(), 3);
            let all_suggestions: Vec<&str> = diagnostics
                .iter()
                .flat_map(|d| d.did_you_mean.iter().map(String::as_str))
                .collect();
            assert!(
                all_suggestions.contains(&"Sol Ring"),
                "missing Sol Ring in {all_suggestions:?}"
            );
            assert!(
                all_suggestions.contains(&"Rhystic Study"),
                "missing Rhystic Study in {all_suggestions:?}"
            );
            assert!(
                all_suggestions.contains(&"Command Tower"),
                "missing Command Tower in {all_suggestions:?}"
            );
        }
        other => panic!("expected UnknownCards error, got {other:?}"),
    }
}

#[test]
fn qa_banned_cards_rejected_by_default_and_allowed_by_rule0_admin_override() {
    let banned_moxfield = "\
Name: Golos Forbidden Relics

COMMANDER:
1 Golos, Tireless Pilgrim (M20) 226

DECK:
1 Mana Crypt (LCI) 17
1 Dockside Extortionist (2X2) 107
1 Jeweled Lotus (CMM) 396
1 Sol Ring (CMM) 933
95 Plains (FDN) 272
";
    // Default Commander rejects all 4 banned cards.
    let err = import_and_compile_decklist(banned_moxfield, None, &CompilerOptions::default())
        .expect_err("banned cards must fail default Commander");
    match err {
        CompilerError::LegalityFailed { report, .. } => {
            for banned in [
                "Golos, Tireless Pilgrim",
                "Mana Crypt",
                "Dockside Extortionist",
                "Jeweled Lotus",
            ] {
                assert!(
                    report.card_issues.iter().any(
                        |i| matches!(i, CardIssue::Banned { card_name } if card_name == banned)
                    ),
                    "expected `{banned}` to be flagged banned, got {:?}",
                    report.card_issues
                );
            }
        }
        other => panic!("expected LegalityFailed, got {other:?}"),
    }

    // Lobby Admin Rule-0 override unbans all 4 -> compiles legally!
    let imported = import_decklist(banned_moxfield, None).expect("import banned decklist");
    let mut input = imported_to_compiler_input(&imported);
    let mut ov = LobbyRulesetOverride::default();
    ov.unbanned_cards
        .insert("Golos, Tireless Pilgrim".to_owned());
    ov.unbanned_cards.insert("Mana Crypt".to_owned());
    ov.unbanned_cards.insert("Dockside Extortionist".to_owned());
    ov.unbanned_cards.insert("Jeweled Lotus".to_owned());
    input.ruleset_override = Some(ov);

    let resolver = CardCatalogResolver::default_offline();
    let allowed = compile_commander_deck(&input, &resolver, &CompilerOptions::default())
        .expect("Rule-0 admin override must allow unbanned cards");
    assert!(allowed.legality.is_legal);
    assert_eq!(allowed.legality.rule0_unbanned_hits.len(), 4);

    // Non-admin seat attempting the exact same override MUST fail closed.
    let non_admin_opts = CompilerOptions {
        admin_seat: 0,
        actor_seat: 1,
        ..CompilerOptions::default()
    };
    let denied = compile_commander_deck(&input, &resolver, &non_admin_opts)
        .expect_err("non-admin override must fail closed");
    assert!(matches!(denied, CompilerError::Ruleset(_)));
}

#[test]
fn qa_cross_format_round_trip_chain_preserves_exact_compiled_digest() {
    let resolver = CardCatalogResolver::default_offline();
    let canonical_name = "Atraxa Proliferate Midrange";

    let initial = import_decklist(MOXFIELD_TXT_ATRAXA, None).expect("initial Moxfield import");
    let initial_compiled =
        compile_from_imported_decklist(&initial, &CompilerOptions::default()).expect("compile");

    // Chain: Moxfield -> Archidekt -> MTGA -> MTGO .dek -> Cockatrice .cod -> re-import
    let chain = [
        DecklistFormat::ArchidektText,
        DecklistFormat::MtgaText,
        DecklistFormat::MtgoDek,
        DecklistFormat::CockatriceCod,
        DecklistFormat::MoxfieldJson,
        DecklistFormat::ArchidektJson,
        DecklistFormat::ScryfallJson,
        DecklistFormat::ArchidektCsv,
        DecklistFormat::CsvGeneric,
        DecklistFormat::TappedOutText,
        DecklistFormat::EdhrecText,
    ];

    let mut current = initial;
    for target in chain {
        let exported = export_decklist(&current, target);
        let mut next = import_decklist(&exported, Some(target))
            .unwrap_or_else(|e| panic!("round-trip import failed for {target}: {e}"));
        // Preserve canonical deck title across formats that do not carry metadata headers.
        next.deck_name = Some(canonical_name.to_owned());
        let next_input = imported_to_compiler_input(&next);
        let next_compiled =
            compile_commander_deck(&next_input, &resolver, &CompilerOptions::default())
                .unwrap_or_else(|e| panic!("round-trip compile failed for {target}: {e}"));

        assert_eq!(next_compiled.total_cards(), 100, "{target}: count drift");
        assert_eq!(
            next_compiled.digest, initial_compiled.digest,
            "{target}: compiled deck digest drifted after export/import"
        );
        current = next;
    }
}

#[test]
fn qa_end_to_end_4_player_live_commander_match_from_4_different_formats() {
    let deck_atraxa =
        import_and_compile_decklist(MOXFIELD_TXT_ATRAXA, None, &CompilerOptions::default())
            .expect("compile Moxfield Atraxa");
    let deck_kenrith =
        import_and_compile_decklist(ARCHIDEKT_TXT_KENRITH, None, &CompilerOptions::default())
            .expect("compile Archidekt Kenrith");
    let deck_isshin =
        import_and_compile_decklist(COCKATRICE_COD_ISSHIN, None, &CompilerOptions::default())
            .expect("compile Cockatrice Isshin");
    let deck_urza =
        import_and_compile_decklist(SCRYFALL_JSON_URZA, None, &CompilerOptions::default())
            .expect("compile Scryfall Urza");

    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let p4 = PlayerId(4);

    let mut session = CommanderLiveSession::new(SessionConfig::new(
        2026,
        vec![
            SeatConfig {
                seat: p1,
                display_name: "Seat1 Moxfield".to_owned(),
                role: SeatRole::Human,
                deck: DeckId::AstralExpress,
            },
            SeatConfig {
                seat: p2,
                display_name: "Seat2 Archidekt".to_owned(),
                role: SeatRole::Human,
                deck: DeckId::BelobogCitadel,
            },
            SeatConfig {
                seat: p3,
                display_name: "Seat3 Cockatrice".to_owned(),
                role: SeatRole::Human,
                deck: DeckId::XianzhouLuofu,
            },
            SeatConfig {
                seat: p4,
                display_name: "Seat4 Scryfall".to_owned(),
                role: SeatRole::Human,
                deck: DeckId::PenaconyReverie,
            },
        ],
    ))
    .expect("create 4-player CommanderLiveSession");

    let loaded = [
        (p1, &deck_atraxa, 1001u64, "Atraxa, Praetors' Voice"),
        (p2, &deck_kenrith, 2002u64, "Kenrith, the Returned King"),
        (p3, &deck_isshin, 3003u64, "Isshin, Two Heavens as One"),
        (p4, &deck_urza, 4004u64, "Urza, Lord High Artificer"),
    ];

    for (seat, deck, seed, expected_cmdr) in loaded {
        let cmd_ids = load_payload_into_session(&deck.to_deck_payload(), &mut session, seat, seed)
            .expect("load deck into seat");
        assert_eq!(cmd_ids.len(), 1);
        let snap = session.snapshot_for(seat).expect("seat snapshot");
        let view = snap
            .seats
            .iter()
            .find(|s| s.player == seat)
            .expect("seat view");
        assert_eq!(view.command_zone[0].name, expected_cmdr);
        assert_eq!(view.hand_count, 7);
        assert_eq!(view.library_count, 92);
    }

    // All 4 players keep opening hands -> ActiveGame.
    for seat in [p1, p2, p3, p4] {
        session
            .submit_command(
                seat,
                ClientCommand::KeepHand {
                    bottom_card_ids: Vec::new(),
                },
            )
            .expect("keep opening hand");
    }
    assert_eq!(session.session_phase(), SessionPhase::ActiveGame);

    // Run 4 full Commander turns: each active seat plays a land if held, then passes priority.
    let start_turn = session.turn_number();
    let mut lands_played = 0usize;
    let mut played_land_this_turn = 0u32;

    for _ in 0..400 {
        if session.turn_number() >= start_turn + 4 {
            break;
        }
        let Some(holder) = session.priority_player() else {
            break;
        };
        let cur_turn = session.turn_number();
        if played_land_this_turn != cur_turn {
            let snap = session.snapshot_for(holder).expect("active snapshot");
            if let Some(land) = snap.viewer_hand.iter().find(|c| c.kind == CardKind::Land)
                && session
                    .submit_command(
                        holder,
                        ClientCommand::PlayLand {
                            object_id: land.object_id,
                        },
                    )
                    .is_ok()
            {
                lands_played += 1;
                played_land_this_turn = cur_turn;
                continue;
            }
        }
        session
            .submit_command(holder, ClientCommand::PassPriority)
            .expect("pass priority");
    }

    assert!(
        session.turn_number() >= start_turn + 4,
        "expected >= 4 turns elapsed, got turn {} (started at {start_turn})",
        session.turn_number()
    );
    assert!(
        lands_played >= 1,
        "expected at least one land played from imported decks"
    );
}

#[test]
fn qa_tappedout_sb_prefix_and_commander_sideboard_rejection() {
    let tappedout_with_sb = "\
// NAME: Edgar With Sideboard
1x Edgar Markov [C17] *CMDR*
1x Sol Ring [CMM]
98x Plains [FDN]
SB: 1 Wear // Tear [MOC]
";
    let imported = import_decklist(tappedout_with_sb, None).expect("import TappedOut SB:");
    assert_eq!(imported.source_format, DecklistFormat::TappedOutText);
    assert_eq!(imported.section_count(DeckSection::Sideboard), 1);
    assert_eq!(imported.sideboard[0].normalized_name, "Wear // Tear");

    let err = compile_from_imported_decklist(&imported, &CompilerOptions::default())
        .expect_err("Commander must reject non-empty sideboard");
    assert!(matches!(err, CompilerError::LegalityFailed { .. }));
}
