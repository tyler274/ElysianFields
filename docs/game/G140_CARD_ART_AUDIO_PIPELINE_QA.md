# G140.89 -- Card Art and Audio Pipeline Pairing and Commercial Fallback QA

Integration QA for `ef-card-art-audio-pipeline` verifying card art/portrait/material/
audio/LFS bundle pairing, fail-closed `Commercial` voice fallback routing, offline
mirror path-traversal and SHA-256 verification, and deterministic showcase output.

## Added Tests

File: `crates/ef-card-art-audio-pipeline/tests/g140_card_art_audio_pipeline_qa_tests.rs`

1. `card_bundle_pairing_art_portrait_material_audio_and_lfs_manifest`: verifies
   `CardAssetPipeline::build_card_bundle` pairs material recipes, audio bundles, and
   Git-LFS manifests cleanly under `ProceduralFallback` and rejects missing assets
   under `FailClosed`.
2. `voice_cue_commercial_fallback_fails_closed_without_prompt_or_narrator`: verifies
   `route_voice_cue` fails closed on missing `omni_voice_design_prompt` or missing
   `fallback_voice_id` under `Commercial`, routes cloned cues to
   `CANONICAL_NARRATOR_VOICE_ID`, and allows direct clone playback under `NonCommercial`.
3. `mirror_commercial_gate_sha256_path_safety_and_showcase_determinism`: verifies
   `validate_relative_path` traversal rejection, `validate_sha256_hex`, the complete
   `check_mirror_gate_pure` matrix, commercial art fallback routing, and pure-ASCII
   deterministic `showcase_card_art_audio_pipeline()` output.
