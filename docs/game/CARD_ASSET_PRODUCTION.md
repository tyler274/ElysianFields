# Card Asset Production Pipeline (`PEN` 246-Card Set to Full Planar Roster)

Authoritative engineering specification for Elysian Fields' end-to-end **2D / 3D / Audio Card Asset Production Pipeline** implemented in the pure-Rust, zero-GPU headless crate **`ef-card-assets`** and validated through **`ef-asset-pipeline`**, starting with the **246-card (247-face) Fan-Made Penacony Allied-Pair Commander Draft Set (`PEN`)** and scaling across Penacony Set 2 (Enemy Color Pairs) plus Herta Space Station (`HSS`), Jarilo-VI (`JRL`), Xianzhou Luofu (`XLU`), Amphoreus (`AMP`), and Planarcadia (`PLN`).

Companion specifications: [`ARCHITECTURE.md`](./ARCHITECTURE.md) · [`HSR_PLANAR_SETS.md`](./HSR_PLANAR_SETS.md) · [`ASSET_TOOLING_AND_BEVY_STUDIO.md`](./ASSET_TOOLING_AND_BEVY_STUDIO.md) · [`ASSET_AND_AUDIO_PIPELINE.md`](./ASSET_AND_AUDIO_PIPELINE.md) · [`HAIR_CLOTH_HOSIERY_SPEC.md`](./HAIR_CLOTH_HOSIERY_SPEC.md) · [`PATH_TRACING_NEURAL_RENDERING.md`](./PATH_TRACING_NEURAL_RENDERING.md) · [`STAGE3D_VTUBER_BRIDGE.md`](./STAGE3D_VTUBER_BRIDGE.md) · [`UNIVERSAL_MTG_ENGINE_AND_MCP.md`](./UNIVERSAL_MTG_ENGINE_AND_MCP.md).

---

## 0. Architectural Scope & Headless Invariants

`ef-card-assets` provides a deterministic, offline-only asset generator over any slice of `ef_hsr_sets::HsrCardSpec` (wrapped in `CardAssetInput`). It produces **real binary artifacts**—valid SVG vector cards, PNG thumbnails and PBR foil masks, glTF 2.0 Binary (`.glb`) card slabs and 4-bone skinned humanoid summon proxies, `HosierySidecarSpec` JSON sidecars, and 16-bit PCM RIFF/WAVE (`.wav`) SFX/stingers—without initializing any GPU driver, OS window, audio device, or network socket.

- **Zero-GPU headless boundary:** `ef-card-assets`, `ef-asset-pipeline`, `ef-cloth-hair-sim`, `ef-hsr-sets`, `ef-stage3d-core`, `ef-cli`, and `ef-engine-mcp` remain strictly CPU-only pure Rust (`edition = "2024"`, `[lints] workspace = true`). Desktop rendering, ray-traced global illumination, and live shaders stay isolated behind opt-in presentation features documented in [`PATH_TRACING_NEURAL_RENDERING.md`](./PATH_TRACING_NEURAL_RENDERING.md).
- **Offline determinism:** Identical `(set_code, inputs, config)` tuples produce byte-identical outputs and matching 64-bit FNV-1a `bundle_hash` values across machines and repeated runs.
- **No binary bloat in git:** All generated outputs land under the gitignored `dist/` directory. Only typed Rust generators, declarative card metadata, and small validation fixtures live in source control.
- **Fail-closed validation:** Every generated atlas, rig, material/hosiery sidecar, audio stem graph, and Craft-suite upgrade plan passes `ef-asset-pipeline` validation (`pack_pot_atlas`, `validate_mesh_rig`, `validate_material_manifest`, `validate_audio_graph`, `build_craft_plan`) before emitting `set_asset_manifest.json`.

```mermaid
flowchart LR
    HSR["ef-hsr-sets\nHsrCardSpec / PenaconyCardRecord\n(246 cards, 247 faces)"]
    INPUT["CardAssetInput + CardAssetBuildConfig\n(palette, summon kind, hosiery,\naudio/voice/OST keys, profile)"]

    subgraph Gen["ef-card-assets (Headless Pure Rust — Zero GPU)"]
        G2D["gen_2d\nSVG Vector Card + Pure-Rust PNG\nThumbnails & Foil Masks"]
        G3D["gen_3d\nglTF 2.0 .glb Slab + 4-Bone Rig\nHosierySidecarSpec + VFX Meta"]
        GAUD["gen_audio\n24/48 kHz 16-bit PCM .wav\nSFX/Stingers <= -1.0 dBTP"]
        PIPE["pipeline\nPath Sanitizer · FNV-1a bundle_hash\nset_asset_manifest.json"]
    end

    subgraph Val["ef-asset-pipeline Validators"]
        ATLAS["art_material\npack_pot_atlas · CompressionFormat\nvalidate_material_manifest"]
        RIG["mesh_rig\nvalidate_mesh_rig (4-bone, IBM,\nVRM core slots, LodBudget)"]
        AG["audio_graph\nvalidate_audio_graph\nCommercial fail-closed gate"]
        BRIDGE["storytold_bridge\nbuild_craft_plan (VectorCraft,\nTextureCraft, MaterialCraft, FontCraft)"]
    end

    DIST["dist/ (gitignored)\nsvg/ · png/ · glb/ · wav/ · sidecars/\nset_asset_manifest.json"]

    HSR --> INPUT
    INPUT --> G2D
    INPUT --> G3D
    INPUT --> GAUD
    G2D --> ATLAS
    G2D --> BRIDGE
    G3D --> RIG
    G3D --> ATLAS
    GAUD --> AG
    ATLAS --> PIPE
    RIG --> PIPE
    AG --> PIPE
    BRIDGE --> PIPE
    PIPE --> DIST
```

