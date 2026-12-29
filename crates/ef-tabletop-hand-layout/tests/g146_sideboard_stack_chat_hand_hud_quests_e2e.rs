//! G146.55 E2E tests for `ef-tabletop-hand-layout`.
//!
//! Covers hand-fan viewport clamping under extreme integer bounds, Bezier
//! safety, and deterministic hitbox bounds.

#![forbid(unsafe_code)]

use ef_tabletop_hand_layout::{
    ArenaFanCardInput, FanArcConfig, FanViewportPreset, HandFanViewport, MAX_POLISH_FAN_CARDS,
    PlayableHaloKind, VIEWPORT_MAX_BPS, VIEWPORT_MIN_BPS, compute_arena_fan_layout,
    compute_hand_fan_bounds, eval_quad_bezier_clamped,
};

#[test]
fn hand_fan_layout_and_hitboxes_stay_strictly_clamped_and_deterministic() {
    let cards: Vec<ArenaFanCardInput> = (0..40u64)
        .map(|i| ArenaFanCardInput {
            card_id: i,
            halo: PlayableHaloKind::Castable,
        })
        .collect();
    let extreme_cfg = FanArcConfig {
        left_x_bps: i32::MIN,
        right_x_bps: i32::MAX,
        base_y_bps: i32::MAX,
        apex_y_bps: i32::MIN,
        ..FanViewportPreset::Desktop.arc_config()
    };

    let layout_a = compute_arena_fan_layout(&cards, extreme_cfg, Some(100), true, false);
    let layout_b = compute_arena_fan_layout(&cards, extreme_cfg, Some(100), true, false);
    assert_eq!(layout_a, layout_b);
    assert_eq!(layout_a.slots.len(), MAX_POLISH_FAN_CARDS);
    for slot in &layout_a.slots {
        assert!((VIEWPORT_MIN_BPS..=VIEWPORT_MAX_BPS).contains(&slot.position.x_bps));
        assert!((VIEWPORT_MIN_BPS..=VIEWPORT_MAX_BPS).contains(&slot.position.y_bps));
    }

    assert!(
        (VIEWPORT_MIN_BPS..=VIEWPORT_MAX_BPS).contains(&eval_quad_bezier_clamped(
            i32::MIN,
            i32::MAX,
            i32::MIN,
            u32::MAX,
        ))
    );

    let vp = HandFanViewport::desktop_1318x768();
    assert!(compute_hand_fan_bounds(0, None, vp).is_err());
    let bounds = compute_hand_fan_bounds(7, Some(3), vp).expect("valid fan bounds");
    assert_eq!(bounds.len(), 7);
    assert!(bounds.iter().all(|s| s.is_clipped_to_viewport(vp)));
}
