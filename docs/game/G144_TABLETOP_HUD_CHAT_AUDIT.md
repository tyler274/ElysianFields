# G144 Tabletop HUD, Hand Layout, Chat, and Table UX Audit Report

## Scope

Deep audit, targeted sanitization fixes, and regression QA across four crates:

- `crates/ef-tabletop-hud-ux`
- `crates/ef-tabletop-hand-layout`
- `crates/ef-table-chat-whispers`
- `crates/ef-arena-table-ux`

No `Cargo.toml`, `Cargo.lock`, or rules corpus edits were made.

## Findings and Changes

### 1. `ef-table-chat-whispers` (`src/firewall.rs`, `src/whisper_guard.rs`)

- **Fix**: `validate_message_text` and `WhisperIsolationGuard::validate_and_accept` previously checked only `char::is_control()`, allowing invisible formatting and Unicode bidirectional override/isolate characters (`U+00AD`, `U+061C`, `U+180E`, `U+200B..=U+200F`, `U+202A..=U+202E`, `U+2060..=U+2069`, `U+FEFF`) to pass into stored public chat logs and private whisper envelopes.
- Added shared `pub(crate)` helpers `is_invisible_or_bidi_format` and `strip_invisible_and_bidi_chars` in `src/firewall.rs` and reused them in `src/whisper_guard.rs`.
- Preserved ordering so:
  1. `char::is_control()` continues returning `ControlCharacter`.
  2. Spoiler-obfuscated payloads (e.g., ZWSP-split or bidi-reversed forms) continue triggering `SpoilerBlocked` / `spoiler_scrubbed == true`.
  3. Non-spoiler payloads have invisible/bidi characters stripped before storage and digesting.
  4. Purely invisible/bidi payloads fail closed as `EmptyMessage` / `EmptyPayload` (without consuming rate-limit quota in `WhisperIsolationGuard`).
- **Added QA**: `crates/ef-table-chat-whispers/tests/g144_chat_bidi_sanitization_qa.rs` (2 tests).

### 2. `ef-tabletop-hud-ux`

- **Audit**: clean. Pure-integer safe-area subtraction, viewport clamping (`MIN_HUD_VIEWPORT_DIM..=MAX_HUD_VIEWPORT_DIM`), HUD scale basis-point clamping (`5_000..=20_000`), and checked-add panel containment prevent overflow and out-of-bounds rendering.
- **Added QA**: `crates/ef-tabletop-hud-ux/tests/g144_hud_containment_bounds_qa.rs` (2 tests).

### 3. `ef-tabletop-hand-layout`

- **Audit**: clean. Pure-integer basis-point Bezier fan geometry caps at `MAX_POLISH_FAN_CARDS` (`15`), clamps slot positions to `VIEWPORT_MIN_BPS..=VIEWPORT_MAX_BPS`, guards `HandCardSpringLift::step` against non-finite inputs, and keeps `compute_hand_fan_bounds` hitboxes clipped to viewport bounds.
- **Added QA**: `crates/ef-tabletop-hand-layout/tests/g144_hand_fan_bounds_qa.rs` (2 tests).

### 4. `ef-arena-table-ux`

- **Audit**: clean. `build_hand_fan` clamps span and tilt angle across oversized hands, `build_arrow_set` enforces `auto_filter_threshold` while retaining lethal arrows, and `fold_reminder_clauses` leaves unbalanced parentheses safely visible.
- **Added QA**: `crates/ef-arena-table-ux/tests/g144_arena_table_ux_bounds_qa.rs` (2 tests).

## Verification

Offline gates run with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-tabletop-hud-ux -p ef-tabletop-hand-layout -p ef-table-chat-whispers -p ef-arena-table-ux -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-tabletop-hud-ux -p ef-tabletop-hand-layout -p ef-table-chat-whispers -p ef-arena-table-ux --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-tabletop-hud-ux -p ef-tabletop-hand-layout -p ef-table-chat-whispers -p ef-arena-table-ux --lib --tests`: PASS (`182/182`):
  - `ef-arena-table-ux`: `37/37` (lib `0`, `ascii_snapshot_tests` `2`, `bevy_plugin_tests` `0`, `complex_board_clarity_ux_tests` `3`, `g140_arena_table_ux_audit_tests` `2`, `g140_arena_table_ux_qa_tests` `3`, `g142_card_hover_explainer_qa` `4`, `g143_lethal_arrow_hover_qa` `1`, `g144_arena_table_ux_bounds_qa` `2`, `g144_table_ux_commander_qa` `2`, `table_ux_tests` `18`)
  - `ef-table-chat-whispers`: `54/54` (lib `0`, `g124_purple_audit_regression` `6`, `g140_table_chat_whispers_audit_tests` `3`, `g140_table_chat_whispers_qa_tests` `3`, `g141_chat_whispers_qa` `3`, `g142_whisper_isolation_qa` `2`, `g144_chat_bidi_sanitization_qa` `2`, `spoiler_and_deal_audit_tests` `4`, `table_chat_tests` `26`, `whisper_guard_tests` `5`)
  - `ef-tabletop-hand-layout`: `55/55` (lib `0`, `arena_fan_polish_tests` `3`, `arena_hand_qa` `13`, `bevy_plugin_tests` `0`, `g140_tabletop_hand_layout_audit_tests` `3`, `g140_tabletop_hand_layout_qa_tests` `3`, `g144_hand_fan_bounds_qa` `2`, `hand_fan_overlap_and_hit_bounds_tests` `2`, `hand_fan_tests` `29`)
  - `ef-tabletop-hud-ux`: `36/36` (lib `8`, `g140_tabletop_hud_ux_audit_tests` `2`, `g140_tabletop_hud_ux_qa_tests` `3`, `g144_hud_containment_bounds_qa` `2`, `hud_layout_and_containment_bounds_tests` `2`, `tabletop_hud_ux_tests` `19`)
- `python3 scripts/check_wall.py`: PASS (`3912 file(s) scanned, 0 violations`)
