//! Integration tests for viewport safe-area clamping, HUD scale basis-point
//! bounds, and fail-closed panel-inside-viewport containment checks.

use ef_tabletop_hud_ux::{
    DEFAULT_HUD_SCALE_BPS, HUD_LAYOUT_BOUNDS_KANI_HARNESS_COUNT, HudLayoutBoundsError,
    MAX_HUD_SCALE_BPS, MAX_HUD_VIEWPORT_DIM, MIN_HUD_SCALE_BPS, MIN_HUD_VIEWPORT_DIM, PixelRect,
    SafeAreaInsets, VIEWPORT_1280X720, ViewportSize, clamp_hud_scale_bps_pure,
    clamp_hud_viewport_pure, clamp_panel_in_viewport_pure, compute_safe_area_rect_pure,
    scale_dimension_bps_pure, validate_hud_scale_bps_pure, validate_panel_in_viewport_pure,
};

#[test]
fn safe_area_and_hud_scale_bounds_hold() {
    assert_eq!(HUD_LAYOUT_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(
        clamp_hud_viewport_pure(ViewportSize::new(100, 99_999)),
        ViewportSize::new(MIN_HUD_VIEWPORT_DIM, MAX_HUD_VIEWPORT_DIM)
    );

    let safe = compute_safe_area_rect_pure(
        VIEWPORT_1280X720,
        SafeAreaInsets {
            left: 16,
            top: 24,
            right: 16,
            bottom: 32,
        },
    );
    assert_eq!(
        safe,
        PixelRect {
            x: 16,
            y: 24,
            width: 1_248,
            height: 664,
        }
    );

    let collapsed = compute_safe_area_rect_pure(
        VIEWPORT_1280X720,
        SafeAreaInsets {
            left: u32::MAX,
            top: u32::MAX,
            right: u32::MAX,
            bottom: u32::MAX,
        },
    );
    assert_eq!(collapsed.width, 0);
    assert_eq!(collapsed.height, 0);
    assert_eq!(collapsed.x, VIEWPORT_1280X720.width);
    assert_eq!(collapsed.y, VIEWPORT_1280X720.height);

    assert_eq!(clamp_hud_scale_bps_pure(0), MIN_HUD_SCALE_BPS);
    assert_eq!(
        clamp_hud_scale_bps_pure(DEFAULT_HUD_SCALE_BPS),
        DEFAULT_HUD_SCALE_BPS
    );
    assert_eq!(clamp_hud_scale_bps_pure(u32::MAX), MAX_HUD_SCALE_BPS);
    assert_eq!(
        validate_hud_scale_bps_pure(4_999),
        Err(HudLayoutBoundsError::HudScaleOutOfBounds { scale_bps: 4_999 })
    );
    assert_eq!(scale_dimension_bps_pure(100, 15_000), 150);
}

#[test]
fn panel_containment_rejects_overflow_and_out_of_bounds() {
    let valid = PixelRect {
        x: 100,
        y: 80,
        width: 300,
        height: 200,
    };
    assert_eq!(
        validate_panel_in_viewport_pure(valid, VIEWPORT_1280X720),
        Ok(valid)
    );
    assert_eq!(
        validate_panel_in_viewport_pure(
            PixelRect {
                x: 0,
                y: 0,
                width: 0,
                height: 10,
            },
            VIEWPORT_1280X720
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
            VIEWPORT_1280X720
        ),
        Err(HudLayoutBoundsError::PanelCoordinateOverflow)
    );
    assert_eq!(
        validate_panel_in_viewport_pure(
            PixelRect {
                x: 1_200,
                y: 0,
                width: 100,
                height: 100,
            },
            VIEWPORT_1280X720
        ),
        Err(HudLayoutBoundsError::PanelOutsideViewport {
            right: 1_300,
            bottom: 100,
            vp_w: 1_280,
            vp_h: 720,
        })
    );

    let clamped = clamp_panel_in_viewport_pure(
        PixelRect {
            x: 1_200,
            y: 700,
            width: 300,
            height: 100,
        },
        VIEWPORT_1280X720,
    );
    assert_eq!(
        clamped,
        PixelRect {
            x: 1_200,
            y: 700,
            width: 80,
            height: 20,
        }
    );
}
