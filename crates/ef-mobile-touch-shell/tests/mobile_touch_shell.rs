//! Comprehensive deterministic tests for `ef-mobile-touch-shell`.

use ef_mobile_touch_shell::{
    FramePacerConfig, FramePacerMode, GestureConfig, GesturePhase, GestureRecognizer, Handedness,
    LayoutBreakpoint, MobileShellError, MobileTouchShell, PhaseRingConfig, PhaseRingHit,
    PhaseRingLayout, PowerInput, RecognizedGesture, SafeAreaInsets, ScreenRect, ShellAction,
    ThermalFramePacer, ThermalState, TouchEvent, TurnPhaseSlot, ViewportMetrics, ZoomLayer,
    classify_breakpoint, compute_responsive_layout, fnv1a_64, showcase_mobile_touch_shell,
    showcase_mobile_touch_shell_json,
    trig::{angle_in_arc, atan2_ddeg, cos_bps, distance_px, mirror_ddeg_horizontal, sin_bps},
};

fn default_power(now_ms: u64, temp_deci_c: i32) -> PowerInput {
    PowerInput {
        battery_pct: 90,
        charging: false,
        low_power_os_flag: false,
        temperature_deci_c: temp_deci_c,
        device_max_refresh_hz: 120,
        now_ms,
    }
}

// ---------------------------------------------------------------------------
// 1. Integer trig & FNV-1a digest tests
// ---------------------------------------------------------------------------

#[test]
fn trig_cardinal_angles_and_mirroring_are_exact() {
    assert_eq!(sin_bps(0), 0);
    assert_eq!(cos_bps(0), 10_000);
    assert_eq!(sin_bps(900), 10_000);
    assert_eq!(cos_bps(900), 0);
    assert_eq!(sin_bps(1_800), 0);
    assert_eq!(cos_bps(1_800), -10_000);
    assert_eq!(sin_bps(2_700), -10_000);
    assert_eq!(cos_bps(2_700), 0);

    assert_eq!(atan2_ddeg(0, 100), 0);
    assert_eq!(atan2_ddeg(100, 0), 900);
    assert_eq!(atan2_ddeg(0, -100), 1_800);
    assert_eq!(atan2_ddeg(-100, 0), 2_700);
    assert_eq!(atan2_ddeg(100, 100), 450);
    assert_eq!(atan2_ddeg(-100, -100), 2_250);

    assert_eq!(mirror_ddeg_horizontal(1_800), 0);
    assert_eq!(mirror_ddeg_horizontal(2_700), 2_700);
    assert_eq!(mirror_ddeg_horizontal(2_100), 3_300);
    assert!(angle_in_arc(100, 3_500, 200));
    assert!(!angle_in_arc(1_000, 3_500, 200));
    assert_eq!(distance_px(0, 0, 30, 40), 50);
}

#[test]
fn fnv1a_64_matches_standard_vectors() {
    assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(fnv1a_64(b"foobar"), 0x8594_4171_f739_67e8);
}

// ---------------------------------------------------------------------------
// 2. Touch gesture FSM tests
// ---------------------------------------------------------------------------

#[test]
fn gesture_tap_inspect_emits_on_short_release() {
    let mut fsm = GestureRecognizer::new(GestureConfig::default()).unwrap();
    assert_eq!(
        fsm.handle_event(TouchEvent::Down {
            pointer_id: 1,
            x_px: 300,
            y_px: 400,
            timestamp_ms: 10,
            target_id: "card-alpha".to_owned(),
            layer: ZoomLayer::Battlefield,
        }),
        None
    );
    assert!(matches!(fsm.phase, GesturePhase::SingleDown { .. }));
    let g = fsm.handle_event(TouchEvent::Up {
        pointer_id: 1,
        x_px: 308,
        y_px: 406,
        timestamp_ms: 95,
    });
    assert_eq!(
        g,
        Some(RecognizedGesture::TapInspect {
            target_id: "card-alpha".to_owned(),
            x_px: 308,
            y_px: 406,
        })
    );
    assert_eq!(fsm.phase, GesturePhase::Idle);
    assert_eq!(fsm.recognized_count, 1);
}

#[test]
fn gesture_long_press_zoom_triggers_via_tick_and_restores_on_up() {
    let mut fsm = GestureRecognizer::new(GestureConfig::default()).unwrap();
    fsm.handle_event(TouchEvent::Down {
        pointer_id: 7,
        x_px: 120,
        y_px: 220,
        timestamp_ms: 1_000,
        target_id: "stack-spell".to_owned(),
        layer: ZoomLayer::Stack,
    });
    // Before threshold: nothing emitted.
    assert_eq!(fsm.handle_event(TouchEvent::Tick { now_ms: 1_449 }), None);
    // At threshold: emits LongPressZoom and applies magnification.
    let g = fsm.handle_event(TouchEvent::Tick { now_ms: 1_450 });
    assert_eq!(
        g,
        Some(RecognizedGesture::LongPressZoom {
            target_id: "stack-spell".to_owned(),
            layer: ZoomLayer::Stack,
            scale_bps: 18_000,
        })
    );
    assert_eq!(fsm.zoom.stack_bps, 18_000);
    assert_eq!(fsm.zoom.battlefield_bps, 10_000);

    // Release restores previous zoom scale.
    assert_eq!(
        fsm.handle_event(TouchEvent::Up {
            pointer_id: 7,
            x_px: 120,
            y_px: 220,
            timestamp_ms: 1_700,
        }),
        None
    );
    assert_eq!(fsm.zoom.stack_bps, 10_000);
    assert_eq!(fsm.phase, GesturePhase::Idle);
}

#[test]
fn gesture_long_press_zoom_triggers_on_late_release_without_tick() {
    let mut fsm = GestureRecognizer::new(GestureConfig::default()).unwrap();
    fsm.handle_event(TouchEvent::Down {
        pointer_id: 1,
        x_px: 50,
        y_px: 50,
        timestamp_ms: 0,
        target_id: "aura-card".to_owned(),
        layer: ZoomLayer::Battlefield,
    });
    let g = fsm.handle_event(TouchEvent::Up {
        pointer_id: 1,
        x_px: 52,
        y_px: 51,
        timestamp_ms: 500,
    });
    assert_eq!(
        g,
        Some(RecognizedGesture::LongPressZoom {
            target_id: "aura-card".to_owned(),
            layer: ZoomLayer::Battlefield,
            scale_bps: 18_000,
        })
    );
}

