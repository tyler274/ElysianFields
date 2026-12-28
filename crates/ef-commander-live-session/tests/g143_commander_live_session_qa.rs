#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_commander_live_session::{
    CommandRejectReason, CommanderLiveSession, CustomDeckCardEntry, CustomDeckSubmission, DeckId,
    LobbyRulesetConfig, SeatConfig, SeatRole, SessionConfig, SessionError, fnv1a_64,
    validate_custom_deck_against_policy, validate_ruleset_update,
};
use ef_mtg_rules::PlayerId;

fn four_seats() -> Vec<SeatConfig> {
    vec![
        SeatConfig {
            seat: PlayerId(1),
            display_name: "Stelle".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::AstralExpress,
        },
        SeatConfig {
            seat: PlayerId(2),
            display_name: "March".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::BelobogCitadel,
        },
        SeatConfig {
            seat: PlayerId(3),
            display_name: "Dan Heng".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::XianzhouLuofu,
        },
        SeatConfig {
            seat: PlayerId(4),
            display_name: "Welt".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::PenaconyReverie,
        },
    ]
}

#[test]
fn rule0_admin_authority_and_custom_deck_policy_reject_violations() {
    let mut ruleset = LobbyRulesetConfig::default_commander();
    ruleset.min_deck_size = 5;
    ruleset.max_deck_size = Some(10);
    ruleset.copy_limit_override = Some(1);
    ruleset.house_banned_cards = BTreeSet::from(["Forbidden Orb".to_owned()]);
    ruleset.house_restricted_cards = BTreeSet::from(["Rare Relic".to_owned()]);

    assert!(matches!(
        validate_ruleset_update(PlayerId(1), PlayerId(2), &ruleset),
        Err(CommandRejectReason::UnauthorizedRulesetAdmin { .. })
    ));
    assert!(validate_ruleset_update(PlayerId(1), PlayerId(1), &ruleset).is_ok());

    let mut bad_ruleset = ruleset.clone();
    bad_ruleset.starting_life = 0;
    assert!(matches!(
        validate_ruleset_update(PlayerId(1), PlayerId(1), &bad_ruleset),
        Err(CommandRejectReason::DeckFormatIllegal { .. })
    ));

    let valid_deck = CustomDeckSubmission {
        name: "Rule0 Test".to_owned(),
        commander_name: Some("Trailblaze Captain".to_owned()),
        partner_name: None,
        main_deck: vec![
            CustomDeckCardEntry {
                name: "Plains".to_owned(),
                quantity: 4,
            },
            CustomDeckCardEntry {
                name: "Rare Relic".to_owned(),
                quantity: 1,
            },
        ],
        sideboard: Vec::new(),
        mtga_text: None,
    };
    assert!(validate_custom_deck_against_policy(&valid_deck, &ruleset).is_ok());

    let illegal_deck = CustomDeckSubmission {
        name: "Rule0 Illegal".to_owned(),
        commander_name: Some("Trailblaze Captain".to_owned()),
        partner_name: None,
        main_deck: vec![
            CustomDeckCardEntry {
                name: "Forbidden Orb".to_owned(),
                quantity: 1,
            },
            CustomDeckCardEntry {
                name: "Rare Relic".to_owned(),
                quantity: 2,
            },
        ],
        sideboard: Vec::new(),
        mtga_text: None,
    };
    let err = validate_custom_deck_against_policy(&illegal_deck, &ruleset)
        .expect_err("banned/restricted/copy-limit violations must fail");
    assert!(matches!(err, CommandRejectReason::DeckFormatIllegal { .. }));
}

#[test]
fn live_session_snapshot_redaction_and_ruleset_override_hold_deterministically() {
    let mut bad_life = LobbyRulesetConfig::default_commander();
    bad_life.starting_life = 0;
    assert!(matches!(
        CommanderLiveSession::new_with_ruleset(SessionConfig::new(7, four_seats()), bad_life),
        Err(SessionError::InvalidRuleset(_))
    ));

    let mut custom = LobbyRulesetConfig::default_commander();
    custom.starting_life = 30;
    let s1 = CommanderLiveSession::new_with_ruleset(SessionConfig::new(42, four_seats()), custom)
        .expect("session 1");
    let mut custom2 = LobbyRulesetConfig::default_commander();
    custom2.starting_life = 30;
    let s2 = CommanderLiveSession::new_with_ruleset(SessionConfig::new(42, four_seats()), custom2)
        .expect("session 2");

    for viewer in s1.seat_ids() {
        let v1 = s1.snapshot_for(viewer).expect("v1 snapshot");
        let v2 = s2.snapshot_for(viewer).expect("v2 snapshot");
        let j1 = serde_json::to_vec(&v1).expect("v1 json");
        let j2 = serde_json::to_vec(&v2).expect("v2 json");
        assert_eq!(fnv1a_64(&j1), fnv1a_64(&j2));
        assert!(j1.is_ascii());
        assert_eq!(v1.viewer_hand.len(), 7);
        for seat in &v1.seats {
            assert_eq!(seat.life, 30);
        }
    }
}
