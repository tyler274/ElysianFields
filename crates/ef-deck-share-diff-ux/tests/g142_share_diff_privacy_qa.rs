//! Targeted QA regression tests for share-code tamper rejection, symmetric
//! diff conservation, lapidary export bounds, and closed-decklist privacy redaction.
#![forbid(unsafe_code)]

use ef_deck_share_diff_ux::{
    COLOR_IDENTITY_B, COLOR_IDENTITY_U, ColorPips, DeckCard, DeckExportTarget, DeckFormat,
    DeckSection, DeckSharePrivacyMode, DeckSnapshot, DiffExportError, ExportLegalityMode,
    GemCutTier, IntaglioGrade, LapidaryCardUpgrade, LapidaryDiffKind, MAX_EXPORT_CARD_QTY,
    MAX_ROGUELIKE_UPGRADE_BPS, MAX_SHARE_CODE_LEN, PrivacyShareError, REDACTED_DECK_LABEL,
    ShareDiffError, SimpleDeckEntry, compute_symmetric_deck_diff, decode_privacy_share_code,
    decode_share_code, diff_lapidary_upgrades, effective_upgrade_power_bps,
    encode_privacy_share_code, encode_share_code, format_bounded_deck_export,
    sanitize_export_card_name,
};

fn sample_deck() -> DeckSnapshot {
    DeckSnapshot {
        name: "Secret Dimir Pod".to_owned(),
        format: DeckFormat::Commander,
        declared_bracket: Some(3),
        commander_color_identity: COLOR_IDENTITY_U | COLOR_IDENTITY_B,
        cards: vec![
            DeckCard {
                section: DeckSection::Commander,
                name: "Yuriko SecretCmdr".to_owned(),
                quantity: 1,
                mana_value: 3,
                pips: ColorPips::new(0, 1, 1, 0, 0, 0),
                flags: 0,
            },
            DeckCard {
                section: DeckSection::Main,
                name: "CanaryComboMain".to_owned(),
                quantity: 1,
                mana_value: 2,
                pips: ColorPips::new(0, 1, 1, 0, 0, 0),
                flags: 0,
            },
            DeckCard {
                section: DeckSection::Sideboard,
                name: "CanaryWishSide".to_owned(),
                quantity: 1,
                mana_value: 1,
                pips: ColorPips::new(0, 1, 0, 0, 0, 0),
                flags: 0,
            },
            DeckCard {
                section: DeckSection::Maybeboard,
                name: "CanaryBenchMaybe".to_owned(),
                quantity: 1,
                mana_value: 4,
                pips: ColorPips::new(0, 0, 2, 0, 0, 0),
                flags: 0,
            },
        ],
    }
}

fn flip_one_base32_char(ch: char) -> char {
    if ch == 'A' { 'B' } else { 'A' }
}

fn flip_one_hex_char(ch: char) -> char {
    if ch == '0' { '1' } else { '0' }
}

