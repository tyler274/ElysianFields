# `ef-gpu-golden` PSNR Threshold and Rect Bounds

Pure-integer, `#![forbid(unsafe_code)]`, `wasm32`-clean bounds module at
`crates/ef-gpu-golden/src/golden_psnr_threshold_and_rect_bounds.rs`.

## Reused Crate Definitions

- `crate::ratchet::GOLDEN_MANIFEST_SCHEMA_VERSION` as `EXPECTED_GOLDEN_SCHEMA_VERSION`

## Guarantees

1. **Integer Centi-dB PSNR Thresholds**: `clamp_psnr_threshold_cdb` clamps thresholds
   into `[0, 10_000]` centi-dB (`0.00..=100.00 dB`, default `3_500`).
   `check_psnr_meets_threshold` fails closed below the floor, and
   `ratchet_psnr_floor_cdb` rejects any monotonic regression.
2. **Fail-Closed Image Dimensions**: `validate_golden_image_dims` rejects zero width or
   height and dimensions exceeding `MAX_GOLDEN_IMAGE_DIM` (`1_024`).
3. **Overflow-Safe Rect Containment**: `validate_rect_in_image` rejects zero rect
   dimensions, checked-add coordinate overflow (`x + width`, `y + height`), and rects
   extending outside image bounds.

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`GPU_GOLDEN_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_psnr_threshold_clamp_and_monotonic_ratchet`
- `kani_rect_containment_overflow_safe_and_nonzero`
