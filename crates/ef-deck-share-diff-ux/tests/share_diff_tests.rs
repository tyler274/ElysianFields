//! Comprehensive integration tests for `ef-deck-share-diff-ux`.

use ef_deck_share_diff_ux::base32;
use ef_deck_share_diff_ux::crc32::crc32_ieee;
use ef_deck_share_diff_ux::{
    COLOR_IDENTITY_B, COLOR_IDENTITY_U, COLOR_IDENTITY_W, ColorPips, DeckCard, DeckFormat,
    DeckSection, DeckSnapshot, DiffKind, MAX_CARD_NAME_BYTES, MAX_CARD_QUANTITY,
    MAX_DECK_NAME_BYTES, MAX_ENTRIES, MAX_SHARE_CODE_LEN, SHARE_CODE_PREFIX, ShareDiffError,
    WarningCode, WarningSeverity, canonicalize_deck, decode_share_code, diff_decks,
    encode_share_code, fnv1a_64, json_digest, render_diff_text, showcase_deck_share_diff,
    showcase_deck_share_diff_json, verify_diff_digest,
};

fn sample_commander_deck() -> DeckSnapshot {
    DeckSnapshot::new("Azorius Control", DeckFormat::Commander)
        .with_declared_bracket(2)
        .with_commander_color_identity(COLOR_IDENTITY_W | COLOR_IDENTITY_U)
        .with_cards([
            DeckCard::new(DeckSection::Commander, "Grand Arbiter", 1)
                .with_mana_value(4)
                .with_pips(ColorPips::new(1, 1, 0, 0, 0, 0)),
            DeckCard::new(DeckSection::Main, "Sol Ring", 1)
                .with_mana_value(1)
                .with_pips(ColorPips::new(0, 0, 0, 0, 0, 0)),
            DeckCard::new(DeckSection::Main, "Swords to Plowshares", 1)
                .with_mana_value(1)
                .with_pips(ColorPips::new(1, 0, 0, 0, 0, 0)),
            DeckCard::new(DeckSection::Main, "Counterspell", 1)
                .with_mana_value(2)
                .with_pips(ColorPips::new(0, 2, 0, 0, 0, 0)),
            DeckCard::new(DeckSection::Main, "Plains", 48).with_basic_land(),
            DeckCard::new(DeckSection::Main, "Island", 48).with_basic_land(),
        ])
}

#[test]
fn base32_rfc4648_known_vectors_round_trip() {
    let vectors = [
        (&b""[..], ""),
        (&b"f"[..], "MY"),
        (&b"fo"[..], "MZXQ"),
        (&b"foo"[..], "MZXW6"),
        (&b"foob"[..], "MZXW6YQ"),
        (&b"fooba"[..], "MZXW6YTB"),
        (&b"foobar"[..], "MZXW6YTBOI"),
    ];
    for (raw, expected) in vectors {
        let encoded = base32::encode_unpadded(raw);
        assert_eq!(encoded, expected);
        let decoded = base32::decode_unpadded(&encoded).expect("decode valid base32");
        assert_eq!(decoded, raw);
    }
}

#[test]
fn base32_rejects_padding_lowercase_and_bad_quantum_length() {
    assert!(base32::decode_unpadded("MZXW6===").is_err());
    assert!(base32::decode_unpadded("mzxw6").is_err());
    assert!(base32::decode_unpadded("A").is_err());
    assert!(base32::decode_unpadded("AAA").is_err());
    assert!(base32::decode_unpadded("AAAAAA").is_err());
    assert!(base32::decode_unpadded("0189").is_err());
}

#[test]
fn base32_rejects_nonzero_canonical_trailing_bits() {
    // 'f' (0x66) encodes to "MY" where the lowest 2 bits of 'Y' (24) are 00.
    // 'Z' (25) sets the trailing bit to 1 and must fail canonical decoding.
    let err = base32::decode_unpadded("MZ").expect_err("non-zero trailing bit must fail");
    assert!(matches!(err, ShareDiffError::InvalidBase32 { .. }));
}

