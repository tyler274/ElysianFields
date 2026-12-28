#![forbid(unsafe_code)]
//! Offline unit and integration tests for `ef-live-window-bridge`.

use accesskit::{Action, Live, Role, TreeId};
use bevy::MinimalPlugins;
use bevy::prelude::App;
use bevy::state::app::StatesPlugin;
use ef_bevy_renderer::{DoubleBufferedExtractor, EfRendererPlugin, HardwareExecutionLabel};
use ef_bevy_table_3d::{ClarityTransitionState, Tabletop3dRuntimePlugin};
use ef_live_window_bridge::{
    AccessKitHudSnapshot, BridgeActionIntent, BridgeError, BridgeFrameState, BridgeInputEvent,
    BridgeInputQueue, BridgeInputRouter, BridgeIntentQueue, BridgeLegalAction, BridgeMode,
    BridgePointerEvent, BridgeTelemetry, HUD_LIST_NODE_ID, HUD_ROOT_NODE_ID, HUD_SKIP_NODE_ID,
    HUD_STATUS_NODE_ID, HUD_WCAG_NODE_ID, LiveWindowBridgeConfig, LiveWindowBridgePlugin,
    PointerActionHitbox, PointerButtonKind, PointerHitboxTable, TargetPlatform,
    WcagContrastProfileSpec, action_node_id, build_accesskit_hud_snapshot,
    build_headless_window_bridge_app, current_platform_hint, run_live_window_bridge_showcase,
    run_live_window_bridge_showcase_json, target_platform_matrix,
};
use ef_playable_shell::{
    AssistAction, ColorVisionPreference, LaunchModeId, NavDirection, RawGamepadButton, RawKey,
    RenderBudgetTier, ShellCommand, TouchGesture,
};
use ef_render_viewport_plan::PlatformRenderTarget;

#[test]
fn bridge_mode_roundtrips_all_six_modes_with_launch_mode_id() {
    assert_eq!(BridgeMode::ALL.len(), 6);
    for mode in BridgeMode::ALL {
        let launch = mode.to_launch_mode();
        assert_eq!(BridgeMode::from_launch_mode(launch), mode);
        assert!(!mode.label().is_empty());
        assert!(!mode.slug().is_empty());
    }
    assert!(BridgeMode::Commander.is_multiplayer());
    assert!(BridgeMode::PvPvE.is_multiplayer());
    assert!(!BridgeMode::Tutorial.is_multiplayer());
    assert!(!BridgeMode::Stage3d.is_multiplayer());
    assert_eq!(
        BridgeMode::from_launch_mode(LaunchModeId::TheaterArchive),
        BridgeMode::Stage3d
    );
}

#[test]
fn plugin_mounts_tabletop_and_renderer_plugins_idempotently() {
    let app = build_headless_window_bridge_app();
    assert!(app.is_plugin_added::<Tabletop3dRuntimePlugin>());
    assert!(app.is_plugin_added::<EfRendererPlugin>());
    assert!(app.world().contains_resource::<BridgeFrameState>());
    assert!(app.world().contains_resource::<AccessKitHudSnapshot>());
    assert!(app.world().contains_resource::<BridgeTelemetry>());
    assert!(app.world().contains_resource::<DoubleBufferedExtractor>());

    let mut preloaded = App::new();
    preloaded.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        Tabletop3dRuntimePlugin,
        EfRendererPlugin::for_target(
            PlatformRenderTarget::BrowserWebGpuPbr,
            HardwareExecutionLabel::HeadlessCi,
        ),
        LiveWindowBridgePlugin::for_target(
            PlatformRenderTarget::BrowserWebGpuPbr,
            HardwareExecutionLabel::HeadlessCi,
        ),
    ));
    preloaded.update();
    assert_eq!(
        preloaded
            .world()
            .resource::<LiveWindowBridgeConfig>()
            .render_target,
        PlatformRenderTarget::BrowserWebGpuPbr
    );
    assert_eq!(
        preloaded.world().resource::<BridgeTelemetry>().bridge_ticks,
        1
    );
}

