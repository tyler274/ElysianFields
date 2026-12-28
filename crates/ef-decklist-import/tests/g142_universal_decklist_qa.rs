//! Targeted QA regression tests for universal decklist auto-detection,
//! normalization, partner/background/DFC/snow handling, and oversized input guards.
#![forbid(unsafe_code)]

use ef_decklist_import::{
    DeckSection, DecklistFormat, ImportError, MAX_IMPORT_WARNINGS, MAX_RAW_IMPORT_BYTES,
    MAX_RAW_IMPORT_LINES, UniversalDeckFormat, detect_universal_format, export_universal_decklist,
    import_decklist, import_universal_decklist, normalize_card_name,
};

#[test]
fn universal_detect_and_roundtrip_across_seven_formats() {
    let cases: &[(&str, UniversalDeckFormat, &str)] = &[
        (
            "moxfield",
            UniversalDeckFormat::MoxfieldText,
            "COMMANDER:\n1 Sol Ring (CMM) 412\n\nDECK:\n1 Fire // Ice (MH2) 290\n2 Snow-Covered Island (MH1) 251\n",
        ),
        (
            "archidekt",
            UniversalDeckFormat::ArchidektText,
            "1x Atraxa, Praetors' Voice (2XM) 190 [Commander{top}] ^Keep,#112233^\n1x Sol Ring (CMM) 412 [Ramp]\n",
        ),
        (
            "edhrec",
            UniversalDeckFormat::EdhrecText,
            "Commander\n1 Tymna the Weaver\n\nCreatures (1)\n1 Esper Sentinel\n\nLands (1)\n1 Snow-Covered Plains\n",
        ),
        (
            "mtgo_text",
            UniversalDeckFormat::MtgoText,
            "1 Sol Ring\n2 Snow-Covered Forest\n\n1 Pyroblast\n",
        ),
        (
            "mtga",
            UniversalDeckFormat::MtgaText,
            "Commander\n1 Kinnan, Bonder Prodigy (IKO) 192\n\nDeck\n1 Sol Ring (CMM) 412\n3 Island (IKO) 265\n\nSideboard\n1 Mystical Dispute (ELD) 58\n",
        ),
        (
            "tappedout",
            UniversalDeckFormat::TappedOutText,
            "// Sample TappedOut list\n1x Atraxa, Praetors' Voice [C16] *CMDR*\n1x Sol Ring [CMM]\nSB: 1x Red Elemental Blast [A25]\n",
        ),
        (
            "deckbox_csv",
            UniversalDeckFormat::CsvGeneric,
            "Count,Tradelist Count,Name,Edition,Card Number,Condition,Language,Foil\n1,0,Sol Ring,Commander Masters,412,Near Mint,English,\n2,0,Snow-Covered Mountain,Modern Horizons,253,Near Mint,English,\n",
        ),
    ];

    for &(label, expected_fmt, raw) in cases {
        let det = detect_universal_format(raw);
        assert_eq!(
            det.format, expected_fmt,
            "auto-detect mismatch for {label}: got {:?} (reasons: {:?})",
            det.format, det.reasons
        );

        let imported = import_universal_decklist(raw, None)
            .unwrap_or_else(|e| panic!("import failed for {label}: {e}"));
        assert_eq!(imported.format, expected_fmt, "format mismatch for {label}");
        assert!(
            imported.deck.total_cards() >= 2,
            "expected at least 2 cards for {label}"
        );

        // Deterministic export + re-import digest stability through MTGA canonical text.
        let exported = export_universal_decklist(&imported.deck, UniversalDeckFormat::MtgaText);
        let reimported = import_universal_decklist(&exported, Some(UniversalDeckFormat::MtgaText))
            .unwrap_or_else(|e| panic!("reimport failed for {label}: {e}"));
        assert_eq!(
            imported.deck.total_cards(),
            reimported.deck.total_cards(),
            "round-trip card count mismatch for {label}"
        );
        let reexported = export_universal_decklist(&reimported.deck, UniversalDeckFormat::MtgaText);
        assert_eq!(
            exported, reexported,
            "export must be idempotent for {label}"
        );
    }
}