#[test]
fn crc32_matches_ieee_standard_check_value() {
    assert_eq!(crc32_ieee(b"123456789"), 0xCBF4_3926);
    assert_eq!(crc32_ieee(b""), 0x0000_0000);
}

#[test]
fn share_code_round_trips_losslessly() {
    let deck = sample_commander_deck();
    let code = encode_share_code(&deck).expect("encode share code");
    assert!(code.starts_with(SHARE_CODE_PREFIX));
    let (_, checksum) = code.rsplit_once('-').expect("checksum suffix");
    assert_eq!(checksum.len(), 8);

    let decoded = decode_share_code(&code).expect("decode share code");
    let canonical = canonicalize_deck(&deck).expect("canonicalize deck");
    assert_eq!(decoded, canonical);
}

#[test]
fn share_code_is_deterministic_under_input_reordering() {
    let deck_a = DeckSnapshot::new("Order Test", DeckFormat::Commander).with_cards([
        DeckCard::new(DeckSection::Main, "Zebra Spell", 1).with_mana_value(5),
        DeckCard::new(DeckSection::Maybeboard, "Alpha Note", 1).with_mana_value(1),
        DeckCard::new(DeckSection::Commander, "Beacon Lead", 1).with_mana_value(3),
        DeckCard::new(DeckSection::Main, "Alpha Spell", 2).with_mana_value(2),
    ]);
    let deck_b = DeckSnapshot::new("Order Test", DeckFormat::Commander).with_cards([
        DeckCard::new(DeckSection::Main, "Alpha Spell", 2).with_mana_value(2),
        DeckCard::new(DeckSection::Commander, "Beacon Lead", 1).with_mana_value(3),
        DeckCard::new(DeckSection::Main, "Zebra Spell", 1).with_mana_value(5),
        DeckCard::new(DeckSection::Maybeboard, "Alpha Note", 1).with_mana_value(1),
    ]);

    assert_eq!(
        encode_share_code(&deck_a).expect("encode a"),
        encode_share_code(&deck_b).expect("encode b")
    );
}

#[test]
fn share_code_coalesces_duplicate_entries_in_same_section() {
    let dup = DeckSnapshot::new("Coalesce", DeckFormat::Modern).with_cards([
        DeckCard::new(DeckSection::Main, "Lightning Bolt", 2)
            .with_mana_value(1)
            .with_pips(ColorPips::new(0, 0, 0, 1, 0, 0)),
        DeckCard::new(DeckSection::Main, "  lightning   bolt ", 2)
            .with_mana_value(1)
            .with_pips(ColorPips::new(0, 0, 0, 1, 0, 0)),
    ]);
    let code = encode_share_code(&dup).expect("encode duplicate deck");
    let decoded = decode_share_code(&code).expect("decode duplicate deck");
    assert_eq!(decoded.cards.len(), 1);
    assert_eq!(decoded.cards[0].quantity, 4);
    assert_eq!(decoded.cards[0].name, "Lightning Bolt");
}

#[test]
fn share_code_rejects_every_single_character_typo() {
    let code = encode_share_code(&sample_commander_deck()).expect("encode share code");
    let bytes = code.as_bytes();
    for idx in 0..bytes.len() {
        let mut mutated = bytes.to_vec();
        let replacement = match mutated[idx] {
            b'A' => b'B',
            b'B' => b'C',
            b'0' => b'1',
            b'-' => b'_',
            b':' => b';',
            b'E' => b'F',
            other => {
                if other.is_ascii_uppercase() {
                    b'A'
                } else {
                    b'0'
                }
            }
        };
        mutated[idx] = replacement;
        let bad = String::from_utf8(mutated).expect("ascii mutation");
        assert!(
            decode_share_code(&bad).is_err(),
            "mutation at index {idx} ({}) unexpectedly passed",
            bad
        );
    }
}

