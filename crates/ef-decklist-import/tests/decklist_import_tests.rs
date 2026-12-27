use ef_decklist_import::{
    DeckSection, DecklistFormat, ImportError, detect_format, export_decklist, import_decklist,
    normalize_card_name, showcase_import_report,
};

#[test]
fn test_01_moxfield_text_all_sections_foil_etched_tags() {
    let input = "\
Name: Atraxa Superfriends
COMMANDER:
1 Atraxa, Praetors' Voice (2XM) 190 *E*

COMPANION:
1 Keruga, the Macrosage (IKO) 225

DECK:
1 Sol Ring (C21) 263 *F* #Ramp
1 Arcane Signet (C21) 234 #Ramp #Artifact
1 Command Tower (C21) 284

SIDEBOARD:
1 Swan Song (THS) 65

MAYBEBOARD:
1 Mana Drain (2X2) 57 *F*
";
    let det = detect_format(input);
    assert_eq!(det.format, DecklistFormat::MoxfieldText);
    assert!(det.confidence >= 80);

    let deck = import_decklist(input, None).expect("moxfield text should parse");
    assert_eq!(deck.deck_name.as_deref(), Some("Atraxa Superfriends"));
    assert_eq!(deck.commanders.len(), 1);
    assert_eq!(
        deck.commanders[0].normalized_name,
        "Atraxa, Praetors' Voice"
    );
    assert_eq!(deck.commanders[0].set_code.as_deref(), Some("2XM"));
    assert_eq!(deck.commanders[0].collector_number.as_deref(), Some("190"));
    assert!(deck.commanders[0].etched);
    assert!(!deck.commanders[0].foil);

    assert_eq!(deck.companions.len(), 1);
    assert_eq!(deck.mainboard.len(), 3);
    assert!(deck.mainboard[0].foil);
    assert_eq!(deck.mainboard[0].categories, vec!["Ramp"]);
    assert_eq!(deck.mainboard[1].categories, vec!["Ramp", "Artifact"]);
    assert_eq!(deck.sideboard.len(), 1);
    assert_eq!(deck.maybeboard.len(), 1);
    assert!(deck.maybeboard[0].foil);
    assert!(deck.warnings.is_empty());
}

#[test]
fn test_02_moxfield_json_all_boards() {
    let input = r#"{
        "name": "Urza Artifacts",
        "boards": {
            "commanders": {
                "cards": {
                    "Urza, Lord High Artificer": {
                        "quantity": 1,
                        "finish": "etched",
                        "card": { "name": "Urza, Lord High Artificer", "set": "mh1", "cn": "75" }
                    }
                }
            },
            "companions": { "cards": {} },
            "mainboard": {
                "cards": {
                    "Sol Ring": {
                        "quantity": 1,
                        "isFoil": true,
                        "tags": ["Ramp"],
                        "card": { "name": "Sol Ring", "set": "c21", "cn": "263" }
                    },
                    "Snow-Covered Island": {
                        "quantity": 30,
                        "card": { "name": "Snow-Covered Island", "set": "khm", "cn": "278" }
                    }
                }
            },
            "sideboard": {
                "cards": {
                    "Counterspell": {
                        "quantity": 1,
                        "card": { "name": "Counterspell", "set": "mh2", "cn": "267" }
                    }
                }
            },
            "maybeboard": {
                "cards": {
                    "Force of Will": {
                        "quantity": 1,
                        "card": { "name": "Force of Will", "set": "2xm", "cn": "51" }
                    }
                }
            }
        }
    }"#;

    let det = detect_format(input);
    assert_eq!(det.format, DecklistFormat::MoxfieldJson);

    let deck = import_decklist(input, None).expect("moxfield json should parse");
    assert_eq!(deck.deck_name.as_deref(), Some("Urza Artifacts"));
    assert_eq!(deck.commanders.len(), 1);
    assert!(deck.commanders[0].etched);
    assert_eq!(deck.mainboard.len(), 2);
    assert_eq!(deck.section_count(DeckSection::Mainboard), 31);
    assert_eq!(deck.sideboard.len(), 1);
    assert_eq!(deck.maybeboard.len(), 1);
}

