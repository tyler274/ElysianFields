//! G144 audit QA tests for `ef-arena-gui-state` covering `SyncMulligan`
//! target-mode clearing, toast-queue ceiling trimming after oversized
//! deserialization, modal mutex, and keyboard focus-ring wraparound.

#![forbid(unsafe_code)]

use ef_arena_gui_state::{
    ArenaGuiState, ArenaScreen, ArenaUiInput, BoundedNavHistory, GuiModalKind, GuiModalMutexState,
    MAX_NAV_HISTORY_CAP, MAX_TOASTS, MulliganView, TargetMode, TargetOrigin, ToastSeverity,
    focus_ring_step_checked, focus_ring_step_pure,
};

#[test]
fn sync_mulligan_clears_target_mode_and_toasts_trim_to_cap() {
    let mut state = ArenaGuiState::new();
    let _ = state.apply(ArenaUiInput::BeginTargetMode {
        source_object_id: 1,
        source_name: "Beam".to_owned(),
        prompt: "Pick target".to_owned(),
        valid_target_ids: vec![2],
        required_targets: 1,
        origin: TargetOrigin::HandSpell,
    });
    assert!(matches!(state.target_mode, TargetMode::Selecting(_)));

    let _ = state.apply(ArenaUiInput::SyncMulligan(MulliganView::default()));
    assert_eq!(state.screen, ArenaScreen::MulliganModal);
    assert_eq!(state.target_mode, TargetMode::Inactive);

    // Push past MAX_TOASTS and verify strict ceiling holds.
    for i in 0..(MAX_TOASTS + 5) {
        let _ = state.apply(ArenaUiInput::PushToast {
            code: format!("T{i}"),
            message: "msg".to_owned(),
            severity: ToastSeverity::Info,
            ttl_ticks: None,
        });
    }
    assert_eq!(state.toasts.len(), MAX_TOASTS);

    // Simulate oversized deserialized queue; next push must trim back down to MAX_TOASTS.
    let mut json_val = serde_json::to_value(&state).expect("serialize");
    let toasts = json_val["toasts"].as_array_mut().expect("toasts array");
    let extra = toasts[0].clone();
    toasts.push(extra.clone());
    toasts.push(extra);
    let mut restored: ArenaGuiState = serde_json::from_value(json_val).expect("deserialize");
    assert_eq!(restored.toasts.len(), MAX_TOASTS + 2);
    let _ = restored.apply(ArenaUiInput::PushToast {
        code: "TRIM".to_owned(),
        message: "trim".to_owned(),
        severity: ToastSeverity::Warning,
        ttl_ticks: None,
    });
    assert_eq!(restored.toasts.len(), MAX_TOASTS);
}

#[test]
fn modal_mutex_nav_history_and_focus_ring_bounds_hold() {
    let mut modal = GuiModalMutexState::new();
    modal.open(GuiModalKind::Settings);
    assert_eq!(modal.active(), GuiModalKind::Settings);
    assert!(modal.validate_exclusive().is_ok());
    modal.open(GuiModalKind::Inspector);
    assert_eq!(modal.active(), GuiModalKind::Inspector);
    assert!(modal.validate_exclusive().is_ok());
    modal.close();
    assert_eq!(modal.active(), GuiModalKind::None);

    assert!(BoundedNavHistory::new(ArenaScreen::MainMenu, 0).is_err());
    assert!(BoundedNavHistory::new(ArenaScreen::MainMenu, MAX_NAV_HISTORY_CAP + 1).is_err());
    let mut nav = BoundedNavHistory::new(ArenaScreen::MainMenu, 2).expect("valid cap");
    nav.navigate_to(ArenaScreen::MultiplayerLobby);
    nav.navigate_to(ArenaScreen::Deckbuilder);
    nav.navigate_to(ArenaScreen::LiveTabletop);
    assert!(nav.is_within_cap());
    assert_eq!(nav.back_stack.len(), 2);

    assert_eq!(focus_ring_step_pure(0, 0, true), None);
    assert!(focus_ring_step_checked(0, 0, false).is_err());
    assert_eq!(focus_ring_step_pure(0, 4, false), Some(3));
    assert_eq!(focus_ring_step_pure(3, 4, true), Some(0));
}
