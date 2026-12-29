//! End-to-end QA benchmark covering offline Scryfall Bulk JSON & MTGJSON `AtomicCards` ingest,
//! generalized Oracle IR synthesis across 48 real-world Commander archetype cards,
//! `ef-format-ruleset-engine` catalog legality bridging, `ef-card-art-audio-pipeline` material/
//! audio/licensing/LFS verification, and adversarial Unicode/malformed Oracle fuzzing.

#![recursion_limit = "512"]

use ef_card_art_audio_pipeline::{
    AssetKind, AssetPipelineError, AudioCueBundle, AudioTriggerKind, CANONICAL_NARRATOR_VOICE_ID,
    CardAssetPipeline, CardMaterialInput, DistributionProfile, FoilTreatment, FrameKind,
    HosieryStyle, LocalMirrorManifest, ManaColor, MirrorResolutionMode, ResolvedMirrorAsset,
    StemBus, VoiceCueRequest, VoiceEngine, VoiceLicenseSpec, build_card_material_recipe,
    canonical_belobog_cocolia_bundle, generate_git_lfs_manifest, route_voice_cue,
};
use ef_format_ruleset_engine::{
    CardLegalityStatus, CardRule0Badge, EffectiveRuleset, FormatId, LobbyRulesetOverride,
    apply_ruleset_override, builtin_ruleset, is_card_legal_in_ruleset,
};
use ef_oracle_ability_synthesizer::{
    AtomicEffect, CompilationGrade, EffectAmount, KeywordAbility, OracleAbilitySynthesizer,
    OracleCardInput, ReplacementEffectIr, TriggerEvent, WipeAction, normalize_oracle_text,
    parse_single_keyword, strip_reminder_text, synthesize_batch_report,
};
use ef_scryfall_bulk_ingest::{
    BulkCardRecord, CardDbIndex, CardLayout, LegalityStatus, ingest_mtgjson_atomic,
    ingest_scryfall_json,
};

