#![forbid(unsafe_code)]

use ef_deck_share_diff_ux::{
    COLOR_IDENTITY_B, COLOR_IDENTITY_U, DeckCard, DeckExportTarget, DeckFormat, DeckSection,
    DeckSharePrivacyMode, DeckSnapshot, DiffExportError, ExportLegalityMode, GemCutTier,
    IntaglioGrade, LapidaryCardUpgrade, LapidaryDiffKind, MAX_EXPORT_CARD_QTY,
    MAX_EXPORT_LINE_BYTES, MAX_ROGUELIKE_UPGRADE_BPS, REDACTED_DECK_LABEL, SimpleDeckEntry,
    compute_symmetric_deck_diff, decode_privacy_share_code, decode_share_code,
    diff_lapidary_upgrades, diff_qty_conservation_pure, effective_upgrade_power_bps,
    encode_privacy_share_code, encode_share_code, format_bounded_deck_export,
    is_sanitized_export_safe_pure, project_deck_for_privacy, sanitize_export_card_name,
    showcase_deck_share_diff, showcase_deck_share_diff_json,
};

fn sample_snapshot() -> DeckSnapshot {
    DeckSnapshot::new("G143 Privacy Audit", DeckFormat::Commander)
        .with_declared_bracket(3)
        .with_commander_color_identity(COLOR_IDENTITY_U | COLOR_IDENTITY_B)
        .with_card(DeckCard::new(
            DeckSection::Commander,
            "Kafka, Starlight Whisper",
            1,
        ))
        .with_card(DeckCard::new(DeckSection::Main, "Secret Tech Card", 1))
        .with_card(DeckCard::new(DeckSection::Main, "Sol Ring", 1))
        .with_card(DeckCard::new(
            DeckSection::Sideboard,
            "Hidden Side Piece",
            1,
        ))
        .with_card(DeckCard::new(
            DeckSection::Maybeboard,
            "Draft Speculation",
            1,
        ))
}

#[test]
fn g143_share_code_round_trip_and_tamper_rejection() {
    let deck_a = sample_snapshot();
    let code_a = encode_share_code(&deck_a).expect("encode deck_a");
    let decoded_a = decode_share_code(&code_a).expect("decode deck_a");
    assert_eq!(decoded_a.name, deck_a.name);
    assert_eq!(decoded_a.format, deck_a.format);
    assert_eq!(decoded_a.cards.len(), deck_a.cards.len());

    // Reordering input cards yields the exact same canonical share code.
    let mut deck_b = deck_a.clone();
    deck_b.cards.reverse();
    let code_b = encode_share_code(&deck_b).expect("encode deck_b");
    assert_eq!(code_a, code_b);

    // Flipping the final CRC hex character fails closed.
    let mut tampered = code_a;
    let last = tampered.pop().expect("non-empty code");
    let replacement = if last == '0' { '1' } else { '0' };
    tampered.push(replacement);
    assert!(decode_share_code(&tampered).is_err());
}

