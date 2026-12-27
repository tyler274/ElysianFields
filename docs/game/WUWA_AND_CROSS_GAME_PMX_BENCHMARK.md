# Wuthering Waves Catalog Adapter and Cross-Game PMX Benchmark

## 1. Overview

`crates/ef-hoyo-model-catalog` extends its offline Phoshco model catalog
indexer (`src/catalog.rs`) to support `Phoshco/ww` (*Wuthering Waves*,
`wuwa.json` + optional `skins.json`) alongside the four existing HoYoverse
franchises (`hsr`, `genshin`, `zzz`, `hna`), and adds a deterministic
`CrossGameBenchmarkReport` aggregator for fabric, garter, jiggle, and rig
reference benchmarking across all five franchises.

The crate remains `#![forbid(unsafe_code)]`, `wasm32-unknown-unknown`-clean,
and strictly offline with zero additional dependencies.

## 2. Clean-Room Offline Policy

- Never clone `Phoshco/ww`, fetch remote assets, or perform HTTP requests
  during catalog indexing, PMX parsing, or benchmarking.
- The `ww/` directory under `--mirror-root` (default:
  `/home/luluco/code/hoyoverse-model-mirror/`) is completely optional.
- When `ww/wuwa.json` is absent, `index_mirror` records `"ww/wuwa.json"` in
  `HoyoverseCatalogIndex::missing_catalogs`, and `CrossGameBenchmarkReport`
  marks `GameId::WutheringWaves` with `FranchiseMirrorStatus::MissingMirror`
  (serialized as `"missing_mirror"`) without returning an error.
- Never commit `.pmx`, `.png`, `.tga`, or third-party model textures or
  binaries into the repository.

## 3. Wuthering Waves (`GameId::WutheringWaves`) Adapter

Expected optional directory layout under `<mirror_root>`:

```text
hoyoverse-model-mirror/
  hsr/
    hsr.json
    skins.json            (optional)
  gi/                     (or genshin/)
    genshin.json
    skins.json            (optional)
  zzz/
    zzz.json
    skins.json            (optional)
  hna/
    hna.json
    skins.json            (optional)
  ww/                     (optional; missing_mirror when absent)
    wuwa.json
    skins.json            (optional)
    chars/<Dir>/<Model>.pmx
  model-viewer/
    docs/res/assets/<Game>/<Portrait>.png
```

Catalog metadata mapping:

- `GameId::WutheringWaves.as_str()` -> `"wuwa"`
- `GameId::WutheringWaves.display_name()` -> `"Wuthering Waves"`
- `GameId::WutheringWaves.mirror_dir()` -> `"ww"`
- `GameId::WutheringWaves.catalog_candidates()` ->
  `["ww/wuwa.json", "wuwa/wuwa.json", "wuwa.json"]`
- `GameId::WutheringWaves.skin_candidates()` ->
  `["ww/skins.json", "wuwa/skins.json"]`

Schema compatibility notes:

- `RawPhoshcoCharacter` accepts both `weaponType` and `weapon` as aliases for
  `weapon_type`, and accepts `attribute` as an alias for `element`, preserving
  full backward compatibility with `hsr.json`, `genshin.json`, `zzz.json`,
  `hna.json`, and `skins.json`.
- Path resolution reuses `safe_join` (rejecting `..`, absolute roots, and
  Windows prefixes) and checks both `<directory>/<pmx>` and
  `ww/<directory>/<pmx>` so manifests omitting the `ww/` prefix still resolve.
- Portrait lookup checks the raw relative path,
  `model-viewer/docs/res/assets/<image>`, `model-viewer/res/assets/<image>`,
  and `ww/<image>`.
- Viewer slug normalization matches Phoshco rules (`%20` decoding, lowercase,
  ASCII alphanumeric stripping; for example, `Rover%20(Spectro)` ->
  `roverspectro`, `Jinhsi (Peach Blossom)` -> `jinhsipeachblossom`).

## 4. Cross-Crate Compatibility Note

`crates/ef-hoyo-import` maps `GameFilter` values into `Option<GameId>` without
exhaustively matching on `GameId`. Adding `GameId::WutheringWaves` requires
zero edits to `ef-hoyo-import` or other workspace crates. If a dedicated
`--game wuwa` CLI filter is desired later, it can be added as a separate
follow-up change extending `GameFilter` in `crates/ef-hoyo-import`.

## 5. CrossGameBenchmarkReport API

`CrossGameBenchmarkReport` aggregates deterministic, `BTreeMap`-ordered
catalog and semantic extraction statistics across all five `GameId::ALL`
franchises:

- Franchise presence: `FranchiseMirrorStatus::Present` (`"present"`) or
  `FranchiseMirrorStatus::MissingMirror` (`"missing_mirror"`).
- Model counts: `catalog_entries`, `skin_entries`, `present_pmx_count`,
  `parsed_pmx_count`, `failed_pmx_count`.
- Geometry and rig counts: `total_vertices`, `total_materials`, `total_bones`,
  `total_rigid_bodies`, `total_spring_chains`, `total_collider_proxies`,
  `total_garter_straps`, `total_jiggle_groups`, `total_skindentation_zones`,
  `total_abyssal_void_materials`.
- Tracked `BENCHMARK_SEMANTIC_TAGS` (8 tags, keyed via `semantic_tag_key`):
  1. `hosiery_stockings` (`SemanticTag::HosieryStockings`)
  2. `garter_strap` (`SemanticTag::GarterStrap`)
  3. `lace_trim` (`SemanticTag::LaceTrim`)
  4. `skindentation_zone` (`SemanticTag::SkindentationZone`)
  5. `soft_tissue_jiggle` (`SemanticTag::SoftTissueJiggle`)
  6. `hair_chain` (`SemanticTag::HairChain`)
  7. `skirt_cloth` (`SemanticTag::SkirtCloth`)
  8. `abyssal_void` (`SemanticTag::AbyssalVoid`)

