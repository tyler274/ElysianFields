//! Pure-integer catalog entry-cap clamping, swatch channel clamping (`0..=255`),
//! and float-free integer luminance / WCAG AA contrast ratio bounds for
//! `ef-ui-catalog`.
//!
//! All helpers avoid floating-point math, unordered collections, clocks,
//! randomness, and heap allocations so they remain deterministic and
//! `wasm32`-clean.

#![forbid(unsafe_code)]

use crate::theme::SrgbColor;

/// Hard maximum UI catalog entries accepted in a bounded catalog snapshot.
pub const MAX_CATALOG_ENTRIES: usize = 4_096;

/// Default UI catalog entry cap.
pub const DEFAULT_CATALOG_ENTRY_CAP: usize = 512;

/// Maximum 8-bit sRGB swatch channel value.
pub const MAX_SWATCH_CHANNEL: u8 = 255;

/// Integer scale for relative luminance (`0..=10_000`).
pub const LUMINANCE_SCALE: u32 = 10_000;

/// Integer scale for contrast ratio (`100` = `1.00:1`, `2_100` = `21.00:1`).
pub const CONTRAST_SCALE: u32 = 100;

/// WCAG AA normal-text contrast floor scaled by `100` (`4.50:1`).
pub const WCAG_AA_NORMAL_CONTRAST_X100: u32 = 450;

/// WCAG AA large-text contrast floor scaled by `100` (`3.00:1`).
pub const WCAG_AA_LARGE_CONTRAST_X100: u32 = 300;

/// Maximum possible contrast ratio scaled by `100` (`21.00:1`, black vs white).
pub const MAX_CONTRAST_RATIO_X100: u32 = 2_100;

/// Exact count of unconditional zero-escape Kani harnesses in this module.
pub const UI_CATALOG_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Validation failures returned by UI catalog entry and contrast bound checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogUiBoundsError {
    /// Catalog contained zero entries.
    EmptyCatalog,
    /// Catalog entry count exceeded the clamped cap.
    CatalogEntryCapExceeded { entries: usize, cap: usize },
    /// Contrast ratio fell below the required WCAG AA threshold.
    ContrastBelowWcagAa {
        ratio_x100: u32,
        min_required_x100: u32,
    },
}

/// Idempotently clamps a catalog entry cap into `1..=MAX_CATALOG_ENTRIES`.
#[must_use]
pub const fn clamp_catalog_entry_cap_pure(requested: usize) -> usize {
    if requested == 0 {
        1
    } else if requested > MAX_CATALOG_ENTRIES {
        MAX_CATALOG_ENTRIES
    } else {
        requested
    }
}

/// Validates that `entries` is within `1..=clamp_catalog_entry_cap_pure(requested_cap)`.
pub const fn validate_catalog_entry_count_pure(
    entries: usize,
    requested_cap: usize,
) -> Result<usize, CatalogUiBoundsError> {
    if entries == 0 {
        return Err(CatalogUiBoundsError::EmptyCatalog);
    }
    let cap = clamp_catalog_entry_cap_pure(requested_cap);
    if entries > cap {
        return Err(CatalogUiBoundsError::CatalogEntryCapExceeded { entries, cap });
    }
    Ok(entries)
}

/// Clamps an unsigned swatch channel request into `0..=MAX_SWATCH_CHANNEL` (`0..=255`).
#[must_use]
pub const fn clamp_swatch_channel_pure(requested: u16) -> u8 {
    if requested > (MAX_SWATCH_CHANNEL as u16) {
        MAX_SWATCH_CHANNEL
    } else {
        requested as u8
    }
}

/// Clamps RGB swatch channels into a valid 8-bit [`SrgbColor`].
#[must_use]
pub const fn clamp_swatch_color_pure(r: u16, g: u16, b: u16) -> SrgbColor {
    SrgbColor::rgb(
        clamp_swatch_channel_pure(r),
        clamp_swatch_channel_pure(g),
        clamp_swatch_channel_pure(b),
    )
}

/// Computes pure-integer BT.709-weighted relative luminance scaled to
/// `0..=LUMINANCE_SCALE` (`0..=10_000`) with zero floating-point math.
#[must_use]
pub const fn integer_luminance_x10000_pure(color: SrgbColor) -> u32 {
    let weighted =
        2_126_u32 * (color.r as u32) + 7_152_u32 * (color.g as u32) + 722_u32 * (color.b as u32);
    weighted / 255
}

