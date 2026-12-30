//! Wave G169.3 UX regression tests for non-final 4p human concession routing,
//! real `LossReason` formatting, tabletop shortcuts, toast placement, and beam contrast.

#![forbid(unsafe_code)]

use ef_commander_live_session::SessionPhase;
use ef_mtg_rules::{LossReason, ObjectId, PlayerId, PlayerStatus};
use ef_wasm_web_client::game_ops::format_loss_reason;
use ef_wasm_web_client::{WasmArenaController, WasmCommand, WasmGameAction, WasmScreen};
use serde_json::json;

const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

fn dispatch(ctrl: &mut WasmArenaController, cmd: WasmCommand) -> ef_wasm_web_client::WasmSnapshot {
    ctrl.handle_command(cmd)
}

#[test]
fn non_final_four_player_concede_routes_to_match_summary_with_ongoing_status() {
    let mut ctrl = WasmArenaController::new();
    let started = dispatch(
        &mut ctrl,
        WasmCommand::StartSoloCommander {
            player_name: "Trailblazer".to_owned(),
            deck_id: "astral_express".to_owned(),
            bot_count: 3,
            seed: 42,
        },
    );
    assert_eq!(started.screen, WasmScreen::Tabletop);
    assert_eq!(
        started
            .tabletop
            .as_ref()
            .expect("tabletop")
            .snapshot
            .seats
            .len(),
        4
    );

    let _kept = dispatch(
        &mut ctrl,
        WasmCommand::GameAction(json!({ "action": "KeepHand", "bottom_card_ids": [] })),
    );

    let conceded = dispatch(
        &mut ctrl,
        WasmCommand::GameAction(serde_json::to_value(WasmGameAction::Concede).unwrap()),
    );
    assert_eq!(conceded.screen, WasmScreen::MatchSummary);

    let tt = conceded.tabletop.expect("tabletop after concede");
    assert!(tt.viewer_eliminated);
    assert_eq!(tt.viewer_loss_reason.as_deref(), Some("Player Conceded"));
    assert!(!tt.awaiting_human);
    // With 3 AI bots still active, the session is NOT GameOver yet.
    assert!(!matches!(tt.session_phase, SessionPhase::GameOver { .. }));
    assert!(tt.snapshot.winner.is_none());

    let seat0 = tt
        .snapshot
        .seats
        .iter()
        .find(|s| s.player == PlayerId(0))
        .expect("seat 0");
    assert_eq!(seat0.status, PlayerStatus::Lost(LossReason::Conceded));

    let active_bots = tt
        .snapshot
        .seats
        .iter()
        .filter(|s| s.player != PlayerId(0) && s.status == PlayerStatus::Active)
        .count();
    assert_eq!(active_bots, 3);
}

#[test]
fn final_two_player_concede_transitions_to_game_over_summary_with_real_reason() {
    let mut ctrl = WasmArenaController::new();
    let _started = dispatch(
        &mut ctrl,
        WasmCommand::StartSoloCommander {
            player_name: "Trailblazer".to_owned(),
            deck_id: "belobog_citadel".to_owned(),
            bot_count: 1,
            seed: 99,
        },
    );
    let _kept = dispatch(
        &mut ctrl,
        WasmCommand::GameAction(json!({ "action": "KeepHand", "bottom_card_ids": [] })),
    );
    let conceded = dispatch(
        &mut ctrl,
        WasmCommand::GameAction(serde_json::to_value(WasmGameAction::Concede).unwrap()),
    );
    assert_eq!(conceded.screen, WasmScreen::MatchSummary);
    let tt = conceded.tabletop.expect("tabletop");
    assert!(tt.viewer_eliminated);
    assert_eq!(tt.viewer_loss_reason.as_deref(), Some("Player Conceded"));
    assert_eq!(
        tt.session_phase,
        SessionPhase::GameOver {
            winner: Some(PlayerId(1))
        }
    );
    assert_eq!(tt.snapshot.winner, Some(PlayerId(1)));
}

#[test]
fn format_loss_reason_covers_all_variants_pure_ascii() {
    let cases = [
        (LossReason::ZeroOrLessLife, "Life <= 0"),
        (
            LossReason::LethalCommanderDamage(ObjectId(77)),
            "Commander Damage",
        ),
        (LossReason::LethalPoison, "Poison Counters"),
        (LossReason::EmptyLibraryDraw, "Library Empty"),
        (LossReason::Conceded, "Player Conceded"),
    ];
    for (reason, expected) in cases {
        let label = format_loss_reason(reason);
        assert_eq!(label, expected);
        assert!(label.is_ascii());
    }
}

#[test]
fn web_assets_wire_elimination_banner_shortcuts_toasts_and_low_contrast_beam() {
    assert!(APP_JS.contains("Eliminated - Match Ongoing"));
    assert!(APP_JS.contains("Last Player Standing"));
    assert!(APP_JS.contains("Victory: ${winnerName} (Seat ${Number(winnerSeatId) + 1})"));
    assert!(APP_JS.contains("ELIMINATED"));
    assert!(APP_JS.contains("e.code === \"Space\" || e.key === \" \""));
    assert!(APP_JS.contains("{ capture: true }"));
    assert!(APP_JS.contains("window.scrollTo(savedX, savedY)"));
    assert!(APP_JS.contains("keyLower === \"q\""));
    assert!(APP_JS.contains("keyLower === \"z\""));
    assert!(APP_JS.contains("keyLower === \"g\""));
    assert!(APP_JS.contains("isContentEditable"));
    assert!(STYLES_CSS.contains("rgba(247, 243, 234, 0.08)"));
    assert!(STYLES_CSS.contains("bottom: 18px;"));
    assert!(STYLES_CSS.contains("max-width: 320px;"));
}
