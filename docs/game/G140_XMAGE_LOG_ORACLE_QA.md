# G140 XMage Replay Log Parser and Oracle Coverage QA

Integration QA suite added at
`crates/ef-xmage-log-oracle/tests/g140_xmage_log_oracle_qa_tests.rs`
exercising `ef-xmage-log-oracle` public APIs.

## Verified Invariants

1. **Replay Turn, Action-Cap & Conservation Bounds**:
   - Validates `clamp_turn_cap_pure` (`1..=MAX_LOG_TURN_CAP`),
     `clamp_actions_per_turn_cap_pure` (`1..=MAX_ACTIONS_PER_TURN_CAP`),
     monotonic turn sequences (`TurnOrderRegression` / `TurnCapExceeded`), and
     per-turn action limits (`TurnActionCapExceeded`).
   - Folds mixed `Parsed` / `Ignored` / `Error` outcomes through
     `LogActionAccounting::record_pure`, verifying `is_conserved()` and
     fail-closed `ActionConservationMismatch` / `CounterOverflow` guards.
2. **Malformed & Empty Input Fail-Closed Handling**:
   - Confirms empty/whitespace inputs return `EmptyInput` across XMage,
     Card-Forge, MTGO Mort, and Cockatrice parsers.
   - Verifies `UnsupportedFormat`, `SyntaxError` (unterminated strings and
     block comments), `UnknownZone`, `UnknownPhase`, `UnknownPlayer`,
     `InvalidInteger`, and `NoEventsParsed` fail closed cleanly.
3. **Deterministic Oracle Digests, Parity & Coverage Suites**:
   - Checks canonical digest determinism across repeated parses of 1v1 and 4p
     Commander fixtures, cross-format parity (`Forge == MTGO == Cockatrice`),
     first-divergence detection (`DivergenceKind::LifeTotal`), deterministic
     `run_xmage_log_oracle_showcase_result()`, commander tax & autopass parity
     suites, and `OracleTrace::compile_oracle_coverage`.
