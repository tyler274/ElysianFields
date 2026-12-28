# G140 Game App Audit

Scope: `crates/ef-game-app` (branch `feat/g140-game-app-audit`, base `796d1ad0`).

## Summary

Deep code, CLI/arg/file-bound validation, safety, and clean-room audit of both source modules under `crates/ef-game-app/src/`:

- `src/lib.rs` (9480 lines after fix)
- `src/main.rs` (1242 lines after fix)

Both `lib.rs` and `main.rs` now declare `#![forbid(unsafe_code)]`, contain zero `.unwrap()`, `.expect()`, `panic!`, or `unsafe`, and are strictly pure ASCII.

## Findings and Fixes

1. **Missing crate-root `#![forbid(unsafe_code)]` (`src/lib.rs`, `src/main.rs`)**:
   Added `#![forbid(unsafe_code)]` to both targets.
2. **Unbounded CLI file reads and script action count (`src/main.rs`)**:
   `load_optional_import_deck`, `run_import_deck_cli`, and `load_script_actions` read user-supplied files via `fs::read_to_string(path)` without checking file size first, and `load_script_actions` accepted arbitrarily long `Vec<ScriptedAction>` payloads. Added `read_capped_utf8_file` enforcing `MAX_DECKLIST_FILE_BYTES` (`4 MiB`) and `MAX_SCRIPT_FILE_BYTES` (`1 MiB`), and enforced `MAX_SCRIPT_ACTIONS` (`256`).
3. **Unvalidated `--name` and `--deck` GUI labels (`src/main.rs`)**:
   Added `validate_cli_label` (`1..=128` non-whitespace bytes, rejecting control characters plus Unicode zero-width / BiDi spoofing characters `\u{200B}..=\u{200F}`, `\u{202A}..=\u{202E}`, `\u{2066}..=\u{2069}`, `\u{FEFF}`) and validated `--name` and `--deck` before launching GUI modes.
4. **Pure-ASCII cleanup preserving runtime type lines (`src/lib.rs`)**:
   Replaced non-ASCII doc-comment glyphs (`U+00D7`, `U+2013`) with ASCII `x` and `-`, and escaped the three runtime MTG em-dashes in `type_line` literals as `\u{2014}` (bit-identical runtime strings).

## Regression Tests Added

Added `crates/ef-game-app/tests/g140_game_app_audit_tests.rs` (`#![forbid(unsafe_code)]`) covering:

- `cli_rejects_bidi_and_empty_player_name_or_deck_id`
- `cli_rejects_oversized_decklist_file`
- `cli_rejects_oversized_script_file_and_excess_actions`

## Verification Gates (Offline, Locked)

All commands executed inside `nix develop` with `CARGO_BUILD_JOBS=2` (default features):

- `cargo fmt -p ef-game-app -- --check`: PASS
- `cargo clippy -j 2 -p ef-game-app --lib --bins --tests --offline --locked -- -D warnings`: PASS (0 warnings, 2m 17s)
- `cargo test -j 2 -p ef-game-app --lib --tests --offline --locked`: PASS (23/23: lib 0, bin 0, `cli_import_and_server` 3, `cli_multiplayer_smoke` 6, `cli_serve_web` 3, `g140_game_app_audit_tests` 3, `g140_game_app_cli_qa_tests` 4, `vertical_slice` 4)
- `python3 scripts/check_wall.py`: PASS (3383 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `Direct External Deps=0`, `Merge Candidates=0`)

## Out-of-Scope Notes

- `Cargo.toml`, `Cargo.lock`, and rules assets were not modified. No new duplicate hash or PRNG helpers were added.
- Optional feature `native-window` was left off for host RAM hygiene.
