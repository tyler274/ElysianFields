# G141 Procedural Art and Mirror SHA-256 Hardening

Hardening changes resolving the two non-blocking observations from G141.65
(`ef-procedural-card-art` SVG title overflow and `ef-card-art-audio-pipeline`
SHA-256 hex case consistency). Zero `Cargo.toml` / `Cargo.lock` edits.

## Changes

1. `crates/ef-procedural-card-art/src/render.rs`:
   - Added `MAX_SVG_TITLE_CHARS` (`96`) and `MAX_SVG_TITLE_ESCAPED_BYTES`
     (`192`).
   - Added private `escape_xml_truncated` helper used by `generate_card_art_svg`
     so `<title>` values truncate strictly on UTF-8 character boundaries and
     never split XML entities (`&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;`) or
     push SVG output beyond `MAX_SVG_BYTES` (`4096`).
2. `crates/ef-card-art-audio-pipeline/src/mirror_commercial_gate.rs`:
   - Aligned `verify_and_gate_mirror_asset` with `validate_sha256_hex` so both
     enforce canonical 64-character lowercase hexadecimal SHA-256 digests and
     fail closed (`MirrorGateOutcome::RejectedHashMismatch`) on uppercase hex.
   - Reused `crate::mirror::validate_sha256_hex` directly instead of
     duplicating the length/lowercase check or allocating via
     `to_ascii_lowercase()`.
3. Regression tests updated/added:
   - `crates/ef-procedural-card-art/tests/g141_proc_art_harden_qa.rs` (3 tests:
     ASCII title cap, 4-byte UTF-8 and `&quot;` entity-boundary truncation, and
     overflow markup escaping).
   - Updated `crates/ef-procedural-card-art/tests/g141_proc_art_qa.rs` to assert
     `long_svg.len() <= MAX_SVG_BYTES`.
   - Updated `crates/ef-card-art-audio-pipeline/tests/g141_art_audio_pipeline_qa.rs`
     to assert uppercase expected SHA-256 fails closed with
     `RejectedHashMismatch`.

## Note on Cross-Crate Location

`validate_sha256_hex` and `verify_and_gate_mirror_asset` both reside in
`crates/ef-card-art-audio-pipeline` (not `ef-procedural-card-art`), so both
crates were updated and verified together offline.

## Verification Gates

- `cargo fmt -p ef-procedural-card-art -p ef-card-art-audio-pipeline -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-procedural-card-art -p ef-card-art-audio-pipeline --all-targets -- -D warnings`: PASS (0 warnings, 2.53s)
- `cargo test -j 2 --offline --locked -p ef-procedural-card-art -p ef-card-art-audio-pipeline --lib --tests`: PASS (`94/94`)
  - `ef-procedural-card-art`: `58/58` (lib `37`, `bevy_plugin_tests` `0`,
    `g140_procedural_card_art_audit_tests` `4`,
    `g140_procedural_card_art_qa_tests` `3`, `g141_proc_art_harden_qa` `3`,
    `g141_proc_art_qa` `3`, `kinetic_and_weather_tests` `6`,
    `kinetic_menu_art_tests` `2`)
  - `ef-card-art-audio-pipeline`: `36/36` (lib `0`, `bevy_plugin_tests` `0`,
    `g140_card_art_audio_pipeline_audit_tests` `4`,
    `g140_card_art_audio_pipeline_qa_tests` `3`,
    `g141_art_audio_pipeline_qa` `3`, `mirror_commercial_gate_tests` `2`,
    `pipeline_tests` `24`)
- `python3 scripts/check_wall.py`: PASS (`3616 file(s) scanned, 0 violations`)
