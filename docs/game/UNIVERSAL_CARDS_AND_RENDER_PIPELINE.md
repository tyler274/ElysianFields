# Universal Card Rules Factory, Multi-Platform Viewport Render Graph & Extended QA Corpus

Authoritative architecture specification uniting universal card compilation (`ef-mtg-card-factory`), multi-platform headless frame-graph planning (`ef-render-viewport-plan`), hardware path-tracing contracts (`ef-render-pathtrace`), 120 Hz secondary motion and hosiery optics (`ef-cloth-hair-sim`), humanoid rigging (`ef-rig-anim`), differential rendering verification (`ef-diff-render`), and extended scenario corpus tracking (`ef-qa-corpus-extended`).

Companion specs: [`ARCHITECTURE.md`](./ARCHITECTURE.md) · [`PATH_TRACING_NEURAL_RENDERING.md`](./PATH_TRACING_NEURAL_RENDERING.md) · [`HAIR_CLOTH_HOSIERY_SPEC.md`](./HAIR_CLOTH_HOSIERY_SPEC.md) · [`DIFFERENTIAL_TESTING_FRAMEWORK.md`](./DIFFERENTIAL_TESTING_FRAMEWORK.md) · [`BEVY_3D_TABLETOP_RUNTIME.md`](./BEVY_3D_TABLETOP_RUNTIME.md).

---

## 1. End-to-End Subsystem Architecture

All seven subsystems operate deterministically in pure, headless Rust with zero GPU backend initialization required for planning, verification, or CI soak runs.

| Crate | Responsibility | Key Contracts |
| --- | --- | --- |
| `ef-mtg-card-factory` | Unified card rules compiler & outlier worklist | 12 `MechanicBindingKind` families, CR citations, generated Rust test skeletons, priority-sorted `OutlierTask` queue |
| `ef-render-viewport-plan` | Multi-platform viewport frame-graph planner & hosiery optical pass spec | `PlatformRenderTarget`, 10-stage `RenderPassKind` DAG, `validate_pass_dag`, `HosieryPassSpec` energy/anti-moiré gates |
| `ef-render-pathtrace` | Tier selection, upscaler traits, ReSTIR/NRC models, budget auditor | `select_render_tier`, `audit_frame_budget`, `TargetProfile`, `UpscalerBackendKind` |
| `ef-cloth-hair-sim` | 120 Hz XPBD hair, panel cloth, and hosiery optical simulation | `evaluate_hosiery_transmittance`, `evaluate_fishnet_coverage`, `validate_hosiery_shader` |
| `ef-rig-anim` | 19-bone humanoid VRM/glTF skeleton FK & capsule exporter | `HumanoidSkeleton::standard_vrm_skeleton`, `extract_cloth_collider_capsules` |
| `ef-diff-render` | Perceptual image diff & canonical optical verification scenes | 4 `CanonicalDiffScene` fixtures (`CardFoilTabletop`, `HosierySheerGradient`, `FishnetMoireStress`, `BossSummonVfxBloom`) |
| `ef-qa-corpus-extended` | Extended rule-interaction and regression corpus verification | Deterministic scenario coverage gates tying card mechanics to headless regressions |

---

## 2. Multi-Platform 10-Pass Viewport Frame Graph

The planner in `ef-render-viewport-plan` emits topologically ordered DAGs tailored to each deployment envelope while reusing `ef-render-pathtrace::audit_frame_budget` for strict frame-time and VRAM arena caps.

```mermaid
flowchart LR
    subgraph Desktop["Desktop Hardware RT (10 Passes · 60 FPS · 1024 MiB)"]
        P1["1. ShadowOrBvhBuild\nTLAS/BLAS refit"]
        P2["2. ClothHairAndHosierySim\n120 Hz XPBD + strain"]
        P3["3. GBufferAndCardSlabs\nPrimary geo & 3D cards"]
        P4["4. StockingsFishnetsMicroNormal\nAnisotropic weave + anti-moiré"]
        P5["5. PathTraceAndRestir\nReSTIR DI / GI / PT"]
        P6["6. NeuralRadianceCache\nOnline NRC update"]
        P7["7. RayReconstructionUpscale\nDLSS RR / XeSS / FSR / SVGF"]
        P8["8. VfxAndPathAuras\nHolograms & Path auras"]
        P9["9. TacticalClarityOverlayComposite\nCrisp HUD & readability"]
        P10["10. DifferentialGoldenCapture\nCanonical diff hook"]

        P1 --> P3
        P2 --> P3
        P2 --> P4
        P3 --> P4
        P1 --> P5
        P3 --> P5
        P4 --> P5
        P5 --> P6
        P5 --> P7
        P6 --> P7
        P7 --> P8
        P3 --> P9
        P8 --> P9
        P9 --> P10
    end

    subgraph Fallbacks["Platform Fallbacks"]
        M["MobileHybridRt (8 Passes · 60 FPS · 384 MiB)\nOmits NRC & dedicated micro-normal\nHalf-res reflections + tile PBR sheen"]
        W["BrowserWebGpuPbr (7 Passes · 30 FPS · 192 MiB)\nRaster + screen-space AO\nSimplified sheen + pre-filtered density"]
    end

    P4 -. "HalfResFilteredSheen" .-> M
    P4 -. "SimplifiedScreenSpaceSheen" .-> W
```

### 2.1 Platform Envelopes & Active Passes

