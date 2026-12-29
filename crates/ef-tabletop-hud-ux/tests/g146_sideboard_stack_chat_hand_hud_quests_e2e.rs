//! G146.55 E2E tests for `ef-tabletop-hud-ux`.
//!
//! Covers overflow-free viewport/safe-area/scale clamping and panel containment
//! validation under extreme `u32::MAX` inputs.

#![forbid(unsafe_code)]

use ef_tabletop_hud_ux::{
    HudLayoutBoundsError, MAX_HUD_SCALE_BPS, MAX_HUD_VIEWPORT_DIM, MIN_HUD_SCALE_BPS,
    MIN_HUD_VIEWPORT_DIM, PixelRect, SafeAreaInsets, ViewportSize, clamp_hud_scale_bps_pure,
    clamp_hud_viewport_pure, clamp_panel_in_viewport_pure, compute_safe_area_rect_pure,
    scale_dimension_bps_pure, validate_panel_in_viewport_pure,
};

#[test]
fn hud_layout_clamping_and_containment_are_overflow_free() {
    assert_eq!(
        clamp_hud_viewport_pure(ViewportSize::new(0, 0)),
        ViewportSize::new(MIN_HUD_VIEWPORT_DIM, MIN_HUD_VIEWPORT_DIM)
    );
    assert_eq!(
        clamp_hud_viewport_pure(ViewportSize::new(u32::MAX, u32::MAX)),
        ViewportSize::new(MAX_HUD_VIEWPORT_DIM, MAX_HUD_VIEWPORT_DIM)
    );
    assert_eq!(clamp_hud_scale_bps_pure(0), MIN_HUD_SCALE_BPS);
    assert_eq!(clamp_hud_scale_bps_pure(u32::MAX), MAX_HUD_SCALE_BPS);
    assert_eq!(scale_dimension_bps_pure(u32::MAX, u32::MAX), u32::MAX);

    let vp = ViewportSize::new(1440, 900);
    let safe = compute_safe_area_rect_pure(
        vp,
        SafeAreaInsets {
            left: u32::MAX,
            top: u32::MAX,
            right: u32::MAX,
            bottom: u32::MAX,
        },
    );
    assert_eq!((safe.width, safe.height), (0, 0));

    assert_eq!(
        validate_panel_in_viewport_pure(
            PixelRect {
                x: u32::MAX,
                y: 0,
                width: 10,
                height: 10,
            },
            vp
        ),
        Err(HudLayoutBoundsError::PanelCoordinateOverflow)
    );

    let clamped = clamp_panel_in_viewport_pure(
        PixelRect {
            x: 1400,
            y: 880,
            width: 400,
            height: 300,
        },
        vp,
    );
    assert!(clamped.x.saturating_add(clamped.width) <= vp.width);
    assert!(clamped.y.saturating_add(clamped.height) <= vp.height);
}
