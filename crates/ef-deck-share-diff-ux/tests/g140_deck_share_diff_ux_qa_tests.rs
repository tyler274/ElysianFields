#![forbid(unsafe_code)]

use ef_deck_share_diff_ux::{
    COLOR_IDENTITY_B, COLOR_IDENTITY_U, ColorPips, DIFF_EXPORT_KANI_HARNESS_COUNT, DeckCard,
    DeckExportTarget, DeckFormat, DeckSection, DeckSharePrivacyMode, DeckSnapshot, DiffExportError,
    ExportLegalityMode, GemCutTier, IntaglioGrade, MAX_CARD_QUANTITY, MAX_EXPORT_CARD_QTY,
    MAX_ROGUELIKE_UPGRADE_BPS, MAX_SHARE_CODE_LEN, PRIVACY_SHARE_PREFIX, PrivacyShareError,
    REDACTED_DECK_LABEL, SHARE_CODE_PREFIX, ShareDiffError, ShowcaseDeckShareDiff, SimpleDeckEntry,
    canonicalize_deck, compute_symmetric_deck_diff, compute_upgrade_power_delta_bps,
    decode_privacy_share_code, decode_share_code, diff_qty_conservation_pure,
    effective_upgrade_power_bps, encode_privacy_share_code, encode_share_code, fnv1a_64,
    format_bounded_deck_export, is_sanitized_export_safe_pure, json_digest,
    sanitize_export_card_name, showcase_deck_share_diff, showcase_deck_share_diff_json,
    verify_diff_digest,
};

fn sample_commander_deck() -> DeckSnapshot {
    DeckSnapshot::new("Obsidian Archive", DeckFormat::Commander)
        .with_declared_bracket(3)
        .with_commander_color_identity(COLOR_IDENTITY_U | COLOR_IDENTITY_B)
        .with_cards([
            DeckCard::new(DeckSection::Main, "Swamp", 2).with_basic_land(),
            DeckCard::new(DeckSection::Main, "Sol Ring", 1).with_mana_value(1),
            DeckCard::new(DeckSection::Main, "swamp", 3).with_basic_land(),
            DeckCard::new(DeckSection::Commander, "Secret Archivist", 1)
                .with_mana_value(4)
                .with_pips(ColorPips::new(0, 1, 1, 0, 0, 0)),
            DeckCard::new(DeckSection::Main, "Hidden Combo Piece", 1).with_mana_value(3),
            DeckCard::new(DeckSection::Sideboard, "Sideboard Trap", 1).with_mana_value(2),
            DeckCard::new(DeckSection::Maybeboard, "Maybeboard Spec", 1).with_mana_value(5),
        ])
}

#[test]
fn share_code_roundtrip_canonicalization_and_tamper_rejection() {
    let deck = sample_commander_deck();
    let canonical = canonicalize_deck(&deck).unwrap();
    let code = encode_share_code(&deck).unwrap();
    assert!(code.starts_with(SHARE_CODE_PREFIX));
    assert!(code.is_ascii());

    let decoded = decode_share_code(&code).unwrap();
    assert_eq!(decoded, canonical);
    assert_eq!(decoded.cards.len(), 6);
    assert_eq!(encode_share_code(&decoded).unwrap(), code);

    // Wrong prefix, missing checksum separator, bad CRC, and oversized code fail closed.
    assert!(matches!(
        decode_share_code("BADPREFIX:AAAA-00000000"),
        Err(ShareDiffError::InvalidPrefix { .. })
    ));
    assert!(matches!(
        decode_share_code(&format!("{SHARE_CODE_PREFIX}NODASH")),
        Err(ShareDiffError::InvalidChecksumFormat)
    ));

    let mut flipped_crc = code.clone();
    let last = flipped_crc.pop().unwrap();
    flipped_crc.push(if last == '0' { '1' } else { '0' });
    assert!(matches!(
        decode_share_code(&flipped_crc),
        Err(ShareDiffError::ChecksumMismatch { .. })
    ));

    let oversized = "A".repeat(MAX_SHARE_CODE_LEN + 1);
    assert!(matches!(
        decode_share_code(&oversized),
        Err(ShareDiffError::ShareCodeTooLarge { .. })
    ));

    // Invalid quantities rejected during encoding.
    let zero_qty = DeckSnapshot::new("Bad", DeckFormat::Commander).with_cards([DeckCard::new(
        DeckSection::Main,
        "Island",
        0,
    )]);
    assert!(matches!(
        encode_share_code(&zero_qty),
        Err(ShareDiffError::InvalidQuantity { .. })
    ));
    let over_qty = DeckSnapshot::new("Bad", DeckFormat::Commander).with_cards([DeckCard::new(
        DeckSection::Main,
        "Island",
        MAX_CARD_QUANTITY + 1,
    )]);
    assert!(matches!(
        encode_share_code(&over_qty),
        Err(ShareDiffError::InvalidQuantity { .. })
    ));
}

