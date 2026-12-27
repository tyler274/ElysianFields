#![forbid(unsafe_code)]

use ef_decklist_import::{
    CI_ALL, CI_G, CI_R, CI_U, CI_W, COMMANDER_IMPORT_DECK_SIZE, DeckSection, DecklistFormat,
    ImportAuditCard, ImportBoundsError, ImportError, MAX_IMPORT_BYTES, MAX_IMPORT_LINES,
    MAX_LINE_QUANTITY, ShowcaseReport, UniversalDeckFormat, check_import_input_bounds_pure,
    export_decklist, export_universal_decklist, fold_duplicate_entries, import_decklist,
    is_card_ci_within_commander_pure, is_valid_line_quantity_pure, preaudit_commander_import,
    showcase_import_report, validate_raw_decklist_bounds,
};

#[test]
fn standard_formats_parse_roundtrip_and_preserve_canonical_digest() {
    let moxfield = "\
Name: Express Control
COMMANDER:
1 Astral Commander (SET) 1

DECK:
1 Sol Ring (SET) 2
1 Arcane Signet (SET) 3
1 Command Tower (SET) 4

SIDEBOARD:
1 Counterspell (SET) 5
";
    let archidekt = "\
1x Astral Commander (SET) 1 [Commander{top}]
1x Sol Ring (SET) 2 [Ramp]
1x Command Tower (SET) 4 [Land]
1x Counterspell (SET) 5 [Sideboard]
";
    let mtga = "\
About
Name Express Arena

Commander
1 Astral Commander (SET) 1

Deck
1 Sol Ring (SET) 2
1 Command Tower (SET) 4
";

    for (raw, expected_fmt, expected_cmdr, expected_main, expected_side) in [
        (moxfield, DecklistFormat::MoxfieldText, 1, 3, 1),
        (archidekt, DecklistFormat::ArchidektText, 1, 2, 1),
        (mtga, DecklistFormat::MtgaText, 1, 2, 0),
    ] {
        let parsed = import_decklist(raw, None).expect("auto-detected import succeeds");
        assert_eq!(parsed.source_format, expected_fmt);
        assert_eq!(parsed.section_count(DeckSection::Commander), expected_cmdr);
        assert_eq!(parsed.section_count(DeckSection::Mainboard), expected_main);
        assert_eq!(parsed.section_count(DeckSection::Sideboard), expected_side);

        let digest_a = parsed.compute_digest();
        let reparsed = import_decklist(&export_decklist(&parsed, expected_fmt), Some(expected_fmt))
            .expect("round-trip reimport succeeds");
        assert_eq!(reparsed.compute_digest(), digest_a);

        let universal_out =
            export_universal_decklist(&parsed, UniversalDeckFormat::from_legacy(expected_fmt));
        assert!(universal_out.is_ascii());
        let universal_back =
            import_decklist(&universal_out, Some(expected_fmt)).expect("universal round-trip");
        assert_eq!(universal_back.compute_digest(), digest_a);
    }

    let report_a = showcase_import_report();
    let report_b = showcase_import_report();
    assert_eq!(report_a, report_b);
    assert!(report_a.formats_tested >= 3);
    assert!(report_a.all_roundtrips_ok);
    for summary in &report_a.summaries {
        assert!(summary.roundtrip_ok);
        assert_ne!(summary.digest, 0);
    }

    let report_json = serde_json::to_string(&report_a).expect("serialize showcase report");
    assert!(report_json.is_ascii());
    let restored: ShowcaseReport =
        serde_json::from_str(&report_json).expect("deserialize showcase report");
    assert_eq!(restored, report_a);
}

