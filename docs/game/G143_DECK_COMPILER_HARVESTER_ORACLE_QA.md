# G143.25 Deck Compiler, Harvester, and XMage Oracle QA

## Scope
Wave `G143.25` audits malformed decklist resilience, pure-ASCII diagnostics,
harvester quota/dedup and fixture parsing, and XMage differential snapshot
determinism across `ef-commander-deck-compiler`,
`ef-commander-deck-harvester`, and `ef-xmage-log-oracle` with zero
`Cargo.toml` / `Cargo.lock` edits.

## Added Tests
- `crates/ef-commander-deck-compiler/tests/g143_deck_compiler_qa.rs`
  - Verifies empty, whitespace, malformed Moxfield/Archidekt JSON, malformed
    MTGO/Cockatrice XML, and extreme/negative quantity MTGA inputs fail cleanly
    with pure-ASCII error diagnostics.
  - Verifies deterministic accent folding, lookup normalization, and symmetric
    edit distance.
- `crates/ef-commander-deck-harvester/tests/g143_deck_harvester_qa.rs`
  - Verifies built-in Moxfield v2/v3 Partner, Archidekt, EDHREC average deck,
    and Commander Spellbook fixture parsing and deterministic combo linking.
  - Verifies color-identity normalization, WUBRG union, subset predicates, and
    invalid color-token rejection.
- `crates/ef-xmage-log-oracle/tests/g143_xmage_oracle_qa.rs`
  - Verifies `compare_snapshots` detects life mismatches, rejects turn
    regression and turn-cap overflow via `validate_turn_sequence`.
  - Verifies deterministic pure-ASCII JSON output from both
    `run_xmage_log_oracle_showcase_result` and
    `run_commander_oracle_parity_result`.

## Notes
- No blocking defects uncovered in audited paths.

## Verification
- Offline verification results (`CARGO_BUILD_JOBS=2 -j 2 --offline --locked`):
  - `cargo fmt -p ef-commander-deck-compiler -p ef-commander-deck-harvester -p ef-xmage-log-oracle -- --check`: PASS
  - `cargo clippy -j 2 --offline --locked -p ef-commander-deck-compiler -p ef-commander-deck-harvester -p ef-xmage-log-oracle --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo test -j 2 --offline --locked -p ef-commander-deck-compiler -p ef-commander-deck-harvester -p ef-xmage-log-oracle --lib --tests`: PASS (136/136)
    - `ef-commander-deck-compiler`: 56/56 (lib 0, `deck_compiler_tests` 32, `g140_commander_deck_compiler_audit_tests` 3, `g140_decklist_format_matrix_tests` 6, `g141_deck_compiler_qa` 2, `g143_deck_compiler_qa` 2, `partner_ci_and_basic_land_bounds_tests` 1, `qa_decklist_import_playtest` 10)
    - `ef-commander-deck-harvester`: 33/33 (lib 0, `deck_harvester_tests` 18, `g140_commander_deck_harvester_audit_tests` 4, `g140_commander_deck_harvester_qa_tests` 4, `g141_deck_harvester_qa` 2, `g143_deck_harvester_qa` 2, `harvester_quota_and_dedup_bounds_tests` 3)
    - `ef-xmage-log-oracle`: 47/47 (lib 0, `commander_corner_case_parity_tests` 10, `commander_parity_tests` 4, `g140_xmage_log_oracle_audit_tests` 4, `g140_xmage_log_oracle_qa_tests` 3, `g143_xmage_oracle_qa` 2, `log_turn_order_and_action_bounds_tests` 2, `xmage_log_oracle_tests` 22)
  - `python3 scripts/check_wall.py`: PASS (3756 files scanned, 0 violations)
  - Clean-room scan: PASS (0 violations across all 4 added files)
