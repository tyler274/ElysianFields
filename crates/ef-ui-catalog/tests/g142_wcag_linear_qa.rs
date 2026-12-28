//! G142.9 regression QA verifying exact sRGB-linearized WCAG 2.1 luminance
//! and contrast helpers alongside the unchanged integer approximation.

#![forbid(unsafe_code)]

use ef_ui_catalog::{
    SrgbColor, ThemeMode, integer_luminance_x10000_pure, verify_theme_wcag_aa,
    wcag_contrast_ratio_x100, wcag_relative_luminance_x10000,
};

#[test]
fn linearized_wcag_luminance_matches_mid_gray_and_endpoints() {
    assert_eq!(wcag_relative_luminance_x10000(SrgbColor::rgb(0, 0, 0)), 0);
    assert_eq!(
        wcag_relative_luminance_x10000(SrgbColor::rgb(255, 255, 255)),
        10_000
    );

    let mid_gray = SrgbColor::rgb(128, 128, 128);
    assert_eq!(wcag_relative_luminance_x10000(mid_gray), 2_159);
    // Existing Kani-verified integer helper stays untouched for backwards compatibility.
    assert_eq!(integer_luminance_x10000_pure(mid_gray), 5_019);

    assert_eq!(
        wcag_contrast_ratio_x100(SrgbColor::rgb(0, 0, 0), SrgbColor::rgb(255, 255, 255)),
        2_100
    );
    assert_eq!(wcag_contrast_ratio_x100(mid_gray, mid_gray), 100);
    assert_eq!(
        wcag_contrast_ratio_x100(mid_gray, SrgbColor::rgb(255, 255, 255)),
        wcag_contrast_ratio_x100(SrgbColor::rgb(255, 255, 255), mid_gray)
    );

    for mode in [ThemeMode::Light, ThemeMode::Dark] {
        let entries = verify_theme_wcag_aa(mode).expect("theme passes WCAG AA");
        assert_eq!(entries.len(), 13);
    }
}