#[test]
fn partner_background_dfc_split_and_snow_basics_normalize_cleanly() {
    assert_eq!(normalize_card_name("\u{feff}Fire/ /Ice"), "Fire/ /Ice");
    assert_eq!(normalize_card_name("  Fire//Ice  "), "Fire // Ice");
    assert_eq!(normalize_card_name("Wear / Tear"), "Wear // Tear");
    assert_eq!(
        normalize_card_name("Lurrus\u{2019}s   Compani\u{00f3}n"),
        "Lurrus's Companion"
    );
    assert_eq!(
        normalize_card_name("Snow-Covered\u{00a0}Island"),
        "Snow-Covered Island"
    );

    let partner_list = "\
COMMANDER:
1 Tymna the Weaver (CMR) 545
1 Kraum, Ludevic's Opus (C16) 34

DECK:
1 Wear / Tear (DMU) 234
1 Valki, God of Lies // Tibalt, Cosmic Impostor (KHM) 114
3 Snow-Covered Swamp (KHM) 280
";
    let res = import_universal_decklist(partner_list, Some(UniversalDeckFormat::MoxfieldText))
        .expect("partner import");
    assert_eq!(res.deck.section_count(DeckSection::Commander), 2);
    assert_eq!(res.deck.section_count(DeckSection::Mainboard), 5);
    assert_eq!(res.deck.mainboard[0].normalized_name, "Wear // Tear");
    assert_eq!(
        res.deck.mainboard[1].normalized_name,
        "Valki, God of Lies // Tibalt, Cosmic Impostor"
    );
    assert_eq!(res.deck.mainboard[2].normalized_name, "Snow-Covered Swamp");

    let background_list = "\
1x Karlach, Fury of Avernus (CLB) 186 [Commander{top}]
1x Hardy Outlander (CLB) 235 [Commander{top}]
1x Snow-Covered Forest (KHM) 285 [Lands]
";
    let bg = import_universal_decklist(background_list, Some(UniversalDeckFormat::ArchidektText))
        .expect("background import");
    assert_eq!(bg.deck.section_count(DeckSection::Commander), 2);
    assert_eq!(bg.deck.section_count(DeckSection::Mainboard), 1);
    assert_eq!(bg.deck.mainboard[0].normalized_name, "Snow-Covered Forest");
}

#[test]
fn malformed_and_oversized_inputs_fail_closed_with_warning_caps() {
    assert!(matches!(
        import_decklist("\u{feff}   \n\t ", None),
        Err(ImportError::EmptyInput)
    ));
    assert!(matches!(
        import_universal_decklist("   ", None),
        Err(ImportError::EmptyInput)
    ));

    let oversized_bytes = "a".repeat(MAX_RAW_IMPORT_BYTES + 1);
    assert!(matches!(
        import_decklist(&oversized_bytes, None),
        Err(ImportError::UnsupportedFormat(_))
    ));
    assert!(matches!(
        import_universal_decklist(&oversized_bytes, None),
        Err(ImportError::UnsupportedFormat(_))
    ));

    let mut oversized_lines = String::with_capacity((MAX_RAW_IMPORT_LINES + 5) * 2);
    for _ in 0..=MAX_RAW_IMPORT_LINES {
        oversized_lines.push_str("1\n");
    }
    assert!(matches!(
        import_decklist(&oversized_lines, None),
        Err(ImportError::UnsupportedFormat(_))
    ));

    assert!(matches!(
        import_decklist("{ not valid json", Some(DecklistFormat::MoxfieldJson)),
        Err(ImportError::JsonParse(_))
    ));
    assert!(matches!(
        import_decklist(
            "<NotADeck><Item/></NotADeck>",
            Some(DecklistFormat::MtgoDek)
        ),
        Err(ImportError::XmlParse(_))
    ));
    assert!(matches!(
        import_decklist("<Deck><unclosed", Some(DecklistFormat::MtgoDek)),
        Err(ImportError::NoCardsFound)
    ));

    // Many malformed lines plus one valid card cap retained warnings deterministically.
    let mut noisy = String::from("Deck\n1 Sol Ring\n");
    for idx in 0..(MAX_IMPORT_WARNINGS + 25) {
        noisy.push_str(&format!("garbage-line-number-{idx}\n"));
    }
    let parsed = import_decklist(&noisy, Some(DecklistFormat::MtgaText))
        .expect("valid card lets parser succeed with bounded warnings");
    assert_eq!(parsed.section_count(DeckSection::Mainboard), 1);
    assert!(
        parsed.warnings.len() <= MAX_IMPORT_WARNINGS + 1,
        "warnings exceeded cap: {}",
        parsed.warnings.len()
    );
}
