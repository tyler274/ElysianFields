# Meta-Campaign Hub & Production Operations Architecture

Authoritative engineering specification uniting Elysian Fields' **Cross-Genre Astral Express Meta-Campaign Hub (`ef-campaign-meta`)** with its **four Production-Ops crates (`ef-asset-baker`, `ef-mtg-bulk`, `ef-lfs-publisher`, `ef-gpu-golden`)**, the expanded **29-tool `ef-cli` / `ef-engine-mcp` automation surface (`#25`–`#29`)**, the **17/17 `ci verify` gate matrix (`#14`–`#17`)**, and **Pillar 8 (`campaign_meta_and_production_ops`)** of the **8-pillar `ef-game-app`** vertical slice.

Companion specifications: [`ARCHITECTURE.md`](./ARCHITECTURE.md) · [`INSCRYPTION_META_DESIGN.md`](./INSCRYPTION_META_DESIGN.md) · [`CARD_ASSET_PRODUCTION.md`](./CARD_ASSET_PRODUCTION.md) · [`MTG_IMPORTER_AND_LFS_ASSETS.md`](./MTG_IMPORTER_AND_LFS_ASSETS.md) · [`DIFFERENTIAL_TESTING_FRAMEWORK.md`](./DIFFERENTIAL_TESTING_FRAMEWORK.md) · [`HSR_PLANAR_SETS.md`](./HSR_PLANAR_SETS.md) · [`STAGE3D_VTUBER_BRIDGE.md`](./STAGE3D_VTUBER_BRIDGE.md) · [`HAIR_CLOTH_HOSIERY_SPEC.md`](./HAIR_CLOTH_HOSIERY_SPEC.md) · [`PATH_TRACING_NEURAL_RENDERING.md`](./PATH_TRACING_NEURAL_RENDERING.md) · [`ASSET_TOOLING_AND_BEVY_STUDIO.md`](./ASSET_TOOLING_AND_BEVY_STUDIO.md) · [`ASSET_AND_AUDIO_PIPELINE.md`](./ASSET_AND_AUDIO_PIPELINE.md) · [`UNIVERSAL_MTG_ENGINE_AND_MCP.md`](./UNIVERSAL_MTG_ENGINE_AND_MCP.md) · [`ENDGAME_ROGUELIKE.md`](./ENDGAME_ROGUELIKE.md).

---

## 0. Architectural Scope & Clean-Room Invariants

The **5 new crates** documented here expand the Elysian Fields game subsystem from **34 crates** to **39 crates** (**32 headless pure-Rust crates** + **7 ECS presentation/app crates**). Every crate in this layer obeys five non-negotiable engineering invariants:

1. **Zero-GPU, zero-network headless execution:** `ef-campaign-meta`, `ef-asset-baker`, `ef-mtg-bulk`, `ef-lfs-publisher`, and `ef-gpu-golden` compile strictly on CPU-only runners (`edition = "2024"`, `[lints] workspace = true`) with zero GPU driver, windowing, audio-device, or runtime network dependencies.
2. **Offline determinism & FNV-1a digest locks:** Identical inputs and configs produce byte-identical manifests, `.glb` rigs, PNG plates, PCM `.wav` cues, worklist shards, pack indices, and 64-bit FNV-1a checksums (`offset_basis = 0xcbf2_9ce4_8422_2325`, `prime = 0x0000_0100_0000_01b3`) across repeated runs.
3. **Fail-closed safety boundaries:** Tampered campaign saves, early-arc Spoiler Firewall leaks, un-cleared commercial cloned voices, coverage ratchet regressions, untracked non-LFS binaries above `100 KiB`, shell metacharacters in upload plans, and HDR NaN/Inf pixels all fail closed with typed `thiserror` errors and non-zero CI exits.
4. **Zero shell execution & zero auto-push:** Production-Ops tools emit discrete argv arrays (`GitLfsStep`) and typed `ToolInvocationPlan` payloads only; no crate invokes a shell interpreter, runs subprocesses automatically, or pushes remote objects.
5. **Product isolation:** The Parlor Car's `DormantClinicCartridgeSlot` always reports `StationAccess::DormantDecoupled`, maintaining zero compile-time or runtime coupling to the separate clinical product crates (see [`ARCHITECTURE.md`](./ARCHITECTURE.md) §5).

```mermaid
flowchart TB
    subgraph Campaign["Cross-Genre Meta-Campaign Hub (ef-campaign-meta)"]
        HUB["ParlorCarHubState\n6 Stations (Clinic ALWAYS DormantDecoupled)"]
        DAG["6-World Progression DAG\n23 Volumes · 51 Stage3D Act Slots\n5 Trailblazer Aspects"]
        FW["Spoiler Firewall\n(delegates to ef-stage3d-core)"]
        SAVE["CampaignSaveFile\nFNV-1a Tamper-Checked JSON"]
        HUB --> DAG --> FW --> SAVE
    end

    subgraph Baker["Production Asset Baker (ef-asset-baker)"]
        ART["Layered Key-Art & PBR Foil\n(albedo / roughness / metallic PNG\n+ Craft-Suite Plans)"]
        RIG["19-Bone VRM glTF 2.0 .glb\n(ef-rig-anim + 8 Capsules\n+ HosierySidecarSpec)"]
        VB["Offline Voicebox Line Pack\n(24 kHz PCM .wav + Fail-Closed\nCommercial Voice Gate)"]
        SETS["All 4 Expanded Sets (316 Cards)\nPEN 246 · PE2 30 · XLU 20 · AMP 20"]
        SETS --> ART
        SETS --> RIG
        SETS --> VB
    end

    subgraph Bulk["Bulk MTG Importer (ef-mtg-bulk)"]
        CORP["100-Card Archetype Corpus\n+ Synthetic Scale Generator"]
        CHUNK["Chunked AtomicCards Engine\n(28k+ Target Scale)"]
        RATCH["CoverageRatchetBaseline\n(Fail-Closed Thresholds)"]
        SHARD["Disjoint BulkSwarmCampaignPlan\n(Balanced Lane Sharding)"]
        CORP --> CHUNK --> RATCH --> SHARD
    end

    subgraph Pub["Git-LFS Promoter & Publisher (ef-lfs-publisher)"]
        PROM["promote_dist_to_lfs_stage\ndist/card_assets -> assets/generated_cards"]
        IDX["pack_index.json\n(SHA-256 OIDs + CdnPackIndex)"]
        DELTA["LfsDeltaPlan\n(Zero-Duplicate-Upload Diff)"]
        ARGV["LfsUploadPlan\n(argv-only git lfs · No Auto-Push)"]
        PROM --> IDX --> DELTA --> ARGV
    end

    subgraph Golden["Multi-Backend GPU Golden Ratchet (ef-gpu-golden)"]
        SPEC["GoldenCaptureSpec\nVulkan · DX12 · Metal · WebGPU · SW"]
        GRATCH["Monotonic PSNR / SSIM /\nOKLab-Edge Ratchet + NaN Guard"]
        HMAP["Diff-Heatmap PNG Emitter\n+ LFS Audit (gpu_goldens)"]
        SPEC --> GRATCH --> HMAP
    end

    subgraph Gate["Integration & Verification Layer"]
        MCP["ef-cli & ef-engine-mcp\n29 Typed Tools (#25-#29)\n17/17 CI Verify Gates (#14-#17)"]
        APP["ef-game-app\n8-Pillar Vertical Slice\n(Pillar 8: campaign_meta_and_production_ops)"]
    end

    ART --> PROM
    RIG --> PROM
    VB --> PROM
    HMAP --> PROM
    Campaign --> MCP
    Baker --> MCP
    Bulk --> MCP
    Pub --> MCP
    Golden --> MCP
    MCP --> APP
```