fn scryfall_archetype_fixture() -> String {
    serde_json::json!([
        // --- Combo ---
        {
            "oracle_id": "id-thassas-oracle",
            "name": "Thassa's Oracle",
            "layout": "normal",
            "mana_cost": "{U}{U}",
            "cmc": 2.0,
            "colors": ["U"],
            "color_identity": ["U"],
            "type_line": "Creature \u{2014} Merfolk Wizard",
            "oracle_text": "When Thassa's Oracle enters, look at the top X cards of your library, where X is your devotion to blue. Put up to one of them on top of your library and the rest on the bottom of your library in a random order. If X is greater than or equal to the number of cards in your library, you win the game.",
            "keywords": [],
            "power": "1",
            "toughness": "3",
            "rarity": "rare",
            "set": "thb",
            "collector_number": "73",
            "edhrec_rank": 120,
            "legalities": { "commander": "legal", "legacy": "legal", "vintage": "legal", "modern": "legal", "pioneer": "banned" }
        },
        {
            "oracle_id": "id-demonic-consultation",
            "name": "Demonic Consultation",
            "layout": "normal",
            "mana_cost": "{B}",
            "cmc": 1.0,
            "colors": ["B"],
            "color_identity": ["B"],
            "type_line": "Instant",
            "oracle_text": "Choose a card name. Exile the top six cards of your library, then reveal cards from the top of your library until you reveal a card with the chosen name. Put that card into your hand and exile all other cards revealed this way.",
            "keywords": [],
            "rarity": "uncommon",
            "set": "ice",
            "collector_number": "121",
            "edhrec_rank": 220,
            "legalities": { "commander": "legal", "legacy": "banned", "vintage": "restricted" }
        },
        {
            "oracle_id": "id-underworld-breach",
            "name": "Underworld Breach",
            "layout": "normal",
            "mana_cost": "{1}{R}",
            "cmc": 2.0,
            "colors": ["R"],
            "color_identity": ["R"],
            "type_line": "Enchantment",
            "oracle_text": "Each nonland card in your graveyard has escape. The escape cost is equal to the card's mana cost plus exile three other cards from your graveyard.\nAt the beginning of the end step, sacrifice Underworld Breach.",
            "keywords": [],
            "rarity": "rare",
            "set": "thb",
            "collector_number": "161",
            "edhrec_rank": 95,
            "legalities": { "commander": "legal", "legacy": "banned", "modern": "legal", "vintage": "legal" }
        },
        {
            "oracle_id": "id-kiki-jiki",
            "name": "Kiki-Jiki, Mirror Breaker",
            "layout": "normal",
            "mana_cost": "{2}{R}{R}{R}",
            "cmc": 5.0,
            "colors": ["R"],
            "color_identity": ["R"],
            "type_line": "Legendary Creature \u{2014} Goblin Shaman",
            "oracle_text": "Haste\n{T}: Create a token that's a copy of target nonlegendary creature you control, except it has haste. Sacrifice it at the beginning of the next end step.",
            "keywords": ["Haste"],
            "power": "2",
            "toughness": "2",
            "rarity": "mythic",
            "set": "chk",
            "collector_number": "175",
            "edhrec_rank": 310,
            "legalities": { "commander": "legal", "modern": "legal", "legacy": "legal" }
        },
        {
            "oracle_id": "id-dramatic-reversal",
            "name": "Dramatic Reversal",
            "layout": "normal",
            "mana_cost": "{1}{U}",
            "cmc": 2.0,
            "colors": ["U"],
            "color_identity": ["U"],
            "type_line": "Instant",
            "oracle_text": "Untap all nonland permanents you control.",
            "keywords": [],
            "rarity": "common",
            "set": "kld",
            "collector_number": "44",
            "edhrec_rank": 150,
            "legalities": { "commander": "legal", "modern": "legal", "pioneer": "legal", "pauper": "legal" }
        },
        // --- Stax ---
        {
            "oracle_id": "id-rhystic-study",
            "name": "Rhystic Study",
            "layout": "normal",
            "mana_cost": "{2}{U}",
            "cmc": 3.0,
            "colors": ["U"],
            "color_identity": ["U"],
            "type_line": "Enchantment",
            "oracle_text": "Whenever an opponent casts a spell, you may draw a card unless that player pays {1}.",
            "keywords": [],
            "rarity": "common",
            "set": "pcy",
            "collector_number": "45",
            "edhrec_rank": 3,
            "legalities": { "commander": "legal", "legacy": "legal", "vintage": "legal", "pauper": "legal" }
        },
        {
            "oracle_id": "id-smothering-tithe",
            "name": "Smothering Tithe",
            "layout": "normal",
            "mana_cost": "{3}{W}",
            "cmc": 4.0,
            "colors": ["W"],
            "color_identity": ["W"],
            "type_line": "Enchantment",
            "oracle_text": "Whenever an opponent draws a card, that player may pay {2}. If the player doesn't, you create a Treasure token.",
            "keywords": [],
            "rarity": "rare",
            "set": "rna",
            "collector_number": "22",
            "edhrec_rank": 7,
            "legalities": { "commander": "legal", "modern": "legal", "legacy": "legal", "pioneer": "legal" }
        },
        {
            "oracle_id": "id-winter-orb",
            "name": "Winter Orb",
            "layout": "normal",
            "mana_cost": "{2}",
            "cmc": 2.0,
            "colors": [],
            "color_identity": [],
            "type_line": "Artifact",
            "oracle_text": "As long as Winter Orb is untapped, players can't untap more than one land during their untap steps.",
            "keywords": [],
            "rarity": "rare",
            "set": "ema",
            "collector_number": "234",
            "edhrec_rank": 950,
            "legalities": { "commander": "legal", "legacy": "legal", "vintage": "legal" }
        },
        {
            "oracle_id": "id-collector-ouphe",
            "name": "Collector Ouphe",
            "layout": "normal",
            "mana_cost": "{1}{G}",
            "cmc": 2.0,
            "colors": ["G"],
            "color_identity": ["G"],
            "type_line": "Creature \u{2014} Ouphe",
            "oracle_text": "Activated abilities of artifacts can't be activated.",
            "keywords": [],
            "power": "2",
            "toughness": "2",
            "rarity": "rare",
            "set": "mh1",
            "collector_number": "158",
            "edhrec_rank": 400,
            "legalities": { "commander": "legal", "modern": "legal", "legacy": "legal", "vintage": "legal" }
        },
        // --- Storm ---
        {
            "oracle_id": "id-tendrils-of-agony",
            "name": "Tendrils of Agony",
            "layout": "normal",
            "mana_cost": "{2}{B}{B}",
            "cmc": 4.0,
            "colors": ["B"],
            "color_identity": ["B"],
            "type_line": "Sorcery",
            "oracle_text": "Target player loses 2 life and you gain 2 life.\nStorm (When you cast this spell, copy it for each spell cast before it this turn. You may choose new targets for the copies.)",
            "keywords": ["Storm"],
            "rarity": "uncommon",
            "set": "scg",
            "collector_number": "75",
            "edhrec_rank": 620,
            "legalities": { "commander": "legal", "legacy": "legal", "vintage": "legal" }
        },
        {
            "oracle_id": "id-brain-freeze",
            "name": "Brain Freeze",
            "layout": "normal",
            "mana_cost": "{1}{U}",
            "cmc": 2.0,
            "colors": ["U"],
            "color_identity": ["U"],
            "type_line": "Instant",
            "oracle_text": "Target player mills three cards.\nStorm (When you cast this spell, copy it for each spell cast before it this turn.)",
            "keywords": ["Storm"],
            "rarity": "uncommon",
            "set": "scg",
            "collector_number": "29",
            "edhrec_rank": 190,
            "legalities": { "commander": "legal", "legacy": "legal", "vintage": "legal" }
        },
        {
            "oracle_id": "id-grapeshot",
            "name": "Grapeshot",
            "layout": "normal",
            "mana_cost": "{1}{R}",
            "cmc": 2.0,
            "colors": ["R"],
            "color_identity": ["R"],
            "type_line": "Sorcery",
            "oracle_text": "Grapeshot deals 1 damage to any target.\nStorm (When you cast this spell, copy it for each spell cast before it this turn.)",
            "keywords": ["Storm"],
            "rarity": "common",
            "set": "tsp",
            "collector_number": "160",
            "edhrec_rank": 700,
            "legalities": { "commander": "legal", "modern": "legal", "legacy": "legal", "pauper": "banned" }
        },
        // --- Cascade ---
        {
            "oracle_id": "id-maelstrom-wanderer",
            "name": "Maelstrom Wanderer",
            "layout": "normal",
            "mana_cost": "{5}{G}{U}{R}",
            "cmc": 8.0,
            "colors": ["G", "U", "R"],
            "color_identity": ["G", "U", "R"],
            "type_line": "Legendary Creature \u{2014} Elemental",
            "oracle_text": "Creatures you control have haste.\nCascade, cascade",
            "keywords": ["Cascade"],
            "power": "7",
            "toughness": "5",
            "rarity": "mythic",
            "set": "pc2",
            "collector_number": "101",
            "edhrec_rank": 290,
            "legalities": { "commander": "legal", "legacy": "legal", "vintage": "legal" }
        },
        {
            "oracle_id": "id-apex-devastator",
            "name": "Apex Devastator",
            "layout": "normal",
            "mana_cost": "{8}{G}{G}",
            "cmc": 10.0,
            "colors": ["G"],
            "color_identity": ["G"],
            "type_line": "Creature \u{2014} Chimera Hydra",
            "oracle_text": "Cascade, cascade, cascade, cascade",
            "keywords": ["Cascade"],
            "power": "10",
            "toughness": "10",
            "rarity": "mythic",
            "set": "cmr",
            "collector_number": "217",
            "edhrec_rank": 540,
            "legalities": { "commander": "legal", "legacy": "legal", "vintage": "legal" }
        },
        // --- Dredge ---
        {
            "oracle_id": "id-golgari-grave-troll",
            "name": "Golgari Grave-Troll",
            "layout": "normal",
            "mana_cost": "{4}{G}",
            "cmc": 5.0,
            "colors": ["G"],
            "color_identity": ["G"],
            "type_line": "Creature \u{2014} Skeleton Troll",
            "oracle_text": "This creature enters with a +1/+1 counter on it for each creature card in your graveyard.\n{1}, Remove a +1/+1 counter from this creature: Regenerate this creature.\nDredge 6 (If you would draw a card, you may mill six cards instead.)",
            "keywords": ["Dredge"],
            "power": "0",
            "toughness": "0",
            "rarity": "rare",
            "set": "rav",
            "collector_number": "167",
            "edhrec_rank": 880,
            "legalities": { "commander": "legal", "modern": "banned", "legacy": "legal", "vintage": "legal" }
        },
        {
            "oracle_id": "id-life-from-the-loam",
            "name": "Life from the Loam",
            "layout": "normal",
            "mana_cost": "{1}{G}",
            "cmc": 2.0,
            "colors": ["G"],
            "color_identity": ["G"],
            "type_line": "Sorcery",
            "oracle_text": "Return up to three target land cards from your graveyard to your hand.\nDredge 3 (If you would draw a card, you may mill three cards instead.)",
            "keywords": ["Dredge"],
            "rarity": "rare",
            "set": "rav",
            "collector_number": "172",
            "edhrec_rank": 380,
            "legalities": { "commander": "legal", "modern": "legal", "legacy": "legal", "vintage": "legal" }
        },
        // --- Sagas ---
        {
            "oracle_id": "id-urzas-saga",
            "name": "Urza's Saga",
            "layout": "saga",
            "mana_cost": "",
            "cmc": 0.0,
            "colors": [],
            "color_identity": [],
            "type_line": "Enchantment Land \u{2014} Urza's Saga",
            "oracle_text": "I \u{2014} Urza's Saga gains \"{T}: Add {C}.\"\nII \u{2014} Urza's Saga gains \"{2}, {T}: Create a 0/0 colorless Construct artifact creature token.\"\nIII \u{2014} Search your library for an artifact card with mana cost {0} or {1}, put it onto the battlefield, then shuffle.",
            "keywords": [],
            "rarity": "rare",
            "set": "mh2",
            "collector_number": "259",
            "edhrec_rank": 40,
            "legalities": { "commander": "legal", "modern": "legal", "legacy": "legal", "vintage": "legal" }
        },
        {
            "oracle_id": "id-eldest-reborn",
            "name": "The Eldest Reborn",
            "layout": "saga",
            "mana_cost": "{4}{B}",
            "cmc": 5.0,
            "colors": ["B"],
            "color_identity": ["B"],
            "type_line": "Enchantment \u{2014} Saga",
            "oracle_text": "I \u{2014} Each opponent sacrifices a creature or planeswalker.\nII \u{2014} Each opponent discards a card.\nIII \u{2014} Put target creature or planeswalker card from a graveyard onto the battlefield under your control.",
            "keywords": [],
            "rarity": "uncommon",
            "set": "dom",
            "collector_number": "90",
            "edhrec_rank": 1100,
            "legalities": { "commander": "legal", "modern": "legal", "pioneer": "legal" }
        },
        // --- Planeswalkers ---
        {
            "oracle_id": "id-jace-tms",
            "name": "Jace, the Mind Sculptor",
            "layout": "normal",
            "mana_cost": "{2}{U}{U}",
            "cmc": 4.0,
            "colors": ["U"],
            "color_identity": ["U"],
            "type_line": "Legendary Planeswalker \u{2014} Jace",
            "oracle_text": "+2: Look at the top card of target player's library. You may put that card on the bottom of that player's library.\n0: Draw three cards, then put two cards from your hand on top of your library in any order.\n\u{2212}1: Return target creature to its owner's hand.\n\u{2212}12: Exile all cards from target player's library, then that player shuffles their hand into their library.",
            "keywords": [],
            "loyalty": "3",
            "rarity": "mythic",
            "set": "wwk",
            "collector_number": "31",
            "edhrec_rank": 460,
            "legalities": { "commander": "legal", "modern": "legal", "legacy": "legal", "vintage": "legal" }
        },
        {
            "oracle_id": "id-teferi-hod",
            "name": "Teferi, Hero of Dominaria",
            "layout": "normal",
            "mana_cost": "{3}{W}{U}",
            "cmc": 5.0,
            "colors": ["W", "U"],
            "color_identity": ["W", "U"],
            "type_line": "Legendary Planeswalker \u{2014} Teferi",
            "oracle_text": "+1: Draw a card. At the beginning of the next end step, untap up to two lands.\n\u{2212}3: Put target nonland permanent into its owner's library third from the top.\n\u{2212}8: You get an emblem with \"Whenever you draw a card, exile target permanent an opponent controls.\"",
            "keywords": [],
            "loyalty": "4",
            "rarity": "mythic",
            "set": "dom",
            "collector_number": "207",
            "edhrec_rank": 420,
            "legalities": { "commander": "legal", "modern": "legal", "pioneer": "legal", "legacy": "legal" }
        },
        // --- DFCs / MDFCs ---
        {
            "oracle_id": "id-delver",
            "name": "Delver of Secrets // Insectile Aberration",
            "layout": "transform",
            "cmc": 1.0,
            "color_identity": ["U"],
            "keywords": ["Flying", "Transform"],
            "rarity": "common",
            "set": "isd",
            "collector_number": "51",
            "edhrec_rank": 2200,
            "legalities": { "commander": "legal", "legacy": "legal", "modern": "legal", "pauper": "legal" },
            "card_faces": [
                {
                    "name": "Delver of Secrets",
                    "mana_cost": "{U}",
                    "type_line": "Creature \u{2014} Human Wizard",
                    "oracle_text": "At the beginning of your upkeep, look at the top card of your library. You may reveal that card. If an instant or sorcery card is revealed this way, transform Delver of Secrets.",
                    "colors": ["U"],
                    "power": "1",
                    "toughness": "1"
                },
                {
                    "name": "Insectile Aberration",
                    "mana_cost": "",
                    "type_line": "Creature \u{2014} Human Insect",
                    "oracle_text": "Flying",
                    "colors": ["U"],
                    "power": "3",
                    "toughness": "2"
                }
            ]
        },
        {
            "oracle_id": "id-valki-tibalt",
            "name": "Valki, God of Lies // Tibalt, Cosmic Impostor",
            "layout": "modal_dfc",
            "cmc": 2.0,
            "color_identity": ["B", "R"],
            "keywords": [],
            "rarity": "mythic",
            "set": "khm",
            "collector_number": "114",
            "edhrec_rank": 600,
            "legalities": { "commander": "legal", "modern": "legal", "legacy": "legal", "pioneer": "legal" },
            "card_faces": [
                {
                    "name": "Valki, God of Lies",
                    "mana_cost": "{1}{B}",
                    "type_line": "Legendary Creature \u{2014} God",
                    "oracle_text": "When Valki enters, each opponent reveals their hand. For each opponent, exile a creature card they revealed this way until Valki leaves the battlefield.",
                    "colors": ["B"],
                    "power": "2",
                    "toughness": "1"
                },
                {
                    "name": "Tibalt, Cosmic Impostor",
                    "mana_cost": "{5}{B}{R}",
                    "type_line": "Legendary Planeswalker \u{2014} Tibalt",
                    "oracle_text": "+2: Exile the top card of each player's library.\n\u{2212}3: Exile target artifact or creature.\n\u{2212}8: Exile all cards from all graveyards. Add {R}{R}{R}.",
                    "colors": ["B", "R"],
                    "loyalty": "5"
                }
            ]
        },
        {
            "oracle_id": "id-sea-gate-restoration",
            "name": "Sea Gate Restoration // Sea Gate, Reborn",
            "layout": "modal_dfc",
            "cmc": 7.0,
            "color_identity": ["U"],
            "keywords": [],
            "rarity": "mythic",
            "set": "znr",
            "collector_number": "76",
            "edhrec_rank": 85,
            "legalities": { "commander": "legal", "modern": "legal", "pioneer": "legal", "legacy": "legal" },
            "card_faces": [
                {
                    "name": "Sea Gate Restoration",
                    "mana_cost": "{4}{U}{U}{U}",
                    "type_line": "Sorcery",
                    "oracle_text": "Draw cards equal to the number of cards in your hand plus one. You have no maximum hand size for the rest of the game.",
                    "colors": ["U"]
                },
                {
                    "name": "Sea Gate, Reborn",
                    "mana_cost": "",
                    "type_line": "Land",
                    "oracle_text": "As Sea Gate, Reborn enters, you may pay 3 life. If you don't, it enters tapped.\n{T}: Add {U}.",
                    "colors": []
                }
            ]
        },
        {
            "oracle_id": "id-malakir-rebirth",
            "name": "Malakir Rebirth // Malakir Mire",
            "layout": "modal_dfc",
            "cmc": 1.0,
            "color_identity": ["B"],
            "keywords": [],
            "rarity": "uncommon",
            "set": "znr",
            "collector_number": "111",
            "edhrec_rank": 60,
            "legalities": { "commander": "legal", "modern": "legal", "pioneer": "legal", "legacy": "legal" },
            "card_faces": [
                {
                    "name": "Malakir Rebirth",
                    "mana_cost": "{B}",
                    "type_line": "Instant",
                    "oracle_text": "Choose target creature. You lose 2 life. Until end of turn, that creature gains \"When this creature dies, return it to the battlefield tapped under its owner's control.\"",
                    "colors": ["B"]
                },
                {
                    "name": "Malakir Mire",
                    "mana_cost": "",
                    "type_line": "Land",
                    "oracle_text": "Malakir Mire enters tapped.\n{T}: Add {B}.",
                    "colors": []
                }
            ]
        },
        // --- Split / Adventure ---
        {
            "oracle_id": "id-fire-ice",
            "name": "Fire // Ice",
            "layout": "split",
            "cmc": 4.0,
            "color_identity": ["U", "R"],
            "keywords": [],
            "rarity": "uncommon",
            "set": "apc",
            "collector_number": "128",
            "edhrec_rank": 1500,
            "legalities": { "commander": "legal", "modern": "legal", "legacy": "legal", "pauper": "legal" },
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
                    "oracle_text": "Tap target permanent.\nDraw a card.",
                    "colors": ["U"]
                }
            ]
        },
        {
            "oracle_id": "id-bonecrusher-giant",
            "name": "Bonecrusher Giant // Stomp",
            "layout": "adventure",
            "cmc": 3.0,
            "color_identity": ["R"],
            "keywords": [],
            "rarity": "rare",
            "set": "eld",
            "collector_number": "115",
            "edhrec_rank": 1200,
            "legalities": { "commander": "legal", "modern": "legal", "pioneer": "legal", "legacy": "legal" },
            "card_faces": [
                {
                    "name": "Bonecrusher Giant",
                    "mana_cost": "{2}{R}",
                    "type_line": "Creature \u{2014} Giant",
                    "oracle_text": "Whenever Bonecrusher Giant becomes the target of a spell, Bonecrusher Giant deals 2 damage to that spell's controller.",
                    "colors": ["R"],
                    "power": "4",
                    "toughness": "3"
                },
                {
                    "name": "Stomp",
                    "mana_cost": "{1}{R}",
                    "type_line": "Instant \u{2014} Adventure",
                    "oracle_text": "Damage can't be prevented this turn. Stomp deals 2 damage to any target.",
                    "colors": ["R"]
                }
            ]
        },
        // --- Partner / Background / Companion ---
        {
            "oracle_id": "id-thrasios",
            "name": "Thrasios, Triton Hero",
            "layout": "normal",
            "mana_cost": "{G}{U}",
            "cmc": 2.0,
            "colors": ["G", "U"],
            "color_identity": ["G", "U"],
            "type_line": "Legendary Creature \u{2014} Merfolk Wizard",
            "oracle_text": "{4}: Scry 1, then reveal the top card of your library. If it's a land card, put it onto the battlefield tapped. Otherwise, draw a card.\nPartner (You can have two commanders if both have partner.)",
            "keywords": ["Partner"],
            "power": "1",
            "toughness": "3",
            "rarity": "rare",
            "set": "c16",
            "collector_number": "46",
            "edhrec_rank": 55,
            "legalities": { "commander": "legal", "legacy": "legal", "vintage": "legal" }
        },
        {
            "oracle_id": "id-tymna",
            "name": "Tymna the Weaver",
            "layout": "normal",
            "mana_cost": "{1}{W}{B}",
            "cmc": 3.0,
            "colors": ["W", "B"],
            "color_identity": ["W", "B"],
            "type_line": "Legendary Creature \u{2014} Human Cleric",
            "oracle_text": "Lifelink\nAt the beginning of your postcombat main phase, you may pay X life, where X is the number of opponents that were dealt combat damage this turn. If you do, draw X cards.\nPartner",
            "keywords": ["Lifelink", "Partner"],
            "power": "2",
            "toughness": "2",
            "rarity": "rare",
            "set": "c16",
            "collector_number": "48",
            "edhrec_rank": 45,
            "legalities": { "commander": "legal", "legacy": "legal", "vintage": "legal" }
        },
        {
            "oracle_id": "id-wilson",
            "name": "Wilson, Refined Grizzly",
            "layout": "normal",
            "mana_cost": "{1}{G}",
            "cmc": 2.0,
            "colors": ["G"],
            "color_identity": ["G"],
            "type_line": "Legendary Creature \u{2014} Bear Warrior",
            "oracle_text": "Vigilance, reach, trample\nWard {2}\nChoose a Background (You can have a Background as a second commander.)",
            "keywords": ["Vigilance", "Reach", "Trample", "Ward", "Choose a background"],
            "power": "2",
            "toughness": "2",
            "rarity": "uncommon",
            "set": "clb",
            "collector_number": "261",
            "edhrec_rank": 680,
            "legalities": { "commander": "legal", "legacy": "legal", "vintage": "legal" }
        },
        {
            "oracle_id": "id-lurrus",
            "name": "Lurrus of the Dream-Den",
            "layout": "normal",
            "mana_cost": "{1}{W/B}{W/B}",
            "cmc": 3.0,
            "colors": ["W", "B"],
            "color_identity": ["W", "B"],
            "type_line": "Legendary Creature \u{2014} Cat Nightmare",
            "oracle_text": "Companion \u{2014} Each permanent card in your starting deck has mana value 2 or less.\nLifelink",
            "keywords": ["Companion", "Lifelink"],
            "power": "3",
            "toughness": "2",
            "rarity": "rare",
            "set": "iko",
            "collector_number": "226",
            "edhrec_rank": 350,
            "legalities": { "commander": "legal", "modern": "banned", "legacy": "banned", "vintage": "legal" }
        },
        // --- Recursive Subgame ---
        {
            "oracle_id": "id-shahrazad",
            "name": "Shahrazad",
            "layout": "normal",
            "mana_cost": "{W}{W}",
            "cmc": 2.0,
            "colors": ["W"],
            "color_identity": ["W"],
            "type_line": "Sorcery",
            "oracle_text": "Players play a Magic subgame, using their libraries as their decks.",
            "keywords": [],
            "rarity": "rare",
            "set": "arn",
            "collector_number": "10",
            "reserved": true,
            "legalities": { "commander": "banned", "legacy": "banned", "vintage": "banned" }
        },
        // --- Modal Board Wipes & Interaction ---
        {
            "oracle_id": "id-farewell",
            "name": "Farewell",
            "layout": "normal",
            "mana_cost": "{4}{W}{W}",
            "cmc": 6.0,
            "colors": ["W"],
            "color_identity": ["W"],
            "type_line": "Sorcery",
            "oracle_text": "Choose one or more \u{2014}\n\u{2022} Exile all artifacts.\n\u{2022} Exile all creatures.\n\u{2022} Exile all enchantments.\n\u{2022} Exile all graveyards.",
            "keywords": [],
            "rarity": "rare",
            "set": "neo",
            "collector_number": "13",
            "edhrec_rank": 30,
            "legalities": { "commander": "legal", "pioneer": "legal", "modern": "legal", "legacy": "legal" }
        },
        {
            "oracle_id": "id-austere-command",
            "name": "Austere Command",
            "layout": "normal",
            "mana_cost": "{4}{W}{W}",
            "cmc": 6.0,
            "colors": ["W"],
            "color_identity": ["W"],
            "type_line": "Sorcery",
            "oracle_text": "Choose two \u{2014}\n\u{2022} Destroy all artifacts.\n\u{2022} Destroy all enchantments.\n\u{2022} Destroy all creatures with mana value 3 or less.\n\u{2022} Destroy all creatures with mana value 4 or greater.",
            "keywords": [],
            "rarity": "rare",
            "set": "lrw",
            "collector_number": "3",
            "edhrec_rank": 110,
            "legalities": { "commander": "legal", "modern": "legal", "legacy": "legal" }
        },
        {
            "oracle_id": "id-wrath-of-god",
            "name": "Wrath of God",
            "layout": "normal",
            "mana_cost": "{2}{W}{W}",
            "cmc": 4.0,
            "colors": ["W"],
            "color_identity": ["W"],
            "type_line": "Sorcery",
            "oracle_text": "Destroy all creatures. They can't be regenerated.",
            "keywords": [],
            "rarity": "rare",
            "set": "lea",
            "collector_number": "45",
            "edhrec_rank": 140,
            "legalities": { "commander": "legal", "modern": "legal", "legacy": "legal" }
        },
        {
            "oracle_id": "id-cyclonic-rift",
            "name": "Cyclonic Rift",
            "layout": "normal",
            "mana_cost": "{1}{U}",
            "cmc": 2.0,
            "colors": ["U"],
            "color_identity": ["U"],
            "type_line": "Instant",
            "oracle_text": "Return target nonland permanent you don't control to its owner's hand.\nOverload {6}{U} (You may cast this spell for its overload cost. If you do, change \"target\" in its text to \"each\".)",
            "keywords": ["Overload"],
            "rarity": "rare",
            "set": "rtr",
            "collector_number": "35",
            "edhrec_rank": 5,
            "legalities": { "commander": "legal", "modern": "legal", "pioneer": "legal", "legacy": "legal" }
        },
        {
            "oracle_id": "id-cryptic-command",
            "name": "Cryptic Command",
            "layout": "normal",
            "mana_cost": "{1}{U}{U}{U}",
            "cmc": 4.0,
            "colors": ["U"],
            "color_identity": ["U"],
            "type_line": "Instant",
            "oracle_text": "Choose two \u{2014}\n\u{2022} Counter target spell.\n\u{2022} Return target permanent to its owner's hand.\n\u{2022} Tap all creatures your opponents control.\n\u{2022} Draw a card.",
            "keywords": [],
            "rarity": "rare",
            "set": "lrw",
            "collector_number": "56",
            "edhrec_rank": 260,
            "legalities": { "commander": "legal", "modern": "legal", "legacy": "legal" }
        },
        // --- Ward / Hexproof / Protection ---
        {
            "oracle_id": "id-akroma",
            "name": "Akroma, Angel of Wrath",
            "layout": "normal",
            "mana_cost": "{5}{W}{W}{W}",
            "cmc": 8.0,
            "colors": ["W"],
            "color_identity": ["W"],
            "type_line": "Legendary Creature \u{2014} Angel",
            "oracle_text": "Flying, first strike, vigilance, trample, haste, protection from black and from red",
            "keywords": ["Flying", "First strike", "Vigilance", "Trample", "Haste", "Protection"],
            "power": "6",
            "toughness": "6",
            "rarity": "mythic",
            "set": "lgn",
            "collector_number": "1",
            "edhrec_rank": 980,
            "legalities": { "commander": "legal", "modern": "legal", "legacy": "legal" }
        },
        {
            "oracle_id": "id-swiftfoot-boots",
            "name": "Swiftfoot Boots",
            "layout": "normal",
            "mana_cost": "{2}",
            "cmc": 2.0,
            "colors": [],
            "color_identity": [],
            "type_line": "Artifact \u{2014} Equipment",
            "oracle_text": "Equipped creature has hexproof and haste.\nEquip {1}",
            "keywords": ["Equip"],
            "rarity": "uncommon",
            "set": "m12",
            "collector_number": "219",
            "edhrec_rank": 8,
            "legalities": { "commander": "legal", "modern": "legal", "legacy": "legal" }
        },
        {
            "oracle_id": "id-lightning-greaves",
            "name": "Lightning Greaves",
            "layout": "normal",
            "mana_cost": "{2}",
            "cmc": 2.0,
            "colors": [],
            "color_identity": [],
            "type_line": "Artifact \u{2014} Equipment",
            "oracle_text": "Equipped creature has haste and shroud.\nEquip {0}",
            "keywords": ["Equip"],
            "rarity": "uncommon",
            "set": "mrd",
            "collector_number": "199",
            "edhrec_rank": 10,
            "legalities": { "commander": "legal", "modern": "legal", "legacy": "legal" }
        },
        // --- Fast Mana ---
        {
            "oracle_id": "id-sol-ring",
            "name": "Sol Ring",
            "layout": "normal",
            "mana_cost": "{1}",
            "cmc": 1.0,
            "colors": [],
            "color_identity": [],
            "type_line": "Artifact",
            "oracle_text": "{T}: Add {C}{C}.",
            "keywords": [],
            "rarity": "uncommon",
            "set": "lea",
            "collector_number": "269",
            "edhrec_rank": 1,
            "legalities": { "commander": "legal", "legacy": "banned", "vintage": "restricted" }
        },
        {
            "oracle_id": "id-mana-crypt",
            "name": "Mana Crypt",
            "layout": "normal",
            "mana_cost": "{0}",
            "cmc": 0.0,
            "colors": [],
            "color_identity": [],
            "type_line": "Artifact",
            "oracle_text": "At the beginning of your upkeep, flip a coin. If you lose the flip, Mana Crypt deals 3 damage to you.\n{T}: Add {C}{C}.",
            "keywords": [],
            "rarity": "mythic",
            "set": "ema",
            "collector_number": "225",
            "edhrec_rank": 25,
            "legalities": { "commander": "banned", "legacy": "banned", "vintage": "restricted" }
        },
        {
            "oracle_id": "id-ancient-tomb",
            "name": "Ancient Tomb",
            "layout": "normal",
            "mana_cost": "",
            "cmc": 0.0,
            "colors": [],
            "color_identity": [],
            "type_line": "Land",
            "oracle_text": "{T}: Add {C}{C}. Ancient Tomb deals 2 damage to you.",
            "keywords": [],
            "rarity": "uncommon",
            "set": "tmp",
            "collector_number": "315",
            "edhrec_rank": 35,
            "legalities": { "commander": "legal", "legacy": "legal", "vintage": "legal" }
        },
        {
            "oracle_id": "id-black-lotus",
            "name": "Black Lotus",
            "layout": "normal",
            "mana_cost": "{0}",
            "cmc": 0.0,
            "colors": [],
            "color_identity": [],
            "type_line": "Artifact",
            "oracle_text": "{T}, Sacrifice Black Lotus: Add three mana of any one color.",
            "keywords": [],
            "rarity": "rare",
            "set": "lea",
            "collector_number": "232",
            "reserved": true,
            "legalities": { "commander": "banned", "legacy": "banned", "vintage": "restricted" }
        },
        // --- Fetchlands / Shocklands ---
        {
            "oracle_id": "id-polluted-delta",
            "name": "Polluted Delta",
            "layout": "normal",
            "mana_cost": "",
            "cmc": 0.0,
            "colors": [],
            "color_identity": [],
            "type_line": "Land",
            "oracle_text": "{T}, Pay 1 life, Sacrifice Polluted Delta: Search your library for an Island or Swamp card, put it onto the battlefield, then shuffle.",
            "keywords": [],
            "rarity": "rare",
            "set": "ons",
            "collector_number": "321",
            "edhrec_rank": 22,
            "legalities": { "commander": "legal", "modern": "legal", "legacy": "legal", "vintage": "legal" }
        },
        {
            "oracle_id": "id-flooded-strand",
            "name": "Flooded Strand",
            "layout": "normal",
            "mana_cost": "",
            "cmc": 0.0,
            "colors": [],
            "color_identity": [],
            "type_line": "Land",
            "oracle_text": "{T}, Pay 1 life, Sacrifice Flooded Strand: Search your library for a Plains or Island card, put it onto the battlefield, then shuffle.",
            "keywords": [],
            "rarity": "rare",
            "set": "ons",
            "collector_number": "316",
            "edhrec_rank": 21,
            "legalities": { "commander": "legal", "modern": "legal", "legacy": "legal", "vintage": "legal" }
        },
        {
            "oracle_id": "id-watery-grave",
            "name": "Watery Grave",
            "layout": "normal",
            "mana_cost": "",
            "cmc": 0.0,
            "colors": [],
            "color_identity": ["U", "B"],
            "type_line": "Land \u{2014} Island Swamp",
            "oracle_text": "({T}: Add {U} or {B}.)\nAs Watery Grave enters, you may pay 2 life. If you don't, it enters tapped.",
            "keywords": [],
            "rarity": "rare",
            "set": "rav",
            "collector_number": "286",
            "edhrec_rank": 16,
            "legalities": { "commander": "legal", "modern": "legal", "pioneer": "legal", "legacy": "legal" }
        },
        {
            "oracle_id": "id-steam-vents",
            "name": "Steam Vents",
            "layout": "normal",
            "mana_cost": "",
            "cmc": 0.0,
            "colors": [],
            "color_identity": ["U", "R"],
            "type_line": "Land \u{2014} Island Mountain",
            "oracle_text": "({T}: Add {U} or {R}.)\nAs Steam Vents enters, you may pay 2 life. If you don't, it enters tapped.",
            "keywords": [],
            "rarity": "rare",
            "set": "gpt",
            "collector_number": "164",
            "edhrec_rank": 14,
            "legalities": { "commander": "legal", "modern": "legal", "pioneer": "legal", "legacy": "legal" }
        },
        // --- Core Staples ---
        {
            "oracle_id": "id-counterspell",
            "name": "Counterspell",
            "layout": "normal",
            "mana_cost": "{U}{U}",
            "cmc": 2.0,
            "colors": ["U"],
            "color_identity": ["U"],
            "type_line": "Instant",
            "oracle_text": "Counter target spell.",
            "keywords": [],
            "rarity": "common",
            "set": "lea",
            "collector_number": "54",
            "edhrec_rank": 6,
            "legalities": { "commander": "legal", "modern": "legal", "legacy": "legal", "pauper": "legal" }
        },
        {
            "oracle_id": "id-demonic-tutor",
            "name": "Demonic Tutor",
            "layout": "normal",
            "mana_cost": "{1}{B}",
            "cmc": 2.0,
            "colors": ["B"],
            "color_identity": ["B"],
            "type_line": "Sorcery",
            "oracle_text": "Search your library for a card, put that card into your hand, then shuffle.",
            "keywords": [],
            "rarity": "uncommon",
            "set": "lea",
            "collector_number": "104",
            "edhrec_rank": 12,
            "legalities": { "commander": "legal", "legacy": "banned", "vintage": "restricted" }
        },
        {
            "oracle_id": "id-swords-to-plowshares",
            "name": "Swords to Plowshares",
            "layout": "normal",
            "mana_cost": "{W}",
            "cmc": 1.0,
            "colors": ["W"],
            "color_identity": ["W"],
            "type_line": "Instant",
            "oracle_text": "Exile target creature. Its controller gains life equal to its power.",
            "keywords": [],
            "rarity": "uncommon",
            "set": "lea",
            "collector_number": "41",
            "edhrec_rank": 2,
            "legalities": { "commander": "legal", "legacy": "legal", "vintage": "legal" }
        },
        {
            "oracle_id": "id-lightning-bolt",
            "name": "Lightning Bolt",
            "layout": "normal",
            "mana_cost": "{R}",
            "cmc": 1.0,
            "colors": ["R"],
            "color_identity": ["R"],
            "type_line": "Instant",
            "oracle_text": "Lightning Bolt deals 3 damage to any target.",
            "keywords": [],
            "rarity": "common",
            "set": "lea",
            "collector_number": "161",
            "edhrec_rank": 19,
            "legalities": { "commander": "legal", "modern": "legal", "legacy": "legal", "pauper": "legal" }
        },
        {
            "oracle_id": "id-craterhoof",
            "name": "Craterhoof Behemoth",
            "layout": "normal",
            "mana_cost": "{5}{G}{G}{G}",
            "cmc": 8.0,
            "colors": ["G"],
            "color_identity": ["G"],
            "type_line": "Creature \u{2014} Beast",
            "oracle_text": "Haste\nWhen Craterhoof Behemoth enters, creatures you control gain trample and get +X/+X until end of turn, where X is the number of creatures you control.",
            "keywords": ["Haste"],
            "power": "5",
            "toughness": "5",
            "rarity": "mythic",
            "set": "avr",
            "collector_number": "172",
            "edhrec_rank": 100,
            "legalities": { "commander": "legal", "modern": "legal", "legacy": "legal" }
        },
        {
            "oracle_id": "id-scute-swarm",
            "name": "Scute Swarm",
            "layout": "normal",
            "mana_cost": "{2}{G}",
            "cmc": 3.0,
            "colors": ["G"],
            "color_identity": ["G"],
            "type_line": "Creature \u{2014} Insect",
            "oracle_text": "Landfall \u{2014} Whenever a land you control enters, create a 1/1 green Insect creature token.",
            "keywords": ["Landfall"],
            "power": "1",
            "toughness": "1",
            "rarity": "rare",
            "set": "znr",
            "collector_number": "203",
            "edhrec_rank": 90,
            "legalities": { "commander": "legal", "modern": "legal", "pioneer": "legal", "legacy": "legal" }
        },
        // Non-playable token & duplicate printing to verify ingest filtering and deduplication
        {
            "oracle_id": "id-treasure-token",
            "name": "Treasure",
            "layout": "token",
            "mana_cost": "",
            "cmc": 0.0,
            "colors": [],
            "color_identity": [],
            "type_line": "Token Artifact \u{2014} Treasure",
            "oracle_text": "{T}, Sacrifice this artifact: Add one mana of any color.",
            "keywords": [],
            "rarity": "common",
            "set": "xln",
            "collector_number": "T1",
            "legalities": {}
        },
        {
            "oracle_id": "id-sol-ring-dup",
            "name": "Sol Ring",
            "layout": "normal",
            "mana_cost": "{1}",
            "cmc": 1.0,
            "colors": [],
            "color_identity": [],
            "type_line": "Artifact",
            "oracle_text": "{T}: Add {C}{C}.",
            "keywords": [],
            "rarity": "uncommon",
            "set": "c21",
            "collector_number": "263",
            "legalities": { "commander": "legal" }
        }
    ])
    .to_string()
}

