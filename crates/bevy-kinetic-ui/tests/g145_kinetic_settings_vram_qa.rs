//! G145.8 QA suite for `bevy-kinetic-ui`:
//! - Reduced-motion instant-snap gating (including direct field toggle mid-transition)
//! - Non-finite / negative `dt_secs` and spring/stagger duration clamping
//! - Theme swatch contrast, preset validation, and pure-ASCII display guarantees

#![forbid(unsafe_code)]

use bevy_kinetic_ui::{
    CameraChoreographer, KineticThemeStyle, MAX_DAMPING_RATIO_BPS, MAX_SEQUENCE_MS, MAX_STAGGER_MS,
    MenuTabId, MotionMode, SpringParams, SpringScalar, checked_stagger_offset_ms_pure,
    clamp_damping_ratio_bps_pure, clamp_stagger_delay_ms_pure, clamped_stagger_offset_ms_pure,
    evaluate_halftone_drift, evaluate_wipe_progress,
};

fn srgb_to_linear(v: f32) -> f32 {
    if v <= 0.040_45 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn wcag_srgb_luma(rgba: [f32; 4]) -> f32 {
    0.2126 * srgb_to_linear(rgba[0])
        + 0.7152 * srgb_to_linear(rgba[1])
        + 0.0722 * srgb_to_linear(rgba[2])
}

fn wcag_contrast_ratio(fg: [f32; 4], bg: [f32; 4]) -> f32 {
    let l1 = wcag_srgb_luma(fg);
    let l2 = wcag_srgb_luma(bg);
    let (bright, dark) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (bright + 0.05) / (dark + 0.05)
}

#[test]
fn reduced_motion_snaps_instantly_and_clears_flash_mid_transition() {
    let preset = KineticThemeStyle::PunkCutout.preset();
    let mut choreo = CameraChoreographer::new(preset, MotionMode::Standard);
    let _ = choreo.request_transition(MenuTabId::Equipment);
    assert!(!choreo.is_idle());
    assert!(choreo.flash_frames_remaining > 0);

    // Direct field mutation mid-transition must still snap cleanly on next tick.
    choreo.motion_mode = MotionMode::ReducedMotion;
    choreo.tick(1.0 / 60.0);
    assert!(choreo.is_idle());
    assert_eq!(choreo.flash_frames_remaining, 0);
    assert!(!choreo.is_flash_inverted());
    assert_eq!(choreo.wipe_progress, 1.0);
    let landed = choreo.pose_table.landing_shot(MenuTabId::Equipment);
    assert!((choreo.current_shot().pitch_deg - landed.pitch_deg).abs() < 1.0e-4);

    // Non-finite and negative frame deltas must not corrupt camera or spring state.
    let before = choreo.current_shot();
    choreo.motion_mode = MotionMode::Standard;
    for bad_dt in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.5] {
        choreo.tick(bad_dt);
        assert_eq!(choreo.current_shot(), before);
    }

    let mut spring = SpringScalar::new(0.0, SpringParams::critically_damped(f32::NAN));
    spring.set_target(1.0, MotionMode::Standard);
    for bad_dt in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0] {
        let v = spring.step(bad_dt, MotionMode::Standard);
        assert!(v.is_finite());
    }
    assert_eq!(spring.step(0.0, MotionMode::ReducedMotion), 1.0);

    // Shader CPU reference clamps non-finite values safely.
    assert_eq!(
        evaluate_halftone_drift(f32::NAN, 1.0, MotionMode::Standard),
        0.0
    );
    assert_eq!(evaluate_wipe_progress(f32::NAN, MotionMode::Standard), 0.0);
    assert_eq!(evaluate_wipe_progress(1.0, MotionMode::ReducedMotion), 1.0);
    assert_eq!(evaluate_wipe_progress(0.0, MotionMode::ReducedMotion), 0.0);
}

#[test]
fn stagger_bounds_and_theme_swatches_preserve_contrast_and_ascii() {
    assert_eq!(
        clamp_damping_ratio_bps_pure(u16::MAX),
        MAX_DAMPING_RATIO_BPS
    );
    assert_eq!(clamp_stagger_delay_ms_pure(u32::MAX), MAX_STAGGER_MS);
    assert_eq!(
        clamped_stagger_offset_ms_pure(u32::MAX, MAX_STAGGER_MS),
        MAX_SEQUENCE_MS
    );
    assert!(checked_stagger_offset_ms_pure(u32::MAX, 1).is_err());

    for style in KineticThemeStyle::ALL {
        let name = style.display_name();
        assert!(!name.is_empty());
        assert!(name.is_ascii());
        let preset = style.preset();
        assert!(preset.validate().is_ok());

        for rgba in [
            preset.palette.backdrop,
            preset.palette.panel_base,
            preset.palette.backing,
            preset.palette.accent,
            preset.palette.edge_highlight,
            preset.palette.ink,
            preset.palette.watermark,
        ] {
            for ch in rgba {
                assert!(ch.is_finite() && (0.0..=1.0).contains(&ch), "{name}: {ch}");
            }
        }

        let ink_contrast = wcag_contrast_ratio(preset.palette.ink, preset.palette.panel_base);
        assert!(
            ink_contrast >= 7.0,
            "{name} ink contrast below WCAG AAA 7.0: {ink_contrast:.2}"
        );
    }
}
