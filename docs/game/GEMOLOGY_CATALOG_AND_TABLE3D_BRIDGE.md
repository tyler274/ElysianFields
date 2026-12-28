# Gemology Project Catalog and Tabletop 3D Bridge

Offline gemstone diagram catalog, CLI/MCP toolchain, orthographic PMX bust
intaglio relief projector, and pure-Rust tabletop crystal mesh bridge built on
`bevy-gemcut-core` and `ef-hoyo-model-catalog`.

## 1. Crate Layout

- `crates/ef-gemology-catalog/` (`ef-gemology-catalog` lib + `ef-gemology-cli` bin):
  - `src/catalog.rs`: Offline SHA-256 deduplicated catalog manifest supporting
    `.asc` (GemCAD), `.gem` (bounded binary), and `.gcs` (XML) diagrams with
    license, attribution, author, symmetry, gear, RI, facet count, and optical
    metrics (`iso`, `cos`, `fire`, `scint`, `window`). Pre-populated with all 12
    clean-room reference cuts from `bevy-gemcut-core::presets::PresetCut::ALL`.
  - `src/intaglio_proj.rs`: Deterministic orthographic software rasterizer
    projecting triangle meshes (including `ef-hoyo-model-catalog::parse_pmx`
    models) into normalized `[0.0, 1.0]` `bevy_gemcut_core::intaglio::ReliefHeightfield`
    grids with background margin, optional `bust_top_fraction` framing, and soft
    silhouette bevel smoothing for Peak Reverse Intaglio and Essex Crystal carving.
  - `src/mcp.rs`: Pure-Rust newline-delimited JSON-RPC 2.0 stdio MCP server
    (protocol version `2024-11-05`).
  - `src/main.rs`: Declarative `clap 4.6` CLI (`ef-gemology-cli`).
- `crates/ef-bevy-table-3d/src/gemcut_bridge.rs`:
  - Pure-Rust converter turning any `bevy-gemcut-core` cut and mineral preset
    into validated sharp-normal triangle buffers (`positions`, `normals`,
    `indices`) and a `GemstoneCrystalDescriptor` mapped to the five tabletop
    Stellaron crystal variants (`amber_gold`, `cyan`, `emerald_green`,
    `magenta`, `sapphire`) while preserving `scene_3d.rs` WebGL2 LDR hue clamping.
  - Under `--features 3d-pbr`, adds `build_bevy_gem_mesh`,
    `build_stellaron_preset_mesh`, `build_bevy_gem_material`, and lossless
    `From` conversions to/from `scene_3d::StellaronCrystalVariant`.

## 2. CLI Subcommands (`ef-gemology-cli`)

| Command | Purpose |
| --- | --- |
| `list` | List designs from the 12 built-in cuts or a `--catalog` JSON manifest |
| `inspect <target>` | Show geometry, symmetry, gear, RI, proportions, and watertightness |
| `analyze <target>` | Run deterministic spectral raytracing for `--mineral` |
| `export-obj <target>` | Export sharp-normal Wavefront `.obj` mesh (stdout or `--out`) |
| `optimize <target>` | Run merit-function crown/pavilion angle optimization (`--out-asc`) |
| `project-intaglio <pmx>` | Project a local `.pmx` bust into a `ReliefHeightfield` JSON |
| `mcp` | Serve stdio JSON-RPC 2.0 MCP tools |

All commands accept `--format text|json`.

## 3. MCP Tools (`ef-gemology-cli mcp`)

- `gemology_list`
- `gemology_inspect`
- `gemology_analyze`
- `gemology_export_obj`
- `gemology_optimize`
- `gemology_project_intaglio`

## 4. LDR Hue-Clamping Guarantee

The crystal bridge mirrors and (under `3d-pbr`) directly reuses
`scene_3d::StellaronCrystalPbrSpec::effective_emissive_rgb`. When `ldr_safe` is
enabled (WebGL2 without HDR tonemapping), linear emissive RGB channels are scaled
proportionally so the peak channel never exceeds `0.80` (`0.80 * 1.22 <= 1.0`),
preserving exact chromatic hue ratios across cyan, emerald green, amber gold,
magenta, and sapphire crystals.

## 5. Verification

- Offline tests cover all 12 reference cuts, SHA-256 deduplication across
  `.asc`/`.gem`/`.gcs`, full CLI roundtrips, stdio MCP roundtrips, synthetic PMX
  bust orthographic projection, optional read-only `$HOYOVERSE_MODEL_MIRROR`
  projection smoke testing, and `ef-bevy-table-3d` sharp-normal and LDR
  hue-preservation checks.
- `ef-gemology-catalog` library target is `wasm32-unknown-unknown` clean and
  both crates enforce `#![forbid(unsafe_code)]`.
