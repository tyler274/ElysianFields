//! Targeted regression tests for `ef_tabletop_hand_layout` audit hardening.

#![forbid(unsafe_code)]

use ef_tabletop_hand_layout::{
    HandCardInput, HandFanConfig, PlayZoneBounds, SnapTarget, TimingWindow, TurnContext,
    ViewportPoint, compute_bezier_control, compute_hand_fan,
};

#[test]
fn extreme_drag_coordinates_never_overflow_bezier_or_snap_target() {
    let min_pt = ViewportPoint {
        x_bps: i32::MIN,
        y_bps: i32::MIN,
    };
    let max_pt = ViewportPoint {
        x_bps: i32::MAX,
        y_bps: i32::MAX,
    };
    let ctrl = compute_bezier_control(min_pt, max_pt);
    assert!((0..=10_000).contains(&ctrl.x_bps));
    assert!((0..=10_000).contains(&ctrl.y_bps));

    let zone = PlayZoneBounds {
        snap_targets: vec![SnapTarget {
            target_id: "opp-1".to_owned(),
            label: "Opponent".to_owned(),
            anchor_bps: ViewportPoint {
                x_bps: -10,
                y_bps: -10,
            },
            radius_bps: 100,
        }],
        ..PlayZoneBounds::default()
    };
    assert!(zone.find_snap_target(max_pt).is_none());
}

#[test]
fn hand_fan_handles_empty_large_hand_and_huge_hover_clearance() {
    let ctx = TurnContext {
        timing_window: TimingWindow::SorceryMainEmptyStack,
        land_drops_remaining: 1,
        available_life: 40,
        mana_sources: Vec::new(),
    };
    let cfg = HandFanConfig {
        hover_clearance_bps: i32::MAX / 2,
        ..HandFanConfig::default()
    };

    let empty = compute_hand_fan(&[], None, &ctx, None, &cfg);
    assert!(empty.cards.is_empty());
    assert!(empty.digest.is_ascii());

    let hand: Vec<HandCardInput> = (0..30_usize)
        .map(|i| HandCardInput::land(format!("c-{i}"), format!("Plains {i}")))
        .collect();
    let fan = compute_hand_fan(&hand, None, &ctx, Some("c-12"), &cfg);
    assert_eq!(fan.cards.len(), 25);
    assert!(fan.cards[12].hovered);
    assert_eq!(fan.cards[12].angle_cdeg, 0);
    for card in &fan.cards {
        assert!((0..=10_000).contains(&card.x_bps));
    }
}

#[test]
fn hand_fan_tilt_symmetry_holds_for_odd_and_even_hands() {
    let ctx = TurnContext {
        timing_window: TimingWindow::SorceryMainEmptyStack,
        land_drops_remaining: 1,
        available_life: 40,
        mana_sources: Vec::new(),
    };
    let cfg = HandFanConfig::default();

    for count in [3_usize, 6, 7] {
        let hand: Vec<HandCardInput> = (0..count)
            .map(|i| HandCardInput::land(format!("c-{i}"), format!("Island {i}")))
            .collect();
        let fan = compute_hand_fan(&hand, None, &ctx, None, &cfg);
        for i in 0..count {
            let mirror = count - 1 - i;
            assert_eq!(fan.cards[i].angle_cdeg, -fan.cards[mirror].angle_cdeg);
            assert_eq!(fan.cards[i].y_bps, fan.cards[mirror].y_bps);
        }
    }
}