#[test]
fn g143_symmetric_deck_diff_conservation_and_validation() {
    let before = vec![
        SimpleDeckEntry {
            section: DeckSection::Commander,
            card_name: "Alpha Commander".to_owned(),
            quantity: 1,
        },
        SimpleDeckEntry {
            section: DeckSection::Main,
            card_name: "Island".to_owned(),
            quantity: 10,
        },
        SimpleDeckEntry {
            section: DeckSection::Main,
            card_name: "island".to_owned(),
            quantity: 2,
        },
        SimpleDeckEntry {
            section: DeckSection::Maybeboard,
            card_name: "Ignored Card".to_owned(),
            quantity: 5,
        },
    ];
    let after = vec![
        SimpleDeckEntry {
            section: DeckSection::Commander,
            card_name: "Alpha Commander".to_owned(),
            quantity: 1,
        },
        SimpleDeckEntry {
            section: DeckSection::Main,
            card_name: "Island".to_owned(),
            quantity: 9,
        },
        SimpleDeckEntry {
            section: DeckSection::Sideboard,
            card_name: "Negate".to_owned(),
            quantity: 2,
        },
    ];

    let fwd = compute_symmetric_deck_diff(&before, &after).expect("forward diff");
    let rev = compute_symmetric_deck_diff(&after, &before).expect("reverse diff");
    assert!(fwd.conserved);
    assert!(rev.conserved);
    assert_eq!(fwd.before_total, 13);
    assert_eq!(fwd.after_total, 12);
    assert_eq!(fwd.added_total, 2);
    assert_eq!(fwd.removed_total, 3);
    assert_eq!(
        fwd.before_total + fwd.added_total,
        fwd.after_total + fwd.removed_total
    );
    assert_eq!(fwd.added_total, rev.removed_total);
    assert_eq!(fwd.removed_total, rev.added_total);

    let (add, rem) = diff_qty_conservation_pure(12, 9);
    assert_eq!((add, rem), (0, 3));

    assert_eq!(
        compute_symmetric_deck_diff(
            &[SimpleDeckEntry {
                section: DeckSection::Main,
                card_name: "Sol Ring".to_owned(),
                quantity: 0,
            }],
            &[]
        ),
        Err(DiffExportError::InvalidQuantity { qty: 0 })
    );
    assert_eq!(
        compute_symmetric_deck_diff(
            &[SimpleDeckEntry {
                section: DeckSection::Main,
                card_name: "Sol Ring".to_owned(),
                quantity: MAX_EXPORT_CARD_QTY + 1,
            }],
            &[]
        ),
        Err(DiffExportError::InvalidQuantity {
            qty: MAX_EXPORT_CARD_QTY + 1,
        })
    );
    assert_eq!(
        compute_symmetric_deck_diff(
            &[SimpleDeckEntry {
                section: DeckSection::Main,
                card_name: "<>\"\\\n\t".to_owned(),
                quantity: 1,
            }],
            &[]
        ),
        Err(DiffExportError::EmptyCardName)
    );
}

#[test]
fn g143_export_sanitization_and_line_caps() {
    let raw = "  Sol\t<script>\"Ring\"\\ \n  \u{2014} Alpha  ";
    let clean = sanitize_export_card_name(raw);
    assert_eq!(clean, "SolscriptRing Alpha");
    assert!(clean.bytes().all(is_sanitized_export_safe_pure));
    assert!(clean.len() <= MAX_EXPORT_LINE_BYTES);

    let entries = vec![
        SimpleDeckEntry {
            section: DeckSection::Commander,
            card_name: "Kefka<test>".to_owned(),
            quantity: 1,
        },
        SimpleDeckEntry {
            section: DeckSection::Main,
            card_name: "Island\n\"foil\"".to_owned(),
            quantity: 4,
        },
    ];

    for target in [
        DeckExportTarget::Arena,
        DeckExportTarget::Moxfield,
        DeckExportTarget::Archidekt,
    ] {
        let text = format_bounded_deck_export(target, &entries, 10).expect("bounded export");
        assert!(text.is_ascii());
        assert!(!text.contains('<'));
        assert!(!text.contains('>'));
        assert!(!text.contains('"'));
        assert!(!text.contains('\\'));
        assert!(text.lines().count() <= 10);
    }

    // Two section headers + two entries require 4 lines; cap of 3 must fail closed.
    assert!(matches!(
        format_bounded_deck_export(DeckExportTarget::Arena, &entries, 3),
        Err(DiffExportError::ExportLineCapExceeded { .. })
    ));
}