| Platform Target | Target FPS | Frame Cap (ms) | VRAM Cap (MiB) | Pass Count | Active `StockingsFishnetsMicroNormal` | Selected `RenderTier` |
| --- | ---: | ---: | ---: | ---: | --- | --- |
| `DesktopHardwareRt` (`1920x1080`, 2 heroes) | `60` | `16.6` | `1024` | `10` (`9` with `0` heroes) | Yes (`hero_3d_count > 0`) | `Tier3NeuralAssisted` |
| `MobileHybridRt` (`1280x720`, 2 heroes) | `60` | `16.6` | `384` | `8` | No (folded into tile PBR) | `Tier2HybridUpscaled` |
| `BrowserWebGpuPbr` (`1280x720`, 1 hero) | `30` | `33.3` | `192` | `7` | No (simplified sheen) | `Tier4MobileWebGpu` |

### 2.2 Topological & Budget Invariants

- **Causal ordering:** `validate_pass_dag` runs Kahn's topological sort across all `RenderPassNode` entries, rejecting duplicate pass IDs, missing predecessor references, self-dependencies, and dependency cycles.
- **Parallel front-end:** `ShadowOrBvhBuild` and `ClothHairAndHosierySim` declare zero dependencies and schedule concurrently ahead of `GBufferAndCardSlabs`.
- **Fail-closed budget audits:** Scaling resolution or hero rig counts above platform capacity deterministically sets `frame_budget_ok = false` and/or `vram_budget_ok = false` with explicit violation diagnostics sourced from `ef-render-pathtrace::audit_frame_budget`.

---

## 3. Stockings & Fishnets Optical Pass (`hosiery_pass.rs`)

The dedicated `StockingsFishnetsMicroNormal` pass models four weave families backed by `ef-cloth-hair-sim` transmittance and analytical lattice SDF kernels:

| `HosieryWeaveKind` | Default Denier | Open Lattice | `ef-cloth-hair-sim` Preset | Default Anti-Moiré Filter |
| --- | ---: | --- | --- | ---: |
| `SheerNylonDenier20` | `20` | No | `Denier15SheerSilk` | `0.35` |
| `OpaqueMicrofiber` | `80` | No | `Denier80MatteTights` | `0.25` |
| `DiamondFishnet` | `30` | Yes | `FishnetFine` | `0.45` |
| `LaceTrim` | `20` | Yes | `LaceGarterTrim` | `0.50` |

### 3.1 Energy Conservation & Anti-Moiré Gates

1. **Dielectric energy bound:** `energy_conserving_fresnel` is capped at `MAX_DIELECTRIC_FRESNEL` (`0.45`). Both specular+transmitted energy (`F + (1 - F) * max(T * tint_max, sheen)`) and specular+sheen (`F + sheen`) must remain `<= 1.0`.
2. **Distance-scaled anti-moiré floor:** When projected screen coverage drops below `NYQUIST_CRITICAL_COVERAGE_PX` (`4.0 px`), `validate_hosiery_spec` enforces higher `moire_filter_strength` floors—up to `0.85` for open diamond fishnets and scalloped lace trim at `<= 2.0 px`.
3. **Mip-bias planning:** `compute_anti_moire_mip_bias_ev` computes a positive texture sampler bias (`0.0..=2.5 EV`) increasing monotonically with hero crowd density and decreasing viewport footprint.
4. **Graceful fallback:**
   - `DesktopHardwareRt`: `FullAnisotropicMicroNormal` with analytical derivative SDF anti-aliasing.
   - `MobileHybridRt`: `HalfResFilteredSheen` with anisotropy clamped to `<= 0.65` and `+0.10` filter boost (`+0.25 EV` bias).
   - `BrowserWebGpuPbr`: `SimplifiedScreenSpaceSheen` with anisotropy clamped to `<= 0.35`, elevated filter floors (`>= 0.70` for open lattices, `>= 0.50` for solid weaves), analytical SDF AA disabled, and pre-filtered mean lattice density (`+0.55 EV` bias).

---

## 4. Universal Card Factory & Extended QA Integration

- **Card rules compilation:** `ef-mtg-card-factory` synthesizes executable bindings across all 12 `MechanicBindingKind` families (triggers, mana/tap abilities, planeswalker loyalty, saga chapters, battle sieges, MDFC/TDFC, auras/equipment, alt costs, replacement effects, continuous layers, and subgames), attaching CR citations and deterministic Rust test skeletons.
- **Outlier triage:** Uncovered or exotic edge cases emit priority-ranked `OutlierTask` entries (`P0RulesPrimitive` through `P3FlavorOrEdgeCase`) so implementation waves stay focused and deterministic.
- **Cross-pipeline verification:**
  - `ef-qa-corpus-extended` validates deterministic rule-interaction coverage over generated test suites.
  - `ef-diff-render` pairs the frame graph's `DifferentialGoldenCapture` node with all 4 `CanonicalDiffScene` fixtures (`CardFoilTabletop`, `HosierySheerGradient`, `FishnetMoireStress`, `BossSummonVfxBloom`) so optical regressions in foil cards, sheer nylon gradients, fishnet moiré filtering, or summon bloom are caught headlessly before native GPU capture.
  - `ef-rig-anim` supplies the 19-bone humanoid skeleton and collider capsules feeding `ClothHairAndHosierySim` so skin-bulge knots and garment pins stay aligned across rigs.
  - `ef-bevy-table-3d` synchronizes camera clarity transitions (`DEFAULT_CLARITY_TRANSITION_SECS`) with the `TacticalClarityOverlayComposite` pass.
