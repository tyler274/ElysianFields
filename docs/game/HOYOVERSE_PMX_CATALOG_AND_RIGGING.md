# HoYoverse PMX Model Catalog and Rigging Architecture

## 1. Overview

`crates/ef-hoyo-model-catalog` provides a pure-Rust (`#![forbid(unsafe_code)]`,
`wasm32-unknown-unknown` clean, zero external dependencies beyond `serde`,
`serde_json`, and `thiserror`) pipeline for:

1. Parsing PMX 2.0 and PMX 2.1 binary model files (`src/pmx.rs`).
2. Indexing offline Phoshco HoYoverse JSON catalogs (`src/catalog.rs`).
3. Classifying English, Japanese, and Chinese MMD material, bone, and
   rigid-body conventions into semantic tags (`src/classifier.rs`).
4. Extracting pure-data Bevy `SkinnedMesh` and `avian3d` collider/6-DOF spring
   joint blueprints (`src/bevy_bridge.rs`).

## 2. Clean-Room Binary Hygiene Policy

- Never commit `.pmx`, `.png`, `.tga`, `.bmp`, or any third-party model
  textures or binaries into this repository.
- All model inspection runs strictly offline against a local mirror directory
  outside git (default: `/home/luluco/code/hoyoverse-model-mirror/`).
- No module in `ef-hoyo-model-catalog` performs HTTP requests or network I/O.
- Catalog entries record file existence, byte length, and pure-Rust FIPS 180-4
  SHA-256 digests computed via streaming 64 KiB reads.
- Relative paths containing `..`, absolute roots, or platform prefixes are
  rejected during offline path resolution.

## 3. Offline Mirror Directory Layout

Expected layout under `/home/luluco/code/hoyoverse-model-mirror/`:

```text
hoyoverse-model-mirror/
  hsr/
    hsr.json
    skins.json            (optional)
    chars/<Dir>/<Model>.pmx
  gi/                     (or genshin/)
    genshin.json
    skins.json            (optional)
    chars/<Dir>/<Model>.pmx
  zzz/
    zzz.json
    skins.json            (optional)
    chars/<Dir>/<Model>.pmx
  hna/
    hna.json
    skins.json            (optional)
  model-viewer/
    docs/res/assets/<Game>/<Portrait>.png
```

Catalog entries match Phoshco's JSON fields: `id`, `name`, `weaponType`,
`element`, `gender`, `rarity`, optional `region`, `directory`, `image`, `pmx`,
and optional `exception`.

Viewer slug normalization mirrors `phoshco.github.io/model-viewer`:
percent-encoded spaces (`%20`) are decoded, text is lowercased, and periods,
whitespace, and punctuation are stripped (for example, `Dr. Ratio` -> `drratio`,
`March 7th (The Hunt)` -> `march7ththehunt`, `Kafka (ZZZ)` -> `kafkazzz`).
Relaxed lookup supports substring matching against the normalized search key.

Missing game catalogs are recorded in `HoyoverseCatalogIndex::missing_catalogs`
so partial or in-progress mirrors still index cleanly.

## 4. PMX 2.0 / 2.1 Binary Parser Specification

`parse_pmx` and `parse_pmx_with_limits` enforce strict bounds checking and
checked arithmetic on every count, length, and index read, rejecting truncated,
malformed, or hostile inputs with typed `PmxError` variants and zero panics:

- Header: magic `"PMX "`, version `2.0` or `2.1`, globals length `>= 8`,
  encoding (`UTF-16LE` or `UTF-8`), additional vec4 UV count (`0..=4`), and
  index byte widths (`1`, `2`, or `4`) for vertex, texture, material, bone,
  morph, and rigid body tables.
- Model info: `name`, `name_en`, `comment`, `comment_en`.
- Vertices: position, normal, UV, additional vec4 UVs, skinning weights
  (`BDEF1`, `BDEF2`, `BDEF4`, `SDEF`, `QDEF`), and edge scale.
- Triangle indices (must be a multiple of 3) and texture path table.
- Materials: PBR/toon color terms, `DrawFlags`, edge params, sphere texture and
  mode, toon texture/internal index, memo, and surface index count.
- Bones: transform level, `BoneFlags`, tail offset/bone target, rotation and
  translation inheritance, fixed axis, local basis axes, external parent key,
  and IK chain definitions with optional Euler angle limits.
- Morphs: panel enum and typed payloads for Group, Vertex, Bone, UV/AddUV1..4,
  Material, Flip (PMX 2.1), and Impulse (PMX 2.1).
- Display frames: special flag and Bone/Morph item entries.
- MMD rigid bodies: bone link, group, non-collision bitmask, shape
  (`Sphere`, `Box`, `Capsule`), size, position, rotation, mass, linear/angular
  damping, restitution, friction, and mode (`Static`, `Dynamic`, `BoneAligned`).
