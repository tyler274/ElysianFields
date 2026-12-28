#![forbid(unsafe_code)]

//! G146 cross-crate E2E verification tests for `ef-ui-catalog`:
//! catalog entry clamping, swatch channel clamping, and integer WCAG contrast.

use ef_ui_catalog::{
    MAX_CATALOG_ENTRIES, MAX_SWATCH_CHANNEL, clamp_catalog_entry_cap_pure, clamp_swatch_color_pure,
    integer_contrast_ratio_x100_pure, validate_wcag_aa_contrast_pure,
};

#[test]
fn ui_catalog_swatch_and_contrast_bounds_hold() {
    assert_eq!(clamp_catalog_entry_cap_pure(0), 1);
    assert_eq!(
        clamp_catalog_entry_cap_pure(usize::MAX),
        MAX_CATALOG_ENTRIES
    );

    let white = clamp_swatch_color_pure(999, 999, 999);
    let black = clamp_swatch_color_pure(0, 0, 0);
    assert_eq!(white.r, MAX_SWATCH_CHANNEL);
    assert_eq!(integer_contrast_ratio_x100_pure(white, black), 2_100);
    assert!(validate_wcag_aa_contrast_pure(white, black, false).is_ok());
    assert!(validate_wcag_aa_contrast_pure(white, white, false).is_err());
}
