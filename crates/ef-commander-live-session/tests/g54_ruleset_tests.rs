//! Focused integration tests for Lobby Ruleset updates, admin gating, and custom deck policy checks.

use ef_commander_live_session::{
    ClientCommand, CommandRejectReason, CommanderLiveSession, CustomDeckCardEntry,
    CustomDeckSubmission, DeckId, LobbyRulesetConfig, SeatConfig, SeatRole, SessionConfig,
    validate_custom_deck_against_policy, validate_ruleset_update,
};
use ef_mtg_rules::PlayerId;

fn default_four_seat_config() -> SessionConfig {
    SessionConfig::new(
        0x5401,
        vec![
            SeatConfig {
                seat: PlayerId(1),
                display_name: "Host".to_owned(),
                role: SeatRole::Human,
                deck: DeckId::AstralExpress,
            },
            SeatConfig {
                seat: PlayerId(2),
                display_name: "Guest".to_owned(),
                role: SeatRole::Human,
                deck: DeckId::BelobogCitadel,
            },
            SeatConfig {
                seat: PlayerId(3),
                display_name: "Bot A".to_owned(),
                role: SeatRole::Bot,
                deck: DeckId::XianzhouLuofu,
            },
            SeatConfig {
                seat: PlayerId(4),
                display_name: "Bot B".to_owned(),
                role: SeatRole::Bot,
                deck: DeckId::PenaconyReverie,
            },
        ],
    )
}

#[test]
fn admin_updates_ruleset_and_non_admin_is_rejected() {
    let mut session = CommanderLiveSession::new(default_four_seat_config()).expect("session init");
    assert_eq!(session.active_ruleset().format_id, "commander");
    assert_eq!(session.active_ruleset().starting_life, 40);

    let mut ruleset = LobbyRulesetConfig::default_commander();
    ruleset.starting_life = 60;
    ruleset.house_banned_cards.insert("sol ring".to_owned());
    ruleset
        .diff_badges
        .push("Starting life: 40 -> 60".to_owned());
    ruleset
        .diff_badges
        .push("House-banned: Sol Ring".to_owned());

    // Non-admin seat 1 / PlayerId(2) must be rejected cleanly.
    let err = session
        .submit_command(
            PlayerId(2),
            ClientCommand::UpdateLobbyRuleset {
                ruleset: ruleset.clone(),
            },
        )
        .expect_err("non-admin must fail");
    assert!(matches!(
        err,
        CommandRejectReason::UnauthorizedRulesetAdmin {
            admin_seat: PlayerId(1),
            actor_seat: PlayerId(2),
        }
    ));
    assert_eq!(session.active_ruleset().starting_life, 40);

    // Admin seat 0 / PlayerId(1) succeeds and applies starting life override.
    let outcome = session
        .submit_command(PlayerId(1), ClientCommand::UpdateLobbyRuleset { ruleset })
        .expect("admin update succeeds");
    assert!(outcome.summary.contains("commander"));
    assert_eq!(session.active_ruleset().starting_life, 60);
    for pstate in session.engine().state.game.players.values() {
        assert_eq!(pstate.life, 60);
    }
}

#[test]
fn custom_deck_policy_checks_house_bans_size_and_copy_limit() {
    let mut ruleset = LobbyRulesetConfig::default_commander();
    ruleset.min_deck_size = 5;
    ruleset.max_deck_size = Some(6);
    ruleset.copy_limit_override = Some(1);
    ruleset.house_banned_cards.insert("Sol Ring".to_owned());

    // Valid singleton deck with basic lands.
    let valid_deck = CustomDeckSubmission {
        name: "Mini Test".to_owned(),
        commander_name: Some("Sunday, Harmonious Choir".to_owned()),
        partner_name: None,
        main_deck: vec![
            CustomDeckCardEntry {
                name: "Counterspell".to_owned(),
                quantity: 1,
            },
            CustomDeckCardEntry {
                name: "Island".to_owned(),
                quantity: 3,
            },
        ],
        sideboard: Vec::new(),
        mtga_text: None,
    };
    assert!(validate_custom_deck_against_policy(&valid_deck, &ruleset).is_ok());

    // House-banned + duplicate non-basic must fail with clear reasons.
    let bad_deck = CustomDeckSubmission {
        name: "Illegal Test".to_owned(),
        commander_name: Some("Sunday, Harmonious Choir".to_owned()),
        partner_name: None,
        main_deck: vec![
            CustomDeckCardEntry {
                name: "Sol Ring".to_owned(),
                quantity: 1,
            },
            CustomDeckCardEntry {
                name: "Counterspell".to_owned(),
                quantity: 2,
            },
        ],
        sideboard: Vec::new(),
        mtga_text: None,
    };
    let err = validate_custom_deck_against_policy(&bad_deck, &ruleset).expect_err("must reject");
    let msg = err.message();
    assert!(msg.contains("Sol Ring"), "expected Sol Ring ban: {msg}");
    assert!(msg.contains("copy limit"), "expected copy limit: {msg}");
    assert!(msg.contains("minimum"), "expected min deck size: {msg}");
}

#[test]
fn validate_ruleset_update_rejects_invalid_bounds() {
    let mut cfg = LobbyRulesetConfig::default_commander();
    cfg.starting_life = 0;
    assert!(validate_ruleset_update(PlayerId(1), PlayerId(1), &cfg).is_err());

    let mut cfg2 = LobbyRulesetConfig::default_commander();
    cfg2.min_deck_size = 100;
    cfg2.max_deck_size = Some(60);
    assert!(validate_ruleset_update(PlayerId(1), PlayerId(1), &cfg2).is_err());
}

#[test]
fn default_preconstructed_session_preserves_commander_defaults() {
    let session = CommanderLiveSession::new(default_four_seat_config()).expect("init");
    assert_eq!(session.engine().state.game.players.len(), 4);
    for pstate in session.engine().state.game.players.values() {
        assert_eq!(pstate.life, 40);
    }
}

#[test]
fn decklist_visibility_open_defaults_false_for_legacy_json() {
    let legacy = r#"{
        "format_id": "commander",
        "enforce_color_identity": true,
        "min_deck_size": 100,
        "starting_life": 40
    }"#;
    let parsed: LobbyRulesetConfig = serde_json::from_str(legacy).expect("legacy json parses");
    assert!(!parsed.decklist_visibility_open);
    let mut open = LobbyRulesetConfig::default_commander();
    open.decklist_visibility_open = true;
    let roundtrip: LobbyRulesetConfig =
        serde_json::from_str(&serde_json::to_string(&open).expect("ser")).expect("de");
    assert!(roundtrip.decklist_visibility_open);
}
