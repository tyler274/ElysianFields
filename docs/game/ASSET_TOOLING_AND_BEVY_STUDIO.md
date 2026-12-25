# Elysian Fields Asset Tooling, Craft-Suite Pipeline & Bevy Studio

Authoritative engineering specification for Elysian Fields' native pure-Rust asset generation, validation, and tuning pipeline (**`ef-asset-pipeline`**), Craft-suite reuse audit, the five native pipeline gaps (including the planned **`ef-rig-anim`** retargeter), audio stem-graph normalization and licensing checks, the typed CLI/MCP bridge (`storytold_bridge`), and the headless **Bevy `0.20.1`** declarative Scene Studio & deterministic scripting graph (**`ef-scene-studio`**).

Companion specifications: [`ARCHITECTURE.md`](./ARCHITECTURE.md) · [`ASSET_AND_AUDIO_PIPELINE.md`](./ASSET_AND_AUDIO_PIPELINE.md) · [`HAIR_CLOTH_HOSIERY_SPEC.md`](./HAIR_CLOTH_HOSIERY_SPEC.md) · [`PATH_TRACING_NEURAL_RENDERING.md`](./PATH_TRACING_NEURAL_RENDERING.md) · [`STAGE3D_VTUBER_BRIDGE.md`](./STAGE3D_VTUBER_BRIDGE.md) · [`UNIVERSAL_MTG_ENGINE_AND_MCP.md`](./UNIVERSAL_MTG_ENGINE_AND_MCP.md) · [`PREPRODUCTION_ROADMAP.md`](./PREPRODUCTION_ROADMAP.md).

---

## 0. Scope, Ownership & Clean-Room Boundaries

This specification complements—rather than duplicates—the runtime format, shading, and rules specs:

- **Shader math, optical laws & denoiser buffers** remain authoritative in [`HAIR_CLOTH_HOSIERY_SPEC.md`](./HAIR_CLOTH_HOSIERY_SPEC.md) and [`PATH_TRACING_NEURAL_RENDERING.md`](./PATH_TRACING_NEURAL_RENDERING.md). This document defines only the *authoring-time sidecar validation and guide-buffer checksum bridge* into `ef-cloth-hair-sim`.
- **Voicebox `24 kHz` WAV masters, the 13 OmniVoice non-verbal tags, `Stage3dAct` v1.0, and streaming chunk ceilings** remain authoritative in [`ASSET_AND_AUDIO_PIPELINE.md`](./ASSET_AND_AUDIO_PIPELINE.md) and [`STAGE3D_VTUBER_BRIDGE.md`](./STAGE3D_VTUBER_BRIDGE.md). This document adds the *audio stem-graph validator, loudness normalization budget, and commercial licensing cross-check*.
- **Core MTG/CR engine CLI & MCP tools (`8` tools)** remain authoritative in [`UNIVERSAL_MTG_ENGINE_AND_MCP.md`](./UNIVERSAL_MTG_ENGINE_AND_MCP.md). This document adds the *four asset/scene/script tools* (`validate_asset_manifest`, `inspect_scene`, `apply_scene_edit`, `validate_script_graph`).
- **Offline-by-default determinism:** Zero runtime network requests, zero shell string interpolation, repo-relative POSIX asset keys only, and strict Rust `edition = "2024"` with `[lints] workspace = true`.
- **Zero-GPU headless boundary:** `ef-asset-pipeline`, `ef-scene-studio`, the planned `ef-rig-anim`, `ef-cli`, and `ef-engine-mcp` exclude `bevy_render` and `wgpu` completely. Desktop rendering, interactive gizmos, and live viewport preview sit behind opt-in desktop features (see §5.3).

```mermaid
flowchart TB
    subgraph Authoring["Offline Pure-Rust Craft Suite (Wrapped via Typed Plans)"]
        CRAFT["materialcraft · texturecraft · figcraft · vectorcraft\nphotocraft · lightcraft · anicraft · effectcraft\nsoundcraft · loopcraft · cadcraft · fontcraft · bevy-mocap"]
    end

    subgraph Pipeline["ef-asset-pipeline (Headless Pure Rust — Zero GPU)"]
        BRIDGE["storytold_bridge\nStructured argv / JSON-RPC Plans\nSHA-256 Content-Addressed Outputs"]
        ATLAS["art_material\nPoT Shelf-Packer · KTX2/BC7/ASTC\nHosiery Sidecar & Guide Checksums"]
        RIGVAL["mesh_rig\nglTF/VRM 4-Bone Skinning,\nIBM, VRM Humanoid & LOD Checks"]
        AUDIO["audio_graph\nLoop Ranges · Boss-Phase Edges\nLUFS/dBTP & Commercial Gate"]
        MANIFEST["manifest\nAssetPipelineManifest\n& Unified Validator"]
    end

    subgraph Studio["Declarative Scene & Motion Layer (Headless Bevy 0.20.1)"]
        RETARGET["ef-rig-anim (Roadmap)\nHumanoid Bone Map · Scale\nRoot Motion · Quat Blend Trees"]
        SCENE["ef-scene-studio\nEfSceneDoc · Undo/Redo History\nSceneScriptGraph DAG · Plugin"]
    end

    subgraph Runtime["Existing Runtime & Tooling Crates"]
        CLOTH["ef-cloth-hair-sim\n(120 Hz XPBD + Optics)"]
        STAGE["ef-stage3d-core\n(Stage3dAct v1.0)"]
        VFX["ef-vfx-summon\n(Summon & Boss Audio)"]
        VRM["ef-vrm-stage\n(VRM Rig Driver)"]
        CLIMCP["ef-cli / ef-engine-mcp\n(+4 Asset/Scene/Script Tools)"]
    end

    CRAFT -. "offline CLI / MCP tool plans" .-> BRIDGE
    BRIDGE --> MANIFEST
    ATLAS --> MANIFEST
    RIGVAL --> MANIFEST
    AUDIO --> MANIFEST
    ATLAS --> CLOTH
    AUDIO --> STAGE
    AUDIO --> VFX
    RETARGET --> VRM
    RETARGET --> CLOTH
    MANIFEST --> SCENE
    SCENE --> CLIMCP
    MANIFEST --> CLIMCP
    STAGE --> SCENE
    VFX --> SCENE
```

---

## 1. Pure-Rust Craft Ecosystem Audit

