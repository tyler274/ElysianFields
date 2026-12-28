# G140.100: 120 Hz XPBD Cloth/Hair Sim, IPC & Skindentation QA

Scope: headless pure-Rust QA coverage for `crates/ef-cloth-hair-sim` verifying
120 Hz XPBD sub-step stability, capsule SDF contact recovery, IPC barrier bounds,
garter-strap seam skindentation/edge-bulge clamping, and hosiery optical invariants.

## Covered Invariants

1. **XPBD Sub-step Stability, Validation & Deterministic Digest** (`xpbd_substep_stability_invalid_inputs_and_deterministic_digest`)
   - Verifies `FIXED_DT == 1.0 / 120.0`.
   - Sweeps `substeps` across `[1, 2, 4, 8]` for `HairSolver` (all four `HairSupportZone`
     variants: `Head`, `Temple`, `Chest`, `Back`) and `ClothSolver`, checking pinned-root/vertex
     invariance, finite bounded segment lengths, unit Cosserat quaternions, JSON round-trip
     fidelity, and byte-identical deterministic JSON serialization across repeated runs.
   - Verifies fail-closed rejection of `substeps == 0`, non-finite gravity, invalid
     `BodyCapsule` radii/endpoints, malformed `HairStrand` and `GarmentPanel` fields,
     and `SimulationArenaBudget` caps on `panels` and `constraints`.

2. **Capsule SDF & Area Stretch Recovery** (`capsule_sdf_degenerate_non_finite_and_area_stretch_guards`)
   - Covers medial-axis zero-distance fallback projection, zero-length degenerate sphere
     capsules, NaN coordinate recovery, negative margin clamping, and multi-capsule
     sequential projection inside `ClothSolver`.
   - Verifies `compute_triangle_area_stretch` returns finite positive ratios on NaN,
     zero/negative rest area, extreme magnitude coordinates, and collinear triangles.

3. **IPC Barrier Boundary Transitions & Extreme Distances** (`ipc_barrier_extremes_boundary_transitions_and_serde`)
   - Checks `HOSIERY_IPC_KANI_HARNESS_COUNT == 2`, exact `clamp_ipc_dhat_um` saturation,
     `validate_ipc_barrier_params` inclusive endpoints, and ASCII `Display` errors.
   - Verifies `evaluate_ipc_clearance` and `compute_ipc_barrier_energy_bps` across
     `i64::MIN`, exact `thickness_offset_um` (`ContactBlocked`, `10_000` bps),
     `offset + 1` (`WithinBarrierActive`), `offset + d_hat - 1`, `offset + d_hat`
     (`SafeClear`, `0` bps), `i64::MAX`, non-increasing barrier sweep monotonicity,
     internal clamping of out-of-range `d_hat_um`, and snake_case JSON round-trip.

4. **Garter Seam Coupling & Hosiery Optical Bounds** (`garter_seam_coupling_and_hosiery_optical_invariants`)
   - Verifies `clamp_garter_strain_bps` / `clamp_garter_stretch_bps` saturation, monotonic
     `skindentation_um` and `edge_bulge_um` in tension and skin compliance, independent
     stretch clamping, and `GarterSeamEval` JSON round-trip.
   - Verifies `clamp_denier` and out-of-range `ndotv_bps` clamping, `validate_hosiery_shader`,
     and bounded finite outputs across all 7 `HosieryPreset::ALL` variants under NaN/infinite/negative
     optical inputs with deterministic byte-identical JSON snapshots.

## Fixed Defect

- `BodyCapsule::project_point` in `src/hair.rs` previously computed `t` and `closest`
  before checking `!is_finite3(point)`. When `point` contained `NaN`, `dot3` produced
  `NaN`, `NaN.clamp(0.0, 1.0)` stayed `NaN`, and the function returned `[0.0, 0.0, 0.0]`
  (finite but inside the capsule). Fixed by checking `!is_finite3(point)` before `t`/`closest`
  and projecting along `fallback_normal(ab)` by `radius + margin` (finite and strictly
  outside the capsule surface for vertical, horizontal, and degenerate capsules).

## Verification Files

- `crates/ef-cloth-hair-sim/tests/g140_cloth_hair_sim_qa_tests.rs`
- `docs/game/G140_CLOTH_HAIR_SIM_QA.md`