#[test]
fn test_03_archidekt_text_categories_and_color_tags() {
    let input = "\
1x Atraxa, Praetors' Voice (2XM) 190 [Commander{top}] #Superfriends ^Have,#37d67a^
1x Sol Ring (C21) 263 [Ramp{noDeck}{noPrice}] *F* ^Have,#37d67a^
1x Command Tower (C21) 284 [Land] ^Getting,#f39c12^
1x Swan Song (THS) 65 [Sideboard]
1x Mana Drain (2X2) 57 [Maybeboard] *E*
";
    let det = detect_format(input);
    assert_eq!(det.format, DecklistFormat::ArchidektText);

    let deck = import_decklist(input, None).expect("archidekt text should parse");
    assert_eq!(deck.commanders.len(), 1);
    assert_eq!(deck.commanders[0].categories, vec!["Superfriends"]);
    assert_eq!(deck.mainboard.len(), 2);
    assert!(deck.mainboard[0].foil);
    assert_eq!(deck.mainboard[0].categories, vec!["Ramp"]);
    assert_eq!(deck.sideboard.len(), 1);
    assert_eq!(deck.maybeboard.len(), 1);
    assert!(deck.maybeboard[0].etched);
}

#[test]
fn test_04_archidekt_text_standalone_section_headers() {
    let input = "\
[Commander]
1x Tymna the Weaver (C16) 48
1x Thrasios, Triton Hero (C16) 46
[Sideboard]
1x Veil of Summer (M20) 198
[Maybeboard]
1x Rhystic Study (WOT) 25
";
    let deck = import_decklist(input, Some(DecklistFormat::ArchidektText)).unwrap();
    assert_eq!(deck.commanders.len(), 2);
    assert_eq!(deck.sideboard.len(), 1);
    assert_eq!(deck.maybeboard.len(), 1);
}

#[test]
fn test_05_archidekt_csv_quoted_commas() {
    let input = "\
Quantity,Name,Edition,Collector Number,Categories,Foil
1,\"Atraxa, Praetors' Voice\",2XM,190,\"Commander, Superfriends\",etched
1,Sol Ring,C21,263,Ramp,foil
1,\"Delver of Secrets // Insectile Aberration\",MID,47,Creature,
1,Swan Song,THS,65,Sideboard,
";
    let det = detect_format(input);
    assert_eq!(det.format, DecklistFormat::ArchidektCsv);

    let deck = import_decklist(input, None).expect("archidekt csv should parse");
    assert_eq!(deck.commanders.len(), 1);
    assert_eq!(
        deck.commanders[0].normalized_name,
        "Atraxa, Praetors' Voice"
    );
    assert!(deck.commanders[0].etched);
    assert_eq!(deck.mainboard.len(), 2);
    assert!(deck.mainboard[0].foil);
    assert_eq!(
        deck.mainboard[1].normalized_name,
        "Delver of Secrets // Insectile Aberration"
    );
    assert_eq!(deck.sideboard.len(), 1);
}

#[test]
fn test_06_archidekt_json_oracle_card_schema() {
    let input = r#"{
        "name": "Atraxa Archidekt",
        "deckFormat": 3,
        "cards": [
            {
                "quantity": 1,
                "categories": ["Commander"],
                "modifier": "Etched",
                "card": {
                    "collectorNumber": "190",
                    "edition": { "editioncode": "2xm" },
                    "oracleCard": { "name": "Atraxa, Praetors' Voice" }
                }
            },
            {
                "quantity": 1,
                "categories": ["Ramp", "Artifact"],
                "modifier": "Foil",
                "card": {
                    "collectorNumber": "263",
                    "edition": { "editioncode": "c21" },
                    "oracleCard": { "name": "Sol Ring" }
                }
            },
            {
                "quantity": 1,
                "categories": ["Maybeboard"],
                "modifier": "Normal",
                "card": {
                    "oracleCard": { "name": "Force of Will" }
                }
            }
        ]
    }"#;

    let det = detect_format(input);
    assert_eq!(det.format, DecklistFormat::ArchidektJson);

    let deck = import_decklist(input, None).expect("archidekt json should parse");
    assert_eq!(deck.deck_name.as_deref(), Some("Atraxa Archidekt"));
    assert_eq!(deck.commanders.len(), 1);
    assert!(deck.commanders[0].etched);
    assert_eq!(deck.commanders[0].set_code.as_deref(), Some("2XM"));
    assert_eq!(deck.mainboard.len(), 1);
    assert!(deck.mainboard[0].foil);
    assert_eq!(deck.mainboard[0].categories, vec!["Ramp", "Artifact"]);
    assert_eq!(deck.maybeboard.len(), 1);
}

