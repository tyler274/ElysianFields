# G140 QA Soak QA Report

## Scope

- Crate: `ef-qa-soak`
- Owned test file: `crates/ef-qa-soak/tests/g140_qa_soak_qa_tests.rs`
- Owned doc file: `docs/game/G140_QA_SOAK_QA.md`
- Source edits: none

## Verified Invariants

1. **Soak Budget Bounds and Outcome Conservation**
   - Verified `clamp_soak_ticks_pure` and `validate_soak_ticks_pure` enforce exact `MIN_SOAK_TICKS` (1) and `MAX_SOAK_TICKS` (100,000) bounds through `u32::MAX`.
   - Verified `check_soak_outcome_conservation_pure` rejects secondary `u64` addition overflow and accepts exact `u64::MAX` conservation.
   - Verified `pass_rate_bps_pure` uses `u128` widening safely at `u64::MAX` (`10_000`, `3_333` for `1/3`, `4_999` for `(u64::MAX / 2) / u64::MAX`).
   - Verified `validate_soak_release_gate_pure` error precedence (`ZeroSoakRuns` > `OutcomeConservationMismatch` > `CrashDetected` > `FailuresDetected`) and JSON round-trip equality for `SoakOutcomeAccounting` and `SoakBoundsError`.
2. **Seed Determinism, Zero-Batch Safety, and Protocol Rotation**
   - Verified `games: 0` Commander soak and `runs: 0` Roguelike soak complete cleanly with zero violations while still running global economy-odds and synthesis-symmetry checks and reacting to `base_seed` and `turns_per_game`.
   - Verified `run_full_soak_suite` with `games: 3, runs: 9` (cycling all `ThresholdProtocol(0..=8)` tiers and all 3 `ExpeditionMode` seatings) produces zero violations, verifies 27 planes, executes >= 9 star merges, verifies 9 save round-trips, audits 16 staples and 37 HSR catalog cards (spoiler-free), and matches deterministically across repeated runs.
   - Verified `determinism_hash` reacts to `turns_per_game` changes and `FullSoakSummary` round-trips cleanly through JSON.

## Verification

Gates run offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-qa-soak -- --check`
- `cargo clippy -j 2 -p ef-qa-soak --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-qa-soak --offline --locked`
- `cargo test -j 2 -p ef-qa-soak --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room scan (pure ASCII, zero forbidden paths/tokens, zero duplicate hash helpers, zero AI attribution)