---

## 1. Cross-Genre Meta-Campaign Hub (`ef-campaign-meta`)

`ef-campaign-meta` operationalizes the diegetic *Inscryption*-inspired framing designed in [`INSCRYPTION_META_DESIGN.md`](./INSCRYPTION_META_DESIGN.md) as a pure-Rust, serializable state machine bridging `ef-hsr-sets`, `ef-story-duel`, `ef-stage3d-core`, `ef-roguelike-core`, and `ef-roguelike-pvpve`.

### 1.1 Astral Express Parlor Car Stations (`src/hub.rs`)

`build_parlor_car_hub(state: &CampaignState) -> ParlorCarHubState` projects the player's current progression into six physical diegetic stations (`StationDescriptor { station, label, access, target_mode_note }`) plus `active_station: ParlorCarStation`:

| `ParlorCarStation` Variant | Physical Diegetic Object | Primary Mode / Crate Integration | `StationAccess` Policy |
| --- | --- | --- | --- |
| **`DuelTable`** | Inlaid brass holographic duel table | Story Duels, Boss Phase Sagas, and 4-player Commander Pods (`ef-story-duel`, `ef-tabletop-3d`) | `Available` from prologue onward |
| **`Stage3dProjector`** | Rear panoramic observation window proscenium | 51 acted 3D stage-play slots across 23 volumes (`ef-stage3d-core`, `ef-vrm-stage`) | `Available` from prologue onward |
| **`DivergentUniverseTerminal`** | Pulsing Simulated / Divergent Universe console | 3-plane roguelike DAG, Currency Wars & Trashy Raccoon PvPvE (`ef-roguelike-core`, `ef-roguelike-pvpve`) | `Locked { reason }` until Herta Space Station onboarding completes, then `Available` |
| **`DeckWorkbench`** | Curio & Light Cone anomaly workbench | Campaign-scoped deck mutations (Light Cone Etcher, Stellaron Crucible, Memory Prism, Sacrificial Ledger) | `Available` once starter deck is granted (locked only if prerequisite not met) |
| **`DataBankArsArcanum`** | Express Data Bank scholar terminal | Spoiler-firewalled *Dramatis Personae*, *Ars Arcanum*, and card lore dossiers | `Available` (content filtered monotonically by `completed_worlds`) |
| **`DormantClinicCartridgeSlot`** | Sealed brass diagnostic cartridge reader | Unmounted external cartridge placeholder | **ALWAYS `StationAccess::DormantDecoupled`** — never unlocked by campaign state |

> **Architectural Isolation Guarantee:** `build_parlor_car_hub` unconditionally emits `StationAccess::DormantDecoupled` for `DormantClinicCartridgeSlot`. No chapter completion, save flag, or Commander aspect can ever mount or query clinical crates from the game client.

### 1.2 Six-World Progression DAG (`src/progression.rs`)

Campaign progression forms a strict directed acyclic graph across all **6 HSR worlds**, **23 adapted volumes**, and **51 `Stage3dAct` slots**, pairing each world with **Trailblazer Commander Path unlocks** and *Inscryption*-style cross-genre shifts:

```mermaid
flowchart LR
    HSS["1. HertaSpaceStation\nPrologue · Destruction\n(Starter Aspect)"]
    JRL["2. JariloVI\nBook 1 · Preservation\n(Strict Firewall)"]
    XLU["3. XianzhouLuofu\nBook 2 · Hunt/Abundance Flex\n(Strict Firewall)"]
    PEN["4. Penacony\nBook 3 · Harmony\n(Strict Firewall)"]
    AMP["5. Amphoreus\nBooks 4A-4B · Remembrance\n(Strict Firewall)"]
    PLN["6. Planarcadia\nBooks 5A-5B · ModalFiveColor\n(Meta-Finale Unlocked)"]

    HSS --> JRL --> XLU --> PEN --> AMP --> PLN
```

| Order | `WorldArc` Variant | Volume / Book Scope | Trailblazer Aspect Unlock (`TrailblazerAspect`) | Signature `GenreBeatKind` Flow | Spoiler Firewall Tier |
| --- | --- | --- | --- | --- | --- |
| 1 | **`HertaSpaceStation`** | Prologue & introductory novella slots | `Destruction` *(starter)* | `StoryDuel` → `Stage3dAct` → `RoguelikeExpedition` | **Strict** (no late-arc reveal) |
| 2 | **`JariloVI`** | Book 1 cycle + companion slots | `Preservation` | `Stage3dAct` → `StoryDuel` → `BossPhaseSaga` | **Strict** (no late-arc reveal) |
| 3 | **`XianzhouLuofu`** | Book 2 cycle + companion slots | — *(flexes existing aspects + Hunt/Abundance allies)* | `Stage3dAct` → `CurrencyWarsMatch` → `BossPhaseSaga` | **Strict** (no late-arc reveal) |
| 4 | **`Penacony`** | Book 3 cycle + Dreamscape pod slots | `Harmony` | `Stage3dAct` → `StoryDuel` → `CurrencyWarsMatch` → `BossPhaseSaga` | **Strict** (no late-arc reveal) |
| 5 | **`Amphoreus`** | Books 4A–4B cycles + memory-loop slots | `Remembrance` | `Stage3dAct` → `RoguelikeExpedition` → `BossPhaseSaga` → `MetaTwist` | **Strict** (zero early leak) |
| 6 | **`Planarcadia`** | Books 5A–5B finale cycles | `ModalFiveColor` | `Stage3dAct` → `MetaTwist` → `BossPhaseSaga` | **Unlocked** (finale permitted in-story) |

