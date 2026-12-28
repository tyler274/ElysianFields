# G144 Asset, Voice, and Model Catalog Deep Audit

Scope: `ef-asset-prompt-forge`, `ef-card-art-audio-pipeline`,
`ef-hoyo-model-catalog`, and `ef-voice-cast-bridge`.

## Findings and Targeted Fixes

1. **`ef-card-art-audio-pipeline/src/mirror.rs` (`validate_relative_path`)**
   - Extended offline path validation to match `ef-voice-cast-bridge`:
     rejects Unicode control characters (`char::is_control`, including C1
     controls such as `U+0085`), URL schemes (`://`, `data:`), alternate
     Unicode slash/backslash separators (`U+2044`, `U+2215`, `U+2216`, `U+29F5`,
     `U+FE68`, `U+FF0F`, `U+FF3C`), double percent-encoded traversal tokens
     (`%252e`, `%252f`, `%255c`, `%2500`, `%3a`), and runs bounded iterative
     percent-decoding (up to 4 passes, failing closed if still mutating).

2. **`ef-hoyo-model-catalog/src/catalog.rs` (`safe_join`, `resolve_pmx_candidates`, `resolve_portrait_candidates`)**
   - Rejected leading `/` in `resolve_pmx_candidates` and
     `resolve_portrait_candidates` instead of silently trimming it into a
     relative path.
   - Replaced silent backslash rewriting in `safe_join` with fail-closed
     rejection of backslashes, alternate Unicode separators, control chars,
     URL schemes (`://`, `data:`), and percent-encoded / nested
     percent-encoded traversal sequences (up to 4 passes).

3. **`ef-voice-cast-bridge/src/manifest.rs` (`validate_single_asset_path`)**
   - Upgraded control-character rejection from ASCII-only
     (`b < 0x20 || b == 0x7f`) to `char::is_control` so raw and percent-decoded
     Unicode C1 control characters (e.g. `U+0085` / `%c2%85`) fail closed.

4. **`ef-voice-cast-bridge/src/commercial_cast_fallback.rs` (`fold_cast_confusable`)**
   - Made `0x00AD`, `0x180E`, and `0x2060..=0x2069` explicit in the
     invisible/format skip table.

5. **Audit-clean modules**
   - `ef-asset-prompt-forge`: `AssetLifecycleRegistry`, `is_valid_sha256_hex`,
     and `verify_commercial_replacement_pack` already enforce SHA-256 format,
     no-lingering-mirror-ref checks, clean-room linting, spoiler gating, and
     canonical fallback UUID parity (`00613a3b-6460-4b4c-81df-13b06418310e`).
   - `ef-hoyo-model-catalog/src/pmx.rs` and `pmx_commercial_and_rig_flags.rs`:
     bounds-checked binary parsing, non-finite version rejection, and fail-closed
     Commercial third-party PMX gating verified.

## Added QA Suites

- `crates/ef-asset-prompt-forge/tests/g144_asset_prompt_forge_audit_qa.rs`
- `crates/ef-card-art-audio-pipeline/tests/g144_card_art_audio_audit_qa.rs`
- `crates/ef-hoyo-model-catalog/tests/g144_hoyo_catalog_audit_qa.rs`
- `crates/ef-voice-cast-bridge/tests/g144_voice_catalog_audit_qa.rs`

## Verification

- `cargo fmt -p ef-asset-prompt-forge -p ef-card-art-audio-pipeline -p ef-hoyo-model-catalog -p ef-voice-cast-bridge -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-asset-prompt-forge -p ef-card-art-audio-pipeline -p ef-hoyo-model-catalog -p ef-voice-cast-bridge --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-asset-prompt-forge -p ef-card-art-audio-pipeline -p ef-hoyo-model-catalog -p ef-voice-cast-bridge --lib --tests`: PASS (144/144: `ef-asset-prompt-forge` 34/34, `ef-card-art-audio-pipeline` 40/40, `ef-hoyo-model-catalog` 32/32, `ef-voice-cast-bridge` 38/38)
- `python3 scripts/check_wall.py`: PASS (3946 file(s) scanned, 0 violations)
- Clean-room and pure-ASCII scan: PASS (9 files, 0 violations)
