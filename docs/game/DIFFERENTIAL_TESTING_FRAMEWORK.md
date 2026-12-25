# Elysian Fields Three-Domain Differential Testing Framework

Authoritative engineering specification for **Elysian Fields'** three-domain differential testing architecture spanning **Rendering (`ef-diff-render`)**, **Gameplay, Rules & Networking (`ef-diff-gameplay`)**, and **GUI, AccessKit & Interaction (`ef-diff-gui`)** — together with the **`ef-cli` / `ef-engine-mcp` tools `#21`–`#24`**, the **`13/13` `ci verify` gate matrix**, and the **Git-LFS hardware GPU golden capture ratchet**.

Companion specifications: [`ARCHITECTURE.md`](./ARCHITECTURE.md) · [`PATH_TRACING_NEURAL_RENDERING.md`](./PATH_TRACING_NEURAL_RENDERING.md) · [`HAIR_CLOTH_HOSIERY_SPEC.md`](./HAIR_CLOTH_HOSIERY_SPEC.md) · [`UNIVERSAL_MTG_ENGINE_AND_MCP.md`](./UNIVERSAL_MTG_ENGINE_AND_MCP.md) · [`MTG_IMPORTER_AND_LFS_ASSETS.md`](./MTG_IMPORTER_AND_LFS_ASSETS.md) · [`TUTORIAL_AND_ONBOARDING.md`](./TUTORIAL_AND_ONBOARDING.md) · [`CARD_ASSET_PRODUCTION.md`](./CARD_ASSET_PRODUCTION.md) · [`ASSET_TOOLING_AND_BEVY_STUDIO.md`](./ASSET_TOOLING_AND_BEVY_STUDIO.md).

---

## 0. Design Goals & Clean-Room Invariants

1. **Differential over brittle snapshots.** Single golden outputs rot quickly whenever a shader, bot heuristic, or UI label evolves. Differential testing pairs **independent reference oracles** (supersampled optical path math vs. lower render tiers; direct execution vs. rewind/serde-reloaded state; authoritative server vs. redacted seats; topological CR `613.8` solver vs. brute-force fixed point; preview projections vs. live execution; baseline vs. candidate `AccessKit` trees) so regressions pinpoint *where* and *why* two views of the same truth diverge.
2. **Tier-0 headless speed and zero GPU dependency.** All three differential crates (`ef-diff-render`, `ef-diff-gameplay`, `ef-diff-gui`) compile and execute strictly on CPU-only runners (`edition = "2024"`, `[lints] workspace = true`) with zero `bevy_render`, `wgpu`, windowing, audio-device, or runtime network dependencies. Default suites run deterministically in sub-second envelopes offline.
3. **Deterministic digest locks.** Every report emits repeatable 64-bit FNV-1a hashes (offset basis `0xcbf2_9ce4_8422_2325`, prime `0x0000_0100_0000_01b3`, matching `ef-qa-soak` and `ef-mtg-corpus`) over canonicalized pixel buffers, sorted-key JSON state trees, and deterministically ordered `AccessKit` node lists.
4. **Fail-closed diagnostics.** NaN/Inf HDR samples, energy-conservation violations, hidden-information leaks, `DormantClinic` leakage into game modes, broken `AccessKit` landmarks, and un-tracked binary golden captures exceeding `100 KiB` fail closed with typed errors and non-zero CI exit codes.
5. **Clean-room rules authority.** Gameplay and rules oracles anchor solely on the checked-in official Comprehensive Rules (`assets/rules/MagicCompRules-20261106.txt`) indexed by `ef-mtg-cr`, with zero external URLs or runtime network access.

---

## 1. Three-Domain Differential Testing Taxonomy

Elysian Fields separates **fast, deterministic Tier-0 CPU verification** (executed on every pull request and local offline check) from **scheduled / release-gate hardware GPU golden capture** across discrete desktop, mobile, and browser targets. Both layers feed the same structured JSON diff contracts, FNV-1a digests, and Git-LFS promotion pipeline.

