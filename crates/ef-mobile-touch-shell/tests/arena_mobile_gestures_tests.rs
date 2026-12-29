#![forbid(unsafe_code)]
//! Integration tests for mobile MTG Arena touch gestures, swipe-to-cast arc
//! cancel hysteresis, safe-area camera clamping, compact LIFO stack drawer,
//! and thumb-reach auto-pass toggle geometry.

use ef_mobile_touch_shell::{
    ARENA_MOBILE_GESTURES_KANI_HARNESS_COUNT, ArenaMobileGesturesSnapshot, CompactStackDrawerState,
    Handedness, LayoutBreakpoint, MIN_THUMB_TARGET_PX, MobileInspectConfig, MobileInspectEvent,
    MobileInspectFsm, MobileInspectState, MobileInspectTransition, SWIPE_ARC_SAMPLE_COUNT,
    SafeAreaBattlefieldCamera, SafeAreaInsets, StackDrawerDetent, StackDrawerEntry,
    SwipeCastArcConfig, SwipeCastArcController, SwipeCastArcPhase, ThumbReachZone, ViewportMetrics,
    arena_mobile_gestures_digest, compute_compact_stack_drawer_layout,
    compute_thumb_auto_pass_geometry,
};

fn phone_portrait() -> ViewportMetrics {
    ViewportMetrics {
        width_px: 1_170,
        height_px: 2_532,
        dpi_scale_bps: 30_000,
        hinge_width_px: 0,
        insets: SafeAreaInsets {
            top_px: 141,
            right_px: 0,
            bottom_px: 102,
            left_px: 0,
        },
    }
}

fn phone_landscape() -> ViewportMetrics {
    ViewportMetrics {
        width_px: 2_532,
        height_px: 1_170,
        dpi_scale_bps: 30_000,
        hinge_width_px: 0,
        insets: SafeAreaInsets {
            top_px: 0,
            right_px: 141,
            bottom_px: 63,
            left_px: 141,
        },
    }
}

fn tablet_landscape() -> ViewportMetrics {
    ViewportMetrics {
        width_px: 2_388,
        height_px: 1_668,
        dpi_scale_bps: 20_000,
        hinge_width_px: 0,
        insets: SafeAreaInsets {
            top_px: 48,
            right_px: 0,
            bottom_px: 40,
            left_px: 0,
        },
    }
}

#[test]
fn long_press_inspect_opens_zoom_and_bounded_nested_keywords() {
    assert_eq!(ARENA_MOBILE_GESTURES_KANI_HARNESS_COUNT, 2);
    let cfg = MobileInspectConfig::default();
    let mut fsm = MobileInspectFsm::new();
    assert_eq!(fsm.state, MobileInspectState::Idle);

    // Drag beyond slop cancels pending long press.
    assert_eq!(
        fsm.step(
            MobileInspectEvent::PointerDown {
                card_id: 10,
                x_px: 400,
                y_px: 1_800,
                now_ms: 0,
            },
            &cfg
        ),
        MobileInspectTransition::PressStarted { card_id: 10 }
    );
    assert_eq!(
        fsm.step(
            MobileInspectEvent::PointerMove {
                x_px: 400,
                y_px: 1_750,
                now_ms: 100,
            },
            &cfg
        ),
        MobileInspectTransition::PressCancelled
    );
    assert_eq!(fsm.state, MobileInspectState::Idle);

    // Holding steady past threshold opens zoomed card, then bounded nested keywords.
    fsm.step(
        MobileInspectEvent::PointerDown {
            card_id: 42,
            x_px: 500,
            y_px: 1_900,
            now_ms: 1_000,
        },
        &cfg,
    );
    assert_eq!(
        fsm.step(MobileInspectEvent::Tick { now_ms: 1_280 }, &cfg),
        MobileInspectTransition::ZoomOpened { card_id: 42 }
    );
    assert_eq!(
        fsm.step(
            MobileInspectEvent::OpenNestedKeyword { keyword_id: 1 },
            &cfg
        ),
        MobileInspectTransition::KeywordOpened {
            keyword_id: 1,
            depth: 1,
        }
    );
    assert_eq!(
        fsm.step(
            MobileInspectEvent::OpenNestedKeyword { keyword_id: 2 },
            &cfg
        ),
        MobileInspectTransition::KeywordOpened {
            keyword_id: 2,
            depth: 2,
        }
    );
    assert_eq!(
        fsm.step(
            MobileInspectEvent::OpenNestedKeyword { keyword_id: 3 },
            &cfg
        ),
        MobileInspectTransition::KeywordOpened {
            keyword_id: 3,
            depth: 3,
        }
    );
    // 4th nested keyword is rejected at max depth.
    assert_eq!(
        fsm.step(
            MobileInspectEvent::OpenNestedKeyword { keyword_id: 4 },
            &cfg
        ),
        MobileInspectTransition::None
    );
    assert_eq!(fsm.keyword_depth(), 3);
    assert_eq!(
        fsm.step(MobileInspectEvent::PopNestedKeyword, &cfg),
        MobileInspectTransition::KeywordPopped { remaining_depth: 2 }
    );
    assert_eq!(
        fsm.step(MobileInspectEvent::Dismiss, &cfg),
        MobileInspectTransition::Closed
    );
    assert_eq!(fsm.state, MobileInspectState::Idle);
}