fn mtgjson_atomic_fixture() -> String {
    serde_json::json!({
        "data": {
            "Fire // Ice": [
                {
                    "name": "Fire // Ice",
                    "faceName": "Fire",
                    "layout": "split",
                    "manaCost": "{1}{R}",
                    "manaValue": 4.0,
                    "colors": ["R"],
                    "colorIdentity": ["R", "U"],
                    "type": "Instant",
                    "text": "Fire deals 2 damage divided as you choose among one or two targets.",
                    "rarity": "uncommon",
                    "firstPrinting": "APC",
                    "legalities": { "commander": "Legal", "modern": "Legal", "pauper": "Legal" }
                },
                {
                    "name": "Fire // Ice",
                    "faceName": "Ice",
                    "layout": "split",
                    "manaCost": "{1}{U}",
                    "manaValue": 4.0,
                    "colors": ["U"],
                    "colorIdentity": ["R", "U"],
                    "type": "Instant",
                    "text": "Tap target permanent.\nDraw a card.",
                    "rarity": "uncommon",
                    "firstPrinting": "APC",
                    "legalities": { "commander": "Legal", "modern": "Legal", "pauper": "Legal" }
                }
            ],
            "Shahrazad": [
                {
                    "name": "Shahrazad",
                    "layout": "normal",
                    "manaCost": "{W}{W}",
                    "manaValue": 2.0,
                    "colors": ["W"],
                    "colorIdentity": ["W"],
                    "type": "Sorcery",
                    "text": "Players play a Magic subgame, using their libraries as their decks.",
                    "rarity": "rare",
                    "firstPrinting": "ARN",
                    "isReserved": true,
                    "legalities": { "commander": "Banned", "legacy": "Banned", "vintage": "Banned" }
                }
            ],
            "Construct Token": [
                {
                    "name": "Construct",
                    "layout": "token",
                    "type": "Token Artifact Creature \u{2014} Construct",
                    "text": "This creature gets +1/+1 for each artifact you control.",
                    "rarity": "common"
                }
            ]
        }
    })
    .to_string()
}

