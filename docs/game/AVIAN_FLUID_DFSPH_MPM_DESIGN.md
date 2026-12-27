# Avian Fluid Simulation Design: DFSPH, Mixed-MPM, and Two-Way Wet-Cloth Coupling

Crate: `crates/avian-fluid-sim` (MIT OR Apache-2.0, standalone upstreamable)
Target stack: Bevy `0.20.1`, `avian3d 0.8.0`, `wasm32`-clean, `#![forbid(unsafe_code)]`

## 1. Goals and Clean-Room Scope

`avian-fluid-sim` provides deterministic, zero-per-step-heap-churn particle and
continuum solvers coupled two-way with `avian3d` rigid bodies and cloth vertex
proxies. It has zero game-specific assets, character names, or external crate
additions beyond the existing workspace pins (`bevy`, `avian3d`, `serde`,
`thiserror`).

Design priorities:
- Deterministic `O(N)` neighbor discovery via count-sort spatial hashing.
- Incompressible liquid simulation with divergence-free velocity projection.
- Unified snow, elastoplastic, granular, and weakly compressible fluid continuum
  simulation on a compact `3x3x3` quadratic B-spline stencil.
- Two-way wet-cloth coupling exporting packed per-vertex wetness buffers for
  downstream `@if(WET_CLOTH)` shader darkening and roughness modulation.
- Full GPU compute dispatch plan descriptor (`FluidGpuDispatchPlan`) ready for
  `RenderApp` compute shader execution.

## 2. Literature References

1. Bender, J., and Koschier, D. (2015). "Divergence-Free Smoothed Particle
   Hydrodynamics." *Symposium on Computer Animation (SCA)*.
2. Bender, J., and Koschier, D. (2017). "Divergence-Free SPH for Incompressible
   and Viscous Fluids." *IEEE Transactions on Visualization and Computer
   Graphics*, 23(3), 1193-1206.
3. Akinci, N., Ihmsen, M., Akinci, G., Solenthaler, B., and Teschner, M. (2012).
   "Versatile Rigid-Fluid Coupling for Incompressible SPH." *ACM Transactions on
   Graphics*, 31(4), Article 62.
4. Akinci, N., Akinci, G., and Teschner, M. (2013). "Versatile Surface Tension
   and Adhesion for SPH Fluids." *ACM Transactions on Graphics*, 32(6),
   Article 182.
5. Stomakhin, A., Schroeder, C., Chai, L., Teran, J., and Selle, A. (2013).
   "A Material Point Method for Snow Simulation." *ACM Transactions on
   Graphics*, 32(4), Article 102.
6. Hu, Y., Fang, Y., Ge, Z., Qu, Z., Zhu, Y., Pradhana, A., and Jiang, C.
   (2018). "A Moving Least Squares Material Point Method with Displacement
   Discontinuity and Two-Way Rigid Body Coupling." *ACM Transactions on
   Graphics*, 37(4), Article 150.
7. Daviet, G. (2026). "Mixed Material Point Method." *ACM SIGGRAPH 2026
   Conference Proceedings*.

## 3. Module Architecture

| Module | Responsibility |
| --- | --- |
| `src/spatial_hash.rs` | Deterministic `O(N)` count-sort spatial-hash grid, exact Euclidean neighbor query, bounded iteration, `SpatialHashBufferLayout` GPU descriptor. |
| `src/dfsph.rs` | 3D cubic-spline kernel, DFSPH density-error & divergence-free solvers, viscosity, Akinci cohesion surface tension, rigid boundary sampling, two-way buoyancy and drag impulses. |
| `src/mixed_mpm.rs` | MLS-MPM / Mixed-MPM solver with quadratic B-spline stencil, exact Jacobi 3x3 SVD, Snow/Elastoplastic/Granular/Fluid modes, dual pressure update, CFL substepping, rigid coupling. |
| `src/wet_cloth.rs` | Spatial-hash sampling of cloth vertex proxies vs fluid/snow particles, capillary wicking, gravity drainage, evaporation, added water mass, drag, two-way velocity feedback, `ClothWetnessBuffer`. |
| `src/plugin.rs` | `AvianFluidSimPlugin` scheduling chained `FixedUpdate` systems (`AvianFluidSimSet`), `avian3d::prelude::Forces` impulse injection, `FluidTelemetry`, and `FluidGpuDispatchPlan`. |

## 4. Solver Details

### 4.1 Spatial Hash (`O(N)` Count-Sort)

Each world position maps to integer cell coordinates via `floor(pos / cell_size)`
and a prime-XOR hash masked to a power-of-two bucket table (`table_size - 1`).
Rebuilds execute three linear passes over pre-allocated buffers:

1. Hash and bucket occupancy count.
2. Exclusive prefix sum producing bucket offsets.
3. Stable scatter into sorted index and position arrays preserving input order.

Neighbor queries check deduplicated hash buckets across the query bounding box
with exact Euclidean distance filtering (`dist_sq <= radius * radius`), so hash
collisions never cause missing or duplicate neighbors.

