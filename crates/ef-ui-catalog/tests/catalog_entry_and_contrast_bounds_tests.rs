//! Integration tests for UI catalog entry-cap clamping, swatch channel
//! clamping, and pure-integer WCAG AA luminance/contrast bounds.

use ef_ui_catalog::{
    CONTRAST_SCALE, CatalogUiBoundsError, DEFAULT_CATALOG_ENTRY_CAP, LUMINANCE_SCALE,
    MAX_CATALOG_ENTRIES, MAX_CONTRAST_RATIO_X100, MAX_SWATCH_CHANNEL, SrgbColor,
    UI_CATALOG_BOUNDS_KANI_HARNESS_COUNT, WCAG_AA_LARGE_CONTRAST_X100,
    WCAG_AA_NORMAL_CONTRAST_X100, clamp_catalog_entry_cap_pure, clamp_swatch_channel_pure,
    clamp_swatch_color_pure, integer_contrast_ratio_x100_pure, integer_luminance_x10000_pure,
    validate_catalog_entry_count_pure, validate_wcag_aa_contrast_pure,
};

#[test]
fn catalog_entry_cap_and_swatch_clamping_hold() {
    assert_eq!(UI_CATALOG_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_catalog_entry_cap_pure(0), 1);
    assert_eq!(
        clamp_catalog_entry_cap_pure(DEFAULT_CATALOG_ENTRY_CAP),
        DEFAULT_CATALOG_ENTRY_CAP
    );
    assert_eq!(
        clamp_catalog_entry_cap_pure(usize::MAX),
        MAX_CATALOG_ENTRIES
    );

    assert_eq!(
        validate_catalog_entry_count_pure(0, DEFAULT_CATALOG_ENTRY_CAP),
        Err(CatalogUiBoundsError::EmptyCatalog)
    );
    assert_eq!(validate_catalog_entry_count_pure(10, 10), Ok(10));
    assert_eq!(
        validate_catalog_entry_count_pure(11, 10),
        Err(CatalogUiBoundsError::CatalogEntryCapExceeded {
            entries: 11,
            cap: 10,
        })
    );

    assert_eq!(clamp_swatch_channel_pure(0), 0);
    assert_eq!(clamp_swatch_channel_pure(128), 128);
    assert_eq!(clamp_swatch_channel_pure(u16::MAX), MAX_SWATCH_CHANNEL);
    assert_eq!(
        clamp_swatch_color_pure(300, 10, 999),
        SrgbColor::rgb(255, 10, 255)
    );
}

#[test]
fn integer_luminance_and_wcag_aa_contrast_bounds_hold() {
    let black = SrgbColor::rgb(0, 0, 0);
    let white = SrgbColor::rgb(255, 255, 255);
    let mid_gray = SrgbColor::rgb(160, 160, 160);

    assert_eq!(integer_luminance_x10000_pure(black), 0);
    assert_eq!(integer_luminance_x10000_pure(white), LUMINANCE_SCALE);
    assert_eq!(
        integer_contrast_ratio_x100_pure(black, white),
        MAX_CONTRAST_RATIO_X100
    );
    assert_eq!(
        integer_contrast_ratio_x100_pure(white, black),
        MAX_CONTRAST_RATIO_X100
    );
    assert_eq!(
        integer_contrast_ratio_x100_pure(mid_gray, mid_gray),
        CONTRAST_SCALE
    );

    assert_eq!(
        validate_wcag_aa_contrast_pure(black, white, false),
        Ok(MAX_CONTRAST_RATIO_X100)
    );
    let low = integer_contrast_ratio_x100_pure(mid_gray, white);
    assert!(low < WCAG_AA_LARGE_CONTRAST_X100);
    assert_eq!(
        validate_wcag_aa_contrast_pure(mid_gray, white, false),
        Err(CatalogUiBoundsError::ContrastBelowWcagAa {
            ratio_x100: low,
            min_required_x100: WCAG_AA_NORMAL_CONTRAST_X100,
        })
    );
    assert_eq!(
        validate_wcag_aa_contrast_pure(mid_gray, white, true),
        Err(CatalogUiBoundsError::ContrastBelowWcagAa {
            ratio_x100: low,
            min_required_x100: WCAG_AA_LARGE_CONTRAST_X100,
        })
    );
}
