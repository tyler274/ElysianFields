# G141.16 GemCAD & Intaglio QA Report

Ticket: `DAB-2914` (`[G141.16]`)
Branch: `feat/g141-gemcad-intaglio-qa` (off `2b9fa37e`)

## Crate Naming Note

The requested crate path `crates/ef-gemology-lapidary` does not exist in this workspace. GemCAD `.asc`, binary `.gem`, `.gcs` XML, Intaglio / reverse-intaglio relief raytracing, and faceting tier scoring live in two sibling crates:

- `crates/bevy-gemcut-core` (`format.rs`, `gemcad_optics_and_intaglio_relief_bounds.rs`, `intaglio.rs`)
- `crates/ef-gemology-catalog` (`intaglio_and_upgrade_scoring.rs`, `intaglio_proj.rs`, `permanence_and_bounds.rs`)

Zero edits were made to `Cargo.toml`, `Cargo.lock`, rules assets, or runtime source files.

## QA Suites Added

1. `crates/bevy-gemcut-core/tests/g141_gemcad_intaglio_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
   - `asc_parser_valid_roundtrip_and_malformed_fail_closed`: `.asc` serialize/parse roundtrip, empty/bad headers, gear/fold/RI/angle/index bounds, `NaN`/`inf` rejection, orphan `n` and unknown directives, binary `.gem` roundtrip and `MAX_BINARY_TIERS` overflow rejection, `.gcs` XML roundtrip and `MAX_XML_DEPTH` nesting guard.
   - `gemcad_optics_bounds_symmetry_and_ascendancy_monotonicity`: gears `{64, 96, 120}` and divisor checks, sorted symmetry expansion, monotone Snell critical angle across `1.000..=3.500` RI, mode bonus ordering (`FrontTableIntaglio < ReversePavilionIntaglio < EssexDomeReverseIntaglio <= 10_000 bps`), structural wall and max relief depth rejection.
   - `intaglio_heightfield_and_raytracer_sanitize_non_finite_inputs`: zero/oversized/length-mismatch `ReliefHeightfield` errors, `NaN`/`+/-Inf`/out-of-range depth sanitization, and all 12 `(IntaglioMode, CarvingFinish)` combinations under non-finite ray parameters emitting finite clamped UV/normals/non-negative RGB.
2. `crates/ef-gemology-catalog/tests/g141_gemcad_intaglio_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
   - `reverse_intaglio_scoring_monotonicity_and_bounds`: out-of-range light-return and relief-depth rejections, monotone combined score, reverse vs front-table weighting (`35%` vs `25%`), bounded `card_power_bonus <= 12`, clamping above `10_000` bps.
   - `learned_design_permanence_and_relief_wall_guards`: all 4 `ExtractionOutcomeKind` settlements preserve `learned_design_mask` and never reduce `banked_shards`, bit-drop and ID-deletion blocks, optical cut RI check, negative relief depth, and structural wall checks.
   - `orthographic_projection_handles_valid_and_invalid_meshes`: empty mesh, too few indices, `NaN` gamma, `MAX_RELIEF_DIM + 1` rejection, deterministic SHA-256 pyramid projection, and 81-ray preview summary finiteness/range checks.

## Cross-Crate Constant Observations (Non-Blocking Gaps)

- `bevy_gemcut_core::intaglio::MAX_RELIEF_DIM` is `256` (enforced by `ReliefHeightfield` and `ef_gemology_catalog::intaglio_proj`), whereas `ef_gemology_catalog::permanence_and_bounds::MAX_RELIEF_DIM_PX` is `1_024`.
- `bevy_gemcut_core::format::parse_asc` accepts `gear` in `1..=1024`, `fold` in `1..=128` without divisibility checks, and RI in `1.0..=5.0`, whereas `validate_asc_index_and_symmetry` / `evaluate_gemcad_intaglio_optics` restrict gears to `{64, 96, 120}` with `gear % fold == 0` and RI to `1.000..=3.500`.
- `ef_gemology_catalog::intaglio_and_upgrade_scoring::card_power_bonus` spans `0..=12` (`score / 1250 + tier`), whereas `permanence_and_bounds::card_power_bonus_from_optical_score` spans `0..=8` (`score / 2500 + tier`).

## Verification

All offline gates passed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p bevy-gemcut-core -p ef-gemology-catalog -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p bevy-gemcut-core -p ef-gemology-catalog --all-targets -- -D warnings`: PASS (0 warnings, 3.59s)
- `cargo test -j 2 --offline --locked -p bevy-gemcut-core -p ef-gemology-catalog --lib --tests`: PASS (`61/61`: `bevy-gemcut-core` `35/35` [0, 8, 3, 3, 3, 2, 11, 5]; `ef-gemology-catalog` `26/26` [0, 0, 5, 6, 3, 6, 2, 4])
- `python3 scripts/check_wall.py`: PASS (`3516 file(s) scanned, 0 violations`)