---

## 1. Fan-Made HSR Set Production Order & `PEN` 246-Card Blueprint

### 1.1 Existing Preview Catalog vs. Full `PEN` Set

The workspace maintains two cleanly separated tiers in `ef-hsr-sets`:

- **Starter / Preview Catalog (`ef_hsr_sets::sets::full_catalog`, 37 cards):** Compact smoke-test slice spanning `hss_set()` (`16` cards), `jarilo_set()` (`16` cards), and `penacony_designated_commanders()` (`5` preview commander cards `pnc-001`..`pnc-005`). Kept intact for fast headless rules and asset-generation smoke checks.
- **Full `PEN` Allied-Pair Commander Draft Set (`ef_hsr_sets::penacony_full`, 246 cards / 247 faces):** Complete draftable fan-made set (`pen-001`..`pen-246`, collector numbers `PEN-001`..`PEN-246`) carrying typed `CardAssetDescriptor` metadata (`CardFrameTheme`, `Summon3dArchetype`, `art_palette_hex`, `hosiery_preset_key`, `vfx_preset_key`, `audio_sfx_profile`, `voice_actor_cue_id`, `ost_stem_id`). Note that the broader `250`-card conceptual draft blueprint in [`HSR_PLANAR_SETS.md`](./HSR_PLANAR_SETS.md) §3.1 is refined here into the exact `246`-card (`247`-face) allied-pair production roster shipped first.

### 1.2 `PEN` Allied-Pair Commander Draft Set — Exact Rarity & Color Breakdown

| Rarity | Unique Cards | Total Faces | `W` | `U` | `B` | `R` | `G` | Colorless (`C`) | Bicolor | Notes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| **Common** | `100` | `100` | `18` | `18` | `18` | `18` | `18` | `10` | `0` | Core draft commons, mono-color curve fillers, and baseline colorless utility |
| **Uncommon** | `80` | `80` | `11` | `11` | `11` | `11` | `11` | `15` | `10` | Archetype signposts (`10` bicolor), Dreamscape curios, and mana-fixing support |
| **Rare** | `50` | `50` | `6` | `6` | `6` | `6` | `6` | `10` | `10` | Build-around payoffs, dual-pair enablers, and high-impact Light Cones/relics |
| **Mythic** | `16` | `17` | — | — | — | — | — | — | `5` Designated Commanders + `11` Non-Commander Mythics | Includes transforming DFC *Stellaron Hunter Firefly* // *Stellaron Hunter SAM* (`2` faces) |
| **Total (`PEN`)** | **`246`** | **`247`** | **`35`** | **`35`** | **`35`** | **`35`** | **`35`** | **`35`** | **`25` (+ `11` non-cmdr Mythics)** | `241` non-designated-commander draft pool + `5` Designated Commanders |