```mermaid
flowchart TB
    subgraph T0["Tier-0 Headless CI (Zero GPU, Offline, Sub-Second Deterministic Suites)"]
        direction LR
        subgraph D1["Domain 1: Rendering (ef-diff-render)"]
            R_REF["SupersampledReference\n(CPU Ray/BVH + Optical Math)"]
            R_CAND["Tier1PathTrace · Tier3NeuralAssisted\nTier4MobileWebGpu Emulation"]
            R_MET["sRGB/Linear/OKLab Metrics\nPSNR · SSIM · Sobel Edge Err\nHDR NaN/Inf · Energy Check"]
            R_HEAT["Diff-Heatmap PNG\n(dark-blue -> yellow -> magenta)"]
        end

        subgraph D2["Domain 2: Gameplay & Rules (ef-diff-gameplay)"]
            G_ORA["5 Independent Oracles\nDirectVsRewind · ServerVsRedacted\nLayersVsBruteForce · PreviewVsExec\nCrossSeedReplayAndDraft"]
            G_FUZZ["SplitMix64 Diff Fuzzer\n(30 seeds x 25 steps = 750)\nLegal + Adversarial Illegal Actions"]
            G_DIFF["RFC 6901 JSON-Pointer\nStateDivergence Tracer\n(Warning / Error)"]
        end

        subgraph D3["Domain 3: GUI & Interaction (ef-diff-gui)"]
            U_BEVY["Headless Bevy 0.20.1\n+ AccessKit 0.24.1 Tree"]
            U_SCRIPT["GuiInteractionScript\nRecord / Replay (4 Scenarios)"]
            U_AUDIT["a11y_audit & Structural Diff\nAdded / Removed / Changed\nZero DormantClinic Leak"]
        end

        R_REF --> R_MET
        R_CAND --> R_MET
        R_MET --> R_HEAT
        G_ORA --> G_DIFF
        G_FUZZ --> G_DIFF
        U_BEVY --> U_SCRIPT --> U_AUDIT
    end

    subgraph GPU["Hardware GPU Golden Capture (Vulkan / DX12 / Metal / WebGPU)"]
        direction LR
        VULK["Linux / Windows\nVulkan ray_query / RT Pipeline"]
        DX12["Windows\nDXR 1.2 (OMM + SER)"]
        MTL["macOS / Apple Silicon\nMetal 3/4 RT Cores"]
        WGPU["Browser / Mobile\nWebGPU Compute BVH & Tier 4"]
    end

    subgraph GATE["Automation & Ratchet Layer"]
        MCP["ef-cli & ef-engine-mcp\nTools #21-#24 (24 total)\nci verify (13/13 gates)"]
        LFS["Git-LFS Golden Ratchet\nassets/generated_cards/ & golden/\n.gitattributes + 100 KiB Guard"]
    end

    R_MET --> MCP
    G_DIFF --> MCP
    U_AUDIT --> MCP
    R_HEAT --> LFS
    VULK -. "captured RGBA + HDR\ncompared via #24" .-> R_MET
    DX12 -. "captured RGBA + HDR\ncompared via #24" .-> R_MET
    MTL -. "captured RGBA + HDR\ncompared via #24" .-> R_MET
    WGPU -. "captured RGBA + HDR\ncompared via #24" .-> R_MET
    VULK --> LFS
    DX12 --> LFS
    MTL --> LFS
    WGPU --> LFS
    MCP --> LFS
```

### 1.1 Execution Envelope Matrix

| Layer | Target Hardware Class | Network / GPU | Primary Suites | Typical Runtime | Failure Mode |
| --- | --- | --- | --- | --- | --- |
| **Tier-0 Headless CI** | `headless_ci_cpu` (Linux / macOS / Windows CPU) | Zero GPU, zero network | `ef-diff-render` (`32x32` default), `ef-diff-gameplay` (5 oracles + 750 fuzz steps), `ef-diff-gui` (4 headless Bevy `0.20.1` scenarios) | `< 1.0 s` combined | Blocks merge immediately via `ci verify` **13/13** gates |
| **Hardware GPU Capture** | `desktop_rt_discrete` (`Vulkan` / `DX12` / `Metal`), `mobile_soc_vulkan`, `software_webgpu` | Opt-in `ef-game-app/native-window` backend; zero network | Full-resolution canonical captures (`512x512` to `1440p -> 4K`) compared against `SupersampledReference` and pinned LFS goldens via `compare_render_frames` (`#24`) | Per-driver scheduled job | Emits diff-heatmap PNGs and blocks re-baseline promotion |

*Hardware-tier labeling invariant:* Matching [`PATH_TRACING_NEURAL_RENDERING.md`](./PATH_TRACING_NEURAL_RENDERING.md) §3.1, metrics captured on different hardware classes are always tagged explicitly and never compared silently against an unmatched baseline.

---

## 2. Rendering Differential Methodology (`ef-diff-render`)

`ef-diff-render` is a pure-Rust, zero-GPU rendering verification crate built directly atop `ef-card-assets` (`encode_rgba_png`), `ef-cloth-hair-sim` (Beer–Lambert hosiery transmittance and band-limited diamond/hex fishnet SDF presets), and `ef-render-pathtrace` (`BvhTree`, `evaluate_hosiery_ray_bounce`, `OpenSvgfBackend`, `compute_svgf_edge_weight`). It validates color math, numerical stability, high-frequency optical parity, cross-tier consistency, and human-inspectable error heatmaps.

### 2.1 Color-Space Conversions & HDR Physical Invariants

| Module / Primitive | Formula / Contract | Invariant Enforced |
| --- | --- | --- |
| **`RgbaFrame`** | `width: u32`, `height: u32`, `pixels: Vec<[u8; 4]>` (8-bit sRGB + straight alpha) | `pixels.len() == (width * height) as usize`; dimension mismatch returns `DiffRenderError` |
| **`RgbaF32Frame`** | `width: u32`, `height: u32`, `pixels: Vec<[f32; 4]>` (linear HDR scene-referred radiance) | Exposes `has_non_finite()`, `count_non_finite()`, `max_channel()` |
| **`srgb_to_linear(u8) -> f32`** | IEC 61966-2-1 piecewise transfer: $c / 12.92$ for $c \le 0.04045$, else $((c + 0.055)/1.055)^{2.4}$ | Exact round-trip monotonicity on `0..=255` into `[0.0, 1.0]` |
| **`linear_to_srgb(f32) -> u8`** | Inverse piecewise transfer clamped to `[0.0, 1.0]` with half-up quantization | Zero NaN/overflow cast panics on HDR values `> 1.0` or `< 0.0` |
| **`srgb_to_oklab([f32; 3]) -> [f32; 3]`** | Linear RGB $\rightarrow$ LMS cone matrix $\rightarrow$ cube-root nonlinearity $\rightarrow$ `(L, a, b)` | Perceptually uniform Euclidean distance (`oklab_delta_e`) aligned to human contrast sensitivity |
| **HDR NaN/Inf guard** | Every pixel channel checked with `f32::is_finite()` when `candidate_hdr: Option<&RgbaF32Frame>` is supplied | `nan_or_inf_count > 0` fails unconditionally regardless of PSNR/SSIM score |
| **Energy conservation** | Evaluates `evaluate_hosiery_ray_bounce` per canonical hosiery/fishnet scene | `energy_sum <= 1.0 + 1e-5` (reflectance + transmittance + absorption never synthesize energy) |
| **`fnv1a_frame_hash(&RgbaFrame) -> u64`** | 64-bit FNV-1a over `(width, height)` little-endian header plus row-major RGBA bytes | Repeatable across platforms and endian-independent |