#[test]
fn share_code_roundtrip_and_dual_checksum_tamper_rejection() {
    let deck = sample_deck();

    let code = encode_share_code(&deck).expect("encode EFDECK1");
    let decoded = decode_share_code(&code).expect("decode EFDECK1");
    assert_eq!(decoded.name, deck.name);
    assert_eq!(decoded.cards.len(), deck.cards.len());

    // Tampering with EFDECK1 payload or CRC fails closed.
    let mut bad_crc = code.clone();
    let last = bad_crc.pop().expect("non-empty");
    bad_crc.push(flip_one_hex_char(last));
    assert!(matches!(
        decode_share_code(&bad_crc),
        Err(ShareDiffError::ChecksumMismatch { .. })
    ));

    let oversized = format!("EFDECK1:{}", "A".repeat(MAX_SHARE_CODE_LEN + 1));
    assert!(matches!(
        decode_share_code(&oversized),
        Err(ShareDiffError::ShareCodeTooLarge { .. })
    ));

    // EFPRIV1 dual-checksum framing rejects payload, CRC-32, FNV-1a, and prefix tampering.
    let priv_code = encode_privacy_share_code(&deck, DeckSharePrivacyMode::FullOpenDecklists)
        .expect("encode EFPRIV1");
    let priv_ok = decode_privacy_share_code(&priv_code).expect("decode EFPRIV1");
    assert_eq!(priv_ok.snapshot.name, deck.name);

    let (without_fnv, fnv_hex) = priv_code.rsplit_once('-').expect("fnv separator");
    let mut bad_fnv_tail = fnv_hex.to_owned();
    let fnv_last = bad_fnv_tail.pop().expect("fnv digit");
    bad_fnv_tail.push(flip_one_hex_char(fnv_last));
    let bad_fnv_code = format!("{without_fnv}-{bad_fnv_tail}");
    assert!(matches!(
        decode_privacy_share_code(&bad_fnv_code),
        Err(PrivacyShareError::Fnv1aMismatch { .. })
    ));

    let mut bad_prefix = priv_code.clone();
    bad_prefix.replace_range(0..8, "EFXXXX1:");
    assert!(matches!(
        decode_privacy_share_code(&bad_prefix),
        Err(PrivacyShareError::InvalidPrefix { .. })
    ));

    let mut bad_b32 = priv_code;
    let payload_idx = 9;
    let orig = bad_b32.chars().nth(payload_idx).expect("payload char");
    let flipped = flip_one_base32_char(orig);
    bad_b32.replace_range(payload_idx..=payload_idx, &flipped.to_string());
    assert!(decode_privacy_share_code(&bad_b32).is_err());
}

#[test]
fn symmetric_diff_conservation_and_lapidary_export_bounds() {
    let before = vec![
        SimpleDeckEntry {
            section: DeckSection::Commander,
            card_name: "Commander A".to_owned(),
            quantity: 1,
        },
        SimpleDeckEntry {
            section: DeckSection::Main,
            card_name: "Lightning Bolt".to_owned(),
            quantity: 4,
        },
        SimpleDeckEntry {
            section: DeckSection::Sideboard,
            card_name: "Negate".to_owned(),
            quantity: 2,
        },
    ];
    let after = vec![
        SimpleDeckEntry {
            section: DeckSection::Commander,
            card_name: "Commander A".to_owned(),
            quantity: 1,
        },
        SimpleDeckEntry {
            section: DeckSection::Main,
            card_name: "Lightning Bolt".to_owned(),
            quantity: 2,
        },
        SimpleDeckEntry {
            section: DeckSection::Main,
            card_name: "Counterspell".to_owned(),
            quantity: 3,
        },
        SimpleDeckEntry {
            section: DeckSection::Sideboard,
            card_name: "Negate".to_owned(),
            quantity: 1,
        },
    ];

    let fwd = compute_symmetric_deck_diff(&before, &after).expect("forward diff");
    let rev = compute_symmetric_deck_diff(&after, &before).expect("reverse diff");
    assert!(fwd.conserved && rev.conserved);
    assert_eq!(
        fwd.before_total + fwd.added_total,
        fwd.after_total + fwd.removed_total
    );
    assert_eq!(fwd.added_total, rev.removed_total);
    assert_eq!(fwd.removed_total, rev.added_total);
    assert_eq!(fwd.main_delta, 1);
    assert_eq!(fwd.sideboard_delta, -1);
    assert_eq!(fwd.commander_delta, 0);

    // Bounded text export strips control/markup/non-ASCII bytes across all 3 targets.
    assert_eq!(
        sanitize_export_card_name("  Bad\n<script>\"Name\"\\\u{2014}Ok  "),
        "BadscriptNameOk"
    );
    let dirty = vec![SimpleDeckEntry {
        section: DeckSection::Main,
        card_name: "Safe<Card>\t\"Name\"".to_owned(),
        quantity: 2,
    }];
    for target in [
        DeckExportTarget::Arena,
        DeckExportTarget::Moxfield,
        DeckExportTarget::Archidekt,
    ] {
        let out = format_bounded_deck_export(target, &dirty, 10).expect("export");
        assert!(out.is_ascii());
        assert!(!out.contains('<') && !out.contains('>') && !out.contains('"'));
    }

    assert!(matches!(
        format_bounded_deck_export(DeckExportTarget::Arena, &dirty, 1),
        Err(DiffExportError::ExportLineCapExceeded { .. })
    ));
    let over_qty = vec![SimpleDeckEntry {
        section: DeckSection::Main,
        card_name: "Swamp".to_owned(),
        quantity: MAX_EXPORT_CARD_QTY + 1,
    }];
    assert!(matches!(
        compute_symmetric_deck_diff(&over_qty, &[]),
        Err(DiffExportError::InvalidQuantity { .. })
    ));

    // Lapidary metadata export bounds: CompetitiveStrict is strictly 0 BPS delta.
    let lap_before = vec![LapidaryCardUpgrade::new(
        DeckSection::Commander,
        "Commander A",
        GemCutTier::Raw,
        IntaglioGrade::None,
    )];
    let lap_after = vec![LapidaryCardUpgrade::new(
        DeckSection::Commander,
        "Commander A",
        GemCutTier::Flawless,
        IntaglioGrade::EssexCrystalMasterwork,
    )];
    let strict = diff_lapidary_upgrades(
        ExportLegalityMode::CompetitiveStrict,
        &lap_before,
        &lap_after,
    );
    assert_eq!(strict.total_power_delta_bps, 0);
    assert_eq!(strict.cosmetic_only_count, 1);
    assert_eq!(strict.badges[0].kind, LapidaryDiffKind::CosmeticOnly);
    assert_eq!(strict.badges[0].power_delta_bps, 0);

    let capped = effective_upgrade_power_bps(
        ExportLegalityMode::RoguelikeExtraction,
        GemCutTier::Flawless,
        IntaglioGrade::EssexCrystalMasterwork,
    );
    assert_eq!(capped, MAX_ROGUELIKE_UPGRADE_BPS);
    let rogue = diff_lapidary_upgrades(
        ExportLegalityMode::RoguelikeExtraction,
        &lap_before,
        &lap_after,
    );
    assert_eq!(
        rogue.total_power_delta_bps,
        i64::from(MAX_ROGUELIKE_UPGRADE_BPS)
    );
    assert_eq!(rogue.upgraded_count, 1);
}