#[test]
fn test_07_mtga_text_format() {
    let input = "\
About
Name Brawl Test

Commander
1 Atraxa, Praetors' Voice (MUL) 33

Companion
1 Lurrus of the Dream-Den (IKO) 226

Deck
1 Sol Ring (C21) 263
1 Arcane Signet (ELD) 331
1 Command Tower (ELD) 333

Sideboard
1 Negate (MOM) 68
";
    let det = detect_format(input);
    assert_eq!(det.format, DecklistFormat::MtgaText);

    let deck = import_decklist(input, None).expect("mtga should parse");
    assert_eq!(deck.deck_name.as_deref(), Some("Brawl Test"));
    assert_eq!(deck.commanders.len(), 1);
    assert_eq!(deck.companions.len(), 1);
    assert_eq!(deck.mainboard.len(), 3);
    assert_eq!(deck.sideboard.len(), 1);
}

#[test]
fn test_08_mtgo_dek_xml_with_entities() {
    let input = r#"<?xml version="1.0" encoding="UTF-8"?>
<!-- Exported deck -->
<Deck Name="Rock &amp; Roll">
  <NetDeckID>0</NetDeckID>
  <Cards CatID="1001" Quantity="1" Sideboard="false" Commander="true" Name="Atraxa, Praetors&apos; Voice"/>
  <Cards CatID="1002" Quantity="1" Sideboard="false" Name="Fire &amp; Ice"/>
  <Cards CatID="1003" Quantity="4" Sideboard="false" Name="Snow-Covered Forest"/>
  <Cards CatID="1004" Quantity="2" Sideboard="true" Name="Nature&apos;s Claim"/>
</Deck>"#;

    let det = detect_format(input);
    assert_eq!(det.format, DecklistFormat::MtgoDek);

    let deck = import_decklist(input, None).expect("mtgo dek should parse");
    assert_eq!(deck.deck_name.as_deref(), Some("Rock & Roll"));
    assert_eq!(deck.commanders.len(), 1);
    assert_eq!(deck.commanders[0].raw_name, "Atraxa, Praetors' Voice");
    assert_eq!(deck.mainboard.len(), 2);
    assert_eq!(deck.mainboard[0].raw_name, "Fire & Ice");
    assert_eq!(deck.mainboard[1].quantity, 4);
    assert_eq!(deck.sideboard.len(), 1);
    assert_eq!(deck.sideboard[0].raw_name, "Nature's Claim");
}

#[test]
fn test_09_mtgo_text_blank_line_separator() {
    let input = "\
1 Sol Ring
1 Command Tower
4 Snow-Covered Island

1 Counterspell
1 Swan Song
";
    let det = detect_format(input);
    assert_eq!(det.format, DecklistFormat::MtgoText);

    let deck = import_decklist(input, None).expect("mtgo text should parse");
    assert_eq!(deck.mainboard.len(), 3);
    assert_eq!(deck.sideboard.len(), 2);
    assert_eq!(deck.total_cards(), 8);
}

#[test]
fn test_10_edhrec_copy_paste_categories() {
    let input = "\
Commander
1x Tymna the Weaver
1x Kraum, Ludevic's Opus

Creatures (2)
1x Esper Sentinel
1x Dockside Extortionist

Artifacts (2)
1x Sol Ring
1x Mana Crypt

Lands (2)
1x Command Tower
1x Exotic Orchard
";
    let det = detect_format(input);
    assert_eq!(det.format, DecklistFormat::EdhrecText);

    let deck = import_decklist(input, None).expect("edhrec should parse");
    assert_eq!(deck.commanders.len(), 2);
    assert_eq!(deck.mainboard.len(), 6);
    assert_eq!(deck.mainboard[0].categories, vec!["Creatures"]);
    assert_eq!(deck.mainboard[2].categories, vec!["Artifacts"]);
    assert_eq!(deck.mainboard[4].categories, vec!["Lands"]);
}

#[test]
fn test_11_tappedout_cmdr_sb_comments_and_bracket_sets() {
    let input = "\
// NAME: Legacy EDH
// Commander
1x Atraxa, Praetors' Voice [2XM] *CMDR* *F*
// Mainboard
1x Sol Ring [C21]
1x Arcane Signet [C21] *E*
SB: 1 Swan Song [THS]
";
    let det = detect_format(input);
    assert_eq!(det.format, DecklistFormat::TappedOutText);

    let deck = import_decklist(input, None).expect("tappedout should parse");
    assert_eq!(deck.deck_name.as_deref(), Some("Legacy EDH"));
    assert_eq!(deck.commanders.len(), 1);
    assert_eq!(deck.commanders[0].set_code.as_deref(), Some("2XM"));
    assert!(deck.commanders[0].foil);
    assert_eq!(deck.mainboard.len(), 2);
    assert!(deck.mainboard[1].etched);
    assert_eq!(deck.sideboard.len(), 1);
}