fn to_oracle_input(rec: &BulkCardRecord) -> OracleCardInput {
    OracleCardInput {
        name: rec.name.clone(),
        mana_cost: rec.mana_cost.clone(),
        type_line: rec.type_line.clone(),
        oracle_text: rec.oracle_text.clone(),
        power: rec.power.clone(),
        toughness: rec.toughness.clone(),
        loyalty: rec.loyalty.clone(),
    }
}

#[test]
fn qa_full_catalog_scryfall_and_mtgjson_oracle_synthesis_coverage() {
    let scryfall_json = scryfall_archetype_fixture();
    let scryfall_res = ingest_scryfall_json(&scryfall_json).expect("ingest scryfall fixture");
    assert_eq!(scryfall_res.stats.skipped_non_playable, 1);
    assert_eq!(scryfall_res.stats.skipped_duplicates, 1);
    assert!(
        scryfall_res.records.len() >= 48,
        "expected >= 48 archetype cards, got {}",
        scryfall_res.records.len()
    );
    assert!(scryfall_res.stats.multi_face_cards >= 6);

    let mtgjson_res =
        ingest_mtgjson_atomic(&mtgjson_atomic_fixture()).expect("ingest mtgjson fixture");
    assert_eq!(mtgjson_res.stats.skipped_non_playable, 1);
    assert_eq!(mtgjson_res.stats.ingested_cards, 2);

    let index = CardDbIndex::from_records(scryfall_res.records);
    assert!(index.lookup("Insectile Aberration").is_some());
    assert!(index.lookup("Stomp").is_some());
    assert!(index.lookup("Fire").is_some());
    assert!(index.lookup("Ice").is_some());
    assert!(index.lookup("Tibalt, Cosmic Impostor").is_some());

    // Round-trip compact JSONL index without losing any record.
    let jsonl = index.to_jsonl().expect("serialize JSONL");
    let reloaded = CardDbIndex::from_jsonl(&jsonl).expect("reload JSONL");
    assert_eq!(reloaded.len(), index.len());

    // Synthesize EVERY ingested card (full card oracle_text).
    let oracle_inputs: Vec<OracleCardInput> =
        reloaded.records().iter().map(to_oracle_input).collect();
    let report1 = synthesize_batch_report(&oracle_inputs);
    let report2 = synthesize_batch_report(&oracle_inputs);

    assert_eq!(report1.total_cards, reloaded.len());
    assert_eq!(report1.batch_digest, report2.batch_digest);
    assert_eq!(report1.mechanic_histogram, report2.mechanic_histogram);
    assert_ne!(report1.batch_digest, 0);
    assert!(
        report1.coverage_bps >= 9000,
        "expected coverage_bps >= 9000, got {} (full={}, partial={}, fallback={}, diags={:?})",
        report1.coverage_bps,
        report1.fully_compiled_count,
        report1.partially_compiled_count,
        report1.fallback_count,
        report1.unsupported_diagnostics
    );

    // Spot-check key archetype IR outputs across the catalog.
    let synth = OracleAbilitySynthesizer::new();
    let shahrazad = synth.synthesize(&to_oracle_input(index.lookup("Shahrazad").unwrap()));
    assert_eq!(shahrazad.grade, CompilationGrade::Full);
    assert!(
        shahrazad
            .spell_effects
            .contains(&AtomicEffect::StartSubgame)
    );

    let farewell = synth.synthesize(&to_oracle_input(index.lookup("Farewell").unwrap()));
    assert_eq!(farewell.grade, CompilationGrade::Full);
    assert_eq!(farewell.modals.len(), 1);
    assert_eq!(farewell.modals[0].modes.len(), 4);
    assert!(
        farewell.modals[0]
            .modes
            .iter()
            .all(|m| m.effects.iter().any(|e| matches!(
                e,
                AtomicEffect::BoardWipe {
                    action: WipeAction::Exile,
                    ..
                }
            )))
    );

    let jace = synth.synthesize(&to_oracle_input(
        index.lookup("Jace, the Mind Sculptor").unwrap(),
    ));
    assert_eq!(jace.grade, CompilationGrade::Full);
    assert_eq!(jace.activated.len(), 4);

    let saga = synth.synthesize(&to_oracle_input(index.lookup("Urza's Saga").unwrap()));
    assert_eq!(saga.grade, CompilationGrade::Full);
    assert_eq!(saga.saga_chapters.len(), 3);

    let delver = index.lookup("Delver of Secrets").unwrap();
    assert_eq!(delver.layout, CardLayout::Transform);
    let delver_ir = synth.synthesize(&to_oracle_input(delver));
    assert!(delver_ir.keywords.contains(&KeywordAbility::Flying));
    assert!(
        delver_ir
            .triggers
            .iter()
            .any(|t| t.event == TriggerEvent::Upkeep)
    );

    let grave = synth.synthesize(&to_oracle_input(index.lookup("Watery Grave").unwrap()));
    assert_eq!(grave.grade, CompilationGrade::Full);
    assert!(
        grave
            .replacements
            .contains(&ReplacementEffectIr::EntersTapped)
    );

    let wanderer = synth.synthesize(&to_oracle_input(
        index.lookup("Maelstrom Wanderer").unwrap(),
    ));
    assert_eq!(wanderer.grade, CompilationGrade::Full);
    assert_eq!(
        wanderer
            .keywords
            .iter()
            .filter(|k| matches!(k, KeywordAbility::Cascade))
            .count(),
        2
    );

    let wilson = synth.synthesize(&to_oracle_input(
        index.lookup("Wilson, Refined Grizzly").unwrap(),
    ));
    assert!(wilson.keywords.contains(&KeywordAbility::ChooseABackground));
    assert!(
        wilson
            .keywords
            .contains(&KeywordAbility::Ward("{2}".to_owned()))
    );

    let lurrus = synth.synthesize(&to_oracle_input(
        index.lookup("Lurrus of the Dream-Den").unwrap(),
    ));
    assert!(
        lurrus
            .keywords
            .iter()
            .any(|k| matches!(k, KeywordAbility::Companion(_)))
    );

    let delta = synth.synthesize(&to_oracle_input(index.lookup("Polluted Delta").unwrap()));
    assert_eq!(delta.grade, CompilationGrade::Full);
    assert!(delta.activated[0].effects.iter().any(|e| matches!(
        e,
        AtomicEffect::SearchLibrary {
            destination,
            shuffle: true,
            ..
        } if destination == "battlefield"
    )));

    let sol_ring = synth.synthesize(&to_oracle_input(index.lookup("Sol Ring").unwrap()));
    assert_eq!(sol_ring.grade, CompilationGrade::Full);
    assert!(sol_ring.activated[0].is_mana_ability);

    let rift = synth.synthesize(&to_oracle_input(index.lookup("Cyclonic Rift").unwrap()));
    assert!(rift.has_alternate_cost);
    assert!(
        rift.keywords
            .contains(&KeywordAbility::Overload("{6}{U}".to_owned()))
    );

    let rhystic = synth.synthesize(&to_oracle_input(index.lookup("Rhystic Study").unwrap()));
    assert!(rhystic.triggers[0].effects.iter().any(|e| matches!(
        e,
        AtomicEffect::DrawCards {
            count: EffectAmount::Fixed(1),
            ..
        }
    )));
    assert_eq!(
        index
            .lookup("Black Lotus")
            .unwrap()
            .legalities
            .get(FormatId::Commander),
        Some(LegalityStatus::Banned)
    );
}