#[test]
fn swipe_cast_arc_hysteresis_prevents_jitter_and_double_fire() {
    let cfg = SwipeCastArcConfig::default();
    let mut ctrl = SwipeCastArcController::new();
    ctrl.begin(99, 585, 2_100);
    assert_eq!(ctrl.phase, SwipeCastArcPhase::CancelZone);

    // Lifting to 100 px (< cancel_exit_px=112) stays inside CancelZone.
    ctrl.drag(585, 2_000, cfg);
    assert_eq!(ctrl.phase, SwipeCastArcPhase::CancelZone);

    // Lifting past cancel_exit_px arms the cast.
    ctrl.drag(585, 1_960, cfg);
    assert_eq!(ctrl.phase, SwipeCastArcPhase::Armed);

    // Jittering back to 100 px (> cancel_enter_px=84) stays Armed due to hysteresis!
    ctrl.drag(585, 2_000, cfg);
    assert_eq!(ctrl.phase, SwipeCastArcPhase::Armed);

    // Arc samples start at anchor and end at current pointer.
    let samples = ctrl.sample_arc(cfg, SWIPE_ARC_SAMPLE_COUNT);
    assert_eq!(samples.len(), SWIPE_ARC_SAMPLE_COUNT);
    assert_eq!((samples[0].x_px, samples[0].y_px), (585, 2_100));
    assert_eq!(
        (
            samples[samples.len() - 1].x_px,
            samples[samples.len() - 1].y_px
        ),
        (585, 2_000)
    );

    // Pulling down into cancel_enter_px switches to CancelZone, releasing does NOT cast.
    ctrl.drag(585, 2_020, cfg);
    assert_eq!(ctrl.phase, SwipeCastArcPhase::CancelZone);
    assert_eq!(ctrl.release(cfg), None);
    assert_eq!(ctrl.phase, SwipeCastArcPhase::Cancelled);
    assert_eq!(ctrl.commit_count, 0);

    // New swipe commits exactly once; repeated release returns None.
    ctrl.begin(77, 585, 2_100);
    ctrl.drag(600, 1_850, cfg);
    assert_eq!(ctrl.release(cfg), Some(77));
    assert_eq!(ctrl.release(cfg), None);
    assert_eq!(ctrl.commit_count, 1);
    assert!(ctrl.cast_dispatched);
}

#[test]
fn safe_area_camera_stack_drawer_and_thumb_auto_pass_stay_inside_insets() {
    let viewports = [phone_portrait(), phone_landscape(), tablet_landscape()];
    for vp in viewports {
        let mut cam = SafeAreaBattlefieldCamera::default();
        let bounds = cam.apply_pinch_and_pan(vp, 50_000, 99_999, -99_999);
        assert!(cam.zoom_bps >= bounds.min_zoom_bps && cam.zoom_bps <= bounds.max_zoom_bps);
        assert!(cam.pan_x_px.abs() <= bounds.max_pan_x_px);
        assert!(cam.pan_y_px.abs() <= bounds.max_pan_y_px);

        let mut drawer = CompactStackDrawerState::new();
        for i in 0..7_u64 {
            drawer.push(StackDrawerEntry {
                object_id: i,
                label: format!("Spell {i}"),
                is_trigger: i % 2 == 1,
            });
        }
        let lifo = drawer.lifo_view();
        assert_eq!(lifo[0].object_id, 6);
        drawer.cycle_detent(); // Peek
        assert_eq!(drawer.detent, StackDrawerDetent::Peek);
        drawer.cycle_detent(); // Expanded
        assert_eq!(drawer.detent, StackDrawerDetent::Expanded);

        for hand in [Handedness::RightHanded, Handedness::LeftHanded] {
            let dl = compute_compact_stack_drawer_layout(vp, hand, &drawer);
            assert!(dl.drawer_rect.is_within(dl.safe_rect));
            assert_eq!(dl.visible_slot_rects.len(), 5);
            assert_eq!(dl.overflow_count, 2);
            for slot in &dl.visible_slot_rects {
                assert!(slot.is_within(dl.drawer_rect));
            }

            let ap = compute_thumb_auto_pass_geometry(vp, hand);
            assert!(ap.button_rect.is_within(ap.safe_rect));
            assert!(ap.button_rect.width_px >= MIN_THUMB_TARGET_PX);
            assert!(ap.button_rect.height_px >= MIN_THUMB_TARGET_PX);
            let cx = ap.button_rect.x_px + i32::try_from(ap.button_rect.width_px / 2).unwrap();
            let cy = ap.button_rect.y_px + i32::try_from(ap.button_rect.height_px / 2).unwrap();
            assert!(ap.hit_test(cx, cy));
            let expected_zone = match hand {
                Handedness::RightHanded => ThumbReachZone::BottomRight,
                Handedness::LeftHanded => ThumbReachZone::BottomLeft,
            };
            assert_eq!(ap.reach_zone, expected_zone);
        }
    }

    assert_eq!(
        compute_thumb_auto_pass_geometry(tablet_landscape(), Handedness::RightHanded).breakpoint,
        LayoutBreakpoint::Tablet
    );
}

#[test]
fn combined_mobile_gesture_snapshot_digest_is_deterministic() {
    let vp = phone_portrait();
    let snap = ArenaMobileGesturesSnapshot {
        inspect: MobileInspectFsm::new(),
        swipe_cast: SwipeCastArcController::new(),
        camera: SafeAreaBattlefieldCamera::default(),
        stack_drawer: CompactStackDrawerState::new(),
        auto_pass_geom: compute_thumb_auto_pass_geometry(vp, Handedness::RightHanded),
    };
    let d1 = arena_mobile_gestures_digest(&snap);
    let d2 = arena_mobile_gestures_digest(&snap);
    assert_eq!(d1, d2);
    assert_eq!(d1.len(), 16);
}
