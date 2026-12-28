#![forbid(unsafe_code)]

use ef_deck_share_diff_ux::{
    COLOR_IDENTITY_B, COLOR_IDENTITY_G, COLOR_IDENTITY_R, COLOR_IDENTITY_U, COLOR_IDENTITY_W,
    ColorPips, DeckCard, DeckExportTarget, DeckFormat, DeckSection, DeckSharePrivacyMode,
    DeckSnapshot, DeckTextExportFormat, DiffExportError, DiffKind, ExportLegalityMode, GemCutTier,
    IntaglioGrade, LapidaryCardUpgrade, LapidaryDiffKind, MAX_CARD_QUANTITY, MAX_ENTRIES,
    MAX_EXPORT_CARD_QTY, MAX_EXPORT_LINE_BYTES, MAX_EXPORT_LINES, MAX_ROGUELIKE_UPGRADE_BPS,
    MAX_SHARE_CODE_LEN, PRIVACY_SHARE_PREFIX, PrivacyShareError, REDACTED_DECK_LABEL,
    SHARE_CODE_PREFIX, ShareDiffError, SimpleDeckEntry, WarningCode, WarningSeverity,
    compute_symmetric_deck_diff, compute_upgrade_power_delta_bps, decode_privacy_share_code,
    decode_share_code, diff_decks, diff_lapidary_upgrades, diff_qty_conservation_pure,
    effective_upgrade_power_bps, encode_privacy_share_code, encode_share_code,
    format_bounded_deck_export, format_deck_delta_text, format_privacy_deck_text,
    is_sanitized_export_safe_pure, project_deck_for_privacy, render_diff_text,
    sanitize_export_card_name, verify_diff_digest,
};

fn azorius_snapshot(name: &str) -> DeckSnapshot {
    DeckSnapshot::new(name, DeckFormat::Commander)
        .with_declared_bracket(3)
        .with_commander_color_identity(COLOR_IDENTITY_W | COLOR_IDENTITY_U)
        .with_cards([
            DeckCard::new(DeckSection::Commander, "Yorion, Sky Nomad", 1)
                .with_mana_value(5)
                .with_pips(ColorPips::new(2, 2, 0, 0, 0, 0)),
            DeckCard::new(DeckSection::Main, "Sol Ring", 1)
                .with_mana_value(1)
                .with_pips(ColorPips::new(0, 0, 0, 0, 0, 0)),
            DeckCard::new(DeckSection::Main, "Swords to Plowshares", 1)
                .with_mana_value(1)
                .with_pips(ColorPips::new(1, 0, 0, 0, 0, 0)),
            DeckCard::new(DeckSection::Main, "Counterspell", 1)
                .with_mana_value(2)
                .with_pips(ColorPips::new(0, 2, 0, 0, 0, 0)),
            DeckCard::new(DeckSection::Main, "Plains", 10).with_basic_land(),
            DeckCard::new(DeckSection::Sideboard, "Rest in Peace", 1)
                .with_mana_value(2)
                .with_pips(ColorPips::new(1, 0, 0, 0, 0, 0)),
            DeckCard::new(DeckSection::Maybeboard, "Cyclonic Rift", 1)
                .with_mana_value(2)
                .with_pips(ColorPips::new(0, 1, 0, 0, 0, 0))
                .with_game_changer(),
        ])
}