#[test]
fn test_12_cockatrice_cod_xml_zones_and_entities() {
    let input = r#"<?xml version="1.0" encoding="UTF-8"?>
<cockatrice_deck version="1">
  <deckname>D&amp;D Dragons</deckname>
  <zone name="commander">
    <card number="1" name="The Ur-Dragon" setShortName="C17" collectorNumber="48"/>
  </zone>
  <zone name="main">
    <card number="1" name="Sol Ring"/>
    <card number="1" name="Lim-D&#251;l&apos;s Vault"/>
  </zone>
  <zone name="side">
    <card number="1" name="Pyroblast"/>
  </zone>
  <zone name="tokens">
    <card number="1" name="Dragon Token"/>
  </zone>
</cockatrice_deck>"#;

    let det = detect_format(input);
    assert_eq!(det.format, DecklistFormat::CockatriceCod);

    let deck = import_decklist(input, None).expect("cockatrice should parse");
    assert_eq!(deck.deck_name.as_deref(), Some("D&D Dragons"));
    assert_eq!(deck.commanders.len(), 1);
    assert_eq!(deck.commanders[0].set_code.as_deref(), Some("C17"));
    assert_eq!(deck.commanders[0].collector_number.as_deref(), Some("48"));
    assert_eq!(deck.mainboard.len(), 2);
    assert_eq!(deck.mainboard[1].raw_name, "Lim-Dûl's Vault");
    assert_eq!(deck.mainboard[1].normalized_name, "Lim-Dul's Vault");
    assert_eq!(deck.sideboard.len(), 1);
}

#[test]
fn test_13_manabox_style_csv() {
    let input = "\
Binder Name,Binder Type,Name,Set code,Collector number,Foil,Quantity
Commander,deck,\"Atraxa, Praetors' Voice\",2XM,190,foil,1
My Main Deck,deck,Sol Ring,C21,263,normal,1
Sideboard,deck,\"Wear / Tear\",DGM,135,etched,1
";
    let det = detect_format(input);
    assert_eq!(det.format, DecklistFormat::CsvGeneric);

    let deck = import_decklist(input, None).expect("manabox csv should parse");
    assert_eq!(deck.commanders.len(), 1);
    assert!(deck.commanders[0].foil);
    assert_eq!(deck.mainboard.len(), 1);
    assert_eq!(deck.mainboard[0].categories, vec!["My Main Deck"]);
    assert_eq!(deck.sideboard.len(), 1);
    assert!(deck.sideboard[0].etched);
    assert_eq!(deck.sideboard[0].normalized_name, "Wear // Tear");
}

#[test]
fn test_14_deckbox_style_csv() {
    let input = "\
Count,Tradelist Count,Name,Edition,Card Number,Foil,Zone
1,0,\"Esika, God of the Tree // The Prismatic Bridge\",KHM,168,foil,Commander
1,0,Command Tower,C21,284,,Mainboard
1,0,Veil of Summer,M20,198,,Sideboard
";
    let det = detect_format(input);
    assert_eq!(det.format, DecklistFormat::CsvGeneric);

    let deck = import_decklist(input, None).expect("deckbox csv should parse");
    assert_eq!(deck.commanders.len(), 1);
    assert_eq!(
        deck.commanders[0].normalized_name,
        "Esika, God of the Tree // The Prismatic Bridge"
    );
    assert_eq!(deck.mainboard.len(), 1);
    assert_eq!(deck.sideboard.len(), 1);
}

#[test]
fn test_15_scryfall_json_schema() {
    let input = r#"{
        "name": "Scryfall Export",
        "entries": {
            "commanders": [
                {
                    "count": 1,
                    "finish": "etched",
                    "card_digest": {
                        "name": "Atraxa, Praetors' Voice",
                        "set": "2xm",
                        "collector_number": "190"
                    }
                }
            ],
            "mainboard": [
                {
                    "count": 1,
                    "card_digest": {
                        "name": "Sol Ring",
                        "set": "c21",
                        "collector_number": "263"
                    }
                }
            ],
            "sideboard": [
                {
                    "count": 1,
                    "card_digest": { "name": "Swan Song" }
                }
            ],
            "outside": [
                {
                    "count": 1,
                    "card_digest": { "name": "Force of Will" }
                }
            ]
        }
    }"#;

    let det = detect_format(input);
    assert_eq!(det.format, DecklistFormat::ScryfallJson);

    let deck = import_decklist(input, None).expect("scryfall json should parse");
    assert_eq!(deck.deck_name.as_deref(), Some("Scryfall Export"));
    assert_eq!(deck.commanders.len(), 1);
    assert!(deck.commanders[0].etched);
    assert_eq!(deck.mainboard.len(), 1);
    assert_eq!(deck.sideboard.len(), 1);
    assert_eq!(deck.maybeboard.len(), 1);
}

