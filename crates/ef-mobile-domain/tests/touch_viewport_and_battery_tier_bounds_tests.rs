use ef_mobile_domain::{
    BALANCED_FPS_CAP, CRITICAL_FPS_CAP, FULL_BATTERY_FPS_CAP, InnerViewportPx, MAX_BATTERY_PCT,
    MAX_THUMB_TARGET_PX, MIN_THUMB_TARGET_PX, MobileBoundsError, MobileThermalTier, SAVER_FPS_CAP,
    SafeAreaInsetsPx, clamp_battery_pct_pure, clamp_thumb_target_px_pure,
    compute_inner_viewport_checked, compute_inner_viewport_pure, effective_mobile_fps_cap_pure,
    validate_battery_pct, validate_thumb_target_px,
};

#[test]
fn safe_area_viewport_clamping_and_thumb_target_floor() {
    let insets = SafeAreaInsetsPx {
        top: 59,
        right: 0,
        bottom: 34,
        left: 0,
    };
    let inner = compute_inner_viewport_checked(390, 844, insets).expect("valid viewport");
    assert_eq!(
        inner,
        InnerViewportPx {
            width: 390,
            height: 751,
            inset_horizontal_used: 0,
            inset_vertical_used: 93,
        }
    );

    // Oversized insets saturate to zero usable dimension without underflow.
    let huge = SafeAreaInsetsPx {
        top: u32::MAX,
        right: u32::MAX,
        bottom: u32::MAX,
        left: u32::MAX,
    };
    let clamped = compute_inner_viewport_pure(320, 480, huge);
    assert_eq!(clamped.width, 0);
    assert_eq!(clamped.height, 0);
    assert_eq!(clamped.inset_horizontal_used, 320);
    assert_eq!(clamped.inset_vertical_used, 480);

    assert_eq!(
        compute_inner_viewport_checked(0, 800, SafeAreaInsetsPx::default()),
        Err(MobileBoundsError::ZeroViewportDimension {
            width: 0,
            height: 800
        })
    );

    assert_eq!(clamp_thumb_target_px_pure(10), MIN_THUMB_TARGET_PX);
    assert_eq!(clamp_thumb_target_px_pure(999), MAX_THUMB_TARGET_PX);
    assert_eq!(
        validate_thumb_target_px(20),
        Err(MobileBoundsError::ThumbTargetTooSmall {
            requested_px: 20,
            min_px: MIN_THUMB_TARGET_PX,
        })
    );
    assert_eq!(validate_thumb_target_px(48), Ok(48));
}

#[test]
fn thermal_and_battery_fps_cap_monotonic_downgrade() {
    assert_eq!(clamp_battery_pct_pure(250), MAX_BATTERY_PCT);
    assert_eq!(
        validate_battery_pct(101),
        Err(MobileBoundsError::InvalidBatteryPercent { battery_pct: 101 })
    );
    assert_eq!(validate_battery_pct(85), Ok(85));

    assert_eq!(
        effective_mobile_fps_cap_pure(MobileThermalTier::Nominal, 80),
        FULL_BATTERY_FPS_CAP
    );
    assert_eq!(
        effective_mobile_fps_cap_pure(MobileThermalTier::Fair, 80),
        BALANCED_FPS_CAP
    );
    assert_eq!(
        effective_mobile_fps_cap_pure(MobileThermalTier::Nominal, 20),
        SAVER_FPS_CAP
    );
    assert_eq!(
        effective_mobile_fps_cap_pure(MobileThermalTier::Serious, 5),
        CRITICAL_FPS_CAP
    );
    assert_eq!(
        effective_mobile_fps_cap_pure(MobileThermalTier::Critical, 100),
        CRITICAL_FPS_CAP
    );
}