#[test]
fn accesskit_snapshot_reflects_mode_turn_phase_wcag_and_actions() {
    let mut frame = BridgeFrameState {
        mode: BridgeMode::Commander,
        turn: 4,
        phase_label: "Declare Blockers".to_owned(),
        active_player_label: "March 7th".to_owned(),
        life_totals: vec![("Stelle".to_owned(), 38), ("March 7th".to_owned(), 35)],
        stack_depth: 2,
        color_vision: ColorVisionPreference::HighContrast,
        focused_action_index: 1,
        ..BridgeFrameState::default()
    };
    frame.flags.flat_tactical_clarity = true;

    let snap = build_accesskit_hud_snapshot(&frame, 7);
    assert_eq!(snap.tree_update.tree_id, TreeId::ROOT);
    assert_eq!(snap.tree_update.focus, action_node_id(1));
    assert_eq!(snap.summary.revision, 7);
    assert_eq!(snap.summary.legal_action_count, 3);
    assert_eq!(snap.wcag_profile.wcag_level, "AAA");
    assert_eq!(snap.wcag_profile.min_contrast_ratio_x100, 710);

    let root = snap.find_node(HUD_ROOT_NODE_ID).expect("root node");
    assert_eq!(root.role(), Role::Window);
    assert!(root.label().unwrap_or_default().contains("Commander Pod"));
    assert!(root.label().unwrap_or_default().contains("Turn 4"));

    let status = snap.find_node(HUD_STATUS_NODE_ID).expect("status node");
    assert_eq!(status.role(), Role::Status);
    assert_eq!(status.live(), Some(Live::Polite));
    let status_val = status.value().unwrap_or_default();
    assert!(status_val.contains("Declare Blockers"));
    assert!(status_val.contains("Stack: 2"));
    assert!(status_val.contains("March 7th: 35"));

    let wcag = snap.find_node(HUD_WCAG_NODE_ID).expect("wcag node");
    assert!(wcag.value().unwrap_or_default().contains("WCAG AAA"));
    assert!(
        wcag.value()
            .unwrap_or_default()
            .contains("Flat Tactical Clarity")
    );

    let list = snap.find_node(HUD_LIST_NODE_ID).expect("list node");
    assert_eq!(list.role(), Role::List);
    assert_eq!(list.children().len(), 3);

    let focused_btn = snap.find_node(action_node_id(1)).expect("action 1 button");
    assert_eq!(focused_btn.role(), Role::Button);
    assert!(focused_btn.supports_action(Action::Focus));
    assert!(focused_btn.supports_action(Action::Click));
}

#[test]
fn accesskit_snapshot_falls_back_to_status_focus_when_no_legal_actions() {
    let mut frame = BridgeFrameState::default();
    frame.set_legal_actions(Vec::new());
    let snap = build_accesskit_hud_snapshot(&frame, 1);
    assert_eq!(snap.tree_update.focus, HUD_STATUS_NODE_ID);
    assert_eq!(snap.summary.legal_action_count, 0);
    assert_eq!(snap.summary.total_nodes, 5);
}

#[test]
fn accesskit_snapshot_marks_disabled_actions_without_click_capability() {
    let mut frame = BridgeFrameState::default();
    frame.set_legal_actions(vec![
        BridgeLegalAction::enabled("pass", "Pass Priority", "priority"),
        BridgeLegalAction::enabled("locked", "Locked Spell", "spell").disabled(),
    ]);
    let snap = build_accesskit_hud_snapshot(&frame, 2);
    let enabled_btn = snap.find_node(action_node_id(0)).expect("enabled btn");
    let disabled_btn = snap.find_node(action_node_id(1)).expect("disabled btn");
    assert!(enabled_btn.supports_action(Action::Click));
    assert!(!enabled_btn.is_disabled());
    assert!(!disabled_btn.supports_action(Action::Click));
    assert!(disabled_btn.is_disabled());
}

#[test]
fn accesskit_skip_node_announces_cutscene_and_zero_ms_skip_state() {
    let mut frame = BridgeFrameState::default();
    frame.flags.cutscene_active = true;
    let snap_active = build_accesskit_hud_snapshot(&frame, 1);
    let skip_node = snap_active
        .find_node(HUD_SKIP_NODE_ID)
        .expect("skip node active");
    assert!(
        skip_node
            .value()
            .unwrap_or_default()
            .contains("0 ms instant skip ready")
    );

    frame.flags.paused = true;
    let snap_paused = build_accesskit_hud_snapshot(&frame, 2);
    let paused_node = snap_paused
        .find_node(HUD_SKIP_NODE_ID)
        .expect("skip node paused");
    assert!(paused_node.value().unwrap_or_default().contains("Paused"));
}