#[test]
fn qa_scryfall_to_ruleset_engine_legality_bridge() {
    let index = CardDbIndex::from_scryfall_json(&scryfall_archetype_fixture())
        .expect("build index from scryfall fixture");
    let entries = index.to_ruleset_catalog_entries();
    assert_eq!(entries.len(), index.len());
    let catalog = index.to_card_catalog_snapshot();

    // Verify Commander legality checks across the bridged catalog.
    let commander_base = builtin_ruleset(FormatId::Commander);
    let commander = EffectiveRuleset::from_base(commander_base.clone());
    let thrasios_id = index
        .lookup("Thrasios, Triton Hero")
        .unwrap()
        .color_identity;

    let sol_ring_check = is_card_legal_in_ruleset("Sol Ring", thrasios_id, &commander, &catalog);
    assert!(sol_ring_check.is_legal);
    assert_eq!(sol_ring_check.status, CardLegalityStatus::Legal);
    assert_eq!(sol_ring_check.max_copies, Some(1));

    let lotus_check = is_card_legal_in_ruleset("Black Lotus", thrasios_id, &commander, &catalog);
    assert!(!lotus_check.is_legal);
    assert_eq!(lotus_check.status, CardLegalityStatus::Banned);

    let shahrazad_check = is_card_legal_in_ruleset("Shahrazad", thrasios_id, &commander, &catalog);
    assert!(!shahrazad_check.is_legal);
    assert_eq!(shahrazad_check.status, CardLegalityStatus::Banned);

    // Outside Thrasios (UG) color identity must be rejected.
    let bolt_check = is_card_legal_in_ruleset("Lightning Bolt", thrasios_id, &commander, &catalog);
    assert!(!bolt_check.is_legal);
    assert_eq!(
        bolt_check.status,
        CardLegalityStatus::ColorIdentityViolation
    );

    // Rule-0 override unbanning Shahrazad & house-banning Rhystic Study.
    let mut ov = LobbyRulesetOverride::none();
    ov.unbanned_cards.insert("Shahrazad".to_owned());
    ov.house_banned_cards.insert("Rhystic Study".to_owned());
    let rule0 = apply_ruleset_override(&commander_base, &ov, 0, 0).expect("apply rule-0 override");

    let unbanned_wrong_color = is_card_legal_in_ruleset("Shahrazad", thrasios_id, &rule0, &catalog);
    assert!(!unbanned_wrong_color.is_legal);
    assert_eq!(
        unbanned_wrong_color.status,
        CardLegalityStatus::ColorIdentityViolation
    );

    let akroma_id = index
        .lookup("Akroma, Angel of Wrath")
        .unwrap()
        .color_identity;
    let unbanned = is_card_legal_in_ruleset("Shahrazad", akroma_id, &rule0, &catalog);
    assert!(unbanned.is_legal);
    assert_eq!(unbanned.rule0_badge, CardRule0Badge::UnbannedByRule0);

    let house_banned = is_card_legal_in_ruleset("Rhystic Study", thrasios_id, &rule0, &catalog);
    assert!(!house_banned.is_legal);
    assert_eq!(house_banned.status, CardLegalityStatus::HouseBanned);

    // Vintage restricted check for Black Lotus & Sol Ring.
    let vintage = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Vintage));
    let vintage_lotus = is_card_legal_in_ruleset(
        "Black Lotus",
        index.lookup("Sol Ring").unwrap().color_identity,
        &vintage,
        &catalog,
    );
    assert!(vintage_lotus.is_legal);
    assert_eq!(vintage_lotus.status, CardLegalityStatus::Restricted);
    assert_eq!(vintage_lotus.max_copies, Some(1));
}

