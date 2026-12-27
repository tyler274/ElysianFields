//! Integration tests for universal Commander importer Partner pairing validation,
//! 5-bit WUBRG color-identity pre-checks, and Lapidary gem/protection comment tags.

use ef_decklist_import::{
    CI_B, CI_G, CI_R, CI_U, CI_W, CardGemTagMetadata, DeckEntry, DeckSection, DecklistFormat,
    GemCutTierTag, ImportedDecklist, ImporterPartnerKind, IntaglioTag, PartnerPairVerdict,
    build_commander_import_report, card_within_partner_ci, parse_gem_tag_comments,
    partner_union_color_identity, precheck_deck_color_identity, roundtrip_gem_cut_tier_rank,
    validate_commander_pairing,
};

#[test]
fn partner_friends_forever_background_and_partner_with_validation() {
    let partner = ImporterPartnerKind::Partner;
    let ff = ImporterPartnerKind::FriendsForever;
    let cab = ImporterPartnerKind::ChooseABackground;
    let bg = ImporterPartnerKind::Background;
    let pw_a = ImporterPartnerKind::PartnerWith {
        target_name: Some("Kraum, Ludevic's Opus".to_owned()),
    };
    let pw_b = ImporterPartnerKind::PartnerWith {
        target_name: Some("Tymna the Weaver".to_owned()),
    };

    assert_eq!(
        validate_commander_pairing(&[("Thrasios", &partner), ("Tymna", &partner)]),
        PartnerPairVerdict::ValidPair
    );
    assert_eq!(
        validate_commander_pairing(&[("Wernog", &ff), ("Bjorna", &ff)]),
        PartnerPairVerdict::ValidPair
    );
    assert_eq!(
        validate_commander_pairing(&[("Jaheira", &cab), ("Street Urchin", &bg)]),
        PartnerPairVerdict::ValidPair
    );
    assert_eq!(
        validate_commander_pairing(&[
            ("Tymna the Weaver", &pw_a),
            ("Kraum, Ludevic's Opus", &pw_b)
        ]),
        PartnerPairVerdict::ValidPair
    );
    assert_eq!(
        validate_commander_pairing(&[("Thrasios", &partner), ("Street Urchin", &bg)]),
        PartnerPairVerdict::InvalidIncompatiblePairing
    );
    assert_eq!(
        validate_commander_pairing(&[("Tymna the Weaver", &pw_a), ("Wrong Card", &pw_b)]),
        PartnerPairVerdict::InvalidPartnerWithMismatch
    );
    assert_eq!(
        validate_commander_pairing(&[]),
        PartnerPairVerdict::InvalidEmptyCommandZone
    );
}

#[test]
fn color_identity_precheck_spans_commanders_mainboard_and_sideboard() {
    let union = partner_union_color_identity(CI_U | CI_G, CI_W | CI_B);
    assert_eq!(union, CI_W | CI_U | CI_B | CI_G);
    assert!(card_within_partner_ci(
        CI_U | CI_G,
        CI_W | CI_B,
        CI_W | CI_U
    ));
    assert!(!card_within_partner_ci(CI_U | CI_G, CI_W | CI_B, CI_R));

    let deck = ImportedDecklist {
        commanders: vec![
            DeckEntry::new(1, "Thrasios, Triton Hero"),
            DeckEntry::new(1, "Tymna the Weaver"),
        ],
        mainboard: vec![
            DeckEntry::new(1, "Swords to Plowshares"),
            DeckEntry::new(1, "Lightning Bolt"),
        ],
        sideboard: vec![DeckEntry::new(1, "Pyroblast")],
        ..ImportedDecklist::new(DecklistFormat::MoxfieldText, 100)
    };

    let audit = precheck_deck_color_identity(&deck, CI_U | CI_G, CI_W | CI_B, |name| match name {
        "Thrasios, Triton Hero" => CI_U | CI_G,
        "Tymna the Weaver" => CI_W | CI_B,
        "Swords to Plowshares" => CI_W,
        "Lightning Bolt" | "Pyroblast" => CI_R,
        _ => 0,
    });
    assert!(!audit.is_legal);
    assert_eq!(audit.checked_cards, 5);
    assert_eq!(audit.violations.len(), 2);
    assert_eq!(audit.violations[0].section, DeckSection::Mainboard);
    assert_eq!(audit.violations[1].section, DeckSection::Sideboard);
}

#[test]
fn gem_tag_comment_roundtrip_and_report_digest_deterministic() {
    for raw in 0..6u8 {
        let tier = GemCutTierTag::from_rank(raw);
        assert_eq!(roundtrip_gem_cut_tier_rank(tier), raw);
    }

    let tag = CardGemTagMetadata {
        card_name: "Sol Ring".to_owned(),
        socket_count: 3,
        cut_tier: GemCutTierTag::Flawless,
        intaglio: IntaglioTag::ReverseCharacter,
        starter_protected: true,
        learned_design_permanent: true,
    };
    let line = tag.to_comment_tag();
    let parsed = CardGemTagMetadata::parse_comment_tag(&line).expect("parse gem tag comment");
    assert_eq!(parsed, tag);
    assert!(parsed.starter_protected);
    assert!(parsed.learned_design_permanent);

    let raw_comments = format!("{line}\n// unrelated comment\n");
    let extracted = parse_gem_tag_comments(&raw_comments);
    assert_eq!(extracted, vec![tag]);

    let deck = ImportedDecklist {
        commanders: vec![DeckEntry::new(1, "Jaheira")],
        mainboard: vec![DeckEntry::new(1, "Sol Ring")],
        ..ImportedDecklist::new(DecklistFormat::ArchidektText, 100)
    };
    let cab = ImporterPartnerKind::ChooseABackground;
    let r1 =
        build_commander_import_report(&deck, &[("Jaheira", &cab)], CI_G, 0, |_| 0, &raw_comments);
    let r2 =
        build_commander_import_report(&deck, &[("Jaheira", &cab)], CI_G, 0, |_| 0, &raw_comments);
    assert_eq!(r1.deck_digest_u64, r2.deck_digest_u64);
    assert_eq!(r1.deck_digest_hex, r2.deck_digest_hex);
    assert_eq!(r1.deck_digest_hex.len(), 16);
    assert!(r1.pairing_verdict.is_valid());
    assert!(r1.color_identity.is_legal);
    assert_eq!(r1.gem_tags.len(), 1);
}
