# Any-Hair Geometry-to-Groom Pipeline (`bevy-any-hair`)

`crates/bevy-any-hair` is a standalone, upstreamable (`MIT OR Apache-2.0`),
`#![forbid(unsafe_code)]`, `wasm32`-clean, pure-Rust hair geometry-to-groom
conversion crate with zero proprietary assets and zero new external crate
dependencies.

## 1. Prior Art and Design Inspiration

This clean-room Rust architecture draws algorithmic inspiration from two public
research and open-source efforts:

- **`baitouwuya/any-hair` (Apache-2.0)**: Converting solid sculpted or generated
  hair volume meshes into scalp-bound volumetric flow fields, macro guide curves,
  child strand clumping, and simulation-ready hair rigs.
- **`Strands2Cards` (ACM SIGGRAPH Asia)**: Clustering 3D hair strands into
  oriented multi-LOD hair-card ribbon strips paired with packed multi-plane
  strand atlases (albedo/alpha coverage, tangent-space normal/flow, and
  per-strand root-to-tip, random ID, and depth metadata).

All algorithms in `crates/bevy-any-hair` are implemented cleanly from scratch
in portable pure Rust using only already-locked workspace dependencies
(`serde`, `serde_json`, `thiserror`).

## 2. Module Overview

| Module | Responsibility |
| --- | --- |
| `src/math.rs` | Deterministic `Vec2`, `Vec3`, `Aabb3`, `smoothstep`, portable SplitMix64 `Rng64`, and FNV-1a 64-bit checksum |
| `src/scalp.rs` | `ScalpEllipsoid`, `ScalpProxy` with flat AABB BVH, signed head-clearance queries, point/strand pre-clearance projection, `HairlineMask`, and golden-angle scalp root sampling |
| `src/flow_field.rs` | Continuous 3D `HairFlowField` combining `PartingLine`, crown `Whorl`, forehead `BangsZone`, `TemplePocket`, `BraidWallSeam`, and multi-`PonytailCollar` gather ties |
| `src/guides.rs` | C2-continuous natural cubic spline master guides (`580..=605`, default `592`), Catmull-Rom helper, optional `SolidHairMesh` volume envelope, deterministic child clumping/curl/flyaways, and XPBD/AVBD binding weights |
| `src/cards.rs` | Multi-LOD oriented hair-card strips (`Lod0`, `Lod1`, `Lod2`) guaranteeing `Lod0 >= Lod1 >= Lod2` triangles plus pure-Rust procedural RGBA8 multi-plane atlas baker |
| `src/export.rs` | Deterministic ASCII Wavefront `.obj` hair-card exporter and compact JSON `GroomManifest` serializer with FNV-1a checksums and zero binary blobs |
| `src/formal_proofs.rs` | Five bounded zero-escape `#[cfg(kani)]` harnesses and matching testable scalar models |

## 3. Pipeline Stages

1. **Scalp Proxy Binding & Pre-Clearance (`scalp.rs`)**:
   Every root sample, control knot, spline vertex, child strand vertex, and card
   ribbon vertex is projected outside `min_clearance` against both the analytic
   `ScalpEllipsoid` safety shell and the BVH-indexed triangulated proxy mesh.
   Segment midpoints are also checked to prevent chord penetration across curved
   regions.
2. **Continuous 3D Flow Field (`flow_field.rs`)**:
   Evaluates gravity-projected scalp tangents modulated smoothly by parting
   seams, crown whorls, forehead bangs drop zones, temple framing pockets,
   braid-wall seams, and one or more ponytail gather collars. Collars assign
   non-zero `tie_group_id` values while excluding strongly weighted forehead bangs.
3. **C2 Master Guides & Child Strands (`guides.rs`)**:
   Generates `580..=605` (default `592`) macro guide skeletons marched through
   the flow field and optionally bounded by a `SolidHairMesh` hull. Resamples
   each skeleton via a tridiagonal natural cubic spline solver for C2 continuity.
   Emits deterministic clumped child strands with helical curl/wave amplitude,
   tapering, and controlled flyaways. Computes XPBD/AVBD attributes:
   - `xpbd_bind_u`: monotone parametric coordinate in `[0.0, 1.0]`
   - `xpbd_surface_hold`: root/collar/bangs hold weight in `[0.0, 1.0]`
   - `tie_group_id`: `0` for free hair, collar ID for gathered ponytails/braids
4. **Multi-LOD Hair Cards & Procedural Multi-Plane Atlas (`cards.rs`)**:
   Clusters master guides into oriented ribbon strips across three tiers:
   - `Lod0`: dense ribbons (default `1` guide/card, `10` segments)
   - `Lod1`: mid wisp cards (default `2` guides/card, `6` segments)
   - `Lod2`: silhouette cards for WebGL2/Mobile (default `4` guides/card, `4` segments)

   Without any external image crate dependency, `bake_procedural_atlas` emits
   three deterministic RGBA8 buffers across `1..=8` multi-plane columns:
   - `albedo_alpha`: RGB root-to-tip tint variation, A Gaussian-tapered alpha
   - `normal_flow`: RG tangent-space fiber normal/flow, B `+Z` hemisphere normal, A coverage
   - `strand_data`: R root-to-tip, G random strand ID, B depth layer, A coverage
5. **Deterministic Export (`export.rs`)**:
   Exports ASCII Wavefront `.obj` hair-card geometry (`v`/`vt`/`vn`/`f`) and a
   compact JSON `GroomManifest` containing summary counts, bounds, recorded
   clearance floor, LOD stats, and FNV-1a 64-bit checksums of the three atlas
   RGBA8 buffers.

## 4. Formal Verification Harnesses

`src/formal_proofs.rs` declares five bounded zero-escape `#[cfg(kani)]`
harnesses backed by exhaustive unit property sweeps in
`tests/formal_property_tests.rs`:

1. `verify_scalp_clearance_non_penetration`
2. `verify_xpbd_bind_u_unit_interval`
3. `verify_card_uv_bounds_unit_square`
4. `verify_lod_triangle_monotonicity`
5. `verify_atlas_alpha_coverage_and_normal_unit_bound`

## 5. Offline Verification Commands

```bash
CARGO_BUILD_JOBS=2 cargo fmt -p bevy-any-hair -- --check
CARGO_BUILD_JOBS=2 cargo clippy --offline -j 2 -p bevy-any-hair --all-targets -- -D warnings
CARGO_BUILD_JOBS=2 cargo check --offline -j 2 --target wasm32-unknown-unknown -p bevy-any-hair
CARGO_BUILD_JOBS=2 cargo test --offline -j 2 -p bevy-any-hair
python3 scripts/check_wall.py
python3 scripts/check_proof_ratchet.py --json
```
