#![forbid(unsafe_code)]
//! G140 QA integration tests for `m1-accessibility`: WCAG contrast verification,
//! screen-reader label hygiene, font/touch-target bounds, and focus-order invariants.

use std::collections::BTreeSet;

use m1_accessibility::{
    A11Y_BOUNDS_KANI_HARNESS_COUNT, A11yBoundsError, ContrastRequirement, ContrastTier,
    DEFAULT_FONT_SCALE_BPS, FocusManager, FocusTarget, FocusTransitionOutcome, KeyboardCommand,
    LiveAnnouncementQueue, MAX_FONT_SCALE_BPS, MAX_LUMINANCE_MILLI, MAX_TOUCH_TARGET_DP,
    MIN_FONT_SCALE_BPS, MIN_TOUCH_TARGET_DP, MODAL_FOCUS_ORDER, ModalDismissReason, ModalState,
    NON_MODAL_FOCUS_ORDER, NavItemId, PalettePair, PalettePairId, PaletteTheme, ScreenState,
    SrgbColor, WCAG_AA_LARGE_CONTRAST_X100, WCAG_AA_NORMAL_CONTRAST_X100,
    WCAG_AAA_LARGE_CONTRAST_X100, WCAG_AAA_NORMAL_CONTRAST_X100, clamp_font_scale_bps_pure,
    clamp_touch_target_dp_pure, contrast_ratio, contrast_ratio_x100_pure, elysian_palette,
    ordered_focus_targets, relative_luminance, validate_contrast_tier_pure,
    validate_font_scale_bps_pure, validate_touch_target_dp_pure, verify_palette_wcag_aa,
};

#[test]
fn contrast_integer_and_srgb_wcag_aa_aaa_bounds_hold() {
    assert_eq!(A11Y_BOUNDS_KANI_HARNESS_COUNT, 2);

    // Integer contrast ratio symmetry, clamping above MAX_LUMINANCE_MILLI, and exact extremes.
    assert_eq!(contrast_ratio_x100_pure(0, 0), 100);
    assert_eq!(contrast_ratio_x100_pure(0, MAX_LUMINANCE_MILLI), 2_100);
    assert_eq!(contrast_ratio_x100_pure(MAX_LUMINANCE_MILLI, 0), 2_100);
    assert_eq!(contrast_ratio_x100_pure(u32::MAX, 0), 2_100);
    assert_eq!(contrast_ratio_x100_pure(u32::MAX, u32::MAX), 100);

    // Exact tier threshold pass/fail across all four WCAG tiers.
    assert_eq!(
        ContrastTier::AaLarge.threshold_x100(),
        WCAG_AA_LARGE_CONTRAST_X100
    );
    assert_eq!(
        ContrastTier::AaNormal.threshold_x100(),
        WCAG_AA_NORMAL_CONTRAST_X100
    );
    assert_eq!(
        ContrastTier::AaaLarge.threshold_x100(),
        WCAG_AAA_LARGE_CONTRAST_X100
    );
    assert_eq!(
        ContrastTier::AaaNormal.threshold_x100(),
        WCAG_AAA_NORMAL_CONTRAST_X100
    );

    assert!(validate_contrast_tier_pure(0, 1_000, ContrastTier::AaaNormal).is_ok());
    assert!(matches!(
        validate_contrast_tier_pure(500, 500, ContrastTier::AaLarge),
        Err(A11yBoundsError::ContrastBelowThreshold {
            ratio_x100: 100,
            required_x100: WCAG_AA_LARGE_CONTRAST_X100,
        })
    ));

    // Floating-point sRGB luminance and contrast ratio match WCAG 2.1 definitions.
    let black = SrgbColor::rgb(0, 0, 0);
    let white = SrgbColor::rgb(255, 255, 255);
    assert_eq!(relative_luminance(black), 0.0);
    assert!((relative_luminance(white) - 1.0).abs() < 1e-12);
    assert!((contrast_ratio(black, white) - 21.0).abs() < 1e-9);
    assert!((contrast_ratio(white, black) - 21.0).abs() < 1e-9);
    assert_eq!(format!("{white}"), "#FFFFFF");

    // Both built-in Elysian palettes pass WCAG 2.1 AA with zero violations.
    for theme in [PaletteTheme::Light, PaletteTheme::Dark] {
        let palette = elysian_palette(theme);
        let entries = verify_palette_wcag_aa(palette).expect("palette must pass WCAG AA");
        assert_eq!(entries.len(), palette.len());
        for entry in entries {
            assert!(entry.ratio >= entry.required);
        }
    }

    // Low-contrast pair is rejected with accurate violation payload.
    let bad = [PalettePair {
        id: PalettePairId::BodyTextOnSurface,
        foreground: SrgbColor::rgb(0x88, 0x88, 0x88),
        background: SrgbColor::rgb(0x99, 0x99, 0x99),
        requirement: ContrastRequirement::NormalText,
    }];
    let violations = verify_palette_wcag_aa(&bad).expect_err("low contrast must fail");
    assert_eq!(violations.len(), 1);
    assert!(violations[0].actual_ratio < violations[0].required_ratio);
    assert!(violations[0].to_string().is_ascii());
}