#[test]
fn qa_art_audio_pipeline_materials_wildfire_licensing_and_lfs() {
    let mirror = LocalMirrorManifest::sample_offline_catalog();
    assert!(mirror.entries.len() >= 12);

    // 1. Procedural anisotropic foil + translucent sheer/fishnet hosiery material recipes.
    let sheer_recipe = build_card_material_recipe(CardMaterialInput {
        card_id: "hsr.stelle.preservation_lance".to_owned(),
        card_name: "Stelle, Lance of Preservation".to_owned(),
        frame_kind: FrameKind::Mono(ManaColor::Red),
        foil_treatment: FoilTreatment::AnisotropicHolographic,
        hosiery_style: HosieryStyle::SheerBlack20D,
        art_asset_id: "art.astral.stelle.preservation".to_owned(),
        portrait_asset_id: "portrait.stelle.deadpan".to_owned(),
        emissive_pulse_hz: 0.75,
    });
    assert!(sheer_recipe.foil_params.anisotropy > 0.7);
    assert!(sheer_recipe.foil_params.grating_pitch_nm > 0.0);
    assert_eq!(sheer_recipe.hosiery_binding.denier, 20);
    assert!(sheer_recipe.hosiery_binding.fresnel_opacity_boost > 0.5);
    assert!(!sheer_recipe.hosiery_binding.two_sided);

    let fishnet_recipe = build_card_material_recipe(CardMaterialInput {
        card_id: "hsr.cocolia.mother_of_deception".to_owned(),
        card_name: "Cocolia, Mother of Deception".to_owned(),
        frame_kind: FrameKind::Multicolor(vec![
            ManaColor::White,
            ManaColor::Blue,
            ManaColor::Black,
        ]),
        foil_treatment: FoilTreatment::PathPrismatic,
        hosiery_style: HosieryStyle::FishnetMicro,
        art_asset_id: "art.belobog.cocolia.phase2".to_owned(),
        portrait_asset_id: "portrait.cocolia.mother_of_deception".to_owned(),
        emissive_pulse_hz: 1.25,
    });
    assert!(fishnet_recipe.hosiery_binding.two_sided);
    assert!(fishnet_recipe.hosiery_binding.grid_line_width > 0.0);
    assert!(fishnet_recipe.hosiery_binding.alpha_mask_asset_id.is_some());

    // 2. Belobog Cocolia Wildfire Phase 1 -> Phase 2 stem crossfade.
    let non_comm = canonical_belobog_cocolia_bundle(DistributionProfile::NonCommercial)
        .expect("non-commercial Belobog bundle");
    assert_eq!(non_comm.fallback_count, 0);
    assert_eq!(non_comm.stem_crossfades.len(), 1);
    let xfade = &non_comm.stem_crossfades[0];
    assert_eq!(
        xfade.trigger,
        AudioTriggerKind::BossPhaseTransition {
            from_phase: 1,
            to_phase: 2,
            motif: "wildfire_vocal_drop".to_owned(),
        }
    );
    assert!(xfade.beat_sync_quantize);
    assert!(xfade.vocal_drop_offset_ms.is_some());
    assert!(xfade.to_stems.iter().any(|s| s.bus == StemBus::MusicVocal));

    // 3. Commercial voice licensing gate reroutes cloned voices and fails closed without fallback.
    let comm = canonical_belobog_cocolia_bundle(DistributionProfile::Commercial)
        .expect("commercial Belobog bundle falls back cleanly");
    assert!(comm.fallback_count >= 2);
    for cue in &comm.voice_cues {
        assert!(!cue.non_commercial_only);
        if cue.requested_engine == VoiceEngine::WikiOggClone {
            assert!(cue.fallback_applied);
            assert_eq!(cue.effective_engine, VoiceEngine::CanonicalNarratorFallback);
            assert_eq!(cue.effective_voice_id, CANONICAL_NARRATOR_VOICE_ID);
            assert!(cue.effective_design_prompt.is_some());
            assert!(cue.asset_id.is_none());
        }
    }

    let missing_fallback = VoiceLicenseSpec {
        speaker_id: "cocolia".to_owned(),
        engine: VoiceEngine::WikiOggClone,
        non_commercial_only: true,
        omni_voice_design_prompt: None,
        fallback_voice_id: Some(CANONICAL_NARRATOR_VOICE_ID.to_owned()),
        sample_rate_hz: 24_000,
    };
    let blocked = route_voice_cue(
        VoiceCueRequest {
            cue_id: "vo.blocked".to_owned(),
            trigger: AudioTriggerKind::NarratorLine,
            text: "Should fail closed.".to_owned(),
            non_verbal_tags: vec![],
            asset_id: None,
        },
        &missing_fallback,
        DistributionProfile::Commercial,
    );
    assert!(matches!(
        blocked,
        Err(AssetPipelineError::CommercialVoiceBlocked { .. })
    ));

    // 4. End-to-end CardAssetPipeline bundle assembly + deterministic Git-LFS pointer manifest.
    let pipeline = CardAssetPipeline::new(
        mirror.clone(),
        MirrorResolutionMode::ProceduralFallback,
        DistributionProfile::Commercial,
    );
    let bundle = pipeline
        .build_card_bundle(
            CardMaterialInput {
                card_id: "hsr.cocolia.mother_of_deception".to_owned(),
                card_name: "Cocolia, Mother of Deception".to_owned(),
                frame_kind: FrameKind::Multicolor(vec![ManaColor::White, ManaColor::Blue]),
                foil_treatment: FoilTreatment::StellarGoldEtched,
                hosiery_style: HosieryStyle::LaceTrimSheer,
                art_asset_id: "art.belobog.cocolia.phase2".to_owned(),
                portrait_asset_id: "portrait.missing.fallback_test".to_owned(),
                emissive_pulse_hz: 1.0,
            },
            AudioCueBundle {
                bundle_id: comm.bundle_id.clone(),
                encounter_key: comm.encounter_key.clone(),
                distribution_profile: comm.distribution_profile,
                stem_crossfades: comm.stem_crossfades.clone(),
                voice_cues: comm.voice_cues.clone(),
                fallback_count: comm.fallback_count,
                ducking_floor_db: comm.ducking_floor_db,
            },
        )
        .expect("build card asset bundle");
    assert!(matches!(
        bundle.art_resolution,
        ResolvedMirrorAsset::Found { .. }
    ));
    assert!(matches!(
        bundle.portrait_resolution,
        ResolvedMirrorAsset::Fallback { .. }
    ));

    let lfs1 = generate_git_lfs_manifest(&mirror, 1_024);
    let lfs2 = generate_git_lfs_manifest(&mirror, 1_024);
    assert_eq!(lfs1, lfs2);
    assert_eq!(lfs1.render_gitattributes(), lfs2.render_gitattributes());
    assert!(!lfs1.pointers.is_empty());
    assert!(!lfs1.packs.is_empty());
    assert!(lfs1.pointers.iter().all(|p| {
        let body = p.format_pointer_file();
        body.contains("oid sha256:") && body.contains("size ")
    }));
    // Verify fail-closed mode errors on missing asset.
    assert!(matches!(
        mirror.resolve(
            "art.definitely.missing",
            AssetKind::CardArtCg,
            None,
            MirrorResolutionMode::FailClosed,
            None,
        ),
        Err(AssetPipelineError::MissingOfflineAsset { .. })
    ));
}

