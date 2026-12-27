# Stage3D Core Bounds

Pure-integer monotonic stage cue timestamp ordering, concurrent stem gain
basis-point clamping (`0..=10_000`), and active-stem polyphony cap clamping
(`<= MAX_ACTIVE_STEMS`) for `ef-stage3d-core`.

## Invariants

- **Monotonic cue ordering**: `validate_cue_window_pure`,
  `validate_cue_pair_monotonic_pure`, and `validate_cue_timeline_slice` enforce
  `start_ms <= end_ms` and `next.start_ms >= prev.start_ms`.
- **Stem gain clamping**: `clamp_stem_gain_bps_pure` clamps gain into
  `[MIN_STEM_GAIN_BPS (0), MAX_STEM_GAIN_BPS (10_000)]` (default `8_000`).
- **Active-stem polyphony cap**: `clamp_active_stem_cap_pure` clamps caps into
  `[MIN_ACTIVE_STEM_CAP (1), MAX_ACTIVE_STEMS (16)]`, and `StemPolyphonyState`
  fails closed on overflow (`StemPolyphonyExceeded`) and underflow
  (`StemReleaseUnderflow`).

## Kani Verification

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`STAGE3D_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_stage_cue_window_and_timeline_monotonic`
- `kani_stem_gain_clamp_and_polyphony_cap_bounds`