#[test]
fn share_code_rejects_wrong_prefix_and_bad_checksum_framing() {
    let code = encode_share_code(&sample_commander_deck()).expect("encode share code");
    let wrong_ver = code.replacen("EFDECK1:", "EFDECK2:", 1);
    assert!(matches!(
        decode_share_code(&wrong_ver),
        Err(ShareDiffError::InvalidPrefix { .. })
    ));

    let no_sep = code.replace('-', "");
    assert!(matches!(
        decode_share_code(&no_sep),
        Err(ShareDiffError::InvalidChecksumFormat)
    ));

    let short_crc = &code[..code.len() - 1];
    assert!(matches!(
        decode_share_code(short_crc),
        Err(ShareDiffError::InvalidChecksumFormat)
    ));
}

#[test]
fn share_code_rejects_oversized_share_code_and_payload_limits() {
    let huge = "EFDECK1:".to_string() + &"A".repeat(MAX_SHARE_CODE_LEN + 10) + "-00000000";
    assert!(matches!(
        decode_share_code(&huge),
        Err(ShareDiffError::ShareCodeTooLarge { .. })
    ));

    let too_many_entries = DeckSnapshot::new("Overflow", DeckFormat::Casual).with_cards(
        (0..=MAX_ENTRIES).map(|i| DeckCard::new(DeckSection::Main, format!("Card {i}"), 1)),
    );
    assert!(matches!(
        encode_share_code(&too_many_entries),
        Err(ShareDiffError::TooManyEntries { .. })
    ));

    let long_name = DeckSnapshot::new("X".repeat(MAX_DECK_NAME_BYTES + 1), DeckFormat::Casual);
    assert!(matches!(
        encode_share_code(&long_name),
        Err(ShareDiffError::DeckNameTooLong { .. })
    ));

    let long_card = DeckSnapshot::new("Bad Card", DeckFormat::Casual).with_card(DeckCard::new(
        DeckSection::Main,
        "Y".repeat(MAX_CARD_NAME_BYTES + 1),
        1,
    ));
    assert!(matches!(
        encode_share_code(&long_card),
        Err(ShareDiffError::InvalidCardNameLength { .. })
    ));

    let bad_qty = DeckSnapshot::new("Bad Qty", DeckFormat::Casual).with_card(DeckCard::new(
        DeckSection::Main,
        "Too Many",
        MAX_CARD_QUANTITY + 1,
    ));
    assert!(matches!(
        encode_share_code(&bad_qty),
        Err(ShareDiffError::InvalidQuantity { .. })
    ));
}

#[test]
fn share_code_rejects_zero_quantity_and_invalid_bracket() {
    let zero_qty = DeckSnapshot::new("Zero", DeckFormat::Casual).with_card(DeckCard::new(
        DeckSection::Main,
        "Ghost Card",
        0,
    ));
    assert!(matches!(
        encode_share_code(&zero_qty),
        Err(ShareDiffError::InvalidQuantity { .. })
    ));

    let bad_bracket =
        DeckSnapshot::new("Bad Bracket", DeckFormat::Commander).with_declared_bracket(6);
    assert!(matches!(
        encode_share_code(&bad_bracket),
        Err(ShareDiffError::InvalidBracket { actual: 6 })
    ));
}

#[test]
fn share_code_rejects_truncated_and_trailing_bytes_in_payload() {
    let deck = sample_commander_deck();
    let code = encode_share_code(&deck).expect("encode share code");
    let body = code
        .strip_prefix(SHARE_CODE_PREFIX)
        .expect("prefix")
        .split_once('-')
        .expect("sep")
        .0;
    let mut raw = base32::decode_unpadded(body).expect("decode payload");

    // Trailing byte
    raw.push(0x00);
    let mut bad_code = format!("{SHARE_CODE_PREFIX}{}", base32::encode_unpadded(&raw));
    let crc = crc32_ieee(bad_code.as_bytes());
    bad_code.push_str(&format!("-{crc:08X}"));
    assert!(matches!(
        decode_share_code(&bad_code),
        Err(ShareDiffError::TrailingBytes { remaining: 1 })
    ));

    // Truncated payload
    raw.truncate(3);
    let mut trunc_code = format!("{SHARE_CODE_PREFIX}{}", base32::encode_unpadded(&raw));
    let tcrc = crc32_ieee(trunc_code.as_bytes());
    trunc_code.push_str(&format!("-{tcrc:08X}"));
    assert!(matches!(
        decode_share_code(&trunc_code),
        Err(ShareDiffError::TruncatedPayload { .. })
    ));
}

