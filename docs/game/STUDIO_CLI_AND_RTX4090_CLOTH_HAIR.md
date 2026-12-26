# Asset Studio CLI Bridge, RTX 4090 Cloth/Hair Compute, and Formal Proof Ratchet IV

This specification documents the G40 engineering slice uniting three offline-verifiable subsystems:

1. **Declarative `clap 4.6` Asset Studio CLI Bridge** ([`ef-studio-cli-bridge`](../../crates/ef-studio-cli-bridge/src/lib.rs)) unifying seven studio crates behind seven typed subcommands, deterministic signed workflow manifests, and reverse-order rollback safety.
2. **RTX 4090 Scenes 7 & 8 Compute Verification** ([`ef-gpu-cloth-hair-compute`](../../crates/ef-gpu-cloth-hair-compute/src/lib.rs)) running two `naga 30.0.2`-validated WGSL compute shaders registered in [`ef-shader-lab`](../../crates/ef-shader-lab/src/catalog.rs) over live `wgpu 30.0.2` compute queues with arena leak checking.
3. **Formal Proof Ratchet IV** extending Lean 4, Verus, and Kani 0.68.0 coverage across draft card conservation, integer Elo/Glicko-2 bounds, matchmaking monotonicity, reward idempotency, XPBD cloth pin immutability, and LSS hair segment bounds.

Related design documents:

- [CLAP_CLI_AND_PLAYABLE_SHELL.md](CLAP_CLI_AND_PLAYABLE_SHELL.md)
- [ASSET_TOOLING_AND_BEVY_STUDIO.md](ASSET_TOOLING_AND_BEVY_STUDIO.md)
- [HAIR_CLOTH_HOSIERY_SPEC.md](HAIR_CLOTH_HOSIERY_SPEC.md)
- [AUDIO_VFX_CHOREOGRAPHY.md](AUDIO_VFX_CHOREOGRAPHY.md)
- [FORMAL_VERIFICATION_STANDARDS.md](FORMAL_VERIFICATION_STANDARDS.md)

---

## 1. Architecture Overview

```mermaid
flowchart LR
    subgraph CLI["ef-studio-cli-bridge (clap 4.6 Derive)"]
        CMD["StudioCommand (7 Subcommands)\ninspect-scene | validate-rig\ncheck-card-bundle | bake-assets\npreview-vfx | cue-audio | run-workflow"]
        EXEC["Workflow Executor\n6 Ordered Stages + StagingTracker\nReverse-Order Rollback"]
        SIG["StudioWorkflowArtifact\nCanonical FNV-1a Digest\nef-studio-sig-v1 Signature"]
    end

    subgraph STUDIO["7 Bridged Studio Crates"]
        SC["ef-scene-studio"]
        AP["ef-asset-pipeline"]
        AB["ef-asset-baker"]
        RA["ef-rig-anim"]
        VX["ef-vfx-timeline"]
        AD["ef-audio-director"]
        CA["ef-card-assets"]
    end

    subgraph GPU["RTX 4090 Scenes 7 & 8 (wgpu 30.0.2)"]
        SL["ef-shader-lab\nCLOTH_HAIR_COMPUTE_SHADERS (2)\nnaga 30.0.2 Validation"]
        S7["Scene 7: xpbd_cloth_solve.wgsl\n16x16 Cloth Patch, 30 Frames"]
        S8["Scene 8: lss_hair_strand_step.wgsl\n32 Strands x 8 Nodes, 30 Frames"]
        AV["ef-gpu-arena-verifier\n0 NaN, 0 Leaked Bytes"]
    end

    subgraph FV["Formal Proof Ratchet IV"]
        LN["Lean 4\nDraftRatingAndClothBounds.lean"]
        VR["Verus\ndraft_rating_and_cloth_invariants.rs"]
        KN["Kani 0.68.0\ndraft_rating_cloth_proofs.rs"]
        PR["formal/proof-ratchet.json"]
    end

    CMD --> EXEC
    EXEC --> SC
    EXEC --> AP
    EXEC --> AB
    EXEC --> RA
    EXEC --> VX
    EXEC --> AD
    EXEC --> CA
    EXEC --> SIG

    SL --> S7
    SL --> S8
    S7 --> AV
    S8 --> AV

    LN --> PR
    VR --> PR
    KN --> PR
```

---

## 2. Declarative `clap 4.6` Asset Studio CLI Bridge

[`crates/ef-studio-cli-bridge`](../../crates/ef-studio-cli-bridge/src/lib.rs) enforces `#![forbid(unsafe_code)]`, introduces zero new external crates, and exposes `StudioCli` with a global `--json` flag accepted before or after any subcommand.

### 2.1 Subcommands & Bridged Crates