#[test]
fn font_scale_touch_target_bounds_and_screen_reader_labels_are_valid() {
    // Font scale clamping and strict validator edges.
    assert_eq!(clamp_font_scale_bps_pure(0), MIN_FONT_SCALE_BPS);
    assert_eq!(
        clamp_font_scale_bps_pure(DEFAULT_FONT_SCALE_BPS),
        DEFAULT_FONT_SCALE_BPS
    );
    assert_eq!(clamp_font_scale_bps_pure(u32::MAX), MAX_FONT_SCALE_BPS);
    assert_eq!(
        validate_font_scale_bps_pure(MIN_FONT_SCALE_BPS - 1),
        Err(A11yBoundsError::FontScaleOutOfRange {
            scale_bps: MIN_FONT_SCALE_BPS - 1
        })
    );
    assert_eq!(
        validate_font_scale_bps_pure(MAX_FONT_SCALE_BPS + 1),
        Err(A11yBoundsError::FontScaleOutOfRange {
            scale_bps: MAX_FONT_SCALE_BPS + 1
        })
    );
    assert_eq!(
        validate_font_scale_bps_pure(MIN_FONT_SCALE_BPS),
        Ok(MIN_FONT_SCALE_BPS)
    );
    assert_eq!(
        validate_font_scale_bps_pure(MAX_FONT_SCALE_BPS),
        Ok(MAX_FONT_SCALE_BPS)
    );

    // Touch target minimum 44 dp floor and 256 dp clamp ceiling.
    assert_eq!(clamp_touch_target_dp_pure(0), MIN_TOUCH_TARGET_DP);
    assert_eq!(clamp_touch_target_dp_pure(u16::MAX), MAX_TOUCH_TARGET_DP);
    assert_eq!(
        validate_touch_target_dp_pure(MIN_TOUCH_TARGET_DP - 1),
        Err(A11yBoundsError::TouchTargetBelowMinimum {
            size_dp: MIN_TOUCH_TARGET_DP - 1
        })
    );
    assert_eq!(
        validate_touch_target_dp_pure(MIN_TOUCH_TARGET_DP),
        Ok(MIN_TOUCH_TARGET_DP)
    );

    // Every focusable control across non-modal and modal surfaces carries a unique
    // stable key and a non-empty pure-ASCII screen-reader accessible name.
    let mut keys = BTreeSet::new();
    let mut names = BTreeSet::new();
    for target in NON_MODAL_FOCUS_ORDER.iter().chain(MODAL_FOCUS_ORDER.iter()) {
        let name = target.accessible_name();
        let id = target.semantic_id();
        let key = id.stable_key();
        assert!(!name.trim().is_empty(), "empty label for {target:?}");
        assert!(name.is_ascii(), "non-ASCII label: {name:?}");
        assert!(!key.trim().is_empty(), "empty stable key for {id:?}");
        assert!(key.is_ascii(), "non-ASCII key: {key:?}");
        assert!(keys.insert(key), "duplicate stable key: {key:?}");
        assert!(names.insert(name), "duplicate accessible name: {name:?}");
    }
    assert_eq!(
        keys.len(),
        NON_MODAL_FOCUS_ORDER.len() + MODAL_FOCUS_ORDER.len()
    );

    // NavItemId index round-trip and out-of-range rejection.
    for (expected_idx, item) in NavItemId::ALL.iter().enumerate() {
        assert_eq!(item.index(), expected_idx);
        assert_eq!(NavItemId::from_index(expected_idx), Some(*item));
        assert!(!item.label().is_empty());
        assert!(item.label().is_ascii());
    }
    assert_eq!(NavItemId::from_index(NavItemId::ALL.len()), None);
}