For each tag, `SemanticTagStats` records `material_hits`, `bone_hits`,
`rigid_body_hits`, and `models_with_tag` (counting each parsed model at most
once per tag).

Helpers:

- `CrossGameBenchmarkReport::new(mirror_root)` -- initializes all 5 franchises
  as `MissingMirror` with zeroed semantic tag buckets.
- `CrossGameBenchmarkReport::from_index(index)` -- populates catalog counts and
  mirror status from an existing `HoyoverseCatalogIndex`.
- `record_model_extraction(game, vertex_count, extraction)` -- pure in-memory
  (`wasm32`-clean) accumulation from `RigPhysicsExtraction`.
- `record_model_failure(game)` -- increments `failed_pmx_count` without
  aborting the benchmark.
- `finalize_totals()` -- recomputes `totals` deterministically across all
  franchise buckets.
- `benchmark_mirror(root, options)` -- full offline mirror benchmark.
- `benchmark_mirror_with_limit(root, options, max_models_per_game)` --
  deterministic capped sample benchmark sorted by `(game, is_skin, slug, id)`.

## 6. Offline Reference Benchmark Results

Measured strictly offline via `opportunistic_live_cross_game_mirror_benchmark`
against `/home/luluco/code/hoyoverse-model-mirror/`
(`max_models_per_game = 5`, `include_skins = true`, `compute_hashes = false`):

- Summary: `present_franchises=4`, `missing_franchises=1` (`wuwa` reported as
  `missing_mirror`), `catalog_entries=545`, `present_pmx=545`,
  `parsed_pmx=20`, `failed_pmx=0`.

| Franchise | Status | Entries | Skins | Present PMX | Parsed | Failed | Verts | Mats | Bones | Rigid Bodies | Spring Chains | Garters | Jiggle Groups | Skindent | Abyssal |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `genshin` | `present` | 247 | 79 | 247 | 5 | 0 | 107434 | 122 | 1831 | 1311 | 44 | 1 | 10 | 0 | 0 |
| `hna` | `present` | 26 | 0 | 26 | 5 | 0 | 146016 | 76 | 1883 | 995 | 46 | 0 | 8 | 0 | 0 |
| `hsr` | `present` | 145 | 32 | 145 | 5 | 0 | 177661 | 184 | 2285 | 1747 | 123 | 1 | 7 | 0 | 0 |
| `wuwa` | `missing_mirror` | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| `zzz` | `present` | 127 | 46 | 127 | 5 | 0 | 136877 | 115 | 1902 | 1300 | 73 | 1 | 14 | 0 | 0 |

Cross-franchise semantic tag totals across the 20 sampled models:

| Semantic Tag Key | Models With Tag | Material Hits | Bone Hits | Rigid Body Hits |
| --- | ---: | ---: | ---: | ---: |
| `hosiery_stockings` | 3 | 2 | 1 | 0 |
| `garter_strap` | 3 | 3 | 0 | 0 |
| `lace_trim` | 1 | 0 | 2 | 4 |
| `skindentation_zone` | 0 | 0 | 0 | 0 |
| `soft_tissue_jiggle` | 18 | 1 | 94 | 74 |
| `hair_chain` | 19 | 24 | 793 | 688 |
| `skirt_cloth` | 20 | 54 | 3721 | 3246 |
| `abyssal_void` | 0 | 0 | 0 | 0 |

Note: `skindentation_zone` and `abyssal_void` are zero in the first-5
alphabetical sample per franchise; targeted characters (for example,
Abyss-themed or thigh-band-heavy models) exercise those tags on a full-mirror
pass (`benchmark_mirror` with `max_models_per_game = None`).

## 7. Cross-Game Rigging and Shader Observations

- **HSR / GI / ZZZ / HNA**: All four HoYoverse mirrors share Phoshco's JSON
  manifest format, CJK/EN material naming conventions, and PMX 2.0/2.1 spring
  rigid-body chains, enabling a single classifier pipeline for hosiery, garter
  splines, lace trim, skindentation bands, soft-tissue jiggle, hair chains,
  skirt cloth, and abyssal void shaders. In the 5-model sample per game, HSR
  exhibits the highest average spring-chain density (`123 / 5 = 24.6` chains
  per model) and vertex count (`177661 / 5 = 35532`), while ZZZ shows the
  highest soft-tissue jiggle group count (`14 / 5 = 2.8` groups per model).
- **Wuthering Waves (WuWa)**: Uses the same catalog abstraction under optional
  `ww/wuwa.json` + `ww/skins.json`, with `weapon`/`attribute` field aliases so
  local community PMX exports can be indexed and benchmarked alongside
  HoYoverse assets using the exact same `extract_rig_physics` semantic hooks.
- **Downstream pipelines**: `avian-avbd-cloth` consumes `spring_chains`,
  `collider_proxies`, and `jiggle_groups`; `bevy-wesl-hosiery` consumes
  `garter_straps`, `skindentation_zones`, and `abyssal_void_materials`.

## 8. Verification

Run via the workspace Nix shell with bounded parallelism (`CARGO_BUILD_JOBS=2`,
`-j 2`):

```bash
cargo fmt -p ef-hoyo-model-catalog -- --check
cargo clippy --offline -j 2 -p ef-hoyo-model-catalog --all-targets -- -D warnings
cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-hoyo-model-catalog
cargo test --offline -j 2 -p ef-hoyo-model-catalog
```