Each candidate tool in the pure-Rust creative ecosystem is evaluated across four axes: **role in Elysian Fields**, **integration mode** (always routed offline through `ef-asset-pipeline::storytold_bridge` with zero shell string building), **determinism & licensing** (targeting permissive MIT/Apache-2.0 licenses and Rust `edition = "2024"` compatibility), and **adopt / extend / wrap verdict**.

> **Verdict definitions:**
> - **Wrap** — Keep as an external offline producer invoked exclusively through typed `ToolInvocationPlan` argv/JSON-RPC specs in `storytold_bridge`; never link its UI or runtime into game binaries.
> - **Adopt** — Reuse format conventions or headless libraries directly where licensing, `edition = "2024"` hygiene, and zero-GPU constraints align cleanly.
> - **Extend** — Wrap the upstream producer for authoring while filling missing Elysian Fields domain invariants natively inside workspace crates (`ef-asset-pipeline`, `ef-scene-studio`, or `ef-rig-anim`).

### 1.1 Ecosystem Matrix

| Tool & Audited Version | `CraftTool` Variant | Role in Elysian Fields | Integration Mode (`storytold_bridge`) | Determinism & Licensing Assessment | Verdict |
| --- | --- | --- | --- | --- | --- |
| **`materialcraft` `0.5.1`** | `MaterialCraft` | Procedural node-based PBR authoring (tabletop felt, Parlor Car brass, cardstock grain, hosiery macro weaves, foil masks) | Offline `CliArgs` / `McpToolCall` plan baking `albedo`, `orm`, `normal`, and mask maps + deterministic seed into content-addressed outputs | Permissive MIT/Apache-2.0 pure-Rust ecosystem; node graphs are seed-deterministic when fixed-precision parameters are pinned. Lacks Elysian Fields' Beer–Lambert/denier sidecar validation | **Extend** *(wrap baker + validate sidecars natively in `ef-asset-pipeline::art_material`)* |
| **`texturecraft` `0.7.4`** | `TextureCraft` | Tileable surface synthesis, wear/edge-scuff masks, triplanar detail noise, and card-back/sleeve pattern variations | Offline `CliArgs` / `McpToolCall` plan producing power-of-two raw tile inputs consumed by the native atlas packer | Permissive MIT/Apache-2.0 pure-Rust; deterministic seeded generation. Does not enforce Elysian Fields' PoT shelf packing, KTX2/BasisU metadata, or match-pool VRAM budgets | **Extend** *(wrap generator + pack/budget natively in `art_material`)* |
| **`figcraft` `0.21.0`** | `FigCraft` | Structured vector-and-layout authoring for card frames, deckbuilder chrome, HUD panels, shop badges, and responsive UI specs | Offline `CliArgs` / `McpToolCall` export of layered layout metadata and crisp slice rasters for `ef-arena-ux` / `ef-roguelike-ui` | Permissive MIT/Apache-2.0 pure-Rust; deterministic document trees suited for diffable VCS assets. Missing TCG frame-region bleed and MSDF/atlas slot metadata | **Wrap** *(offline UI/frame authoring; ingest slices into `art_material` atlas)* |
| **`vectorcraft` `0.8.0`** | `VectorCraft` | Crisp geometric artwork for Path sigils, Weakness Element badges, set Keyrune emblems, mana symbols, and decorative borders | Offline `CliArgs` / `McpToolCall` export of canonical normalized SVG/path intermediates ahead of MSDF compilation | Permissive MIT/Apache-2.0 pure-Rust; deterministic Bézier evaluation when curve flattening tolerance is pinned | **Wrap** *(canonical vector source feeding `fontcraft` / MSDF atlas)* |
| **`photocraft` `0.6.0`** | `PhotoCraft` | Non-destructive 2D card-art compositing, color-grading LUTs, rim-lighting paintovers, portrait cropping, and thumbnail exports | Offline `CliArgs` / `McpToolCall` batch recipe producing linear/sRGB tile masters prior to BC7/ASTC/KTX2 packaging | Permissive MIT/Apache-2.0 pure-Rust; reproducible when filter stack ordering and color-space transforms are locked | **Wrap** *(offline 2D art finishing; output validated by `art_material`)* |
| **`lightcraft` `0.5.0`** | `LightCraft` | Arena lighting mood presets, Parlor Car key/fill/rim rigs, IBL/HDR probe tuning, and Stage3D `lighting_mood` calibration | Offline `CliArgs` / `McpToolCall` export of declarative light-rig parameters ingested as `LightFixture` nodes in `EfSceneDoc` | Permissive MIT/Apache-2.0 pure-Rust; parameter exports are deterministic. Live path-traced GI validation stays in `bevy_solari 0.20.1` (`ef-game-app`) | **Extend** *(wrap authoring + store declarative rigs in `ef-scene-studio`)* |
| **`anicraft`** *(version unpinned)* | `AniCraft` | 2D skeletal/sprite motion cycles for card-frame foil shimmers, animated UI callouts, tutorial cursor coaches, and cut-in banners | Offline `CliArgs` / `McpToolCall` keyframe/clip export with explicit sample rate and loop-boundary flags | Version requires pinning prior to workspace promotion; verify MIT/Apache-2.0 license notice and `edition = "2024"` compatibility before adopting any crate directly | **Wrap** *(strictly offline CLI/MCP boundary; no direct Cargo dep)* |
| **`effectcraft` `0.7.0`** | `EffectCraft` | Flipbook particle textures, Weakness Break glass-shatter sprites, Ultimate shockwave ramps, and hologram noise sheets | Offline `CliArgs` / `McpToolCall` render of seeded sprite sheets / LUT strips consumed by `ef-vfx-summon` | Permissive MIT/Apache-2.0 pure-Rust; seeded noise export is deterministic. Runtime dissolve/Fresnel/chromatic passes stay in WGSL inside `ef-vfx-summon` | **Wrap** *(offline VFX texture/ramp producer; runtime shaders stay native)* |
| **`soundcraft` `0.4.0`** | `SoundCraft` | Foley/SFX synthesis (card deal, flip, shatter, parry, UI ticks), DSP filter beds, and dry stem cleanup before runtime encoding | Offline `CliArgs` / `McpToolCall` export of `48 kHz` SFX/music or `24 kHz` voice-companion PCM masters with explicit normalization targets | Permissive MIT/Apache-2.0 pure-Rust; offline DSP bounce is reproducible when PRNG seeds and sample rates are fixed. Lacks `Commercial` voice gate and boss-phase graph checks | **Extend** *(wrap DSP producer + validate stems/licenses natively in `audio_graph`)* |
| **`loopcraft`** *(version unpinned)* | `LoopCraft` | Bar-accurate musical loop slicing, boss-phase stem alignment, transition stinger authoring, and beat-grid metadata extraction | Offline `CliArgs` / `McpToolCall` export of frame-exact `loop_start_frame` / `loop_end_frame` and phase-edge descriptors | Version requires pinning prior to workspace promotion; audit MIT/Apache-2.0 license headers and `edition = "2024"` build health before any direct dependency | **Wrap** *(offline stem slicer; loop & transition graph verified by `audio_graph`)* |
| **`cadcraft` `0.4.0`** | `CadCraft` | Precision hard-surface tabletop props (bevelled dice, Commander life counters, mana tokens, Astral Express diorama pedestals, deck boxes) | Offline `CliArgs` / `McpToolCall` tessellation to glTF 2.0 static meshes with explicit chordal tolerance and `LOD0`–`LOD2` ceilings | Permissive MIT/Apache-2.0 pure-Rust; deterministic CSG/B-rep meshing under fixed tolerance. Requires triangle/UV/normal sanity check via `mesh_rig` | **Wrap** *(offline static prop generator; validated by `ef-asset-pipeline::mesh_rig`)* |
| **`fontcraft`** *(version unpinned)* | `FontCraft` | Typography subsetting, MSDF atlas generation for mana pips (`W/U/B/R/G/C/X`), Path icons, Weakness glyphs, and localized CJK/Latin UI fonts | Offline `CliArgs` / `McpToolCall` build of `512 × 512` MSDF atlas + glyph metric JSON (covering `< 250 KB` web target in [`ASSET_AND_AUDIO_PIPELINE.md`](./ASSET_AND_AUDIO_PIPELINE.md)) | Version requires pinning prior to workspace promotion; audit font-file redistribution licenses separately from tool MIT/Apache-2.0 code license | **Wrap** *(offline glyph/MSDF compiler; zero runtime font-tool dependency)* |
| **`bevy-mocap`** *(version unpinned)* | `BevyMocap` | Humanoid motion capture / pose estimation clip capture feeding character idle, battle entrance, Ultimate, and VTuber stage gestures | Offline `CliArgs` / `McpToolCall` recording export into canonical bone-track animation clips targeting the `ef-rig-anim` retargeter | Version requires pinning and Bevy `0.20.1` ABI alignment before any desktop plugin integration; keep capture strictly offline from headless CI and authoritative servers | **Extend** *(wrap capture export + retarget cleanly via native `ef-rig-anim`)* |