#### Core Progression Types & Transitions

- **`GenreBeatKind`:** Exhaustive 6-variant enum modeling cross-genre pacing (`StoryDuel`, `Stage3dAct`, `RoguelikeExpedition`, `CurrencyWarsMatch`, `BossPhaseSaga`, `MetaTwist`).
- **`CampaignChapterNode`:** `{ chapter_id, world, volume_number: u8, book_number: u8, title, genre_beat, stage3d_act_slot_ids: Vec<String>, unlocks_aspect: Option<TrailblazerAspect>, prerequisite_worlds: Vec<WorldArc>, summary }`.
- **`canonical_campaign_chapters() -> Vec<CampaignChapterNode>`:** Materializes the complete **6-world / 23-volume / 51-Stage3D-act-slot** catalog and all **5 Trailblazer aspects** (`Destruction`, `Preservation`, `Harmony`, `Remembrance`, `ModalFiveColor`).
- **`advance_chapter(state: &mut CampaignState, chapter_id: &str) -> Result<AdvanceOutcome, CampaignMetaError>`:** Validates chapter existence and ensures every `prerequisite_world` is present in `state.completed_worlds` (rejecting out-of-order jumps cleanly), records completion, unlocks any associated `TrailblazerAspect`, updates `total_stage3d_acts_unlocked`, and marks the owning `WorldArc` completed once all its chapters are cleared.

### 1.3 Strict Book 1–4B Spoiler Firewall

`verify_campaign_spoiler_firewall(chapters: &[CampaignChapterNode]) -> Result<(), CampaignMetaError>` audits every early-arc chapter (`book_number` covering Prologue through Books 4A–4B) by delegating directly to **`ef_stage3d_core::check_spoiler_firewall`**:

- **Zero duplicated token literals:** Reusing `ef-stage3d-core`'s authoritative validator keeps the single Spoiler Firewall rule set synchronized across stage plays, card assets, and campaign metadata — and prevents any late-arc narrator reveal token from appearing anywhere in `ef-campaign-meta` source code or docs.
- **Fail-closed behavior:** Any injected leak in an early-arc `title`, `summary`, or `stage3d_act_slot_id` returns a typed `CampaignMetaError` before the chapter or hub card can be presented.

### 1.4 FNV-1a Checksummed Save Persistence (`src/save.rs`)

| Symbol | Role & Contract |
| --- | --- |
| **`CampaignSaveFile`** | `{ schema_version: String, state: CampaignState, checksum_fnv1a: u64 }` |
| **`fnv1a_state_checksum(state: &CampaignState) -> u64`** | Deterministic 64-bit FNV-1a digest over canonically serialized `CampaignState` (sorted `BTreeSet` collections guarantee order invariance) |
| **`save_campaign_json(state: &CampaignState) -> Result<String, CampaignMetaError>`** | Wraps `state` with `schema_version` and computed `checksum_fnv1a`, emitting pretty/stable JSON |
| **`load_and_verify_campaign_json(json: &str) -> Result<CampaignState, CampaignMetaError>`** | Deserializes strictly, validates `schema_version`, recomputes `fnv1a_state_checksum(&save.state)`, and **fails closed** on malformed JSON or even a **1-byte tamper** mismatch |

---

## 2. Production Asset Baker (`ef-asset-baker`)

`ef-asset-baker` upgrades the baseline procedural outputs of `ef-card-assets` (documented in [`CARD_ASSET_PRODUCTION.md`](./CARD_ASSET_PRODUCTION.md)) into production-grade layered 2D key-art + PBR foil maps, **full 19-bone VRM glTF 2.0 `.glb` summon rigs**, and **offline Voicebox line packs** spanning **all 4 expanded HSR planar sets (`316` unique cards, `317` printed faces)**.

### 2.1 Complete 316-Card Expanded Planar Coverage

`records_to_asset_inputs(records: &[PenaconyCardRecord]) -> Vec<CardAssetInput>` adapts any slice from `ef_hsr_sets` directly into `ef-asset-baker` without set-specific branches:

| `PlanarSetId` | Set Code | Unique Cards | Total Faces | Expansion Role |
| --- | --- | ---: | ---: | --- |
| **`PenaconySet1`** | `PEN` | `246` | `247` | Allied-pair Commander Draft set (`W/U`, `U/B`, `B/R`, `R/G`, `G/W`), incl. transforming DFC *Firefly* // *SAM* |
| **`PenaconySet2`** | `PE2` | `30` | `30` | Enemy-pair Commander cycle (`W/B`, `B/G`, `G/U`, `U/R`, `R/W`) completing all 10 guild pairs |
| **`XianzhouLuofu`** | `XLU` | `20` | `20` | Xianzhou Luofu vertical expansion (Hunt, Abundance, Destruction, *Phantylia* multi-phase boss) |
| **`Amphoreus`** | `AMP` | `20` | `20` | Amphoreus vertical expansion (Remembrance, Erudition, Destruction, *Nikador* multi-phase boss) |
| **Total Expanded Catalog** | — | **`316`** | **`317`** | Unified SSOT consumed by `bake_set_production_assets` (`BakeScope::Mythics` \| `Sample` \| `Full`) |

### 2.2 Layered Key-Art PNG Composer & PBR Foil Maps (`src/key_art.rs`)

`bake_layered_key_art(input: &CardAssetInput, width: u32, height: u32) -> Result<KeyArtLayerBundle, AssetBakerError>` reuses `ef_card_assets::encode_rgba_png` (pure-Rust spec-compliant PNG with CRC-32 and Adler-32 checksums) to synthesize three synchronized RGBA textures plus typed Craft-suite upgrade recipes:

| Artifact (`KeyArtLayerBundle`) | Encoding & Layer Composition | Companion Craft Plan (`storytold_bridge`) |
| --- | --- | --- |
| **`albedo_png`** | Multi-layer composition: palette gradient backdrop → radial focal glow → seeded Path emblem motif → vignette attenuation → rarity-keyed outer frame border | `PhotoCraft` (non-destructive paintovers, rim light, LUT grading) |
| **`roughness_png`** | Linear-space surface roughness map separating matte cardstock borders, satin art plate, and micro-textured sheen bands | `TextureCraft` (tileable grain & scuff masks) |
| **`metallic_png`** | Linear-space metallic foil mask modulated by card rarity (`Common` subtle trim through `Mythic` iridescent diagonal foil streaks) | `MaterialCraft` (node-based PBR `albedo`/`orm`/`normal` & hosiery weaves) |
| **`craft_plans`** | `Vec<ToolInvocationPlan>` (`offline_only == true`, discrete argv arrays, zero shell interpolation, repo-relative POSIX paths) | See [`ASSET_TOOLING_AND_BEVY_STUDIO.md`](./ASSET_TOOLING_AND_BEVY_STUDIO.md) §4.1 |

