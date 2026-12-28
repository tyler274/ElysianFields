# HoYoverse PMX Rigging, Hosiery, Skindentation & Abyssal Void Spec

## 1. Clean-Room IP Separation

`crates/ef-hsr-character-materials` is the game-side calibration and binding
registry for HoYoverse benchmark characters. All character names, aesthetic
palettes, denier bands, garter-strap topologies, and abyssal emission curves
live exclusively in this crate so that the three underlying technical crates
remain generic, upstreamable, and free of third-party character IP:

| Crate | Scope | Character IP |
| --- | --- | --- |
| `crates/avian-avbd-cloth` | AVBD cloth, OGC contact, spline garter straps, 120 Hz jiggle chains | None |
| `crates/avian-fluid-sim` | Spatial-hash DFSPH fluid, Mixed-MPM snow, two-way wet cloth | None |
| `crates/bevy-wesl-hosiery` | WESL hosiery optics, SDF skindentation, parallax starry-void shader | None |
| `crates/ef-hsr-character-materials` | 15 calibrated benchmark presets + `RigPhysicsExtraction` binder | Game-side only |

No `.pmx`, `.png`, `.tga`, `.bmp`, or binary model textures are committed into
git. Live verification reads strictly offline from
`/home/luluco/code/hoyoverse-model-mirror/`.

## 2. Binding Contract

`ef_hsr_character_materials::binding` maps
`ef_hoyo_model_catalog::RigPhysicsExtraction` and `SemanticTag` labels onto
concrete downstream runtime descriptors:

- `SemanticTag::HosieryStockings` -> `bevy_wesl_hosiery::HosieryOpticalProfile`
- `SemanticTag::LaceTrim` -> secondary scalloped lace cuff `HosieryOpticalProfile`
- `SemanticTag::SkirtCloth` -> sheer veil / tulle sleeve reuse when configured
- `SemanticTag::GarterStrap` / `SemanticTag::SkindentationZone` ->
  `bevy_wesl_hosiery::SkindentationParams` + `avian_avbd_cloth::GarterStrapRig`
- `SemanticTag::SoftTissueJiggle` -> `avian_avbd_cloth::SoftTissueJiggleChain`
- `SemanticTag::AbyssalVoid` -> `bevy_wesl_hosiery::AbyssalVoidParams`
- Wetness coupling -> `avian_fluid_sim::WetClothConfig`

Diagonal garter straps apply a sinusoidal axial modulation
`axial_t + diagonal_pitch_amplitude * sin(angle_rad)` across the capsule
control points, then pre-evaluate smooth Catmull-Rom centerlines and clasp
anchor cloth indices.

## 3. 15-Character Benchmark Calibration Matrix

| Character | Game | Denier | Pattern / Void | Garter Rigs | Skindent | Jiggle | Primary Calibration Focus |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Kafka | HSR | 15-20D (17.5D) | SolidSheer | 2 diagonal | Yes | Yes | Smoky black/violet sheer silk, diagonal thigh straps |
| Firefly | HSR | 20-30D (25.0D) | SolidSheer | 0 | Mild | Yes | Matte-silk charcoal, UV-strain tech-line seam mask |
| Herta | HSR | 10-20D (12.0D) | ScallopedLace | 0 | Mild | Yes | Patterned doll tights, vertical seam density, star accents |
| The Herta | HSR | 15-20D (18.0D) | SolidSheer + lace cuff | 1 | Yes | Yes | Ornate floral/cosmic scalloped lace cuff |
| Bronya | HSR | 60-80D (70.0D) | SolidSheer | 0 | No | Yes | Opaque cold-weather matte microfiber, broad velvet sheen |
| Black Swan | HSR | 15-20D (16.0D) | HexFishnet + veil | 0 | Mild | Yes | Velvet-violet translucent mesh + veil skirt drape |
| Aglaea | HSR | 12-18D (15.0D) | SolidSheer + drape | 0 | No | Yes (3) | Gilded diaphanous drape, warm gold anisotropic sheen |
| Phainon | HSR | None | Armor + heavy cape | 1 harness | No | Yes | Plate armor vs heavy cape, high-stiffness strap anchors |
| Escoffier | Genshin | 15-22D (17.5D) | SolidSheer + lace cuff | 3 (belt + 2) | Yes | Yes (2) | Articulated garter-belt rigging, clasps, lace cuff skindent |
| Sandrone | Genshin | 15-22D (18.0D) | SolidSheer + lace cuff | 2 | Yes | Yes | Articulated garter belt, satin bows, porcelain contrast |
| Anastasya | Genshin | 15-25D (18.0D) | Multi-layer + lace | 0 | Yes | Yes | Layered aristocratic sheer stockings, cold velvet trim |
| Skirk | Genshin | None | AbyssalVoid (7 layers) | 0 | No | Yes (2) | Parallax starry-void limbs, rift dissolve, HDR indigo/violet/cyan |
| Yixuan | ZZZ | 15-25D (20.0D) | SolidSheer | 1 kinetic | Yes | Yes (2) | Urban-tactile sheer/matte contrast, kinetic strap anchors |
| Kafka (ZZZ) | ZZZ | 15-20D (16.5D) | SolidSheer | 1 tactical | Yes | Yes | Tactical high-contrast matte-leather vs sheer nylon |
| Remielle | ZZZ | 15-20D (17.5D) | SolidSheer + 2-zone lace + tulle | 3 | Yes | Yes (2) | Real-vs-3D cosplay calibration benchmark |