*(Verification: `100 + 80 + 50 + 16 = 246` unique cards; `+1` transform back face on *Stellaron Hunter Firefly* // *Stellaron Hunter SAM* = `247` rendered faces; `246 - 5 = 241` cards in the pack-draft pool.)*

#### The 5 Allied-Pair Designated Commanders (`PEN` Mythic Slots)

| Collector Role | Card Name (Front // Back) | Color Identity | Primary `PathIdentity` | Frame Theme | Summon Archetype |
| --- | --- | --- | --- | --- | --- |
| Designated Commander #1 | *Sunday of the Oak Family* | `W/U` (Azorius) | `Preservation` / `Harmony` | `AlliedGold` | `BossAvatar` / `HumanoidHologram` |
| Designated Commander #2 | *Aventurine of Stratagems* | `U/B` (Dimir) | `Nihility` / `Preservation` | `AlliedGold` | `HumanoidHologram` |
| Designated Commander #3 | *Stellaron Hunter Firefly* // *Stellaron Hunter SAM* *(DFC, 2 faces)* | `B/R` (Rakdos) | `Destruction` | `DreamscapeDfc` | `HumanoidHologram` → `BossAvatar` |
| Designated Commander #4 | *Duke Ifrit Inferno* | `R/G` (Gruul) | `Elation` / `Destruction` | `AlliedGold` | `BossAvatar` |
| Designated Commander #5 | *Robin, Voice of Harmony* | `G/W` (Selesnya) | `Harmony` | `AlliedGold` | `HumanoidHologram` |

> **Preview-to-Production Mapping Note:** In the compact 37-card starter catalog (`ef_hsr_sets::sets`), `pnc-001`..`pnc-005` hold earlier preview names (*Sunday, Choir of Order* and single-faced *Firefly, the Stowaway*). In `penacony_full` (`pen-001`..`pen-246`), the canonical production names above—including the transforming double-faced *Stellaron Hunter Firefly* // *Stellaron Hunter SAM*—serve as the SSOT for asset generation.

### 1.3 4-Player Commander Draft Pod Rules (`ef_hsr_sets::penacony_draft`)

The deterministic pod simulator (`simulate_penacony_draft(seed: u64) -> Result<DraftPodReport, DraftError>`) models repeatable 4-player Commander Drafts directly from the `PEN` pool:

1. **Pack Construction (`241` → `240` slots):** Shuffle the `241` non-designated-commander cards deterministically using SplitMix64 seeded by `seed`. Deal `3` packs × `20` cards to each of the `4` seats (`4 × 3 × 20 = 240` drafted slots total). The `1` leftover card from the `241`-card pool is recorded transparently on `DraftPodReport` and excluded from play for that pod.
2. **Draft Cadence:** Each seat takes **`2` picks per pass** across 3 packs, alternating pass direction **Left → Right → Left** (Pack 1 clockwise, Pack 2 counter-clockwise, Pack 3 clockwise).
3. **Allied-Pair Designated Commander Selection:** After drafting, each seat selects the best-matching **Allied-Pair Designated Commander** from the 5 designated commanders (`W/U`, `U/B`, `B/R`, `R/G`, `G/W`), maximizing the count of on-color-identity cards inside its 60-card drafted pool.
4. **Legal `60`-Card Deck Assembly:** Each seat constructs a legal `60`-card Commander deck (`1` Designated Commander + `59` cards, supplemented with basic lands/fixing only when on-color drafted playables fall short of `59`). Every non-commander card must obey strict **CR 903.4 color-identity containment** (subset of the commander's 2-color identity) and singleton legality (zero duplicate non-basic cards).
5. **Determinism Digest:** The simulator emits a 64-bit FNV-1a `draft_hash` over pack assignments, pick order, chosen commanders, and final 60-card decklists. Identical seeds reproduce bit-identical pods; distinct seeds diverge cleanly.

### 1.4 Multi-Set Production Rollout Roadmap

Asset production scales incrementally across **7 release waves**, reusing the exact same `ef-card-assets` generators, `AtlasLayout` packer, `.glb` slab/rig builders, and audio synthesizer:

| Wave | Set / Code | Color Focus & Set Type | Estimated Card Scope | Signature Asset & Mechanics Priorities | Spoiler Firewall Gate |
| --- | --- | --- | --- | --- | --- |
| **Wave 1** *(Current)* | **Penacony Set 1 — Allied Pairs (`PEN`)** | Allied pairs (`W/U`, `U/B`, `B/R`, `R/G`, `G/W`); 4-player Commander Draft Set | `246` cards (`247` faces) | Baseline 2D SVG/PNG/atlas, `.glb` slabs, 5-bone summon proxies, DFC *Firefly // SAM*, hosiery sidecars, Dreamscape foil trims | Early/mid-arc safe; zero late-arc identity reveals |
| **Wave 2** | **Penacony Set 2 — Enemy Pairs (`PEN2`)** | Enemy pairs (`W/B`, `U/R`, `B/G`, `R/W`, `G/U`); companion draft expansion | `~200`–`246` cards | Completes all 10 bicolor Path archetypes; expands boss choir Sagas, Masked Fools & Galaxy Ranger VFX palettes | Strict early-volume Firewall enforced; blocks post-Penacony names |
| **Wave 3** | **Herta Space Station (`HSS`)** | Prologue starter + tutorial decks (`Erudition`, `Destruction`, `Preservation`) | `16` current → `~100`+ starter + `40` tutorial | Onboarding icons, Curio `RelicProp` `.glb` props, clean low-clutter tutorial card frames | Book 1 / Prologue safe |
| **Wave 4** | **Jarilo-VI (`JRL`)** | Full Planar Set (`Preservation`, `Destruction`, `Nihility`) | `16` current → `~160` cards + `2` precons | Cryo/Freeze crystalline VFX ramps, Geomarrow PBR trims, *Cocolia* 2-phase `BossAvatar` transform & audio stems | Book 1 / Jarilo-VI safe |
| **Wave 5** | **Xianzhou Luofu (`XLU`)** | Full Planar Set (`Hunt`, `Abundance`, `Destruction`) | `~180` cards + `2` precons | *Mara-Struck* DFC/state frames, Spirit-Beast `HumanoidHologram` rigs, silk/brocade cloth sidecars, *Phantylia* multi-phase Saga stems | Book 2 / Luofu safe |
| **Wave 6** | **Amphoreus (`AMP`)** | Full Planar Set (`Remembrance`, `Erudition`, `Destruction`) | `~190` cards + `2` precons | *Chrysos Heirs* gilded frame theme, persistent `Memory` counter overlays, *Flame-Chase* Saga transitions | Gated to late-arc volume manifest (`min_book` / `valid_from`) |
| **Wave 7** | **Planarcadia (`PLN`)** | Finale Meta-Set (`Elation` + Cross-Path Convergence) | `~150` cards + Finale Encounter Deck | Fourth-wall stack-twist card overlays, theatrical mask constellation shader cues, multi-movement finale stems | **Strict Spoiler Firewall:** Late-arc finale identities and reveal names are **forbidden** in Waves 1–5 card titles, SVG text, filenames, captions, and audio cues |

---

## 2. 2D Card Asset Pipeline (`ef-card-assets::gen_2d` + `ef-asset-pipeline::art_material`)

### 2.1 Procedural SVG Card Renderer (`render_card_svg`)

Every `CardAssetInput` renders deterministically to a crisp, XML-escaped **300 × 420 px** SVG card document carrying the standard W3C SVG XML namespace (`xmlns` attribute). Zero external fonts, images, or network references are embedded—making every SVG self-contained and safe for offline inspection, diffing, and CI rendering.

| SVG Layer (Back-to-Front) | Visual Element | Driven By (`CardAssetInput` / `HsrCardSpec`) |
| --- | --- | --- |
| 1. **Outer Bevel & Color Gradient** | Rounded card border + linear mana-color frame gradient (mono-color, allied bicolor split, colorless metallic, or DFC dual-tone) | `spec.color_identity`, `palette_rgb`, `back_face_name` |
| 2. **Art Frame & Backdrop Motif** | Procedural geometric dreamscape / planar backdrop tinted to the card palette | `spec.id` (seeded PRNG), `palette_rgb`, `summon_kind` |
| 3. **Path Crest Emblem** | Crisp vector polygon sigil unique to each of the 10 `PathIdentity` variants | `spec.path` |
| 4. **Title Bar & Collector Metadata** | XML-escaped card name, collector number (`PEN-001`..`PEN-246`), and optional DFC back-face indicator | `spec.name`, `collector_number`, `back_face_name` |
| 5. **Rarity Badge** | Color-coded geometric rarity gem (`Common` slate, `Uncommon` silver, `Rare` gold, `Mythic` ember-orange) | `spec.rarity` |
| 6. **Toughness & Weakness Bar** | Diegetic white segmented shield bar + element-tinted Weakness glyphs (for combat units & bosses) | `spec.toughness_bar`, `ElementalType` |
| 7. **Ultimate Energy Arc** | Radial threshold arc indicator showing signature Ultimate charge cost | `spec.ultimate` (`threshold`, ability name) |
| 8. **Foil Sheen Overlay** | Diagonal specular highlight gradient (`opacity` tuned by rarity and `CardFrameTheme`) | `spec.rarity`, `vfx_preset_key` |

All user-facing text segments (`name`, `collector_number`, `back_face_name`, `rules_summary`) pass strict XML entity escaping (`&`, `<`, `>`, `"`, `'`) so titles with apostrophes, slashes, or punctuation never break SVG well-formedness.

### 2.2 Pure-Rust PNG Encoder (`encode_rgba_png`)

To stay 100% free of heavy external image-codec crates in the headless build graph, `gen_2d` ships a minimal, spec-compliant pure-Rust PNG encoder producing:

- **Format layout:** 8-byte PNG signature → `IHDR` chunk (8-bit truecolor RGBA, non-interlaced) → `IDAT` chunk (valid zlib wrapper + stored-deflate uncompressed scanline blocks with filter byte `0x00`, exact **Adler-32** checksum) → `IEND` chunk. Every chunk carries an exact **CRC-32** (IEEE 802.3 polynomial) checksum verified by unit tests.
- **Generated PNG artifacts per card:**
  - **Procedural Thumbnail (`render_card_thumbnail_png`):** Default `64 × 90 px` RGBA thumbnail (`CardAssetBuildConfig::thumb_width` / `thumb_height`) featuring seeded palette gradient, hex/wave motif, Path/color border trim, and rarity strip.
  - **Foil Metallic/Roughness PBR Mask (`render_foil_mask_png`, when enabled):** Linear-space RGBA mask encoding metallic sheen, surface roughness variation, and diagonal iridescent hologram shimmer bands keyed deterministically by card ID, rarity, and `PathIdentity`.

### 2.3 Deterministic PoT Shelf-Packed Texture Atlases & Compression Targets

Generated card rectangles feed directly into `ef_asset_pipeline::pack_pot_atlas` (and `pack_pot_atlas_with_format`), which sorts inputs deterministically by **padded height descending, then `id` ascending (lexicographic)**, guaranteeing zero-overlap, permutation-invariant `AtlasLayout` output with border padding and normalized UV bounds (`uv_min`, `uv_max`).

| Target Platform / Asset Class | `CompressionFormat` Variant | Max Page Dim | Mipmap Budget | Expected Footprint (w/ mips) |
| --- | --- | ---: | ---: | ---: |
| **Desktop Duel Card Art (sRGB)** | `Bc7Srgb` | `4096 × 4096` | `13` levels (`4096 → 1`) | `~21.3 MB` / page |
| **Desktop Foil / ORM / Normal (Linear)** | `Bc7Linear` | `2048 × 2048` | `12` levels (`2048 → 1`) | `~5.3 MB` / page |
| **Apple / Mobile Card Art** | `Astc4x4` | `4096 × 4096` | `13` levels | `~21.3 MB` / page |
| **Apple / Mobile Shared UI & Secondary** | `Astc6x6` | `2048 × 2048` | `12` levels | `~2.4 MB` / page |
| **Web `/elysianfields` High-Quality Art** | `Ktx2Uastc` *(default)* | `2048 × 2048` | `12` levels | `~5.5 MB` / page |
| **Web `/elysianfields` Compact Bulk / Foil** | `Ktx2Etc1s` | `2048 × 2048` | `12` levels | `~1.0`–`2.2 MB` / page |

**Atlas capacity check for `PEN` (`247` faces):**
- At default smoke thumbnail size (`64 × 90 px` + `2 px` padding = `68 × 94 px`), all `247` faces fit easily inside a single **`2048 × 1024 px`** (or `2048 × 2048 px` headroom) PoT page with zero overflow.
- At production `wasm32` tile size (`256 × 256 px`), `64` tiles pack per `2048 × 2048` page (`4` pages for the entire set; typically only `1`–`2` active match/draft pool pages resident in VRAM at once, staying well under the `<= 64 MB` `wasm32` and `<= 192 MB` native VRAM ceilings in [`ASSET_AND_AUDIO_PIPELINE.md`](./ASSET_AND_AUDIO_PIPELINE.md) §2.2).

### 2.4 Typed Craft-Suite Upgrade Plans (`storytold_bridge`)

Procedural SVG/PNG outputs make every card immediately playable and CI-verifiable on day one. For hero art finishing, `gen_2d` emits zero-shell, content-addressed `ToolInvocationPlan` specs via `ef_asset_pipeline::build_craft_plan` (see [`ASSET_TOOLING_AND_BEVY_STUDIO.md`](./ASSET_TOOLING_AND_BEVY_STUDIO.md) §4.1):

| `CraftTool` Variant | Upgrade Responsibility | Replaced / Enhanced Artifact |
| --- | --- | --- |
| **`VectorCraft`** | Replaces polygon placeholders with artist-refined Path sigils, Weakness icons, Set Keyrunes (`PEN`, `PEN2`, `HSS`, `JRL`, `XLU`, `AMP`, `PLN`), and ornamental borders | Canonical normalized SVG intermediates feeding card frames and MSDF atlases |
| **`TextureCraft`** | Synthesizes tileable cardstock paper grain, wear/edge-scuff masks, and Dreamscape foil micro-patterns | PoT tile inputs packed into `Bc7Linear` / `Ktx2Uastc` atlas pages |
| **`MaterialCraft`** | Bakes node-based PBR `albedo`, `orm`, `normal`, and anisotropic hosiery/foil macro-weave maps | Sidecar-validated `MaterialManifest` channels (`PbrChannelSpec`) |
| **`PhotoCraft`** | Non-destructive final portrait paintovers, rim-light passes, color-grading LUTs, and crop verification for illustrated card art | High-res `512²` / `1024²` linear/sRGB card plate masters |
| **`FontCraft`** | Subsets localized typography and builds `512 × 512` RGBA MSDF mana-pip, Path, and Weakness glyph atlases (`< 250 KB` web target) | Runtime glyph atlas replacing inline SVG fallback labels |

All plans enforce `offline_only == true`, discrete argv arrays (`InvocationMode::CliArgs`) or JSON-RPC payloads (`InvocationMode::McpToolCall`), strict POSIX repo-relative output keys, and pinned SHA-256 verification digests.

---

## 3. 3D Card Slab, Summon Rig & Hosiery Pipeline (`ef-card-assets::gen_3d` + `ef-asset-pipeline::mesh_rig`)

### 3.1 Spec-Compliant glTF 2.0 Binary (`.glb`) Card Slab Meshes

`generate_card_slab_glb(input: &CardAssetInput) -> Vec<u8>` emits a self-contained **glTF 2.0 Binary (`.glb`)** directly in memory with zero external geometry crates:

- **GLB container framing:**
  - 12-byte header: magic `0x46546C67` (`glTF`), version `2`, exact total byte length.
  - JSON chunk: chunk type `0x4E4F534A` (`JSON`), ASCII space (`0x20`) padded to a 4-byte boundary.
  - BIN chunk: chunk type `0x004E4942` (`BIN\0`), zero (`0x00`) padded to a 4-byte boundary.
- **Mesh geometry & PBR attributes:**
  - Scaled to standard TCG proportions (`63 mm × 88 mm` normalized world units) with beveled front face, back face, and foil edge trim.
  - Packed interleaved/contiguous buffer views with explicit `bufferViews` and `accessors` for `POSITION` (`VEC3`, exact `min`/`max` bounds), `NORMAL` (`VEC3` unit normals), `TEXCOORD_0` (`VEC2` non-overlapping front/back/edge UVs), and triangle `indices` (`UNSIGNED_SHORT`).
  - Embedded PBR metallic-roughness material (`pbrMetallicRoughness`) tinted from `palette_rgb`, with `metallicFactor` and `roughnessFactor` scaled cleanly by card rarity (`Common` matte cardstock through `Mythic` high-sheen foil).

### 3.2 4-Bone Skinned Humanoid Holographic Summon Proxy Meshes

For cards classified as `SummonProxyKind::HumanoidHologram` or `SummonProxyKind::BossAvatar` (and optionally any unit when `write_summon_rigs` is enabled), `generate_summon_rig_glb(input: &CardAssetInput)` emits both a valid skinned `.glb` and its matching `GltfVrmAssetSpec` verified by `ef_asset_pipeline::validate_mesh_rig`:

- **Required 5-bone core VRM humanoid hierarchy (`HumanoidSlot::REQUIRED_CORE`):**
  1. `Hips` (root, `parent_index: None`)
  2. `Spine` (`parent_index: Some(0)`)
  3. `Head` (`parent_index: Some(1)`)
  4. `LeftUpperLeg` (`parent_index: Some(0)`)
  5. `RightUpperLeg` (`parent_index: Some(0)`)
- **Skinning & IBM invariants enforced before export:**
  - **Max 4 bone influences per vertex:** Fixed-size `JOINTS_0` (`[u16; 4]`) and `WEIGHTS_0` (`[f32; 4]`) accessors.
  - **Normalized finite weights:** Every weight is finite and non-negative; active skinned vertices satisfy $\left|\sum_{i=0}^{3} w_i - 1.0\right| \le 10^{-4}$.
  - **Acyclic hierarchy & valid joint indices:** All bone parent links and non-zero-weight joint indices lie strictly in-bounds (`< bones.len()`) with zero cycles.
  - **Finite invertible inverse bind matrices (IBMs):** Every `[[f32; 4]; 4]` IBM carries 16 finite floats with non-degenerate norm, matching the bone bind transforms.
  - **LOD budget compliance:** Proxy rigs sit orders of magnitude below `LodBudget` caps (`<= 28,000` tris / `<= 96` bones for Hero VRM; `<= 42,000` tris / `<= 128` bones for Boss rigs; `<= 6,500` tris / `<= 24` bones for Holographic Bust fallbacks).

### 3.3 `HosierySidecarSpec` (`ef-cloth-hair-sim`) & `ef-vfx-summon` WGSL Bindings

Character cards whose `CardAssetInput::hosiery_preset_key` is populated (e.g., Robin, Firefly, Acheron, Sparkle, Black Swan, Kafka, Jade, Topaz, Silver Wolf, and future roster leads) receive a schema-validated JSON sidecar (`sidecars/<card_id>.material.json`) wrapping `ef_asset_pipeline::HosierySidecarSpec`, calibrated against the 7 canonical presets in `ef_cloth_hair_sim::HosieryPreset` (see [`HAIR_CLOTH_HOSIERY_SPEC.md`](./HAIR_CLOTH_HOSIERY_SPEC.md)):

| Field / Preset Family | Optical & Guide-Buffer Contract | Runtime Consumer |
| --- | --- | --- |
| **`preset` & `optical_params`** | Maps preset keys onto `HosieryPreset` (`Denier5UltraSheer`, `Denier15SheerSilk`, `Denier40SemiOpaque`, `Denier80MatteTights`, `FishnetFine`, `FishnetWide`, `LaceGarterTrim`) supplying finite `denier`, `extinction_sigma`, `rest_thickness`, `sheen_strength`, `anisotropy`, `PatternKind` (`SolidWeave` / `FishnetDiamond`), `lattice_pitch_mm`, `cord_radius_mm`, and `knot_bulge_strength` | `ef-cloth-hair-sim` (`120 Hz` XPBD + optical extractor) |
| **Beer–Lambert bounds** | `min_transmittance` / `max_transmittance` within `[0.0, 1.0]` and `max_absorption_sigma >= extinction_sigma`; verified by `validate_material_manifest` via `evaluate_hosiery_transmittance` and `evaluate_fishnet_coverage` | `ef-asset-pipeline::art_material` + `hosiery_anisotropic.wgsl` |
| **Guide-buffer provenance** | Non-zero `guide_buffer_checksum` and `guide_buffer_len` tying the baked sidecar to the mandatory demodulation guide layout in [`PATH_TRACING_NEURAL_RENDERING.md`](./PATH_TRACING_NEURAL_RENDERING.md) | Tier 1–4 denoiser & ray-reconstruction passes |

**`ef-vfx-summon` WGSL Shader & Palette Bindings (`VfxBindingMeta`):**
Each card sidecar also records typed VFX preset bindings linking its `PathIdentity` and `ElementalType` (`ef_vfx_summon::path_palette`, `element_palette`) to the three embedded WGSL shaders in `ef_vfx_summon::ShaderAssetCatalog`:
1. **`SUMMON_CIRCLE_WGSL`** (`summon_circle.wgsl`) — Rotating Path-sigil projection disc unfolding beneath the elevated card slab.
2. **`HOLOGRAM_AVATAR_WGSL`** (`hologram_avatar.wgsl`) — Fresnel scanline rim, rise-dissolve clip, and color-keyed echo for summon/transform cut-ins.
3. **`WEAKNESS_BREAK_FLASH_WGSL`** (`weakness_break_flash.wgsl`) — Elemental glass-shatter flash triggered by `CombatVfxEvent::WeaknessBreak`.

### 3.4 Upgrade Path: Procedural Proxies → Illustrated Art, Full VRM & `ef-rig-anim`

```mermaid
flowchart LR
    P0["Stage 0 (Automated Now)\nProcedural SVG/PNG + .glb Slab\n5-Bone Hologram Proxy + Sidecar"]
    P1["Stage 1 (Art Finishing)\nVectorCraft / PhotoCraft / MaterialCraft\nBC7 / ASTC / KTX2 High-Res Atlases"]
    P2["Stage 2 (Avatar Production)\nVRM 1.0 Hero / Boss Rigs\n(<= 28k/42k tris, avian3d spring bones)"]
    P3["Stage 3 (Motion & Optics)\nPlanned ef-rig-anim Retargeter\n120 Hz XPBD Hair/Cloth/Hosiery"]

    P0 --> P1 --> P2 --> P3
```

Because **every stage shares identical card IDs, `collector_number` keys, `HosierySidecarSpec` schemas, `HumanoidSlot` bone enums, and `audio_cue_id` joins**, art teams can drop upgraded high-resolution card plates, VRM 1.0 character rigs, or `bevy-mocap` animation clips (retargeted via the planned pure-Rust **`ef-rig-anim`** crate specified in [`ASSET_TOOLING_AND_BEVY_STUDIO.md`](./ASSET_TOOLING_AND_BEVY_STUDIO.md) §2.4) one card at a time without altering rules code, draft manifests, or `Stage3dAct` bindings.

---

## 4. Audio SFX, Stems & Voice Licensing Pipeline (`ef-card-assets::gen_audio` + `ef-asset-pipeline::audio_graph`)

### 4.1 Deterministic 16-Bit PCM `.wav` Synthesizer (`generate_card_sfx_wav`)

`gen_audio` synthesizes valid **RIFF/WAVE** (`fmt ` + `data` chunks, mono 16-bit signed little-endian PCM) at **`24,000 Hz`** (default matching Voicebox dry masters and compact web bundles) or **`48,000 Hz`** (production SFX/music master tier). Synthesis is strictly deterministic—using seeded harmonic/FM oscillators keyed by `(card_id, PathIdentity, ElementalType, CardAudioCueKind)` with zero external audio libraries or network calls:

| `CardAudioCueKind` | Gameplay Trigger | Synthesis Character | Normalization Target |
| --- | --- | --- | --- |
| **`EnterBattlefield`** | Permanent enters / summon materializes | Warm Path-weighted chord swell + clean attack envelope | `<= -1.0 dBTP` (linear peak `<= 0.891` FS) |
| **`Attack`** | Combat strike / damage ping | Crisp elemental transient burst (metallic for `Physical`, sharp shimmer for `Ice`/`Lightning`, low thump for `Fire`/`Quantum`) | `<= -1.0 dBTP` |
| **`WeaknessBreak`** | Toughness bar transitions `> 0 → 0` | High-transient crystalline shatter harmonic sweep + resonant decay chime | `<= -1.0 dBTP` |
| **`Ultimate`** | Instant-speed Ultimate activation | Ascending dual-detuned FM riser + wide chord impact | `<= -1.0 dBTP` |
| **`BossPhase`** | Multi-phase Boss Saga / transform flip | Sub-bass impact drop + dramatic harmonic tension sting | `<= -1.0 dBTP` |

Every synthesized buffer applies a click-free attack/release envelope and a deterministic peak limiter enforcing strictly **`peak_dbtp <= -1.0 dBTP`** (leaving headroom under `ef_asset_pipeline::audio_graph`'s `-0.5 dBTP` validator ceiling).

### 4.2 HOYO-MiX Musical Stem Cue Bindings & Boss-Phase Transition Edges

Each generated card bundle registers typed `AudioStemSpec` entries (`StemKind::SfxOneShot`, plus `StemKind::MusicLoop` / `StemKind::BossPhaseTransition` / `StemKind::VoiceLine` when `ost_stem_id` or `voice_cue_id` is declared) and `BossPhaseTransitionEdge` records validated via `ef_asset_pipeline::validate_audio_graph`:

- **Loop integrity:** `MusicLoop` and `AmbienceBed` stems must declare sample-exact loop bounds satisfying `loop_start_frame < loop_end_frame <= frame_count`.
- **Boss-phase edge hygiene:** Every `BossPhaseTransitionEdge` (`from_stem_id`, `to_stem_id`, `phase_index`, `crossfade_ms`, optional `stinger_stem_id`) must reference existing stems in the manifest, forbid self-loops and duplicate edges, and pair cleanly with `ef_vfx_summon::BossPhaseAudioDirector` and `SoundCueType::BossPhase` choreography described in [`ASSET_AND_AUDIO_PIPELINE.md`](./ASSET_AND_AUDIO_PIPELINE.md) §6.
- **Dialogue ducking:** Active `VoiceLine` cues (`24 kHz` mono masters, `-16.0 LUFS`, `<= -1.5 dBTP`) trigger `-6 dB` to `-10 dB` sidechain attenuation across music and ambience buses.

### 4.3 Fail-Closed `DistributionProfile::Commercial` vs. `NonCommercial` Voice Gate

Aligned with `ef_stage3d_core::DistributionProfile` and `CastEntry` / `CastMember` manifests (see [`STAGE3D_VTUBER_BRIDGE.md`](./STAGE3D_VTUBER_BRIDGE.md) §4.2 and [`ASSET_AND_AUDIO_PIPELINE.md`](./ASSET_AND_AUDIO_PIPELINE.md) §5.4):

| Profile | Cloned Reference Voices (`cloned_voice: true` / `non_commercial_only: true`) | Gate Outcome (`validate_audio_graph`) |
| --- | --- | --- |
| **`DistributionProfile::NonCommercial`** | Permitted when explicitly tagged (e.g. `license_tag: "non-commercial-only"`) | Passes with profile recorded in report |
| **`DistributionProfile::Commercial`** | **Strictly blocked** if `fallback_voice_id` is missing or invalid (`AudioIssueCode::CommercialLicenseBlocked`) | **Fails closed** — halts manifest emission and packaging until a verified non-cloned fallback voice is bound |

Every character `CastMember` / `CastEntry` carrying a cloned voice reference MUST simultaneously retain:
1. An Apache-compatible designed-voice `design_prompt`.
2. A commercial-safe non-cloned fallback voice binding (canonical narrator fallback UUID `00613a3b-6460-4b4c-81df-13b06418310e`).

---

## 5. CLI/MCP Automation, Artifact Layout & Offline Determinism

### 5.1 Unified `set_asset_manifest.json` & FNV-1a `bundle_hash`

`generate_card_assets_for_inputs(set_code, inputs, out_dir, config)` writes a deterministic `SetAssetBuildReport` serialized to `<out_dir>/set_asset_manifest.json` containing:

- `set_code` (`"PEN"`, `"HSS"`, `"JRL"`, etc.) and `distribution_profile`.
- Aggregate counts and byte totals (`card_count`, `face_count`, `svg_bytes`, `png_bytes`, `glb_bytes`, `wav_bytes`, `sidecar_count`, `craft_plan_count`).
- Packed PoT `AtlasLayout` dimensions, compression profile, and utilization ratio.
- Explicit validation pass flags (`atlas_ok`, `mesh_ok`, `materials_ok`, `audio_ok`, `craft_plans_ok`).
- **Deterministic 64-bit FNV-1a `bundle_hash`:** Computed across canonically sorted `(card_id, collector_number, asset_path, byte_len, content_hash)` entries plus atlas coordinates and manifest metadata. Two independent output directory runs with identical inputs yield the exact same 16-hex-digit `bundle_hash`.

**Path sanitization invariant:** Every card identifier used in output filenames is strictly sanitized to `[a-z0-9_-]` (rejecting empty IDs, slashes, backslashes, `..`, and control characters) so generated bundles can never escape `out_dir`.

### 5.2 Planned `ef-cli` & `ef-engine-mcp` Integration

Building directly on the 12-tool `ef-cli` / `ef-engine-mcp` surface documented in [`UNIVERSAL_MTG_ENGINE_AND_MCP.md`](./UNIVERSAL_MTG_ENGINE_AND_MCP.md) and [`ASSET_TOOLING_AND_BEVY_STUDIO.md`](./ASSET_TOOLING_AND_BEVY_STUDIO.md) §4.2, Wave `G14b` wires two dedicated card-production tools over the same offline stdio JSON-RPC 2.0 framing:

| Command / MCP Tool | Proposed CLI Syntax | Purpose & Output Contract |
| --- | --- | --- |
| **`inspect_hsr_set`** | `ef-cli cards inspect --set pen\|hss\|jrl\|catalog [--draft-seed <u64>] [--json]` | Reports exact card/face counts, rarity & color breakdowns, designated commanders, hosiery/VFX/audio coverage, and optional deterministic 4-player draft pod report (`draft_hash`, `240` drafted slots, `60`-card deck legality) |
| **`generate_card_assets`** | `ef-cli cards generate --set pen\|hss\|jrl\|catalog --out <dist/path> [--profile commercial\|non-commercial] [--max-atlas-dim <pow2>] [--sample-rate 24000\|48000] [--json]` | Runs `ef-card-assets::generate_card_assets_for_inputs`, executes all `ef-asset-pipeline` gates, writes `dist/` artifacts + `set_asset_manifest.json`, and returns JSON summary with `bundle_hash` and validation status |

### 5.3 Gitignored `dist/` Artifact Layout

All generated binaries reside under the repository's gitignored `/dist/` root (`zero` binary bloat committed to git):

```text
dist/
└── cards/
    └── pen/
        ├── set_asset_manifest.json         # Unified SetAssetBuildReport + FNV-1a bundle_hash
        ├── atlas/
        │   └── pen_atlas_layout.json       # Deterministic PoT AtlasLayout (UVs, padding, format)
        ├── svg/
        │   ├── pen-001.svg                 # 300x420 XML-escaped vector card (front face)
        │   └── pen-003_back.svg            # DFC transform back face (e.g. Stellaron Hunter SAM)
        ├── png/
        │   ├── pen-001_thumb.png           # Pure-Rust RGBA thumbnail (default 64x90)
        │   └── pen-001_foil.png            # Linear metallic/roughness/shimmer foil PBR mask
        ├── glb/
        │   ├── pen-001_slab.glb            # glTF 2.0 beveled card slab + PBR foil material
        │   └── pen-001_rig.glb             # 5-bone skinned humanoid/boss holographic summon proxy
        ├── wav/
        │   ├── pen-001_etb.wav             # 24/48 kHz 16-bit PCM mono <= -1.0 dBTP
        │   ├── pen-001_break.wav
        │   ├── pen-001_ultimate.wav
        │   └── pen-001_boss_phase.wav
        └── sidecars/
            ├── pen-001.material.json       # MaterialManifest + HosierySidecarSpec + VFX bindings
            └── pen-001.craft_plans.json    # Typed zero-shell ToolInvocationPlan upgrade recipes
```

### 5.4 Headless CI Verification & Smoke Budgets

All checks run strictly offline on CPU-only CI runners with zero GPU drivers, audio devices, or network calls:

| Gate | Verification Command / Assertion | Pass Criterion & Target Budget |
| --- | --- | --- |
| **Crate lint & format** | `cargo fmt -p ef-hsr-sets -p ef-card-assets -- --check && cargo clippy -p ef-hsr-sets -p ef-card-assets --all-targets --offline -- -D warnings` | Zero diffs, zero warnings (incl. `struct_excessive_bools`, `fn_params_excessive_bools`, `map_err_ignore`, `unused_result_ok`) |
| **`PEN` catalog & draft invariants** | `cargo test -p ef-hsr-sets --offline` | `246` unique cards, `247` faces (`100C / 80U / 50R / 16M`), `5` allied-pair designated commanders, `240` drafted slots, legal `60`-card decks, deterministic `draft_hash` |
| **37-card starter asset smoke** | `cargo test -p ef-card-assets --offline` (`hss_set` + `jarilo_set` + `penacony_designated_commanders`) | `< 2 s` wall time; valid SVG XML, PNG magic + CRC-32 + Adler-32, GLB header/chunks + `validate_mesh_rig` PASS, WAV RIFF header + `<= -1.0 dBTP`, `validate_audio_graph` PASS |
| **Full `PEN` 246-card (247-face) batch** | Planned `ef-cli cards generate --set pen --out dist/cards/pen` | `< 10 s` CPU time; single `2048 × 1024`–`2048²` PoT smoke atlas, `0` validation errors, `<= 15 MB` uncompressed smoke bundle |
| **Commercial license fail-closed** | Fixture with `cloned_voice: true` and `fallback_voice_id: None` under `DistributionProfile::Commercial` | Blocked with `AudioIssueCode::CommercialLicenseBlocked` (exit non-zero) |
| **Hash reproducibility check** | Two independent tempdir runs of `generate_card_assets_for_inputs` | Exact 16-hex-digit FNV-1a `bundle_hash` match |
| **Zero-GPU & clean-room boundary** | Dependency graph + static source scan | Zero `bevy_render` / `wgpu` edges in headless crates; zero external runtime URLs or absolute local paths |
