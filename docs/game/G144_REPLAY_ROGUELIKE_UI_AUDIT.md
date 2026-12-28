# G144 Replay Match Theater & Roguelike UI Audit

Deep audit across:
- `crates/ef-replay-match-theater`
- `crates/ef-roguelike-bevy-screens`
- `crates/ef-roguelike-run-engine`
- `crates/ef-roguelike-ui`

## Production Fix

- `crates/ef-replay-match-theater/src/commander_bookmarks_and_fow.rs` (`fold_bookmark_confusable`): extended invisible/format character stripping to include Mongolian vowel separator (`U+180E`) and invisible math/format operators (`U+2061..=U+2065`, covering `0x2060..=0x2069`) so obfuscated v4.x gated aliases cannot slip past the pre-Book-5A replay bookmark spoiler firewall.

## Audit-Clean Crates

- `ef-roguelike-bevy-screens`: pure integer, `#![forbid(unsafe_code)]`, bounded map depth (`0..=MAX_MAP_DEPTH`), clamped history stack (`1..=64`), fail-closed transition matrix (no self-jumps or illegal jumps).
- `ef-roguelike-run-engine`: pure integer, `#![forbid(unsafe_code)]`, extraction raid phase transitions fail closed, distinct satchel slots capped (`24`), zero-quantity rejected, elimination preserves banked stash, starter decks, and learned designs.
- `ef-roguelike-ui`: pure integer, `#![forbid(unsafe_code)]`, relic slot clamping (`1..=32`), empty/OOB choice-index rejection, currency clamping and checked spend preventing underflow.

## Regression QA Suites Added

- `crates/ef-replay-match-theater/tests/g144_replay_match_theater_audit_qa.rs` (2 tests)
- `crates/ef-roguelike-bevy-screens/tests/g144_roguelike_screens_audit_qa.rs` (2 tests)
- `crates/ef-roguelike-run-engine/tests/g144_roguelike_run_audit_qa.rs` (2 tests)
- `crates/ef-roguelike-ui/tests/g144_roguelike_ui_audit_qa.rs` (2 tests)
