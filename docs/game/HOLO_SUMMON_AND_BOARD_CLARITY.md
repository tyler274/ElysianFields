# Holographic Summon Choreography, GPU Scene 11 & Board Clarity Governor

This specification documents the G47 architecture uniting three `#![forbid(unsafe_code)]` workspace crates that deliver dramatic Yu-Gi-Oh-style 3D holographic summons without sacrificing competitive Magic: The Gathering tabletop readability:

1. **Holographic Summon Director** ([`ef-holo-summon-director`](../../crates/ef-holo-summon-director/src/lib.rs)) — `wasm32`-clean deterministic choreography engine managing summon tiers, camera rail splines, safe-zone collision envelopes, hitstop/particle budgets, Boss Phase 2 transformations, and guaranteed `0 ms` instant tactical skip.
2. **GPU Holographic Summon Renderer (Scene 11)** ([`ef-gpu-holo-summon-render`](../../crates/ef-gpu-holo-summon-render/src/lib.rs)) — Live `wgpu 30.0.2` Vulkan compute renderer (with graceful `skipped_no_adapter` CI fallback and CPU reference parity) executing volumetric Fresnel/scanline summon silhouettes, dual-layer sheer silk/fishnet hosiery anisotropy, and iridescent foil specular lobes validated through `ef-shader-lab`.
3. **Dynamic Board Clarity Governor** ([`ef-board-clarity-governor`](../../crates/ef-board-clarity-governor/src/lib.rs)) — `wasm32`-clean readability governor bridging [`ef-tabletop-hud-ux`](../../crates/ef-tabletop-hud-ux/src/lib.rs), [`ef-gpu-ecs-swarms`](../../crates/ef-gpu-ecs-swarms/src/lib.rs), [`ef-arena-table-ux`](../../crates/ef-arena-table-ux/src/lib.rs), and [`ef-arena-telemetry-hud`](../../crates/ef-arena-telemetry-hud/src/lib.rs) to guarantee minimum hitboxes under 1,024+ token swarms, WCAG AA/AAA contrast halos across 5 color-vision profiles, 4-player stack/target arrow decluttering, summon-silhouette occlusion clamping, and `<= 600 ms` combo-storm compression with `0 ms` instant-skip parity.

Related specifications:

- [RTX4090_PATHTRACE_HOSIERY_AND_VRM_SUMMONS.md](RTX4090_PATHTRACE_HOSIERY_AND_VRM_SUMMONS.md)
- [HAIR_CLOTH_HOSIERY_SPEC.md](HAIR_CLOTH_HOSIERY_SPEC.md)
- [TABLETOP_UX_TUTORIAL_AND_CORPUS_BRIDGE.md](TABLETOP_UX_TUTORIAL_AND_CORPUS_BRIDGE.md)
- [FORMAL_ECS_AND_GPU_SWARMS.md](FORMAL_ECS_AND_GPU_SWARMS.md)
- [AUDIO_VFX_CHOREOGRAPHY.md](AUDIO_VFX_CHOREOGRAPHY.md)
- [ARENA_UX_AND_RULES_PARITY.md](ARENA_UX_AND_RULES_PARITY.md)

---

## 1. End-to-End Architecture

```mermaid
flowchart LR
    subgraph G47_1["G47.1: ef-holo-summon-director"]
        TIERS["Summon Tiers\nStandard / Signature / Ultimate\nBossPhase2 / AeonEpiphany"]
        RAILS["Camera Rail Splines\n& Safe-Zone Envelopes"]
        SKIP1["0 ms Instant Tactical Skip\nBit-Exact Board State"]
    end

    subgraph G47_2["G47.2: ef-gpu-holo-summon-render"]
        WGSL["Scene 11 WGSL Compute\nFresnel + Scanline + Hosiery\n+ Iridescent Foil Specular"]
        VERIFY["ef-shader-lab Reflection\n& ef-gpu-arena-verifier Audit"]
        PSNR["CPU Reference Parity\n& Vulkan PSNR Gate"]
    end

    subgraph G47_3["G47.3: ef-board-clarity-governor"]
        HB["Hitbox Governor\n>= 48x64 Card / >= 44x44 Badge\n1,024+ Token Pagination"]
        HALO["WCAG AA/AAA Contrast Halos\n5 Color-Vision Profiles\nDark HUD + Bright Flash"]
        ARR["4p Arrow Declutterer\nBundle + <= 6 Visible Budget\nLethal Priority Lock"]
        OCC["Occlusion Clamper\nBattlefieldLayout Safe Zones\nTacticalFlat <= 0.25 Ghost"]
        STORM["Combo-Storm Compressor\n<= 600 ms Animated\n== 0 ms Skip Parity"]
    end

    TIERS --> RAILS --> SKIP1
    TIERS --> WGSL --> VERIFY --> PSNR
    RAILS --> OCC
    SKIP1 --> OCC
    SKIP1 --> STORM

    HB --> SHOW["BoardClarityGovernorReport\nFNV-1a Sealed Digest"]
    HALO --> SHOW
    ARR --> SHOW
    OCC --> SHOW
    STORM --> SHOW
```