### 1.2 Why External Tools Never Enter the Headless Runtime Graph

1. **Dependency hygiene:** Every tool above may pull UI, image-codec, or audio-device transitive dependencies incompatible with zero-GPU CI and `wasm32-unknown-unknown` bundle caps.
2. **Version drift isolation:** Unpinned tools (`anicraft`, `loopcraft`, `fontcraft`, `bevy-mocap`) are quarantined behind typed `CraftJobRequest` schemas until their license notices, reproducible builds, and `edition = "2024"` alignment are verified.
3. **Domain invariants stay native:** None of the upstream tools natively enforce Elysian Fields' Beer–Lambert hosiery checks, VRM 4-bone skinning rules, PoT KTX2 atlas ceilings, `DistributionProfile::Commercial` voice blocking, or deterministic `SceneScriptGraph` DAG semantics.

---

## 2. The 5 Pipeline Gaps Filled Natively

To close the authoring-to-runtime gap without fragile Python/shell glue or proprietary DCC suites, Elysian Fields implements five focused pure-Rust subsystems directly in the workspace.

### 2.1 Gap 1 — Card Frame / Atlas / KTX2 Packer (`ef-asset-pipeline::art_material`)

- **Problem:** Procedural textures and composited card art arrive as heterogeneous tile sizes (`256²`–`1024²`), whereas the duel arena and `/elysianfields` `wasm32` build require deterministic, non-overlapping power-of-two atlas pages matching the ceilings in [`ASSET_AND_AUDIO_PIPELINE.md`](./ASSET_AND_AUDIO_PIPELINE.md) (`4096²` native BC7/ASTC, `2048²` web KTX2/BasisU).
- **Native solution:**
  - **Deterministic PoT shelf-packer (`pack_pot_atlas`):** Accepts `AtlasRectInput { id, width, height, padding }` entries and a `max_dim: u32` page ceiling. Sorts deterministically by **`height` descending, then `id` ascending (lexicographic)**, placing padded rectangles left-to-right across shelf rows and wrapping to minimal power-of-two `(atlas_width, atlas_height)` bounds.
  - **Zero-overlap & UV contract:** Emits `AtlasLayout` containing `AtlasPackedRect` positions, normalized UV rectangles computed without border bleeding (`padding` applied on all four sides), utilization ratio (`used_area / total_area`), and explicit failure (`AssetPipelineError`) when any padded tile or cumulative page exceeds `max_dim`.
  - **Compression & mipmap metadata (`CompressionFormat`):** Pairs each atlas page with target platform encoding profiles, mip-chain budgets, and anisotropy hints:

| Target Class | `CompressionFormat` Profile | Max Page Dim | Mipmap Budget | Expected Footprint (w/ full mips) |
| --- | --- | ---: | ---: | ---: |
| **Desktop Duel Art** | `Bc7Rgba` | `4096 × 4096` | `13` levels (`4096 → 1`) | `~21.3 MB` / page |
| **Apple / Mobile Duel Art** | `Astc4x4Rgba` | `4096 × 4096` | `13` levels | `~21.3 MB` / page |
| **Web `/elysianfields` Art** | `Ktx2BasisUastc` | `2048 × 2048` | `12` levels | `~5.5 MB` / page |
| **Shared Frames / UI Trim** | `Bc7Rgba` / `Ktx2BasisUastc` | `2048²` / `1024²` | `12` / `11` levels | `~5.3 MB` / `~1.3 MB` |
| **Normal / ORM Packed Maps** | `Bc5Unorm` / `Ktx2BasisUastc` | `2048²` / `1024²` | `12` / `11` levels | `~5.3 MB` / `~1.3 MB` |