### 2.2 Perceptual & Spatial-Edge Error Metrics

`compare_frames(scene, reference, candidate, candidate_hdr, threshold)` computes a complementary multi-metric vector (`RenderDiffMetrics`) so neither isolated fireflies nor subtle high-frequency blur escape detection:

| Metric Field | Definition | Primary Defect Caught |
| --- | --- | --- |
| **`mae`** (`f32`) | Mean absolute channel difference normalized to `[0, 1]` across RGB | Global exposure shift, gamma mismatch, tint drift |
| **`rmse`** (`f32`) | Root mean square RGB error normalized to `[0, 1]` | Localized high-amplitude spikes masked by mean averaging |
| **`max_channel_delta`** (`u8`) | Worst single-channel absolute delta (`0..=255`) | Single-pixel fireflies, un-clamped specular glints, alpha edge pops |
| **`psnr_db`** (`f32`) | $20 \log_{10}(1 / \text{RMSE})$ in decibels; **capped at `100.0` dB** when `RMSE == 0.0` for finite JSON-safe serialization | Overall signal fidelity across compression, denoising, and upscaling |
| **`ssim`** (`f32`) | Windowed luminance/contrast/structure similarity (`8x8` sliding/tiled window, adaptive downsize if frame `< 8 px`) with standard constants $C_1 = (0.01)^2$, $C_2 = (0.03)^2$ | Loss of local texture contrast, washed-out shadows, smeared card frames |
| **`perceptual_edge_err`** (`f32`) | Combined **OKLab $\Delta E$ + Sobel spatial-edge gradient delta** (FLIP-inspired perceptual error): blends mean pixelwise `oklab_delta_e` with the $L_1$ difference of horizontal/vertical $3\times 3$ Sobel luminance gradients | **High-frequency fishnet/stocking moiré**, cord aliasing, denoiser over-smoothing, and **card oracle-text blur** |
| **`outlier_pixel_pct`** (`f32`) | Percentage of pixels where any RGB channel differs by strictly more than `threshold.outlier_channel_delta` | Sparse silhouette cracking, disocclusion ghosting, ray-miss holes |
| **`nan_or_inf_count`** (`usize`) | Total non-finite scalar lanes inside `candidate_hdr` (`0` when absent or clean) | Division-by-zero in Beer–Lambert or demodulation passes, reservoir weight corruption |

#### Threshold Presets (`RenderDiffThreshold`)

- **`strict_cross_tier()`**: Balanced gate for `SupersampledReference` vs. `Tier1PathTrace` / `Tier3NeuralAssisted` / `Tier4MobileWebGpu` (guards `min_psnr_db`, `min_ssim`, `max_perceptual_err`, `max_outlier_pixel_pct`, and `outlier_channel_delta`).
- **`hosiery_moire_guard()`**: Tighter `max_perceptual_err` and `outlier_channel_delta` tuned specifically for `HosierySheerGradient` and `FishnetMoireStress` to catch diamond/hex aperture shimmer, Beer–Lambert grazing opacity drift, and knot-fillet softening immediately.

### 2.3 Four Canonical Visual Differential Scenes

`render_canonical_scene(scene, mode, size, perturbation)` evaluates real optical math, BVH traversal, SVGF edge-stopping weights, and analytical SDFs without a GPU driver. Setting `perturbation == 0.0` produces clean tier output; `perturbation > 0.0` injects controlled failure artifacts (moiré blur, firefly spikes, or chromatic shift) for negative regression testing.

| # | `CanonicalDiffScene` | Real Subsystems Exercised | Optical / Visual Signature Checked |
| --- | --- | --- | --- |
| 1 | **`CardFoilTabletop`** | `ef-render-pathtrace::BvhTree` ray query + anisotropic specular card-foil sheen + high-contrast text-band edges | Foil specular continuity, shadow-edge alignment on the tabletop slab, crisp post-upscale typography edge energy |
| 2 | **`HosierySheerGradient`** | `ef-cloth-hair-sim` Beer–Lambert strain-coupled transmittance + `evaluate_hosiery_ray_bounce` | Head-on warm subsurface bleed-through vs. grazing limb **rim-gloss opacity slingshot** (`eps = 0.06`, `energy_sum <= 1.0 + 1e-5`) |
| 3 | **`FishnetMoireStress`** | `ef-cloth-hair-sim` analytical `fwidth`/ray-differential band-limited diamond SDF (`rest_coverage_c0 = 4r(1-r)`) + `compute_svgf_edge_weight` | Near-field crisp diamond apertures transitioning seamlessly to DC-preserving mid/far-field coverage (`smoothstep(0.25, 0.75, w_fp)`) with zero moiré ringing |
| 4 | **`BossSummonVfxBloom`** | HDR additive emissive ring falloff + tone-mapping clamp + chromatic bloom halo | Smooth radial HDR energy roll-off, zero NaN/Inf bloom bleed, clean saturation clamping matching summon palettes |