#[test]
fn test_16_roundtrip_all_formats() {
    let seed = "\
Name: Roundtrip Deck
COMMANDER:
1 Atraxa, Praetors' Voice (2XM) 190 *E*

DECK:
1 Sol Ring (C21) 263 *F*
1 Fire // Ice (MH2) 290
1 Snow-Covered Forest (KHM) 284

SIDEBOARD:
1 Swan Song (THS) 65
";
    let base = import_decklist(seed, None).expect("seed should import");

    for &fmt in DecklistFormat::ALL {
        let exported = export_decklist(&base, fmt);
        assert!(!exported.trim().is_empty(), "empty export for {fmt}");
        let reimported = import_decklist(&exported, Some(fmt))
            .unwrap_or_else(|e| panic!("roundtrip failed for {fmt}: {e}\n{exported}"));
        assert_eq!(
            reimported.total_cards(),
            base.total_cards(),
            "card count mismatch for {fmt}"
        );
        // Check that all normalized names survive round-trip.
        let mut orig_names: Vec<&str> = base
            .commanders
            .iter()
            .chain(&base.mainboard)
            .chain(&base.sideboard)
            .map(|e| e.normalized_name.as_str())
            .collect();
        let mut rt_names: Vec<&str> = reimported
            .commanders
            .iter()
            .chain(&reimported.mainboard)
            .chain(&reimported.sideboard)
            .map(|e| e.normalized_name.as_str())
            .collect();
        orig_names.sort_unstable();
        rt_names.sort_unstable();
        assert_eq!(rt_names, orig_names, "names mismatch for {fmt}");
    }
}

#[test]
fn test_17_export_is_deterministic_across_runs() {
    let input = "\
COMMANDER:
1 Tymna the Weaver (C16) 48
1 Kraum, Ludevic's Opus (C16) 34

DECK:
1 Sol Ring (C21) 263 #Ramp
1 Arcane Signet (C21) 234 #Ramp
";
    let deck = import_decklist(input, None).unwrap();
    for &fmt in DecklistFormat::ALL {
        let out_a = export_decklist(&deck, fmt);
        let out_b = export_decklist(&deck, fmt);
        assert_eq!(out_a, out_b, "non-deterministic export for {fmt}");
    }
}

#[test]
fn test_18_normalize_card_name_dfc_split_quotes_accents() {
    assert_eq!(
        normalize_card_name("  Delver of Secrets  /  Insectile Aberration  "),
        "Delver of Secrets // Insectile Aberration"
    );
    assert_eq!(normalize_card_name("Wear//Tear"), "Wear // Tear");
    assert_eq!(
        normalize_card_name("Atraxa, Praetors’ Voice"),
        "Atraxa, Praetors' Voice"
    );
    assert_eq!(normalize_card_name("Lim-Dûl’s Vault"), "Lim-Dul's Vault");
    assert_eq!(normalize_card_name("Dandân"), "Dandan");
    assert_eq!(normalize_card_name("Séance"), "Seance");
    assert_eq!(normalize_card_name("Æther Vial"), "AEther Vial");
    assert_eq!(
        normalize_card_name("\u{feff}Urza’s\u{00a0}Saga"),
        "Urza's Saga"
    );
}

#[test]
fn test_19_partner_and_background_commanders() {
    let input = "\
Commander
1x Wilson, Refined Grizzly
Background
1x Raised by Giants

Creatures (1)
1x Llanowar Elves
";
    let deck = import_decklist(input, Some(DecklistFormat::EdhrecText)).unwrap();
    assert_eq!(deck.commanders.len(), 2);
    assert_eq!(
        deck.commanders[0].normalized_name,
        "Wilson, Refined Grizzly"
    );
    assert_eq!(deck.commanders[1].normalized_name, "Raised by Giants");
    assert_eq!(deck.mainboard.len(), 1);
}

