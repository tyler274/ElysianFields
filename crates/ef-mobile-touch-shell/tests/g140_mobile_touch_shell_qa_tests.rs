#![forbid(unsafe_code)]
//! G140 QA integration tests for `ef-mobile-touch-shell`: touch gesture bounds,
//! safe-area clamping, minimum tap-target enforcement, and deterministic transitions.

use ef_mobile_touch_shell::{
    DEFAULT_CAST_COMMIT_PX, DEFAULT_DRAG_CANCEL_PX, DEFAULT_DRAG_ENGAGE_PX, DragCastDecision,
    DragCastHysteresisConfig, DragCastPhase, FramePacerMode, Handedness, LayoutBreakpoint,
    MIN_SWIPE_VELOCITY_PX_PER_SEC, MIN_THUMB_TARGET_PX, MobileTouchShell, PhaseRingHit, PowerInput,
    SafeAreaInsets, ScreenRect, ShellAction, TOUCH_SAFE_AREA_BOUNDS_KANI_HARNESS_COUNT, TouchEvent,
    TurnPhaseSlot, ViewportMetrics, ZoomLayer, clamp_rect_into_safe_area_pure,
    clamp_safe_area_and_viewport_pure, clamp_swipe_velocity_pure, enforce_min_tap_target_pure,
    is_valid_tap_target_pure, safe_area_bounds_digest, showcase_mobile_touch_shell,
    step_drag_cast_hysteresis_pure,
};

#[test]
fn safe_area_clamping_tap_targets_and_bounds_digest_hold_at_extremes() {
    assert_eq!(TOUCH_SAFE_AREA_BOUNDS_KANI_HARNESS_COUNT, 2);

    // Extreme u32::MAX viewport and inset combinations stay overflow-free and non-negative.
    let extreme_insets = SafeAreaInsets {
        top_px: u32::MAX,
        right_px: u32::MAX,
        bottom_px: u32::MAX,
        left_px: u32::MAX,
    };
    let (clamped, safe) = clamp_safe_area_and_viewport_pure(u32::MAX, u32::MAX, extreme_insets);
    assert!(u64::from(clamped.left_px) + u64::from(clamped.right_px) <= u64::from(i32::MAX as u32));
    assert!(u64::from(clamped.top_px) + u64::from(clamped.bottom_px) <= u64::from(i32::MAX as u32));
    assert!(safe.x_px >= 0 && safe.y_px >= 0);

    // Zero viewport collapses safe rect cleanly to 0x0.
    let (zero_clamped, zero_safe) = clamp_safe_area_and_viewport_pure(0, 0, extreme_insets);
    assert_eq!(zero_clamped, SafeAreaInsets::default());
    assert_eq!(zero_safe.width_px, 0);
    assert_eq!(zero_safe.height_px, 0);

    // Notch phone portrait safe rect & 44 px minimum tap-target expansion.
    let notch = SafeAreaInsets {
        top_px: 54,
        right_px: 0,
        bottom_px: 34,
        left_px: 0,
    };
    let (c_notch, s_notch) = clamp_safe_area_and_viewport_pure(1_080, 2_340, notch);
    assert_eq!(c_notch, notch);
    assert_eq!(
        s_notch,
        ScreenRect {
            x_px: 0,
            y_px: 54,
            width_px: 1_080,
            height_px: 2_340 - 88,
        }
    );

    let tiny_btn = ScreenRect {
        x_px: 2,
        y_px: 10,
        width_px: 12,
        height_px: 16,
    };
    assert!(!is_valid_tap_target_pure(tiny_btn, s_notch));
    let fixed_btn = enforce_min_tap_target_pure(tiny_btn, s_notch);
    assert!(fixed_btn.width_px >= MIN_THUMB_TARGET_PX);
    assert!(fixed_btn.height_px >= MIN_THUMB_TARGET_PX);
    assert!(is_valid_tap_target_pure(fixed_btn, s_notch));

    // Tiny safe area smaller than 44 px saturates cleanly without escaping.
    let mini_safe = ScreenRect {
        x_px: 10,
        y_px: 20,
        width_px: 24,
        height_px: 30,
    };
    let mini_fixed = enforce_min_tap_target_pure(
        ScreenRect {
            x_px: 999,
            y_px: -999,
            width_px: 100,
            height_px: 100,
        },
        mini_safe,
    );
    assert_eq!(mini_fixed, mini_safe);
    assert!(is_valid_tap_target_pure(mini_fixed, mini_safe));

    // clamp_rect_into_safe_area_pure handles i32::MIN/i32::MAX origins.
    let clamped_far = clamp_rect_into_safe_area_pure(
        ScreenRect {
            x_px: i32::MIN,
            y_px: i32::MAX,
            width_px: 50,
            height_px: 50,
        },
        s_notch,
    );
    assert_eq!(clamped_far.x_px, s_notch.x_px);
    assert_eq!(
        clamped_far.y_px,
        s_notch.y_px + (s_notch.height_px - 50) as i32
    );

    // Bounds digest is deterministic and sensitive to inset and rect mutations.
    let d1 = safe_area_bounds_digest(c_notch, s_notch);
    let d2 = safe_area_bounds_digest(c_notch, s_notch);
    let d3 = safe_area_bounds_digest(
        SafeAreaInsets {
            bottom_px: 35,
            ..c_notch
        },
        s_notch,
    );
    assert_eq!(d1, d2);
    assert_ne!(d1, d3);
}

