# Raytraced Audio Spatial Binaural & Room Bounds

## Overview

Module `crates/bevy-raytraced-audio/src/spatial_binaural_room_bounds.rs`
provides pure-integer, zero-float, `wasm32`-clean verification bounds for
headphone binaural rendering and room acoustics:

1. **Headphone ITD / ILD Bounds**: `itd_us <= 700` us and `ild_bps <= 10_000`.
2. **Reflection Bounce & Absorption Caps**: `bounce_count <= 16`,
   `absorption_bps <= 10_000`, `reflection_bps <= 10_000`.
3. **Strict Acoustic Energy Conservation**: Enforces
   `reflected_bps + absorbed_bps <= 10_000` and exact `u128`-checked partition
   `reflected_units + absorbed_units + transmitted_units == incident_units`.
4. **Kani Proof Harnesses**:
   - `kani_itd_ild_bounce_and_absorption_bounds_exact` (zero assumption escapes).
   - `kani_acoustic_energy_split_strictly_conserves_incident` (zero assumption escapes).