#[test]
fn gesture_long_press_cancel_restores_prior_zoom() {
    let mut fsm = GestureRecognizer::new(GestureConfig::default()).unwrap();
    fsm.set_zoom_bps(ZoomLayer::Battlefield, 12_000);
    fsm.handle_event(TouchEvent::Down {
        pointer_id: 3,
        x_px: 100,
        y_px: 100,
        timestamp_ms: 0,
        target_id: "perm".to_owned(),
        layer: ZoomLayer::Battlefield,
    });
    assert!(fsm.handle_event(TouchEvent::Tick { now_ms: 500 }).is_some());
    assert_eq!(fsm.zoom.battlefield_bps, 18_000);

    fsm.handle_event(TouchEvent::Cancel {
        pointer_id: 3,
        timestamp_ms: 550,
    });
    assert_eq!(fsm.zoom.battlefield_bps, 12_000);
    assert_eq!(fsm.phase, GesturePhase::Idle);
}

#[test]
fn gesture_swipe_up_cast_emits_with_velocity() {
    let mut fsm = GestureRecognizer::new(GestureConfig::default()).unwrap();
    fsm.handle_event(TouchEvent::Down {
        pointer_id: 1,
        x_px: 500,
        y_px: 2_000,
        timestamp_ms: 100,
        target_id: "spell-bolt".to_owned(),
        layer: ZoomLayer::Battlefield,
    });
    fsm.handle_event(TouchEvent::Move {
        pointer_id: 1,
        x_px: 510,
        y_px: 1_900,
        timestamp_ms: 200,
    });
    assert!(matches!(fsm.phase, GesturePhase::Dragging { .. }));

    let g = fsm.handle_event(TouchEvent::Up {
        pointer_id: 1,
        x_px: 520,
        y_px: 1_750,
        timestamp_ms: 300,
    });
    assert_eq!(
        g,
        Some(RecognizedGesture::SwipeUpCast {
            target_id: "spell-bolt".to_owned(),
            delta_y_px: 250,
            velocity_px_per_sec: 1_250,
        })
    );
}

#[test]
fn gesture_swipe_up_rejects_short_or_horizontal_drags() {
    let mut fsm = GestureRecognizer::new(GestureConfig::default()).unwrap();

    // Too short upward.
    fsm.handle_event(TouchEvent::Down {
        pointer_id: 1,
        x_px: 500,
        y_px: 1_000,
        timestamp_ms: 0,
        target_id: "c1".to_owned(),
        layer: ZoomLayer::Battlefield,
    });
    fsm.handle_event(TouchEvent::Move {
        pointer_id: 1,
        x_px: 500,
        y_px: 940,
        timestamp_ms: 50,
    });
    assert_eq!(
        fsm.handle_event(TouchEvent::Up {
            pointer_id: 1,
            x_px: 500,
            y_px: 920,
            timestamp_ms: 100,
        }),
        None
    );

    // Too horizontal.
    fsm.handle_event(TouchEvent::Down {
        pointer_id: 1,
        x_px: 200,
        y_px: 1_000,
        timestamp_ms: 200,
        target_id: "c2".to_owned(),
        layer: ZoomLayer::Battlefield,
    });
    assert_eq!(
        fsm.handle_event(TouchEvent::Up {
            pointer_id: 1,
            x_px: 420,
            y_px: 850,
            timestamp_ms: 300,
        }),
        None
    );
}

#[test]
fn gesture_double_tap_tap_land_fires_within_window_and_slop() {
    let mut fsm = GestureRecognizer::new(GestureConfig::default()).unwrap();
    fsm.handle_event(TouchEvent::Down {
        pointer_id: 1,
        x_px: 400,
        y_px: 1_500,
        timestamp_ms: 100,
        target_id: "land-forest".to_owned(),
        layer: ZoomLayer::Battlefield,
    });
    assert!(matches!(
        fsm.handle_event(TouchEvent::Up {
            pointer_id: 1,
            x_px: 402,
            y_px: 1_501,
            timestamp_ms: 150,
        }),
        Some(RecognizedGesture::TapInspect { .. })
    ));

    fsm.handle_event(TouchEvent::Down {
        pointer_id: 1,
        x_px: 410,
        y_px: 1_512,
        timestamp_ms: 290,
        target_id: "land-forest".to_owned(),
        layer: ZoomLayer::Battlefield,
    });
    assert_eq!(
        fsm.handle_event(TouchEvent::Up {
            pointer_id: 1,
            x_px: 410,
            y_px: 1_512,
            timestamp_ms: 340,
        }),
        Some(RecognizedGesture::DoubleTapTapLand {
            target_id: "land-forest".to_owned(),
        })
    );
    assert!(fsm.last_tap.is_none());
}