- **Determinism guarantee:** Identical input sets (in any permutation order) produce byte-identical shelf coordinates, UVs, utilization ratio, and metadata manifests.

### 2.2 Gap 2 — Hair / Cloth / Hosiery Sidecar & Guide-Buffer Bridge (`ef-asset-pipeline::art_material` + `ef-cloth-hair-sim`)

- **Problem:** Generic glTF/PBR exporters have no native fields for knitted denier, Beer–Lambert extinction/thickness, Cosserat hair support zones, analytical diamond/hex fishnet SDF lattice frequencies, or ray-reconstruction demodulation guide-buffer contracts.
- **Native solution:**
  - **Typed material sidecars (`MaterialManifest`, `PbrChannelSpec`, `HosierySidecarSpec`):** Every hair, garment, or hosiery material ships a schema-validated JSON sidecar paired beside its texture channels and checked by `validate_material_manifest(...)`.
  - **Authoritative physics/optics alignment (zero equation drift):** Sidecar ranges mirror the canonical solver and shader contract in [`HAIR_CLOTH_HOSIERY_SPEC.md`](./HAIR_CLOTH_HOSIERY_SPEC.md) verbatim (and reuse `ef-cloth-hair-sim` definitions where shared):
    - **Denier & rest thickness:** Finite positive `denier` and rest thickness $L_0 > 0$, calibrated against the 7 canonical presets (`5D`–`80D`, fine/wide fishnets, lace/garter trim).
    - **Beer–Lambert bounds:** Non-negative finite extinction $\boldsymbol{\sigma}_t = (\sigma_{t,r}, \sigma_{t,g}, \sigma_{t,b}) \ge 0$, valid stretch clamps ($\lambda_{\min} = 0.45$, $\lambda_{\max} = 4.0$), and grazing epsilon guard ($\varepsilon \ge 0.01$, canonical `0.06`).
    - **Weave / anisotropic sheen:** Finite longitudinal/azimuthal roughness (`alpha_t`, `alpha_b` within `(0.0, 1.0]`), valid weave pitch, and non-zero stretch yield threshold.
    - **Mesh-strand & fishnet SDF parameters:** Valid `PatternKind` (`knit`, `diamond`, `hex`, `lace`), finite positive cell frequencies `(freq_u, freq_v)`, cord half-radius bounds matching $0 < r_c < 0.5$, and rest coverage $c_0 \in [0.0, 1.0]$.
    - **Guide-buffer checksums:** Carries deterministic digest checksums binding authored sidecars to the mandatory demodulation guide layout in [`PATH_TRACING_NEURAL_RENDERING.md`](./PATH_TRACING_NEURAL_RENDERING.md) (`color_noisy_diffuse`, `color_noisy_specular`, `primary_albedo_diffuse`, `specular_albedo_f0`, `normal_roughness`, `tangent_anisotropy_oct`, `hosiery_coverage_transmittance`, `motion_vectors_unjittered`, `disocclusion_mask`). Any mismatch fails validation before reaching `ef-cloth-hair-sim` or Tier 1–4 shaders.
  - **Arena pre-flight:** Sidecar strand/vertex counts are checked up front against `SimulationArenaBudget` caps (`Desktop RT` / `Desktop Raster` / `Mobile` / `Browser WebGPU`) so malformed assets never trigger runtime allocation or panic inside the `120 Hz` loop.

### 2.3 Gap 3 — glTF / VRM 4-Bone Skinning & Rig Validator (`ef-asset-pipeline::mesh_rig`)

- **Problem:** Exported character avatars, bosses, and CAD tabletop props frequently contain subtle rigging defects—zero-sum or unnormalized weights, NaN/degenerate inverse bind matrices, cyclic parent bones, out-of-range joint indices, missing VRM humanoid slots, or oversized triangle counts—that cause exploding vertices or GPU driver faults deep into runtime.
- **Native solution (`validate_mesh_rig`):** Pure-Rust validation over `GltfVrmAssetSpec` and `LodBudget` emitting a structured `MeshValidationReport`:
  1. **Max 4 bone influences:** Every `VertexSkinSample` packs fixed-size `joints: [u16; 4]` and `weights: [f32; 4]` arrays. Higher-influence rigs must be truncated and renormalized offline prior to ingestion.
  2. **Weight finiteness & normalization:** Every weight must be finite and non-negative (`w >= 0.0`). Active skinned vertices must satisfy $\left|\sum_{i=0}^{3} w_i - 1.0\right| \le 10^{-4}$.
  3. **Joint index validity:** Every non-zero-weight joint index (and referenced active slot) must be strictly `< bones.len()`.
  4. **Acyclic bone hierarchy:** All `BoneDef.parent_index` references must lie in-bounds and form a strict DAG/forest with zero self-loops or cycles (checked via deterministic color/topological traversal).
  5. **Inverse bind matrix (IBM) hygiene:** Every `[[f32; 4]; 4]` inverse bind matrix must have `16` finite entries and non-degenerate / non-zero norm (preventing singular skinning collapse and `NaN` normals).
  6. **Required VRM humanoid map:** Skinned humanoid rigs must map core `HumanoidSlot` entries without duplicate conflicting slot assignments, requiring at minimum: **`Hips`**, **`Spine`**, **`Head`**, **`LeftUpperLeg`**, and **`RightUpperLeg`** (plus optional full limb/finger/jaw mappings when present).
  7. **LOD & geometry budgets:** Enforces `LodBudget` ceilings aligned with [`ASSET_AND_AUDIO_PIPELINE.md`](./ASSET_AND_AUDIO_PIPELINE.md):

| Rig / Mesh Tier | Triangles (Native / `wasm32`) | Skeleton Bones | Material Bindings | Morph Targets (Active) |
| --- | ---: | ---: | ---: | ---: |
| **Card Mesh `LOD0` / `LOD1` / `LOD2`** | `320` / `120` / `24` | `0` (instanced) | `<= 2` | `0` |
| **Hero Rig (VRM 1.0)** | `<= 28,000` / `<= 14,000` | `<= 96` *(incl. spring bones)* | `<= 6` draw calls | `<= 16` / `<= 8` |
| **Boss / Elite Rig** | `<= 42,000` / `<= 20,000` | `<= 128` | `<= 8` draw calls | `<= 16` / `<= 8` |
| **Holographic Bust Fallback** | `<= 6,500` / `<= 3,500` | `<= 24` | `<= 2` draw calls | `<= 8` / `<= 4` |