#[test]
fn share_code_roundtrip_and_malformed_input_rejections() {
    let deck = azorius_snapshot("Azorius Test");
    let encoded = encode_share_code(&deck).expect("valid snapshot encodes");
    assert!(encoded.starts_with(SHARE_CODE_PREFIX));
    let decoded = decode_share_code(&encoded).expect("valid share code decodes");
    assert_eq!(decoded.format, DeckFormat::Commander);
    assert_eq!(decoded.declared_bracket, Some(3));
    assert_eq!(
        decoded.commander_color_identity,
        COLOR_IDENTITY_W | COLOR_IDENTITY_U
    );

    // Deterministic re-encode matches byte-for-byte.
    let reencoded = encode_share_code(&decoded).expect("re-encode succeeds");
    assert_eq!(encoded, reencoded);

    // Bad prefix.
    let err = decode_share_code("BADPREFIX:AAAA-00000000").expect_err("bad prefix rejected");
    assert!(matches!(err, ShareDiffError::InvalidPrefix { .. }));

    // Oversized input string fails closed before decoding.
    let huge = format!(
        "{}{}",
        SHARE_CODE_PREFIX,
        "A".repeat(MAX_SHARE_CODE_LEN + 1)
    );
    let err = decode_share_code(&huge).expect_err("oversized code rejected");
    assert!(matches!(err, ShareDiffError::ShareCodeTooLarge { .. }));

    // Single-bit checksum tamper fails closed.
    let mut tampered = encoded.clone();
    let last = tampered.pop().expect("checksum char exists");
    tampered.push(if last == '0' { '1' } else { '0' });
    let err = decode_share_code(&tampered).expect_err("tampered checksum rejected");
    assert!(matches!(err, ShareDiffError::ChecksumMismatch { .. }));

    // Invalid checksum framing.
    let err =
        decode_share_code(&format!("{SHARE_CODE_PREFIX}AAAA")).expect_err("missing crc rejected");
    assert!(matches!(err, ShareDiffError::InvalidChecksumFormat));

    // Invalid bracket outside 1..=5 rejected on encode.
    let mut bad_bracket = deck.clone();
    bad_bracket.declared_bracket = Some(6);
    assert!(matches!(
        encode_share_code(&bad_bracket),
        Err(ShareDiffError::InvalidBracket { actual: 6 })
    ));

    // Invalid card flag bits rejected on encode.
    let mut bad_flags = deck.clone();
    bad_flags.cards[0].flags = 0b1000_0000;
    assert!(matches!(
        encode_share_code(&bad_flags),
        Err(ShareDiffError::InvalidFlagBits { .. })
    ));

    // Duplicate entries summing over MAX_CARD_QUANTITY fail closed.
    let overflow_qty = DeckSnapshot::new("Overflow", DeckFormat::Casual).with_cards([
        DeckCard::new(DeckSection::Main, "Island", MAX_CARD_QUANTITY),
        DeckCard::new(DeckSection::Main, "island", 1),
    ]);
    assert!(matches!(
        encode_share_code(&overflow_qty),
        Err(ShareDiffError::InvalidQuantity { .. })
    ));

    // Exceeding MAX_ENTRIES fails closed.
    let mut too_many = DeckSnapshot::new("TooMany", DeckFormat::Casual);
    for idx in 0..=MAX_ENTRIES {
        too_many
            .cards
            .push(DeckCard::new(DeckSection::Main, format!("Card {idx}"), 1));
    }
    assert!(matches!(
        encode_share_code(&too_many),
        Err(ShareDiffError::TooManyEntries { .. })
    ));
}

