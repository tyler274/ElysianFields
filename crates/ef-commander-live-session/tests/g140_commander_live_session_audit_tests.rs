#![forbid(unsafe_code)]

//! Targeted regression tests for the G140 ef-commander-live-session audit.

use ef_commander_live_session::{
    ClientCommand, CommandRejectReason, CommanderLiveSession, CustomDeckCardEntry,
    CustomDeckSubmission, DeckId, LobbyRulesetConfig, SeatConfig, SeatRole, SessionConfig,
    SessionPhase, validate_custom_deck_against_policy,
};
use ef_mtg_rules::PlayerId;

fn two_seat_config(seed: u64) -> SessionConfig {
    SessionConfig::new(
        seed,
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
        ],
    )
}

#[test]
fn lobby_ruleset_and_custom_deck_rejected_after_mulligan_and_game_over() {
    let mut session = CommanderLiveSession::new(two_seat_config(0xA101)).expect("init");
    let _ = session
        .submit_command(
            PlayerId(1),
            ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            },
        )
        .expect("seat 1 keep");
    let _ = session
        .submit_command(
            PlayerId(2),
            ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            },
        )
        .expect("seat 2 keep");
    assert_eq!(session.session_phase(), SessionPhase::ActiveGame);

    let ruleset = LobbyRulesetConfig::default_commander();
    let err_ruleset = session
        .submit_command(PlayerId(1), ClientCommand::UpdateLobbyRuleset { ruleset })
        .expect_err("mid-game ruleset update must fail");
    assert_eq!(
        err_ruleset,
        CommandRejectReason::WrongSessionPhase {
            current: SessionPhase::ActiveGame,
            expected: SessionPhase::Mulligan,
        }
    );

    let deck = CustomDeckSubmission {
        name: "Mid-Game Deck".to_owned(),
        commander_name: Some("Himeko".to_owned()),
        partner_name: None,
        main_deck: vec![CustomDeckCardEntry {
            name: "Island".to_owned(),
            quantity: 99,
        }],
        sideboard: Vec::new(),
        mtga_text: None,
    };
    let err_deck = session
        .submit_command(PlayerId(1), ClientCommand::SubmitCustomDeck { deck })
        .expect_err("mid-game custom deck must fail");
    assert_eq!(
        err_deck,
        CommandRejectReason::WrongSessionPhase {
            current: SessionPhase::ActiveGame,
            expected: SessionPhase::Mulligan,
        }
    );

    let _ = session
        .submit_command(PlayerId(2), ClientCommand::Concede)
        .expect("concede");
    let err_over = session
        .submit_command(
            PlayerId(1),
            ClientCommand::UpdateLobbyRuleset {
                ruleset: LobbyRulesetConfig::default_commander(),
            },
        )
        .expect_err("post-game ruleset update must fail");
    assert_eq!(err_over, CommandRejectReason::GameAlreadyOver);
}

#[test]
fn custom_deck_validation_rejects_blank_names_and_zero_quantity() {
    let mut ruleset = LobbyRulesetConfig::default_commander();
    ruleset.min_deck_size = 1;
    ruleset.max_deck_size = Some(10);

    let deck = CustomDeckSubmission {
        name: "Blank Entry Test".to_owned(),
        commander_name: Some("   ".to_owned()),
        partner_name: None,
        main_deck: vec![
            CustomDeckCardEntry {
                name: "   ".to_owned(),
                quantity: 1,
            },
            CustomDeckCardEntry {
                name: "Sol Ring".to_owned(),
                quantity: 0,
            },
        ],
        sideboard: Vec::new(),
        mtga_text: None,
    };
    let err = validate_custom_deck_against_policy(&deck, &ruleset).expect_err("must reject");
    let msg = err.message();
    assert!(msg.contains("commander name must not be empty"), "{msg}");
    assert!(msg.contains("card name must not be empty"), "{msg}");
    assert!(msg.contains("quantity at least 1"), "{msg}");
}

#[test]
fn snapshot_fails_closed_when_engine_player_entry_missing() {
    let mut session = CommanderLiveSession::new(two_seat_config(0xA102)).expect("init");
    let _ = session.engine_mut().state.game.players.remove(&PlayerId(2));
    let err = session
        .snapshot_for(PlayerId(1))
        .expect_err("missing engine player must return error");
    assert_eq!(
        err,
        CommandRejectReason::UnknownSeat {
            player: PlayerId(2)
        }
    );
}
