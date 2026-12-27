//! Integration tests for mobile card-explainer drawer, auto-pass thumb ring,
//! swipe-to-cast / drag-to-target FSM, and 4 GB Mobile SoC thermal/VRAM profile.

use ef_mobile_touch_shell::{
    ArenaAutoPassToggleState, ArenaThumbRingHit, ArenaThumbRingLayout, CastDragConfig,
    CastDragController, CastDragState, ExplainerDrawerController, ExplainerDrawerInput,
    ExplainerDrawerState, FramePacerMode, Handedness, MAX_DRAWER_ZOOM_BPS,
    MAX_NESTED_EXPLAINER_DEPTH, MIN_DRAWER_ZOOM_BPS, MOBILE_4GB_CRITICAL_VRAM_MIB,
    MOBILE_4GB_MAX_VRAM_MIB, MOBILE_4GB_THROTTLED_VRAM_MIB, PhaseRingConfig, PhaseRingLayout,
    ScreenRect, SocPowerSample, TargetAnchor, ThermalState, TouchAutoPassMode, TurnPhaseSlot,
    ViewportMetrics, compute_explainer_drawer_layout, compute_mobile_4gb_soc_budget,
};

#[test]
fn explainer_drawer_layout_adapts_portrait_and_landscape_within_safe_bounds() {
    let portrait = ViewportMetrics::phone_portrait_default();
    let p_half = compute_explainer_drawer_layout(portrait, ExplainerDrawerState::Half, 12_000, 5);
    assert!(p_half.is_portrait);
    assert!(p_half.drawer_rect.is_within(p_half.safe_rect));
    assert!(p_half.card_anatomy_rect.is_within(p_half.drawer_rect));
    assert_eq!(
        p_half.nested_explainer_rects.len(),
        usize::from(MAX_NESTED_EXPLAINER_DEPTH)
    );
    for rect in &p_half.nested_explainer_rects {
        assert!(rect.is_within(p_half.drawer_rect));
    }

    let landscape = ViewportMetrics::phone_landscape_default();
    let l_exp =
        compute_explainer_drawer_layout(landscape, ExplainerDrawerState::Expanded, 99_999, 2);
    assert!(!l_exp.is_portrait);
    assert_eq!(l_exp.zoom_bps, MAX_DRAWER_ZOOM_BPS);
    assert!(l_exp.drawer_rect.is_within(l_exp.safe_rect));
    assert!(l_exp.drawer_rect.width_px < l_exp.safe_rect.width_px);
    assert_eq!(l_exp.nested_explainer_rects.len(), 2);

    let closed = compute_explainer_drawer_layout(portrait, ExplainerDrawerState::Closed, 500, 2);
    assert_eq!(closed.zoom_bps, MIN_DRAWER_ZOOM_BPS);
    assert_eq!(closed.drawer_rect.height_px, 0);
    assert!(closed.nested_explainer_rects.is_empty());
}

#[test]
fn explainer_drawer_controller_handles_long_press_pinch_drag_and_dismiss() {
    let mut ctrl = ExplainerDrawerController::default();
    assert_eq!(ctrl.state, ExplainerDrawerState::Closed);

    ctrl.apply(ExplainerDrawerInput::LongPressCard {
        card_id: 42,
        nested_count: 9,
    });
    assert_eq!(ctrl.state, ExplainerDrawerState::Half);
    assert_eq!(ctrl.active_card_id, Some(42));
    assert_eq!(ctrl.nested_count, MAX_NESTED_EXPLAINER_DEPTH);

    ctrl.apply(ExplainerDrawerInput::PinchZoom { scale_bps: 18_500 });
    assert_eq!(ctrl.zoom_bps, 18_500);
    assert_eq!(ctrl.state, ExplainerDrawerState::Expanded);

    ctrl.apply(ExplainerDrawerInput::VerticalDrag { delta_y_px: 80 });
    assert_eq!(ctrl.state, ExplainerDrawerState::Half);
    ctrl.apply(ExplainerDrawerInput::VerticalDrag { delta_y_px: 80 });
    assert_eq!(ctrl.state, ExplainerDrawerState::Peek);
    ctrl.apply(ExplainerDrawerInput::VerticalDrag { delta_y_px: 80 });
    assert_eq!(ctrl.state, ExplainerDrawerState::Closed);
    assert_eq!(ctrl.active_card_id, None);
}

