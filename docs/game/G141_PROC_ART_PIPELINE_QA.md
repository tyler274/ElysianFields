# G141 Procedural Card Art & Pipeline QA (`DAB-2963`)

Pure-offline QA verification for `crates/ef-procedural-card-art` and
`crates/ef-card-art-audio-pipeline` (test + doc only; zero runtime or
`Cargo.*` edits).

## Test Coverage Added

- `crates/ef-procedural-card-art/tests/g141_proc_art_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
  - `svg_xml_escaping_blocks_tag_breakout_and_oversized_title_behavior_documented`: verifies `escape_xml` prevents `<title>`/`<script>` tag breakout inside `generate_card_art_svg`, preserving `viewBox="0 0 320 200"`, and records that caller-supplied titles larger than `MAX_SVG_BYTES` are not truncated by `generate_card_art_svg`.
  - `kinetic_svg_validator_rejects_disallowed_tags_uris_and_oversize`: verifies `validate_kinetic_svg` rejects `<foreignObject>`, `javascript:` handlers, `http://` image references, oversized SVGs (`SizeOutOfBounds`), and non-ASCII bytes.
  - `rgba8_buffer_bounds_clamping_and_deterministic_showcase_digest`: verifies `Rgba8Buffer::get_pixel`/`set_pixel`/`mean_rgb_region` handle out-of-bounds, inverted, and `u32::MAX` ranges safely; verifies `cache_digest` sensitivity to `is_commander`, `render_card_face_rgba8` FNV-1a parity, and deterministic `showcase_procedural_card_art()`.
- `crates/ef-card-art-audio-pipeline/tests/g141_art_audio_pipeline_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
  - `mirror_manifest_rejects_duplicates_bad_sha_and_verifies_payload_bytes`: verifies trailing-slash root normalization, duplicate registration rejection, uppercase SHA-256 rejection in `validate_sha256_hex`, short-digest `"00"` prefix fallback in `content_addressed_path`, backslash/newline path rejection, exact payload byte verification, and tamper/wrong-expected `Sha256Mismatch`.
  - `verify_and_gate_audio_routes_to_canonical_narrator_and_rejects_hash_mismatch`: verifies audio `NonCommercialOnly` assets reroute to `CANONICAL_NARRATOR_VOICE_ID` (`00613a3b-6460-4b4c-81df-13b06418310e`) under `Commercial` and run directly under `NonCommercial` with distinct digests, while hash mismatches fail closed under both profiles.
  - `boss_phase_crossfade_rejects_invalid_phase_progression`: rejects `(0, 1)`, `(1, 1)`, and `(2, 1)` transitions while confirming valid transitions set `beat_sync_quantize = true` and `ducking_db = -6.0`.

## Real Non-Blocking Observations

1. **Unbounded Title Length in `generate_card_art_svg`**: `crates/ef-procedural-card-art/src/render.rs::generate_card_art_svg` escapes `<title>` via `escape_xml` without capping length, so an oversized card name produces SVG output larger than `MAX_SVG_BYTES` (`4096`).
2. **SHA-256 Case-Sensitivity Difference**: `crates/ef-card-art-audio-pipeline/src/mirror.rs::validate_sha256_hex` strictly rejects uppercase hex, whereas `mirror_commercial_gate.rs::verify_and_gate_mirror_asset` normalizes `expected_sha256_hex` with `to_ascii_lowercase()` before comparing.

## Verified Offline Gates

- `cargo fmt -p ef-procedural-card-art -p ef-card-art-audio-pipeline -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-procedural-card-art -p ef-card-art-audio-pipeline --all-targets -- -D warnings`: PASS (0 warnings, 1.81s)
- `cargo test -j 2 --offline --locked -p ef-procedural-card-art -p ef-card-art-audio-pipeline --lib --tests`: PASS (`91/91`)
  - `ef-procedural-card-art`: `55/55` (`lib` 37, `bevy_plugin_tests` 0, `g140_procedural_card_art_audit_tests` 4, `g140_procedural_card_art_qa_tests` 3, `g141_proc_art_qa` 3, `kinetic_and_weather_tests` 6, `kinetic_menu_art_tests` 2)
  - `ef-card-art-audio-pipeline`: `36/36` (`lib` 0, `bevy_plugin_tests` 0, `g140_card_art_audio_pipeline_audit_tests` 4, `g140_card_art_audio_pipeline_qa_tests` 3, `g141_art_audio_pipeline_qa` 3, `mirror_commercial_gate_tests` 2, `pipeline_tests` 24)