### 2.4 Cross-Tier Parity Matrix

`run_render_diff_suite(cfg: &RenderDiffSuiteConfig)` renders all four canonical scenes against **`SupersampledReference`** across three candidate tiers:

| Candidate `RenderMode` | Emulated Runtime Path | Expected Parity vs. `SupersampledReference` | Typical Failure Caught |
| --- | --- | --- | --- |
| **`SupersampledReference`** | Multi-sample un-denoised CPU optical baseline | Exact self-identity (`PSNR == 100.0 dB`, `SSIM >= 0.9999`, `perceptual_edge_err == 0.0`) | Nondeterministic RNG or frame-hash instability |
| **`Tier1PathTrace`** | Hardware RT path (`bevy_solari 0.20.1` + ReSTIR DI/GI/PT model, `1`-spp + variance clamp) | Tight PSNR / SSIM parity; zero energy drift; zero NaN/Inf | Broken Jacobian/MIS weight, firefly leak, ray offset acne |
| **`Tier3NeuralAssisted`** | Demodulated guide buffers + `OpenSvgfBackend` edge-stopping / neural reconstruction proxy | Preserves crisp Sobel edges on `CardFoilTabletop` & `FishnetMoireStress` via `hosiery_coverage_transmittance` | Over-blurred fishnet lattices, smeared foil sheen, ghosted text |
| **`Tier4MobileWebGpu`** | Reduced-sample half-res GI + analytical `fwidth` hosiery/fishnet fallback (`/elysianfields`) | Lower PSNR headroom accepted while **zero moiré**, **zero NaN/Inf**, and grazing silhouette shape remain intact | Mobile shader precision collapse, `fwidth` threshold drift, WebGPU clamp mismatch |

### 2.5 Visual Diff-Heatmap PNG Emission

When a threshold fails or `heatmap_out_dir: Some(path)` is configured in `RenderDiffSuiteConfig`, `render_diff_heatmap_png(reference, candidate)` encodes a true PNG byte stream (`\x89PNG\r\n\x1a\n`, `IHDR`, `IDAT`, `IEND`) via `ef_card_assets::encode_rgba_png` with sanitized `<scene>.heatmap.png` filenames (rejecting `..`, absolute paths, and backslashes):

| Normalized Per-Pixel Error $e \in [0, 1]$ | Heatmap Ramp Color | Visual Interpretation |
| --- | --- | --- |
| `0.00` | Deep Midnight Blue `(10, 18, 60)` | Bit-exact / imperceptible match |
| `0.00 ..= 0.50` | Dark Blue $\rightarrow$ Vivid Yellow `(250, 220, 40)` | Low-to-moderate compression, dithering, or denoiser variance |
| `0.50 ..= 1.00` | Vivid Yellow $\rightarrow$ Bright Magenta `(255, 30, 190)` | Structural mismatch, moiré ring, blur edge, or HDR firefly outlier |

---

## 3. Gameplay & Rules Differential Oracles (`ef-diff-gameplay`)

`ef-diff-gameplay` verifies authoritative MTG/Commander rules execution, hidden-information multiplayer redaction, continuous-effect layer ordering, UX preview accuracy, roguelike/economy determinism, and adversarial error recovery across **5 independent differential oracles** plus a **SplitMix64 differential fuzzer**.

### 3.1 The 5 Independent Differential Oracles