### 2.3 19-Bone VRM glTF 2.0 `.glb` Summon Rig Baker (`src/vrm_rig_baker.rs`)

`bake_19bone_vrm_summon_glb(input: &CardAssetInput, scale: f32) -> Result<BakedVrmRigBundle, AssetBakerError>` upgrades the compact 5-bone proxy rigs in `ef-card-assets` to the **full 19-bone humanoid hierarchy** owned by `ef-rig-anim` (see [`STAGE3D_VTUBER_BRIDGE.md`](./STAGE3D_VTUBER_BRIDGE.md)):

- **19 canonical `HumanoidBone` slots:** `Hips`, `Spine`, `Chest`, `Neck`, `Head`, `LeftShoulder`, `LeftUpperArm`, `LeftLowerArm`, `LeftHand`, `RightShoulder`, `RightUpperArm`, `RightLowerArm`, `RightHand`, `LeftUpperLeg`, `LeftLowerLeg`, `LeftFoot`, `RightUpperLeg`, `RightLowerLeg`, `RightFoot`.
- **glTF 2.0 Binary (`.glb`) framing:** 12-byte header (`glTF` magic `0x46546C67`, version `2`, exact byte length) + 4-byte space-padded `JSON` chunk + 4-byte zero-padded `BIN\0` chunk.
- **Skinning & IBM validation:** Normalized 4-bone vertex weights (`JOINTS_0` / `WEIGHTS_0`) summing to `1.0` ($\le 10^{-4}$ tolerance), acyclic bone parent links, and finite invertible inverse bind matrices (IBMs), **verified fail-closed by `ef_asset_pipeline::validate_mesh_rig`** before returning `validation_passed: true`.
- **8 cloth-collider capsules:** Exports `Vec<BodyColliderCapsule>` via `ef_rig_anim::extract_cloth_collider_capsules` so `ef-cloth-hair-sim` (`120 Hz` XPBD Cosserat hair & panel garment cloth) binds straight onto the baked rig without manual capsule authoring.
- **Hosiery optical sidecar:** Whenever `input.hosiery_preset_key` is `Some(...)`, attaches a validated `HosierySidecarSpec` calibrated against `ef_cloth_hair_sim::HosieryPreset` (see [`HAIR_CLOTH_HOSIERY_SPEC.md`](./HAIR_CLOTH_HOSIERY_SPEC.md)).

### 2.4 Offline Voicebox Line Pack Baker & Commercial Voice Gate (`src/voicebox_baker.rs`)

`bake_voicebox_pack(set_code, inputs, out_dir, sample_rate_hz, profile) -> Result<VoiceboxPackManifest, AssetBakerError>` produces deterministic dry **24 kHz** (or **48 kHz**) mono 16-bit PCM `.wav` line cues (reusing `ef_card_assets::generate_card_sfx_wav`, peak-normalized `<= -1.0 dBTP`) alongside a `VoiceboxPackManifest` (`cues`, `validation_passed`, `total_bytes`, `pack_hash`):

- **Audio graph validation:** Registers every emitted cue inside `ef_asset_pipeline::validate_audio_graph` to enforce finite sample rates, peak headroom, loop integrity, and licensing compliance.
- **Fail-closed `Commercial` voice gate:** Under `DistributionProfile::NonCommercial`, tagged reference clones pass cleanly. Under **`DistributionProfile::Commercial`**, any cue marked `cloned_voice: true` lacking an active commercial-safe non-cloned fallback voice **fails closed immediately** with a typed `AssetBakerError` rather than emitting an unlicensed manifest.

### 2.5 Batch Pipeline Report (`src/pipeline.rs`)

`bake_set_production_assets(set_id, out_dir, cfg) -> Result<AssetBakeReport, AssetBakerError>` orchestrates all three bakers over `BakeScope::{Mythics, Sample, Full}` and emits `AssetBakeReport { set_code, cards_baked, key_art_pngs, vrm_glbs_validated, voicebox_cues, hosiery_sidecars, total_bytes, bake_hash, passed }`. Identical `(set_id, cfg)` inputs reproduce identical 64-bit FNV-1a `bake_hash` digests across independent output directories.

---

## 3. Chunked Bulk MTG Importer (`ef-mtg-bulk`)

`ef-mtg-bulk` extends `ef-mtg-importer`'s single-set workflow (see [`MTG_IMPORTER_AND_LFS_ASSETS.md`](./MTG_IMPORTER_AND_LFS_ASSETS.md)) to **streaming, bounded-memory campaigns targeting `28,000+` unique MTGJSON `AtomicCards` entries**, paired with a monotonic coverage ratchet and conflict-free swarm lane sharding.

### 3.1 100-Card Representative Archetype Benchmark Corpus (`src/benchmark_corpus.rs`)

- **`archetype_100_atomic_json() -> String`:** Built-in offline MTGJSON `AtomicCards` JSON fixture spanning **100 representative MTG archetypes** with zero external fetches:
  - Evergreen staples: burn/bolts, counterspells, land ramp, board wipes, cantrips, token generators, lifegain, and keyworded creatures.
  - Complex layouts & mechanics: modal spells, Sagas, transforming/modal DFCs, Split/Fuse, Adventures, Battles, Rooms, Planeswalkers, Morph/Disguise/Cloak, Mutate, Daybound/Nightbound, and Phasing.
  - Rule-bending classics: *Shahrazad* (CR 727 subgames), *Humility* + *Opalescence* (CR 613.8b timestamp fallback), *Blood Moon* + *Urborg* (CR 613.8a dependency), *Trinisphere* (CR 601.2f cost floor), *Doubling Season*, and *Panglacial Wurm*.
- **`generate_synthetic_scale_corpus(count: usize) -> NormalizedSetImport`:** Deterministic synthetic generator driving `1,000+` to `28k+` card throughput, chunking, hash-stability, and sharding stress tests cleanly on CPU-only CI runners.

### 3.2 Chunked Campaign Engine & Fail-Closed Coverage Ratchet (`src/campaign.rs`)

`run_bulk_atomic_campaign(import, cfg, baseline, cr_rules_text) -> BulkSwarmCampaignReport` processes `NormalizedSetImport` in deterministic bounded chunks of `cfg.batch_size.max(1)`:

| Type | Key Fields | Operational Guarantee |
| --- | --- | --- |
| **`BulkImportConfig`** | `batch_size: usize`, `lane_count: usize`, `cr_rules_enabled: bool` | Bounds peak per-batch memory regardless of whether input holds `100` or `28,000+` cards |
| **`BatchProgress`** | `batch_index`, `cards_in_batch`, `auto_complete`, `partial_assist`, `manual_swarm`, `batch_hash: u64` | Emits resumable per-chunk telemetry and FNV-1a batch digest |
| **`CoverageRatchetBaseline`** | `min_avg_ir_coverage_pct: f32`, `min_auto_synthesis_pct: f32`, `max_manual_swarm_pct: f32` | **Monotonic ratchet:** regressions below historical IR/auto-synthesis floors or above manual-swarm ceilings set `ratchet_passed = false` and append concrete diagnostics to `ratchet_violations` |
| **`BulkSwarmCampaignReport`** | `set_code`, `total_cards`, `batches_processed`, `batches`, `auto_complete_count`, `partial_assist_count`, `manual_swarm_count`, `avg_ir_coverage_pct`, `auto_synthesis_pct`, `ratchet_passed`, `ratchet_violations`, `worklist: SwarmWorklist`, `campaign_hash: u64`, `elapsed_ms: f64` | Combines chunked metrics, ratchet pass/fail gate, balanced worklist, timing, and repeatable 64-bit FNV-1a `campaign_hash` |

### 3.3 Disjoint `BulkSwarmCampaignPlan` Lane Sharding

Every `PartialAssist` and `ManualSwarmRequired` card discovered across batches is merged deterministically into a single `ef_mtg_importer::SwarmWorklist` (the campaign plan sharded across `cfg.lane_count` disjoint worker lanes):

- **Zero overlapping ownership:** Each `card_id` and target generated module path appears in **exactly one lane**, eliminating concurrent merge conflicts during multi-agent rule-completion waves.
- **CR-cited self-contained packets:** When `cr_rules_enabled` is true and local `MagicCompRules-20261106.txt` text is supplied, tasks attach offline `ef-mtg-cr` excerpts and target crate hooks (`ef-mtg-cards`, `ef-mtg-subgames`, `ef-mtg-oracle`, or `ef-hsr-sets`).
- **Repeatable digest:** Re-running the same corpus and `BulkImportConfig` reproduces identical `batch_hash`, `worklist_hash`, and `campaign_hash` values.

---

## 4. Git-LFS Staging Promoter & Publisher (`ef-lfs-publisher`)

`ef-lfs-publisher` operationalizes the Git-LFS boundary specified in [`MTG_IMPORTER_AND_LFS_ASSETS.md`](./MTG_IMPORTER_AND_LFS_ASSETS.md) §4 with **atomic pre-copy auditing**, **content-addressed pack indexing**, **zero-duplicate delta diffing**, and **injection-proof argv-only command plans**.

### 4.1 Safe Staging Promotion (`dist/card_assets/<set>/` → `assets/generated_cards/<set>/`)

```mermaid
flowchart LR
    DIST["dist/card_assets/<set>/\n(gitignored build stage)"]
    GATE{"audit_lfs_directory_with_prefix\n(.gitattributes + 100 KiB guard)"}
    STAGE["assets/generated_cards/<set>/\n(LFS-tracked binaries + text manifests)"]
    INDEX["pack_index.json\n(CdnPackIndex · SHA-256 OIDs)"]
    DELTA["LfsDeltaPlan\n(skip unchanged OIDs)"]
    PLAN["LfsUploadPlan\n(argv-only git lfs · zero auto-push)"]

    DIST --> GATE
    GATE -- "violations > 0\n(destination untouched)" --> FAIL["Fail Closed\nLfsPublishError"]
    GATE -- "0 violations" --> STAGE --> INDEX --> DELTA --> PLAN
```

`promote_dist_to_lfs_stage(cfg: &PromoteConfig, gitattributes: &str) -> Result<PromotionReport, LfsPublishError>` enforces three strict preconditions **before copying a single byte**:

1. **Identifier & path hygiene:** `cfg.set_slug` must be non-empty and contain only `[a-z0-9_-]`. Source and stage paths reject `..` traversal, backslashes, and control characters.
2. **Pre-copy LFS audit:** Calls `ef_mtg_importer::audit_lfs_directory_with_prefix` against `cfg.source_dir` using `cfg.virtual_prefix` and `cfg.max_non_lfs_bytes` (default `102_400` = `100 KiB`). Any uncovered binary or oversized non-LFS blob **aborts immediately, leaving the destination directory untouched**.
3. **Clean promotion:** Copies verified binaries and companion structured text manifests into `<stage_root>/<set_slug>/` and returns `PromotionReport { set_slug, staged_dir, files_copied, lfs_tracked_files, plain_text_files, total_lfs_bytes, audit_report, passed }`.

### 4.2 Content-Addressed `pack_index.json` & Zero-Duplicate `LfsDeltaPlan` (`src/pack_index.rs`)

- **`build_cdn_pack_index(audit: &LfsAuditReport, set_slug: &str) -> CdnPackIndex`:** Emits a canonically sorted content-addressed index (`schema_version`, `set_slug`, `entries: Vec<CdnPackEntry>`, `total_bytes`, `total_lfs_bytes`, `index_hash: u64`). Each `CdnPackEntry` records `{ relative_path, size_bytes, sha256_hex, is_lfs }` derived strictly from offline FIPS 180-4 SHA-256 hashing matching Git-LFS v1 pointer OIDs.
- **`diff_pack_indices(prev: &CdnPackIndex, next: &CdnPackIndex) -> LfsDeltaPlan`:** Compares two pack indices by path and SHA-256 OID, partitioning objects into:
  - `added_oids` — newly introduced content OIDs requiring upload.
  - `changed_oids` — paths whose content hash changed (only new unique OIDs count toward transfer).
  - `unchanged_oids` — byte-identical blobs already uploaded (**skipped** so repeated promotions perform **zero duplicate uploads**).
  - `removed_paths` — paths present in `prev` and absent from `next`.
  - `bytes_to_upload` — exact sum of unique new/changed binary bytes.

### 4.3 Argv-Only `git lfs` Command Plans (`src/upload_plan.rs`)

`build_lfs_upload_plan(delta, set_slug, remote, branch) -> Result<LfsUploadPlan, LfsPublishError>` emits structured `GitLfsStep { program, args, description }` entries (`git lfs ls-files`, `git lfs track`, `git add`, `git lfs push --dry-run`, `git lfs push`):