- MMD joints: `Spring6Dof` and PMX 2.1 extended joint kinds (`Basic6Dof`,
  `PointToPoint`, `ConeTwist`, `Slider`, `Hinge`), endpoints, anchor frame,
  linear/angular limits, and spring translation/rotation stiffness.

Default safety limits are defined in `PmxLimits::default()` and can be
tightened for untrusted inputs. Call `PmxModel::validate_references()` when
strict table referential integrity is required.

## 5. CJK / English Semantic Classifier

`src/classifier.rs` inspects combined `(name, name_en)` pairs case-insensitively
across English, Japanese, and Chinese MMD naming conventions and emits sorted,
deduplicated `SemanticTag` values:

- `HosieryStockings` -- stockings, tights, pantyhose, thigh-highs, nylon/sheer
  legwear (and Japanese/Chinese equivalents).
- `GarterStrap` -- garters, suspenders, thigh bands, leg bands, harnesses.
- `LaceTrim` -- lace, frills, ruffles, embroidered scallops.
- `SkindentationZone` -- tight-band thigh/cuff indentation markers.
- `SoftTissueJiggle` -- bust, hip/glute, and soft thigh secondary motion nodes.
- `HairChain` -- bangs, braids, twintails, ponytails, sidelocks, ahoge.
- `SkirtCloth` -- skirts, dresses, coats, capes, ribbons, sleeves, tassels.
- `AbyssalVoid` -- abyss, void, quantum, nebula, starfield, singularity mats.
- `FaceStencil` -- face, brow, lash, lid, mouth, lips, teeth, tongue, blush.
- `EyeHighlight` -- iris, pupil, cornea, catchlight, eye highlights.
- `StandardBody` -- fallback when no specialized tag matches.

Bare `eye` tokens are suppressed when brow/lash/lid markers are present so
eyebrow and eyelash materials classify cleanly under `FaceStencil`.

## 6. Downstream Physics and Shader Extraction Hooks

`extract_rig_physics(model)` outputs a deterministic `RigPhysicsExtraction`:

- For `avian-avbd-cloth`:
  - `spring_chains`: connected components of non-static rigid bodies linked
    by MMD joints, tagged with their dominant `SemanticTag` and anchor bone.
  - `collider_proxies`: `Static` rigid bodies preserving group, collision mask,
    bone attachment, and local position.
  - `jiggle_groups`: `SoftTissueJiggle` bones and rigid bodies grouped by
    inferred side (`Left`, `Right`, `Center`).
- For `bevy-wesl-hosiery`:
  - `garter_straps`: `GarterStrap` bones/materials/rigid bodies with parent
    bone and anchor coordinates for spline attachment.
  - `skindentation_zones`: explicit `SkindentationZone` entries plus materials
    tagged with both `HosieryStockings` and `GarterStrap`.
  - `abyssal_void_materials`, `face_stencil_materials`, and
    `eye_highlight_materials`: material index lists for dedicated shaders and
    stencil/highlight render passes.

## 7. Bevy SkinnedMesh and avian3d Rig Blueprint

`build_rig_blueprint` produces a serializable `BevyRigBlueprint`:

- Mesh buffers: `positions`, `normals`, `uvs`, `additional_uvs`, `indices`,
  clamped 4-slot `joint_indices`, normalized 4-slot `joint_weights` (with
  fallback to joint 0 weight 1.0 when weights sum to zero), sparse
  `sdef_params` preserving SDEF `C`, `R0`, and `R1` vectors, and `submeshes`.
- Skeleton: translation-only PMX bind poses converted to column-major 4x4
  inverse-bindpose matrices.
- Physics: `AvianColliderBlueprint` (`Sphere`, `Box` half-extents, `Capsule`
  radius and half-height) and `AvianSpringJointBlueprint` descriptors.
- Coordinate space: defaults to `CoordinateSpace::BevyRightHanded` (negates Z,
  reverses triangle winding `[i0, i2, i1]`, converts Euler angles and Z limits).
  Use `CoordinateSpace::PmxLeftHanded` to preserve raw PMX values.

## 8. Verification Commands

Run inside the repository nix shell with bounded memory (`CARGO_BUILD_JOBS=2`
and `-j 2`):

```bash
CARGO_BUILD_JOBS=2 nix develop /home/luluco/code/hsr_by_brando -c cargo fmt -p ef-hoyo-model-catalog -- --check
CARGO_BUILD_JOBS=2 nix develop /home/luluco/code/hsr_by_brando -c cargo clippy --offline -j 2 -p ef-hoyo-model-catalog --all-targets -- -D warnings
CARGO_BUILD_JOBS=2 nix develop /home/luluco/code/hsr_by_brando -c cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-hoyo-model-catalog
CARGO_BUILD_JOBS=2 nix develop /home/luluco/code/hsr_by_brando -c cargo test --offline -j 2 -p ef-hoyo-model-catalog
```
