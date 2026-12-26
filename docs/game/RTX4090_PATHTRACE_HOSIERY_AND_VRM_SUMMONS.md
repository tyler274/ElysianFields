# RTX 4090 Path-Traced Tabletop, Hosiery Optics II, Upscaler Bridge, and VRM Summons

Architecture guide, module map, determinism guarantees, and offline verification contract uniting the G43 rendering and character-summon stack:

- **RTX 4090 Scenes 9 & 10 Path-Traced Tabletop & Hosiery Optics II** ([`ef-gpu-pathtrace-tabletop`](../../crates/ef-gpu-pathtrace-tabletop/src/lib.rs)) — live `wgpu 30.0.2` compute path tracing for beveled foil collectible cards and anisotropic sheer/fishnet hosiery optics II over denier sweeps, backed by strict `naga 30.0.2`-validated core WGSL compute shaders in [`ef-shader-lab`](../../crates/ef-shader-lab/src/lib.rs).
- **Upscaler & Frame-Generation Bridge** ([`ef-upscaler-framegen-bridge`](../../crates/ef-upscaler-framegen-bridge/src/lib.rs)) — vendor-agnostic capability negotiation across `Native`, `Dlss`, `DlssRayReconstruction`, `Xess`, `Fsr`, `MetalFx`, and `WasmTemporal`, deterministic Halton (2, 3) sub-pixel jitter sequences, hosiery reactive-mask protection, G32 Solari ReSTIR-off-by-default enforcement, and frame-generation VRAM/latency budgets.
- **VRM Summon Rig, Spring-Bone & Hosiery/Foil Material Bridge** ([`ef-vrm-summon-rig-bridge`](../../crates/ef-vrm-summon-rig-bridge/src/lib.rs)) — humanoid VRM summon binding descriptors, spring-bone chain validation and collider capsule export to `ef-cloth-hair-sim`, card-to-tabletop spawn transforms with scale/bounds clamping, `0 ms` tactical-skip enforcement, sheer/fishnet hosiery and card-foil ray-rule material tables, and synchronized `entry -> idle -> attack -> dismiss` choreography bridging `ef-vfx-timeline` and Stage3D actor slots.

Related specifications:

- [PATH_TRACING_NEURAL_RENDERING.md](PATH_TRACING_NEURAL_RENDERING.md)
- [HAIR_CLOTH_HOSIERY_SPEC.md](HAIR_CLOTH_HOSIERY_SPEC.md)
- [NEURAL_RENDERING_FRONTIER_2026.md](NEURAL_RENDERING_FRONTIER_2026.md)
- [SOLARI_020_LIGHTING_AND_PSR.md](SOLARI_020_LIGHTING_AND_PSR.md)
- [STAGE3D_VTUBER_BRIDGE.md](STAGE3D_VTUBER_BRIDGE.md)
- [AUDIO_VFX_CHOREOGRAPHY.md](AUDIO_VFX_CHOREOGRAPHY.md)
- [BEVY_3D_TABLETOP_RUNTIME.md](BEVY_3D_TABLETOP_RUNTIME.md)
- [VIRTUAL_GEOMETRY_AND_ASSET_STREAMING.md](VIRTUAL_GEOMETRY_AND_ASSET_STREAMING.md)

---

## 1. End-to-End G43 Architecture

All three G43 crates enforce `#![forbid(unsafe_code)]`, add zero new external dependencies, and run 100% offline. Both `ef-upscaler-framegen-bridge` and `ef-vrm-summon-rig-bridge` compile cleanly to `wasm32-unknown-unknown`.

