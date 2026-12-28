# G144 Politics, Scenario DSL, Tutorial, and Mulligan Coach Audit

Deep audit, targeted hardening fixes, and regression QA coverage across four crates:

- `crates/ef-mtg-politics`
- `crates/ef-mtg-scenario-dsl`
- `crates/ef-mtg-tutorial`
- `crates/ef-mulligan-keep-coach`

## Scope and Security Findings

### Fixed Production Gap

1. **`crates/ef-mtg-tutorial/src/guidance.rs` (`is_forbidden_prompt_char`)**
   - Extended invisible/bidi character stripping on gentle recovery prompts to include soft hyphen (`U+00AD`), Arabic letter mark (`U+061C`), Mongolian vowel separator (`U+180E`), and invisible format operators (`U+2060..=U+2065`).

### Verified Clean Areas

- `crates/ef-mtg-politics`:
  - Starter cards and learned GemCAD/Intaglio designs are never wagerable.
  - Escrow quorum enforces `>= 2` valid seats (`0..4`) with unanimous participant consent, caps NPC/environmental fees at `MAX_ENFORCEMENT_FEE_BPS` (`1_000`), charges zero fee for `PlayerNegotiated`, and conserves `fee_units + payout_units == deposited_total` even at `u64::MAX`.
- `crates/ef-mtg-scenario-dsl`:
  - Step count cap clamping (`1..=4_096`), strict monotonic step-index validation, and exact checked assertion conservation (`passed + failed == executed`) with overflow rejection.
- `crates/ef-mtg-tutorial`:
  - Director snapshot byte limit (`MAX_DIRECTOR_SNAPSHOT_BYTES = 1 MiB`) and lossless round-tripping.
- `crates/ef-mulligan-keep-coach`:
  - Hypergeometric probability and `prob_to_bps` sanitize non-finite/out-of-range inputs (`0..=10_000` bps), keep-score caps extreme zero-land and all-land hands, and digests are deterministic.

## Added QA Suites

All added suites use `#![forbid(unsafe_code)]` and pure ASCII:

- `crates/ef-mtg-politics/tests/g144_mtg_politics_audit_qa.rs` (2 tests)
- `crates/ef-mtg-scenario-dsl/tests/g144_scenario_dsl_audit_qa.rs` (2 tests)
- `crates/ef-mtg-tutorial/tests/g144_mtg_tutorial_audit_qa.rs` (2 tests)
- `crates/ef-mulligan-keep-coach/tests/g144_mulligan_coach_audit_qa.rs` (2 tests)

## Offline Verification Results

- `cargo fmt -p ef-mtg-politics -p ef-mtg-scenario-dsl -p ef-mtg-tutorial -p ef-mulligan-keep-coach -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-mtg-politics -p ef-mtg-scenario-dsl -p ef-mtg-tutorial -p ef-mulligan-keep-coach --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-mtg-politics -p ef-mtg-scenario-dsl -p ef-mtg-tutorial -p ef-mulligan-keep-coach --lib --tests`: PASS (`139/139`)
  - `ef-mtg-politics`: `41/41` (`lib` 0, `ante_extraction_tests` 8, `g140_commander_politics_qa_tests` 4, `g140_mtg_politics_audit_tests` 3, `g141_politics_qa` 3, `g142_politics_ante_deals_qa` 2, `g144_mtg_politics_audit_qa` 2, `multiplayer_wager_enforcement_tests` 3, `npc_escrow_and_consent_ledger_tests` 4, `politics_and_redaction` 9, `wagers_tests` 3)
  - `ef-mtg-scenario-dsl`: `24/24` (`lib` 0, `g140_mtg_scenario_dsl_audit_tests` 4, `g140_mtg_scenario_dsl_qa_tests` 3, `g141_scenario_dsl_qa` 4, `g142_scenario_loop_guard_qa` 4, `g144_scenario_dsl_audit_qa` 2, `scenario_dsl` 5, `scenario_step_and_assertion_bounds_tests` 2)
  - `ef-mtg-tutorial`: `23/23` (`lib` 0, `commander_priority_scenarios_tests` 3, `g140_mtg_tutorial_audit_tests` 3, `g140_mtg_tutorial_qa_tests` 3, `g142_tutorial_color_challenge_qa` 2, `g143_tutorial_ux_qa` 2, `g144_mtg_tutorial_audit_qa` 2, `tutorial_flow` 8)
  - `ef-mulligan-keep-coach`: `51/51` (`lib` 0, `commander_mulligan_odds_tests` 4, `g140_mulligan_keep_coach_audit_tests` 3, `g140_mulligan_keep_coach_qa_tests` 3, `g141_mulligan_qa` 2, `g142_mulligan_coach_qa` 3, `g144_mulligan_coach_audit_qa` 2, `mulligan_coach_tests` 32, `opening_hand_keep_score_bounds_tests` 2)
- `python3 scripts/check_wall.py`: PASS (`4079 file(s) scanned, 0 violations` prior to adding this doc; re-verified after adding this doc before commit).
