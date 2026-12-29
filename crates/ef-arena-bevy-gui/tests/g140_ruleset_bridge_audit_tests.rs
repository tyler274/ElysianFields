#![forbid(unsafe_code)]

use ef_arena_bevy_gui::ruleset_bridge::{
    annotations_from_effective_ruleset, apply_config_to_effective_ruleset,
    apply_config_to_effective_ruleset_with_visibility, baseline_config_for_format,
    build_deckbuilder_catalog, db_format_from_engine, decklist_visibility_badge,
    default_effective_ruleset, effective_ruleset_to_config, engine_format_from_db,
    engine_format_from_slug, lobby_ruleset_override_from_config, slugify_deck_name,
    validate_custom_deck_submission,
};
use ef_commander_live_session::CustomDeckSubmission;
use ef_format_ruleset_engine::{DecklistVisibility, FormatId as EngineFormatId};

#[test]
fn format_roundtrip_baseline_resets_and_visibility_badges() {
    assert_eq!(
        engine_format_from_slug("unknown-fmt"),
        EngineFormatId::Commander
    );
    assert_eq!(
        engine_format_from_slug("tiny_leaders"),
        EngineFormatId::TinyLeaders
    );

    for fmt in [
        EngineFormatId::Commander,
        EngineFormatId::Standard,
        EngineFormatId::Modern,
        EngineFormatId::Legacy,
        EngineFormatId::Vintage,
        EngineFormatId::Pauper,
        EngineFormatId::Pioneer,
        EngineFormatId::Oathbreaker,
        EngineFormatId::Brawl,
        EngineFormatId::TinyLeaders,
        EngineFormatId::PauperCommander,
        EngineFormatId::HsrPlanarCommander,
        EngineFormatId::Sandbox,
    ] {
        let db = db_format_from_engine(fmt);
        assert_eq!(engine_format_from_db(db), fmt);

        let base_cfg = baseline_config_for_format(fmt);
        assert!(!base_cfg.disable_banlist);
        assert!(base_cfg.unbanned_cards.is_empty());
        assert!(base_cfg.house_banned_cards.is_empty());
        assert!(base_cfg.house_restricted_cards.is_empty());
        assert!(base_cfg.diff_badges.is_empty());
    }

    assert_eq!(
        decklist_visibility_badge(DecklistVisibility::Closed),
        "Decklists: CLOSED"
    );
    assert_eq!(
        decklist_visibility_badge(DecklistVisibility::Open),
        "Decklists: OPEN"
    );
    assert!(decklist_visibility_badge(DecklistVisibility::Closed).is_ascii());
    assert!(decklist_visibility_badge(DecklistVisibility::Open).is_ascii());
}

#[test]
fn rule0_ban_unban_parity_admin_auth_and_visibility_enforcement() {
    let mut cfg = baseline_config_for_format(EngineFormatId::Commander);
    cfg.unbanned_cards.insert("Mana Crypt".to_owned());
    cfg.house_banned_cards.insert("Sol Ring".to_owned());
    cfg.starting_life = 50;

    // Non-admin seat rejected fail-closed.
    assert!(apply_config_to_effective_ruleset(0, 1, &cfg).is_err());

    // Admin applies Rule-0 override with explicit Open visibility.
    let open_eff =
        apply_config_to_effective_ruleset_with_visibility(0, 0, &cfg, DecklistVisibility::Open)
            .expect("admin apply open");
    assert_eq!(open_eff.ruleset.starting_life, 50);
    assert!(open_eff.is_explicitly_unbanned("Mana Crypt"));
    assert!(open_eff.house_banned_cards.contains("Sol Ring"));
    assert_eq!(open_eff.decklist_visibility, DecklistVisibility::Open);

    // Base annotations retain Mana Crypt so Deckbuilder UI can render Rule-0 rescue badge.
    let ann = annotations_from_effective_ruleset(&open_eff);
    assert!(ann.is_banned("Mana Crypt"));

    // Explicit Closed visibility enforced by default helper.
    let closed_eff = apply_config_to_effective_ruleset(0, 0, &cfg).expect("admin apply closed");
    assert_eq!(closed_eff.decklist_visibility, DecklistVisibility::Closed);

    // Switching back to a fresh baseline config resets Rule-0 overrides cleanly.
    let reset_cfg = baseline_config_for_format(EngineFormatId::Standard);
    let reset_eff = apply_config_to_effective_ruleset(0, 0, &reset_cfg).expect("reset standard");
    assert!(reset_eff.unbanned_cards.is_empty());
    assert!(reset_eff.house_banned_cards.is_empty());
    assert_eq!(reset_eff.ruleset.format_id, EngineFormatId::Standard);

    let ov = lobby_ruleset_override_from_config(&reset_cfg, DecklistVisibility::Closed)
        .expect("override from config");
    assert_eq!(ov.decklist_visibility, Some(DecklistVisibility::Closed));

    let roundtrip = effective_ruleset_to_config(&default_effective_ruleset());
    assert_eq!(roundtrip.format_id, "commander");
}

#[test]
fn diagnostics_and_slugs_are_strictly_pure_ascii() {
    let mut bad_cfg = baseline_config_for_format(EngineFormatId::Commander);
    bad_cfg.format_id = "bad\u{0007}\u{2014}fmt".to_owned();
    let err = apply_config_to_effective_ruleset(0, 0, &bad_cfg).expect_err("unknown format");
    assert!(err.is_ascii());
    assert!(!err.contains('\u{0007}'));
    assert!(!err.contains('\u{2014}'));

    let catalog = build_deckbuilder_catalog();
    let ruleset = default_effective_ruleset();
    let bad_sub = CustomDeckSubmission {
        name: "Bad\u{001b}\u{2014}Deck".to_owned(),
        commander_name: Some("Sunday, Harmonious Choir".to_owned()),
        partner_name: None,
        main_deck: Vec::new(),
        sideboard: Vec::new(),
        mtga_text: None,
    };
    let sub_err =
        validate_custom_deck_submission(&bad_sub, &ruleset, &catalog).expect_err("illegal deck");
    assert!(sub_err.is_ascii());
    assert!(!sub_err.contains('\u{001b}'));
    assert!(!sub_err.contains('\u{2014}'));

    assert_eq!(slugify_deck_name("  ***  "), "custom-deck");
    assert_eq!(
        slugify_deck_name("Aether / Drift! 2026"),
        "aether-drift-2026"
    );
}