/// Computes pure-integer symmetric contrast ratio scaled by `100`
/// (`100..=2_100`, representing `1.00:1..=21.00:1`).
#[must_use]
pub const fn integer_contrast_ratio_x100_pure(a: SrgbColor, b: SrgbColor) -> u32 {
    let la = integer_luminance_x10000_pure(a);
    let lb = integer_luminance_x10000_pure(b);
    let (lighter, darker) = if la >= lb { (la, lb) } else { (lb, la) };
    let num = (lighter + 500) * CONTRAST_SCALE;
    let den = darker + 500;
    num / den
}

/// Checks whether `(fg, bg)` satisfies the integer WCAG AA contrast floor
/// (`450` for normal text, `300` for large text).
pub const fn validate_wcag_aa_contrast_pure(
    fg: SrgbColor,
    bg: SrgbColor,
    large_text: bool,
) -> Result<u32, CatalogUiBoundsError> {
    let ratio_x100 = integer_contrast_ratio_x100_pure(fg, bg);
    let min_required_x100 = if large_text {
        WCAG_AA_LARGE_CONTRAST_X100
    } else {
        WCAG_AA_NORMAL_CONTRAST_X100
    };
    if ratio_x100 < min_required_x100 {
        return Err(CatalogUiBoundsError::ContrastBelowWcagAa {
            ratio_x100,
            min_required_x100,
        });
    }
    Ok(ratio_x100)
}

#[cfg(kani)]
mod kani_proofs {
    use super::{
        CONTRAST_SCALE, LUMINANCE_SCALE, MAX_CATALOG_ENTRIES, MAX_CONTRAST_RATIO_X100, SrgbColor,
        WCAG_AA_LARGE_CONTRAST_X100, WCAG_AA_NORMAL_CONTRAST_X100, clamp_catalog_entry_cap_pure,
        clamp_swatch_color_pure, integer_contrast_ratio_x100_pure, integer_luminance_x10000_pure,
        validate_catalog_entry_count_pure, validate_wcag_aa_contrast_pure,
    };

    #[kani::proof]
    fn kani_catalog_entry_cap_and_swatch_channel_bounds() {
        let requested_cap: usize = kani::any();
        let entries: usize = kani::any();
        let r: u16 = kani::any();
        let g: u16 = kani::any();
        let b: u16 = kani::any();

        let eff_cap = clamp_catalog_entry_cap_pure(requested_cap);
        assert!(eff_cap >= 1 && eff_cap <= MAX_CATALOG_ENTRIES);
        assert_eq!(clamp_catalog_entry_cap_pure(eff_cap), eff_cap);

        assert_eq!(
            validate_catalog_entry_count_pure(entries, requested_cap).is_ok(),
            entries >= 1 && entries <= eff_cap
        );

        let swatch = clamp_swatch_color_pure(r, g, b);
        assert_eq!(swatch.r, if r > 255 { 255 } else { r as u8 });
        assert_eq!(swatch.g, if g > 255 { 255 } else { g as u8 });
        assert_eq!(swatch.b, if b > 255 { 255 } else { b as u8 });
    }

    #[kani::proof]
    fn kani_integer_luminance_and_contrast_ratio_bounds() {
        let a = SrgbColor::rgb(kani::any(), kani::any(), kani::any());
        let b = SrgbColor::rgb(kani::any(), kani::any(), kani::any());
        let large_text: bool = kani::any();

        let la = integer_luminance_x10000_pure(a);
        assert!(la <= LUMINANCE_SCALE);

        let ratio_ab = integer_contrast_ratio_x100_pure(a, b);
        let ratio_ba = integer_contrast_ratio_x100_pure(b, a);
        assert!(ratio_ab >= CONTRAST_SCALE && ratio_ab <= MAX_CONTRAST_RATIO_X100);
        assert_eq!(ratio_ab, ratio_ba);
        assert_eq!(integer_contrast_ratio_x100_pure(a, a), CONTRAST_SCALE);

        let floor = if large_text {
            WCAG_AA_LARGE_CONTRAST_X100
        } else {
            WCAG_AA_NORMAL_CONTRAST_X100
        };
        assert_eq!(
            validate_wcag_aa_contrast_pure(a, b, large_text).is_ok(),
            ratio_ab >= floor
        );
    }
}