#[test]
fn share_code_rejects_invalid_version_and_reserved_flag_bits() {
    let bad_payload = [99u8, 1, 0, 0, 0, 0];
    let mut bad_code = format!(
        "{SHARE_CODE_PREFIX}{}",
        base32::encode_unpadded(&bad_payload)
    );
    let crc = crc32_ieee(bad_code.as_bytes());
    bad_code.push_str(&format!("-{crc:08X}"));
    assert!(matches!(
        decode_share_code(&bad_code),
        Err(ShareDiffError::UnsupportedVersion {
            actual: 99,
            supported: 1
        })
    ));

    let bad_ci = DeckSnapshot::new("Flags", DeckFormat::Commander)
        .with_commander_color_identity(0b1000_0000);
    assert!(matches!(
        encode_share_code(&bad_ci),
        Err(ShareDiffError::InvalidFlagBits { .. })
    ));
}

#[test]
fn diff_classifies_added_removed_and_quantity_changed() {
    let before = DeckSnapshot::new("Before", DeckFormat::Modern).with_cards([
        DeckCard::new(DeckSection::Main, "Opt", 2).with_mana_value(1),
        DeckCard::new(DeckSection::Main, "Cancel", 1).with_mana_value(3),
    ]);
    let after = DeckSnapshot::new("After", DeckFormat::Modern).with_cards([
        DeckCard::new(DeckSection::Main, "Opt", 4).with_mana_value(1),
        DeckCard::new(DeckSection::Main, "Counterspell", 2).with_mana_value(2),
    ]);

    let report = diff_decks(&before, &after).expect("diff decks");
    assert_eq!(report.summary.added_rows, 1);
    assert_eq!(report.summary.removed_rows, 1);
    assert_eq!(report.summary.quantity_changed_rows, 1);
    assert_eq!(report.summary.moved_section_rows, 0);
    assert_eq!(report.summary.total_card_count_delta, 3);

    let sum_deltas: i32 = report.rows.iter().map(|r| r.delta).sum();
    assert_eq!(i64::from(sum_deltas), report.summary.total_card_count_delta);
    assert!(
        report
            .rows
            .iter()
            .any(|r| r.kind == DiffKind::Added && r.card_name == "Counterspell" && r.delta == 2)
    );
    assert!(
        report
            .rows
            .iter()
            .any(|r| r.kind == DiffKind::Removed && r.card_name == "Cancel" && r.delta == -1)
    );
    assert!(report.rows.iter().any(|r| {
        r.kind == DiffKind::QuantityChanged
            && r.card_name == "Opt"
            && r.before_qty == 2
            && r.after_qty == 4
            && r.delta == 2
    }));
}

