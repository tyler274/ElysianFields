# G140 Deep Audit: `ef-game-shell`

Scope: all 4 source files under `crates/ef-game-shell/src/` (`lib.rs`, `state.rs`, `plugin.rs`, `shell_panel_and_focus_bounds.rs`). Zero edits to `Cargo.toml`, `Cargo.lock`, or existing `#[cfg(kani)]` harnesses.

## Findings & Fixes Applied

1. **Unbounded Error Log & Control-Char Injection (`src/state.rs`)**:
   - `sanitize_ascii_ui_text` previously passed ASCII control characters (`0x00..=0x1F`, `0x7F`, including ANSI escape bytes, CR/LF, and NUL) straight through into UI `Text`, AccessKit labels, and `ShellErrorLog`. Updated `push_sanitized_char` to replace ASCII control chars with `' '`.
   - `ShellErrorLog::push` grew without bound and allocated the full sanitized string regardless of input size. Added `MAX_SHELL_ERROR_LOG_ENTRIES = 256` (oldest-entry eviction ring behavior) and `MAX_SHELL_ERROR_MESSAGE_BYTES = 1_024` via single-pass `sanitize_and_bound_ascii`.

2. **Input Validation & UI Text Sanitization Parity (`src/plugin.rs`)**:
   - Added `MAX_ROGUELIKE_COOP_SEATS_INPUT = 16` guard in `handle_start_roguelike_run` before allocating `coop_seats.to_vec()` so malformed oversized seat vectors fail closed into `ShellErrorLog` without unnecessary heap allocation.
   - Added empty/whitespace-only `encounter_id` rejection in `handle_launch_story_encounter`.
   - Sanitized `summary.title` via `sanitize_ascii_ui_text` in `spawn_shell_root` and `sync_shell_a11y` so Bevy `Text` stays printable-ASCII and matches `AccessibilityNode` even if `ActiveModeSummary.title` is mutated directly.

3. **Unchanged Verified Modules (`src/lib.rs`, `src/shell_panel_and_focus_bounds.rs`)**:
   - Crate root and bounds module both enforce `#![forbid(unsafe_code)]`.
   - `shell_panel_and_focus_bounds.rs` is pure-integer, allocation-free, panic-free, and retains both intact zero-escape `#[cfg(kani)]` harnesses.
   - Clean-room scan verified pure ASCII across all 4 `src/*.rs` files, zero `.unwrap()`/`.expect()`/`panic!`/`unsafe`, zero literal gated tokens, zero absolute paths, and zero AI attribution.

## Regression Tests Added

`crates/ef-game-shell/tests/g140_game_shell_audit_tests.rs` (4 tests):
- `sanitize_ascii_ui_text_strips_control_and_bidi_characters`
- `shell_error_log_bounds_entry_count_and_message_length`
- `empty_encounter_id_and_oversized_coop_seat_list_fail_closed`
- `sync_shell_a11y_sanitizes_directly_mutated_summary_title_for_text_node`
