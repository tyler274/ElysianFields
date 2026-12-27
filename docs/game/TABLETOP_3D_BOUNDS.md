# Tabletop 3D Playmat and Zoom Bounds

Pure-integer, zero-float, `wasm32`-clean bounds module added to
`crates/ef-tabletop-3d/src/playmat_and_zoom_bounds.rs`.

## Scope and Constants

- Metric card dimensions matching `constants.rs`: `CARD_WIDTH_MM = 63`, `CARD_HEIGHT_MM = 88`.
- Playmat width: `MIN_PLAYMAT_WIDTH_MM = 300`, `DEFAULT_PLAYMAT_WIDTH_MM = 610`, `MAX_PLAYMAT_WIDTH_MM = 2_400`.
- Playmat depth: `MIN_PLAYMAT_DEPTH_MM = 200`, `DEFAULT_PLAYMAT_DEPTH_MM = 355`, `MAX_PLAYMAT_DEPTH_MM = 1_600`.
- Permanent-slot capacity: `MIN_PERMANENT_SLOT_CAPACITY = 1`, `DEFAULT_PERMANENT_SLOT_CAPACITY = 32`, `MAX_PERMANENT_SLOT_CAPACITY = 512`.
- Camera zoom distance: `MIN_ZOOM_MM = 150`, `DEFAULT_ZOOM_MM = 900`, `MAX_ZOOM_MM = 4_500`.
- Zero floating-point math, zero unordered maps, zero wall-clock APIs, zero PRNG, `#![forbid(unsafe_code)]`.

## Guarantees

1. **Playmat & Zoom Bounds** (`clamp_playmat_bounds_pure`, `validate_playmat_bounds`, `TabletopCameraZoomMm::zoom_by_delta_mm`):
   - Clamps width/depth to canonical millimeter envelopes and computes exact `u64` surface area and non-overlapping upright card column/row capacity.
   - Applies signed millimeter zoom deltas in widening `i64` arithmetic and clamps back into `[150, 4_500]` mm.
2. **Permanent-Slot Index Safety** (`clamp_permanent_slot_index_pure`, `validate_permanent_slot_index`):
   - Enforces `index < capacity` strictly for all validated and clamped slot indices.

## Kani Harnesses

Two unconditional, zero-escape `#[cfg(kani)]` proof harnesses:

- `proof_playmat_dimensions_and_zoom_bounds`
- `proof_permanent_slot_index_strictly_below_capacity`
