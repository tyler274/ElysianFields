# G140 Audit: `ef-asset-prompt-forge`

Scope: `crates/ef-asset-prompt-forge/src/` (clean-room prompt generation, spoiler firewall, path traversal, non-finite float guards, overflow checks, pure-ASCII hygiene).

## Findings and Fixes

- `crates/ef-asset-prompt-forge/src/generator.rs`:
  1. `generate_prompt_pack`: rejected `asset_id` values containing `'/'`, `'\\'`, `'\0'`, or `".."` to prevent path traversal during emission.
  2. `lint_text_clean_room`: added `ef_core::spoiler_norm::contains_gated_spoiler` check (at Book 1-4B gate) so obfuscated Unicode/homoglyph/zero-width/leetspeak spoilers fail clean-room lint.
  3. `validate_domain_spec`: validated `height_cm` and `BoneChainSpec` hints (`compliance_hint`, `damping_hint`, `collider_clearance_mm`) in `CharacterModel3D`, `target_lufs` finiteness in `MusicStemTrack`, and rejected `non_commercial_clone_allowed == true` in `VoiceDesignProfile`.
- `crates/ef-asset-prompt-forge/src/main.rs`:
  - `cmd_emit`: rejected `pack.asset_id` containing path separators, NUL bytes, or `".."` before writing files under `out_dir`.
- `crates/ef-asset-prompt-forge/src/commercial_replacement_pack.rs`:
  - `verify_commercial_replacement_pack`: clamped `pack.max_prompt_chars` to `MAX_REPLACEMENT_PROMPT_CHARS` so tampered manifests cannot bypass the hard ceiling.
- `crates/ef-asset-prompt-forge/src/commercial_replacement_parity_audit.rs`:
  - Switched `.sum()` to `.fold(0_u32, u32::saturating_add)` for `total_assets`, `total_placeholders`, and `covered_placeholders`.
- Verification notes:
  - All 10 `src/*.rs` files are pure ASCII with `#![forbid(unsafe_code)]`, intact zero-escape `#[cfg(kani)]` harnesses in `commercial_replacement_pack.rs` and `commercial_replacement_parity_audit.rs`, and zero new duplicate hash helpers.
- Regression tests added in `crates/ef-asset-prompt-forge/tests/g140_asset_prompt_forge_audit_tests.rs` (3 tests).
