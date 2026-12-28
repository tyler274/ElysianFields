#![forbid(unsafe_code)]
//! Wave G141.25 QA suite for `ef-decklist-import`.
//!
//! Covers:
//! - Moxfield, Archidekt, MTGO, Arena, and EDHREC decklist import/export round-trips
//! - Partner / Partner-with / Friends-Forever / Choose-a-Background slot pairing + CI union
//! - Gem-tag comment round-tripping and malformed-tag rejection
//! - Malformed, oversized, empty, BOM, CRLF, and BiDi payloads
//! - Pre-import 100-card Commander audit and duplicate-entry folding determinism

use ef_decklist_import::{
    CI_B, CI_G, CI_R, CI_U, CI_W, COMMANDER_IMPORT_DECK_SIZE, CardGemTagMetadata, DeckEntry,
    DeckSection, DecklistFormat, GemCutTierTag, ImportAuditCard, ImportBoundsError, ImportError,
    ImportedDecklist, ImporterPartnerKind, IntaglioTag, MAX_GEM_SOCKETS, MAX_IMPORT_BYTES,
    MAX_IMPORT_LINES, MAX_LINE_QUANTITY, PartnerPairVerdict, build_commander_import_report,
    card_within_partner_ci, export_decklist, import_decklist, parse_gem_tag_comments,
    preaudit_commander_import, validate_commander_pairing, validate_raw_decklist_bounds,
};

fn canonical_commander_deck() -> ImportedDecklist {
    let mut deck = ImportedDecklist::new(DecklistFormat::MoxfieldText, 100);
    deck.commanders.push(DeckEntry::new(1, "Tymna the Weaver"));
    deck.commanders
        .push(DeckEntry::new(1, "Kraum, Ludevic's Opus"));
    deck.mainboard.push(DeckEntry::new(1, "Sol Ring"));
    deck.mainboard.push(DeckEntry::new(1, "Arcane Signet"));
    deck.mainboard
        .push(DeckEntry::new(1, "Swords to Plowshares"));
    deck.mainboard.push(DeckEntry::new(1, "Counterspell"));
    deck.sideboard.push(DeckEntry::new(1, "Deflecting Swat"));
    deck
}

#[test]
fn five_format_roundtrips_preserve_card_counts_and_determinism() {
    let base = canonical_commander_deck();
    let formats = [
        DecklistFormat::MoxfieldText,
        DecklistFormat::ArchidektText,
        DecklistFormat::MtgoText,
        DecklistFormat::MtgaText,
        DecklistFormat::EdhrecText,
    ];

    for fmt in formats {
        let exported_a = export_decklist(&base, fmt);
        let exported_b = export_decklist(&base, fmt);
        assert_eq!(
            exported_a, exported_b,
            "non-deterministic export for {fmt:?}"
        );

        let reimported = import_decklist(&exported_a, Some(fmt))
            .unwrap_or_else(|err| panic!("reimport failed for {fmt:?}: {err}"));
        let total_in: u32 = base
            .commanders
            .iter()
            .chain(base.mainboard.iter())
            .chain(base.sideboard.iter())
            .map(|e| e.quantity)
            .sum();
        let total_out: u32 = reimported
            .commanders
            .iter()
            .chain(reimported.mainboard.iter())
            .chain(reimported.sideboard.iter())
            .map(|e| e.quantity)
            .sum();
        assert_eq!(total_out, total_in, "card total drift on {fmt:?}");
        assert_eq!(
            reimported.digest,
            import_decklist(&exported_a, Some(fmt))
                .expect("repeat")
                .digest
        );
    }

    // Also verify CRLF line endings + UTF-8 BOM import cleanly.
    let moxfield_crlf = format!(
        "\u{feff}{}",
        export_decklist(&base, DecklistFormat::MoxfieldText).replace('\n', "\r\n")
    );
    let parsed_crlf =
        import_decklist(&moxfield_crlf, Some(DecklistFormat::MoxfieldText)).expect("CRLF+BOM");
    assert_eq!(parsed_crlf.commanders.len(), 2);
    assert_eq!(parsed_crlf.mainboard.len(), 4);
    assert_eq!(parsed_crlf.sideboard.len(), 1);
}