#[test]
fn gesture_double_tap_rejects_expired_distant_or_different_target() {
    let mut fsm = GestureRecognizer::new(GestureConfig::default()).unwrap();

    // Case 1: Expired by tick.
    fsm.handle_event(TouchEvent::Down {
        pointer_id: 1,
        x_px: 100,
        y_px: 100,
        timestamp_ms: 0,
        target_id: "land-1".to_owned(),
        layer: ZoomLayer::Battlefield,
    });
    fsm.handle_event(TouchEvent::Up {
        pointer_id: 1,
        x_px: 100,
        y_px: 100,
        timestamp_ms: 50,
    });
    fsm.handle_event(TouchEvent::Tick { now_ms: 400 });
    fsm.handle_event(TouchEvent::Down {
        pointer_id: 1,
        x_px: 100,
        y_px: 100,
        timestamp_ms: 410,
        target_id: "land-1".to_owned(),
        layer: ZoomLayer::Battlefield,
    });
    assert!(matches!(
        fsm.handle_event(TouchEvent::Up {
            pointer_id: 1,
            x_px: 100,
            y_px: 100,
            timestamp_ms: 430,
        }),
        Some(RecognizedGesture::TapInspect { .. })
    ));

    // Case 2: Different target within window.
    fsm.handle_event(TouchEvent::Down {
        pointer_id: 1,
        x_px: 100,
        y_px: 100,
        timestamp_ms: 500,
        target_id: "land-2".to_owned(),
        layer: ZoomLayer::Battlefield,
    });
    assert!(matches!(
        fsm.handle_event(TouchEvent::Up {
            pointer_id: 1,
            x_px: 100,
            y_px: 100,
            timestamp_ms: 530,
        }),
        Some(RecognizedGesture::TapInspect { .. })
    ));

    // Case 3: Same target but outside double_tap_slop_px.
    fsm.handle_event(TouchEvent::Down {
        pointer_id: 1,
        x_px: 200,
        y_px: 200,
        timestamp_ms: 600,
        target_id: "land-2".to_owned(),
        layer: ZoomLayer::Battlefield,
    });
    assert!(matches!(
        fsm.handle_event(TouchEvent::Up {
            pointer_id: 1,
            x_px: 200,
            y_px: 200,
            timestamp_ms: 630,
        }),
        Some(RecognizedGesture::TapInspect { .. })
    ));
}

#[test]
fn gesture_two_finger_pinch_smooths_and_clamps_zoom_bounds() {
    let mut fsm = GestureRecognizer::new(GestureConfig::default()).unwrap();

    // Start pinch at distance 100px on Stack.
    fsm.handle_event(TouchEvent::Down {
        pointer_id: 1,
        x_px: 100,
        y_px: 500,
        timestamp_ms: 0,
        target_id: "stack".to_owned(),
        layer: ZoomLayer::Stack,
    });
    fsm.handle_event(TouchEvent::Down {
        pointer_id: 2,
        x_px: 200,
        y_px: 500,
        timestamp_ms: 10,
        target_id: "stack".to_owned(),
        layer: ZoomLayer::Stack,
    });
    assert!(matches!(fsm.phase, GesturePhase::Pinching { .. }));

    // Extreme spread -> raw clamped to 25_000, smoothed 50% from 10_000 -> 17_500.
    let g1 = fsm.handle_event(TouchEvent::Move {
        pointer_id: 2,
        x_px: 600,
        y_px: 500,
        timestamp_ms: 40,
    });
    assert_eq!(
        g1,
        Some(RecognizedGesture::TwoFingerPinchZoom {
            layer: ZoomLayer::Stack,
            scale_bps: 17_500,
            delta_bps: 7_500,
            focal_x_px: 350,
            focal_y_px: 500,
        })
    );

    // Continued extreme spread converges smoothly toward max_zoom_bps without exceeding it.
    for t in 1..=20 {
        let g = fsm.handle_event(TouchEvent::Move {
            pointer_id: 2,
            x_px: 700,
            y_px: 500,
            timestamp_ms: 40 + t * 16,
        });
        if let Some(RecognizedGesture::TwoFingerPinchZoom { scale_bps, .. }) = g {
            assert!((7_500..=25_000).contains(&scale_bps));
        }
    }
    assert!(fsm.zoom.stack_bps <= 25_000);
    assert!(fsm.zoom.stack_bps >= 24_900);

    // Extreme pinch-in clamps toward min_zoom_bps (7_500).
    for t in 1..=20 {
        let g = fsm.handle_event(TouchEvent::Move {
            pointer_id: 2,
            x_px: 101,
            y_px: 500,
            timestamp_ms: 500 + t * 16,
        });
        if let Some(RecognizedGesture::TwoFingerPinchZoom { scale_bps, .. }) = g {
            assert!(scale_bps >= 7_500);
        }
    }
    assert!(fsm.zoom.stack_bps <= 7_600);
    assert_eq!(fsm.zoom.battlefield_bps, 10_000);

    // Lifting either finger ends pinch cleanly.
    fsm.handle_event(TouchEvent::Up {
        pointer_id: 1,
        x_px: 100,
        y_px: 500,
        timestamp_ms: 1_000,
    });
    assert_eq!(fsm.phase, GesturePhase::Idle);
}

#[test]
fn gesture_pinch_promotion_from_dragging_works_on_battlefield() {
    let mut fsm = GestureRecognizer::new(GestureConfig::default()).unwrap();
    fsm.handle_event(TouchEvent::Down {
        pointer_id: 1,
        x_px: 300,
        y_px: 400,
        timestamp_ms: 0,
        target_id: "bf".to_owned(),
        layer: ZoomLayer::Battlefield,
    });
    fsm.handle_event(TouchEvent::Move {
        pointer_id: 1,
        x_px: 340,
        y_px: 400,
        timestamp_ms: 20,
    });
    assert!(matches!(fsm.phase, GesturePhase::Dragging { .. }));

    // Second finger promotes drag directly into pinching on Battlefield.
    fsm.handle_event(TouchEvent::Down {
        pointer_id: 2,
        x_px: 440,
        y_px: 400,
        timestamp_ms: 30,
        target_id: "bf".to_owned(),
        layer: ZoomLayer::Battlefield,
    });
    assert!(matches!(
        fsm.phase,
        GesturePhase::Pinching {
            layer: ZoomLayer::Battlefield,
            ..
        }
    ));
    let g = fsm.handle_event(TouchEvent::Move {
        pointer_id: 2,
        x_px: 540,
        y_px: 400,
        timestamp_ms: 60,
    });
    assert!(matches!(
        g,
        Some(RecognizedGesture::TwoFingerPinchZoom {
            layer: ZoomLayer::Battlefield,
            scale_bps: 15_000,
            ..
        })
    ));
}

#[test]
fn gesture_config_rejects_invalid_bounds() {
    let bad_zoom = GestureConfig {
        min_zoom_bps: 20_000,
        max_zoom_bps: 10_000,
        ..GestureConfig::default()
    };
    assert!(matches!(
        GestureRecognizer::new(bad_zoom),
        Err(MobileShellError::InvalidGestureConfig { .. })
    ));

    let bad_smooth = GestureConfig {
        pinch_smoothing_bps: 0,
        ..GestureConfig::default()
    };
    assert!(matches!(
        GestureRecognizer::new(bad_smooth),
        Err(MobileShellError::InvalidGestureConfig { .. })
    ));

    let bad_lp = GestureConfig {
        long_press_zoom_bps: 30_000,
        ..GestureConfig::default()
    };
    assert!(matches!(
        GestureRecognizer::new(bad_lp),
        Err(MobileShellError::InvalidGestureConfig { .. })
    ));
}