#[test]
fn drag_cast_hysteresis_deadzone_and_swipe_velocity_bounds() {
    let cfg = DragCastHysteresisConfig::default();
    assert_eq!(
        cfg.normalized(),
        DragCastHysteresisConfig {
            engage_px: DEFAULT_DRAG_ENGAGE_PX,
            cancel_px: DEFAULT_DRAG_CANCEL_PX,
            cast_commit_px: DEFAULT_CAST_COMMIT_PX,
            min_swipe_velocity_px_per_sec: MIN_SWIPE_VELOCITY_PX_PER_SEC,
            max_swipe_velocity_px_per_sec: cfg.max_swipe_velocity_px_per_sec,
        }
    );

    // Inverted config normalizes monotonically.
    let inverted = DragCastHysteresisConfig {
        engage_px: 40,
        cancel_px: 90,
        cast_commit_px: 20,
        min_swipe_velocity_px_per_sec: 9_000,
        max_swipe_velocity_px_per_sec: 1_000,
    }
    .normalized();
    assert!(inverted.cancel_px <= inverted.engage_px);
    assert!(inverted.engage_px <= inverted.cast_commit_px);
    assert!(inverted.min_swipe_velocity_px_per_sec <= inverted.max_swipe_velocity_px_per_sec);

    // Velocity helper guards zero dt, zero max, and clamps huge distances.
    assert_eq!(clamp_swipe_velocity_pure(200, 0, 8_000), 0);
    assert_eq!(clamp_swipe_velocity_pure(200, 100, 0), 0);
    assert_eq!(clamp_swipe_velocity_pure(u32::MAX, 1, 8_000), 8_000);
    assert_eq!(clamp_swipe_velocity_pure(100, 200, 8_000), 500);

    // Full Schmitt-trigger transition sequence including deadzone hold and velocity gating.
    assert_eq!(
        step_drag_cast_hysteresis_pure(DragCastPhase::Idle, -15, 50, false, cfg),
        (DragCastPhase::Idle, DragCastDecision::StayIdle)
    );
    assert_eq!(
        step_drag_cast_hysteresis_pure(DragCastPhase::Idle, 18, 50, false, cfg),
        (DragCastPhase::Idle, DragCastDecision::StayIdle)
    );
    assert_eq!(
        step_drag_cast_hysteresis_pure(DragCastPhase::Idle, 24, 50, false, cfg),
        (DragCastPhase::Dragging, DragCastDecision::BeginDrag)
    );
    assert_eq!(
        step_drag_cast_hysteresis_pure(DragCastPhase::Dragging, 18, 50, false, cfg),
        (DragCastPhase::Dragging, DragCastDecision::HoldHysteresis)
    );
    assert_eq!(
        step_drag_cast_hysteresis_pure(DragCastPhase::Dragging, 11, 50, false, cfg),
        (DragCastPhase::Idle, DragCastDecision::CancelToIdle)
    );
    assert_eq!(
        step_drag_cast_hysteresis_pure(DragCastPhase::Dragging, 96, 50, false, cfg),
        (DragCastPhase::CastArmed, DragCastDecision::ArmCast)
    );
    // Zero duration or slow release rejects cast fail-closed.
    assert_eq!(
        step_drag_cast_hysteresis_pure(DragCastPhase::CastArmed, 120, 0, true, cfg),
        (DragCastPhase::Idle, DragCastDecision::RejectVelocity)
    );
    assert_eq!(
        step_drag_cast_hysteresis_pure(DragCastPhase::CastArmed, 100, 2_000, true, cfg),
        (DragCastPhase::Idle, DragCastDecision::RejectVelocity)
    );
    // Valid swipe commits cast cleanly.
    assert_eq!(
        step_drag_cast_hysteresis_pure(DragCastPhase::CastArmed, 150, 200, true, cfg),
        (DragCastPhase::Idle, DragCastDecision::CommitCast)
    );
    // Falling back into deadzone while armed steps down to Dragging; below cancel aborts.
    assert_eq!(
        step_drag_cast_hysteresis_pure(DragCastPhase::CastArmed, 18, 50, false, cfg),
        (DragCastPhase::Dragging, DragCastDecision::HoldHysteresis)
    );
    assert_eq!(
        step_drag_cast_hysteresis_pure(DragCastPhase::CastArmed, 5, 50, false, cfg),
        (DragCastPhase::Idle, DragCastDecision::CancelToIdle)
    );
}