```mermaid
flowchart LR
    subgraph SHADERS["ef-shader-lab (Core WGSL / naga 30.0.2)"]
        S_TAB["tabletop_card_pathtrace.wgsl\n(Scene 9: Foil, Bevel,\nArea Light, Clearcoat)"]
        S_HOS["hosiery_fishnet_optics_ii.wgsl\n(Scene 10: Denier Sweep,\nDiffraction, Alpha-Mask)"]
    end

    subgraph PT["ef-gpu-pathtrace-tabletop (G43.1)"]
        PT_LIB["Live wgpu 30.0.2 Compute\nScenes 9 & 10 + CPU Fallback\n& Arena Leak Verification"]
    end

    subgraph UP["ef-upscaler-framegen-bridge (G43.2)"]
        UP_BACK["backend.rs\n(7 Backends, 5 Presets,\nFail-Closed Fallback)"]
        UP_JIT["jitter.rs\n(Halton 2,3 Jitter,\nHosiery Reactive Masks)"]
        UP_FG["framegen.rs\n(Motion Vectors, Latency Cap,\nUI Bypass & VRAM Budget)"]
        UP_REP["report.rs\n(Showcase & JSON)"]
    end

    subgraph VRM["ef-vrm-summon-rig-bridge (G43.3)"]
        VRM_RIG["rig.rs\n(Humanoid Binding, Spring Bones,\nSpawn Clamp, 0 ms Skip)"]
        VRM_MAT["material.rs\n(7 Hosiery Presets, 4 Foil Tiers,\nRay Rules & Roughness Clamp)"]
        VRM_TL["timeline.rs\n(Entry/Idle/Attack/Dismiss\nStage3D Actor Choreography)"]
        VRM_REP["report.rs\n(Showcase & JSON)"]
    end

    subgraph FOUND["Upstream Engine Crates"]
        F_PT["ef-render-pathtrace"]
        F_SOL["ef-solari-lighting"]
        F_ARENA["ef-gpu-arena-verifier"]
        F_DIFF["ef-diff-render"]
        F_CLOTH["ef-cloth-hair-sim"]
        F_RIG["ef-rig-anim"]
        F_STAGE["ef-vrm-stage"]
        F_VFX["ef-vfx-summon"]
        F_TL["ef-vfx-timeline"]
    end

    S_TAB --> PT_LIB
    S_HOS --> PT_LIB
    F_PT --> PT_LIB
    F_SOL --> PT_LIB
    F_ARENA --> PT_LIB
    F_DIFF --> PT_LIB
    F_CLOTH --> PT_LIB

    UP_BACK --> UP_JIT
    UP_JIT --> UP_FG
    UP_FG --> UP_REP
    VRM_MAT -. "reactive_mask_protected" .-> UP_JIT

    F_RIG --> VRM_RIG
    F_CLOTH --> VRM_RIG
    F_CLOTH --> VRM_MAT
    F_STAGE --> VRM_RIG
    F_STAGE --> VRM_TL
    F_VFX --> VRM_TL
    F_TL --> VRM_TL
    VRM_RIG --> VRM_REP
    VRM_MAT --> VRM_REP
    VRM_TL --> VRM_REP
    VRM_MAT -. "ray rules & denier params" .-> S_HOS
    VRM_MAT -. "foil & clearcoat params" .-> S_TAB
```

---

## 2. RTX 4090 Scenes 9 & 10 Path-Traced Tabletop & Hosiery Optics II (`ef-gpu-pathtrace-tabletop`)

[`ef-gpu-pathtrace-tabletop`](../../crates/ef-gpu-pathtrace-tabletop/src/lib.rs) (manifest: [`Cargo.toml`](../../crates/ef-gpu-pathtrace-tabletop/Cargo.toml)) executes two new core-WGSL compute shaders registered alongside the existing shader catalog in [`ef-shader-lab`](../../crates/ef-shader-lab/src/catalog.rs):

