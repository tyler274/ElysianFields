# Hosiery Denier Curve, Garter-Strap Seam Clamps, and IPC Stability Bounds

Pure-integer, zero-Bevy default module in
`crates/ef-cloth-hair-sim/src/hosiery_and_ipc_stability_bounds.rs`.

## Guarantees

1. **IPC Barrier Thickness & Clearance (`IpcBarrierParams`, `evaluate_ipc_clearance`, `compute_ipc_barrier_energy_bps`)**:
   - Strict validation: `d_hat_um` in `50..=5_000 um`, `thickness_offset_um <= 2_000 um`.
   - Non-interpenetration classification (`SafeClear`, `WithinBarrierActive`, `ContactBlocked`).
   - Quadratic barrier potential proxy (`0..=10_000` bps), monotonically non-increasing in distance.
2. **Garter-Strap Seam Clamps (`evaluate_garter_seam`)**:
   - Overflow-safe integer clamps: strain `<= 10_000` bps, stretch `<= 20_000` bps,
     skindentation depth `<= 4_500 um`, edge bulge `<= 2_500 um`.
3. **`10..=120` Denier Opacity Curve (`evaluate_denier_base_opacity_bps`, `evaluate_denier_opacity_with_grazing_bps`)**:
   - Monotonically non-decreasing from `10D` (`1_800` bps sheer) to `120D` (`9_800` bps matte opaque),
     with bounded viewing-angle grazing boost clamped strictly within `0..=10_000` bps.
4. **Kani Harnesses (zero assumption-escape primitives)**:
   - `prove_denier_opacity_monotonic_and_bounded`
   - `prove_ipc_barrier_and_garter_seam_bounds`