| Subcommand | CLI Module Variant | Primary Bridged Crates | Deterministic Output / Gate |
| --- | --- | --- | --- |
| `inspect-scene` | [`StudioCommand::InspectScene`](../../crates/ef-studio-cli-bridge/src/cli.rs) | `ef-scene-studio` | Validates `EfSceneDoc` hierarchy, computes FNV-1a scene digest, inspects selected node properties |
| `validate-rig` | [`StudioCommand::ValidateRig`](../../crates/ef-studio-cli-bridge/src/cli.rs) | `ef-rig-anim`, `ef-asset-pipeline` | Validates 19-bone VRM skeleton FK poses, extracts 8+ cloth-collider capsules, samples Stage3D beat clip, checks `LodBudget` |
| `check-card-bundle` | [`StudioCommand::CheckCardBundle`](../../crates/ef-studio-cli-bridge/src/cli.rs) | `ef-card-assets`, `ef-asset-pipeline` | Renders card SVGs, packs PoT atlas, builds audio stem graph, validates unified `AssetPipelineManifest` |
| `bake-assets` | [`StudioCommand::BakeAssets`](../../crates/ef-studio-cli-bridge/src/cli.rs) | `ef-asset-baker`, `ef-card-assets`, `ef-asset-pipeline` | Bakes layered key-art PNGs + PBR foil maps, 19-bone VRM `.glb` rigs, and optional Voicebox `.wav` packs (or in-memory audio graph validation) |
| `preview-vfx` | [`StudioCommand::PreviewVfx`](../../crates/ef-studio-cli-bridge/src/cli.rs) | `ef-vfx-timeline` | Compiles, validates, and steps `ChoreographyPlayer` across `cinematic`, `fast-turbo`, and `instant-tactical-skip` (`0 ms` blocking) |
| `cue-audio` | [`StudioCommand::CueAudio`](../../crates/ef-studio-cli-bridge/src/cli.rs) | `ef-audio-director` | Steps `CombatMusicDirector` (`hss`, `jvi`, `xlu`, `pnc`, `amp`), verifies ducking/recovery, enforces fail-closed `Commercial` voice licensing gate |
| `run-workflow` | [`StudioCommand::RunWorkflow`](../../crates/ef-studio-cli-bridge/src/cli.rs) | All 7 studio crates | Executes all 6 ordered pipeline stages, emits signed `StudioWorkflowArtifact`, rolls back cleanly on any failure |

Typed `ValueEnum` arguments (`ProfileArg`, `PaceArg`, `ChoreographyArg`, `AlbumArg`, `ScopeArg`) reject invalid values during parsing, while semantic guards in [`pipeline.rs`](../../crates/ef-studio-cli-bridge/src/pipeline.rs) return typed [`StudioBridgeError`](../../crates/ef-studio-cli-bridge/src/error.rs) variants on empty IDs, non-positive scales, zero dimensions, or zero step intervals.

### 2.2 Ordered Workflow Execution, Signing, and Rollback Safety

[`execute_workflow`](../../crates/ef-studio-cli-bridge/src/pipeline.rs) runs six sequential stages:

1. `inspect_scene`
2. `validate_rig`
3. `check_card_bundle`
4. `bake_assets`
5. `preview_vfx`
6. `cue_audio`

Every run seals a [`StudioWorkflowArtifact`](../../crates/ef-studio-cli-bridge/src/pipeline.rs) containing:

- Schema version (`WORKFLOW_ARTIFACT_SCHEMA_VERSION = 1`), workflow ID, uppercase set code, and enforced `DistributionProfile`.
- Ordered `StageExecutionRecord` entries with status (`succeeded`, `failed`, `rolled_back`, `skipped`), artifact counts, byte totals, stage FNV-1a sub-digests, and diagnostic `wall_elapsed_us`.
- **Canonical Determinism**: `compute_artifact_digest` normalizes `wall_elapsed_us`, `total_wall_elapsed_us`, `manifest_digest`, and `signature` before computing the 64-bit FNV-1a digest and formatting `ef-studio-sig-v1:<16-hex>`. Repeated identical runs produce byte-for-byte identical canonical digests and signatures.
- **Fail-Closed Verification**: `verify_workflow_artifact` rejects tampered payloads (`ManifestDigestMismatch`) and tampered signature strings (`ManifestSignatureMismatch`).
- **Reverse-Order Rollback**: `StagingTracker` records every filesystem file and directory created during staged runs. If any stage fails (including a fail-closed `Commercial` voice gate rejection), all created files and empty directories are removed in reverse order, completed upstream stages flip to `StageStatus::RolledBack`, downstream stages record `StageStatus::Skipped`, and the signed manifest captures all `validation_errors` and `rollback_actions` without writing the success manifest file to `--manifest-out`.

### 2.3 Showcase Reporting

[`report.rs`](../../crates/ef-studio-cli-bridge/src/report.rs) provides `run_studio_cli_bridge_showcase() -> StudioCliBridgeReport` and `run_studio_cli_bridge_showcase_json() -> Result<String, StudioBridgeError>`, covering all 7 subcommands, all 7 bridged crates, the 15-timeline VFX suite check, adaptive audio ducking/licensing audits, and signed workflow verification.

---

## 3. RTX 4090 Scenes 7 & 8: XPBD Cloth & LSS Hair Compute

[`crates/ef-gpu-cloth-hair-compute`](../../crates/ef-gpu-cloth-hair-compute/src/lib.rs) extends offscreen hardware verification with two new `wgpu 30.0.2` compute scenes backed by `naga 30.0.2`-validated WGSL shaders registered in `CLOTH_HAIR_COMPUTE_SHADERS` inside [`crates/ef-shader-lab/src/catalog.rs`](../../crates/ef-shader-lab/src/catalog.rs):

