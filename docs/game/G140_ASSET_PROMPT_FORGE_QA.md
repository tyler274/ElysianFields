# G140.108 -- Asset Prompt Forge Prompt Generation and Spoiler Firewall QA

Integration QA for `ef-asset-prompt-forge` verifying deterministic Wave 1 and Pack V2
prompt generation, clean-room and spoiler-firewall linting, printable ASCII prompt
guards, commercial replacement verification, and style-fusion weight normalization.

## Added Tests

File: `crates/ef-asset-prompt-forge/tests/g140_asset_prompt_forge_qa_tests.rs`

1. `wave1_and_pack_v2_generation_determinism_and_validation`: checks Wave 1 brief
   generation, SHA-256 digest determinism, pure-ASCII markdown export, Pack V2 item
   count/validation, digest determinism, and JSON/markdown exports.
2. `clean_room_and_spoiler_firewall_reject_gated_and_non_ascii_text`: checks
   `lint_text_clean_room` flags gated spoiler tokens (constructed via `concat!`),
   checks `validate_printable_ascii_prompt` rejects empty/non-ASCII/oversized strings,
   and checks `is_commercial_parity_ready_pure` / `compute_coverage_bps_pure`.
3. `starter_lifecycle_registry_commercial_gate_and_style_fusion_bounds`: checks starter
   briefs/registry presence, commercial replacement pack verification and narrator UUID
   fallback, SHA-256 validator, and `StyleFusionEngine` weight normalization and zero-
   weight rejection.