#[test]
fn diff_classifies_pure_section_moves_across_all_sections() {
    let before = DeckSnapshot::new("Moves", DeckFormat::Commander).with_cards([
        DeckCard::new(DeckSection::Main, "Arcane Signet", 1).with_mana_value(2),
        DeckCard::new(DeckSection::Sideboard, "Duress", 1).with_mana_value(1),
    ]);
    let after = DeckSnapshot::new("Moves", DeckFormat::Commander).with_cards([
        DeckCard::new(DeckSection::Maybeboard, "Arcane Signet", 1).with_mana_value(2),
        DeckCard::new(DeckSection::Main, "Duress", 1).with_mana_value(1),
    ]);

    let report = diff_decks(&before, &after).expect("diff decks");
    assert_eq!(report.summary.moved_section_rows, 2);
    assert_eq!(report.summary.added_rows, 0);
    assert_eq!(report.summary.removed_rows, 0);
    assert_eq!(report.summary.total_card_count_delta, 0);
    assert_eq!(report.summary.section_deltas.main, 0);
    assert_eq!(report.summary.section_deltas.sideboard, -1);
    assert_eq!(report.summary.section_deltas.maybeboard, 1);

    assert!(report.rows.iter().any(|r| {
        r.kind == DiffKind::MovedSection
            && r.card_name == "Arcane Signet"
            && r.from_section == Some(DeckSection::Main)
            && r.to_section == Some(DeckSection::Maybeboard)
            && r.moved_qty == 1
            && r.delta == 0
    }));
    assert!(report.rows.iter().any(|r| {
        r.kind == DiffKind::MovedSection
            && r.card_name == "Duress"
            && r.from_section == Some(DeckSection::Sideboard)
            && r.to_section == Some(DeckSection::Main)
            && r.moved_qty == 1
            && r.delta == 0
    }));
}

#[test]
fn diff_handles_partial_move_plus_addition_conserving_counts() {
    let before = DeckSnapshot::new("Split", DeckFormat::Modern)
        .with_card(DeckCard::new(DeckSection::Main, "Negate", 2).with_mana_value(2));
    let after = DeckSnapshot::new("Split", DeckFormat::Modern).with_cards([
        DeckCard::new(DeckSection::Main, "Negate", 1).with_mana_value(2),
        DeckCard::new(DeckSection::Sideboard, "Negate", 2).with_mana_value(2),
    ]);

    let report = diff_decks(&before, &after).expect("diff decks");
    assert_eq!(report.summary.moved_section_rows, 1);
    assert_eq!(report.summary.added_rows, 1);
    assert_eq!(report.summary.total_card_count_before, 2);
    assert_eq!(report.summary.total_card_count_after, 3);
    assert_eq!(report.summary.total_card_count_delta, 1);
    let sum_deltas: i32 = report.rows.iter().map(|r| r.delta).sum();
    assert_eq!(i64::from(sum_deltas), 1);
}

#[test]
fn diff_handles_partial_move_plus_removal_conserving_counts() {
    let before = DeckSnapshot::new("Trim", DeckFormat::Modern)
        .with_card(DeckCard::new(DeckSection::Main, "Fatal Push", 3).with_mana_value(1));
    let after = DeckSnapshot::new("Trim", DeckFormat::Modern)
        .with_card(DeckCard::new(DeckSection::Sideboard, "Fatal Push", 1).with_mana_value(1));

    let report = diff_decks(&before, &after).expect("diff decks");
    assert_eq!(report.summary.moved_section_rows, 1);
    assert_eq!(report.summary.removed_rows, 1);
    assert_eq!(report.summary.quantity_changed_rows, 0);
    assert_eq!(report.summary.total_card_count_delta, -2);
    let sum_deltas: i32 = report.rows.iter().map(|r| r.delta).sum();
    assert_eq!(i64::from(sum_deltas), -2);
}

