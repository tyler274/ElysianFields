# G140 Audiobook Cast Export Voice License and Fallback QA

Integration QA suite added at
`crates/ef-audiobook-cast-export/tests/g140_audiobook_cast_export_qa_tests.rs`
exercising `ef-audiobook-cast-export` public APIs under default features and
`wasm32`.

## Verified Invariants

1. **Non-Commercial Licensing, `design_prompt` & Narrator Fallback**:
   - Locks `CANONICAL_NARRATOR_UUID` to
     `00613a3b-6460-4b4c-81df-13b06418310e` and verifies
     `resolve_voice_route_pure` / `resolve_voice_uuid` never approve
     `non_commercial_only` clones or invalid UUIDs under
     `DistributionProfile::Commercial`.
   - Verifies `enforce_cast_licensing` substitutes cloned voices with the
     canonical narrator UUID, strips offline asset paths, retains non-empty
     `omnivoice_design_prompt` values, and fails closed with
     `MissingDesignPrompt` or `InvalidFallbackNarrator` when metadata is missing.
2. **Audio Cue Window & Gain Clamping**:
   - Checks `clamp_cue_gain_bps_pure` (`0..=10_000` bps) and
     `clamp_audio_cue_window_pure` overflow-safe track clamping.
3. **Deterministic Snapshot & Showcase Report**:
   - Confirms `export_studio_snapshot` under `Commercial` passes `validate()`
     with zero leaked cloned voice IDs or offline paths, and
     `run_audiobook_cast_export_showcase()` produces identical SHA-256 digests.