| Scene | WGSL Compute Shader | Dispatched Workload | Verified Invariants |
| --- | --- | --- | --- |
| **Scene 7 (Cloth)** | [`xpbd_cloth_solve.wgsl`](../../crates/ef-shader-lab/assets/shaders/xpbd_cloth_solve.wgsl) | 16x16 cloth patch across 30 frames (`ef-gpu-cloth-hair-compute` [`scene7_cloth.rs`](../../crates/ef-gpu-cloth-hair-compute/src/scene7_cloth.rs)) | Distance + bend XPBD step with wind, gravity, pin mask, capsule collision, NaN clamp, CPU parity bound, `0` NaN, `0` leaked arena bytes |
| **Scene 8 (Hair)** | [`lss_hair_strand_step.wgsl`](../../crates/ef-shader-lab/assets/shaders/lss_hair_strand_step.wgsl) | 32 hair strands x 8 nodes across 30 frames (`ef-gpu-cloth-hair-compute` [`scene8_hair.rs`](../../crates/ef-gpu-cloth-hair-compute/src/scene8_hair.rs)) | Root-to-tip follow-the-leader length projection, scalp capsule clearance, specular tangent update, `0` NaN, `0` leaked arena bytes |

Keeping `CLOTH_HAIR_COMPUTE_SHADERS` separate from `ShaderId::ALL` preserves existing 9-shader catalog assertions across `ef-engine-mcp` and `ef-game-app` while still validating, reflecting, and cross-compiling both compute shaders via `validate_cloth_hair_compute_shaders()` across SPIR-V, MSL, and WGSL backends.

[`crates/ef-gpu-cloth-hair-compute/src/report.rs`](../../crates/ef-gpu-cloth-hair-compute/src/report.rs) reports the detected hardware adapter name, execution backend kind (`live_hardware_gpu` on RTX 4090), shader reflection summaries, combined non-finite count (`0`), combined leaked arena bytes (`0`), and a deterministic 64-bit FNV-1a digest.

---

## 4. Formal Proof Ratchet IV

G40 extends formal verification monotonically above the [`formal/proof-ratchet.json`](../../formal/proof-ratchet.json) baseline (`26` Kani harnesses, `44` Verus proof fns, `67` Lean theorems) with zero formal escapes (`sorry`, `axiom`, `admit()`, `assume()`, `#[verifier::external_body]`, `kani::assume`, `kani::any_where`, `kani::stub`):

| Verification Engine | New Module | Covered Properties |
| --- | --- | --- |
| **Lean 4** | [`formal/lean/DraftRatingAndClothBounds.lean`](../../formal/lean/DraftRatingAndClothBounds.lean) | 8-player draft pick conservation, full pod card conservation, L-R-L pass bijection/involution/bounds, integer Elo zero-sum conservation, floor/band clamping & monotonicity, XPBD pinned vertex immutability & edge-length clamp idempotence, LSS hair segment non-degeneracy & idempotence |
| **Verus** | [`formal/verus/draft_rating_and_cloth_invariants.rs`](../../formal/verus/draft_rating_and_cloth_invariants.rs) | Draft pack conservation and L-R-L pass bijection, matchmaking wait-time band monotonicity and symmetric pair admissibility, ranked reward claim idempotency and tier monotonicity, GPU cloth buffer offset bounds and pin immutability, hair segment buffer bounds and non-degeneracy |
| **Kani 0.68.0** | [`crates/ef-formal-proofs/src/draft_rating_cloth_proofs.rs`](../../crates/ef-formal-proofs/src/draft_rating_cloth_proofs.rs) | 4 constructive zero-assumption harnesses: draft conservation, rating floor/cap conservation, XPBD damping clamp and pin immutability, and LSS hair segment length clamp |

All four new Kani harnesses avoid `kani::assume` and wide `memcmp` expansions so every harness completes cleanly well inside the `<30 s` budget.

---

## 5. Offline Verification

Run all G40 verification commands offline:

```sh
export CARGO_NET_OFFLINE=true

# DAB-1512: Asset Studio CLI bridge
cargo fmt -p ef-studio-cli-bridge -- --check
cargo clippy -p ef-studio-cli-bridge --all-targets --offline -- -D warnings
cargo test --offline -p ef-studio-cli-bridge

# DAB-1511: Shaders and RTX 4090 Scenes 7 & 8 compute
cargo fmt -p ef-shader-lab -p ef-gpu-cloth-hair-compute -- --check
cargo clippy -p ef-shader-lab -p ef-gpu-cloth-hair-compute --all-targets --offline -- -D warnings
cargo test --offline -p ef-shader-lab
cargo test --offline -p ef-gpu-cloth-hair-compute

# DAB-1513: Formal Proof Ratchet IV
cargo fmt -p ef-formal-proofs -- --check
cargo clippy -p ef-formal-proofs --all-targets --offline -- -D warnings
cargo test --offline -p ef-formal-proofs
```