#[test]
fn test_20_snow_lands_quantities_and_collector_variants() {
    let input = "\
COMMANDER:
1 Jorn, God of Winter // Kaldring, the Rimestaff (KHM) 179 *F*

DECK:
18 Snow-Covered Forest (KHM) 284
12 Snow-Covered Island (KHM) 278a
1 Sol Ring (PLST) C21-263
";
    let deck = import_decklist(input, None).unwrap();
    assert_eq!(
        deck.commanders[0].normalized_name,
        "Jorn, God of Winter // Kaldring, the Rimestaff"
    );
    assert_eq!(deck.section_count(DeckSection::Mainboard), 31);
    assert_eq!(deck.mainboard[1].collector_number.as_deref(), Some("278a"));
    assert_eq!(
        deck.mainboard[2].collector_number.as_deref(),
        Some("C21-263")
    );
}

#[test]
fn test_21_malformed_lines_emit_warnings_without_failing() {
    let input = "\
COMMANDER:
1 Atraxa, Praetors' Voice (2XM) 190

DECK:
this is not a valid card line
0 Zero Quantity Card
1 Sol Ring (C21) 263
??? garbage ###
";
    let deck = import_decklist(input, None).expect("valid lines should still import");
    assert_eq!(deck.commanders.len(), 1);
    assert_eq!(deck.mainboard.len(), 1);
    assert_eq!(deck.warnings.len(), 3);
    assert_eq!(deck.warnings[0].line_number, Some(5));
    assert_eq!(deck.warnings[1].line_number, Some(6));
    assert_eq!(deck.warnings[2].line_number, Some(8));
}

#[test]
fn test_22_empty_input_and_no_cards_errors() {
    assert_eq!(import_decklist("", None), Err(ImportError::EmptyInput));
    assert_eq!(
        import_decklist("   \n\t\r\n", None),
        Err(ImportError::EmptyInput)
    );
    assert_eq!(
        import_decklist("COMMANDER:\nnot a card\n", None),
        Err(ImportError::NoCardsFound)
    );
}

#[test]
fn test_23_invalid_json_and_xml_errors() {
    let bad_json = "{ \"boards\": { broken ";
    assert!(matches!(
        import_decklist(bad_json, Some(DecklistFormat::MoxfieldJson)),
        Err(ImportError::JsonParse(_))
    ));
    let bad_dek = "<NotADeck><Item/></NotADeck>";
    assert!(matches!(
        import_decklist(bad_dek, Some(DecklistFormat::MtgoDek)),
        Err(ImportError::XmlParse(_))
    ));
    let bad_cod = "<random><foo/></random>";
    assert!(matches!(
        import_decklist(bad_cod, Some(DecklistFormat::CockatriceCod)),
        Err(ImportError::XmlParse(_))
    ));
}

#[test]
fn test_24_digest_matches_across_reimport_and_changes_on_edit() {
    let a = "\
COMMANDER:
1 Atraxa, Praetors' Voice (2XM) 190
DECK:
1 Sol Ring (C21) 263
";
    let b = "\
COMMANDER:
1 Atraxa, Praetors' Voice (2XM) 190
DECK:
1 Mana Crypt (2XM) 270
";
    let d1 = import_decklist(a, None).unwrap();
    let d2 = import_decklist(a, None).unwrap();
    let d3 = import_decklist(b, None).unwrap();
    assert_eq!(d1.digest, d2.digest);
    assert_ne!(d1.digest, d3.digest);
    assert_eq!(d1.digest, d1.compute_digest());
}

#[test]
fn test_25_bom_and_crlf_handling() {
    let input = "\u{feff}COMMANDER:\r\n1 Atraxa, Praetors' Voice (2XM) 190\r\n\r\nDECK:\r\n1 Sol Ring (C21) 263\r\n";
    let det = detect_format(input);
    assert_eq!(det.format, DecklistFormat::MoxfieldText);
    let deck = import_decklist(input, None).unwrap();
    assert_eq!(deck.commanders.len(), 1);
    assert_eq!(deck.mainboard.len(), 1);
}

#[test]
fn test_26_cross_format_export_moxfield_to_cockatrice_and_archidekt() {
    let mox = "\
Name: Cross Format
COMMANDER:
1 Atraxa, Praetors' Voice (2XM) 190 *E*
DECK:
1 Sol Ring (C21) 263 *F*
SIDEBOARD:
1 Swan Song (THS) 65
";
    let d = import_decklist(mox, None).unwrap();
    let cod = export_decklist(&d, DecklistFormat::CockatriceCod);
    assert_eq!(detect_format(&cod).format, DecklistFormat::CockatriceCod);
    let from_cod = import_decklist(&cod, None).unwrap();
    assert_eq!(from_cod.deck_name.as_deref(), Some("Cross Format"));
    assert_eq!(from_cod.commanders.len(), 1);
    assert_eq!(from_cod.sideboard.len(), 1);

    let arch_json = export_decklist(&d, DecklistFormat::ArchidektJson);
    assert_eq!(
        detect_format(&arch_json).format,
        DecklistFormat::ArchidektJson
    );
    let from_arch = import_decklist(&arch_json, None).unwrap();
    assert_eq!(from_arch.commanders.len(), 1);
    assert!(from_arch.commanders[0].etched);
    assert!(from_arch.mainboard[0].foil);
}