- **Zero shell interpolation:** Every `GitLfsStep` separates executable name and discrete `Vec<String>` arguments.
- **Injection rejection:** `set_slug`, `remote`, and `branch` reject shell metacharacters, whitespace, leading `-` option flags, path traversal (`..`), and control bytes.
- **Zero subprocess execution & zero auto-push:** `ef-lfs-publisher` never imports `std::process::Command` and never pushes to any remote automatically; operators or release automation explicitly review and run the emitted plan.

---

## 5. Multi-Backend GPU Golden Ratchet (`ef-gpu-golden`)

`ef-gpu-golden` lifts the headless optical verification engine of `ef-diff-render` (see [`DIFFERENTIAL_TESTING_FRAMEWORK.md`](./DIFFERENTIAL_TESTING_FRAMEWORK.md) §2 & §5.3) into a **multi-backend golden baseline and monotonic regression ratchet** tracked cleanly in Git-LFS under **`assets/generated_cards/gpu_goldens`**.

### 5.1 Multi-Backend Capture Specifications (`src/backend.rs`)

| `GpuBackendTarget` | Mapped `ef_diff_render::RenderMode` | Target Graphics / Hardware Class | Primary Feature Focus |
| --- | --- | --- | --- |
| **`VulkanRayQuery`** | `Tier1PathTrace` | Linux / Windows discrete GPU | Vulkan ray-query BVH traversal & ReSTIR DI/GI/PT |
| **`Dx12Dxr12`** | `Tier1PathTrace` | Windows discrete GPU | DXR 1.2 ray tracing (OMM + SER) |
| **`Metal34Rt`** | `Tier1PathTrace` | macOS / Apple Silicon | Metal 3/4 hardware RT cores |
| **`WebGpuCompute`** | `Tier4MobileWebGpu` | Browser / mobile (`/elysianfields`) | Compute BVH & analytical `fwidth` hosiery/fishnet fallback |
| **`SoftwareReference`** | `SupersampledReference` | Headless CI CPU oracle | Deterministic un-denoised optical ground truth |

Each capture binds a `DriverFingerprint { vendor, backend, driver_version, os_family }` and `GoldenCaptureSpec { scene: CanonicalDiffScene, backend, resolution, threshold }` so frames from unmatched driver/hardware classes are always tagged explicitly and never silently conflated. All four canonical scenes (`CardFoilTabletop`, `HosierySheerGradient`, `FishnetMoireStress`, `BossSummonVfxBloom`) execute uniformly across requested backends.

### 5.2 Monotonic `PSNR` / `SSIM` / OKLab-Edge Ratchet & NaN Guard (`src/ratchet.rs`)

- **`capture_golden_baseline(out_dir, resolution, backends) -> Result<GoldenManifest, GpuGoldenError>`:** Renders real PNG golden frames for all `4 × backends.len()` combinations, hashes every PNG with FIPS 180-4 SHA-256 (`ef_mtg_importer::sha256_hex`), pins monotonic quality floors (`psnr_floor_db`, `ssim_floor`, `max_perceptual_err`, `frame_hash`), and emits `golden_manifest.json` with a repeatable FNV-1a `manifest_hash`.
- **`verify_against_goldens(golden_dir, resolution, perturbation, gitattributes) -> Result<GoldenRatchetReport, GpuGoldenError>`:**
  1. Re-captures candidate frames (supporting non-zero `perturbation` for negative regression testing) and compares against stored golden baselines via `ef_diff_render::compare_frames`.
  2. **Monotonic ratchet checks:** Any drop below `psnr_floor_db` or `ssim_floor`, or rise above `max_perceptual_err`, records explicit `regression_reasons` and marks the outcome `passed: false`.
  3. **Fail-closed HDR NaN/Inf guard:** Any pixel where `nan_or_inf_count > 0` fails unconditionally regardless of PSNR/SSIM scores.
  4. **Diff-heatmap PNG emission:** Regressed frames automatically emit visual diagnostic PNGs (`dark-blue -> yellow -> magenta` ramp) under `heatmaps/`, attaching `heatmap_path: Some(...)` to `GoldenCheckOutcome`.
  5. **Git-LFS golden audit:** Runs `ef_mtg_importer::audit_lfs_directory_with_prefix` under the canonical prefix **`assets/generated_cards/gpu_goldens`**, reporting `lfs_audit_passed` inside `GoldenRatchetReport` so oversized untracked PNGs never slip into Git history.

---

## 6. 29-Tool CLI/MCP Contract, 17/17 CI Gates & 8-Pillar Vertical Slice

Wave `E2` wires `ef-campaign-meta`, `ef-asset-baker`, `ef-mtg-bulk`, `ef-lfs-publisher`, and `ef-gpu-golden` into `ef-cli`, stdio JSON-RPC 2.0 `ef-engine-mcp`, `verify_ci_gate`, and `ef-game-app`:

- **Total game crates:** `34` prior + `5` new = **`39` game crates** (**`32` headless pure-Rust** + **`7` ECS presentation/app**).
- **Total MCP/CLI tools:** `24` prior (`#1`–`#24`) + `5` new (`#25`–`#29`) = **`29` typed tools** over NDJSON stdio JSON-RPC 2.0 (diagnostics strictly on `stderr`).
- **Total CI gates:** `13` prior (`#1`–`#13`) + `4` new (`#14`–`#17`) = **`17/17` gates** inside `ef-cli ci verify --json` and MCP tool `#8 verify_ci_gate`.
- **Total vertical-slice pillars:** `7` prior + Pillar `8` = **`8/8` pillars** inside `ef-game-app --headless-vertical-slice`.

### 6.1 Prior Tool Ranges Reference (`#1`–`#24`)

| Range | Domain | Companion Specification |
| --- | --- | --- |
| `#1`–`#8` | CR lookup, game state/stepping, layer explanations, subgames, corpus, perf, CI gate | [`UNIVERSAL_MTG_ENGINE_AND_MCP.md`](./UNIVERSAL_MTG_ENGINE_AND_MCP.md) |
| `#9`–`#12` | Asset manifest validation, Scene Studio inspection/edits, ScriptGraph validation | [`ASSET_TOOLING_AND_BEVY_STUDIO.md`](./ASSET_TOOLING_AND_BEVY_STUDIO.md) |
| `#13`–`#14` | `inspect_hsr_set`, `generate_card_assets` (`PEN` 246-card baseline) | [`CARD_ASSET_PRODUCTION.md`](./CARD_ASSET_PRODUCTION.md) |
| `#15`–`#17` | `import_mtg_set`, `plan_swarm_rule_worklist`, `audit_lfs_assets` | [`MTG_IMPORTER_AND_LFS_ASSETS.md`](./MTG_IMPORTER_AND_LFS_ASSETS.md) |
| `#18`–`#20` | `select_render_tier`, `retarget_humanoid_clip`, `apply_gizmo_edit` | [`ARCHITECTURE.md`](./ARCHITECTURE.md) |
| `#21`–`#24` | `run_render_diff_suite`, `run_gameplay_diff_suite`, `run_gui_diff_suite`, `compare_render_frames` | [`DIFFERENTIAL_TESTING_FRAMEWORK.md`](./DIFFERENTIAL_TESTING_FRAMEWORK.md) |