// ---------------------------------------------------------------------------
// 3. One-thumb Phase Ring layout & hit-testing tests
// ---------------------------------------------------------------------------

#[test]
fn phase_ring_hit_tests_every_slot_and_action_hub_right_and_left() {
    let vp = ViewportMetrics::phone_portrait_default();
    for handedness in [Handedness::RightHanded, Handedness::LeftHanded] {
        let layout = compute_responsive_layout(vp, handedness).unwrap();
        let ring = PhaseRingLayout::build(
            layout.phase_ring_bounds,
            handedness,
            PhaseRingConfig::default(),
            TurnPhaseSlot::Combat,
            &[TurnPhaseSlot::End],
        )
        .unwrap();

        assert_eq!(ring.zones.len(), 6);
        assert_eq!(
            ring.hit_test(ring.hub_center_x_px, ring.hub_center_y_px),
            Some(PhaseRingHit::ActionHub)
        );
        for zone in &ring.zones {
            assert_eq!(
                ring.hit_test(zone.center_x_px, zone.center_y_px),
                Some(PhaseRingHit::Phase(zone.slot)),
                "handedness={handedness:?} slot={:?}",
                zone.slot
            );
        }
        // Way outside ring bounds must miss.
        assert_eq!(ring.hit_test(0, 0), None);
    }
}

#[test]
fn phase_ring_left_handed_mirrors_right_handed_horizontally() {
    let vp = ViewportMetrics::phone_portrait_default();
    let rh_layout = compute_responsive_layout(vp, Handedness::RightHanded).unwrap();
    let lh_layout = compute_responsive_layout(vp, Handedness::LeftHanded).unwrap();
    let rh = PhaseRingLayout::build(
        rh_layout.phase_ring_bounds,
        Handedness::RightHanded,
        PhaseRingConfig::default(),
        TurnPhaseSlot::Main1,
        &[],
    )
    .unwrap();
    let lh = PhaseRingLayout::build(
        lh_layout.phase_ring_bounds,
        Handedness::LeftHanded,
        PhaseRingConfig::default(),
        TurnPhaseSlot::Main1,
        &[],
    )
    .unwrap();

    // Hub centers are symmetric around the safe-area horizontal midpoint.
    let mid_sum = rh.hub_center_x_px + lh.hub_center_x_px;
    let expected_sum = rh_layout.safe_rect.x_px + rh_layout.safe_rect.right_px();
    assert!((mid_sum - expected_sum).abs() <= 1);
    assert_eq!(rh.hub_center_y_px, lh.hub_center_y_px);

    for (r_zone, l_zone) in rh.zones.iter().zip(lh.zones.iter()) {
        assert_eq!(r_zone.slot, l_zone.slot);
        assert_eq!(l_zone.mid_ddeg, mirror_ddeg_horizontal(r_zone.mid_ddeg));
        assert!((r_zone.center_x_px + l_zone.center_x_px - expected_sum).abs() <= 2);
        assert_eq!(r_zone.center_y_px, l_zone.center_y_px);
    }
}

#[test]
fn phase_ring_stop_toggle_and_active_phase_update() {
    let bounds = ScreenRect {
        x_px: 100,
        y_px: 1_500,
        width_px: 480,
        height_px: 480,
    };
    let mut ring = PhaseRingLayout::build(
        bounds,
        Handedness::RightHanded,
        PhaseRingConfig::default(),
        TurnPhaseSlot::Upkeep,
        &[TurnPhaseSlot::Combat],
    )
    .unwrap();

    assert_eq!(ring.enabled_stops(), vec![TurnPhaseSlot::Combat]);
    assert!(ring.toggle_stop(TurnPhaseSlot::Draw));
    assert!(!ring.toggle_stop(TurnPhaseSlot::Combat));
    assert_eq!(ring.enabled_stops(), vec![TurnPhaseSlot::Draw]);

    ring.set_active_phase(TurnPhaseSlot::Main2);
    assert_eq!(ring.active_phase, TurnPhaseSlot::Main2);
    assert_eq!(ring.zones.iter().filter(|z| z.active).count(), 1);
}

#[test]
fn phase_ring_rejects_invalid_config() {
    let bad = PhaseRingConfig {
        hub_radius_bps: 7_000,
        inner_radius_bps: 5_000,
        ..PhaseRingConfig::default()
    };
    assert!(matches!(
        bad.validate(),
        Err(MobileShellError::InvalidPhaseRingConfig { .. })
    ));

    let bad_sweep = PhaseRingConfig {
        sweep_ddeg: 50,
        ..PhaseRingConfig::default()
    };
    assert!(matches!(
        bad_sweep.validate(),
        Err(MobileShellError::InvalidPhaseRingConfig { .. })
    ));
}

#[test]
fn phase_ring_rejects_point_between_hub_and_inner_ring() {
    let bounds = ScreenRect {
        x_px: 0,
        y_px: 0,
        width_px: 500,
        height_px: 500,
    };
    let ring = PhaseRingLayout::build(
        bounds,
        Handedness::RightHanded,
        PhaseRingConfig::default(),
        TurnPhaseSlot::Main1,
        &[],
    )
    .unwrap();

    let dead_zone_r = ((ring.hub_radius_px + ring.inner_radius_px) / 2) as i32;
    let dead_x = ring.hub_center_x_px - dead_zone_r;
    let dead_y = ring.hub_center_y_px;
    assert_eq!(ring.hit_test(dead_x, dead_y), None);
}

// ---------------------------------------------------------------------------
// 4. Safe-area inset responsive breakpoints tests
// ---------------------------------------------------------------------------