#[test]
fn diff_computes_exact_mana_curve_and_avg_mv_x100_deltas() {
    let before = DeckSnapshot::new("Curve A", DeckFormat::Casual).with_cards([
        DeckCard::new(DeckSection::Main, "Zero Spell", 1).with_mana_value(0),
        DeckCard::new(DeckSection::Main, "Two Spell", 1).with_mana_value(2),
        DeckCard::new(DeckSection::Main, "Titan", 1).with_mana_value(9),
        DeckCard::new(DeckSection::Main, "Plains", 2).with_basic_land(),
    ]);
    let after = DeckSnapshot::new("Curve B", DeckFormat::Casual).with_cards([
        DeckCard::new(DeckSection::Main, "One Spell", 2).with_mana_value(1),
        DeckCard::new(DeckSection::Main, "Four Spell", 1).with_mana_value(4),
        DeckCard::new(DeckSection::Main, "Seven Spell", 1).with_mana_value(7),
        DeckCard::new(DeckSection::Main, "Plains", 1).with_basic_land(),
    ]);

    let report = diff_decks(&before, &after).expect("diff decks");
    assert_eq!(report.summary.mana_curve_before, [1, 0, 1, 0, 0, 0, 0, 1]);
    assert_eq!(report.summary.mana_curve_after, [0, 2, 0, 0, 1, 0, 0, 1]);
    assert_eq!(report.summary.mana_curve_delta, [-1, 2, -1, 0, 1, 0, 0, 0]);
    // Before: (0 + 2 + 9) / 3 = 11 / 3 => 367 (half-up)
    assert_eq!(report.summary.avg_mv_x100_before, 367);
    // After: (1 + 1 + 4 + 7) / 4 = 13 / 4 => 325
    assert_eq!(report.summary.avg_mv_x100_after, 325);
    assert_eq!(report.summary.avg_mv_x100_delta, -42);
    assert_eq!(report.summary.land_count_delta, -1);
    assert_eq!(report.summary.nonland_count_delta, 1);
}

#[test]
fn diff_computes_color_pip_deltas_for_all_six_symbols() {
    let before = DeckSnapshot::new("Pips A", DeckFormat::Casual).with_card(
        DeckCard::new(DeckSection::Main, "Hybrid Test", 1)
            .with_mana_value(6)
            .with_pips(ColorPips::new(1, 2, 0, 1, 0, 1)),
    );
    let after = DeckSnapshot::new("Pips B", DeckFormat::Casual).with_card(
        DeckCard::new(DeckSection::Main, "Hybrid Test", 2)
            .with_mana_value(6)
            .with_pips(ColorPips::new(2, 1, 1, 0, 3, 2)),
    );

    let report = diff_decks(&before, &after).expect("diff decks");
    assert_eq!(
        report.summary.color_pips_before,
        ColorPips::new(1, 2, 0, 1, 0, 1)
    );
    assert_eq!(
        report.summary.color_pips_after,
        ColorPips::new(4, 2, 2, 0, 6, 4)
    );
    assert_eq!(report.summary.color_pips_delta.w, 3);
    assert_eq!(report.summary.color_pips_delta.u, 0);
    assert_eq!(report.summary.color_pips_delta.b, 2);
    assert_eq!(report.summary.color_pips_delta.r, -1);
    assert_eq!(report.summary.color_pips_delta.g, 6);
    assert_eq!(report.summary.color_pips_delta.c, 3);
}

#[test]
fn diff_flags_commander_legality_and_color_identity_warnings() {
    let before = sample_commander_deck();
    let after = DeckSnapshot::new("Illegal Cmdr", DeckFormat::Commander)
        .with_commander_color_identity(COLOR_IDENTITY_W | COLOR_IDENTITY_U)
        .with_cards([
            DeckCard::new(DeckSection::Main, "Sol Ring", 2).with_mana_value(1),
            DeckCard::new(DeckSection::Main, "Lightning Bolt", 1)
                .with_mana_value(1)
                .with_pips(ColorPips::new(0, 0, 0, 1, 0, 0)),
            DeckCard::new(DeckSection::Main, "Banned Relic", 1)
                .with_mana_value(0)
                .with_banned(),
            DeckCard::new(DeckSection::Sideboard, "Wish Card", 1).with_mana_value(3),
        ]);

    let report = diff_decks(&before, &after).expect("diff decks");
    let codes: Vec<WarningCode> = report.warnings.iter().map(|w| w.code).collect();
    assert!(codes.contains(&WarningCode::DeckSizeInvalid));
    assert!(codes.contains(&WarningCode::MissingCommander));
    assert!(codes.contains(&WarningCode::DuplicateSingletonViolation));
    assert!(codes.contains(&WarningCode::ColorIdentityViolation));
    assert!(codes.contains(&WarningCode::BannedCardPresent));
    assert!(codes.contains(&WarningCode::SideboardSizeExceeded));
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.severity == WarningSeverity::Error)
    );
}