#[test]
fn privacy_share_code_roundtrip_redaction_and_dual_checksum_rejection() {
    let deck = sample_commander_deck();
    let mut fnv_commit = None;
    let mut crc_commit = None;

    for mode in [
        DeckSharePrivacyMode::HostValidationOnly,
        DeckSharePrivacyMode::RevealCommandersOnly,
        DeckSharePrivacyMode::FullOpenDecklists,
    ] {
        let code = encode_privacy_share_code(&deck, mode).unwrap();
        assert!(code.starts_with(PRIVACY_SHARE_PREFIX));
        assert!(code.is_ascii());

        let decoded = decode_privacy_share_code(&code).unwrap();
        assert_eq!(decoded.privacy_mode, mode);
        assert!(decoded.satisfies_privacy_contract());
        assert_eq!(decoded.original_section_counts.commander, 1);
        assert_eq!(decoded.original_section_counts.main, 7);
        assert_eq!(decoded.original_section_counts.sideboard, 1);
        assert_eq!(decoded.original_section_counts.maybeboard, 1);

        match fnv_commit {
            None => fnv_commit = Some(decoded.deck_commitment_fnv1a64),
            Some(expected) => assert_eq!(decoded.deck_commitment_fnv1a64, expected),
        }
        match crc_commit {
            None => crc_commit = Some(decoded.deck_commitment_crc32),
            Some(expected) => assert_eq!(decoded.deck_commitment_crc32, expected),
        }

        match mode {
            DeckSharePrivacyMode::HostValidationOnly => {
                assert_eq!(decoded.snapshot.name, REDACTED_DECK_LABEL);
                assert!(decoded.snapshot.cards.is_empty());
                assert!(!decoded.leaks_any_name(&[
                    "Obsidian Archive",
                    "Secret Archivist",
                    "Hidden Combo Piece",
                    "Sideboard Trap",
                ]));
            }
            DeckSharePrivacyMode::RevealCommandersOnly => {
                assert_eq!(decoded.snapshot.cards.len(), 1);
                assert_eq!(decoded.snapshot.cards[0].section, DeckSection::Commander);
                assert!(!decoded.leaks_any_name(&["Hidden Combo Piece", "Sideboard Trap"]));
            }
            DeckSharePrivacyMode::FullOpenDecklists => {
                assert_eq!(decoded.snapshot.cards.len(), 6);
            }
        }
    }

    // Tampered dual checksums fail closed.
    let open_code =
        encode_privacy_share_code(&deck, DeckSharePrivacyMode::FullOpenDecklists).unwrap();
    assert!(matches!(
        decode_privacy_share_code("EFDECK1:AAA-00000000"),
        Err(PrivacyShareError::InvalidPrefix { .. })
    ));
    assert!(matches!(
        decode_privacy_share_code(&format!("{PRIVACY_SHARE_PREFIX}ONLYONE-00000000")),
        Err(PrivacyShareError::InvalidChecksumFormat)
    ));

    let mut bad_fnv = open_code.clone();
    let tail = bad_fnv.pop().unwrap();
    bad_fnv.push(if tail == '0' { '1' } else { '0' });
    assert!(matches!(
        decode_privacy_share_code(&bad_fnv),
        Err(PrivacyShareError::Fnv1aMismatch { .. })
    ));

    let (left, fnv_part) = open_code.rsplit_once('-').unwrap();
    let (body, crc_part) = left.rsplit_once('-').unwrap();
    let mut crc_chars: Vec<char> = crc_part.chars().collect();
    crc_chars[0] = if crc_chars[0] == '0' { '1' } else { '0' };
    let bad_crc_str: String = crc_chars.into_iter().collect();
    let bad_crc = format!("{body}-{bad_crc_str}-{fnv_part}");
    assert!(matches!(
        decode_privacy_share_code(&bad_crc),
        Err(PrivacyShareError::Crc32Mismatch { .. })
    ));
}

