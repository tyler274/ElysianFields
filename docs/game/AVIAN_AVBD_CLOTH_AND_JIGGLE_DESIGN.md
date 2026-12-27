# Avian AVBD Cloth, OGC Contact, Strap Skindentation, and Soft-Tissue Jiggle Design

Design specification for the standalone, MIT/Apache-2.0 clean-room crate
`crates/avian-avbd-cloth/` targeting Bevy `0.20.1` and `avian3d 0.8.0`.

## 1. Goals and Clean-Room Scope

- Provide a self-contained, `#![forbid(unsafe_code)]`, `wasm32`-clean Rust crate
  that can be upstreamed independently under `MIT OR Apache-2.0`.
- Reuse only existing workspace dependencies (`bevy`, `avian3d`, `serde`,
  `thiserror`) with zero new external crates.
- Keep zero game-specific IP or character identifiers inside
  `crates/avian-avbd-cloth/`.
- Run deterministically on CPU while exporting explicit buffer layouts and
  graph-color dispatch passes (`AvbdGpuDispatchPlan`) for downstream GPU
  compute (`RenderApp` / WGSL) integration.

## 2. References

1. Anka He Chen, Ziheng Liu, Yin Yang, and Cem Yuksel. **Vertex Block Descent**.
   *ACM Transactions on Graphics (SIGGRAPH 2024)*, 43(4), 2024.
2. Chris Giles, Elie Diaz, and Cem Yuksel. **Augmented Vertex Block Descent**.
   *ACM Transactions on Graphics (SIGGRAPH 2025)*, 44(4), 2025.
3. Anka He Chen, Yin Yang, and Cem Yuksel. **Offset Geometric Contact**.
   *ACM Transactions on Graphics (SIGGRAPH 2025)*, 44(4), 2025.

## 3. Architecture Overview

```text
avian3d 0.8.0 PhysicsSystems::Last (FixedPostUpdate)
  |
  v
AvbdClothSystems::SyncColliders
  - Extracts TypedShape::{Capsule, Ball, HalfSpace, Triangle}
  - Populates ClothContactField::obstacles & ThighCapsuleColliderProxy::synced
  |
  v
AvbdClothSystems::StepAvbdCloth
  - AVBD vertex-centric colored block-coordinate descent (f64 3x3 SPD solves)
  - Dual multiplier warm-start, adaptive penalty ramp (up to 1e7+ stiffness)
  - OGC orthogonal barrier forces + iterated penetration-free projection
  |
  v
AvbdClothSystems::StepGarterStraps
  - Evaluates closed/open Catmull-Rom strap centerlines on limb capsule proxies
  |
  v
AvbdClothSystems::StepJiggleChains
  - 120 Hz unconditionally energy-decaying implicit Euler 2x2 spring updates
  - Volume-preserving tetrahedral cages, stretch/angle clamps, >100 ms resets
  |
  v
AvbdClothSystems::ExportSkindentation
  - Exports SkindentationContactBuffer (pressure, tangent, trough, bulge, stretch)
  - Rebuilds deterministic AvbdGpuDispatchPlan for RenderApp compute shaders
```

## 4. Module Breakdown

### 4.1 `src/avbd.rs` - Augmented Vertex Block Descent (SIGGRAPH 2025)

For each vertex block `i`, AVBD minimizes the implicit Euler augmented
Lagrangian variational energy:

```text
G_i(x_i) = (m_i / (2 h^2)) ||x_i - y_i||^2 + sum_c [ lambda_c C_c(x) + 0.5 k_c C_c(x)^2 ]
```

where `y_i = x_i^t + h v_i^t + h^2 a_ext` is the inertial prediction.

Key design choices:
- **`f64` 3x3 Newton solve**: Vertex storage remains compact `Vec3` (`f32`), while
  each per-vertex Hessian `H_i` and gradient `g_i` accumulate and solve in `f64`
  precision. This eliminates cancellation when inextensible straps (`1e7`) are
  coupled to soft cloth (`1e2`).
- **Warm-start & adaptive penalty ramp**: At step start, dual multipliers and
  penalties decay by `warm_start_gamma`. After each primal color sweep, duals
  update via `lambda <- lambda + k * C(x)` and penalties ramp by `beta * |C(x)|`
  capped at target `stiffness`.