#[test]
fn symmetric_diff_conservation_and_bounded_sanitized_exports() {
    for &(before, after) in &[
        (0u64, 0u64),
        (0, 99),
        (99, 0),
        (42, 42),
        (17, 63),
        (63, 17),
        (u64::from(u32::MAX), 0),
    ] {
        let (add, rem) = diff_qty_conservation_pure(before, after);
        assert_eq!(before + add, after + rem);
        let (sw_add, sw_rem) = diff_qty_conservation_pure(after, before);
        assert_eq!((sw_add, sw_rem), (rem, add));
    }

    for b in 0u8..=255 {
        let safe = is_sanitized_export_safe_pure(b);
        if !(0x20..0x7f).contains(&b) || matches!(b, b'<' | b'>' | b'"' | b'\\') {
            assert!(!safe, "byte {b:#x} must be blocked");
        } else {
            assert!(safe, "byte {b:#x} must be allowed");
        }
    }

    // Cross-module quantity ceiling check: codec, diff, and export share one ceiling (250).
    const {
        assert!(MAX_CARD_QUANTITY == MAX_EXPORT_CARD_QTY);
    }
    let over_export_qty = vec![SimpleDeckEntry {
        section: DeckSection::Main,
        card_name: "Relentless Rats".to_owned(),
        quantity: MAX_EXPORT_CARD_QTY + 1,
    }];
    assert!(matches!(
        compute_symmetric_deck_diff(&over_export_qty, &[]),
        Err(DiffExportError::InvalidQuantity {
            qty
        }) if qty == MAX_EXPORT_CARD_QTY + 1
    ));

    // Control characters and markup delimiters are stripped cleanly.
    let dirty_name = sanitize_export_card_name("  <script>\"Sol\t\nRing\"\\test  ");
    assert!(!dirty_name.contains('<'));
    assert!(!dirty_name.contains('>'));
    assert!(!dirty_name.contains('"'));
    assert!(!dirty_name.contains('\\'));
    assert!(dirty_name.bytes().all(is_sanitized_export_safe_pure));
    assert!(dirty_name.len() <= MAX_EXPORT_LINE_BYTES - 16);

    // Pure-markup name becomes empty and fails closed.
    let bad_name = vec![SimpleDeckEntry {
        section: DeckSection::Main,
        card_name: "<>\"\\\t\n".to_owned(),
        quantity: 1,
    }];
    assert!(matches!(
        compute_symmetric_deck_diff(&bad_name, &[]),
        Err(DiffExportError::EmptyCardName)
    ));

    let before = vec![
        SimpleDeckEntry {
            section: DeckSection::Commander,
            card_name: "Yorion, Sky Nomad".to_owned(),
            quantity: 1,
        },
        SimpleDeckEntry {
            section: DeckSection::Main,
            card_name: "Sol Ring".to_owned(),
            quantity: 1,
        },
        SimpleDeckEntry {
            section: DeckSection::Main,
            card_name: "Plains".to_owned(),
            quantity: 10,
        },
        // Maybeboard entries are ignored by symmetric diff conservation.
        SimpleDeckEntry {
            section: DeckSection::Maybeboard,
            card_name: "Should Be Ignored".to_owned(),
            quantity: 5,
        },
    ];
    let after = vec![
        SimpleDeckEntry {
            section: DeckSection::Commander,
            card_name: "Yorion, Sky Nomad".to_owned(),
            quantity: 1,
        },
        SimpleDeckEntry {
            section: DeckSection::Main,
            card_name: "Sol Ring".to_owned(),
            quantity: 1,
        },
        SimpleDeckEntry {
            section: DeckSection::Main,
            card_name: "Plains".to_owned(),
            quantity: 8,
        },
        SimpleDeckEntry {
            section: DeckSection::Main,
            card_name: "Island".to_owned(),
            quantity: 3,
        },
        SimpleDeckEntry {
            section: DeckSection::Sideboard,
            card_name: "Rest in Peace".to_owned(),
            quantity: 1,
        },
    ];

    let diff_ab = compute_symmetric_deck_diff(&before, &after).expect("diff succeeds");
    assert!(diff_ab.conserved);
    assert_eq!(diff_ab.before_total, 12);
    assert_eq!(diff_ab.after_total, 14);
    assert_eq!(diff_ab.added_total, 4);
    assert_eq!(diff_ab.removed_total, 2);
    assert_eq!(
        diff_ab.before_total + diff_ab.added_total,
        diff_ab.after_total + diff_ab.removed_total
    );
    assert_eq!(diff_ab.commander_delta, 0);
    assert_eq!(diff_ab.main_delta, 1);
    assert_eq!(diff_ab.sideboard_delta, 1);

    let diff_ba = compute_symmetric_deck_diff(&after, &before).expect("reverse diff succeeds");
    assert!(diff_ba.conserved);
    assert_eq!(diff_ba.added_total, diff_ab.removed_total);
    assert_eq!(diff_ba.removed_total, diff_ab.added_total);

    for target in [
        DeckExportTarget::Arena,
        DeckExportTarget::Moxfield,
        DeckExportTarget::Archidekt,
    ] {
        let txt =
            format_bounded_deck_export(target, &after, MAX_EXPORT_LINES).expect("export succeeds");
        let lines: Vec<&str> = txt.lines().collect();
        assert!(lines.len() <= MAX_EXPORT_LINES);
        for line in lines {
            assert!(line.len() <= MAX_EXPORT_LINE_BYTES);
            assert!(line.bytes().all(is_sanitized_export_safe_pure));
        }
    }

    // Exceeding explicit line cap fails closed.
    assert!(matches!(
        format_bounded_deck_export(DeckExportTarget::Arena, &after, 2),
        Err(DiffExportError::ExportLineCapExceeded { .. })
    ));
}