| Shader Asset | Scene | Core Physical Model |
| --- | --- | --- |
| [`tabletop_card_pathtrace.wgsl`](../../crates/ef-shader-lab/assets/shaders/tabletop_card_pathtrace.wgsl) | **Scene 9** | Tabletop collectible cards (`matte`, `holo`, `gold_foil`) with beveled edges, soft area light sampling, Fresnel clearcoat bounce, and explicit finite/NaN clamping (`clamp_rgb_finite`, `safe_finite`) |
| [`hosiery_fishnet_optics_ii.wgsl`](../../crates/ef-shader-lab/assets/shaders/hosiery_fishnet_optics_ii.wgsl) | **Scene 10** | Anisotropic micro-mesh fishnet and sheer denier sweep (`denier_min..denier_max`), Fresnel transmission, subsurface sheen, thread diffraction lobe, Moire filter strength, alpha-masked specular rule, and explicit finite/NaN clamping |

### Operational Guarantees

- **Strict core WGSL portability**: Both shaders omit optional WGSL `enable` extensions so `naga 30.0.2` compiles them cleanly across WGSL, SPIR-V, and MSL backends.
- **Hardware & CI parity**: Live `wgpu 30.0.2` dispatch runs on RTX 4090 hardware with explicit CPU reference parity checks, `0` NaN outputs, and `0` leaked arena bytes verified through [`ef-gpu-arena-verifier`](../../crates/ef-gpu-arena-verifier/src/lib.rs); headless GPU-less environments fall back gracefully via `skipped_no_adapter`.

---

## 3. Upscaler & Frame-Generation Bridge (`ef-upscaler-framegen-bridge`)

[`ef-upscaler-framegen-bridge`](../../crates/ef-upscaler-framegen-bridge/src/lib.rs) provides deterministic, vendor-agnostic planning for temporal upscaling, ray reconstruction, and frame generation without binding to proprietary SDKs:

| Module | Responsibility |
| --- | --- |
| [`src/error.rs`](../../crates/ef-upscaler-framegen-bridge/src/error.rs) | Typed `UpscalerError` diagnostics |
| [`src/backend.rs`](../../crates/ef-upscaler-framegen-bridge/src/backend.rs) | `UpscalerBackend` (`Native`, `Dlss`, `DlssRayReconstruction`, `Xess`, `Fsr`, `MetalFx`, `WasmTemporal`), `QualityPreset` (5 presets), capability negotiation matrix, and fail-closed fallback |
| [`src/jitter.rs`](../../crates/ef-upscaler-framegen-bridge/src/jitter.rs) | Deterministic Halton (2, 3) sub-pixel jitter sequence, `ReactiveMaskFlags` protecting sheer/fishnet hosiery edges, and `RestirUpscalerPolicy` keeping ReSTIR off by default under DLSS-RR per G32 Solari rules |
| [`src/framegen.rs`](../../crates/ef-upscaler-framegen-bridge/src/framegen.rs) | `FrameGenPlan`, motion-vector/optical-flow requirement audits, Reflex-style latency cap, strict UI-bypass exclusion, and VRAM budget enforcement |
| [`src/report.rs`](../../crates/ef-upscaler-framegen-bridge/src/report.rs) | `UpscalerFramegenReport`, `run_upscaler_framegen_showcase()`, and `run_upscaler_framegen_showcase_json()` |

---

## 4. VRM Summon Rig, Spring-Bone & Material Bridge (`ef-vrm-summon-rig-bridge`)

[`ef-vrm-summon-rig-bridge`](../../crates/ef-vrm-summon-rig-bridge/src/lib.rs) connects Stage3D performers, humanoid skeletons, secondary physics, hosiery/foil optics, and synchronized VFX timelines directly onto Bevy 0.20 tabletop cards:

