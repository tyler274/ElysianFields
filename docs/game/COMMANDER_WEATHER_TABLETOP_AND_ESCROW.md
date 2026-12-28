# Commander Weather Tabletop Presets, Escrow Zones, and Token Batching

Pure-integer, `wasm32`-clean tabletop layout and rendering-budget module in
`crates/ef-arena-board-presets/src/commander_weather_and_escrow.rs`.

## Overview

1. **Weather-Synced Tabletop Presets (`WeatherPresetKind`, `WeatherTabletopPreset`)**
   - Six canonical presets: `ClearDaylight`, `OvercastDrizzle`, `MonsoonStorm`,
     `LightningSquall`, `DenseSeaFog`, and `TwilightEmbers`.
   - Basis-point (`0..=10_000`) rain puddle intensity, fog depth, wetness specular,
     ambient occlusion, and lightning flash intensity plus 8-bit RGB lightning tint.
   - `apply_reduced_motion()` zeros lightning flash intensity for accessibility while
     preserving rain puddles, fog depth, and material wetness.

2. **4-Seat Commander Escrow & Extraction Geometry (`CommanderEscrowRects`)**
   - Uses fixed `Commander2x2` quadrant outer bounds with viewer-seat rotation (`0..4`).
   - Partitions every seat into 5 strictly non-overlapping zones:
     `command_zone`, `partner_slot`, `background_slot`, `ante_escrow_tray`, and
     `raid_satchel_indicator`.
   - Reserves disjoint global regions for `shared_escrow_corridor` and
     `weather_hud_rail`.
   - `SeatEscrowStatus` enforces the invariant `learned_designs_risked == 0` so
     permanently learned gem/intaglio designs are never displayed as riskable.

3. **GPU-Instancing Token-Swarm Batching Cap Solver (`solve_token_swarm_batches`)**
   - Deterministically orders token stacks by `(descending count, owner_seat, group_id)`.
   - Bounds draw calls to `min(requested_cap, HARD_MAX_TOKEN_DRAW_CALLS = 64)` and
     per-batch GPU instances to `HARD_MAX_INSTANCES_PER_BATCH = 1_024`.
   - Compacts overflow tail stacks into a single aggregate overflow batch so logical
     token counts are conserved identically.

4. **Deterministic Bundle Digest (`CommanderWeatherEscrowBundle`)**
   - Reuses `ef_core::digest::fnv1a_64` via `crate::digest::json_digest_u64`.
   - Emits both `digest_fnv1a: u64` and 16-character lowercase hex `digest_hex`.

## Formal Verification (`#[cfg(kani)]`)

Two unconditional harnesses (zero assumption-escape primitives):

- `verify_token_batch_draw_count_bounded`: proves `draws <= HARD_MAX_TOKEN_DRAW_CALLS`,
  `draws <= effective_cap`, `draws <= input_stacks`, and exact empty/non-empty bounds.
- `verify_four_seat_escrow_zones_disjoint_in_viewport`: proves for all viewer rotations
  that every global region, seat outer bound, and leaf zone rectangle stays valid,
  inside `[0, 10_000]`, and pairwise non-overlapping.
