# G140 Card Art Audio Pipeline Audit

Audit and hardening of `crates/ef-card-art-audio-pipeline/src/` with focused
regression tests in
`crates/ef-card-art-audio-pipeline/tests/g140_card_art_audio_pipeline_audit_tests.rs`.

## Findings & Fixes

1. **Panic-free `content_addressed_path` prefix (`src/mirror.rs`)**:
   - `&self.sha256[..2]` panicked on malformed/deserialized entries shorter
     than 2 bytes or with a non-char boundary at byte 2. Now falls back to
     `"00"`.
2. **Control-byte rejection in `validate_relative_path` (`src/mirror.rs`)**:
   - Rejected all ASCII control bytes (`b < 0x20 || b == 0x7f`) so CR/LF/tabs
     cannot enter manifest paths or `.gitattributes` rules.
3. **Saturating byte totals (`src/mirror.rs`, `src/lfs.rs`)**:
   - Replaced unchecked `u64` `.sum()` calls in
     `LocalMirrorManifest::total_bytes` and `generate_git_lfs_manifest` with
     `.fold(0_u64, u64::saturating_add)`.
4. **Non-finite `emissive_pulse_hz` guard (`src/material.rs`)**:
   - Guarded `build_card_material_recipe` against `NaN`/`Inf` before `.max(0.0)`.
5. **Non-finite volume & pure-ASCII diagnostics (`src/bevy_plugin.rs`)**:
   - Guarded `master_linear_volume` against `NaN`/`Inf` in `playback_settings`
     and `sync_global_volume`, and scrubbed `last_error` with `scrub_ascii_diag`.
6. **Verified clean**:
   - Preserved canonical narrator UUID
     `00613a3b-6460-4b4c-81df-13b06418310e`.
   - All 8 `src/*.rs` files are 100% pure ASCII with `#![forbid(unsafe_code)]`,
     zero literal gated tokens, and intact zero-escape formal proofs in
     `mirror_commercial_gate.rs`.
