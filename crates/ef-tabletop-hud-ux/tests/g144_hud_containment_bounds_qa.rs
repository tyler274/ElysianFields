#![forbid(unsafe_code)]

use ef_tabletop_hud_ux::{
    HudLayoutBoundsError, MAX_HUD_SCALE_BPS, MAX_HUD_VIEWPORT_DIM, MIN_HUD_SCALE_BPS,
    MIN_HUD_VIEWPORT_DIM, PixelRect, SafeAreaInsets, ViewportSize, clamp_hud_scale_bps_pure,
    clamp_hud_viewport_pure, clamp_panel_in_viewport_pure, compute_safe_area_rect_pure,
    scale_dimension_bps_pure, validate_hud_scale_bps_pure, validate_panel_in_viewport_pure,
};

#[test]
fn g144_hud_viewport_scale_and_safe_area_bounds_are_overflow_free() {
    let tiny = clamp_hud_viewport_pure(ViewportSize::new(0, 1));
    assert_eq!(tiny.width, MIN_HUD_VIEWPORT_DIM);
    assert_eq!(tiny.height, MIN_HUD_VIEWPORT_DIM);

    let huge = clamp_hud_viewport_pure(ViewportSize::new(u32::MAX, u32::MAX));
    assert_eq!(huge.width, MAX_HUD_VIEWPORT_DIM);
    assert_eq!(huge.height, MAX_HUD_VIEWPORT_DIM);

    let vp = ViewportSize::new(1280, 720);
    let safe = compute_safe_area_rect_pure(
        vp,
        SafeAreaInsets {
            left: u32::MAX,
            top: u32::MAX,
            right: u32::MAX,
            bottom: u32::MAX,
        },
    );
    assert!(safe.x <= vp.width && safe.y <= vp.height);
    assert_eq!(safe.width, 0);
    assert_eq!(safe.height, 0);

    assert_eq!(clamp_hud_scale_bps_pure(0), MIN_HUD_SCALE_BPS);
    assert_eq!(clamp_hud_scale_bps_pure(u32::MAX), MAX_HUD_SCALE_BPS);
    assert_eq!(
        validate_hud_scale_bps_pure(MIN_HUD_SCALE_BPS - 1),
        Err(HudLayoutBoundsError::HudScaleOutOfBounds {
            scale_bps: MIN_HUD_SCALE_BPS - 1
        })
    );
    assert_eq!(
        validate_hud_scale_bps_pure(MAX_HUD_SCALE_BPS + 1),
        Err(HudLayoutBoundsError::HudScaleOutOfBounds {
            scale_bps: MAX_HUD_SCALE_BPS + 1
        })
    );
    assert_eq!(scale_dimension_bps_pure(u32::MAX, u32::MAX), u32::MAX);
}

#[test]
fn g144_panel_containment_validation_and_clamping() {
    let vp = ViewportSize::new(1280, 720);
    assert_eq!(
        validate_panel_in_viewport_pure(
            PixelRect {
                x: 10,
                y: 10,
                width: 0,
                height: 20,
            },
            vp,
        ),
        Err(HudLayoutBoundsError::EmptyPanel)
    );
    assert_eq!(
        validate_panel_in_viewport_pure(
            PixelRect {
                x: u32::MAX,
                y: 0,
                width: 10,
                height: 10,
            },
            vp,
        ),
        Err(HudLayoutBoundsError::PanelCoordinateOverflow)
    );
    assert!(matches!(
        validate_panel_in_viewport_pure(
            PixelRect {
                x: 1200,
                y: 10,
                width: 200,
                height: 50,
            },
            vp,
        ),
        Err(HudLayoutBoundsError::PanelOutsideViewport { .. })
    ));

    let clamped = clamp_panel_in_viewport_pure(
        PixelRect {
            x: 1200,
            y: 700,
            width: 500,
            height: 500,
        },
        vp,
    );
    assert!(clamped.x.saturating_add(clamped.width) <= vp.width);
    assert!(clamped.y.saturating_add(clamped.height) <= vp.height);
}