#[test]
fn diff_flags_four_copy_limit_and_sideboard_limit_in_modern() {
    let before = DeckSnapshot::new("Modern Base", DeckFormat::Modern)
        .with_card(DeckCard::new(DeckSection::Main, "Island", 60).with_basic_land());
    let after = DeckSnapshot::new("Modern Illegal", DeckFormat::Modern).with_cards([
        DeckCard::new(DeckSection::Main, "Lightning Bolt", 3).with_mana_value(1),
        DeckCard::new(DeckSection::Sideboard, "Lightning Bolt", 2).with_mana_value(1),
        DeckCard::new(DeckSection::Sideboard, "Extra Board", 14).with_mana_value(2),
        DeckCard::new(DeckSection::Main, "Mountain", 50).with_basic_land(),
    ]);

    let report = diff_decks(&before, &after).expect("diff decks");
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.code == WarningCode::DeckSizeInvalid)
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.code == WarningCode::SideboardSizeExceeded)
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.code == WarningCode::CopyLimitExceeded
                && w.card_name.as_deref() == Some("Lightning Bolt"))
    );
}

#[test]
fn diff_flags_bracket_escalation_when_game_changers_added() {
    let before = sample_commander_deck();
    let mut after = before.clone();
    after.cards.push(
        DeckCard::new(DeckSection::Main, "Strong Tutor", 1)
            .with_mana_value(1)
            .with_pips(ColorPips::new(1, 0, 0, 0, 0, 0))
            .with_game_changer(),
    );

    let report = diff_decks(&before, &after).expect("diff decks");
    assert_eq!(report.summary.implied_bracket_before, 2);
    assert_eq!(report.summary.implied_bracket_after, 3);
    assert_eq!(report.summary.game_changers_delta, 1);
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.code == WarningCode::BracketEscalation)
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.code == WarningCode::GameChangersChanged)
    );
}

#[test]
fn diff_identical_decks_produce_zero_rows_and_zero_deltas() {
    let deck = sample_commander_deck();
    let report = diff_decks(&deck, &deck).expect("diff identical decks");
    assert!(report.rows.is_empty());
    assert_eq!(report.summary.unchanged_entries, deck.cards.len() as u32);
    assert_eq!(report.summary.total_card_count_delta, 0);
    assert_eq!(report.summary.avg_mv_x100_delta, 0);
    assert!(report.summary.color_pips_delta.is_zero());
    assert_eq!(report.summary.mana_curve_delta, [0; 8]);
    assert_eq!(report.before_digest, report.after_digest);
}

#[test]
fn diff_report_json_round_trip_and_digest_verification() {
    let showcase = showcase_deck_share_diff().expect("showcase");
    assert!(verify_diff_digest(&showcase.report).expect("verify digest"));

    let json = showcase_deck_share_diff_json().expect("showcase json");
    let round_tripped: ef_deck_share_diff_ux::ShowcaseDeckShareDiff =
        serde_json::from_str(&json).expect("deserialize showcase json");
    assert_eq!(round_tripped, showcase);
    assert!(verify_diff_digest(&round_tripped.report).expect("verify round-tripped digest"));

    let mut tampered = round_tripped.report.clone();
    tampered.summary.total_card_count_delta += 1;
    assert!(!verify_diff_digest(&tampered).expect("tampered digest must fail"));
}