#[test]
fn focus_order_wraps_cleanly_traps_modal_and_restores_exact_prior_target() {
    let closed_order = ordered_focus_targets(&ModalState::Closed);
    assert_eq!(closed_order, &NON_MODAL_FOCUS_ORDER);
    let open_order = ordered_focus_targets(&ModalState::Open {
        title: "Confirm sign-off",
        description: "Verify clinical note before signing.",
        restore_focus: FocusTarget::OpenSignOffModalButton,
    });
    assert_eq!(open_order, &MODAL_FOCUS_ORDER);

    // Full forward wrap-around traverses every non-modal control exactly once.
    let mut screen = ScreenState::default();
    let mut live = LiveAnnouncementQueue::default();
    let mut focus = FocusManager::new(NON_MODAL_FOCUS_ORDER[0], PaletteTheme::Light);

    for expected in NON_MODAL_FOCUS_ORDER.iter().skip(1) {
        let outcome = focus.apply_keyboard_command(
            &mut screen,
            &mut live,
            PaletteTheme::Light,
            100,
            KeyboardCommand::TabForward,
        );
        assert!(matches!(outcome, FocusTransitionOutcome::Moved { to, .. } if to == *expected));
    }
    let wrapped = focus.apply_keyboard_command(
        &mut screen,
        &mut live,
        PaletteTheme::Light,
        110,
        KeyboardCommand::TabForward,
    );
    assert!(matches!(
        wrapped,
        FocusTransitionOutcome::Moved { to, .. } if to == NON_MODAL_FOCUS_ORDER[0]
    ));

    // Backward wrap from index 0 returns to the last control.
    let back_wrapped = focus.apply_keyboard_command(
        &mut screen,
        &mut live,
        PaletteTheme::Light,
        120,
        KeyboardCommand::TabBackward,
    );
    assert!(matches!(
        back_wrapped,
        FocusTransitionOutcome::Moved { to, .. } if to == *NON_MODAL_FOCUS_ORDER.last().expect("last")
    ));

    // Modal focus trap cycles strictly inside MODAL_FOCUS_ORDER and Escape restores exact focus.
    let restore_target = FocusTarget::OpenSignOffModalButton;
    screen.modal = ModalState::Open {
        title: "Confirm sign-off",
        description: "Verify clinical note before signing.",
        restore_focus: restore_target,
    };
    focus.set_focus(MODAL_FOCUS_ORDER[0], true, PaletteTheme::Dark);
    let step_modal = focus.apply_keyboard_command(
        &mut screen,
        &mut live,
        PaletteTheme::Dark,
        200,
        KeyboardCommand::TabForward,
    );
    assert!(matches!(
        step_modal,
        FocusTransitionOutcome::Moved { to, .. } if to == MODAL_FOCUS_ORDER[1]
    ));
    let wrap_modal = focus.apply_keyboard_command(
        &mut screen,
        &mut live,
        PaletteTheme::Dark,
        210,
        KeyboardCommand::TabForward,
    );
    assert!(matches!(
        wrap_modal,
        FocusTransitionOutcome::Moved { to, .. } if to == MODAL_FOCUS_ORDER[0]
    ));

    let dismissed = focus.apply_keyboard_command(
        &mut screen,
        &mut live,
        PaletteTheme::Dark,
        220,
        KeyboardCommand::Escape,
    );
    assert_eq!(
        dismissed,
        FocusTransitionOutcome::ModalDismissed {
            restored_focus: restore_target,
            reason: ModalDismissReason::Escaped,
        }
    );
    assert_eq!(focus.current(), restore_target);
    assert_eq!(screen.modal, ModalState::Closed);
}