#[test]
fn responsive_breakpoints_classify_all_four_form_factors() {
    assert_eq!(
        classify_breakpoint(ViewportMetrics::phone_portrait_default()),
        LayoutBreakpoint::PhonePortrait
    );
    assert_eq!(
        classify_breakpoint(ViewportMetrics::phone_landscape_default()),
        LayoutBreakpoint::PhoneLandscape
    );
    assert_eq!(
        classify_breakpoint(ViewportMetrics::tablet_default()),
        LayoutBreakpoint::Tablet
    );
    assert_eq!(
        classify_breakpoint(ViewportMetrics::foldable_unfolded_default()),
        LayoutBreakpoint::FoldableUnfolded
    );
    // Near-square wide viewport without explicit hinge also maps to FoldableUnfolded.
    let square_fold = ViewportMetrics {
        width_px: 1_800,
        height_px: 1_700,
        dpi_scale_bps: 20_000,
        hinge_width_px: 0,
        insets: SafeAreaInsets::default(),
    };
    assert_eq!(
        classify_breakpoint(square_fold),
        LayoutBreakpoint::FoldableUnfolded
    );
}

#[test]
fn responsive_layout_keeps_all_zones_inside_safe_area() {
    let viewports = [
        ViewportMetrics::phone_portrait_default(),
        ViewportMetrics::phone_landscape_default(),
        ViewportMetrics::tablet_default(),
        ViewportMetrics::foldable_unfolded_default(),
    ];
    for vp in viewports {
        for handedness in [Handedness::RightHanded, Handedness::LeftHanded] {
            let layout = compute_responsive_layout(vp, handedness).unwrap();
            assert!(layout.battlefield_rect.is_within(layout.safe_rect));
            assert!(layout.stack_rect.is_within(layout.safe_rect));
            assert!(layout.hand_tray_rect.is_within(layout.safe_rect));
            assert!(layout.phase_ring_bounds.is_within(layout.safe_rect));
            assert!(layout.min_touch_target_px >= vp.dp_to_px(44));
        }
    }
}

#[test]
fn foldable_layout_separates_battlefield_and_stack_across_hinge() {
    let vp = ViewportMetrics::foldable_unfolded_default();
    let rh = compute_responsive_layout(vp, Handedness::RightHanded).unwrap();
    let hinge = rh
        .hinge_keepout_rect
        .expect("foldable must emit hinge keepout");
    assert!(hinge.width_px > 0);
    assert!(rh.stack_rect.right_px() <= hinge.x_px);
    assert!(rh.battlefield_rect.x_px >= hinge.right_px());

    let lh = compute_responsive_layout(vp, Handedness::LeftHanded).unwrap();
    let hinge_lh = lh
        .hinge_keepout_rect
        .expect("foldable must emit hinge keepout");
    assert!(lh.battlefield_rect.right_px() <= hinge_lh.x_px);
    assert!(lh.stack_rect.x_px >= hinge_lh.right_px());
}

#[test]
fn responsive_layout_saturates_oversized_insets_and_rejects_zero_dims() {
    let extreme = ViewportMetrics {
        width_px: 200,
        height_px: 200,
        dpi_scale_bps: 10_000,
        hinge_width_px: 0,
        insets: SafeAreaInsets {
            top_px: 500,
            right_px: 500,
            bottom_px: 500,
            left_px: 500,
        },
    };
    let layout = compute_responsive_layout(extreme, Handedness::RightHanded).unwrap();
    assert_eq!(layout.safe_rect.width_px, 0);
    assert_eq!(layout.safe_rect.height_px, 0);

    let zero = ViewportMetrics {
        width_px: 0,
        ..extreme
    };
    assert!(matches!(
        compute_responsive_layout(zero, Handedness::RightHanded),
        Err(MobileShellError::InvalidViewport { .. })
    ));
}

// ---------------------------------------------------------------------------
// 5. Thermal / battery adaptive frame pacer tests
// ---------------------------------------------------------------------------

#[test]
fn frame_pacer_budgets_and_deadlines_match_modes() {
    assert_eq!(FramePacerMode::BatterySaver30.target_fps(), 30);
    assert_eq!(FramePacerMode::Balanced60.target_fps(), 60);
    assert_eq!(FramePacerMode::Performance120.target_fps(), 120);
    assert_eq!(FramePacerMode::BatterySaver30.frame_budget_us(), 33_333);
    assert_eq!(FramePacerMode::Balanced60.frame_budget_us(), 16_666);
    assert_eq!(FramePacerMode::Performance120.frame_budget_us(), 8_333);

    let pacer =
        ThermalFramePacer::new(FramePacerConfig::default(), FramePacerMode::Balanced60).unwrap();
    assert!(!pacer.should_render_frame(16_665));
    assert!(pacer.should_render_frame(16_666));
    assert_eq!(pacer.next_frame_deadline_us(100_000), 116_666);
}

#[test]
fn frame_pacer_thermal_throttle_downgrades_immediately_and_recovers_stepwise() {
    let mut pacer =
        ThermalFramePacer::new(FramePacerConfig::default(), FramePacerMode::Performance120)
            .unwrap();

    // Enter Fair -> immediate downgrade 120 -> 60.
    let t1 = pacer.update(default_power(1_000, 405)).unwrap().unwrap();
    assert_eq!(t1.from_mode, FramePacerMode::Performance120);
    assert_eq!(t1.to_mode, FramePacerMode::Balanced60);
    assert_eq!(pacer.thermal_state, ThermalState::Fair);

    // Enter Serious -> immediate downgrade 60 -> 30.
    let t2 = pacer.update(default_power(2_000, 455)).unwrap().unwrap();
    assert_eq!(t2.from_mode, FramePacerMode::Balanced60);
    assert_eq!(t2.to_mode, FramePacerMode::BatterySaver30);
    assert_eq!(pacer.thermal_state, ThermalState::Serious);

    // Cool to 38.5 degC: still inside Fair hysteresis band (> 37.0 degC), no recovery to 120.
    assert_eq!(pacer.update(default_power(3_000, 385)).unwrap(), None);
    assert_eq!(pacer.thermal_state, ThermalState::Fair);
    // Wait full dwell -> recovers one step 30 -> 60 only.
    let t3 = pacer.update(default_power(8_500, 385)).unwrap().unwrap();
    assert_eq!(t3.to_mode, FramePacerMode::Balanced60);
    // Stays capped at 60 even after another dwell because Fair has not exited.
    assert_eq!(pacer.update(default_power(15_000, 385)).unwrap(), None);

    // Drop below 37.0 degC -> Nominal, dwell starts.
    assert_eq!(pacer.update(default_power(16_000, 360)).unwrap(), None);
    assert_eq!(pacer.thermal_state, ThermalState::Nominal);
    // Before 5s dwell expires: still 60.
    assert_eq!(pacer.update(default_power(20_000, 360)).unwrap(), None);
    // After 5s dwell: steps up to 120.
    let t4 = pacer.update(default_power(21_100, 360)).unwrap().unwrap();
    assert_eq!(t4.from_mode, FramePacerMode::Balanced60);
    assert_eq!(t4.to_mode, FramePacerMode::Performance120);
}