| Module | Responsibility |
| --- | --- |
| [`src/error.rs`](../../crates/ef-vrm-summon-rig-bridge/src/error.rs) | Typed `VrmSummonError` and `Result` alias |
| [`src/rig.rs`](../../crates/ef-vrm-summon-rig-bridge/src/rig.rs) | `VrmSummonBinding`, `StageSlot` (mirroring `ef-vrm-stage` zone coordinates), `SpringBoneChain` validation (`<= 16` nodes/chain, `<= 96` total nodes), collider capsule export to [`ef-cloth-hair-sim`](../../crates/ef-cloth-hair-sim/src/lib.rs), `CardToTabletopTransform` clamping (`[0.08, 1.60]` uniform scale, tabletop extents), and hard `0 ms` skip-animation enforcement |
| [`src/material.rs`](../../crates/ef-vrm-summon-rig-bridge/src/material.rs) | `SummonMaterialTable` covering all 7 `HosieryPreset`s and 4 `FoilFinish` tiers (`MatteCardstock`, `SatinSpotFoil`, `PrismaticEtchedFoil`, `StarlightHolographic`), `RayRule::{Opaque, AlphaMasked, Transmissive}`, `clamp_anisotropic_roughness` (`[0.04, 0.96]`), reactive-mask flags, and NaN/Inf-free validation |
| [`src/timeline.rs`](../../crates/ef-vrm-summon-rig-bridge/src/timeline.rs) | `SummonBeatKind::{Entry, Idle, Attack, Dismiss}`, `SummonChoreographyPlan`, digest validation, and deterministic playback stepping via [`ef-vfx-timeline`](../../crates/ef-vfx-timeline/src/lib.rs) and [`ef-vfx-summon`](../../crates/ef-vfx-summon/src/lib.rs) |
| [`src/report.rs`](../../crates/ef-vrm-summon-rig-bridge/src/report.rs) | `VrmSummonRigReport`, `SHOWCASE_SEED`, `try_run_vrm_summon_rig_showcase()`, `run_vrm_summon_rig_showcase()`, and `run_vrm_summon_rig_showcase_json()` |

### Key Invariants

- **Spring-bone & collider safety**: Every `SpringBoneChain` must anchor to a bone present in the bound [`HumanoidSkeleton`](../../crates/ef-rig-anim/src/skeleton.rs), use finite offsets and non-negative hit radii, stay within per-chain (`16`) and per-actor (`96`) node caps, and simulate cleanly through `ef-cloth-hair-sim::HairSolver` against exported bone capsules.
- **Card-to-tabletop clamping**: Spawn transforms reject `NaN`/`Inf` positions, yaw angles, and scales, clamp world coordinates inside `[-6.0, 6.0] x [0.0, 4.5] x [-4.0, 4.0]`, and clamp uniform scale inside `[0.08, 1.60]`.
- **Ray-rule coupling**: Continuous solid-weave hosiery presets (`Denier5UltraSheer`, `Denier15SheerSilk`, `Denier40SemiOpaque`, `Denier80MatteTights`) enforce `RayRule::Transmissive`; open-lattice presets (`FishnetFine`, `FishnetWide`, `LaceGarterTrim`) enforce `RayRule::AlphaMasked { preserve_specular_sheen: true, .. }`. Every entry enables `reactive_mask_protected` so upscalers preserve fine weave edges.
- **Competitive skip guarantee**: `enforce_skip_pace` and `resolve_entry_duration_ms` fail closed if any `AnimationPaceMode::InstantTacticalSkip` timeline reports a non-zero `blocking_duration_ms` or `total_duration_ms`.

---

## 5. Offline Verification Contract

All G43 validation runs 100% offline with `CARGO_NET_OFFLINE=true`:

```bash
cargo fmt -p ef-vrm-summon-rig-bridge -- --check
cargo clippy -p ef-vrm-summon-rig-bridge --all-targets --offline -- -D warnings
cargo clippy -p ef-vrm-summon-rig-bridge --target wasm32-unknown-unknown --offline -- -D warnings
cargo test --offline -p ef-vrm-summon-rig-bridge
```

Integration test suite [`tests/vrm_summon_rig_tests.rs`](../../crates/ef-vrm-summon-rig-bridge/tests/vrm_summon_rig_tests.rs) verifies spring-bone validation, hair-solver capsule integration, spawn transform clamping, `0 ms` skip-animation guarantees across all 5 choreography kinds, hosiery/foil ray-rule invariants, denier transmittance monotonicity, choreography playback ordering, digest tamper rejection, showcase determinism, and JSON round-trip equality.