- **Constraint families**:
  - `DistanceConstraint` (`ClothStretch`, `InextensibleStrap`) with
    PSD-clamped tension geometric Hessian.
  - `DihedralBendConstraint` using signed dihedral angle across hinge `(a, b)`
    and wing vertices `(c, d)`.
  - `PinConstraint` supporting both exact infinite-mass hard pins and soft/AL
    vector pins.
- **Deterministic graph coloring**: Greedy coloring in canonical vertex-index
  order guarantees no two vertices sharing a constraint occupy the same color
  bucket, matching parallel GPU color sweeps identically.

### 4.2 `src/ogc.rs` - Offset Geometric Contact (SIGGRAPH 2025)

- Volumetric offset primitives: `Capsule`, `Sphere`, `Plane`, `Triangle`, each
  carrying a core radius/thickness plus an explicit shell `offset`.
- Localized per-vertex displacement trust regions (`compute_displacement_bounds`)
  prevent single-step tunneling without global CCD synchronization.
- Orthogonal normal barrier terms enter the AVBD vertex Hessian directly,
  followed by an iterated orthogonal projection pass guaranteeing zero residual
  penetration below `radius + offset` for tight garments.
- `resolve_layered_cloth_contact` enforces orthogonal separation between stacked
  cloth layers using vertex-vs-triangle offset volumes.

### 4.3 `src/garter_strap.rs` - Strap Rigging & Skindentation Buffer

- `ThighCapsuleProxy` stores capsule geometry, `skin_compliance`, and
  volume-preserving `bulge_ratio`.
- `GarterStrapRig` evaluates a periodic or open Catmull-Rom centerline around
  the limb capsule, computes elastic stretch tension, queries continuous signed
  distance along the band edge, and exports `DistanceConstraint::strap` links
  for coupled cloth anchor vertices.
- `SkindentationContactBuffer` exports per-vertex GPU-ready data:
  - `pressure` in `[0.0, 1.0]`
  - `tangent` unit direction along the strap centerline
  - `trough_depth` using raised-cosine profile `T(u) = cos^2(pi u / 2)` for `|u| <= 1`
  - `bulge_weight` using flanking ridge `B(u) = (bulge_ratio / s) sin^2(pi (|u| - 1) / s)`
    for `1 < |u| <= 1 + s`
  - `area_stretch` clamped to `[0.45, 4.0]`
  - `signed_distance_to_strap` (negative under the strap band)

Because `integral_{-1..1} T(u) du = 1.0` and
`2 * integral_{1..1+s} B(u) du = bulge_ratio`, local displaced tissue volume is
calibrated continuously without overshoot.

Clean-room contact calibration notes:
- `StrapControlPoint` supports horizontal elastic cuffs, ankle/calf compression
  rings, and diagonal limb-wrapped garter straps via per-point `(axial_t, angle_rad)`.
- `area_stretch` preserves values below `1.0` (down to `0.45`) so downstream
  hosiery/textile shaders can drive inner-knee and joint compression bunching,
  local opacity spikes, and transverse micro-wrinkle normals alongside trough
  indentation and flanking bulge displacement.

### 4.4 `src/jiggle.rs` - Soft-Tissue Jiggle & Spring-Bone Dynamics

- Fixed `120 Hz` (`dt = 1 / 120 s`) implicit Euler 2x2 harmonic update for both
  linear and angular DOFs:
  ```text
  E_{n+1} - E_n = -0.5 k (dx)^2 - 0.5 m (dv)^2 - c h (v_{n+1})^2 <= 0
  ```
  guaranteeing unconditional monotonic energy decay at rest.
- Optional `SoftTissueCage` applying tetrahedral signed-volume preservation.
- Automatic stretch-ratio and angular-cone clamps prevent extreme excursions.
- Timestamp-gap reset (`dt > 100 ms`, negative, or non-finite) zeroes
  velocities and snaps nodes cleanly to rest.
- `SpringJoint6DofDescriptor` offers an engine-neutral 6-DOF spring joint schema
  with strict validation suitable for standard secondary-motion imports.

### 4.5 `src/plugin.rs` - Bevy `0.20.1` + `avian3d 0.8.0` Integration

- Registers `AvbdClothSystems` chained after `PhysicsSystems::Last` inside
  `FixedPostUpdate`.
- Components: `AvbdClothMesh`, `ClothContactField`, `GarterStrapRig`,
  `SkindentationSurface`, `SoftTissueJiggleChain`, `ThighCapsuleColliderProxy`.
- Resources: `AvbdClothConfig`, `AvbdGpuDispatchPlan` (explicit bindings
  `0..=6` plus per-color workgroup dispatch counts).