#[test]
fn diff_decks_classifies_all_row_kinds_warnings_and_digest() {
    let before = azorius_snapshot("Before");
    let after = DeckSnapshot::new("After", DeckFormat::Commander)
        .with_declared_bracket(3)
        .with_commander_color_identity(COLOR_IDENTITY_W | COLOR_IDENTITY_U)
        .with_cards([
            DeckCard::new(DeckSection::Commander, "Yorion, Sky Nomad", 1)
                .with_mana_value(5)
                .with_pips(ColorPips::new(2, 2, 0, 0, 0, 0)),
            // Duplicate singleton non-basic triggers DuplicateSingletonViolation.
            DeckCard::new(DeckSection::Main, "Sol Ring", 2)
                .with_mana_value(1)
                .with_pips(ColorPips::new(0, 0, 0, 0, 0, 0)),
            // Moved from Main -> Sideboard.
            DeckCard::new(DeckSection::Sideboard, "Swords to Plowshares", 1)
                .with_mana_value(1)
                .with_pips(ColorPips::new(1, 0, 0, 0, 0, 0)),
            // QuantityChanged (10 -> 12).
            DeckCard::new(DeckSection::Main, "Plains", 12).with_basic_land(),
            // Added off-color card triggers ColorIdentityViolation.
            DeckCard::new(DeckSection::Main, "Lightning Bolt", 1)
                .with_mana_value(1)
                .with_pips(ColorPips::new(0, 0, 0, 1, 0, 0)),
            // Added banned + Game Changer card escalates Game Changers count.
            DeckCard::new(DeckSection::Main, "Black Lotus", 1)
                .with_mana_value(0)
                .with_banned()
                .with_game_changer(),
            // Moved from Maybeboard -> Main (Counterspell removed).
            DeckCard::new(DeckSection::Main, "Cyclonic Rift", 1)
                .with_mana_value(2)
                .with_pips(ColorPips::new(0, 1, 0, 0, 0, 0))
                .with_game_changer(),
            DeckCard::new(DeckSection::Sideboard, "Rest in Peace", 1)
                .with_mana_value(2)
                .with_pips(ColorPips::new(1, 0, 0, 0, 0, 0)),
        ]);

    let report = diff_decks(&before, &after).expect("diff report succeeds");
    assert!(verify_diff_digest(&report).expect("digest check succeeds"));

    let mut tampered = report.clone();
    tampered.summary.total_card_count_after += 1;
    assert!(!verify_diff_digest(&tampered).expect("tampered digest check succeeds"));

    let kinds: Vec<DiffKind> = report.rows.iter().map(|r| r.kind).collect();
    assert!(kinds.contains(&DiffKind::Added));
    assert!(kinds.contains(&DiffKind::Removed));
    assert!(kinds.contains(&DiffKind::QuantityChanged));
    assert!(kinds.contains(&DiffKind::MovedSection));

    let codes: Vec<WarningCode> = report.warnings.iter().map(|w| w.code).collect();
    assert!(codes.contains(&WarningCode::DuplicateSingletonViolation));
    assert!(codes.contains(&WarningCode::ColorIdentityViolation));
    assert!(codes.contains(&WarningCode::BannedCardPresent));
    assert!(codes.contains(&WarningCode::GameChangersChanged));
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.severity == WarningSeverity::Error)
    );

    // Confirm rendered diff text is pure ASCII and deterministic.
    let text_a = render_diff_text(&report);
    let text_b = render_diff_text(&report);
    assert_eq!(text_a, text_b);
    assert!(text_a.is_ascii());

    // Four-copy constructed format check.
    let std_before = DeckSnapshot::new("Std1", DeckFormat::Standard);
    let std_after = DeckSnapshot::new("Std2", DeckFormat::Standard).with_card(
        DeckCard::new(DeckSection::Main, "Opt", 5)
            .with_mana_value(1)
            .with_pips(ColorPips::new(0, 1, 0, 0, 0, 0)),
    );
    let std_report = diff_decks(&std_before, &std_after).expect("standard diff succeeds");
    assert!(
        std_report
            .warnings
            .iter()
            .any(|w| w.code == WarningCode::CopyLimitExceeded)
    );
}

