# `ef-gpu-pathtrace-tabletop` ReSTIR and Bounce Bounds

Pure-integer, crate-root `#![forbid(unsafe_code)]`, `wasm32`-clean bounds module at
`crates/ef-gpu-pathtrace-tabletop/src/restir_reservoir_and_bounce_bounds.rs`.

## Reused Crate Definitions

- `crate::error::MAX_PATHTRACE_DIMENSION` (`2048`) as `MAX_TILE_DIM`
- `crate::gpu_ctx::ARENA_ALIGNMENT_BYTES` (`16`) as `TILE_BUFFER_ALIGN_BYTES`

## Guarantees

1. **ReSTIR Temporal M-Cap Clamping**: `clamp_restir_m_cap` clamps caps into `[1, 64]`
   (default `20`), `clamp_restir_m` keeps sample counts in `1..=eff_cap`, and
   `RestirTemporalState::accumulate_temporal` saturates safely without wrapping.
2. **Ray-Bounce Depth Clamping**: `clamp_ray_bounces` clamps bounce depth into
   `[1, 16]` (default `4`).
3. **VRAM Tile-Buffer Byte Overflow Guard**: `checked_tile_buffer_bytes` rejects zero
   dimensions, oversized dimensions (`> MAX_TILE_DIM`), out-of-range
   `bytes_per_pixel` (`4..=128`), zero layers, checked `u64` multiplication or alignment
   overflow, and allocations exceeding the capped budget (`<= 256 MiB`).

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`PATHTRACE_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_restir_m_cap_and_ray_bounce_bounds`
- `kani_vram_tile_buffer_bytes_overflow_safe`
