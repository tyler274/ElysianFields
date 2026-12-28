# G140.189: `ef-voice-cast-bridge` QA Verification

## Scope
Integration QA suite in `crates/ef-voice-cast-bridge/tests/g140_voice_cast_bridge_qa_tests.rs` exercising the public API of `ef-voice-cast-bridge` with zero source edits and zero new dependencies.

## Verified Invariants
- **Commercial vs NonCommercial Voice Fallback Gating**:
  - `DEFAULT_FALLBACK_NARRATOR_ID` is locked to `00613a3b-6460-4b4c-81df-13b06418310e`; `is_valid_narrator_uuid_exact` and `check_commercial_fallback_allowed_pure` fail closed on mismatches.
  - `.ogg`-cloned entries force `non_commercial_only = true`; `Commercial` routes to `DEFAULT_FALLBACK_NARRATOR_ID` while `NonCommercial` permits direct cloned playback.
  - `audit_cast_entry_commercial_and_spoiler` rejects invalid fallback UUIDs.
- **Manifest Validation, Design Prompt Bounds, and Spoiler Firewall**:
  - `OfflineVoiceManifest::canonical()` passes `validate_all()` and resolves every speaker cleanly under both distribution profiles, routing non-commercial voices to the canonical narrator fallback in `Commercial` mode.
  - `is_design_prompt_len_valid_pure` enforces `MIN_DESIGN_PROMPT_BYTES..=MAX_DESIGN_PROMPT_BYTES`.
  - Dynamically constructed gated v4.x tokens are scrubbed/blocked before Book 5A and allowed from Book 5A onward.
- **Showcase Determinism, Subtitle Monotonicity, and JSON Round-Trip**:
  - `resolve_voice_cast_cue_showcase()` produces deterministic, pure-ASCII JSON that round-trips cleanly with monotonic subtitle spans (`validate_subtitle_timeline`).
