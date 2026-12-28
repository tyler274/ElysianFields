#![forbid(unsafe_code)]

//! G144 QA verifying zero-leak closed-decklist projections, privacy share-code
//! round-trips, and deterministic diff digest verification.

use ef_deck_share_diff_ux::{
    COLOR_IDENTITY_B, COLOR_IDENTITY_U, DeckCard, DeckFormat, DeckSection, DeckSharePrivacyMode,
    DeckSnapshot, REDACTED_DECK_LABEL, decode_privacy_share_code, diff_decks,
    encode_privacy_share_code, project_deck_for_privacy, showcase_deck_share_diff,
    showcase_deck_share_diff_json, verify_diff_digest,
};

fn build_secret_deck() -> DeckSnapshot {
    DeckSnapshot::new("G144 Secret Deck", DeckFormat::Commander)
        .with_declared_bracket(4)
        .with_commander_color_identity(COLOR_IDENTITY_U | COLOR_IDENTITY_B)
        .with_card(DeckCard::new(DeckSection::Commander, "Hidden Boss", 1))
        .with_card(DeckCard::new(DeckSection::Main, "Top Secret Tech", 1))
        .with_card(DeckCard::new(DeckSection::Sideboard, "Secret Sideboard", 1))
        .with_card(DeckCard::new(DeckSection::Maybeboard, "Secret Maybe", 1))
}

#[test]
fn closed_decklist_projection_and_privacy_share_code_leak_zero_cards() {
    let deck = build_secret_deck();
    let closed = project_deck_for_privacy(&deck, DeckSharePrivacyMode::HostValidationOnly)
        .expect("project closed deck");
    assert_eq!(closed.snapshot.name, REDACTED_DECK_LABEL);
    assert!(closed.snapshot.cards.is_empty());
    assert!(closed.satisfies_privacy_contract());

    let encoded = encode_privacy_share_code(&deck, DeckSharePrivacyMode::HostValidationOnly)
        .expect("encode closed privacy share code");
    assert!(!encoded.contains("Hidden Boss"));
    assert!(!encoded.contains("Top Secret Tech"));
    assert!(!encoded.contains("Secret Sideboard"));
    assert!(!encoded.contains("Secret Maybe"));
    assert!(encoded.is_ascii());

    let decoded = decode_privacy_share_code(&encoded).expect("decode closed privacy share code");
    assert_eq!(
        decoded.privacy_mode,
        DeckSharePrivacyMode::HostValidationOnly
    );
    assert!(decoded.snapshot.cards.is_empty());
    assert_eq!(decoded.snapshot.name, REDACTED_DECK_LABEL);
}

#[test]
fn deck_diff_digest_and_showcase_are_deterministic_and_ascii_safe() {
    let old = build_secret_deck();
    let new = old
        .clone()
        .with_card(DeckCard::new(DeckSection::Main, "Counterspell", 1));
    let report_a = diff_decks(&old, &new).expect("diff a");
    let report_b = diff_decks(&old, &new).expect("diff b");
    assert_eq!(report_a, report_b);
    assert!(verify_diff_digest(&report_a).expect("verify diff digest"));

    let s1 = showcase_deck_share_diff();
    let s2 = showcase_deck_share_diff();
    assert_eq!(s1, s2);
    let json = showcase_deck_share_diff_json().expect("valid showcase json");
    assert!(json.is_ascii());
}