---

## 2. G47.1 — Holographic Summon Director (`ef-holo-summon-director`)

[`crates/ef-holo-summon-director`](../../crates/ef-holo-summon-director/src/lib.rs) provides deterministic, `#![forbid(unsafe_code)]`, `wasm32`-clean summon choreography decoupled from GPU runtime initialization:

- **Tiered Summon Escalation**: Separates visual energy, hitstop frames, camera rail pacing (`Cinematic`, `FastTurbo`, `InstantTacticalSkip`), and particle budgets across `Standard`, `Signature`, `Ultimate`, `BossPhase2`, and `AeonEpiphany` tiers ([`budget.rs`](../../crates/ef-holo-summon-director/src/budget.rs), [`types.rs`](../../crates/ef-holo-summon-director/src/types.rs)).
- **Safe-Zone Collision Envelopes**: Catmull-Rom `CameraRailSpline` ([`camera.rs`](../../crates/ef-holo-summon-director/src/camera.rs)) undergoes a dense 65-sample mid-spline clearance audit rejecting outer bounds, card-clearance, FOV, or UI/HUD clipping.
- **Boss Phase 2 Transformations**: `BossPhase2Transition` enforces distinct form IDs, mandatory `boss-phase-2-shift` stingers, scale/hitstop bounds, and serde-compatible cue hooks (`SfxCueHook`, `AnimClipHook`, `StageSlotHook`, `SpeakingStateHook`, `MusicStateHook`, `CameraFocusHook`).
- **Zero-Latency Tactical Skip**: `HoloSummonPlayer::trigger_instant_skip()` enforces `0 ms` instant skip landing in the exact same deterministic FNV-1a final board state digest as full choreography playback ([`director.rs`](../../crates/ef-holo-summon-director/src/director.rs)).
- **Typed Showcase Entrypoints**: `run_holo_summon_director_showcase()` and `run_holo_summon_director_showcase_json()` ([`report.rs`](../../crates/ef-holo-summon-director/src/report.rs)) exercise 15 entries across 5 tiers × 3 pace modes (verified offline: `20` integration tests passing).

---

## 3. G47.2 — GPU Holographic Summon Renderer / Scene 11 (`ef-gpu-holo-summon-render`)

[`crates/ef-gpu-holo-summon-render`](../../crates/ef-gpu-holo-summon-render/src/lib.rs) implements live RTX 4090 **Scene 11** on `wgpu 30.0.2` using the established `#[cfg(not(target_arch = "wasm32"))]` / `skipped_no_adapter` CI fallback pattern documented in [RTX4090_PATHTRACE_HOSIERY_AND_VRM_SUMMONS.md](RTX4090_PATHTRACE_HOSIERY_AND_VRM_SUMMONS.md):