#[test]
fn qa_adversarial_oracle_parser_fuzz_zero_panics() {
    let deep_nested = format!("{}reminder text{}", "(".repeat(2_000), ")".repeat(2_000));
    let unmatched_open = format!("Flying {} haste", "(".repeat(500));
    let unmatched_close = format!("{} Flying", ")".repeat(500));
    let giant_line = "Draw a card. ".repeat(1_000);
    let repeated_colons = ":".repeat(512);
    let repeated_bullets = "\u{2022} \n- \n* \n".repeat(128);
    let weird_unicode = "\u{65e5}\u{672c}\u{8a9e}\u{306e}\u{30c6}\u{30b9}\u{30c8}\n\u{202E}ward\u{2014}\u{4e2d}\n\u{1f600}\u{1f600}\u{1f600}\u{1f600}\u{1f600}\n\u{00e9}\u{00e9}\u{00e9}\u{00e9}\u{00e9}\u{00e9}\u{00e9}\u{00e9}\n\u{2212}\u{2212}\u{2013}\u{2019}\0\r\n";

    let inputs = vec![
        ("", "", ""),
        ("   ", "   ", "   \n\t\r\n  "),
        ("Nested", "Creature", deep_nested.as_str()),
        ("Open", "Creature", unmatched_open.as_str()),
        ("Close", "Creature", unmatched_close.as_str()),
        ("Giant", "Sorcery", giant_line.as_str()),
        ("Colons", "Artifact", repeated_colons.as_str()),
        ("Bullets", "Instant", repeated_bullets.as_str()),
        (
            "Unicode, \u{30c6}\u{30b9}\u{30c8}",
            "Enchantment \u{2014} \u{1f600}",
            weird_unicode,
        ),
        (
            "BadModal",
            "Sorcery",
            "Choose one \u{2014}\nChoose two \u{2014}\nChoose three \u{2014}",
        ),
        (
            "BadSaga",
            "Enchantment \u{2014} Saga",
            "I \u{2014}\n \u{2014} empty\nIIIIIIIII \u{2014} foo\nI, II, III, IV, V, VI, VII \u{2014} ",
        ),
        (
            "BadLoyalty",
            "Planeswalker",
            "+: draw\n-: exile\n+999999999999999999999999999: win\n-999999999999999999999999999: lose",
        ),
        (
            "BadCost",
            "Artifact",
            "{}{}{{{}}}: Add {{{}}}.\nPay life: \nDiscard : \nExile graveyard: ",
        ),
        ("BadSplit", "Creature // Land", "//\n//\n//\n"),
    ];

    let synth = OracleAbilitySynthesizer::new();
    for (name, type_line, oracle) in inputs {
        let _ = strip_reminder_text(oracle);
        let _ = normalize_oracle_text(name, oracle);
        let ir = synth.synthesize(&OracleCardInput::new(name, type_line, oracle));
        let json = serde_json::to_string(&ir).expect("IR must serialize cleanly");
        let _round: ef_oracle_ability_synthesizer::CompiledAbilityIr =
            serde_json::from_str(&json).expect("IR must deserialize cleanly");
    }

    // Directly fuzz `parse_single_keyword` with multi-byte UTF-8 crossing ASCII prefix lengths.
    let keyword_fuzz = [
        "",
        "ward\u{2014}\u{4e2d}",
        "\u{1f600}\u{1f600}",
        "\u{1f600}\u{1f600}\u{1f600}\u{1f600}",
        "\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}\u{4e2d}",
        "\u{00e9}\u{00e9}\u{00e9}\u{00e9}\u{00e9}\u{00e9}\u{00e9}\u{00e9}",
        "protection from ",
        "partner with ",
        "companion \u{2014} ",
        "dredge 999999999999999999999",
        "crew -1",
        "toxic abc",
        "annihilator ",
        "kicker \u{2014} \u{1f600}",
        "flashback\u{2014}\u{00e9}",
        "cycling\u{2014}\u{4e2d}",
        "equip\u{2014}\u{1f680}",
    ];
    for kw in keyword_fuzz {
        let _ = parse_single_keyword(kw);
    }

    // Deterministic sweep across pseudo-random Unicode/punctuation combinations.
    let alphabet = [
        "(",
        ")",
        "{",
        "}",
        ":",
        ";",
        ",",
        ".",
        "\u{2014}",
        "\u{2212}",
        "\u{2022}",
        "\n",
        " ",
        "a",
        "\u{00e9}",
        "\u{4e2d}",
        "\u{1f600}",
        "Add ",
        "Whenever ",
        "Choose one \u{2014} ",
        "I \u{2014} ",
        "ward\u{2014}",
        "dredge ",
        "\0",
    ];
    let mut state: u64 = 0x5EED_CAFE_BABE_1234;
    for i in 0..200 {
        let mut text = String::new();
        for _ in 0..16 {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let idx = (state >> 33) as usize % alphabet.len();
            text.push_str(alphabet[idx]);
        }
        let _ = parse_single_keyword(&text);
        let _ = synth.synthesize(&OracleCardInput::new(format!("Fuzz {i}"), "Artifact", text));
    }
}
