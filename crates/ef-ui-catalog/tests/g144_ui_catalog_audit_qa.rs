#![forbid(unsafe_code)]

use ef_ui_catalog::{
    AnimationMode, ComposerSurface, FrameDecision, MAX_CATALOG_ENTRIES, MotionPolicy, RedrawReason,
    ReducedMotion, SoftKeyboardInsets, SrgbColor, TextDirection, TextScale, TextScaleError,
    ThemeMode, VirtualizedListView, clamp_catalog_entry_cap_pure, clamp_swatch_color_pure,
    compute_visible_range, integer_contrast_ratio_x100_pure, integer_luminance_x10000_pure,
    validate_catalog_entry_count_pure, validate_wcag_aa_contrast_pure, verify_theme_wcag_aa,
};

#[test]
fn reduced_motion_policy_snaps_to_0ms_and_blocks_decorative_ticks() {
    let reduced = MotionPolicy::for_preference(ReducedMotion::Reduce);
    assert_eq!(reduced.overlay_transition_ms, 0);
    assert_eq!(reduced.drawer_transition_ms, 0);
    assert_eq!(reduced.scroll_easing_ms, 0);
    assert_eq!(reduced.focus_ring_ms, 0);
    assert_eq!(reduced.streaming_indicator, AnimationMode::Static);
    assert!(!reduced.allows_non_essential_motion());
    assert!((MotionPolicy::progress(0, 0) - 1.0).abs() < f32::EPSILON);
    assert!((MotionPolicy::progress(u32::MAX, 0) - 1.0).abs() < f32::EPSILON);
    assert!((MotionPolicy::progress(u32::MAX, 100) - 1.0).abs() < f32::EPSILON);

    let mut gate = ef_ui_catalog::IdleRedrawGate::default();
    gate.request_decorative_tick(reduced);
    assert_eq!(gate.consume_frame(), FrameDecision::SkipIdle);
    assert_eq!(gate.frames_rendered(), 0);
    assert_eq!(gate.idle_ticks_skipped(), 1);

    gate.request_redraw(RedrawReason::UserInput);
    assert!(matches!(gate.consume_frame(), FrameDecision::Render { .. }));
    assert_eq!(gate.frames_rendered(), 1);
}

#[test]
fn non_finite_inputs_in_virtualized_composer_and_theme_fail_safe() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -50.0] {
        let range = compute_visible_range(100, bad, bad, bad, 2);
        assert!(range.top_spacer_px.is_finite());
        assert!(range.bottom_spacer_px.is_finite());
        assert!(range.total_content_height_px.is_finite());
        assert!(range.end_row <= 100);
        assert!(range.start_row <= range.end_row);

        let mut list = VirtualizedListView::new(50, bad, bad, 1);
        list.scroll_by(bad);
        let vr = list.visible_range();
        assert!(vr.top_spacer_px.is_finite());
        assert!(vr.bottom_spacer_px.is_finite());

        let mut composer = ComposerSurface::new(TextDirection::Ltr);
        composer.set_soft_keyboard_insets(SoftKeyboardInsets {
            bottom_inset_px: bad,
        });
        let h = composer.visible_height_above_keyboard(bad);
        assert!(h.is_finite());
        assert!(h >= 120.0);
    }

    assert_eq!(TextScale::new(f32::NAN), Err(TextScaleError::NonFinite));
    assert_eq!(
        TextScale::new(f32::INFINITY),
        Err(TextScaleError::NonFinite)
    );
    assert_eq!(
        TextScale::new(f32::NEG_INFINITY),
        Err(TextScaleError::NonFinite)
    );
}

#[test]
fn catalog_caps_swatches_and_wcag_aa_contrast_bounds_hold() {
    assert_eq!(clamp_catalog_entry_cap_pure(0), 1);
    assert_eq!(
        clamp_catalog_entry_cap_pure(usize::MAX),
        MAX_CATALOG_ENTRIES
    );
    assert!(validate_catalog_entry_count_pure(0, 10).is_err());
    assert!(validate_catalog_entry_count_pure(11, 10).is_err());
    assert_eq!(validate_catalog_entry_count_pure(10, 10), Ok(10));

    let swatch = clamp_swatch_color_pure(300, 500, u16::MAX);
    assert_eq!(swatch, SrgbColor::rgb(255, 255, 255));

    let black = SrgbColor::rgb(0, 0, 0);
    let white = SrgbColor::rgb(255, 255, 255);
    assert_eq!(integer_luminance_x10000_pure(black), 0);
    assert_eq!(integer_luminance_x10000_pure(white), 10_000);
    assert_eq!(integer_contrast_ratio_x100_pure(black, white), 2_100);
    assert_eq!(integer_contrast_ratio_x100_pure(white, black), 2_100);
    assert!(validate_wcag_aa_contrast_pure(black, white, false).is_ok());
    assert!(validate_wcag_aa_contrast_pure(white, white, true).is_err());

    assert!(verify_theme_wcag_aa(ThemeMode::Light).is_ok());
    assert!(verify_theme_wcag_aa(ThemeMode::Dark).is_ok());
}