- **Validated WGSL Compute Shader**: [`scene11_holo_summon.wgsl`](../../crates/ef-gpu-holo-summon-render/src/scene11_holo_summon.wgsl) executes strictly core WGSL (entry point `cs_holo_summon_render`, zero optional extensions) combining volumetric Fresnel/scanline holographic silhouette shading, dual-layer sheer silk/fishnet hosiery anisotropy (`alpha_cutoff` masked specular), and iridescent bevel card-foil pedestals with a 64-byte 16-byte-aligned `HoloSummonUniforms` struct validated fail-closed via `ef_shader_lab::reflector::validate_and_reflect_wgsl`.
- **Zero-Leak Memory Auditing**: Audits transient GPU buffers via `ef-gpu-arena-verifier` (`0` leaked bytes, `0` NaN/Inf texels).
- **CPU Reference Parity & Live RTX 4090 Verification**: Compares live Vulkan compute output against an exact CPU reference renderer targeting `>= 40.0 dB` PSNR (verified on `NVIDIA GeForce RTX 4090`, Vulkan, `256x256`: `psnr=90.28 dB`, `ssim=1.00000`, `max_delta=1`, `nan=0`, `leak=0`, `12` integration tests passing, plus graceful `skipped_no_adapter` CI fallback).
- **Typed Showcase Entrypoints**: `run_gpu_holo_summon_showcase()`, `run_gpu_holo_summon_showcase_with_mode(...)`, and `run_gpu_holo_summon_showcase_json()` ([`report.rs`](../../crates/ef-gpu-holo-summon-render/src/report.rs)).

---

## 4. G47.3 — Dynamic Board Clarity Governor (`ef-board-clarity-governor`)

[`crates/ef-board-clarity-governor`](../../crates/ef-board-clarity-governor/src/lib.rs) operates independently of G47.1 and G47.2 so all three crates compile in parallel while bridging existing tabletop UX and swarm foundations:

| Module | Key Public API | Core Invariant |
| --- | --- | --- |
| [`error.rs`](../../crates/ef-board-clarity-governor/src/error.rs) | `BoardClarityError` | Fail-closed typed errors for invalid viewports, zero arrow budgets, invalid occlusion caps, `> 600 ms` storm caps, and upstream failures. |
| [`hitbox.rs`](../../crates/ef-board-clarity-governor/src/hitbox.rs) | `ViewportDimensions`, `InteractiveElementKind`, `HitboxRect`, `GovernedHitbox`, `HitboxGovernorReport`, `govern_board_hitboxes` | Guarantees `>= 48x64 px` card/commander plates and `>= 44x44 px` token cluster badges under 1,024+ token swarms, paginating rows on compact/mobile viewports instead of shrinking hitboxes. |
| [`contrast.rs`](../../crates/ef-board-clarity-governor/src/contrast.rs) | `HaloTargetRole`, `ContrastHaloSpec`, `ProfileHaloAudit`, `MultiProfileContrastReport`, `select_contrast_halo_for_backdrop`, `audit_profile_contrast_halos`, `audit_all_color_vision_profiles` | Verifies WCAG 2.1 AA (`>= 4.50:1`) across `Standard`, `Protanopia`, `Deuteranopia`, and `Tritanopia`, plus AAA (`>= 7.00:1`) for `HighContrast` across 6 UI roles × 2 backdrops (dark HUD + bright `#DDE8FF` summon flash), preserving unique non-color shape glyphs. |
| [`arrows.rs`](../../crates/ef-board-clarity-governor/src/arrows.rs) | `DEFAULT_FOUR_PLAYER_ARROW_BUDGET`, `SeatArrowSummary`, `DeclutteredArrowReport`, `declutter_four_player_arrows` | Bundles matching `(kind, source, target)` arrows via `ef-arena-table-ux`, enforces auto-spaghetti filtering (`<= 6` visible arrows), prioritizes lethal threats and hovered targets, and records exact per-seat suppressed/lethal counts. |
| [`occlusion.rs`](../../crates/ef-board-clarity-governor/src/occlusion.rs) | `SafeZoneKind`, `SafeZoneRect`, `SummonSilhouetteInput`, `ClampedSummonSilhouette`, `OcclusionGovernorReport`, `derive_safe_zones_from_layout`, `clamp_summon_silhouettes` | Extracts 6 protected safe zones from `BattlefieldLayout`, clamps area-weighted occlusion (`<= 0.30` default), enforces `TacticalFlatOverlay` ghost limits (`opacity <= 0.25`, `elevation == 0.0`), and hides all silhouettes (`0.0`) under `instant_skip`. |
| [`storm.rs`](../../crates/ef-board-clarity-governor/src/storm.rs) | `MAX_COMBO_STORM_DURATION_MS`, `INSTANT_SKIP_DURATION_MS`, `StormPlaybackMode`, `CompressedStormBeat`, `StormPlaybackPlan`, `StormParityVerification`, `plan_combo_storm`, `verify_storm_skip_parity` | Collapses consecutive LIFO stack triggers via `compress_stack_lifo`, guarantees total animated duration `<= 600 ms`, enforces `0 ms` instant skip, and proves bit-exact terminal digest and resolution-order parity. |
| [`report.rs`](../../crates/ef-board-clarity-governor/src/report.rs) | `SHOWCASE_SWARM_TOKEN_COUNT`, `BoardClarityGovernorReport`, `run_board_clarity_governor_showcase`, `run_board_clarity_governor_showcase_json` | Combines all 5 governor checks with live upstream `ef-tabletop-hud-ux`, `ef-arena-telemetry-hud`, and `ef-gpu-ecs-swarms` showcases into a single deterministic FNV-1a sealed report. |