#[test]
fn frame_pacer_thermal_flap_resets_recovery_dwell_timer() {
    let mut pacer =
        ThermalFramePacer::new(FramePacerConfig::default(), FramePacerMode::Performance120)
            .unwrap();
    assert!(pacer.update(default_power(0, 495)).unwrap().is_some());
    assert_eq!(pacer.thermal_state, ThermalState::Critical);
    assert_eq!(pacer.current_mode, FramePacerMode::BatterySaver30);

    // Cool down starts dwell at t=1_000.
    assert_eq!(pacer.update(default_power(1_000, 340)).unwrap(), None);
    assert!(pacer.recovery_eligible_since_ms.is_some());
    // Thermal spike at t=5_000 cancels dwell progress.
    assert_eq!(pacer.update(default_power(5_000, 460)).unwrap(), None);
    assert_eq!(pacer.recovery_eligible_since_ms, None);

    // Re-cool at t=6_000: must wait full 5_000ms again (no upgrade at t=9_000).
    assert_eq!(pacer.update(default_power(6_000, 340)).unwrap(), None);
    assert_eq!(pacer.update(default_power(9_000, 340)).unwrap(), None);
    let tx = pacer.update(default_power(11_100, 340)).unwrap().unwrap();
    assert_eq!(tx.to_mode, FramePacerMode::Balanced60);
}

#[test]
fn frame_pacer_battery_caps_charging_and_os_low_power_flag() {
    let mut pacer =
        ThermalFramePacer::new(FramePacerConfig::default(), FramePacerMode::Performance120)
            .unwrap();

    // Discharging at 25% caps to Balanced60.
    let t1 = pacer
        .update(PowerInput {
            battery_pct: 25,
            charging: false,
            low_power_os_flag: false,
            temperature_deci_c: 320,
            device_max_refresh_hz: 120,
            now_ms: 1_000,
        })
        .unwrap()
        .unwrap();
    assert_eq!(t1.to_mode, FramePacerMode::Balanced60);

    // Discharging at 12% forces BatterySaver30.
    let t2 = pacer
        .update(PowerInput {
            battery_pct: 12,
            charging: false,
            low_power_os_flag: false,
            temperature_deci_c: 320,
            device_max_refresh_hz: 120,
            now_ms: 2_000,
        })
        .unwrap()
        .unwrap();
    assert_eq!(t2.to_mode, FramePacerMode::BatterySaver30);

    // Still discharging at 18% (< 15 + 5 hysteresis): stays BatterySaver30.
    assert_eq!(
        pacer
            .update(PowerInput {
                battery_pct: 18,
                charging: false,
                low_power_os_flag: false,
                temperature_deci_c: 320,
                device_max_refresh_hz: 120,
                now_ms: 10_000,
            })
            .unwrap(),
        None
    );

    // Charging lifts battery cap, allowing dwell recovery to Balanced60.
    assert_eq!(
        pacer
            .update(PowerInput {
                battery_pct: 18,
                charging: true,
                low_power_os_flag: false,
                temperature_deci_c: 320,
                device_max_refresh_hz: 120,
                now_ms: 11_000,
            })
            .unwrap(),
        None
    );
    let t3 = pacer
        .update(PowerInput {
            battery_pct: 19,
            charging: true,
            low_power_os_flag: false,
            temperature_deci_c: 320,
            device_max_refresh_hz: 120,
            now_ms: 16_500,
        })
        .unwrap()
        .unwrap();
    assert_eq!(t3.to_mode, FramePacerMode::Balanced60);

    // OS low-power flag immediately forces BatterySaver30 even while charging.
    let t4 = pacer
        .update(PowerInput {
            battery_pct: 80,
            charging: true,
            low_power_os_flag: true,
            temperature_deci_c: 320,
            device_max_refresh_hz: 120,
            now_ms: 17_000,
        })
        .unwrap()
        .unwrap();
    assert_eq!(t4.to_mode, FramePacerMode::BatterySaver30);
}

#[test]
fn frame_pacer_caps_to_display_refresh_and_rejects_invalid_inputs() {
    let mut pacer =
        ThermalFramePacer::new(FramePacerConfig::default(), FramePacerMode::Performance120)
            .unwrap();
    let tx = pacer
        .update(PowerInput {
            battery_pct: 95,
            charging: true,
            low_power_os_flag: false,
            temperature_deci_c: 300,
            device_max_refresh_hz: 60,
            now_ms: 100,
        })
        .unwrap()
        .unwrap();
    assert_eq!(tx.to_mode, FramePacerMode::Balanced60);

    assert!(matches!(
        pacer.update(PowerInput {
            battery_pct: 101,
            charging: false,
            low_power_os_flag: false,
            temperature_deci_c: 300,
            device_max_refresh_hz: 60,
            now_ms: 200,
        }),
        Err(MobileShellError::InvalidBatteryPercent { battery_pct: 101 })
    ));

    let bad_cfg = FramePacerConfig {
        fair_exit_deci_c: 410,
        ..FramePacerConfig::default()
    };
    assert!(matches!(
        ThermalFramePacer::new(bad_cfg, FramePacerMode::Balanced60),
        Err(MobileShellError::InvalidPacerConfig { .. })
    ));
}

