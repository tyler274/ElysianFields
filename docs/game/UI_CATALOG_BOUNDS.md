# UI Catalog Entry & Swatch Contrast Bounds

Module: `ef_ui_catalog::catalog_entry_and_contrast_bounds`

## Invariants

1. **Catalog entry-cap clamping (`1..=MAX_CATALOG_ENTRIES`)**:
   - `clamp_catalog_entry_cap_pure` idempotently clamps entry caps into `1..=4_096` (`DEFAULT_CATALOG_ENTRY_CAP = 512`).
   - `validate_catalog_entry_count_pure` rejects empty catalogs and counts above the clamped cap.
2. **Swatch channel clamping (`0..=255`)**:
   - Reuses `theme::SrgbColor` directly.
   - `clamp_swatch_channel_pure` and `clamp_swatch_color_pure` clamp unsigned inputs safely into 8-bit sRGB channels.
3. **Pure-integer luminance and WCAG AA contrast bounds**:
   - `integer_luminance_x10000_pure` computes BT.709-weighted luminance in `0..=10_000` with zero floats.
   - `integer_contrast_ratio_x100_pure` returns symmetric contrast in `100..=2_100` (`1.00:1..=21.00:1`).
   - `validate_wcag_aa_contrast_pure` enforces `450` (`4.50:1`) for normal text and `300` (`3.00:1`) for large text.

## Verification

- Integration tests cover cap limits, swatch clamping, black/white `21.00:1` exact ratio, and low-contrast AA rejection.
- `UI_CATALOG_BOUNDS_KANI_HARNESS_COUNT = 2` unconditional zero-escape `#[cfg(kani)]` harnesses verify cap/swatch bounds and luminance/contrast invariants.
- The crate and module enforce `#![forbid(unsafe_code)]`, pure integer math, zero unordered maps, zero clocks or randomness, and `wasm32-unknown-unknown` compatibility.