Opacity monotonicity for identical base extinction (`sigma = 2.2`,
`rest_thickness_mm = 0.45`):

`Bronya (70.0D) > Firefly (25.0D) > Kafka (17.5D) > Herta (12.0D)`

## 4. Cosplay Calibration Benchmark: Remielle

`Remielle` (`viewer_slug = "remielle"`, alias `"remielledan"`) anchors
real-world-to-3D hosiery and garment calibration across seven physical targets:

1. **15-20D sheer knit** (`17.5D`) with Beer-Lambert rim darkening.
2. **Cool-silver lengthwise anisotropic sheen** (`silk_sheen_strength = 0.56`,
   `anisotropy = 0.84`, `iridescence_tint = [0.84, 0.89, 1.0]`).
3. **Inner-knee compression bunching** (`compression_bunching_stretch = 0.68`)
   driving elevated local opacity and transverse micro-wrinkle slope via
   `bevy_wesl_hosiery::evaluate_compression_bunching`.
4. **Two-zone scalloped floral lace cuff** transitioning into continuous sheer
   knit with satin bows and ankle ribbon ties.
5. **Volume-preserving skindentation** (`bulge_ratio = 1.0`,
   `contact_pressure = 0.78`) across both the horizontal elastic band and the
   diagonal garter strap, paired with warm capillary blood-compression SSS tint
   `[0.97, 0.34, 0.28]`.
6. **Shared sheer-mesh optics reuse**: reuses
   `HosieryOpticalProfile::sheer_tulle_sleeve()` (`18D`) for translucent sleeve
   panels.
7. **Matte black velvet contrast** (`roughness = 0.90`, `sheen_weight = 0.42`)
   anchoring tonal separation against the cool-silver sheer knit.

## 5. Multi-Photo/Video Calibration Variants & Kafka Taut-Bridge Stack

Beyond the 15 canonical character presets, `ef_hsr_character_materials::presets`
exports three supplemental Beer-Lambert and compression benchmarks via
`calibration_variants()`:

1. **White Semi-Opaque `45D` Inverse-Contrast Variant** (Remielle white outfit):
   `fabric_color = [0.91, 0.92, 0.95]`, `sigma = 2.0`, `denier = 45.0`. Grazing
   rims brighten toward cool chalky white while stretched center zones transmit
   subtle warm skin bleed.
2. **Dark Semi-Opaque `50D` High-Compression Cuff Benchmark**:
   `denier = 50.0`, `sigma = 1.9`, yielding faint center-thigh skin bleed
   (`T ~ 0.08-0.15`), deep matte calves (`T < 0.01` at grazing angles), and
   strong upper-cuff elastic skindentation (`contact_pressure = 0.84`).
3. **Colored Sheer `25D` Tinted Nylon + Satin Ribbon Variant**:
   magenta/rose sheer tights (`fabric_color = [0.68, 0.16, 0.42]`,
   `denier = 25.0`, `sigma = 2.2`) whose Beer-Lambert hue saturation deepens at
   grazing angles and seams, paired with glossy satin ribbon bows
   (`roughness = 0.22`, `sheen_weight = 0.65`).
4. **Kafka Multi-Layer Material Stack & Taut-Bridge Garter Physics**:
   pairs `17.5D` smoky black/violet sheer tights with matte faux-leather shorts
   (`roughness = 0.56`), glossy crimson PVC/vinyl thigh straps
   (`roughness = 0.14`), and faceted metallic rose-gold studs (`metallic = 0.96`,
   `roughness = 0.18`). `GarterRigPreset::taut_bridge_concave_gap_m` modulates
   `StrapControlPoint::radial_offset` so straps bridge tautly over concave hip
   creases (`radial_offset > 0`) while pressing flush into convex thigh flanks
   (`radial_offset = 0`) to drive skindentation pressure.

## 6. Articulated Garter-Belt & Abyssal Void Benchmarks

- **Escoffier**: models a full waist garter belt (`axial_t = 0.12`, 6 anchors)
  coupled to left/right diagonal thigh straps (`+/-0.10` pitch) and a thigh-high
  scalloped lace cuff skindentation band plus bust and thigh jiggle chains.
- **Sandrone**: pairs front/rear diagonal garter loops carrying `SatinBow`
  accents with high-key porcelain skin contrast (`roughness = 0.30`).
- **Skirk**: configures `AbyssalVoidParams` with `7` parallax depth shells,
  `parallax_depth = 0.18`, `star_density = 15.0`, HDR deep indigo
  `[0.05, 0.03, 0.28]`, violet nebula `[0.56, 0.16, 1.05]`, cyan stars
  `[0.36, 1.08, 1.65]`, and cosmic rift dissolve (`threshold = 0.24`,
  `border_width = 0.11`, `fresnel_power = 2.9`).

## 7. Offline Verification

Run inside the repository Nix shell with `CARGO_BUILD_JOBS=2` and `-j 2`:

```bash
CARGO_BUILD_JOBS=2 cargo fmt -p ef-hsr-character-materials -- --check
CARGO_BUILD_JOBS=2 cargo clippy --offline -j 2 -p ef-hsr-character-materials --all-targets -- -D warnings
CARGO_BUILD_JOBS=2 cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-hsr-character-materials
CARGO_BUILD_JOBS=2 cargo test --offline -j 2 -p ef-hsr-character-materials
```

The live offline mirror binding test probes
`/home/luluco/code/hoyoverse-model-mirror/` for `kafka`, `escoffier`,
`sandrone`, `skirk`, and `yixuan`, and skips cleanly if the mirror directory
is absent.