### 2.4 Gap 4 — Pure-Rust 3D Humanoid Retargeter (`ef-rig-anim`, Roadmap Spec)

- **Status:** *Planned native workspace crate* (not yet provisioned in `Cargo.toml`; specified here as the architectural contract bridging `bevy-mocap` / authored glTF animation clips to `ef-vrm-stage` and `ef-cloth-hair-sim`).
- **Problem:** Source animation clips (from `bevy-mocap`, motion libraries, or distinct character archetypes) have mismatched bone naming conventions, rest-pose T/A-pose offsets, limb proportions, and root-motion conventions.
- **Planned architecture (pure Rust, zero `bevy_render`/`wgpu`, `edition = "2024"`):**
  1. **Typed bone-mapping table (`HumanoidRetargetMap`):** Maps source skeleton joints onto the canonical VRM 1.0 humanoid slot enum (reusing validated `HumanoidSlot` definitions from `ef-asset-pipeline::mesh_rig`), rejecting duplicate target slots and missing mandatory root/spine/head/leg bones at load time.
  2. **Rest-pose delta & proportion scaling:**
     - Computes per-joint local rest-orientation alignment quaternions ($q_{\text{bind,dst}}^{-1} \otimes q_{\text{bind,src}}$) so T-pose sources transfer cleanly onto A-pose VRM avatars without twisted clavicles or bowed knees.
     - Applies hip-height ratio scaling (`dst_hips_y / src_hips_y`) to root translations and optional IK foot-lock constraints so tall bosses and petite characters keep grounded contact during walk/idle/entrance clips.
  3. **Root-motion extraction:** Separates horizontal `(dx, dz)` + yaw delta from the `Hips` joint into a deterministic `RootMotionDelta` stream (configurable `KeepInPlace`, `ExtractXZAndYaw`, or `ExtractFull3D`) so gameplay transforms and camera shots remain authoritative while visuals never drift off tabletop slot anchors.
  4. **Quaternion blend trees:** Implements normalized shortest-hemisphere SLERP/NLERP (`dot(q0, q1) < 0` sign flip canonicalization) across layered pose graphs (`Idle ↔ CombatReady ↔ CastUltimate ↔ HitReact`, plus masked upper-body overlays for Stage3D gestures).
  5. **Downstream consumers:**
     - **`ef-vrm-stage`:** Receives final retargeted humanoid joint transforms combined with `VrmExpressionPose` blendshapes from `ef-stage3d-core`.
     - **`ef-cloth-hair-sim`:** Receives monotonic per-substep skeleton bone matrices to drive body contact SDF capsules and inertial wind/lag inputs inside the `120 Hz` XPBD solver.
- **Determinism & safety:** All outputs must remain finite, unit-norm (`|\|q\| - 1| <= 1e-5`), and free of heap allocation inside the pose-evaluation loop, enabling future `Kani`/`Miri` coverage consistent with [`PATH_TRACING_NEURAL_RENDERING.md`](./PATH_TRACING_NEURAL_RENDERING.md).

### 2.5 Gap 5 — Declarative Bevy `0.20.1` Scene Studio & Deterministic Scripting Graph (`ef-scene-studio`)

- **Problem:** Stage3D scenes, duel-arena dioramas, camera rigs, light fixtures, and boss-phase event choreography require a version-controlled, diff-friendly, machine-validatable document model with reversible editing and cycle-free scripting—usable *both* headlessly by CI/CLI/MCP tools and later inside an interactive desktop studio UI.
- **Core headless modules (zero `bevy_render`/`wgpu`):**

#### 2.5.1 `EfSceneDoc` Declarative Scene Document (`scene_doc.rs`)
- **Structure:** `EfSceneDoc { schema_version, scene_id, title, nodes: Vec<SceneNode>, script_graph: Option<SceneScriptGraph> }`.
- **Typed node kinds (`NodeKind`):** `StageRoot`, `TabletopProp`, `CharacterActor`, `CameraRig`, `LightFixture`, `VfxAnchor`, `AudioEmitter`, `TriggerVolume`.
- **Node payload (`SceneNode`):** Unique `id`, `name`, optional `parent_id`, `Transform3D` (`translation: [f32; 3]`, `rotation_xyzw: [f32; 4]`, `scale: [f32; 3]`), repo-relative `asset_ref`, `tags`, ordered `BTreeMap<String, PropertyValue>` (deterministic key ordering), and `VisibilityMode`.
- **Validation (`validate_scene_doc`):** Enforces unique node IDs, valid parent foreign keys, acyclic parent hierarchy, finite transforms, strictly positive scale axes, near-unit quaternion norm (`1.0 ± 1e-3`), and validates the embedded `script_graph` when present.
- **Deterministic digest (`compute_scene_digest`):** 64-bit FNV-1a hash over canonical serialized JSON (`BTreeMap`-ordered properties), matching the hash discipline used across `ef-qa-soak` and `ef-mtg-corpus`.

#### 2.5.2 Reversible Undo/Redo Command Stack (`history.rs`)
- **Declarative commands (`SceneEditCommand`):** `AddNode`, `RemoveNode`, `SetTransform`, `RenameNode`, `SetProperty`, `ReparentNode`, `SetVisibility` — all `Serialize` / `Deserialize` so edits travel identically over CLI, MCP (`apply_scene_edit`), and future GUI gizmos.
- **Transactional history (`SceneHistoryStack`):**
  - Preconditions are validated **before** mutating `EfSceneDoc` (zero partial state on invalid edit).
  - Records paired forward/inverse entries inside bounded `undo_stack` / `redo_stack` capped at `max_depth` (oldest entry pruned cleanly when exceeded).
  - Any new edit clears `redo_stack`. Repeated `undo` → `redo` cycles restore the exact pre-edit `compute_scene_digest`.

