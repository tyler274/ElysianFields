//! G146.43 E2E tests for `ef-deck-share-diff-ux`.
//!
//! Covers control/invisible/bidi sanitization across canonicalization, share
//! codes, and plain-text exports, symmetric diff conservation, overflow bounds,
//! and closed-decklist privacy invariants.

#![forbid(unsafe_code)]

use ef_deck_share_diff_ux::{
    COLOR_IDENTITY_B, COLOR_IDENTITY_U, DeckCard, DeckExportTarget, DeckFormat, DeckSection,
    DeckSharePrivacyMode, DeckSnapshot, DiffExportError, MAX_EXPORT_CARD_QTY, REDACTED_DECK_LABEL,
    SimpleDeckEntry, canonicalize_deck, compute_symmetric_deck_diff, decode_privacy_share_code,
    decode_share_code, diff_decks, encode_privacy_share_code, encode_share_code,
    format_bounded_deck_export, normalize_card_name, verify_diff_digest,
};

#[test]
fn share_codec_and_diff_strip_control_and_bidi_chars_and_coalesce() {
    assert_eq!(
        normalize_card_name("\u{202E}Counter\u{200B}spell\x00"),
        "counterspell"
    );

    let dirty = DeckSnapshot::new("\u{202E}Dimir\u{200B} Test\x1b", DeckFormat::Commander)
        .with_declared_bracket(3)
        .with_commander_color_identity(COLOR_IDENTITY_U | COLOR_IDENTITY_B)
        .with_card(DeckCard::new(
            DeckSection::Commander,
            "\u{200B}Yuriko\u{202E}",
            1,
        ))
        .with_card(DeckCard::new(
            DeckSection::Main,
            "\u{202E}Sol\u{00AD} Ring\x07",
            1,
        ))
        .with_card(DeckCard::new(DeckSection::Main, "Sol Ring", 1));

    let canon = canonicalize_deck(&dirty).expect("canonicalize dirty deck");
    assert_eq!(canon.name, "Dimir Test");
    assert_eq!(canon.cards.len(), 2);
    let sol = canon
        .cards
        .iter()
        .find(|c| c.name == "Sol Ring")
        .expect("coalesced Sol Ring");
    assert_eq!(sol.quantity, 2);

    let encoded = encode_share_code(&dirty).expect("encode dirty deck");
    let decoded = decode_share_code(&encoded).expect("decode share code");
    assert_eq!(decoded, canon);

    let diff = diff_decks(&dirty, &canon).expect("diff dirty vs clean");
    assert!(diff.rows.is_empty());
    assert!(verify_diff_digest(&diff).expect("verify digest"));
}

#[test]
fn symmetric_diff_conserves_counts_and_export_enforces_sanitization_and_caps() {
    let before = vec![
        SimpleDeckEntry {
            section: DeckSection::Commander,
            card_name: "Atraxa".to_owned(),
            quantity: 1,
        },
        SimpleDeckEntry {
            section: DeckSection::Main,
            card_name: "Sol Ring".to_owned(),
            quantity: 1,
        },
        SimpleDeckEntry {
            section: DeckSection::Main,
            card_name: "Counterspell".to_owned(),
            quantity: 2,
        },
        SimpleDeckEntry {
            section: DeckSection::Maybeboard,
            card_name: "Ignored Maybe".to_owned(),
            quantity: 1,
        },
    ];
    let after = vec![
        SimpleDeckEntry {
            section: DeckSection::Commander,
            card_name: "Atraxa".to_owned(),
            quantity: 1,
        },
        SimpleDeckEntry {
            section: DeckSection::Main,
            card_name: "Sol Ring".to_owned(),
            quantity: 3,
        },
        SimpleDeckEntry {
            section: DeckSection::Sideboard,
            card_name: "Negate".to_owned(),
            quantity: 1,
        },
    ];

    let sym = compute_symmetric_deck_diff(&before, &after).expect("symmetric diff");
    assert!(sym.conserved);
    assert_eq!(
        sym.before_total + sym.added_total,
        sym.after_total + sym.removed_total
    );
    assert_eq!(sym.main_delta, 0);
    assert_eq!(sym.sideboard_delta, 1);

    let rev = compute_symmetric_deck_diff(&after, &before).expect("reverse diff");
    assert!(rev.conserved);
    assert_eq!(rev.added_total, sym.removed_total);
    assert_eq!(rev.removed_total, sym.added_total);

    let exported = format_bounded_deck_export(
        DeckExportTarget::Arena,
        &[SimpleDeckEntry {
            section: DeckSection::Main,
            card_name: "Sol <script>\"Ring\"\\ \u{202E}\x00".to_owned(),
            quantity: 1,
        }],
        10,
    )
    .expect("bounded arena export");
    assert!(exported.is_ascii());
    assert!(!exported.contains('<'));
    assert!(!exported.contains('>'));
    assert!(!exported.contains('"'));
    assert!(!exported.contains('\\'));

    assert!(matches!(
        format_bounded_deck_export(
            DeckExportTarget::Moxfield,
            &[SimpleDeckEntry {
                section: DeckSection::Main,
                card_name: "Sol Ring".to_owned(),
                quantity: MAX_EXPORT_CARD_QTY + 1,
            }],
            10,
        ),
        Err(DiffExportError::InvalidQuantity { .. })
    ));

    assert!(matches!(
        format_bounded_deck_export(
            DeckExportTarget::Archidekt,
            &[SimpleDeckEntry {
                section: DeckSection::Main,
                card_name: "<>\"\\\u{200B}\x00".to_owned(),
                quantity: 1,
            }],
            10,
        ),
        Err(DiffExportError::EmptyCardName)
    ));

    let secret = DeckSnapshot::new("Top Secret", DeckFormat::Commander)
        .with_card(DeckCard::new(DeckSection::Commander, "Hidden Chief", 1))
        .with_card(DeckCard::new(DeckSection::Main, "Hidden Tech", 1));
    let priv_code = encode_privacy_share_code(&secret, DeckSharePrivacyMode::HostValidationOnly)
        .expect("privacy encode");
    let priv_decoded = decode_privacy_share_code(&priv_code).expect("privacy decode");
    assert_eq!(priv_decoded.snapshot.name, REDACTED_DECK_LABEL);
    assert!(priv_decoded.snapshot.cards.is_empty());
    assert!(!priv_decoded.leaks_any_name(&["Hidden Chief", "Hidden Tech", "Top Secret"]));
}
