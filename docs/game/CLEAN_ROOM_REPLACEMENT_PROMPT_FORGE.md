# Clean-Room Replacement Asset Prompt Forge

Authoritative specification for `crates/ef-asset-prompt-forge/` (`ef-prompt-forge`
CLI), which manages the end-of-development clean-room asset replacement
lifecycle and emits deterministic, reusable, trademark-free generation prompts
across 2D art, 3D rigs, garment optical presets, 3D arenas, adaptive music
stems, and commercial voice profiles.

## 1. Design Goals & Invariants

- **Pure Rust, zero unsafe, `wasm32`-clean `--lib`**: `#![forbid(unsafe_code)]`,
  no network calls, no new external dependencies beyond workspace `serde`,
  `serde_json`, `thiserror`, and native-only `clap = "4.6"`.
- **Strict ASCII output**: all emitted JSON and Markdown packs are pure ASCII.
- **Deterministic digests**: every emitted prompt pack carries a pure-Rust
  FIPS 180-4 SHA-256 `determinism_digest` computed over its canonical JSON
  representation (excluding the digest field itself).
- **Commercial fail-closed gate**: `Dev` builds allow temporary mirrored
  placeholders with structured advisories; `Commercial` builds fail closed
  whenever any registered asset is not `CleanRoomFinal`, lacks a valid 64-hex
  SHA-256 final artifact digest, or still holds a `temporary_source_ref`.
- **Zero trademark or spoiler leakage**: every emitted pack (positive prompt,
  negative prompt, metadata, and structured spec JSON) is scanned by the
  built-in clean-room linter before returning `Ok`.

## 2. Asset Swap Lifecycle (`src/lifecycle.rs`)

Each replaceable slot progresses strictly along:

```text
TemporaryMirror -> GeneratedCandidate -> CleanRoomFinal
                        |
                        +-> TemporaryMirror (explicit candidate rejection)
                        +-> GeneratedCandidate (iterative re-roll)
```

Direct jumps from `TemporaryMirror` to `CleanRoomFinal` and regressions out of
`CleanRoomFinal` are rejected with `LifecycleError::InvalidTransition`.
Finalizing a `CleanRoomFinal` record clears `temporary_source_ref` and requires
a lowercase 64-character SHA-256 hex digest.

Supported `AssetDomain` values:

1. `card_art_2d` -- 2D card illustrations and 16:9 splash compositions with
   explicit typography-safe zones.
2. `character_model_3d` -- orthographic T-pose turnaround sheets, LOD0/LOD1
   triangle budgets, UV/texel density, secondary-motion bone chains (hair,
   skirt/coat, garter, soft secondary), and garment material lists.
3. `garment_material_preset` -- Beer-Lambert denier thickness, sheer
   transmission, skindentation depth, sheer-sleeve falloff, abyssal parallax
   layer counts, anisotropic GGX roughness, lace alpha-cutout masks, and
   metalness ranges.
4. `environment_arena_3d` -- tabletop duel sightlines, playmat center
   clearance, lighting rigs, parallax skybox layers, and LOD tiers.
5. `music_stem_track` -- three-layer adaptive stems (exploration, combat,
   climax) specifying BPM, key, time signature, loop bars, LUFS targets, and
   transition cues.
6. `voice_design_profile` -- commercial-safe OmniVoice `design_prompt` profiles
   that lock the fallback narrator UUID to
   `00613a3b-6460-4b4c-81df-13b06418310e`.

## 3. Abstract Style Fusion Engine (`src/style_fusion.rs`)

`StyleFusionEngine` normalizes non-negative finite weights across five
trademark-free aesthetic pillars and synthesizes ranked visual, material,
lighting, and audio prompt clauses:

| Pillar | Abstract Craft Emphasis |
| --- | --- |
| `cosmic_rail_elegance` | Clean cel-PBR readability, astral geometric filigree, satin porcelain and champagne brass |
| `resonant_kinetic_craft` | Sculpted tactical straps, articulated layered silhouettes, acoustic frequency arcs |
| `victorian_noir_baroque` | Aristocratic scalloped floral lace, tailored corset seams, garter hardware, chiaroscuro lighting |
| `elemental_rift_optics` | Crisp silhouette readability, painterly horizon separation, multi-layer starry-void parallax rifts |
| `urban_tactile_contrast` | Bold color-blocking, matte technical weaves contrasted against glossy vinyl and brushed chrome |

Invalid weight vectors (negative, NaN/infinite, or all-zero) fail closed with
`StyleFusionError`. Built-in presets include `astral_opera()`, `noir_baroque()`,
`kinetic_vanguard()`, `abyssal_elegy()`, `urban_oracle()`, and
`balanced_pentad()`.

## 4. Clean-Room Linter & Starter Catalog

- `lint_text_clean_room` and `lint_prompt_pack` reject external franchise,
  studio, and character names plus blocked internal spoiler identifiers across
  every text field (including negative prompts and serialized spec JSON).
- `starter_replacement_briefs()` provides 16 strictly original flagship briefs
  spanning all six `AssetDomain` categories: cosmic conductor, glacial
  commander, fortune weaver, velvet strategist, armored ember knight, crimson
  abyssal blade, automaton envoy, doll savant, lace-cuff confectioner, urban
  ether tactician, dawn champion arena/theme, astral terminus arena, and
  golden-thread oracle theme/voice (plus urban tactician voice).

## 5. CLI Usage (`ef-prompt-forge`)

```bash
# List all starter clean-room replacement briefs (or filter by --domain).
ef-prompt-forge list
ef-prompt-forge list --domain character-model-3d

# Emit deterministic JSON or Markdown prompt packs plus manifest.json.
ef-prompt-forge emit --out dist/prompt-packs --format json
ef-prompt-forge emit --out dist/prompt-packs-md --format md

# Evaluate lifecycle release gates (commercial exits non-zero if blocked).
ef-prompt-forge audit-commercial --mode dev
ef-prompt-forge audit-commercial --mode commercial

# Lint all starter packs or a single serialized EmittedPromptPack JSON file.
ef-prompt-forge lint-prompts
ef-prompt-forge lint-prompts --input dist/prompt-packs/cosmic-conductor-art.json
```