### 4.1 Upstream Workspace Bridges

- [`ef-tabletop-hud-ux`](../../crates/ef-tabletop-hud-ux/src/lib.rs) — Lossless permanent grouping into tapped, summoning-sick, and counter sub-buckets (`group_board_permanents`) and showcase verification.
- [`ef-gpu-ecs-swarms`](../../crates/ef-gpu-ecs-swarms/src/lib.rs) — 120-frame GPU sub-ECS soak validating `>= 1,024` live tokens, `< 500` bps host CPU overhead, and `0` leaked arena bytes (`run_gpu_ecs_swarm_showcase`).
- [`ef-arena-table-ux`](../../crates/ef-arena-table-ux/src/lib.rs) — `BattlefieldLayout`, `TacticalClarityMode`, `TACTICAL_GHOST_MAX_OPACITY`, `build_arrow_set`, `format_arrow_label`, and `compress_stack_lifo`.
- [`ef-arena-telemetry-hud`](../../crates/ef-arena-telemetry-hud/src/lib.rs) — 5 `ColorVisionProfile` definitions, `compute_wcag_contrast_ratio_x100`, `build_accessible_mana_palette`, `all_shape_glyphs_unique`, `recommended_clarity_mode`, and `build_arena_telemetry_hud`.

### 4.2 Contrast Halo Policy

When an intense holographic summon flash lifts the backdrop behind a bright mana or token badge (e.g., `#F4F1DE` over `#DDE8FF`), direct foreground-vs-backdrop contrast drops below `4.50:1`. `select_contrast_halo_for_backdrop` deterministically selects the stronger outer stroke between obsidian (`#0A0D12`, `2.0 px` / `3.0 px` for `HighContrast`) and alabaster (`#F8FAFC`), maximizing `min(fg_vs_halo, halo_vs_bg)` so every badge remains legible across all 5 color-vision profiles without sacrificing faction hue cues.

### 4.3 Combo-Storm Compression & `0 ms` Skip Invariant

`plan_combo_storm` computes a strictly timing-independent `final_state_digest` over:

- raw entry count and compressed cluster count,
- cumulative damage, life gain, and cards drawn,
- exact flattened LIFO `resolved_member_order`.

Because animated playback durations are proportionally scaled into `0..=600 ms` without reordering or merging non-adjacent entries, `verify_storm_skip_parity` guarantees `animated.final_state_digest == skipped.final_state_digest` and identical member resolution order between `CompressedAnimated` and `InstantSkip` (`0 ms`).

---

## 5. Offline Verification Commands

```bash
export CARGO_NET_OFFLINE=true

cargo fmt -p ef-board-clarity-governor -- --check
cargo clippy --offline -p ef-board-clarity-governor --all-targets -- -D warnings
cargo clippy --offline -p ef-board-clarity-governor --target wasm32-unknown-unknown -- -D warnings
cargo test --offline -p ef-board-clarity-governor
```

For G47.1 and G47.2 verification:

```bash
cargo fmt -p ef-holo-summon-director -p ef-gpu-holo-summon-render -- --check
cargo clippy --offline -p ef-holo-summon-director --target wasm32-unknown-unknown -- -D warnings
cargo test --offline -p ef-holo-summon-director
cargo test --offline -p ef-gpu-holo-summon-render -- --nocapture
```