### 6.2 New Typed Tools (`#25`–`#29`) & JSON-RPC 2.0 Schemas

| # | MCP Tool Name | Primary Crate | `ef-cli` Subcommand | Path-Safety / Guard |
| --- | --- | --- | --- | --- |
| **25** | **`inspect_campaign_state`** | `ef-campaign-meta` | `ef-cli campaign inspect [--complete-chapter <id>] [--verify-save] [--json]` | Rejects tampered save JSON; verifies Spoiler Firewall & `DormantDecoupled` |
| **26** | **`bake_production_assets`** | `ef-asset-baker` | `ef-cli assets bake --set pen\|pe2\|xlu\|amp --scope mythics\|sample\|full --out <dist/path> [--profile non-commercial\|commercial] [--json]` | Rejects `..`/leading `/` traversal; fails closed on un-cleared commercial voices |
| **27** | **`run_bulk_mtg_campaign`** | `ef-mtg-bulk` | `ef-cli import bulk --batch-size <n> --lanes <n> [--synthetic-count <n>] [--json]` | Rejects zero batch/lane counts; fails closed on coverage ratchet regression |
| **28** | **`plan_lfs_publish`** | `ef-lfs-publisher` | `ef-cli assets plan-lfs --set <slug> --source <dist/path> --stage <stage/path> [--remote origin] [--branch main] [--json]` | Strict `[a-z0-9_-]` slug; argv-only plan; zero shell exec; zero auto-push |
| **29** | **`ratchet_gpu_goldens`** | `ef-gpu-golden` | `ef-cli diff gpu-goldens --out <dir> [--resolution <n>] [--perturbation <f>] [--json]` | Rejects traversal; fails closed on NaN/Inf, PSNR/SSIM regression, or LFS violation |

```json
// 25. inspect_campaign_state
// input:
{
  "complete_chapters": ["hss-01", "hss-02"],
  "verify_save_roundtrip": true
}
// output:
{
  "passed": true,
  "world_count": 6,
  "volume_count": 23,
  "stage3d_act_slot_count": 51,
  "unlocked_aspects": ["destruction"],
  "completed_worlds": [],
  "clinic_station_access": "dormant_decoupled",
  "spoiler_firewall_passed": true,
  "save_checksum_fnv1a": "0123456789abcdef"
}

// 26. bake_production_assets
// input:
{
  "set_id": "penacony_set2",
  "scope": "sample",
  "out_dir": "dist/baker/pe2",
  "profile": "non_commercial",
  "art_width": 64,
  "art_height": 90,
  "sample_rate_hz": 24000
}
// output:
{
  "passed": true,
  "set_code": "PE2",
  "cards_baked": 5,
  "key_art_pngs": 15,
  "vrm_glbs_validated": 5,
  "voicebox_cues": 5,
  "hosiery_sidecars": 2,
  "total_bytes": 184320,
  "bake_hash": "fedcba9876543210"
}

// 27. run_bulk_mtg_campaign
// input:
{
  "corpus_mode": "archetype_100",
  "batch_size": 25,
  "lane_count": 4,
  "min_avg_ir_coverage_pct": 50.0,
  "min_auto_synthesis_pct": 10.0,
  "max_manual_swarm_pct": 90.0
}
// output:
{
  "passed": true,
  "set_code": "ARCH100",
  "total_cards": 100,
  "batches_processed": 4,
  "auto_complete_count": 24,
  "partial_assist_count": 38,
  "manual_swarm_count": 38,
  "avg_ir_coverage_pct": 68.4,
  "auto_synthesis_pct": 24.0,
  "ratchet_passed": true,
  "ratchet_violations": [],
  "lane_count": 4,
  "worklist_hash": "1122334455667788",
  "campaign_hash": "8877665544332211"
}

// 28. plan_lfs_publish
// input:
{
  "set_slug": "penacony_set2",
  "source_dir": "dist/baker/pe2",
  "stage_root": "dist/lfs_stage",
  "remote_name": "origin",
  "branch_name": "main",
  "max_non_lfs_bytes": 102400
}
// output:
{
  "passed": true,
  "set_slug": "penacony_set2",
  "files_copied": 25,
  "lfs_tracked_files": 20,
  "plain_text_files": 5,
  "total_lfs_bytes": 163840,
  "index_hash": "aabbccddeeff0011",
  "delta": {
    "added_oid_count": 20,
    "changed_oid_count": 0,
    "unchanged_oid_count": 0,
    "removed_path_count": 0,
    "bytes_to_upload": 163840
  },
  "upload_plan": {
    "dry_run_only": true,
    "auto_push": false,
    "step_count": 4
  }
}

// 29. ratchet_gpu_goldens
// input:
{
  "golden_dir": "dist/gpu_goldens",
  "resolution": 32,
  "perturbation": 0.0,
  "backends": ["vulkan_ray_query", "dx12_dxr12", "metal34_rt", "web_gpu_compute", "software_reference"]
}
// output:
{
  "passed": true,
  "captured_count": 20,
  "lfs_audit_passed": true,
  "nan_or_inf_total": 0,
  "heatmap_paths": [],
  "manifest_hash": "1234567890abcdef",
  "report_hash": "0fedcba987654321"
}
```

### 6.3 Complete `ci verify` **17/17** Gate Matrix

`ef-cli ci verify --json` and MCP tool `#8 verify_ci_gate` expand from **13/13** to **17/17** fail-closed checks by appending gates **`#14`–`#17`**:

| # | Gate Name | Backing Crate(s) | Pass Condition |
| --- | --- | --- | --- |
| 1 | `cr_mirror_integrity` | `ef-mtg-cr` | SHA-256 matches `MagicCompRules-20261106.txt`; key rules indexed |
| 2 | `oracle_showcase_coverage` | `ef-mtg-oracle` | `26/26` wild showcase cards compiled, avg coverage `>= 80.0%` |
| 3 | `judge_scenarios` | `ef-mtg-corpus` | `20/20` executable Judge Scenarios pass |
| 4 | `deterministic_corpus` | `ef-mtg-corpus` | `120` multiplayer games, `0` violations, pinned `corpus_hash` match |
| 5 | `asset_pipeline_manifest` | `ef-asset-pipeline` | Commercial sample manifest valid (`0` issues) |
| 6 | `scene_studio_validation` | `ef-scene-studio` | Sample `EfSceneDoc` valid (`0` issues, pinned digest) |
| 7 | `penacony_set_and_assets` | `ef-hsr-sets`, `ef-card-assets` | `246` PEN cards / `247` faces, `240/240` drafted, `4` legal decks, Mythic bundle valid |
| 8 | `importer_and_lfs_gate` | `ef-mtg-importer` | 4-format import, 3-tier synth, worklist/codegen hashes, `100 KiB` LFS binary guard active |
| 9 | `pathtrace_and_hosiery_ray_gate` | `ef-render-pathtrace` | Desktop RT & mobile tier selection, BVH hit, hosiery `energy_sum <= 1.0 + 1e-5`, budget pass |
| 10 | `rig_retarget_and_gizmo_gate` | `ef-rig-anim`, `ef-scene-studio` | `19`-bone retarget (`max_quat_norm_err < 1e-4`), `8` capsules, snapped gizmo + Undo digest restoration |
| 11 | `render_diff_gate` | `ef-diff-render` | All 4 canonical scenes pass cross-tier parity, `0` HDR NaN/Inf, energy-conserving |
| 12 | `gameplay_diff_gate` | `ef-diff-gameplay` | All 5 independent oracles pass + SplitMix64 differential fuzz, `0` `Severity::Error` divergences |
| 13 | `gui_interaction_diff_gate` | `ef-diff-gui` | All 4 headless Bevy `0.20.1` + `AccessKit` scenarios pass, `guidance_matrix_distinct == true`, `0` a11y violations |
| **14** | **`campaign_meta_gate`** | **`ef-campaign-meta`** | 6 worlds / 23 volumes / 51 Stage3D act slots / 5 aspects verified; `DormantClinicCartridgeSlot` == `DormantDecoupled`; Spoiler Firewall passes canonical catalog & rejects leaks; save checksum rejects 1-byte tampering |
| **15** | **`production_baker_gate`** | **`ef-asset-baker`** | Layered key-art PNGs + PBR maps, 19-bone VRM `.glb` passing `validate_mesh_rig` + 8 capsules + hosiery sidecar, Voicebox `.wav` pack passing `NonCommercial` and **failing closed** on un-cleared `Commercial` clones, repeatable `bake_hash` across `PE2`/`XLU`/`AMP` samples |
| **16** | **`bulk_mtg_ratchet_gate`** | **`ef-mtg-bulk`** | 100-card archetype corpus parses & passes `CoverageRatchetBaseline`; impossible ratchet triggers fail-closed violations; synthetic scale run emits balanced disjoint `SwarmWorklist` with repeatable `campaign_hash` |
| **17** | **`lfs_and_gpu_golden_gate`** | **`ef-lfs-publisher`, `ef-gpu-golden`** | Staging promoter blocks untracked `> 100 KiB` binary pre-copy; `LfsDeltaPlan` skips unchanged SHA-256 OIDs; argv-only plan rejects shell metachars; GPU golden baseline passes cleanly, injected perturbation fails closed with heatmap PNG, and `assets/generated_cards/gpu_goldens` LFS audit passes |

### 6.4 8-Pillar `ef-game-app` Vertical Slice

`ef-game-app --headless-vertical-slice` expands from 7 pillars to **8 pillars**, appending **`campaign_meta_and_production_ops`** (`all_pillars_passed: true` requires all `8/8` green):

| Pillar | Report Field | Subsystems Exercised |
| --- | --- | --- |
| 1 | `act0_tutorial` | Act 0 Herta Space Station guided tutorial (`ef-game-shell`, `ef-arena-ux`, `ef-tabletop-3d`, `ef-vfx-summon`) |
| 2 | `commander_skirmish` | 4-player Commander skirmish with fog-of-war redaction (`ef-net-commander`, `ef-mtg-politics`, `ef-mtg-rules`) |
| 3 | `roguelike_pvpve` | Plane 1 Divergent Universe + Currency Wars + Trashy Raccoon PvPvE (`ef-roguelike-core`, `ef-currency-wars`, `ef-roguelike-pvpve`) |
| 4 | `stage3d_theater` | Stage3D animated play theater with VRM pose mapping & loopback Voicebox validation (`ef-stage3d-core`, `ef-vrm-stage`) |
| 5 | `dormant_clinic` | Dormant clinic cartridge isolation & `AccessKit` region verification (`ef-game-shell`, `accesskit`) |
| 6 | `universal_mtg_and_penacony` | Universal MTG subgames/layers, Oracle showcase, Judge Scenarios, 316-card HSR & Penacony draft (`ef-mtg-subgames`, `ef-mtg-oracle`, `ef-mtg-corpus`, `ef-hsr-sets`) |
| 7 | `pathtrace_rig_and_studio` | Path-tracing tier/BVH/hosiery/budget audits, 19-bone retarget + capsules, Scene Studio gizmo/Undo/hot-reload (`ef-render-pathtrace`, `ef-rig-anim`, `ef-cloth-hair-sim`, `ef-scene-studio`) |
| **8** | **`campaign_meta_and_production_ops`** | Parlor Car hub (6 stations, clinic `DormantDecoupled`), 6-world/23-volume/51-act DAG + save tamper check, 19-bone VRM + key-art + Voicebox baker smoke, 100-card bulk ratchet, zero-duplicate `LfsDeltaPlan`, and multi-backend GPU golden verify (`ef-campaign-meta`, `ef-asset-baker`, `ef-mtg-bulk`, `ef-lfs-publisher`, `ef-gpu-golden`) |

### 6.5 Offline Verification Commands

```sh
# Format, lint, and test all 5 new crates strictly offline
cargo fmt -p ef-campaign-meta -p ef-asset-baker -p ef-mtg-bulk -p ef-lfs-publisher -p ef-gpu-golden -- --check
cargo clippy -p ef-campaign-meta -p ef-asset-baker -p ef-mtg-bulk -p ef-lfs-publisher -p ef-gpu-golden --all-targets --offline -- -D warnings
cargo test -p ef-campaign-meta -p ef-asset-baker -p ef-mtg-bulk -p ef-lfs-publisher -p ef-gpu-golden --offline

# End-to-end 17/17 CI verification and 8-pillar vertical slice (Wave E2)
cargo run --offline -p ef-engine-mcp --bin ef-cli -- ci verify --json
cargo run --offline -p ef-game-app -- --headless-vertical-slice
```