#### 2.5.3 Typed `SceneScriptGraph` DAG & Deterministic Evaluator (`scripting.rs`)
- **Strongly typed ports (`PortType`):** `Exec`, `Bool`, `Int`, `Float`, `Text`, `EntityId`, `Signal`.
- **Built-in node kinds (`ScriptNodeKind`):**
  - *Event entries:* `OnSceneEnter`, `OnTriggerEnter`, `OnBossPhase`, `OnDialogueBeat`.
  - *Logic & flow:* `BranchBool`, `CompareInt`, `DelayTicks`.
  - *Side-effect cues (emitted as typed data—never mutating GPU/audio directly):* `EmitStageCue`, `PlayAudioCue`, `SpawnVfxCue`, `SetFlag`, `SetVisibility`.
- **Static verification (`validate_script_graph`):**
  1. Unique script node IDs.
  2. Dangling node and port name checks on every `ScriptEdge`.
  3. Strict `PortType` compatibility between output and input ports.
  4. Single-source arity enforcement on non-`Exec` data inputs.
  5. **Cycle detection via Kahn's topological sort**, returning explicit sorted cycle node IDs on rejection.
- **Deterministic event execution (`evaluate_script_event`):**
  - Evaluates matching entry nodes against a typed `ScriptEvent` and persistent `ScriptEvalState` (`flags: BTreeMap<String, bool>`, `counters: BTreeMap<String, i64>`, `emitted_actions: Vec<EmittedAction>`).
  - Traverses edges in deterministic validated topological/edge order with bounded step limits (preventing runaway execution) and produces pure `EmittedAction` values routed downstream to `ef-stage3d-core`, `ef-vfx-summon`, and audio buses.

#### 2.5.4 Headless `SceneStudioPlugin` & Future Interactive Layer (`plugin.rs`)
- **Current headless plugin:** Registers Bevy `0.20.1` resources (`ActiveSceneDoc`, `ActiveSceneHistory`, `SceneScriptRuntime`) and a headless `Update` system draining queued `PendingScriptEvent` entries using minimal ECS features only (`std`, `async_executor`, `bevy_asset`, `bevy_color`, `bevy_state`).
- **Planned interactive desktop layer** *(opt-in desktop feature gate; never linked into CI/headless crates)*:
  - **Viewport gizmos:** Translate/rotate/scale manipulators emitting `SceneEditCommand::SetTransform` through the exact same `apply_edit` path so Undo/Redo and validation stay unified.
  - **Property inspector & outliner:** Reflects `EfSceneDoc` hierarchy, `PropertyValue` maps, and validation diagnostics inline with `AccessKit 0.24.1` keyboard parity.
  - **Asset & scene hot-reload:** Watches workspace-local asset manifests and `*.scene.json` files on disk, re-running `validate_scene_doc` + `validate_asset_manifest` before swapping live entities (keeping last known good scene on validation failure).

---

## 3. Audio Graph & Commercial Licensing Gate (`ef-asset-pipeline::audio_graph`)

Runtime audio masters (`24 kHz` dry Voicebox WAVs, 13 OmniVoice tags, `VocalFx` DSP buses, and boss-phase crossfade choreography) are specified in [`ASSET_AND_AUDIO_PIPELINE.md`](./ASSET_AND_AUDIO_PIPELINE.md) and [`STAGE3D_VTUBER_BRIDGE.md`](./STAGE3D_VTUBER_BRIDGE.md). `ef-asset-pipeline::audio_graph` enforces their **authoring-time stem graph invariants and normalization budgets** before packaging.

### 3.1 Stem Kinds, Loop Points & Boss-Phase Transition Graph

- **Typed stems (`StemKind`):** `MusicLoop`, `BossPhaseTransition`, `SfxOneShot`, `VoiceLine`, `AmbienceBed`.
- **Loop-range invariants (`validate_audio_graph`):**
  - Every `AudioStemSpec` must declare `sample_rate_hz > 0`, `channels > 0`, and `frame_count > 0`.
  - Looping stems (`MusicLoop`, `AmbienceBed`) require valid sample-exact loop bounds satisfying `loop_start_frame < loop_end_frame <= frame_count` (bar-boundary aligned for music stems).
  - Non-looping one-shots (`SfxOneShot`, `VoiceLine`, `BossPhaseTransition`) either omit loop points or carry validated sub-range markers strictly within `frame_count`.
- **Boss-phase transition edges (`BossPhaseTransitionEdge`):**
  - Every transition edge must reference existing source and destination stem IDs in the manifest (zero dangling cue IDs).
  - Transition stingers match the `SoundCueType::BossPhase` choreography consumed by `ef-vfx-summon::BossPhaseAudioDirector` (bar-synced crossfade or immediate transient stinger cut).

### 3.2 Sample-Rate & Loudness Normalization Budgets

| `StemKind` | Master Sample Rate | Channels | Integrated Loudness Target | Max True Peak (`peak_dbtp`) | Runtime Delivery Notes |
| --- | ---: | ---: | ---: | ---: | --- |
| **`VoiceLine`** | `24,000 Hz` *(canonical dry master)* | Mono (`1`) | `-16.0 LUFS` *(±1.0 LU)* | `<= -1.5 dBTP` | Matches Voicebox 24 kHz WAV master; `VocalFx` applied post-decode |
| **`MusicLoop`** | `48,000 Hz` | Stereo (`2`) | `-14.0 LUFS` *(±1.5 LU)* | `<= -1.0 dBTP` | Sidechain ducked `-6` to `-10 dB` under active dialogue |
| **`BossPhaseTransition`** | `48,000 Hz` | Stereo (`2`) | `-13.5 LUFS` *(±1.5 LU)* | `<= -1.0 dBTP` | Stinger transient headroom protects peak limiter on phase slam |
| **`AmbienceBed`** | `48,000 Hz` *(or `24,000 Hz` web)* | Stereo (`2`) | `-24.0 LUFS` *(±2.0 LU)* | `<= -3.0 dBTP` | Low crest room bed; crossfades smoothly across `StageZone` shifts |
| **`SfxOneShot`** | `48,000 Hz` | Mono / Stereo | `-12.0` to `-18.0 LUFS` *(role-tuned)* | `<= -1.0 dBTP` | High-transient Weakness Break / shatter cues retain crisp attack |

### 3.3 Fail-Closed Commercial Voice & Stem Licensing Gate

Aligned with `ef-stage3d-core::DistributionProfile` (see [`STAGE3D_VTUBER_BRIDGE.md`](./STAGE3D_VTUBER_BRIDGE.md) §4.2):