#[test]
fn privacy_share_codes_redaction_and_lapidary_legality_gates() {
    let secret_deck = DeckSnapshot::new("Top Secret Brew", DeckFormat::Commander)
        .with_declared_bracket(4)
        .with_commander_color_identity(COLOR_IDENTITY_B | COLOR_IDENTITY_G | COLOR_IDENTITY_R)
        .with_cards([
            DeckCard::new(DeckSection::Commander, "SecretCommander", 1)
                .with_mana_value(4)
                .with_pips(ColorPips::new(0, 0, 1, 1, 1, 0)),
            DeckCard::new(DeckSection::Main, "HiddenComboPiece", 1)
                .with_mana_value(2)
                .with_pips(ColorPips::new(0, 0, 1, 0, 0, 0)),
            DeckCard::new(DeckSection::Sideboard, "SideboardTech", 1)
                .with_mana_value(3)
                .with_pips(ColorPips::new(0, 0, 0, 0, 1, 0)),
        ]);

    let host_only =
        encode_privacy_share_code(&secret_deck, DeckSharePrivacyMode::HostValidationOnly)
            .expect("host-only privacy encode");
    assert!(host_only.starts_with(PRIVACY_SHARE_PREFIX));
    let decoded_host = decode_privacy_share_code(&host_only).expect("host-only decode");
    assert!(decoded_host.satisfies_privacy_contract());
    assert_eq!(decoded_host.snapshot.name, REDACTED_DECK_LABEL);
    assert!(decoded_host.snapshot.cards.is_empty());
    assert!(!decoded_host.leaks_any_name(&[
        "Top Secret Brew",
        "SecretCommander",
        "HiddenComboPiece",
        "SideboardTech",
    ]));
    assert_eq!(decoded_host.original_section_counts.commander, 1);
    assert_eq!(decoded_host.original_section_counts.main, 1);
    assert_eq!(decoded_host.original_section_counts.sideboard, 1);

    let cmd_only =
        encode_privacy_share_code(&secret_deck, DeckSharePrivacyMode::RevealCommandersOnly)
            .expect("commander-only privacy encode");
    let decoded_cmd = decode_privacy_share_code(&cmd_only).expect("commander-only decode");
    assert!(decoded_cmd.satisfies_privacy_contract());
    assert_eq!(decoded_cmd.snapshot.cards.len(), 1);
    assert!(!decoded_cmd.leaks_any_name(&["HiddenComboPiece", "SideboardTech"]));

    // Tampering with trailing FNV-1a hex triggers Fnv1aMismatch.
    let mut bad_fnv = host_only.clone();
    let ch = bad_fnv.pop().expect("fnv hex char exists");
    bad_fnv.push(if ch == '0' { '1' } else { '0' });
    assert!(matches!(
        decode_privacy_share_code(&bad_fnv),
        Err(PrivacyShareError::Fnv1aMismatch { .. })
    ));

    // Tampering with CRC-32 segment triggers Crc32Mismatch.
    let parts: Vec<&str> = host_only.split('-').collect();
    assert_eq!(parts.len(), 3);
    let mut crc_chars: Vec<char> = parts[1].chars().collect();
    crc_chars[0] = if crc_chars[0] == '0' { '1' } else { '0' };
    let bad_crc_str: String = crc_chars.into_iter().collect();
    let bad_crc_code = format!("{}-{}-{}", parts[0], bad_crc_str, parts[2]);
    assert!(matches!(
        decode_privacy_share_code(&bad_crc_code),
        Err(PrivacyShareError::Crc32Mismatch { .. })
    ));

    // Privacy-safe text exports and delta exports must not leak hidden names.
    let full_proj = project_deck_for_privacy(&secret_deck, DeckSharePrivacyMode::FullOpenDecklists)
        .expect("full projection");
    let report = diff_decks(&azorius_snapshot("Old"), &secret_deck).expect("diff succeeds");
    for fmt in [
        DeckTextExportFormat::Arena,
        DeckTextExportFormat::Moxfield,
        DeckTextExportFormat::Archidekt,
    ] {
        let host_txt = format_privacy_deck_text(&decoded_host, fmt);
        assert!(!host_txt.contains("SecretCommander"));
        assert!(!host_txt.contains("HiddenComboPiece"));

        let cmd_txt = format_privacy_deck_text(&decoded_cmd, fmt);
        assert!(cmd_txt.contains("SecretCommander"));
        assert!(!cmd_txt.contains("HiddenComboPiece"));

        let full_txt = format_privacy_deck_text(&full_proj, fmt);
        assert!(full_txt.contains("HiddenComboPiece"));

        let delta_host =
            format_deck_delta_text(&report, fmt, DeckSharePrivacyMode::HostValidationOnly);
        assert!(!delta_host.contains("SecretCommander"));
        assert!(!delta_host.contains("HiddenComboPiece"));

        let delta_cmd =
            format_deck_delta_text(&report, fmt, DeckSharePrivacyMode::RevealCommandersOnly);
        assert!(delta_cmd.contains("SecretCommander"));
        assert!(!delta_cmd.contains("HiddenComboPiece"));
    }

    // CompetitiveStrict forces 0 bps for every cut/intaglio pair; RoguelikeExtraction caps at 1_500.
    for cut_idx in 0u8..6 {
        for int_idx in 0u8..4 {
            let cut = GemCutTier::from_u8_mod(cut_idx);
            let intaglio = IntaglioGrade::from_u8_mod(int_idx);
            assert_eq!(
                effective_upgrade_power_bps(ExportLegalityMode::CompetitiveStrict, cut, intaglio),
                0
            );
            assert_eq!(
                compute_upgrade_power_delta_bps(
                    ExportLegalityMode::CompetitiveStrict,
                    GemCutTier::Raw,
                    IntaglioGrade::None,
                    cut,
                    intaglio,
                ),
                0
            );
            let rogue =
                effective_upgrade_power_bps(ExportLegalityMode::RoguelikeExtraction, cut, intaglio);
            assert!(rogue <= MAX_ROGUELIKE_UPGRADE_BPS);
        }
    }

    let before_gems = vec![LapidaryCardUpgrade::new(
        DeckSection::Commander,
        "Yorion, Sky Nomad",
        GemCutTier::Raw,
        IntaglioGrade::None,
    )];
    let after_gems = vec![LapidaryCardUpgrade::new(
        DeckSection::Commander,
        "Yorion, Sky Nomad",
        GemCutTier::Flawless,
        IntaglioGrade::EssexCrystalMasterwork,
    )];

    let strict_summary = diff_lapidary_upgrades(
        ExportLegalityMode::CompetitiveStrict,
        &before_gems,
        &after_gems,
    );
    assert_eq!(strict_summary.total_power_delta_bps, 0);
    assert_eq!(strict_summary.upgraded_count, 0);
    assert_eq!(strict_summary.cosmetic_only_count, 1);
    assert_eq!(
        strict_summary.badges[0].kind,
        LapidaryDiffKind::CosmeticOnly
    );
    assert!(
        strict_summary.badges[0]
            .badge_label
            .contains("COSMETIC ONLY")
    );

    let rogue_summary = diff_lapidary_upgrades(
        ExportLegalityMode::RoguelikeExtraction,
        &before_gems,
        &after_gems,
    );
    assert_eq!(
        rogue_summary.total_power_delta_bps,
        i64::from(MAX_ROGUELIKE_UPGRADE_BPS)
    );
    assert_eq!(rogue_summary.upgraded_count, 1);
    assert_eq!(rogue_summary.badges[0].kind, LapidaryDiffKind::Upgraded);
}
