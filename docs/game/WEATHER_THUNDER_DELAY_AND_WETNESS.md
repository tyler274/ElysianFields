# Weather Thunder Delay and Wetness ODE Bounds

## Overview

`crates/bevy-weather-core/src/thunder_delay_and_wetness_bounds.rs` adds a zero-Bevy, pure-integer, `wasm32`-clean guard module complementing the existing weather state machine and floating-point wetness ODE:

1. **Acoustic Thunder Crack Delay**: `speed_of_sound_from_temp_c`, `compute_thunder_delay_ms`, and `compute_thunder_delay_ms_clamped` compute `distance_m * 1000 / speed_of_sound_m_s` in `u128`/`u64` integer arithmetic with temperature-clamped speed bounds (`300..=380` m/s) and a `50 km` horizon ceiling (zero divide-by-zero, zero floats).
2. **Dynamic Wetness ODE Bounds**: `WetnessZoneSnapshot`, `WetnessStepConfig`, `conservative_runoff_bps`, `dry_step_monotone_bps`, and `step_wetness_ode_bounded` enforce `0..=10_000` bps saturation, strict gravity-runoff mass conservation along `skin_upper_chest -> clavicle_pool -> cleavage_channel -> garment_fabric`, overflow accounting, and monotonic differential skin vs fabric drying.

## Formal Verification

Two unconditional zero-escape `#[cfg(kani)]` harnesses live in `thunder_delay_and_wetness_bounds.rs`:

- `prove_thunder_delay_bounded_no_div_zero`: proves `speed_of_sound_from_temp_c` stays in `300..=380` m/s and `compute_thunder_delay_ms_clamped` never panics or exceeds the physical upper bound.
- `prove_wetness_runoff_conserves_and_drying_monotone`: proves `conservative_runoff_bps` strictly conserves mass within `0..=10_000` bps and `dry_step_monotone_bps` is strictly non-increasing and conserving.
