# G140.338 Audit and Fix: `ef-commander-chaos-simulator`

Pure-ASCII audit and hardening of `crates/ef-commander-chaos-simulator/src/` covering simulation determinism, overflow/bounds, non-finite floats, invariant accounting, and pure-ASCII hygiene.

## Findings & Fixes

1. **Pure-ASCII, float, & panic hygiene (PASS)**: Zero non-ASCII bytes, zero `f32`/`f64`, zero `unsafe`, and zero `.unwrap()` / `.expect()` / `panic!` across all 8 source files (4,182 lines). Existing `#[cfg(kani)]` harnesses remain untouched.
2. **Unchecked `.sum()` accumulators (FIXED)**:
   - `crates/ef-commander-chaos-simulator/src/report.rs`: replaced unchecked `playtest.seat_stats.iter().map(|s| s.win_rate_bps).sum()` with `.fold(0_u32, u32::saturating_add)`.
   - `crates/ef-commander-chaos-simulator/src/scale_bench.rs`: replaced both unchecked `u64` bucket `.sum()` calls (`rebuilt.values().copied().sum()` and `board.buckets.values().copied().sum()`) with `.fold(0_u64, u64::saturating_add)`.

## Files Changed

- `crates/ef-commander-chaos-simulator/src/report.rs`: saturating `ai_playtest_bps_sum` fold.
- `crates/ef-commander-chaos-simulator/src/scale_bench.rs`: saturating `u64` bucket sum folds.
- `crates/ef-commander-chaos-simulator/tests/g140_commander_chaos_sim_audit_tests.rs`: 2 focused regression tests covering extreme token-batch capping and deterministic clean simulation + invalid-config rejection.
- `docs/game/G140_COMMANDER_CHAOS_SIMULATOR_AUDIT.md`: this report.

## Gate Results (Offline, Locked, `CARGO_BUILD_JOBS=2`)

- `cargo fmt -p ef-commander-chaos-simulator -- --check`: PASS
- `cargo clippy -j 2 -p ef-commander-chaos-simulator --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 0.52s)
- `cargo test -j 2 -p ef-commander-chaos-simulator --lib --test g140_commander_chaos_sim_audit_tests --offline --locked`: PASS (2/2: lib 0, `g140_commander_chaos_sim_audit_tests` 2/2 [0.00s])
- `python3 scripts/check_wall.py`: PASS (3283 file(s) scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (0 merge candidates, 0 direct external deps, baseline unchanged)
- Clean-room diff scan: PASS