#[test]
fn partner_pairing_ci_union_and_gem_tag_comments_hold() {
    assert_eq!(
        validate_commander_pairing(&[]),
        PartnerPairVerdict::InvalidEmptyCommandZone
    );
    assert_eq!(
        validate_commander_pairing(&[("Tymna", &ImporterPartnerKind::Partner)]),
        PartnerPairVerdict::ValidSolo
    );
    assert_eq!(
        validate_commander_pairing(&[
            ("Tymna", &ImporterPartnerKind::Partner),
            ("Kraum", &ImporterPartnerKind::Partner),
        ]),
        PartnerPairVerdict::ValidPair
    );
    assert_eq!(
        validate_commander_pairing(&[
            (
                "Pir, Imaginative Rascal",
                &ImporterPartnerKind::PartnerWith {
                    target_name: Some("Toothy, Imaginary Friend".to_owned()),
                }
            ),
            (
                "Toothy, Imaginary Friend",
                &ImporterPartnerKind::PartnerWith {
                    target_name: Some("Pir, Imaginative Rascal".to_owned()),
                }
            ),
        ]),
        PartnerPairVerdict::ValidPair
    );
    assert_eq!(
        validate_commander_pairing(&[
            (
                "Pir, Imaginative Rascal",
                &ImporterPartnerKind::PartnerWith {
                    target_name: Some("Wrong Partner".to_owned()),
                }
            ),
            (
                "Toothy, Imaginary Friend",
                &ImporterPartnerKind::PartnerWith {
                    target_name: Some("Pir, Imaginative Rascal".to_owned()),
                }
            ),
        ]),
        PartnerPairVerdict::InvalidPartnerWithMismatch
    );
    assert_eq!(
        validate_commander_pairing(&[
            ("Tymna", &ImporterPartnerKind::Partner),
            ("A", &ImporterPartnerKind::Partner),
            ("B", &ImporterPartnerKind::Partner),
        ]),
        PartnerPairVerdict::InvalidTooManyCommanders
    );

    // 5-bit CI union allows WB + UR = WUBR, rejects G.
    assert!(card_within_partner_ci(
        CI_W | CI_B,
        CI_U | CI_R,
        CI_W | CI_U
    ));
    assert!(!card_within_partner_ci(CI_W | CI_B, CI_U | CI_R, CI_G));

    let tag = CardGemTagMetadata {
        card_name: "Sol|Ring\r\nPromo".to_owned(),
        socket_count: 99,
        cut_tier: GemCutTierTag::Masterwork,
        intaglio: IntaglioTag::EssexCrystal,
        starter_protected: true,
        learned_design_permanent: true,
    };
    let line = tag.to_comment_tag();
    assert!(!line.contains('\n') && !line.contains('\r'));
    let parsed = parse_gem_tag_comments(&format!(
        "{line}\n// EF_GEM|tier=bogus|intaglio=none|sockets=1|starter=1|design_perm=1|card=Bad\n// EF_GEM|unknown=1|tier=raw|intaglio=none|sockets=1|starter=0|design_perm=0|card=X\n"
    ));
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].socket_count, MAX_GEM_SOCKETS);
    assert_eq!(parsed[0].cut_tier, GemCutTierTag::Masterwork);
    assert_eq!(parsed[0].intaglio, IntaglioTag::EssexCrystal);
    assert!(parsed[0].starter_protected);
    assert!(parsed[0].learned_design_permanent);

    let deck = canonical_commander_deck();
    let report = build_commander_import_report(
        &deck,
        &[
            ("Tymna the Weaver", &ImporterPartnerKind::Partner),
            ("Kraum, Ludevic's Opus", &ImporterPartnerKind::Partner),
        ],
        CI_W | CI_B,
        CI_U | CI_R,
        |name| match name {
            "Deflecting Swat" => CI_G, // deliberate off-color sideboard violation
            "Swords to Plowshares" => CI_W,
            "Counterspell" => CI_U,
            _ => 0,
        },
        &line,
    );
    assert_eq!(report.pairing_verdict, PartnerPairVerdict::ValidPair);
    assert!(!report.color_identity.is_legal);
    assert_eq!(report.color_identity.violations.len(), 1);
    assert_eq!(
        report.color_identity.violations[0].section,
        DeckSection::Sideboard
    );
}