#[test]
fn symmetric_diff_conservation_sanitization_and_legality_guards() {
    assert_eq!(DIFF_EXPORT_KANI_HARNESS_COUNT, 2);
    assert_eq!(diff_qty_conservation_pure(0, u64::MAX), (u64::MAX, 0));
    assert_eq!(diff_qty_conservation_pure(u64::MAX, 0), (0, u64::MAX));
    assert_eq!(diff_qty_conservation_pure(42, 42), (0, 0));

    // Control, non-ASCII, and markup delimiters rejected by sanitizer predicate.
    for b in 0_u8..=0x1f {
        assert!(!is_sanitized_export_safe_pure(b));
    }
    for b in [0x7f, 0x80, 0xff, b'<', b'>', b'"', b'\\'] {
        assert!(!is_sanitized_export_safe_pure(b));
    }
    assert!(is_sanitized_export_safe_pure(b'A'));
    assert_eq!(sanitize_export_card_name("<>\"\\ \t\n"), "");

    // Maybeboard entries ignored; case-insensitive coalescing; strict conservation.
    let before = vec![
        SimpleDeckEntry {
            section: DeckSection::Main,
            card_name: "Forest".to_owned(),
            quantity: 3,
        },
        SimpleDeckEntry {
            section: DeckSection::Main,
            card_name: "forest".to_owned(),
            quantity: 2,
        },
        SimpleDeckEntry {
            section: DeckSection::Maybeboard,
            card_name: "Ignored Spec".to_owned(),
            quantity: 4,
        },
    ];
    let after = vec![
        SimpleDeckEntry {
            section: DeckSection::Main,
            card_name: "Forest".to_owned(),
            quantity: 4,
        },
        SimpleDeckEntry {
            section: DeckSection::Sideboard,
            card_name: "Veil of Summer".to_owned(),
            quantity: 2,
        },
    ];
    let fwd = compute_symmetric_deck_diff(&before, &after).unwrap();
    let rev = compute_symmetric_deck_diff(&after, &before).unwrap();
    assert!(fwd.conserved && rev.conserved);
    assert_eq!(fwd.before_total, 5);
    assert_eq!(fwd.after_total, 6);
    assert_eq!(fwd.added_total, 2);
    assert_eq!(fwd.removed_total, 1);
    assert_eq!(rev.added_total, fwd.removed_total);
    assert_eq!(rev.removed_total, fwd.added_total);
    assert_eq!(
        fwd.before_total + fwd.added_total,
        fwd.after_total + fwd.removed_total
    );

    // Invalid quantities and markup-only card names fail closed.
    let bad_qty_zero = [SimpleDeckEntry {
        section: DeckSection::Main,
        card_name: "Island".to_owned(),
        quantity: 0,
    }];
    assert_eq!(
        compute_symmetric_deck_diff(&bad_qty_zero, &[]),
        Err(DiffExportError::InvalidQuantity { qty: 0 })
    );
    let bad_qty_hi = [SimpleDeckEntry {
        section: DeckSection::Main,
        card_name: "Island".to_owned(),
        quantity: MAX_EXPORT_CARD_QTY + 1,
    }];
    assert_eq!(
        format_bounded_deck_export(DeckExportTarget::Arena, &bad_qty_hi, 20),
        Err(DiffExportError::InvalidQuantity {
            qty: MAX_EXPORT_CARD_QTY + 1
        })
    );
    let bad_name = [SimpleDeckEntry {
        section: DeckSection::Main,
        card_name: "<>\"\\".to_owned(),
        quantity: 1,
    }];
    assert_eq!(
        format_bounded_deck_export(DeckExportTarget::Moxfield, &bad_name, 20),
        Err(DiffExportError::EmptyCardName)
    );

    // CompetitiveStrict enforces strictly 0 power bonus; RoguelikeExtraction caps at 1500 bps.
    assert_eq!(
        effective_upgrade_power_bps(
            ExportLegalityMode::CompetitiveStrict,
            GemCutTier::Flawless,
            IntaglioGrade::EssexCrystalMasterwork
        ),
        0
    );
    assert_eq!(
        compute_upgrade_power_delta_bps(
            ExportLegalityMode::CompetitiveStrict,
            GemCutTier::Raw,
            IntaglioGrade::None,
            GemCutTier::Flawless,
            IntaglioGrade::EssexCrystalMasterwork
        ),
        0
    );
    assert_eq!(
        effective_upgrade_power_bps(
            ExportLegalityMode::RoguelikeExtraction,
            GemCutTier::Flawless,
            IntaglioGrade::EssexCrystalMasterwork
        ),
        MAX_ROGUELIKE_UPGRADE_BPS
    );
}

#[test]
fn showcase_diff_digest_verification_and_json_roundtrip() {
    let run_a = showcase_deck_share_diff().unwrap();
    let run_b = showcase_deck_share_diff().unwrap();
    assert_eq!(run_a, run_b);
    assert_eq!(run_a.before_share_code, run_b.before_share_code);
    assert_eq!(run_a.after_share_code, run_b.after_share_code);
    assert_eq!(run_a.rendered_text, run_b.rendered_text);
    assert!(run_a.rendered_text.is_ascii());
    assert!(verify_diff_digest(&run_a.report).unwrap());

    let mut tampered = run_a.report.clone();
    tampered.summary.added_rows = tampered.summary.added_rows.saturating_add(1);
    assert!(!verify_diff_digest(&tampered).unwrap());

    let json_a = showcase_deck_share_diff_json().unwrap();
    let json_b = showcase_deck_share_diff_json().unwrap();
    assert_eq!(json_a, json_b);
    assert!(json_a.is_ascii());

    let decoded: ShowcaseDeckShareDiff = serde_json::from_str(&json_a).unwrap();
    assert_eq!(decoded, run_a);
    assert_eq!(json_digest(&decoded).unwrap(), json_digest(&run_a).unwrap());
    assert_eq!(fnv1a_64(json_a.as_bytes()), fnv1a_64(json_b.as_bytes()));
}