#[test]
fn closed_decklist_privacy_redaction_blocks_canary_leaks_on_wire() {
    let deck = sample_deck();
    let full_code = encode_privacy_share_code(&deck, DeckSharePrivacyMode::FullOpenDecklists)
        .expect("full code");
    let full = decode_privacy_share_code(&full_code).expect("decode full");

    // HostValidationOnly hides deck name and all cards while keeping counts & commitments.
    let host_code = encode_privacy_share_code(&deck, DeckSharePrivacyMode::HostValidationOnly)
        .expect("host code");
    let host = decode_privacy_share_code(&host_code).expect("decode host");
    assert!(host.satisfies_privacy_contract());
    assert_eq!(host.snapshot.name, REDACTED_DECK_LABEL);
    assert!(host.snapshot.cards.is_empty());
    assert!(!host.leaks_any_name(&[
        "Secret Dimir Pod",
        "Yuriko SecretCmdr",
        "CanaryComboMain",
        "CanaryWishSide",
        "CanaryBenchMaybe",
    ]));
    assert_eq!(host.original_section_counts, full.original_section_counts);
    assert_eq!(host.deck_commitment_fnv1a64, full.deck_commitment_fnv1a64);
    assert_eq!(host.deck_commitment_crc32, full.deck_commitment_crc32);

    // RevealCommandersOnly exposes strictly Commander entries and blocks the 99/side/maybe.
    let cmd_code = encode_privacy_share_code(&deck, DeckSharePrivacyMode::RevealCommandersOnly)
        .expect("commander-only code");
    let cmd = decode_privacy_share_code(&cmd_code).expect("decode commander-only");
    assert!(cmd.satisfies_privacy_contract());
    assert_eq!(cmd.snapshot.cards.len(), 1);
    assert_eq!(cmd.snapshot.cards[0].section, DeckSection::Commander);
    assert!(!cmd.leaks_any_name(&["CanaryComboMain", "CanaryWishSide", "CanaryBenchMaybe"]));
    assert_eq!(cmd.deck_commitment_fnv1a64, full.deck_commitment_fnv1a64);
}