#[test]
fn malformed_lines_and_quantity_input_bounds_fail_closed() {
    assert_eq!(import_decklist("", None), Err(ImportError::EmptyInput));
    assert_eq!(
        import_decklist("\u{feff}   \n\t  ", None),
        Err(ImportError::EmptyInput)
    );

    assert!(check_import_input_bounds_pure(1, 1));
    assert!(check_import_input_bounds_pure(
        MAX_IMPORT_BYTES,
        MAX_IMPORT_LINES
    ));
    assert!(!check_import_input_bounds_pure(MAX_IMPORT_BYTES + 1, 1));
    assert!(!check_import_input_bounds_pure(1, MAX_IMPORT_LINES + 1));

    assert!(!is_valid_line_quantity_pure(0));
    assert!(is_valid_line_quantity_pure(1));
    assert!(is_valid_line_quantity_pure(MAX_LINE_QUANTITY));
    assert!(!is_valid_line_quantity_pure(MAX_LINE_QUANTITY + 1));

    assert_eq!(
        validate_raw_decklist_bounds("  \n\t "),
        Err(ImportBoundsError::EmptyInput)
    );
    let too_many_bytes = "1 Plains\n".repeat((MAX_IMPORT_BYTES / 8) + 4);
    assert!(matches!(
        validate_raw_decklist_bounds(&too_many_bytes),
        Err(ImportBoundsError::InputTooLarge { .. })
    ));
    let too_many_lines = "1 A\n".repeat(MAX_IMPORT_LINES + 1);
    assert!(matches!(
        validate_raw_decklist_bounds(&too_many_lines),
        Err(ImportBoundsError::TooManyLines { .. })
    ));

    for bad_line in ["0 Sol Ring", "-3 Island", "101 Plains", "4"] {
        assert!(matches!(
            validate_raw_decklist_bounds(bad_line),
            Err(ImportBoundsError::InvalidLineQuantity { line_number: 1, .. })
        ));
    }

    let ok_raw = "Commander:\n1 Guiding Helm\n\nDeck:\n1 Sol Ring\n98 Plains\n";
    let bounds = validate_raw_decklist_bounds(ok_raw).expect("valid raw bounds");
    assert_eq!(bounds.card_lines, 3);
    assert_eq!(bounds.total_quantity, COMMANDER_IMPORT_DECK_SIZE);
}

#[test]
fn commander_100_size_wubrg_ci_singleton_and_digest_determinism() {
    for cmdr_ci in 0..=CI_ALL {
        for card_ci in 0..=CI_ALL {
            assert_eq!(
                is_card_ci_within_commander_pure(card_ci, cmdr_ci),
                (card_ci & !cmdr_ci) == 0
            );
        }
    }

    let legal_entries = vec![
        ImportAuditCard {
            name: "Azure Helmsman".to_owned(),
            quantity: 1,
            color_identity_mask: CI_W | CI_U,
            is_basic_land: false,
            is_commander: true,
            is_repeatable_allowed: false,
        },
        ImportAuditCard {
            name: "Plains".to_owned(),
            quantity: 50,
            color_identity_mask: CI_W,
            is_basic_land: true,
            is_commander: false,
            is_repeatable_allowed: false,
        },
        ImportAuditCard {
            name: "  plains ".to_owned(),
            quantity: 49,
            color_identity_mask: CI_W,
            is_basic_land: true,
            is_commander: false,
            is_repeatable_allowed: false,
        },
    ];
    let folded = fold_duplicate_entries(&legal_entries);
    assert_eq!(folded.len(), 2);

    let ok = preaudit_commander_import(&legal_entries).expect("legal 100-card deck");
    assert!(ok.is_legal_commander_100);
    assert_eq!(ok.total_cards, COMMANDER_IMPORT_DECK_SIZE);
    assert!(ok.off_color_cards.is_empty());
    assert!(ok.singleton_violations.is_empty());

    let mut bad_entries = legal_entries;
    bad_entries.push(ImportAuditCard {
        name: "Red Spark".to_owned(),
        quantity: 1,
        color_identity_mask: CI_R,
        is_basic_land: false,
        is_commander: false,
        is_repeatable_allowed: false,
    });
    bad_entries.push(ImportAuditCard {
        name: "Sol Ring".to_owned(),
        quantity: 1,
        color_identity_mask: 0,
        is_basic_land: false,
        is_commander: false,
        is_repeatable_allowed: false,
    });
    bad_entries.push(ImportAuditCard {
        name: "sol ring".to_owned(),
        quantity: 1,
        color_identity_mask: 0,
        is_basic_land: false,
        is_commander: false,
        is_repeatable_allowed: false,
    });
    let audit = preaudit_commander_import(&bad_entries).expect("audit finds violations");
    assert!(!audit.is_legal_commander_100);
    assert_eq!(audit.off_color_cards, vec!["Red Spark".to_owned()]);
    assert_eq!(audit.singleton_violations, vec![("Sol Ring".to_owned(), 2)]);

    let invalid_mask = preaudit_commander_import(&[ImportAuditCard {
        name: "Illegal Bit".to_owned(),
        quantity: 1,
        color_identity_mask: CI_G | 0x40,
        is_basic_land: false,
        is_commander: true,
        is_repeatable_allowed: false,
    }]);
    assert!(matches!(
        invalid_mask,
        Err(ImportBoundsError::InvalidColorIdentityMask { .. })
    ));
}
