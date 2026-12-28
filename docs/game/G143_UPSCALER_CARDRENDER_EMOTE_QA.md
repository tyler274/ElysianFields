# G143.49 QA Report: Upscaler/Framegen Bridge, Card Renderer Core, and Voice Emote Director

## Scope

Verified three pure-Rust crates on branch `feat/g143-upscaler-cardrender-emote-qa` (off `4454427d`):

1. `crates/ef-upscaler-framegen-bridge`
2. `crates/ef-card-renderer-core`
3. `crates/ef-voice-emote-director`

Zero production defects required modification across these three crates. Three targeted G143 integration test suites (`#![forbid(unsafe_code)]`) were added to exercise non-finite/VRAM/UI-bypass framegen gates, disjoint card-frame boxes & oracle font step-down, ASCII sanitization, emote cooldown/mute/window rate limiting, Commercial narrator fallback UUID enforcement, and Book 1-4B spoiler scrubbing.

## Added Test Suites

- `crates/ef-upscaler-framegen-bridge/tests/g143_upscaler_framegen_qa.rs` (3 tests)
  - `g143_framegen_non_finite_and_resolution_rejections`: zero-dimension resolution rejection and `NonFiniteValue` rejections for `NaN`, `+Inf`, `-Inf`, negative render time, and zero latency cap.
  - `g143_framegen_vram_budget_step_down_and_ui_bypass`: automatic `3x -> 2x` step-down under tight VRAM budget, `validate_ui_bypass_strict` blocking post-framegen HUD bypass violation, and fail-closed `VramBudgetExceeded` when base + upscaler exceeds budget.
  - `g143_upscaler_showcase_deterministic_and_ascii`: deterministic showcase struct and pure-ASCII JSON.
- `crates/ef-card-renderer-core/tests/g143_card_renderer_qa.rs` (3 tests)
  - `g143_card_frame_boxes_disjoint_and_overlap_rejected`: canonical 5-box disjoint validation, symmetric `rects_overlap_pure` detection, `SlotOverlap`, and zero-width `SlotOutOfBounds`.
  - `g143_oracle_font_step_down_and_ascii_fallback_sanitization`: font step-down bounds `[65, 110]` tenths pt, step-5 alignment, capacity monotonicity, deterministic layout digest, and `sanitize_card_text_ascii` pure-ASCII output.
  - `g143_card_renderer_showcase_deterministic_and_zero_overlaps`: deterministic combined digest across all 5 LODs with zero primary overlaps and all boxes in bounds.
- `crates/ef-voice-emote-director/tests/g143_voice_emote_director_qa.rs` (2 tests)
  - `g143_emote_cooldown_mute_window_and_commercial_fallback`: cooldown clamping, OOB seat suppression, `DistributionProfile::Commercial` routing cloned voices to canonical fallback UUID `00613a3b-6460-4b4c-81df-13b06418310e`, cooldown & sliding-window rate-limit enforcement + rollover, and seat/global mute overrides.
  - `g143_spoiler_scrub_thunder_delay_and_showcase_determinism`: pure-ASCII gated-token scrubbing, thunder propagation delay bounds, and deterministic pure-ASCII showcase JSON.

## Verified Offline Gate Results

All checks executed offline inside `nix develop` with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-upscaler-framegen-bridge -p ef-card-renderer-core -p ef-voice-emote-director -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-upscaler-framegen-bridge -p ef-card-renderer-core -p ef-voice-emote-director --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-upscaler-framegen-bridge -p ef-card-renderer-core -p ef-voice-emote-director --lib --tests`: **173 passed, 0 failed**
  - `ef-upscaler-framegen-bridge`: **38 passed, 0 failed** (lib 0, `bevy_plugin_tests` 0, `g140_upscaler_framegen_audit_tests` 3, `g140_upscaler_framegen_bridge_audit_tests` 2, `g140_upscaler_framegen_bridge_qa_tests` 4, `g141_upscaler_framegen_qa` 5, `g143_upscaler_framegen_qa` 3, `streamline_dlss5_tests` 3, `upscaler_framegen_tests` 18)
  - `ef-card-renderer-core`: **59 passed, 0 failed** (lib 0, `ascii_fallback_tests` 4, `card_frame_layout_and_text_fit_bounds_tests` 2, `card_renderer_tests` 32, `g140_card_renderer_core_audit_tests` 2, `g140_card_renderer_core_qa_tests` 3, `g141_card_frame_layout_qa` 5, `g142_hover_card_fit_qa` 4, `g142_sec6_card_frame_qa` 2, `g143_card_renderer_qa` 3, `procedural_art_qa` 2)
  - `ef-voice-emote-director`: **76 passed, 0 failed** (lib 0, `bevy_plugin_tests` 0, `dynamic_narrator_tests` 8, `emote_cooldown_and_commercial_voice_bounds_tests` 3, `g140_voice_emote_director_audit_tests` 3, `g140_voice_emote_director_qa_tests` 5, `g141_voice_emote_qa` 4, `g141_voice_loopback_qa` 3, `g143_voice_emote_director_qa` 2, `local_llm_persona_tests` 7, `narrator_events_tests` 6, `voice_emote_director_tests` 30, `weather_and_commercial_cues_tests` 5)
- `python3 scripts/check_wall.py`: `Clean-room wall check OK: 3817 file(s) scanned, 0 violations.`

## Audit Notes

- All three crates preserve `#![forbid(unsafe_code)]`, deterministic outputs, and strict fail-closed bounds.
- `ef-voice-emote-director` unconditionally maps cloned voices under `DistributionProfile::Commercial` to canonical fallback UUID `00613a3b-6460-4b4c-81df-13b06418310e`.
