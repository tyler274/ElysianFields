# Design Workbench Pack Balance & Curve Bounds

Pure-integer mana-curve histogram conservation
(`sum(buckets) == total_nonlands`), color-balance basis-point clamping
(`0..=10_000`), and deterministic duplicate card-ID rejection for
`ef-design-workbench`.

## Invariants

- **Mana-curve conservation**: `sum_curve_buckets_pure`,
  `validate_curve_conservation_pure`, and `validate_mana_curve_stats` use
  checked `u32` addition and fail closed on overflow (`CounterOverflow`) or
  count drift (`CurveSumMismatch`).
- **Color-balance basis points**: `clamp_balance_bps_pure`,
  `color_share_bps_pure`, and `clamp_color_pie_shares_bps` clamp shares strictly
  into `0..=BPS_MAX (10_000)` and reject zero denominators (`ZeroColorTotal`).
- **Duplicate card-ID rejection**: `validate_unique_pack_card_ids` rejects
  empty/whitespace IDs (`EmptyCardId`) and duplicates (`DuplicateCardId`) via
  a deterministic `BTreeSet`.

## Kani Verification

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`WORKBENCH_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_curve_histogram_conservation_exact`
- `kani_color_balance_bps_clamped_and_safe`
