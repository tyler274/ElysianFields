//! Regression tests for Play Land execution with Auto-Pass ON during main phase
//! and honest rejection UX during Mulligan or exhausted land drops.

use ef_mtg_rules::CardKind;
use ef_wasm_web_client::{WasmArenaController, WasmSnapshot};
use serde_json::{Value, json};

fn dispatch(ctrl: &mut WasmArenaController, cmd: Value) -> WasmSnapshot {
    let raw = ctrl.handle_command_json(&cmd.to_string());
    serde_json::from_str(&raw).expect("valid WasmSnapshot JSON")
}

#[test]
fn play_land_before_keep_hand_reports_honest_rejection_and_leaves_land_drops_zero() {
    let mut ctrl = WasmArenaController::new();
    let start = dispatch(
        &mut ctrl,
        json!({
            "cmd": "StartSoloCommander",
            "payload": {
                "player_name": "Trailblazer",
                "deck_id": "astral_express",
                "bot_count": 3,
                "seed": 42
            }
        }),
    );
    let tt = start.tabletop.expect("tabletop present");
    assert_eq!(format!("{:?}", tt.snapshot.session_phase), "Mulligan");
    let land = tt
        .snapshot
        .viewer_hand
        .iter()
        .find(|c| c.kind == CardKind::Land)
        .expect("seed 42 astral_express opens with a land in hand")
        .clone();

    let after = dispatch(
        &mut ctrl,
        json!({
            "cmd": "GameAction",
            "payload": { "action": "PlayLand", "object_id": land.object_id }
        }),
    );
    let tt2 = after.tabletop.expect("tabletop present");
    assert_eq!(tt2.snapshot.seats[0].land_drops_used, 0);
    assert!(
        after
            .toasts
            .iter()
            .any(|t| t.text.to_ascii_lowercase().contains("mulligan")
                || t.text.to_ascii_lowercase().contains("active")
                || t.text.to_ascii_lowercase().contains("phase")),
        "expected honest phase rejection toast, got: {:?}",
        after.toasts
    );
}

#[test]
fn play_land_succeeds_with_auto_pass_on_during_main_phase_and_increments_land_drops() {
    let mut ctrl = WasmArenaController::new();
    let start = dispatch(
        &mut ctrl,
        json!({
            "cmd": "StartSoloCommander",
            "payload": {
                "player_name": "Trailblazer",
                "deck_id": "astral_express",
                "bot_count": 3,
                "seed": 42
            }
        }),
    );
    assert!(
        start.priority_controls.auto_pass_no_moves,
        "Auto-Pass should default ON"
    );

    let kept = dispatch(
        &mut ctrl,
        json!({ "cmd": "GameAction", "payload": { "action": "KeepHand" } }),
    );
    let tt = kept.tabletop.expect("tabletop present");
    assert!(kept.priority_controls.auto_pass_no_moves);
    assert!(!kept.priority_controls.full_control);
    assert_eq!(tt.snapshot.seats[0].land_drops_used, 0);
    assert_eq!(
        tt.snapshot.priority_player,
        Some(ef_mtg_rules::PlayerId(0)),
        "Auto-Pass must not skip Seat 0 main phase when a land drop is legal"
    );
    assert!(
        tt.snapshot
            .legal_actions
            .iter()
            .any(|la| la.action_kind == "play_land"),
        "expected play_land in legal_actions immediately after KeepHand"
    );

    let land = tt
        .snapshot
        .viewer_hand
        .iter()
        .find(|c| c.kind == CardKind::Land)
        .expect("land in hand after KeepHand")
        .clone();

    let after = dispatch(
        &mut ctrl,
        json!({
            "cmd": "GameAction",
            "payload": { "action": "PlayLand", "object_id": land.object_id }
        }),
    );
    let tt2 = after.tabletop.expect("tabletop present");
    assert_eq!(tt2.snapshot.seats[0].land_drops_used, 1);
    assert!(
        tt2.snapshot.seats[0]
            .battlefield
            .iter()
            .any(|p| p.object_id == land.object_id),
        "land should appear on Seat 0 battlefield with Auto-Pass ON"
    );

    // Second land drop must be rejected cleanly with a coach toast.
    if let Some(second_land) = tt2
        .snapshot
        .viewer_hand
        .iter()
        .find(|c| c.kind == CardKind::Land)
        .cloned()
    {
        let rejected = dispatch(
            &mut ctrl,
            json!({
                "cmd": "GameAction",
                "payload": { "action": "PlayLand", "object_id": second_land.object_id }
            }),
        );
        let tt3 = rejected.tabletop.expect("tabletop present");
        assert_eq!(tt3.snapshot.seats[0].land_drops_used, 1);
        assert!(
            rejected
                .toasts
                .last()
                .is_some_and(|t| t.coach_tip.is_some())
        );
    }
}