- **`DistributionProfile::NonCommercial`:** Allows wiki-cloned voice stems (`cloned_voice: true`) and personal/non-commercial music stems when explicitly tagged.
- **`DistributionProfile::Commercial` (fail-closed):**
  - `validate_audio_graph` rejects **any** `AudioStemSpec` with `cloned_voice == true` unless a valid non-cloned `fallback_voice_id` replacement policy is explicitly bound and passes license verification.
  - Restricted stems without a verified commercial `license_tag` or approved fallback block bundle emission immediately—never silently shipping unlicensed audio into a commercial build.
  - Every character voice manifest retains its Apache-compatible designed-voice prompt and narrator fallback UUID contract defined in [`ASSET_AND_AUDIO_PIPELINE.md`](./ASSET_AND_AUDIO_PIPELINE.md) §5.4.

---

## 4. Typed CLI/MCP Invocation Contract (`storytold_bridge.rs`)

All invocations of external pure-Rust Craft tools and internal pipeline/studio validators follow a **zero-shell, content-addressed, offline-only** contract.

### 4.1 Zero-Shell `ToolInvocationPlan` Contract

`ef-asset-pipeline::storytold_bridge::build_craft_plan(&CraftJobRequest)` produces a typed, serializable `ToolInvocationPlan`:

```rust
pub enum InvocationMode {
    CliArgs,
    McpToolCall,
}

pub struct ArtifactOutputSpec {
    pub logical_path: String,        // repo-relative POSIX key, no ".." or leading "/"
    pub sha256_hex: Option<String>,  // pinned digest for reproducibility verification
    pub media_type: String,
}

pub struct ToolInvocationPlan {
    pub tool: CraftTool,
    pub mode: InvocationMode,
    pub program: String,             // fixed executable token, never user-interpolated shell cmd
    pub args: Vec<String>,           // structured argv elements (zero shell parsing)
    pub mcp_method: String,          // JSON-RPC 2.0 method name when mode == McpToolCall
    pub mcp_params: serde_json::Value,
    pub expected_outputs: Vec<ArtifactOutputSpec>,
    pub deterministic_seed: u64,
    pub offline_only: bool,          // enforced true for all pipeline runs
}
```

**Hard safety & reproducibility invariants:**
1. **Zero shell execution & zero string interpolation:** `storytold_bridge` **never** spawns `sh -c`, `cmd /C`, or interpolates filenames/flags into a single command string. `CliArgs` passes discrete `args: Vec<String>` tokens directly to an OS `Command::args` runner; `McpToolCall` passes typed `serde_json::Value` over stdio JSON-RPC 2.0.
2. **Strict path & control-char rejection:** Logical relative keys reject empty strings, leading `/`, Windows drive prefixes, backslashes, `..` traversal segments, null bytes (`\0`), newlines/control characters, and shell metacharacters.
3. **SHA-256 content-addressed artifact outputs:** Every produced artifact is keyed and verified by SHA-256 hex digest. Repeated offline runs with identical `(tool, inputs, deterministic_seed)` must match expected digests byte-for-byte.
4. **Offline-only flag:** Plans generated with `offline_only == false` are rejected for deterministic build/CI pipelines.

### 4.2 Integration with `ef-cli` & `ef-engine-mcp`

Extending the `8` headless MTG/CR engine tools defined in [`UNIVERSAL_MTG_ENGINE_AND_MCP.md`](./UNIVERSAL_MTG_ENGINE_AND_MCP.md) §4.1, asset tooling and Scene Studio expose **`4` additional typed tools** over the exact same stdio NDJSON JSON-RPC 2.0 framing (`stderr` for diagnostics only, zero `stdout` pollution):

| # | Tool Name | CLI Subcommand | Purpose | Primary Crate |
| --- | --- | --- | --- | --- |
| 9 | `validate_asset_manifest` | `ef-cli asset validate <manifest.json> [--profile commercial\|non-commercial]` | Runs full mesh/rig 4-bone validation, PoT atlas packing, PBR/hosiery sidecar & guide-checksum verification, audio stem loop/loudness/licensing gate, and Craft-plan safety checks | `ef-asset-pipeline` |
| 10 | `inspect_scene` | `ef-cli scene inspect <scene.json>` | Validates an `EfSceneDoc`, reports hierarchy stats, embedded `SceneScriptGraph` summary, dangling/cycle/quaternion diagnostics, and deterministic FNV-1a `scene_digest` | `ef-scene-studio` |
| 11 | `apply_scene_edit` | `ef-cli scene edit <scene.json> <command.json> [--dry-run]` | Validates and applies a typed `SceneEditCommand` (or undo/redo step) through `SceneHistoryStack`, returning the updated `EfSceneDoc`, inverse entry, and new `scene_digest` | `ef-scene-studio` |
| 12 | `validate_script_graph` | `ef-cli script validate <graph_or_scene.json>` | Runs port-type compatibility, single-source data-input arity, dangling edge, and Kahn topological cycle checks on a `SceneScriptGraph`, emitting structured node/edge diagnostics | `ef-scene-studio` |

#### Input & Output Schemas (JSON-RPC 2.0 `tools/call`)

```json
// 9. validate_asset_manifest
// input:  { "manifest_json": "{...}", "distribution_profile": "commercial" }
// output: { "valid": true, "mesh_ok": true, "atlas_ok": true, "materials_ok": true, "audio_ok": true, "plans_ok": true, "errors": [] }

// 10. inspect_scene
// input:  { "scene_json": "{...}" }
// output: { "valid": true, "scene_id": "hss_parlor_car", "node_count": 18, "has_script_graph": true, "scene_digest": "f1e2d3c4b5a69788", "errors": [] }

// 11. apply_scene_edit
// input:  { "scene_json": "{...}", "command": { "kind": "set_transform", "node_id": "cam_main", "transform": { ... } }, "dry_run": false }
// output: { "applied": true, "scene_digest_before": "f1e2d3c4b5a69788", "scene_digest_after": "0a1b2c3d4e5f6071", "inverse_command": { ... }, "scene_json": "{...}" }

// 12. validate_script_graph
// input:  { "script_graph_json": "{...}" }
// output: { "valid": true, "node_count": 9, "edge_count": 11, "topological_order": ["on_boss_phase", "cmp_phase", "play_cue"], "cycle_nodes": [], "errors": [] }
```

