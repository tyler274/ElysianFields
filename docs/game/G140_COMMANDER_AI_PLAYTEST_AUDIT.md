# G140 Commander AI Playtest Audit

Audit and hardening pass on `crates/ef-commander-ai-playtest/src/`:

- **Fixed `u128` saturation bug in `hypergeom_at_least_one_bps`**: Replaced silent `saturating_mul` in `complex_pod_qa_scenarios.rs` with `checked_mul` and a `const`-safe fixed-point fallback (`SCALE = 10^18`). Previously, large `(population, hits, draws)` inputs (for example `1000, 1, 400`, exact value `4000` bps) saturated both numerator and denominator to `u128::MAX` and returned `9999` bps.
- **Pod-index overflow safety**: Replaced unchecked `pod_index + ...`, `pod_index * 4`, and `pod_index as u64` additions/multiplications in `pod_runner.rs` with modular/wrapping arithmetic so extreme `pod_index` values (including `usize::MAX`) never panic.
- **Verified invariants**: Confirmed zero non-ASCII bytes across all `src/*.rs` files, exact basis-point conservation in `fairness.rs`, zero-escape Kani harnesses on auto-pass termination (`<= 4` consecutive passes) and unloseable starter/design retention in `playtest_invariants_soak.rs`, and pure-ASCII diagnostics.