#[test]
fn thumb_ring_integrates_autopass_toggle_pills_and_hit_testing() {
    let viewport = ViewportMetrics::phone_portrait_default();
    let ring_bounds = ScreenRect {
        x_px: 690,
        y_px: 1950,
        width_px: 420,
        height_px: 420,
    };
    let ring = PhaseRingLayout::build(
        ring_bounds,
        Handedness::RightHanded,
        PhaseRingConfig::default(),
        TurnPhaseSlot::Main1,
        &[TurnPhaseSlot::Combat],
    )
    .unwrap();

    let combined =
        ArenaThumbRingLayout::build(viewport, ring, TouchAutoPassMode::SmartAutoPassNoLegalMoves);
    assert!(combined.toggle_pills[0].active);
    assert!(!combined.toggle_pills[1].active);
    assert!(!combined.toggle_pills[2].active);

    let yield_pill = combined.toggle_pills[1].rect;
    assert_eq!(
        combined.hit_test(yield_pill.x_px + 10, yield_pill.y_px + 10),
        Some(ArenaThumbRingHit::AutoPassToggle(
            TouchAutoPassMode::YieldUntilEndOfTurn
        ))
    );

    let mut toggle = ArenaAutoPassToggleState::default();
    // Short tap toggles Smart -> Yield.
    toggle.begin_hub_press(1_000);
    assert_eq!(
        toggle.end_hub_press(1_120),
        TouchAutoPassMode::YieldUntilEndOfTurn
    );
    // New stack item interrupts Yield back to SmartAutoPass.
    assert!(toggle.notify_new_stack_item());
    assert_eq!(toggle.mode, TouchAutoPassMode::SmartAutoPassNoLegalMoves);

    // Long press toggles HoldFullControl; survives begin_new_turn.
    toggle.begin_hub_press(2_000);
    assert_eq!(
        toggle.end_hub_press(2_400),
        TouchAutoPassMode::HoldFullControl
    );
    toggle.begin_new_turn();
    assert_eq!(toggle.mode, TouchAutoPassMode::HoldFullControl);
}

#[test]
fn cast_drag_fsm_respects_deadzone_target_snap_and_cancel_return() {
    let mut fsm = CastDragController::new(CastDragConfig::default());
    let targets = [
        TargetAnchor {
            target_id: 101,
            x_px: 500,
            y_px: 700,
        },
        TargetAnchor {
            target_id: 202,
            x_px: 800,
            y_px: 700,
        },
    ];

    fsm.pointer_down(7, 500, 1_000);
    // Inside deadzone (dx=10, dy=-12): stays PendingDeadzone.
    assert!(matches!(
        fsm.pointer_move(510, 988, &targets),
        CastDragState::PendingDeadzone { card_id: 7, .. }
    ));

    // Release inside deadzone cancels cleanly.
    assert_eq!(
        fsm.pointer_up(510, 988, &targets),
        CastDragState::Cancelled { card_id: 7 }
    );

    // Pull up into commit band near target 101 and release to commit.
    fsm.pointer_down(7, 500, 1_000);
    assert!(matches!(
        fsm.pointer_move(500, 920, &targets),
        CastDragState::Dragging { card_id: 7, .. }
    ));
    assert_eq!(
        fsm.pointer_move(520, 710, &targets),
        CastDragState::Targeting {
            card_id: 7,
            snapped_target: Some(101),
            current_x_px: 520,
            current_y_px: 710,
        }
    );
    assert_eq!(
        fsm.pointer_up(520, 710, &targets),
        CastDragState::CommittedCast {
            card_id: 7,
            target: Some(101),
        }
    );

    // Pull back down before release cancels safely.
    fsm.pointer_down(9, 500, 1_000);
    let _ = fsm.pointer_move(500, 760, &targets);
    assert_eq!(
        fsm.pointer_up(500, 970, &targets),
        CastDragState::Cancelled { card_id: 9 }
    );
}

#[test]
fn mobile_4gb_soc_profile_enforces_vram_ceiling_and_thermal_step_down() {
    let nominal = compute_mobile_4gb_soc_budget(
        ThermalState::Nominal,
        SocPowerSample {
            battery_pct: 80,
            charging: false,
            low_power_os_flag: false,
        },
    );
    assert_eq!(nominal.target_fps, 60);
    assert_eq!(nominal.frame_pacer_mode, FramePacerMode::Balanced60);
    assert_eq!(nominal.vram_budget_mib, MOBILE_4GB_MAX_VRAM_MIB);

    let fair = compute_mobile_4gb_soc_budget(
        ThermalState::Fair,
        SocPowerSample {
            battery_pct: 70,
            charging: false,
            low_power_os_flag: false,
        },
    );
    assert_eq!(fair.target_fps, 60);
    assert!(fair.vram_budget_mib < nominal.vram_budget_mib);

    let serious = compute_mobile_4gb_soc_budget(
        ThermalState::Serious,
        SocPowerSample {
            battery_pct: 70,
            charging: true,
            low_power_os_flag: false,
        },
    );
    assert_eq!(serious.target_fps, 30);
    assert_eq!(serious.frame_pacer_mode, FramePacerMode::BatterySaver30);
    assert_eq!(serious.vram_budget_mib, MOBILE_4GB_THROTTLED_VRAM_MIB);

    let critical = compute_mobile_4gb_soc_budget(
        ThermalState::Critical,
        SocPowerSample {
            battery_pct: 100,
            charging: true,
            low_power_os_flag: false,
        },
    );
    assert_eq!(critical.target_fps, 30);
    assert_eq!(critical.vram_budget_mib, MOBILE_4GB_CRITICAL_VRAM_MIB);

    let low_batt = compute_mobile_4gb_soc_budget(
        ThermalState::Nominal,
        SocPowerSample {
            battery_pct: 12,
            charging: false,
            low_power_os_flag: false,
        },
    );
    assert_eq!(low_batt.target_fps, 30);
    assert!(low_batt.vram_budget_mib <= MOBILE_4GB_THROTTLED_VRAM_MIB);
}