#[test]
fn shell_state_transitions_mirroring_breakpoints_and_showcase_are_deterministic() {
    let mut shell = MobileTouchShell::new(
        ViewportMetrics::phone_portrait_default(),
        Handedness::RightHanded,
        FramePacerMode::Performance120,
    )
    .expect("default shell");
    let initial_digest = shell.state_digest();
    assert_eq!(initial_digest.len(), 16);
    assert!(initial_digest.is_ascii());

    // Pressing the Phase Ring ActionHub emits ActionHubPressed.
    let hub = shell.phase_ring.hit_test(
        shell.phase_ring.hub_center_x_px,
        shell.phase_ring.hub_center_y_px,
    );
    assert_eq!(hub, Some(PhaseRingHit::ActionHub));
    let hub_action = shell.process_touch(TouchEvent::Down {
        pointer_id: 1,
        x_px: shell.phase_ring.hub_center_x_px,
        y_px: shell.phase_ring.hub_center_y_px,
        timestamp_ms: 100,
        target_id: "hub".to_owned(),
        layer: ZoomLayer::Battlefield,
    });
    assert_eq!(hub_action, Some(ShellAction::ActionHubPressed));

    // Toggle a phase stop and mirror handedness: stops and active phase persist.
    shell.set_active_phase(TurnPhaseSlot::Main2);
    let toggled = shell.toggle_phase_stop(TurnPhaseSlot::Draw);
    assert!(toggled);
    let stops_before = shell.phase_ring.enabled_stops();
    shell
        .set_handedness(Handedness::LeftHanded)
        .expect("mirror to left-handed");
    assert_eq!(shell.phase_ring.active_phase, TurnPhaseSlot::Main2);
    assert_eq!(shell.phase_ring.enabled_stops(), stops_before);
    assert_ne!(shell.state_digest(), initial_digest);

    // No-op handedness change leaves sequence unchanged.
    let seq_before = shell.event_seq;
    shell
        .set_handedness(Handedness::LeftHanded)
        .expect("redundant left-handed");
    assert_eq!(shell.event_seq, seq_before);

    // Responsive breakpoint transitions across all form factors.
    for (vp, expected_bp) in [
        (
            ViewportMetrics::phone_portrait_default(),
            LayoutBreakpoint::PhonePortrait,
        ),
        (
            ViewportMetrics::phone_landscape_default(),
            LayoutBreakpoint::PhoneLandscape,
        ),
        (ViewportMetrics::tablet_default(), LayoutBreakpoint::Tablet),
        (
            ViewportMetrics::foldable_unfolded_default(),
            LayoutBreakpoint::FoldableUnfolded,
        ),
    ] {
        shell.resize_viewport(vp).expect("resize");
        assert_eq!(shell.layout.breakpoint, expected_bp);
    }

    // Thermal spike throttles frame pacer immediately; digest updates and JSON round-trips.
    let tx = shell
        .update_power(PowerInput {
            battery_pct: 90,
            charging: false,
            low_power_os_flag: false,
            temperature_deci_c: 470,
            device_max_refresh_hz: 120,
            now_ms: 5_000,
        })
        .expect("update power");
    assert!(tx.is_some());
    assert_eq!(
        shell.frame_pacer.current_mode,
        FramePacerMode::BatterySaver30
    );

    let json = shell.to_json().expect("serialize shell");
    assert!(json.is_ascii());
    let restored = MobileTouchShell::from_json(&json).expect("deserialize shell");
    assert_eq!(restored, shell);
    assert_eq!(restored.state_digest(), shell.state_digest());

    // Showcase run is strictly deterministic and pure ASCII.
    let s1 = showcase_mobile_touch_shell();
    let s2 = showcase_mobile_touch_shell();
    assert_eq!(s1, s2);
    assert_eq!(s1.state_digest, s2.state_digest);
    assert!(s1.json_round_trip_ok);
    assert_eq!(s1.breakpoints_verified.len(), 4);
}
