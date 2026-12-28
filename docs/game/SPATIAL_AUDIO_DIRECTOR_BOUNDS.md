# `ef-spatial-audio-director` Emitter and Thunder-Delay Bounds

Pure-integer, crate-root `#![forbid(unsafe_code)]`, `wasm32`-clean bounds module at
`crates/ef-spatial-audio-director/src/emitter_and_thunder_delay_bounds.rs`.

## Guarantees

1. **Active Emitter Cap Clamping**: `clamp_max_active_emitters` clamps caps into
   `[1, 256]` (default `64`). `ActiveEmitterPoolState` enforces `0 <= active <= cap`
   fail-closed on acquire and release.
2. **Attenuation Gain Basis-Point Clamping**: `clamp_attenuation_gain_bps` clamps gains
   into `[0, 10_000]` bps, `validate_attenuation_gain_bps` rejects values above
   `10_000`, and `scale_gain_by_attenuation_bps` uses `u64` math with zero overflow.
3. **Exact Integer Thunder-Delay Calculation**: `thunder_delay_ms_clamped` and
   `thunder_delay_ms_checked` compute `distance_m * 1_000 / 343` ms via `u128`, capped
   at `MAX_LIGHTNING_DISTANCE_M` (`50_000` m -> `145_772` ms) and monotonic in distance.

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`SPATIAL_AUDIO_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_emitter_cap_and_attenuation_gain_bps_bounds`
- `kani_thunder_delay_ms_monotonic_and_overflow_safe`
