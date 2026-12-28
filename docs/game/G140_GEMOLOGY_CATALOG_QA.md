# G140.128 Gemology Catalog QA (`ef-gemology-catalog`)

Status: PASS
Crate: `crates/ef-gemology-catalog`
Test File: `crates/ef-gemology-catalog/tests/g140_gemology_catalog_qa_tests.rs`

## Scope Verified

- **Catalog entries and filters**: `build_reference_catalog()` yields `CATALOG_SCHEMA_VERSION == "1.0"` with all 12 built-in clean-room presets, unique ASCII IDs and 64-hex lowercase SHA-256 digests, valid RI/facet bounds, case-insensitive tag filtering, monotone `min_facets` filtering, deterministic JSON serialization, and `DesignFormat::from_path` extension matching.
- **Mineral aliases and error guards**: All 12 mineral families plus key aliases (`dia`, `sapphire`, `ruby`, `rock-crystal`, `amethyst`, `titanite`, `cz`, `zoisite`) resolve to valid optical profiles (RI, dispersion, specific gravity, critical angle). Unknown/empty names, non-positive/`NaN` `step_deg`, and missing cut IDs fail closed with ASCII errors.
- **Deterministic optical pipeline**: `inspect_cut`, `analyze_cut` (including `grid_res`/`spectral_samples` clamping), `export_cut_obj` (matching `obj_bytes` and `obj_sha256`), and `optimize_cut` (`final_score >= initial_score` and repeatable `optimized_sha256`) produce identical outputs across repeated calls.
- **Cut and relief bounds**: Covers `OpticalCutSpec` facet-count and RI boundary values (`MIN_FACET_COUNT`/`MAX_FACET_COUNT`, `MIN_RI_MILLI`/`MAX_RI_MILLI`) and `IntaglioReliefSpec` host-thickness, remaining-wall, and pixel-dimension limits (`MIN_HOST_THICKNESS_UM`/`MAX_HOST_THICKNESS_UM`, `MIN_REMAINING_WALL_UM`, `MAX_RELIEF_DIM_PX`).
- **Intaglio projection and peak-gem vault invariants**: Synthetic peak mesh projection yields identical `heightfield_sha256` across runs, distinct digest when `invert_depth` is enabled, valid coverage/depth bounds, and fail-closed errors on empty mesh, insufficient indices, or negative `depth_gamma`. Verifies peak reverse-intaglio scoring (`MAX_COMBINED_SCORE_BPS`, `MAX_CARD_UPGRADE_POWER_BONUS`), face-weighting ordering, `LearnedDesignVault` missing-spec/version-regression/optical-score-regression guards, and serde JSON round-trip.
- **MCP line handler**: Verifies 6 ASCII `gemology_*` tool definitions, silent notification handling, `initialize` returning `MCP_PROTOCOL_VERSION`, parse error `-32700`, and unknown method `-32601`.

## Verification Gates

Run offline via `nix develop /home/luluco/code/hsr_by_brando -c` with `CARGO_BUILD_JOBS=2`:

- `cargo fmt -p ef-gemology-catalog -- --check`
- `cargo clippy -j 2 -p ef-gemology-catalog --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown --lib -p ef-gemology-catalog --offline --locked` (`--lib` required because `ef-gemology-cli` binary depends on `clap`)
- `cargo test -j 2 -p ef-gemology-catalog --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Pure-ASCII and clean-room scan on the two owned files.