### 4.2 Divergence-Free SPH (DFSPH)

The DFSPH solver uses the standard 3D cubic-spline kernel (`sigma = 8 / (pi h^3)`)
and Akinci rigid-boundary volumes (`V_b = 1 / sum_k W(x_b - x_k)`):

- Density and stiffness factor pass:
  `rho_i = sum_j m_j W_ij + sum_b rho_0 V_b W_ib`
  `alpha_i = rho_i / (|sum_j m_j grad W_ij + sum_b rho_0 V_b grad W_ib|^2 + sum_j |m_j grad W_ij|^2 + eps)`
- Divergence-free projection removes positive compression divergence
  `D rho / Dt > 0` before non-pressure force integration.
- Non-pressure forces apply gravity, Laplacian-form viscosity, and Akinci
  pairwise cohesion surface tension.
- Constant-density projection predicts `rho* = rho + dt * div` and iteratively
  projects velocities using `kappa = (rho* - rho_0) * alpha_i / dt^2`.
- Rigid-body coupling resolves penetration against analytic primitives derived
  from `avian3d::Collider` (`Ball`, `Cuboid`, `Capsule`, `HalfSpace`) and emits
  equal-and-opposite drag plus Archimedes buoyancy impulses via `Forces`.

### 4.3 Mixed-MPM (SIGGRAPH 2026) and MLS-MPM

Particles transfer mass, affine APIC momentum (`C_p`), constitutive stress, and
the dual mixed pressure multiplier (`p_mixed`) onto a flat Eulerian grid via
quadratic B-spline weights (`D_p^-1 = 4 / dx^2`).

Constitutive modes (`MixedMpmMaterialMode`):
- `Snow`: Fixed-corotated hyperelasticity with singular-value compression/stretch
  clamping (`theta_c`, `theta_s`) and exponential hardening `exp(xi * (1 - J_p))`.
- `Elastoplastic`: Fixed-corotated hyperelasticity with ductile yield clamping.
- `Granular`: Drucker-Prager return mapping in logarithmic principal strain space.
- `Fluid`: Weakly compressible Tait EOS (`gamma = 7`) plus viscous shear stress.

Following Daviet (SIGGRAPH 2026), volumetric pressure is maintained as a dual
particle variable decoupled from deviatoric stress and relaxed across grid
compatibility iterations before G2P transfer. This avoids volumetric locking and
stabilizes near-incompressible transitions under CFL-bounded substepping.

### 4.4 Two-Way Wet-Cloth Coupling and `@if(WET_CLOTH)` Export

`WetClothCoupler` queries nearby fluid or snow particles around each cloth
vertex proxy using a dedicated `SpatialHashGrid`. Per fixed step:

1. Absorption increases wetness (`absorption_rate` for liquid, `snow_melt_rate`
   for snow) scaled by `(1 - wetness)`.
2. Gravity-aligned drainage and ambient evaporation reduce wetness.
3. Conservative edge diffusion models capillary wicking across `WetClothEdge`.
4. Wetness is clamped strictly to `[0.0, 1.0]`, updating `added_water_mass`,
   `effective_mass`, and hydrodynamic/capillary `drag_forces`.
5. Equal-and-opposite velocity impulses feed back onto contacting particles.
6. `ClothWetnessBuffer` packs tightly aligned little-endian `f32` wetness bytes
   and a 16-byte uniform block (`darkening_strength`, `roughness_drop`,
   `vertex_count`, `_pad`) matching the `@if(WET_CLOTH)` WGSL binding contract.

## 5. Bevy `0.20.1` + `avian3d 0.8.0` Integration

`AvianFluidSimPlugin` registers the following ordered `FixedUpdate` sets:

1. `AvianFluidSimSet::CollectBoundaries`
2. `AvianFluidSimSet::StepDfsph`
3. `AvianFluidSimSet::StepMixedMpm`
4. `AvianFluidSimSet::CoupleWetCloth`
5. `AvianFluidSimSet::ApplyImpulses`
6. `AvianFluidSimSet::BuildDispatchPlan`

Dynamic `avian3d` entities marked with `FluidBoundaryCollider` receive combined
buoyancy and drag impulses through `avian3d::prelude::Forces`. Each volume
updates its `FluidTelemetry` component, and `FluidGpuDispatchPlan` records the
deterministic sequence of compute dispatches and estimated GPU buffer bytes for
`RenderApp`.

## 6. Verification Matrix

Run inside `nix develop` with `CARGO_BUILD_JOBS=2` and `-j 2`:
- `cargo fmt -p avian-fluid-sim -- --check`
- `cargo clippy --offline -j 2 -p avian-fluid-sim --all-targets -- -D warnings`
- `cargo check --offline -j 2 --target wasm32-unknown-unknown -p avian-fluid-sim`
- `cargo test --offline -j 2 -p avian-fluid-sim`
