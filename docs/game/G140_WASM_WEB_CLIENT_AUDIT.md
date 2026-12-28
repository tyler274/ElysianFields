# G140 WASM Web Client Audit

Audit and hardening pass on `crates/ef-wasm-web-client/src/`:

- **Valid JSON fallback**: Replaced raw string interpolation in `WasmArenaController::snapshot_json` error fallback with `serde_json::json!` plus ASCII scrubbing so error quotes/backslashes/newlines never emit malformed JSON.
- **Fail-closed onboarding lesson handling**: Updated `WasmCommand::CompleteOnboardingLesson` to return `Err(WasmError::Rejected(...))` when `record_lesson_completion` fails instead of silently reporting success.
- **Clean new-match state reset**: Reset `last_auto_passed_count`, `last_auto_pass_reason`, `zone_browser_open`, `zone_browser_search`, and `phase_rail` in `WasmCommand::StartSoloCommander`.
- **Pure-ASCII source and diagnostics**: Removed all 13 non-ASCII source occurrences (`U+2014`, `U+2013`, `U+0394`) across `arena_features.rs`, `card_ui.rs`, `controller.rs`, `game_ops.rs`, and `protocol.rs`. Added `scrub_ascii_text` in `controller.rs` (printable ASCII `0x20..=0x7E`, mapping other characters to `'?'`) and applied it in `record_error`, `push_toast_with_tip`, `CompleteOnboardingLesson`, and `snapshot_json`.
- **Overflow safety**: Replaced unchecked `u32` addition/sums in `deck_ops.rs::build_deckbuilder_snapshot` and `controller.rs::ImportDecklist` with saturating arithmetic.
- **Verified invariants**: Confirmed `BrowserPrivacyLockIndicator` defaults fail-closed under `DecklistVisibility::Closed`, `TableChatPanelView` passes `verify_no_leak` in `StrictHidden` mode, and `wasm_ffi.rs` guards null/zero-length slices in `ef_wasm_dispatch`.
