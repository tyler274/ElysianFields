#![forbid(unsafe_code)]

use ef_tabletop_hand_layout::{
    ArenaFanCardInput, FanArcConfig, FanViewportPreset, HandFanViewport, MAX_POLISH_FAN_CARDS,
    PlayableHaloKind, VIEWPORT_MAX_BPS, VIEWPORT_MIN_BPS, compute_arena_fan_layout,
    compute_hand_fan_bounds, eval_quad_bezier_clamped,
};

#[test]
fn g144_arena_fan_polish_caps_and_viewport_clamping() {
    let cards: Vec<ArenaFanCardInput> = (0..30u64)
        .map(|i| ArenaFanCardInput {
            card_id: i,
            halo: if i % 2 == 0 {
                PlayableHaloKind::Castable
            } else {
                PlayableHaloKind::LandDrop
            },
        })
        .collect();

    let cfg = FanArcConfig {
        left_x_bps: i32::MIN,
        right_x_bps: i32::MAX,
        base_y_bps: i32::MAX,
        apex_y_bps: i32::MIN,
        ..FanViewportPreset::Desktop.arc_config()
    };

    let layout = compute_arena_fan_layout(&cards, cfg, Some(999), false, false);
    assert_eq!(layout.slots.len(), MAX_POLISH_FAN_CARDS);
    for slot in &layout.slots {
        assert!((VIEWPORT_MIN_BPS..=VIEWPORT_MAX_BPS).contains(&slot.position.x_bps));
        assert!((VIEWPORT_MIN_BPS..=VIEWPORT_MAX_BPS).contains(&slot.position.y_bps));
    }

    assert!(
        (VIEWPORT_MIN_BPS..=VIEWPORT_MAX_BPS).contains(&eval_quad_bezier_clamped(
            i32::MIN,
            i32::MAX,
            i32::MIN,
            5_000,
        ))
    );
    assert!(
        (VIEWPORT_MIN_BPS..=VIEWPORT_MAX_BPS).contains(&eval_quad_bezier_clamped(
            0,
            10_000,
            10_000,
            u32::MAX,
        ))
    );

    // Hovering a valid index lifts cleanly while keeping all slots inside viewport bounds.
    let hovered = compute_arena_fan_layout(
        &cards[..7],
        FanViewportPreset::Mobile.arc_config(),
        Some(3),
        true,
        true,
    );
    assert_eq!(hovered.slots.len(), 7);
    assert_eq!(hovered.slots[3].tilt_cdeg, 0);
    for slot in &hovered.slots {
        assert!((VIEWPORT_MIN_BPS..=VIEWPORT_MAX_BPS).contains(&slot.position.x_bps));
        assert!((VIEWPORT_MIN_BPS..=VIEWPORT_MAX_BPS).contains(&slot.position.y_bps));
    }
}

#[test]
fn g144_hand_fan_hit_bounds_reject_zero_and_stay_in_viewport() {
    let vp = HandFanViewport::desktop_1318x768();
    assert!(compute_hand_fan_bounds(0, None, vp).is_err());

    let bounds = compute_hand_fan_bounds(10, Some(4), vp).expect("valid fan");
    assert_eq!(bounds.len(), 10);
    for slot in &bounds {
        assert!(slot.is_clipped_to_viewport(vp));
        assert!(slot.hitbox_width_px() >= 1);
    }
}
