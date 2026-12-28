# G140 Game App CLI QA

Clean-room QA verification summary for `crates/ef-game-app`.

## Scope

New integration suite:
- `crates/ef-game-app/tests/g140_game_app_cli_qa_tests.rs`

Zero changes were made to crate source files, `Cargo.toml`, or `Cargo.lock`. All checks run headlessly against the compiled `ef-game-app` binary without requiring a live display.

## Verified Invariants

1. **Extended Flag Exposure and Argument Rejection** (`qa_help_exposes_extended_cli_flags_and_rejects_unknown_or_orphan_flags`)
   - `--help` exits `0` and documents `--serve-replicon`, `--serve-web`, `--web-root`, `--connect-server`, `--desktop-visual-qa-dir`, `--solari`, and `--meshlet`.
   - Unknown flags fail closed with exit code `2` and `unrecognized arguments`.
   - Companion flags (`--script`, `--deck-format`, `--web-root`, `--desktop-visual-qa-dir`) without their parent mode fail with exit code `2`.

2. **Socket and Conflict Validation** (`qa_socket_and_conflict_validation_for_replicon_web_and_connect_server`)
   - Invalid socket addresses for `--serve-replicon`, `--serve-web`, `--connect-server`, and `--serve-web --dedicated-server` fail closed with exit code `2`.
   - Mutually exclusive mode pairs (`--serve-replicon`/`--serve-web`, `--serve-replicon`/`--arena-e2e`, `--connect-server`/`--connect`, `--serve-web`/`--import-deck`, `--play-mode`/`--render-offscreen`, `--play-mode`/`--headless-vertical-slice`) fail closed with exit code `2`.
   - Without `native-window`, `--connect-server` fails with an actionable `--features native-window` diagnostic.

3. **Deterministic `--play-mode` Paths and Script Validation** (`qa_play_mode_all_six_modes_are_deterministic_and_reject_bad_script`)
   - All six modes (`tutorial`, `story`, `commander`, `roguelike`, `pvpve`, `stage3d`) exit `0` and emit valid JSON objects.
   - Repeated `tutorial` and `commander` runs emit byte-identical stdout.
   - Invalid `--play-mode` values exit `2`; missing and malformed `--script` JSON files fail closed.

4. **`--import-deck` Determinism and Fail-Closed Errors** (`qa_deck_import_determinism_and_error_paths_fail_closed`)
   - Empty decklist input fails closed.
   - Unknown card names emit structured JSON with `is_legal == false`, non-empty `unknown_cards`, non-zero `digest`, and exit non-zero.
   - Repeated valid MTGA imports emit byte-identical JSON summaries with `is_legal == true`, `total_cards == 100`, and non-zero `digest`.