- **Error semantics:** Validation rejections (bad quaternion, skinning weight drift, loop range inversion, `Commercial` voice violation, script cycle, path traversal) return structured tool results with typed error variants rather than transport-level crashes. Standard JSON-RPC error codes (`-32700`..`-32603`) stay reserved for malformed framing or unknown methods.

---

## 5. Headless CI Verification & Performance Budgets

### 5.1 Offline Validation Gates & Deterministic Hash Checks

All asset pipeline and Scene Studio gates run strictly offline on the host CPU toolchain with zero GPU drivers, zero audio devices, and zero network access:

| Gate | Command / Harness | Pass Criterion | Determinism Check |
| --- | --- | --- | --- |
| **Formatting & lints** | `cargo fmt -p ef-asset-pipeline -p ef-scene-studio -- --check && cargo clippy -p ef-asset-pipeline -p ef-scene-studio --all-targets --offline -- -D warnings` | Zero formatting diffs, zero clippy warnings (incl. workspace lints `fn_params_excessive_bools`, `struct_excessive_bools`, `map_err_ignore`, `unused_result_ok`, `disallowed_methods`) | Reproducible toolchain check |
| **Unit & integration suite** | `cargo test -p ef-asset-pipeline -p ef-scene-studio --offline` | All mesh/rig, atlas, sidecar, audio gate, `storytold_bridge`, `EfSceneDoc`, Undo/Redo, `SceneScriptGraph`, and headless `SceneStudioPlugin` tests pass | Repeated runs produce identical digests |
| **Atlas determinism check** | Permuted `AtlasRectInput` batch packed via `pack_pot_atlas` | Zero overlap, minimal PoT dimensions, identical coordinates & UVs across input permutations | Exact JSON / SHA-256 parity |
| **Scene & Undo/Redo hash check** | `apply_edit` → `undo` → `redo` sequence in `ef-scene-studio` | Restores exact `compute_scene_digest` (64-bit FNV-1a) after unwind and replay | Exact 16-hex-digit digest match |
| **Commercial fail-closed check** | `validate_asset_manifest` under `DistributionProfile::Commercial` | Rejects any `cloned_voice: true` stem lacking an approved non-cloned fallback | Blocking error count `>= 1` on restricted fixture |
| **Boundary purity check** | `ef-boundaries` / dependency tree audit | Zero `bevy_render` or `wgpu` edges inside headless pipeline, studio, CLI, or MCP crates | Static Cargo graph check |

### 5.2 Asset & Tooling Performance Budgets

Aligned with the CI envelopes in [`UNIVERSAL_MTG_ENGINE_AND_MCP.md`](./UNIVERSAL_MTG_ENGINE_AND_MCP.md) and [`PATH_TRACING_NEURAL_RENDERING.md`](./PATH_TRACING_NEURAL_RENDERING.md):

| Workload | Target Budget | Hard CI Cap | Key Ceiling / Constraint |
| --- | ---: | ---: | --- |
| **PoT atlas pack (`256` card tiles)** | `<= 2 ms` | `10 ms` | Zero overlap; `<= 4096²` native / `<= 2048²` web |
| **glTF/VRM rig validation (`28k` tris, `96` bones)** | `<= 5 ms` | `20 ms` | Weight sum `1.0 ± 1e-4`, acyclic bones, finite IBMs |
| **Hosiery/PBR sidecar & guide checksum pass** | `<= 1 ms` | `5 ms` | Zero `NaN`/`Inf`, arena count `<= SimulationArenaBudget` |
| **Audio stem graph + license audit (`64` stems)** | `<= 2 ms` | `10 ms` | Valid loop bounds, LUFS/dBTP bounds, fail-closed `Commercial` |
| **`EfSceneDoc` validation + FNV-1a digest (`256` nodes)** | `<= 3 ms` | `15 ms` | Acyclic parent tree, unit quat `1.0 ± 1e-3` |
| **`SceneScriptGraph` Kahn sort + event eval (`128` nodes)** | `<= 1 ms` | `5 ms` | Bounded step execution, zero cycle hangs |
| **Headless `SceneStudioPlugin` tick (1 event batch)** | `<= 0.5 ms` | `2 ms` | Zero GPU/window initialization |
| **Active-duel texture VRAM ceiling** | `<= 192 MB` native | `<= 64 MB` `wasm32` | Mirrors [`ASSET_AND_AUDIO_PIPELINE.md`](./ASSET_AND_AUDIO_PIPELINE.md) §2.2 |
| **Browser `/elysianfields` working set** | `<= 256 MB` total | `<= 8.0 MB` Tier 0 shell | Mirrors [`ASSET_AND_AUDIO_PIPELINE.md`](./ASSET_AND_AUDIO_PIPELINE.md) §7 |

### 5.3 Bevy `0.20.1` Headless vs. Desktop Split

Keeping headless validation and CI crates free of graphics backends guarantees sub-second test cycles on CPU-only runners and clean `wasm32` portability:

| Layer | Crates | Bevy `0.20.1` Feature Profile | Excluded Dependencies |
| --- | --- | --- | --- |
| **Pure-Rust Asset Pipeline** | `ef-asset-pipeline`, planned `ef-rig-anim` | *None* (zero `bevy` dependency; pure Rust + `serde` / `serde_json` / `thiserror`) | `bevy_render`, `wgpu`, windowing, audio backends, HTTP |
| **Headless Scene Studio & CLI/MCP** | `ef-scene-studio`, `ef-cli`, `ef-engine-mcp` | `bevy` with `default-features = false`, minimal headless features only (`std`, `async_executor`, `bevy_asset`, `bevy_color`, `bevy_state`) | `bevy_render`, `wgpu`, `bevy_winit`, audio backends, HTTP |
| **Desktop Interactive Studio & Game Client** | `ef-game-app` *(feature `native-window`)* + future interactive studio crate | Full presentation stack (`bevy_solari 0.20.1` Tier 1+, `avian3d 0.8.0`, `AccessKit 0.24.1`, gizmos/inspector/hot-reload) | Never depended on by any headless pipeline or rules crate |

- **One-way dependency rule:** Desktop studio/app crates consume validated `AssetPipelineManifest`, `EfSceneDoc`, and `SceneScriptGraph` artifacts *downward* from headless crates; headless crates never branch on render tier, OS window handles, or active GPU vendor SDKs.