#[test]
fn frame_pacer_user_preference_lowers_immediately() {
    let mut pacer =
        ThermalFramePacer::new(FramePacerConfig::default(), FramePacerMode::Performance120)
            .unwrap();
    pacer.set_user_preference(FramePacerMode::BatterySaver30);
    assert_eq!(pacer.current_mode, FramePacerMode::BatterySaver30);
    assert_eq!(pacer.transition_count, 1);
}

// ---------------------------------------------------------------------------
// 6. Unified MobileTouchShell, JSON round-trip, digest & showcase tests
// ---------------------------------------------------------------------------

#[test]
fn shell_routes_phase_ring_touches_and_preserves_stops_across_resize() {
    let mut shell = MobileTouchShell::new(
        ViewportMetrics::phone_portrait_default(),
        Handedness::RightHanded,
        FramePacerMode::Performance120,
    )
    .unwrap();

    let hub_action = shell.process_touch(TouchEvent::Down {
        pointer_id: 1,
        x_px: shell.phase_ring.hub_center_x_px,
        y_px: shell.phase_ring.hub_center_y_px,
        timestamp_ms: 10,
        target_id: "ring-hub".to_owned(),
        layer: ZoomLayer::Battlefield,
    });
    assert_eq!(hub_action, Some(ShellAction::ActionHubPressed));

    let upkeep = shell.phase_ring.zones[0];
    let stop_action = shell.process_touch(TouchEvent::Down {
        pointer_id: 1,
        x_px: upkeep.center_x_px,
        y_px: upkeep.center_y_px,
        timestamp_ms: 20,
        target_id: "ring-upk".to_owned(),
        layer: ZoomLayer::Battlefield,
    });
    assert_eq!(
        stop_action,
        Some(ShellAction::PhaseStopToggled {
            slot: TurnPhaseSlot::Upkeep,
            stop_enabled: true,
        })
    );

    shell.set_active_phase(TurnPhaseSlot::Main2);
    shell
        .resize_viewport(ViewportMetrics::tablet_default())
        .unwrap();
    shell.set_handedness(Handedness::LeftHanded).unwrap();

    assert_eq!(shell.layout.breakpoint, LayoutBreakpoint::Tablet);
    assert_eq!(shell.handedness, Handedness::LeftHanded);
    assert_eq!(shell.phase_ring.active_phase, TurnPhaseSlot::Main2);
    assert!(
        shell
            .phase_ring
            .enabled_stops()
            .contains(&TurnPhaseSlot::Upkeep)
    );
}

#[test]
fn shell_json_round_trip_and_fnv1a_digest_are_lossless_and_sensitive() {
    let mut shell = MobileTouchShell::new(
        ViewportMetrics::foldable_unfolded_default(),
        Handedness::RightHanded,
        FramePacerMode::Performance120,
    )
    .unwrap();
    shell.gesture_fsm.set_zoom_bps(ZoomLayer::Stack, 16_500);
    shell.toggle_phase_stop(TurnPhaseSlot::Draw);
    let _ = shell.update_power(default_power(1_000, 415)).unwrap();

    let digest_before = shell.state_digest();
    assert_eq!(digest_before.len(), 16);
    assert!(digest_before.chars().all(|c| c.is_ascii_hexdigit()));

    let json = shell.to_json().unwrap();
    let restored = MobileTouchShell::from_json(&json).unwrap();
    assert_eq!(restored, shell);
    assert_eq!(restored.state_digest(), digest_before);

    let snap = shell.snapshot();
    assert_eq!(snap.state_digest, digest_before);
    assert_eq!(snap.event_seq, shell.event_seq);

    // Mutating any field changes the digest.
    shell.set_active_phase(TurnPhaseSlot::End);
    assert_ne!(shell.state_digest(), digest_before);
}

#[test]
fn showcase_mobile_touch_shell_exercises_all_subsystems_deterministically() {
    let a = showcase_mobile_touch_shell();
    let b = showcase_mobile_touch_shell();
    assert_eq!(a, b);
    assert!(a.json_round_trip_ok);
    assert_eq!(a.state_digest.len(), 16);
    assert_eq!(
        a.breakpoints_verified,
        vec![
            LayoutBreakpoint::PhonePortrait,
            LayoutBreakpoint::PhoneLandscape,
            LayoutBreakpoint::Tablet,
            LayoutBreakpoint::FoldableUnfolded,
        ]
    );
    assert!(a.recognized_actions.iter().any(|x| matches!(
        x,
        ShellAction::Gesture(RecognizedGesture::TapInspect { .. })
    )));
    assert!(a.recognized_actions.iter().any(|x| matches!(
        x,
        ShellAction::Gesture(RecognizedGesture::DoubleTapTapLand { .. })
    )));
    assert!(a.recognized_actions.iter().any(|x| matches!(
        x,
        ShellAction::Gesture(RecognizedGesture::LongPressZoom { .. })
    )));
    assert!(a.recognized_actions.iter().any(|x| matches!(
        x,
        ShellAction::Gesture(RecognizedGesture::SwipeUpCast { .. })
    )));
    assert!(a.recognized_actions.iter().any(|x| matches!(
        x,
        ShellAction::Gesture(RecognizedGesture::TwoFingerPinchZoom { .. })
    )));
    assert_eq!(
        a.right_handed_hit,
        Some(PhaseRingHit::Phase(TurnPhaseSlot::Main1))
    );
    assert_eq!(
        a.left_handed_hit,
        Some(PhaseRingHit::Phase(TurnPhaseSlot::Main1))
    );
    assert_eq!(a.final_pacer_mode, FramePacerMode::Performance120);
    assert!(a.thermal_transitions.len() >= 4);

    let json = showcase_mobile_touch_shell_json();
    assert!(json.contains("state_digest"));
    assert!(json.contains("FoldableUnfolded"));
}

// ---------------------------------------------------------------------------
// 7. Pinch-zoom camera controller, safe-area clamping & ASCII HUD labels
// ---------------------------------------------------------------------------

