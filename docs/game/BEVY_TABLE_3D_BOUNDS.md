# Bevy Table 3D Bounds

Pure-integer slot-grid index bounds (`row < rows`, `col < cols`), camera orbit
pitch clamping (`-850..=850` decidegrees) and yaw wrapping (`0..3_600`
decidegrees), and card elevation clamping (`0..=2_000` mm) for
`ef-bevy-table-3d`.

## Invariants

- **Slot-grid bounds**: `validate_slot_grid_coord_pure` enforces
  `1 <= rows <= 64`, `1 <= cols <= 64`, `row < rows`, `col < cols`, and returns
  exact row-major flat index `< rows * cols`; `clamp_slot_grid_coord_pure`
  returns `None` on empty grids and clamps inside bounded dimensions.
- **Orbit pitch & yaw**: `clamp_orbit_pitch_ddeg_pure` clamps to `-850..=850`
  decidegrees; `wrap_orbit_yaw_ddeg_pure` wraps with Euclidean remainder into
  `0..3_600` decidegrees including `i32::MIN`.
- **Card elevation**: `clamp_card_elevation_mm_pure` clamps elevation into
  `0..=2_000` mm.

## Kani Verification

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`TABLE_3D_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_slot_grid_coord_and_flat_index_bounds`
- `kani_orbit_pitch_yaw_and_elevation_bounds`
