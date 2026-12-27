# M1 Accessibility Bounds

Pure-integer font-scale basis-point clamping (`7_500..=25_000`), integer WCAG
luminance contrast-ratio threshold validation (AA/AAA, zero floats), and
touch-target minimum size clamping (`>= 44` dp) for `m1-accessibility`.

## Invariants

- **Font-scale bounds**: `clamp_font_scale_bps_pure` and
  `validate_font_scale_bps_pure` enforce `7_500..=25_000` bps (`75%..=250%`,
  default `100%`).
- **Touch-target floor**: `clamp_touch_target_dp_pure` clamps into `44..=256`
  dp and `validate_touch_target_dp_pure` fails closed below `44` dp.
- **Integer WCAG contrast**: `contrast_ratio_x100_pure` computes symmetric
  integer contrast ratios strictly inside `[100, 2_100]` (`1.00:1..=21.00:1`)
  from milli-luminance inputs (`0..=1_000`), and `validate_contrast_tier_pure`
  enforces `AaLarge` (`300`), `AaNormal` (`450`), `AaaLarge` (`450`), and
  `AaaNormal` (`700`).

## Kani Verification

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`A11Y_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_font_scale_and_touch_target_bounds`
- `kani_integer_contrast_ratio_symmetric_and_threshold_exact`
