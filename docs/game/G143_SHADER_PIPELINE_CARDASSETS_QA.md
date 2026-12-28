# G143.50 QA Report: `ef-shader-lab`, `ef-asset-pipeline`, `ef-card-assets`

- Branch: `feat/g143-shader-pipeline-cardassets-qa` (base `6b71cff3`)
- Scope: read-only audit + additive `g143_*_qa.rs` suites (zero `Cargo.*`/runtime/rules edits).
- Blocking production defects found: **0**.
- Non-blocking DRY note: `crates/ef-shader-lab/src/catalog.rs::compute_suite_digest` still contains an inline FNV-1a loop (candidate for a future DRY slice; left untouched to keep G143.50 strictly additive).

## Added QA Suites

1. `crates/ef-shader-lab/tests/g143_shader_lab_hygiene_qa.rs` (2 tests):
   - Verifies all registered WGSL shaders (`validate_all_shaders` vs `run_shader_lab_showcase` digest parity), `HosieryUniformBlock` 48-byte bridge layout alignment, WESL module syntax hygiene and permutations, and DLSS 5 shader validation + 16-byte uniform alignment.
   - Verifies malformed WGSL parse/validation errors, SPIR-V codegen failure, and misordered WESL imports fail closed with pure-ASCII diagnostics.
2. `crates/ef-asset-pipeline/tests/g143_asset_pipeline_bounds_qa.rs` (2 tests):
   - Verifies logical asset key traversal/Windows-drive/backslash/whitespace/NUL rejection, strict 64-char lowercase hex digest checking, item cap clamping, overflow-safe byte accumulation, forward-only stage progression, duplicate key rejection, and valid batch auditing.
   - Verifies `validate_audio_graph` blocks non-commercial cloned voices, NaN loudness, and insufficient true-peak headroom under `Commercial`, while permitting the non-commercial clone under `NonCommercial`.
3. `crates/ef-card-assets/tests/g143_card_assets_fallback_qa.rs` (2 tests):
   - Verifies `sanitize_card_id` fallback and traversal stripping, `resolve_fallback_voice_ref` canonical UUID fallback, and `CardAssetBuildConfig::validate` bounds (`thumb_width`, `thumb_height`, `max_atlas_dim`, `audio_sample_rate_hz`, `sfx_duration_ms`).
   - Verifies deterministic pure-ASCII SVG output, deterministic PNG signature and dimension guards, IEEE CRC-32 / Adler-32 reference vectors, and blank `voice_ref_id` fallback to `CANONICAL_FALLBACK_NARRATOR_UUID`.