#[test]
fn malformed_oversized_bidi_and_preaudit_edge_cases_fail_closed() {
    assert_eq!(
        validate_raw_decklist_bounds("   \r\n\t  "),
        Err(ImportBoundsError::EmptyInput)
    );
    assert_eq!(
        import_decklist("\u{feff}\r\n   ", None),
        Err(ImportError::EmptyInput)
    );

    let too_big = "1 Plains\n".repeat((MAX_IMPORT_BYTES / 9) + 2);
    assert!(matches!(
        validate_raw_decklist_bounds(&too_big),
        Err(ImportBoundsError::InputTooLarge { .. })
    ));

    let too_many_lines = "1 Plains\n".repeat(MAX_IMPORT_LINES + 1);
    assert!(matches!(
        validate_raw_decklist_bounds(&too_many_lines),
        Err(ImportBoundsError::TooManyLines { .. })
    ));

    assert!(matches!(
        validate_raw_decklist_bounds("-1 Sol Ring"),
        Err(ImportBoundsError::InvalidLineQuantity { line_number: 1, .. })
    ));
    assert!(matches!(
        validate_raw_decklist_bounds(&format!("{} Plains", MAX_LINE_QUANTITY + 1)),
        Err(ImportBoundsError::InvalidLineQuantity { line_number: 1, .. })
    ));
    assert!(matches!(
        validate_raw_decklist_bounds("3\n"),
        Err(ImportBoundsError::InvalidLineQuantity { line_number: 1, .. })
    ));

    // BiDi control char in card name does not panic raw bounds check or Moxfield import.
    let bidi = "COMMANDER:\n1 \u{202E}Sol Ring\n\nDECK:\n1 Plains\n";
    assert!(validate_raw_decklist_bounds(bidi).is_ok());
    assert!(import_decklist(bidi, Some(DecklistFormat::MoxfieldText)).is_ok());

    // Pre-audit validates 100-card Commander, singleton violations, off-color, and bad mask.
    let mut entries = vec![
        ImportAuditCard {
            name: "Commander A".to_owned(),
            quantity: 1,
            color_identity_mask: CI_W,
            is_basic_land: false,
            is_commander: true,
            is_repeatable_allowed: false,
        },
        ImportAuditCard {
            name: "Plains".to_owned(),
            quantity: COMMANDER_IMPORT_DECK_SIZE - 1,
            color_identity_mask: CI_W,
            is_basic_land: true,
            is_commander: false,
            is_repeatable_allowed: false,
        },
    ];
    let legal = preaudit_commander_import(&entries).expect("legal 100-card");
    assert!(legal.is_legal_commander_100);
    assert_eq!(legal.total_cards, 100);

    // Invalid mask > 0x1f fails closed.
    entries[1].color_identity_mask = 0x20;
    assert!(matches!(
        preaudit_commander_import(&entries),
        Err(ImportBoundsError::InvalidColorIdentityMask { mask: 0x20, .. })
    ));

    // Duplicate non-basic folded to quantity 2 triggers singleton violation.
    entries[1].color_identity_mask = CI_W;
    entries[1].quantity = COMMANDER_IMPORT_DECK_SIZE - 3;
    entries.push(ImportAuditCard {
        name: "Sol Ring".to_owned(),
        quantity: 1,
        color_identity_mask: 0,
        is_basic_land: false,
        is_commander: false,
        is_repeatable_allowed: false,
    });
    entries.push(ImportAuditCard {
        name: "sol ring".to_owned(),
        quantity: 1,
        color_identity_mask: 0,
        is_basic_land: false,
        is_commander: false,
        is_repeatable_allowed: false,
    });
    let dup = preaudit_commander_import(&entries).expect("folded report");
    assert!(!dup.is_legal_commander_100);
    assert_eq!(dup.singleton_violations, vec![("Sol Ring".to_owned(), 2)]);
}