#[test]
fn g143_privacy_projection_and_wire_round_trip() {
    let deck = sample_snapshot();
    let canaries = ["Secret Tech Card", "Sol Ring", "Hidden Side Piece"];

    let host_only = project_deck_for_privacy(&deck, DeckSharePrivacyMode::HostValidationOnly)
        .expect("host only");
    assert!(host_only.satisfies_privacy_contract());
    assert_eq!(host_only.snapshot.name, REDACTED_DECK_LABEL);
    assert!(host_only.snapshot.cards.is_empty());
    assert!(!host_only.leaks_any_name(&canaries));
    assert!(!host_only.leaks_any_name(&["Kafka, Starlight Whisper"]));

    let cmd_only = project_deck_for_privacy(&deck, DeckSharePrivacyMode::RevealCommandersOnly)
        .expect("cmd only");
    assert!(cmd_only.satisfies_privacy_contract());
    assert_eq!(cmd_only.snapshot.cards.len(), 1);
    assert!(!cmd_only.leaks_any_name(&canaries));

    let full_open =
        project_deck_for_privacy(&deck, DeckSharePrivacyMode::FullOpenDecklists).expect("full");
    assert!(full_open.satisfies_privacy_contract());
    assert_eq!(full_open.snapshot.cards.len(), deck.cards.len());

    let encoded =
        encode_privacy_share_code(&deck, DeckSharePrivacyMode::HostValidationOnly).expect("encode");
    let decoded = decode_privacy_share_code(&encoded).expect("decode");
    assert_eq!(
        decoded.privacy_mode,
        DeckSharePrivacyMode::HostValidationOnly
    );
    assert!(decoded.satisfies_privacy_contract());
    assert!(!decoded.leaks_any_name(&canaries));
}

#[test]
fn g143_lapidary_upgrade_bps_and_strict_mode_zero_delta() {
    assert_eq!(
        effective_upgrade_power_bps(
            ExportLegalityMode::CompetitiveStrict,
            GemCutTier::Flawless,
            IntaglioGrade::EssexCrystalMasterwork
        ),
        0
    );
    let max_rogue = effective_upgrade_power_bps(
        ExportLegalityMode::RoguelikeExtraction,
        GemCutTier::Flawless,
        IntaglioGrade::EssexCrystalMasterwork,
    );
    assert!(max_rogue <= MAX_ROGUELIKE_UPGRADE_BPS);
    assert!(max_rogue > 0);

    let before = vec![LapidaryCardUpgrade::new(
        DeckSection::Commander,
        "Kafka, Starlight Whisper",
        GemCutTier::Standard,
        IntaglioGrade::None,
    )];
    let after = vec![LapidaryCardUpgrade::new(
        DeckSection::Commander,
        "Kafka, Starlight Whisper",
        GemCutTier::Flawless,
        IntaglioGrade::EssexCrystalMasterwork,
    )];

    let strict = diff_lapidary_upgrades(ExportLegalityMode::CompetitiveStrict, &before, &after);
    assert_eq!(strict.total_power_delta_bps, 0);
    assert_eq!(strict.upgraded_count, 0);
    assert_eq!(strict.cosmetic_only_count, 1);
    assert_eq!(strict.badges[0].kind, LapidaryDiffKind::CosmeticOnly);
    assert_eq!(strict.badges[0].power_delta_bps, 0);

    let rogue = diff_lapidary_upgrades(ExportLegalityMode::RoguelikeExtraction, &before, &after);
    assert!(rogue.total_power_delta_bps > 0);
    assert!(rogue.total_power_delta_bps <= i64::from(MAX_ROGUELIKE_UPGRADE_BPS));
    assert_eq!(rogue.upgraded_count, 1);
    assert_eq!(rogue.badges[0].kind, LapidaryDiffKind::Upgraded);
}

#[test]
fn g143_showcase_deterministic_and_ascii() {
    let a = showcase_deck_share_diff();
    let b = showcase_deck_share_diff();
    assert_eq!(a, b);
    let json_a = showcase_deck_share_diff_json().expect("showcase json a");
    let json_b = showcase_deck_share_diff_json().expect("showcase json b");
    assert_eq!(json_a, json_b);
    assert!(json_a.is_ascii());
    assert!(!json_a.is_empty());
}
