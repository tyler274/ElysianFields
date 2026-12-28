# `ef-mtg-rules` Extended Core Engine QA

## Scope

- Crate: `crates/ef-mtg-rules`
- Added test (zero runtime/Cargo edits): `crates/ef-mtg-rules/tests/g141_rules_engine_qa.rs` (`#![forbid(unsafe_code)]`, 4 tests).

## Verified Invariants

- **SBA evaluation**: simultaneous zero-life, lethal poison (`LETHAL_POISON_COUNTERS`), 21-point lethal commander damage (while 20 stays active), zero-toughness, and lethal marked damage are reported deterministically by `GameState::check_state_based_actions`.
- **Commander tracking**: distinct commanders track combat damage independently (`20 + 20` is non-lethal), saturate cleanly at `u32::MAX`, and accumulate tax per command-zone cast.
- **Hybrid mana & unbounded draw guards**: 30-symbol hybrid costs short-circuit when infeasible (`InsufficientHybrid`) and succeed cleanly when exact; `DrawCards(u32::MAX)` against a 3-card library terminates immediately on the empty-library draw loss without hanging.
- **Stale targets & determinism**: `DestroyTarget` safely skips a target removed before resolution, and identical action sequences produce identical outcomes and board states.

## Observations

- No blocking bugs found during QA.

## Verification

- `cargo fmt -p ef-mtg-rules -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-mtg-rules --all-targets -- -D warnings`: PASS (0 warnings, 0.89s)
- `cargo test -j 2 --offline --locked -p ef-mtg-rules --lib --tests`: PASS (`42/42`: lib 0, `autopass_and_token_scale_guards_tests` 2, `commander_kernel` 10, `cr_704_903_gaps` 4, `g140_combat_stack_replacement_qa_tests` 3, `g140_mtg_rules_audit_tests` 3, `g141_rules_engine_qa` 4, `g95_dfc_saga_pw_tests` 3, `simulation_engine` 13)
- `python3 scripts/check_wall.py`: PASS (`3541` file(s) scanned, `0` violations)
- Clean-room scan: `CLEAN_ROOM_DIFF_OK files=2`