#[test]
fn pinch_zoom_camera_clamps_zoom_pan_and_handles_long_press_restore() {
    use ef_mobile_touch_shell::PinchZoomCameraState;

    let mut cam = PinchZoomCameraState::with_bounds(8_000, 20_000, 120, 90).unwrap();
    assert_eq!(cam.current_zoom_bps, 10_000);
    assert_eq!(cam.camera_distance_factor_bps(), 10_000);
    assert_eq!(cam.hud_label(), "CAM BF");
    assert_eq!(cam.format_zoom_hud(), "ZOOM 1.00x");

    let changed = cam.apply_gesture(&RecognizedGesture::TwoFingerPinchZoom {
        layer: ZoomLayer::Stack,
        scale_bps: 35_000,
        delta_bps: 25_000,
        focal_x_px: 400,
        focal_y_px: 250,
    });
    assert!(changed);
    assert_eq!(cam.active_layer, ZoomLayer::Stack);
    assert_eq!(cam.current_zoom_bps, 20_000);
    assert_eq!(cam.target_zoom_bps, 20_000);
    assert_eq!(cam.focal_x_px, 400);
    assert_eq!(cam.focal_y_px, 250);
    assert_eq!(cam.camera_distance_factor_bps(), 5_000);
    assert_eq!(cam.hud_label(), "CAM STK");
    assert_eq!(cam.format_zoom_hud(), "ZOOM 2.00x");

    cam.set_pan_clamped(500, -500);
    assert_eq!((cam.pan_x_px, cam.pan_y_px), (120, -90));
    cam.pan_by(-30, 200);
    assert_eq!((cam.pan_x_px, cam.pan_y_px), (90, 90));

    cam.reset();
    assert_eq!(cam.current_zoom_bps, 10_000);
    assert_eq!((cam.pan_x_px, cam.pan_y_px), (0, 0));

    assert!(cam.apply_gesture(&RecognizedGesture::LongPressZoom {
        target_id: "card-1".to_owned(),
        layer: ZoomLayer::Battlefield,
        scale_bps: 18_000,
    }));
    assert_eq!(cam.target_zoom_bps, 18_000);
    cam.step_towards_target(5_000);
    assert_eq!(cam.current_zoom_bps, 14_000);
    assert!(cam.release_long_press_zoom());
    assert_eq!(cam.target_zoom_bps, 10_000);

    assert!(PinchZoomCameraState::with_bounds(20_000, 10_000, 100, 100).is_err());
    assert!(PinchZoomCameraState::with_bounds(8_000, 20_000, -1, 100).is_err());
}

#[test]
fn safe_area_insets_clamp_proportionally_and_expose_thumb_zone() {
    let insets = SafeAreaInsets {
        top_px: 300,
        right_px: 300,
        bottom_px: 300,
        left_px: 100,
    };
    let clamped = insets.clamped_to(200, 300);
    assert_eq!(clamped.left_px + clamped.right_px, 200);
    assert_eq!(clamped.top_px + clamped.bottom_px, 300);
    assert_eq!(clamped.left_px, 50);
    assert_eq!(clamped.right_px, 150);
    assert_eq!(clamped.top_px, 150);
    assert_eq!(clamped.bottom_px, 150);

    let empty = SafeAreaInsets::default();
    assert!(empty.is_empty());
    let floored = empty.with_thumb_floor(48, 16);
    assert_eq!(floored.bottom_px, 48);
    assert_eq!(floored.left_px, 16);
    assert_eq!(floored.right_px, 16);
    assert_eq!(floored.top_px, 0);

    let layout = compute_responsive_layout(
        ViewportMetrics::phone_portrait_default(),
        Handedness::RightHanded,
    )
    .unwrap();
    let (cx, cy) = layout.clamp_point_to_safe_area(-50, 9_999);
    assert_eq!(cx, layout.safe_rect.x_px);
    assert_eq!(cy, layout.safe_rect.bottom_px() - 1);
    assert!(layout.is_in_thumb_zone(
        layout.phase_ring_bounds.x_px + 2,
        layout.phase_ring_bounds.y_px + 2
    ));
    assert!(!layout.is_in_thumb_zone(layout.safe_rect.x_px + 2, layout.safe_rect.y_px + 2));
}

#[test]
fn all_mobile_hud_labels_are_strictly_ascii() {
    let mut labels = Vec::new();
    for slot in TurnPhaseSlot::ALL {
        labels.push(slot.short_label());
    }
    for bp in [
        LayoutBreakpoint::PhonePortrait,
        LayoutBreakpoint::PhoneLandscape,
        LayoutBreakpoint::Tablet,
        LayoutBreakpoint::FoldableUnfolded,
    ] {
        labels.push(bp.hud_label());
    }
    for mode in [
        FramePacerMode::BatterySaver30,
        FramePacerMode::Balanced60,
        FramePacerMode::Performance120,
    ] {
        labels.push(mode.hud_label());
    }
    for layer in [ZoomLayer::Battlefield, ZoomLayer::Stack] {
        labels.push(layer.hud_label());
    }
    let actions = [
        ShellAction::ActionHubPressed,
        ShellAction::PhaseStopToggled {
            slot: TurnPhaseSlot::Combat,
            stop_enabled: true,
        },
        ShellAction::Gesture(RecognizedGesture::TapInspect {
            target_id: "c1".to_owned(),
            x_px: 0,
            y_px: 0,
        }),
        ShellAction::Gesture(RecognizedGesture::LongPressZoom {
            target_id: "c1".to_owned(),
            layer: ZoomLayer::Stack,
            scale_bps: 18_000,
        }),
        ShellAction::Gesture(RecognizedGesture::SwipeUpCast {
            target_id: "c1".to_owned(),
            delta_y_px: 120,
            velocity_px_per_sec: 800,
        }),
        ShellAction::Gesture(RecognizedGesture::DoubleTapTapLand {
            target_id: "l1".to_owned(),
        }),
        ShellAction::Gesture(RecognizedGesture::TwoFingerPinchZoom {
            layer: ZoomLayer::Battlefield,
            scale_bps: 15_000,
            delta_bps: 5_000,
            focal_x_px: 100,
            focal_y_px: 100,
        }),
    ];
    for action in &actions {
        labels.push(action.hud_label());
    }

    for label in labels {
        assert!(!label.is_empty());
        assert!(label.is_ascii(), "non-ASCII HUD label detected: {label:?}");
    }
}