#[test]
fn test_27_auto_detect_accuracy_across_all_13_formats() {
    let samples = [
        (
            "COMMANDER:\n1 Sol Ring (C21) 263 *E*\nDECK:\n1 Island (C21) 300\n",
            DecklistFormat::MoxfieldText,
        ),
        (
            r#"{"boards":{"commanders":{"cards":{}},"mainboard":{"cards":{"Sol Ring":{"quantity":1,"card":{"name":"Sol Ring"}}}}}}"#,
            DecklistFormat::MoxfieldJson,
        ),
        (
            "1x Sol Ring (C21) 263 [Ramp] ^Have,#37d67a^\n",
            DecklistFormat::ArchidektText,
        ),
        (
            "Quantity,Name,Edition,Collector Number,Categories,Foil\n1,Sol Ring,C21,263,Ramp,foil\n",
            DecklistFormat::ArchidektCsv,
        ),
        (
            r#"{"deckFormat":3,"cards":[{"quantity":1,"categories":["Ramp"],"card":{"oracleCard":{"name":"Sol Ring"}}}]}"#,
            DecklistFormat::ArchidektJson,
        ),
        (
            "Commander\n1 Atraxa, Praetors' Voice (MUL) 33\n\nDeck\n1 Sol Ring (C21) 263\n",
            DecklistFormat::MtgaText,
        ),
        (
            r#"<Deck><Cards CatID="1" Quantity="1" Sideboard="false" Name="Sol Ring"/></Deck>"#,
            DecklistFormat::MtgoDek,
        ),
        (
            "1 Sol Ring\n1 Forest\n\n1 Negate\n",
            DecklistFormat::MtgoText,
        ),
        (
            "Commander\n1x Atraxa, Praetors' Voice\n\nArtifacts (1)\n1x Sol Ring\n",
            DecklistFormat::EdhrecText,
        ),
        (
            "// Main\n1x Atraxa, Praetors' Voice [2XM] *CMDR*\nSB: 1 Negate [MOM]\n",
            DecklistFormat::TappedOutText,
        ),
        (
            r#"<cockatrice_deck version="1"><zone name="main"><card number="1" name="Sol Ring"/></zone></cockatrice_deck>"#,
            DecklistFormat::CockatriceCod,
        ),
        (
            "Count,Name,Set code,Collector number,Foil,Binder\n1,Sol Ring,C21,263,foil,Deck\n",
            DecklistFormat::CsvGeneric,
        ),
        (
            r#"{"entries":{"commanders":[{"count":1,"card_digest":{"name":"Atraxa, Praetors' Voice"}}],"mainboard":[]}}"#,
            DecklistFormat::ScryfallJson,
        ),
    ];

    for (input, expected) in samples {
        let det = detect_format(input);
        assert_eq!(
            det.format, expected,
            "wrong detection for expected {expected}: got {} ({:?})",
            det.format, det.reasons
        );
        assert!(det.confidence >= 50);
    }
}

#[test]
fn test_28_showcase_import_report_all_ok() {
    let report = showcase_import_report();
    assert_eq!(report.formats_tested, 6);
    assert!(
        report.all_roundtrips_ok,
        "showcase report failed: {report:?}"
    );
    let json = serde_json::to_string(&report).expect("report should serialize");
    assert!(json.contains("\"all_roundtrips_ok\":true"));
}

#[test]
fn test_29_full_100_card_commander_deck_size_check() {
    let mut input = String::from("COMMANDER:\n1 Atraxa, Praetors' Voice (2XM) 190\n\nDECK:\n");
    for i in 1..=99 {
        input.push_str(&format!("1 Basic Land Variant {i} (C21) {i}\n"));
    }
    let deck = import_decklist(&input, None).unwrap();
    assert_eq!(deck.commanders.len(), 1);
    assert_eq!(deck.mainboard.len(), 99);
    assert_eq!(deck.commander_deck_size(), 100);
    assert_eq!(deck.total_cards(), 100);
}