| # | Oracle Name | Reference Computation | Candidate Computation | What Must Match (`0` Error Divergences) |
| --- | --- | --- | --- | --- |
| 1 | **`DirectVsCheckpointRewind`** | Clean forward execution of a legal `ef-mtg-rules` action sequence | Same sequence interleaved with illegal action attempts, `CheckpointStack` rewind pops, and `serde_json` snapshot save/reload cycles | Full canonical `GameState` JSON tree (zones, mana pools, life totals, stack, turn/step counters, event sequence) |
| 2 | **`ServerVsRedactedClient`** | Authoritative 4-player `ef-net-commander` / `ef-mtg-politics` + `ef-roguelike-pvpve` (Trashy Raccoon) server state | Per-seat redacted projections delivered to each `PlayerId` and spectator | **Zero hidden-info leaks** (opponents' hidden hands, library order, face-down `CardDefId`, secret suspicion data) **and 100% public-state parity** (battlefield face-up permanents, public graveyards, stack, commander tax, life totals) |
| 3 | **`LayerOrderVsBruteForce`** | `ef-mtg-subgames` CR `613.8` topological dependency scheduler with cycle fallback | Independent local brute-force fixed-point evaluator enumerating legal dependency-respecting permutations and earliest-timestamp cycle breaks | Final evaluated permanent types, abilities, colors, and P/T across *Blood Moon* + *Urborg* (`CR 613.8a`–`b`) and *Humility* + *Opalescence* (`CR 613.8b` timestamp fallback) |
| 4 | **`PreviewVsExecution`** | `ef-arena-ux` read-only planners (`preview_combat_outcome`, `auto_tap_for_cost`) computed *before* commitment | Actual post-execution `ef-mtg-rules` combat damage resolution, life deltas, destroyed blockers, and tapped mana sources | Predicted damage, lethal flags, life deltas, and mana payment legality match live engine execution identically |
| 5 | **`CrossSeedReplayAndDraft`** | Primary run of Commander skirmish, `ef-roguelike-core` + `ef-currency-wars` session, and 4-player `ef-hsr-sets::simulate_penacony_draft(seed)` | Second independent fresh-process-equivalent replay using the identical seed | Bit-exact canonical sorted-key FNV-1a JSON digests across every seat, drafted card list, shop roll, Star-Merge ledger, and combat outcome |

### 3.2 Recursive JSON-Pointer `StateDivergence` Tracing

Every oracle and fuzzer step compares structured `serde_json::Value` snapshots through `diff_json_values(oracle, step, expected, actual) -> Vec<StateDivergence>` following **RFC 6901 JSON Pointer** escaping (`~` $\rightarrow$ `~0`, `/` $\rightarrow$ `~1`):

```json
{
  "oracle": "DirectVsCheckpointRewind",
  "step": 14,
  "json_path": "/zones/battlefield/perm~142/counters/+1~1+1",
  "expected": "3",
  "actual": "2",
  "severity": "error"
}
```

- **Detected structural mismatches:** Object key missing (`removed`), unexpected object key (`added`), scalar/leaf mismatch, array length mismatch, per-index element mismatch, and JSON type mismatch (e.g., `number` vs. `string`).
- **Severity classification (`DivergenceSeverity`):**
  - **`Severity::Warning` (`DivergenceSeverity::Warning`)**: Non-authoritative cosmetic ordering or benign metadata drift where rules truth remains identical.
  - **`Severity::Error` (`DivergenceSeverity::Error`)**: Any mismatch in authoritative state, hidden-info redaction, layer characteristics, preview accuracy, or canonical replay digest. Any `Error` fails the oracle and CI gate immediately.
- **Canonical digest (`fnv1a_json_hash`):** Recursively sorts object keys lexicographically before feeding structural tags and leaf values into 64-bit FNV-1a, eliminating hash-map iteration noise.

### 3.3 Deterministic SplitMix64 Differential Fuzzing

`run_differential_fuzz(cfg: &DiffFuzzConfig)` drives a repeatable, zero-dependency **SplitMix64** PRNG across a matrix of seeds and steps:

- **Default campaign (`DiffFuzzConfig`):** `seed_count = 30`, `steps_per_seed = 25` (**`750` total fuzzed steps**), `base_seed = 0xD1FF_F022`.
- **Mixed action schedule:** Each step deterministically selects either a **legal gameplay action** (land drop, mana tap, spell cast, combat declaration, priority pass) or an **adversarial illegal action** (duplicate land drop under `CR 305.2`, underpaid cast, out-of-priority action, invalid target, nonexistent `ObjectId`).
- **Triple-path step invariant:** On *every* step, the fuzzer asserts `0` RFC 6901 `StateDivergence` entries across three execution paths:
  1. **Direct path:** Execute legal step directly on `state_direct`.
  2. **Adversarial rewind path:** Capture `CheckpointStack` snapshot, inject adversarial illegal action(s), verify typed rejection + zero partial mutation, execute rewind where applicable, then apply the legal step.
  3. **Serialization round-trip path:** Round-trip `state_serde` through `serde_json::to_string` $\rightarrow$ `serde_json::from_str` before comparing canonical `fnv1a_json_hash` and full JSON tree against both prior paths.
- **Reproducibility:** Returns `DiffFuzzReport { seeds_run, total_steps, passed, first_failure_seed, divergences, fuzz_hash }` so any failure can be re-run deterministically with a single seed.

---

## 4. GUI & Interaction Differential Harness (`ef-diff-gui`)

`ef-diff-gui` executes real headless **Bevy `0.20.1`** ECS apps (using `std`, `async_executor`, `bevy_asset`, `bevy_color`, `bevy_input_focus`, `bevy_state`, `bevy_text`, `bevy_ui`, `bevy_window` — zero `bevy_render` or `wgpu` dependencies) alongside **`AccessKit 0.24.1`**, `ef-game-shell`, `ef-arena-ux`, `ef-mtg-tutorial`, `ef-roguelike-ui`, `ef-tabletop-3d`, and `ef-scene-studio`.

### 4.1 Headless `AccessKit` Snapshot & Structural Diff

`capture_shell_gui_snapshot(app, frame_index, guidance)` queries `AccessibilityNode`, `ShellRootNode`, `ActiveModeSummary`, and `GameModeState` into a deterministically sorted `GuiTreeSnapshot`:

- **`GuiNodeSnapshot`:** `node_id`, `role` (AccessKit role string), `label`, `mode_state`, `focusable`, `tooltip_text: Option<String>`.
- **`GuiTreeSnapshot`:** `frame_index`, `active_mode`, `guidance_level`, `accesskit_role_counts: BTreeMap<String, usize>`, `nodes: Vec<GuiNodeSnapshot>` (sorted by `node_id`), `tree_hash: u64` (FNV-1a).
- **`diff_gui_snapshots(baseline, candidate) -> GuiDiffReport`:** Emits deterministic `GuiDiffEntry` records tagged with `GuiDiffKind`:
  - **`Added`** — New `node_id` introduced in `candidate`.
  - **`Removed`** — Existing `node_id` missing from `candidate`.
  - **`Changed`** — Field-level diff (`role`, `label`, `mode_state`, `focusable`, `tooltip_text`) recording exact `before` and `after` values.

### 4.2 `a11y_audit` Structural & Product-Isolation Invariants

Every captured frame passes `audit_gui_snapshot_a11y(snapshot) -> Vec<A11yViolation>`:

| Rule ID | Condition Checked | Why It Matters |
| --- | --- | --- |
| **`empty_label`** | Every interactive / semantic node carries a non-empty, trimmed accessible label | Guarantees screen readers and keyboard navigation never hit unlabeled controls |
| **`duplicate_node_id`** | Zero colliding `node_id` values within one snapshot | Prevents focus-trap loops, unstable diffs, and ambiguous AccessKit node routing |
| **`missing_landmark_role`** | At least one AccessKit landmark / region role (`main`, `region`, `navigation`, `application`, etc.) is present | Ensures assistive technology can jump directly between duel zones and shell panels |
| **`dormant_clinic_leak`** | Zero `DormantClinic` / clinic-workflow labels, node IDs, or tooltips appear outside an explicit clinic-cartridge mode | Continuously enforces the product-isolation boundary from [`ARCHITECTURE.md`](./ARCHITECTURE.md) §5 at the UI tree layer |

### 4.3 Declarative `GuiInteractionScript` Record / Replay

`GuiInteractionScript { script_id, initial_guidance, actions: Vec<GuiInputAction> }` drives deterministic headless replay via `replay_gui_script(script) -> Result<GuiReplayTrace, DiffGuiError>`, stepping real Bevy `0.20.1` updates between actions and collecting `frames`, `a11y_violations`, `notes`, and repeatable `trace_hash`:

| `GuiInputAction` Variant | Effect Inside Headless Bevy Shell |
| --- | --- |
| `NavigateMode(GameModeState)` | Transitions active shell mode (`ParlorCarHub`, `GuidedTutorial`, `StoryDuel`, `CommanderPod`, etc.) |
| `SetGuidance(GuidanceLevel)` | Switches tutorial coaching tier live mid-session without restarting the match |
| `CheckAutoTap` | Evaluates `ef-arena-ux` mana auto-tap preview plan and surfaces tooltip metadata |
| `ToggleControlMode(ControlMode)` | Toggles `SmartPass` vs. `FullControl` priority-stop policy |
| `StepTutorial` | Advances the `ef-mtg-tutorial` lesson state machine and refreshes hint nodes |
| `GizmoDragAndUndo { delta }` | Executes a snapped `ef-scene-studio` gizmo drag, applies edit, then undoes and verifies state restoration |

### 4.4 Four Canonical GUI Differential Scenarios

`run_gui_diff_suite()` runs all four scenarios end-to-end and asserts `total_a11y_violations == 0` and `guidance_matrix_distinct == true`:

| # | Scenario Name | Differential Comparison Performed | Pass Criteria |
| --- | --- | --- | --- |
| 1 | **`ModeNavigationAndClinicIsolation`** | Navigates across core `GameModeState` views and diffs `AccessKit` trees between modes | Distinct mode landmarks emitted per transition; `0` `a11y_audit` violations; `0` `DormantClinic` leaks |
| 2 | **`GuidanceTierDifferentialMatrix`** | Evaluates the same live state under all 4 onboarding tiers (`FullHandHold` / `Guided` / `Standard` / `Expert` — mapped to `ef_mtg_tutorial::GuidanceLevel::{HandHeld, ContextualHints, CoachOnDemand, Experienced}`) | `guidance_matrix_distinct == true`: hint density and tooltip verbosity differentiate monotonically across tiers (see [`TUTORIAL_AND_ONBOARDING.md`](./TUTORIAL_AND_ONBOARDING.md) §2) |
| 3 | **`ArenaUxControlAndAutoTapParity`** | Toggles `ControlMode::SmartPass` vs. `ControlMode::FullControl` and executes `CheckAutoTap` | Priority-stop behavior diffs cleanly between modes while `auto_tap_for_cost` stays identical and non-mutating |
| 4 | **`SceneStudioGizmoUndoGuiParity`** | Performs snapped gizmo drag $\rightarrow$ `apply_edit` $\rightarrow$ `undo` inside `ef-scene-studio` coupled with the GUI inspector snapshot | Exact `EntityInspectorSnapshot` and `compute_scene_digest` restored post-Undo with `0` residual UI diff entries |

*(Guidance tier naming map: `FullHandHold` $\leftrightarrow$ `GuidanceLevel::HandHeld`, `Guided` $\leftrightarrow$ `GuidanceLevel::ContextualHints`, `Standard` $\leftrightarrow$ `GuidanceLevel::CoachOnDemand`, `Expert` $\leftrightarrow$ `GuidanceLevel::Experienced`.)*

---

## 5. CLI / MCP Automation Contract & Git-LFS GPU Golden Workflow

Extending the **20-tool** surface documented in [`ARCHITECTURE.md`](./ARCHITECTURE.md) and [`MTG_IMPORTER_AND_LFS_ASSETS.md`](./MTG_IMPORTER_AND_LFS_ASSETS.md), differential testing adds **4 new typed tools (`#21`–`#24`, `24` total)** across `ef-cli` and stdio JSON-RPC 2.0 `ef-engine-mcp`, and extends `ci verify` from **`10/10` $\rightarrow$ `13/13` gates**.

### 5.1 New Typed Tools `#21`–`#24`

| # | MCP Tool Name | CLI Subcommand | Crate | Primary Purpose |
| --- | --- | --- | --- | --- |
| **21** | **`run_render_diff_suite`** | `ef-cli diff render [--resolution <n>] [--heatmaps <dir>] [--json]` | `ef-diff-render` | Runs all 4 canonical visual scenes (`SupersampledReference` vs. `Tier1PathTrace` / `Tier3NeuralAssisted` / `Tier4MobileWebGpu`), optionally writes `<scene>.heatmap.png` files, returns `RenderDiffSuiteReport` |
| **22** | **`run_gameplay_diff_suite`** | `ef-cli diff gameplay [--seeds <n>] [--steps <n>] [--base-seed <u64>] [--json]` | `ef-diff-gameplay` | Executes all 5 gameplay/rules differential oracles + SplitMix64 differential fuzzer (`30x25` default), returns `GameplayDiffSuiteReport` with RFC 6901 `StateDivergence` entries |
| **23** | **`run_gui_diff_suite`** | `ef-cli diff gui [--json]` | `ef-diff-gui` | Boots headless Bevy `0.20.1` + `AccessKit 0.24.1` shell across all 4 canonical GUI scenarios, runs `a11y_audit` and guidance-matrix checks, returns `GuiDiffSuiteReport` |
| **24** | **`compare_render_frames`** | `ef-cli diff compare --ref <path> --cand <path> [--preset strict\|hosiery] [--heatmap <out.png>] [--json]` | `ef-diff-render` | Compares any two RGBA frames (including hardware GPU golden captures vs. `SupersampledReference`), computes `PSNR`/`SSIM`/`perceptual_edge_err`/`outlier_pixel_pct`, and optionally emits a diff-heatmap PNG |

#### JSON-RPC 2.0 `tools/call` Schemas (`#21`–`#24`)

```json
// 21. run_render_diff_suite
// input:  { "resolution": 32, "heatmap_out_dir": "dist/diff_heatmaps" }
// output: { "passed": true, "resolution": 32, "scene_reports": [...], "heatmap_files_written": [...], "suite_hash": "<16-hex-fnv1a>" }

// 22. run_gameplay_diff_suite
// input:  { "seed_count": 30, "steps_per_seed": 25, "base_seed": 3523211298 }
// output: { "passed": true, "oracles": [...], "fuzz": { "seeds_run": 30, "total_steps": 750, "passed": true, "fuzz_hash": "<16-hex-fnv1a>" }, "total_divergences": 0, "suite_hash": "<16-hex-fnv1a>" }

// 23. run_gui_diff_suite
// input:  {}
// output: { "passed": true, "scenarios": [...], "guidance_matrix_distinct": true, "total_a11y_violations": 0, "suite_hash": "<16-hex-fnv1a>" }

// 24. compare_render_frames
// input:  { "reference_path": "assets/golden_renders/fishnet_ref.png", "candidate_path": "dist/gpu_capture/fishnet_vulkan.png", "preset": "hosiery_moire_guard", "heatmap_out_path": "dist/diff_heatmaps/fishnet_diff.png" }
// output: { "scene_name": "fishnet_ref", "passed": true, "metrics": { "mae": 0.002, "rmse": 0.004, "max_channel_delta": 6, "psnr_db": 48.0, "ssim": 0.996, "perceptual_edge_err": 0.011, "outlier_pixel_pct": 0.0, "nan_or_inf_count": 0 }, "failure_reasons": [], "frame_hash_ref": "<16-hex>", "frame_hash_cand": "<16-hex>" }
```

*Path-safety contract:* Every `heatmap_out_dir`, `reference_path`, `candidate_path`, and `heatmap_out_path` parameter rejects parent traversal (`..`), leading `/`, and backslashes, matching `ef-engine-mcp`'s existing `validate_safe_path` guard.

### 5.2 Complete `ci verify` **13/13** Gate Matrix

`ef-cli ci verify --json` and MCP tool `#8 verify_ci_gate` share the exact same fail-closed gate list. Differential testing appends gates `#11`–`#13` after the existing 10 gates:

| # | Gate Name | Backing Crate(s) | Pass Condition |
| --- | --- | --- | --- |
| 1 | `cr_mirror_integrity` | `ef-mtg-cr` | SHA-256 matches `MagicCompRules-20261106.txt`; key rules indexed |
| 2 | `oracle_showcase_coverage` | `ef-mtg-oracle` | `26/26` wild showcase cards compiled, avg coverage `>= 80.0%` |
| 3 | `judge_scenarios` | `ef-mtg-corpus` | `20/20` executable Judge Scenarios pass |
| 4 | `deterministic_corpus` | `ef-mtg-corpus` | `120` multiplayer games, `0` violations, pinned `corpus_hash` match |
| 5 | `asset_pipeline_manifest` | `ef-asset-pipeline` | Commercial sample manifest valid (`0` issues) |
| 6 | `scene_studio_validation` | `ef-scene-studio` | Sample `EfSceneDoc` valid (`0` issues, pinned digest) |
| 7 | `penacony_set_and_assets` | `ef-hsr-sets`, `ef-card-assets` | `246` PEN cards / `247` faces, `240/240` drafted, `4` legal decks, Mythic bundle valid |
| 8 | `importer_and_lfs_gate` | `ef-mtg-importer` | Auto/partial/manual synth, worklist/codegen hashes, `100 KiB` LFS binary guard active |
| 9 | `pathtrace_and_hosiery_ray_gate` | `ef-render-pathtrace` | Desktop RT & mobile WebGPU tier selection, BVH hit, hosiery `energy_sum <= 1.0 + 1e-5`, `Desktop120Hz` budget pass |
| 10 | `rig_retarget_and_gizmo_gate` | `ef-rig-anim`, `ef-scene-studio` | `19`-bone retarget (`max_quat_norm_err < 1e-4`), `8` capsules, snapped gizmo + Undo digest restoration |
| **11** | **`render_diff_gate`** | **`ef-diff-render`** | All 4 canonical scenes pass cross-tier parity (`SupersampledReference` vs. `Tier1`/`Tier3`/`Tier4`), `0` HDR NaN/Inf, energy-conserving |
| **12** | **`gameplay_diff_gate`** | **`ef-diff-gameplay`** | All 5 independent oracles pass + SplitMix64 differential fuzz (`30x25 = 750` steps), `0` `Severity::Error` `StateDivergence` entries |
| **13** | **`gui_interaction_diff_gate`** | **`ef-diff-gui`** | All 4 headless Bevy `0.20.1` + `AccessKit` scenarios pass, `guidance_matrix_distinct == true`, `total_a11y_violations == 0` |

### 5.3 Git-LFS Staging & Hardware GPU Golden Ratchet Workflow

All large binary captures (`.png` golden renders, `.exr`/`.bin` HDR frames, `.png` approved diff heatmaps, generated card art under `assets/generated_cards/`) follow the exact Git-LFS policy codified in [`MTG_IMPORTER_AND_LFS_ASSETS.md`](./MTG_IMPORTER_AND_LFS_ASSETS.md) §4:

```mermaid
flowchart LR
    CAP["GPU Capture Run\n(Vulkan / DX12 / Metal / WebGPU)\n-> dist/gpu_golden/<tier>/\n(gitignored local stage)"]
    CMP["ef-cli diff compare (#24)\nvs SupersampledReference\nor prior pinned golden"]
    PROM["Promote Approved Captures\n-> assets/golden_renders/<tier>/\n(or assets/generated_cards/<set>/)"]
    AUDIT["ef-cli assets audit-lfs\n(.gitattributes LFS rule,\n100 KiB guard, SHA-256 manifest)"]
    COMMIT["git add + git commit\n+ git lfs push <remote>\n(pointer files only in Git)"]

    CAP --> CMP
    CMP -- "within threshold &\nhuman-approved" --> PROM
    CMP -- "regression" --> HEAT["dist/diff_heatmaps/*.heatmap.png\n(inspect dark-blue -> magenta)"]
    PROM --> AUDIT
    AUDIT -- "0 violations" --> COMMIT
```

#### `.gitattributes` Policy for Goldens & Generated Cards

| Path Pattern | Tracked Binary Extensions | Attribute Rule | Policy Rationale |
| --- | --- | --- | --- |
| **`assets/generated_cards/**`** | `.png`, `.ktx2`, `.dds`, `.webp`, `.glb`, `.gltf`, `.vrm`, `.wav`, `.ogg`, `.flac`, `.bin` | `filter=lfs diff=lfs merge=lfs -text` | Generated 2D/3D/audio card bundles promoted from `dist/card_assets/<set>/` |
| **`assets/golden_renders/**`** | `.png`, `.webp`, `.ktx2`, `.bin`, `.exr` | `filter=lfs diff=lfs merge=lfs -text` | Hardware-tagged GPU golden frames (`vulkan/`, `dx12/`, `metal/`, `webgpu/`) |
| **Metadata & Reports** | `.json`, `.yaml`, `.toml`, `.svg`, `.md`, `.wgsl`, `.rs` | `-filter -diff -merge text` | `lfs_upload_manifest.json`, `perf-baseline.json`, and diff reports stay line-diffable offline |

#### Re-Baseline Ratchet Checklist

1. **Generate locally (gitignored):** Capture candidate hardware frames into `dist/gpu_golden/<hardware_tier>/` (never committed directly).
2. **Run differential check (`#24`):** Compare each candidate frame against `SupersampledReference` and the prior golden via `ef-cli diff compare --ref ... --cand ... --preset hosiery_moire_guard --heatmap dist/diff_heatmaps/<scene>.heatmap.png --json`.
3. **Inspect heatmaps before promotion:** Any deliberate visual upgrade (new lighting model, hosiery shader tuning, card-frame typography update) must attach heatmap review notes justifying why magenta/yellow regions improved fidelity.
4. **Promote & run offline LFS audit:** Copy approved binaries into `assets/golden_renders/<hardware_tier>/` (or `assets/generated_cards/<set>/`) and execute:
   ```sh
   ef-cli assets audit-lfs \
     --dir assets/generated_cards/<set> \
     --manifest assets/generated_cards/<set>/lfs_upload_manifest.json \
     --json
   ```
   Any binary bypassing `filter=lfs` over **`MAX_NON_LFS_BINARY_BYTES = 102_400` (`100 KiB`)** or lacking LFS coverage under an asset root fails closed.
5. **Commit compact LFS pointers only:** Verify `git lfs ls-files`, run `ef-cli ci verify --json` (`13/13` green), commit with a Conventional Commit message, and upload binary blobs via `git lfs push origin <branch>`.
