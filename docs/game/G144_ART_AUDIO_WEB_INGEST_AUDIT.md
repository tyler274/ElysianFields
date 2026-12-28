# G144 Art Manifest, Audiobook Export, Bevy Web App, and Corpus Ingest Audit

Wave: `G144.59` (`DAB-3150`)
Base commit: `ab05562a`
Branch: `feat/g144-art-audio-web-ingest-audit`

## Scope

Deep audit and targeted hardening across four crates:

- `crates/ef-art-pipeline-manifest`
- `crates/ef-audiobook-cast-export`
- `crates/ef-bevy-web-app`
- `crates/ef-corpus-ingestor-bridge`

No edits were made to `Cargo.toml`, `Cargo.lock`, `formal/dry-ratchet.json`, or
`assets/rules/MagicCompRules-20261106.txt`.

## Production Fixes

1. **`crates/ef-art-pipeline-manifest/src/manifest.rs`** (`is_forbidden_absolute_path`)
   - Extended path rejection to block alternate Unicode slash/backslash
     separators (`U+2044`, `U+2215`, `U+2216`, `U+29F5`, `U+FE68`, `U+FF0F`,
     `U+FF3C`), URI schemes (`://`, `data:`, `file:`), and single/double
     percent-encoded traversal or NUL sequences (`%2e`, `%2f`, `%5c`, `%00`,
     `%252e`, `%252f`, `%255c`, `%2500`).
   - Preserves mandatory `VoiceStem` commercial narrator fallback UUID check
     (`00613a3b-6460-4b4c-81df-13b06418310e`).

2. **`crates/ef-audiobook-cast-export/src/snapshot.rs`** (`is_safe_offline_asset_path`)
   - Extended rejection to block leading absolute Unix/Windows paths (`/`, `\`,
     drive-letter prefixes), Unicode control and invisible/bidi characters
     (`U+00AD`, `U+061C`, `U+180E`, `U+200B..=U+200F`, `U+202A..=U+202E`,
     `U+2060..=U+2069`, `U+FEFF`), alternate Unicode slash/backslash separators,
     `data:`/`file:`/`http:`/`https:` URI prefixes, and single/double
     percent-encoded traversal/NUL sequences.
   - Preserves locked canonical narrator fallback UUID
     (`00613a3b-6460-4b4c-81df-13b06418310e`) fail-closed enforcement under
     `DistributionProfile::Commercial`.

3. **`crates/ef-bevy-web-app/src/config.rs`** (`assert_ascii_hud_label`, `sanitize_ascii_hud_label`)
   - Hardened `assert_ascii_hud_label` to reject ASCII control characters in
     addition to non-ASCII characters (matching its printable-ASCII contract).
   - Updated `sanitize_ascii_hud_label` to strip control and invisible/bidi
     format characters while retaining existing `U+2013`/`U+2014` to `-` and
     printable non-ASCII to `?` behavior.

4. **`crates/ef-corpus-ingestor-bridge/src/bundle.rs`** (`validate_offline_locator`)
   - Added `is_forbidden_locator_char` covering Unicode `char::is_control()`,
     invisible/bidi characters, and alternate Unicode slash/backslash
     separators.
   - Rejected single/double percent-encoded traversal/NUL sequences while
     continuing to permit valid local absolute paths (e.g.
     `/var/cache/ef/xmage.json`) and harmless filenames containing `..` inside
     a single segment (`a..b.json`).
   - Replaced all forbidden characters with `?` in `NetworkUriRejected::uri`
     diagnostics.

## Added QA Suites

All four suites declare `#![forbid(unsafe_code)]` and use pure ASCII:

- `crates/ef-art-pipeline-manifest/tests/g144_art_manifest_audit_qa.rs` (2 tests)
- `crates/ef-audiobook-cast-export/tests/g144_audiobook_export_audit_qa.rs` (2 tests)
- `crates/ef-bevy-web-app/tests/g144_bevy_web_audit_qa.rs` (2 tests)
- `crates/ef-corpus-ingestor-bridge/tests/g144_corpus_ingestor_audit_qa.rs` (2 tests)

## Offline Verification

Run inside `nix develop <flake-dir> -c env CARGO_BUILD_JOBS=2 ...`:

- `cargo fmt -p ef-art-pipeline-manifest -p ef-audiobook-cast-export -p ef-bevy-web-app -p ef-corpus-ingestor-bridge -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-art-pipeline-manifest -p ef-audiobook-cast-export -p ef-bevy-web-app -p ef-corpus-ingestor-bridge --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-art-pipeline-manifest -p ef-audiobook-cast-export -p ef-bevy-web-app -p ef-corpus-ingestor-bridge --lib --tests`: PASS (`110/110`)
  - `ef-art-pipeline-manifest`: `23/23` (bin `ef_asset_manifest_cli`=2, `art_manifest_tests`=7, `g140_art_pipeline_manifest_audit_tests`=4, `g140_art_pipeline_manifest_qa_tests`=3, `g143_art_manifest_qa`=2, `g144_art_manifest_audit_qa`=2, `manifest_schema_and_slot_bounds_tests`=3)
  - `ef-audiobook-cast-export`: `38/38` (`audiobook_cast_export_tests`=21, `g140_audiobook_cast_export_audit_tests`=3, `g140_audiobook_cast_export_qa_tests`=3, `g141_audiobook_export_qa`=3, `g142_commercial_voice_fallback_qa`=4, `g144_audiobook_export_audit_qa`=2, `voice_profile_commercial_gate_and_cue_bounds_tests`=2)
  - `ef-bevy-web-app`: `17/17` (`g140_bevy_web_app_audit_tests`=3, `g140_bevy_web_app_qa_tests`=3, `g144_bevy_web_audit_qa`=2, `smoke`=7, `web_viewport_and_storage_bounds_tests`=2)
  - `ef-corpus-ingestor-bridge`: `32/32` (`corpus_ingestor_bridge_tests`=18, `g140_corpus_ingestor_bridge_audit_tests`=3, `g140_corpus_ingestor_bridge_qa_tests`=4, `g143_corpus_ingestor_qa`=2, `g144_corpus_ingestor_audit_qa`=2, `ingest_batch_and_checksum_bounds_tests`=3)
- `python3 scripts/check_wall.py`: PASS (`4004 file(s) scanned, 0 violations`)
