# Intaglio, Reverse Intaglio, and Essex Crystal Gemstone Carving

This document describes the clean-room architecture for incised (negative-relief)
gemstone carvings, reverse-pavilion tilt parallax, Essex crystal dome
magnification, real-time WESL relief ray-marching, and Peak Ascendancy tier
mapping across `bevy-gemcut-core`, `bevy-wesl-gemstone`, and
`ef-lapidary-extraction`.

## 1. Optical Carving Modes

| Mode | Placement | Viewing Optics |
| --- | --- | --- |
| `FrontTableIntaglio` | Carved directly into the top table facet | Direct negative relief with minimal slab parallax |
| `ReversePavilionIntaglio` | Carved into the rear pavilion/back face | Viewed through the crystal slab under Snell refraction; higher IOR compresses apparent lateral parallax shift |
| `EssexDomeReverseIntaglio` | Reverse-carved relief enclosed behind a convex cabochon dome | Magnifying dome refraction amplifies parallax depth perception and strengthens surrounding edge TIR framing |

Supported interior carving finishes (`CarvingFinish`):

- `Polished`: specular dielectric walls catching internal reflections.
- `FrostedMatte`: micro-abraded satin diffuse scatter yielding high-contrast
  ghosted silhouettes inside clear crystal.
- `GildedEnamel`: warm metallic/opaque enamel backing inside incised contours.
- `LuminescentInlay`: self-luminous pigment scaled by normalized carving depth.

## 2. Core Geometry & CPU Raytracer (`bevy-gemcut-core::intaglio`)

`crates/bevy-gemcut-core/src/intaglio.rs` is pure Rust, pure ASCII,
`#![forbid(unsafe_code)]`, `wasm32`-clean, and zero-IP:

- `ReliefHeightfield`: bounded (`<= 256 x 256`) row-major `[0.0, 1.0]` 2.5D
  depth grid where `0.0` is flush uncarved crystal and `1.0` is maximum recess
  depth (`max_depth_mm`). Non-finite inputs sanitize to `0.0` and all samples
  clamp strictly to `[0.0, 1.0]`.
- `sample_depth_bilinear(u, v)`: panic-free clamped bilinear depth lookup.
- `sample_normal_bilinear(u, v)`: 3x3 Sobel gradient stencil yielding finite
  `+Z`-facing unit normals.
- `procedural_silhouette_relief(width, height, archetype)`: generates clean-room
  test/preset heightfields (`CrownedSilhouette`, `StarbornCrest`,
  `CrescentProfile`).
- `trace_intaglio_ray(heightfield, entry_uv, view_dir, config)`: Snell-refracted
  marcher with 4-step binary intersection refinement, finish shading, and
  surrounding pavilion TIR border framing.

Bounded zero-escape Kani harnesses in `crates/bevy-gemcut-core/src/formal_proofs.rs`
now total `8` (up from `5`):

1. `verify_relief_depth_clamp_bounds`: guarantees relief depth clamping and
   bilinear interpolation stay finite inside `[0.0, 1.0]`.
2. `verify_intaglio_normal_unit_bound`: guarantees Sobel/central-difference
   relief normals stay finite, `+Z`-facing, and unit length.
3. `verify_intaglio_parallax_finite_and_bounded`: guarantees Snell-refracted
   reverse-intaglio parallax stays finite, bounded by slab thickness, and
   compresses monotonically as crystal IOR increases.

## 3. Real-Time WESL Relief Ray-Marching (`bevy-wesl-gemstone`)

`shaders/gemstone_spectral_rt.wesl` adds single-flag compile-time `@if(...)`
hooks (`INTAGLIO`, `REVERSE_INTAGLIO`, `ESSEX_CRYSTAL`) while preserving the
exact `2480`-byte `GemstonePlaneUniforms` GPU ABI across all `10` permutations:

| Permutation | Spectral Bands | Bounces | Carving Mode | Output Clamp |
| --- | ---: | ---: | --- | --- |
| `intaglio_front` | 6 | 12 | Front-table relief | Unclamped HDR |
| `reverse_intaglio_hdr` | 6 | 12 | Reverse pavilion | Unclamped HDR |
| `reverse_intaglio_webgl2` | 3 | 6 | Reverse pavilion | Hue-preserving `<= 1.0` |
| `essex_crystal_full` | 6 | 12 | Reverse + dome + mandrels + pleochroism | Unclamped HDR |

All `10` permutations validate across WGSL, SPIR-V, and MSL via `naga 30.0.2`.
The CPU parity path in `src/cpu_ref.rs` mirrors `eval_intaglio_relief`,
`eval_intaglio_relief_normal`, `trace_intaglio_parallax_uv`, and
`trace_spectral_intaglio_rgb`.

## 4. Peak Ascendancy Mapping (`ef-lapidary-extraction`)

`IntaglioTier` maps deterministically from fixed-point `AscendancyGrade`,
schematic ownership, and measured BPS optics:

| Ascendancy Grade | Conditions | `IntaglioTier` |
| --- | --- | --- |
| `Raw` .. `Radiant` | Any | `None` |
| `Prismatic` | Any | `FrontSignetIntaglio` |
| `Flawless` | No schematic or below peak optics | `ReverseCharacterIntaglio` |
| `Flawless` | Essex-capable Master Schematic + `iso >= 9000`, `cos >= 9000`, `fire >= 8500`, `windowing_penalty <= 500` | `EssexCrystalMasterwork` |

Permanent `MasterIntaglioSchematicRecord` entries live inside
`LapidaryGrimoire` as a strictly append-only `BTreeMap` (`#[serde(default)]`
for backwards-compatible snapshots). There are no removal, drain, or overwrite
APIs, so schematics never vanish on raid wipe, betrayal, or ante loss.

## 5. Orthographic PMX Bust Depth-Buffer Projection Hook (`[G102.3]`)

To feed rigged character busts or crests from `[G102.3]` into the clean-room
intaglio pipeline without introducing asset-format coupling into
`bevy-gemcut-core` or `bevy-wesl-gemstone`:

1. Render the target bust mesh from an orthographic rear-facing camera aligned
   with the crystal table normal (`-Z`) into a tight bounding frustum.
2. Linearize NDC depth inside the carving slab bounds and normalize so flush
   background pixels equal `0.0` and the deepest nose/crest protrusion equals
   `1.0`. Apply a gentle edge bevel falloff near the oval bezel margin so
   Sobel normals remain smooth.
3. For CPU raytracing and offline asset baking, convert the normalized buffer
   into `ReliefHeightfield::new(width, height, depths, max_depth_mm)` (clamped
   to `<= 256 x 256`).
4. For real-time GPU rendering, bind the baked `R16Unorm` depth map and an
   optional finish-mask texture at an extended bind group (leaving core
   `GemstonePlaneUniforms` ABI-locked at `2480` bytes) and swap the analytic
   `eval_intaglio_relief(uv)` call for a clamped bilinear texture sample.