#[test]
fn diff_line_numbers_are_sequential_and_text_renderer_includes_summary() {
    let showcase = showcase_deck_share_diff().expect("showcase");
    for (idx, row) in showcase.report.rows.iter().enumerate() {
        assert_eq!(row.line_number, (idx as u32) + 1);
        assert_eq!(row.marker, row.kind.marker());
        assert!(row.display_line.starts_with(row.marker));
    }

    let rendered = render_diff_text(&showcase.report);
    assert!(rendered.contains("Dimir Echoes v1"));
    assert!(rendered.contains("Dimir Echoes v2"));
    assert!(rendered.contains("Curve delta"));
    assert!(rendered.contains("Pip delta W/U/B/R/G/C"));
}

#[test]
fn fnv1a_64_matches_known_vectors_and_json_digest_is_deterministic() {
    assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(fnv1a_64(b"a"), 0xaf63_dc4c_8601_ec8c);
    assert_eq!(fnv1a_64(b"foobar"), 0x8594_4171_f739_67e8);

    let deck = sample_commander_deck();
    let d1 = json_digest(&deck).expect("digest 1");
    let d2 = json_digest(&deck).expect("digest 2");
    assert_eq!(d1, d2);
}

#[test]
fn empty_deck_avg_mv_is_zero_and_share_code_round_trips() {
    let empty = DeckSnapshot::new("", DeckFormat::Casual);
    let code = encode_share_code(&empty).expect("encode empty");
    let decoded = decode_share_code(&code).expect("decode empty");
    assert_eq!(decoded, empty);

    let report = diff_decks(&empty, &empty).expect("diff empty");
    assert_eq!(report.summary.avg_mv_x100_before, 0);
    assert_eq!(report.summary.avg_mv_x100_after, 0);
    assert_eq!(report.summary.avg_mv_x100_delta, 0);
}

#[test]
fn format_change_emits_info_warning_and_commander_color_mask_formats() {
    let before = DeckSnapshot::new("Morph", DeckFormat::Commander)
        .with_commander_color_identity(COLOR_IDENTITY_B)
        .with_card(DeckCard::new(DeckSection::Commander, "Black Lead", 1).with_mana_value(3));
    let after = DeckSnapshot::new("Morph", DeckFormat::Standard)
        .with_card(DeckCard::new(DeckSection::Main, "Mountain", 60).with_basic_land());

    let report = diff_decks(&before, &after).expect("diff format change");
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.code == WarningCode::FormatChanged && w.severity == WarningSeverity::Info)
    );
    assert!(
        report
            .warnings
            .iter()
            .all(|w| w.code != WarningCode::DeckSizeInvalid)
    );
}

#[test]
fn showcase_share_codes_rows_and_rendered_text_are_ascii_only() {
    let showcase = showcase_deck_share_diff().expect("showcase");
    assert!(showcase.before_share_code.is_ascii());
    assert!(showcase.after_share_code.is_ascii());
    assert!(showcase.rendered_text.is_ascii());

    for row in &showcase.report.rows {
        assert!(row.card_name.is_ascii());
        assert!(row.normalized_name.is_ascii());
        assert!(row.marker.is_ascii());
        assert!(row.display_line.is_ascii());
    }
    for warning in &showcase.report.warnings {
        assert!(warning.message.is_ascii());
    }

    let json = showcase_deck_share_diff_json().expect("showcase json");
    assert!(json.is_ascii(), "showcase JSON must be ASCII-only");
}

#[test]
fn showcase_snapshot_is_byte_identical_and_deterministic() {
    let json_1 = showcase_deck_share_diff_json().expect("showcase json 1");
    let json_2 = showcase_deck_share_diff_json().expect("showcase json 2");
    assert_eq!(json_1, json_2);
    assert!(json_1.is_ascii());

    let parsed: ef_deck_share_diff_ux::ShowcaseDeckShareDiff =
        serde_json::from_str(&json_1).expect("deserialize showcase");
    let json_3 = serde_json::to_string_pretty(&parsed).expect("re-serialize showcase");
    assert_eq!(json_3, json_1);
    assert!(verify_diff_digest(&parsed.report).expect("digest verifies"));
}