#[test]
fn test_30_csv_escaped_double_quotes_and_multiline_safety() {
    let input = "\
Quantity,Name,Edition,Collector Number,Categories,Foil
1,\"\"\"Kongming, \"\"Sleeping Dragon\"\"\"\"\",PTK,10,Commander,
1,\"Fire // Ice\",MH2,290,Instant,
";
    let deck = import_decklist(input, Some(DecklistFormat::ArchidektCsv)).unwrap();
    assert_eq!(deck.commanders.len(), 1);
    assert!(deck.commanders[0].raw_name.contains("Sleeping Dragon"));
    assert_eq!(deck.mainboard[0].normalized_name, "Fire // Ice");
}

#[test]
fn test_31_xml_hex_entity_and_single_quoted_attributes() {
    let input = "<Deck Name='Mage&#x27;s List'><Cards CatID='1' Quantity='1' Sideboard='false' Name='Urza&#x27;s Saga'/></Deck>";
    let deck = import_decklist(input, None).unwrap();
    assert_eq!(deck.deck_name.as_deref(), Some("Mage's List"));
    assert_eq!(deck.mainboard[0].raw_name, "Urza's Saga");
}

#[test]
fn test_32_tappedout_apprentice_dec_format_with_sb() {
    let input = "\
// Apprentice/MWS deck
1 [2XM] Sol Ring
4 Snow-Covered Plains
SB: 2 Rest in Peace
";
    let det = detect_format(input);
    assert_eq!(det.format, DecklistFormat::TappedOutText);
    let deck = import_decklist(input, None).unwrap();
    assert_eq!(deck.mainboard.len(), 2);
    assert_eq!(deck.sideboard.len(), 1);
    assert_eq!(deck.sideboard[0].quantity, 2);
}

#[test]
fn test_33_showcase_report_snapshot_is_deterministic_and_ascii_safe() {
    let first = showcase_import_report();
    let second = showcase_import_report();
    assert_eq!(first, second);

    let json = serde_json::to_string_pretty(&first).expect("serialize showcase report");
    assert!(json.is_ascii(), "showcase report JSON must be ASCII-only");
    assert_eq!(first.formats_tested, 6);
    assert!(first.all_roundtrips_ok);
    assert_eq!(first.summaries.len(), 6);

    let formats: Vec<DecklistFormat> = first.summaries.iter().map(|s| s.detected_format).collect();
    assert_eq!(
        formats,
        vec![
            DecklistFormat::MoxfieldText,
            DecklistFormat::ArchidektText,
            DecklistFormat::MtgaText,
            DecklistFormat::EdhrecText,
            DecklistFormat::TappedOutText,
            DecklistFormat::CockatriceCod,
        ]
    );
    let totals: Vec<u32> = first.summaries.iter().map(|s| s.total_cards).collect();
    assert_eq!(totals, vec![5, 4, 3, 4, 3, 3]);
    assert!(first.summaries.iter().all(|s| s.roundtrip_ok));
    assert_eq!(
        first.summaries.iter().map(|s| s.digest).collect::<Vec<_>>(),
        second
            .summaries
            .iter()
            .map(|s| s.digest)
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_34_all_exported_formats_for_ascii_deck_are_ascii_safe() {
    let input = "\
Name: Atraxa Snapshot
COMMANDER:
1 Atraxa, Praetors' Voice (2XM) 190 *E*

DECK:
1 Sol Ring (C21) 263 #Ramp
1 Arcane Signet (C21) 234 #Ramp
1 Command Tower (C21) 284

SIDEBOARD:
1 Swan Song (THS) 65
";
    let deck = import_decklist(input, None).expect("import showcase deck");
    let all_formats = [
        DecklistFormat::MoxfieldText,
        DecklistFormat::MoxfieldJson,
        DecklistFormat::ArchidektText,
        DecklistFormat::ArchidektCsv,
        DecklistFormat::ArchidektJson,
        DecklistFormat::MtgaText,
        DecklistFormat::MtgoDek,
        DecklistFormat::MtgoText,
        DecklistFormat::EdhrecText,
        DecklistFormat::TappedOutText,
        DecklistFormat::CockatriceCod,
        DecklistFormat::CsvGeneric,
        DecklistFormat::ScryfallJson,
    ];
    for fmt in all_formats {
        let a = export_decklist(&deck, fmt);
        let b = export_decklist(&deck, fmt);
        assert_eq!(a, b, "export for {fmt:?} must be deterministic");
        assert!(a.is_ascii(), "export for {fmt:?} must be ASCII-only");
    }
}