#[test]
fn wcag_contrast_specs_cover_all_five_color_vision_profiles() {
    for pref in ColorVisionPreference::ALL {
        let spec = WcagContrastProfileSpec::from_preference(pref);
        assert_eq!(spec.profile, pref);
        assert!(spec.shape_glyphs_enabled);
        assert!(spec.min_contrast_ratio_x100 >= 450);
    }
    let hc = WcagContrastProfileSpec::from_preference(ColorVisionPreference::HighContrast);
    assert_eq!(hc.wcag_level, "AAA");
    assert!(hc.min_contrast_ratio_x100 >= 700);
}

#[test]
fn keyboard_navigation_wraps_in_both_directions_and_confirms_action() {
    let mut router = BridgeInputRouter::default();
    let mut frame = BridgeFrameState::default();
    let hitboxes = PointerHitboxTable::stacked_defaults(frame.legal_actions.len());
    let mut telemetry = BridgeTelemetry::default();

    let up_wrap = router
        .route(
            BridgeInputEvent::Keyboard(RawKey::ArrowUp),
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("up wrap");
    assert_eq!(
        up_wrap,
        Some(BridgeActionIntent::MoveFocus {
            direction: NavDirection::Up,
            new_focus_index: 2,
        })
    );

    let down_wrap = router
        .route(
            BridgeInputEvent::Keyboard(RawKey::ArrowDown),
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("down wrap");
    assert_eq!(
        down_wrap,
        Some(BridgeActionIntent::MoveFocus {
            direction: NavDirection::Down,
            new_focus_index: 0,
        })
    );

    let confirm = router
        .route(
            BridgeInputEvent::Keyboard(RawKey::Enter),
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("confirm");
    assert_eq!(
        confirm,
        Some(BridgeActionIntent::SelectAction {
            action_id: "play-land-plains".to_owned(),
            action_index: 0,
        })
    );
}

#[test]
fn disabled_action_cannot_be_selected_via_keyboard_or_primary_click() {
    let mut router = BridgeInputRouter::default();
    let mut frame = BridgeFrameState::default();
    frame.set_legal_actions(vec![
        BridgeLegalAction::enabled("blocked", "Blocked Action", "spell").disabled(),
    ]);
    let hitboxes = PointerHitboxTable::stacked_defaults(1);
    let mut telemetry = BridgeTelemetry::default();

    let kb = router
        .route(
            BridgeInputEvent::Keyboard(RawKey::Enter),
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("kb");
    assert_eq!(kb, None);

    let click = router
        .route(
            BridgeInputEvent::Pointer(BridgePointerEvent::Click {
                x: 60.0,
                y: 120.0,
                button: PointerButtonKind::Primary,
            }),
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("click");
    assert_eq!(
        click,
        Some(BridgeActionIntent::PointerClick {
            x: 60.0,
            y: 120.0,
            button: PointerButtonKind::Primary,
            hit_action_index: Some(0),
        })
    );
}

#[test]
fn gamepad_routes_focus_clarity_pause_back_and_zero_ms_skip() {
    let mut router = BridgeInputRouter::default();
    let mut frame = BridgeFrameState::default();
    frame.flags.cutscene_active = true;
    let hitboxes = PointerHitboxTable::stacked_defaults(frame.legal_actions.len());
    let mut telemetry = BridgeTelemetry::default();

    let skip = router
        .route(
            BridgeInputEvent::Gamepad(RawGamepadButton::West),
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("west skip");
    assert_eq!(
        skip,
        Some(BridgeActionIntent::InstantSkip { latency_ms: 0 })
    );
    assert!(!frame.flags.cutscene_active);
    assert_eq!(frame.last_skip_latency_ms, Some(0));

    let clarity = router
        .route(
            BridgeInputEvent::Gamepad(RawGamepadButton::North),
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("north clarity");
    assert_eq!(
        clarity,
        Some(BridgeActionIntent::ToggleClarity {
            flat_tactical_clarity: true,
        })
    );

    let pause = router
        .route(
            BridgeInputEvent::Gamepad(RawGamepadButton::Start),
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("start pause");
    assert_eq!(
        pause,
        Some(BridgeActionIntent::TogglePause { paused: true })
    );

    let resume = router
        .route(
            BridgeInputEvent::Gamepad(RawGamepadButton::East),
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("east resumes from pause");
    assert_eq!(
        resume,
        Some(BridgeActionIntent::TogglePause { paused: false })
    );

    let cancel = router
        .route(
            BridgeInputEvent::Gamepad(RawGamepadButton::East),
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("east back");
    assert_eq!(cancel, Some(BridgeActionIntent::BackOrCancel));
}

#[test]
fn pointer_hover_click_and_wheel_resolve_hitboxes_and_miss_cleanly() {
    let mut router = BridgeInputRouter::default();
    let mut frame = BridgeFrameState::default();
    let hitboxes = PointerHitboxTable::stacked_defaults(frame.legal_actions.len());
    let mut telemetry = BridgeTelemetry::default();

    let hover = router
        .route(
            BridgeInputEvent::Pointer(BridgePointerEvent::Move { x: 80.0, y: 170.0 }),
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("hover");
    assert_eq!(
        hover,
        Some(BridgeActionIntent::PointerHover { x: 80.0, y: 170.0 })
    );
    assert_eq!(frame.focused_action_index, 1);

    let primary = router
        .route(
            BridgeInputEvent::Pointer(BridgePointerEvent::Click {
                x: 80.0,
                y: 170.0,
                button: PointerButtonKind::Primary,
            }),
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("primary hit");
    assert_eq!(
        primary,
        Some(BridgeActionIntent::SelectAction {
            action_id: "cast-trailblaze-strike".to_owned(),
            action_index: 1,
        })
    );

    let miss = router
        .route(
            BridgeInputEvent::Pointer(BridgePointerEvent::Click {
                x: 900.0,
                y: 900.0,
                button: PointerButtonKind::Secondary,
            }),
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("miss");
    assert_eq!(
        miss,
        Some(BridgeActionIntent::PointerClick {
            x: 900.0,
            y: 900.0,
            button: PointerButtonKind::Secondary,
            hit_action_index: None,
        })
    );

    let wheel = router
        .route(
            BridgeInputEvent::Pointer(BridgePointerEvent::Wheel { delta_y: -1.5 }),
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("wheel");
    assert_eq!(
        wheel,
        Some(BridgeActionIntent::CameraScroll { delta_y: -1.5 })
    );
}

#[test]
fn pointer_hitbox_rejects_nan_coordinates() {
    let rect = PointerActionHitbox {
        action_index: 0,
        min_x: 0.0,
        min_y: 0.0,
        max_x: 100.0,
        max_y: 100.0,
    };
    assert!(rect.contains(50.0, 50.0));
    assert!(!rect.contains(f32::NAN, 50.0));
    assert!(!rect.contains(50.0, f32::INFINITY));
}

#[test]
fn instant_skip_triggers_at_zero_ms_from_all_input_families() {
    let triggers = [
        BridgeInputEvent::InstantSkip,
        BridgeInputEvent::Keyboard(RawKey::KeyS),
        BridgeInputEvent::Gamepad(RawGamepadButton::West),
        BridgeInputEvent::Touch(TouchGesture::DoubleTapSkip),
        BridgeInputEvent::Assist(AssistAction::InstantSkipNow),
    ];
    let mut router = BridgeInputRouter::default();
    let mut frame = BridgeFrameState::default();
    let hitboxes = PointerHitboxTable::stacked_defaults(frame.legal_actions.len());
    let mut telemetry = BridgeTelemetry::default();

    for trigger in triggers {
        frame.flags.cutscene_active = true;
        let intent = router
            .route(trigger, &mut frame, &hitboxes, &mut telemetry)
            .expect("skip ok");
        assert_eq!(
            intent,
            Some(BridgeActionIntent::InstantSkip { latency_ms: 0 })
        );
        assert!(!frame.flags.cutscene_active);
        assert_eq!(frame.last_skip_latency_ms, Some(0));
    }
    assert_eq!(telemetry.instant_skip_count, 5);
    assert_eq!(telemetry.max_skip_latency_ms, 0);
    assert_eq!(telemetry.skip_latency_violations, 0);
}

#[test]
fn non_zero_skip_latency_remap_fails_closed_via_shell_router() {
    let mut router = BridgeInputRouter::default();
    let res = router
        .shell_router
        .bindings
        .remap_key(RawKey::KeyS, ShellCommand::SkipInstant { latency_ms: 42 });
    assert!(res.is_err());
    let err: BridgeError = res.expect_err("must fail").into();
    assert!(err.to_string().contains("0ms"));
}

#[test]
fn direct_focus_action_clamps_to_bounds_and_handles_empty_actions() {
    let mut router = BridgeInputRouter::default();
    let mut frame = BridgeFrameState::default();
    let hitboxes = PointerHitboxTable::stacked_defaults(frame.legal_actions.len());
    let mut telemetry = BridgeTelemetry::default();

    let clamped = router
        .route(
            BridgeInputEvent::FocusAction { action_index: 99 },
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("focus clamp");
    assert_eq!(
        clamped,
        Some(BridgeActionIntent::SetFocus { action_index: 2 })
    );
    assert_eq!(frame.focused_action_index, 2);

    frame.set_legal_actions(Vec::new());
    let empty = router
        .route(
            BridgeInputEvent::FocusAction { action_index: 5 },
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("empty focus");
    assert_eq!(empty, None);
    assert_eq!(frame.focused_action_index, 0);
}

#[test]
fn keyboard_mode_hotkeys_switch_bridge_mode() {
    let mut router = BridgeInputRouter::default();
    let mut frame = BridgeFrameState::default();
    let hitboxes = PointerHitboxTable::stacked_defaults(frame.legal_actions.len());
    let mut telemetry = BridgeTelemetry::default();

    let pairs = [
        (RawKey::Digit1, BridgeMode::Story),
        (RawKey::Digit2, BridgeMode::Tutorial),
        (RawKey::Digit3, BridgeMode::Commander),
        (RawKey::Digit4, BridgeMode::Roguelike),
        (RawKey::Digit5, BridgeMode::PvPvE),
        (RawKey::Digit6, BridgeMode::Stage3d),
    ];
    for (key, expected) in pairs {
        let intent = router
            .route(
                BridgeInputEvent::Keyboard(key),
                &mut frame,
                &hitboxes,
                &mut telemetry,
            )
            .expect("mode hotkey");
        assert_eq!(
            intent,
            Some(BridgeActionIntent::RequestModeSwitch { mode: expected })
        );
        assert_eq!(frame.mode, expected);
    }
}

#[test]
fn assist_cycles_all_five_wcag_profiles_back_to_standard() {
    let mut router = BridgeInputRouter::default();
    let mut frame = BridgeFrameState::default();
    let hitboxes = PointerHitboxTable::stacked_defaults(frame.legal_actions.len());
    let mut telemetry = BridgeTelemetry::default();

    for _ in 0..5 {
        let _ = router
            .route(
                BridgeInputEvent::Assist(AssistAction::HighContrastCycle),
                &mut frame,
                &hitboxes,
                &mut telemetry,
            )
            .expect("cycle");
    }
    assert_eq!(frame.color_vision, ColorVisionPreference::Standard);
    assert_eq!(telemetry.color_vision_cycles, 5);
}

#[test]
fn intent_queue_is_bounded_and_preserves_fifo_order_for_newest_items() {
    let mut queue = BridgeIntentQueue::new(3);
    for i in 0..5 {
        queue.push(BridgeActionIntent::SetFocus { action_index: i });
    }
    assert_eq!(queue.total_emitted(), 5);
    assert_eq!(queue.len(), 3);
    let drained = queue.drain_all();
    assert_eq!(
        drained,
        vec![
            BridgeActionIntent::SetFocus { action_index: 2 },
            BridgeActionIntent::SetFocus { action_index: 3 },
            BridgeActionIntent::SetFocus { action_index: 4 },
        ]
    );
    assert!(queue.is_empty());
}

#[test]
fn clarity_toggle_in_app_snaps_tabletop_clarity_progress_and_rebuilds_a11y() {
    let mut app = build_headless_window_bridge_app();
    app.update();
    let initial_rebuilds = app.world().resource::<BridgeTelemetry>().a11y_rebuilds;
    assert_eq!(initial_rebuilds, 1);

    app.world_mut()
        .resource_mut::<BridgeInputQueue>()
        .push(BridgeInputEvent::Keyboard(RawKey::KeyV));
    app.update();

    let clarity = app.world().resource::<ClarityTransitionState>();
    assert!((clarity.progress - 1.0).abs() < f32::EPSILON);
    let telemetry = app.world().resource::<BridgeTelemetry>();
    assert_eq!(telemetry.clarity_toggles, 1);
    assert_eq!(telemetry.a11y_rebuilds, 2);
}

#[test]
fn target_platform_matrix_covers_linux_macos_windows_and_wasm() {
    let matrix = target_platform_matrix();
    assert_eq!(matrix.len(), 4);
    let platforms: Vec<_> = matrix.iter().map(|entry| entry.platform).collect();
    assert_eq!(platforms, TargetPlatform::ALL);

    let linux = matrix
        .iter()
        .find(|e| e.platform == TargetPlatform::Linux)
        .expect("linux");
    assert!(linux.windowing_backends.iter().any(|b| b == "x11"));
    assert!(linux.windowing_backends.iter().any(|b| b == "wayland"));
    assert!(linux.host_bevy_features_note.contains("wayland-dlopen"));
    assert_eq!(linux.streaming_budget_tier, RenderBudgetTier::Desktop);

    let wasm = matrix
        .iter()
        .find(|e| e.platform == TargetPlatform::WebAssembly)
        .expect("wasm");
    assert_eq!(wasm.target_triple, "wasm32-unknown-unknown");
    assert_eq!(wasm.mount_path.as_deref(), Some("/elysianfields"));
    assert_eq!(wasm.streaming_budget_tier, RenderBudgetTier::MobileWebGpu);
    let expected_host = if cfg!(target_arch = "wasm32") {
        TargetPlatform::WebAssembly
    } else if cfg!(target_os = "macos") {
        TargetPlatform::MacOs
    } else if cfg!(target_os = "windows") {
        TargetPlatform::Windows
    } else {
        TargetPlatform::Linux
    };
    assert_eq!(current_platform_hint(), expected_host);
}

#[test]
fn live_window_bridge_showcase_runs_deterministically_and_passes_all_checks() {
    let r1 = run_live_window_bridge_showcase();
    let r2 = run_live_window_bridge_showcase();
    assert_eq!(r1, r2);
    assert!(r1.all_checks_passed);
    assert_eq!(r1.frames_executed, 6);
    assert_eq!(r1.active_mode, BridgeMode::Commander);
    assert_eq!(r1.inputs_processed, 13);
    assert_eq!(r1.intents_emitted, 13);
    assert_eq!(r1.exercised_devices.len(), 5);
    assert_eq!(r1.instant_skip_count, 2);
    assert_eq!(r1.max_skip_latency_ms, 0);
    assert!(r1.keyboard_parity_ok);
    assert!(r1.instant_skip_guarantee_ok);
    assert!(r1.tabletop_plugin_mounted);
    assert!(r1.renderer_plugin_mounted);
    assert!(r1.renderer_swaps >= 6);
    assert!(r1.renderer_zero_capacity_growth);
    assert_eq!(r1.accesskit_summary.focus_node_id, action_node_id(1).0);
    assert_eq!(r1.accesskit_summary.turn, 2);
    assert_eq!(r1.platform_matrix.len(), 4);
    assert_ne!(r1.report_digest, 0);
}

#[test]
fn live_window_bridge_showcase_json_roundtrips_cleanly() {
    let json = run_live_window_bridge_showcase_json().expect("json");
    let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid json");
    assert_eq!(parsed["all_checks_passed"], true);
    assert_eq!(parsed["max_skip_latency_ms"], 0);
    assert_eq!(parsed["platform_matrix"].as_array().map(Vec::len), Some(4));
}
