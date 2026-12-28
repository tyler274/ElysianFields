# Extreme-Scale Token, Stack-Cap & Auto-Pass Chaos Soak

## Overview

`crates/ef-commander-chaos-simulator/src/extreme_scale_soak_invariants.rs`
adds deterministic, pure-integer, `#![forbid(unsafe_code)]`, `wasm32`-clean
extreme-scale soak invariants reusing `SplitMix64` and
`ef_mtg_politics::compute_ledger_digest_64` (`ef_core::digest::fnv1a_64`).

## Invariants

1. **10,000+ Token Swarm Batching Cap (`compute_token_batch_draw_count`)**
   - Caps GPU instanced draw calls at `HARD_MAX_TOKEN_DRAW_CALLS = 64`,
     compacting excess tokens into one aggregate overflow bucket with zero
     token loss.
2. **Hard LIFO Stack Depth Cap (`BoundedChaosStack`)**
   - Enforces `HARD_MAX_LIFO_STACK_DEPTH = 256` to prevent unbounded trigger
     recursion or memory growth, recording `truncated_pushes`.
3. **Smart Auto-Pass Deadlock Breaker (`step_auto_pass_cycle`)**
   - Guarantees consecutive auto-passes terminate strictly within `<= 4`
     seats (`cycle_closed = true`, counter reset to `0`).
4. **Weather Lightning Burst Clamping (`clamp_chaos_lightning_burst`)**
   - Enforces `<= 10_000` BPS / `>= 350 ms` (`< 3 Hz`) in standard mode and
     `<= 3_500` BPS / `>= 600 ms` under `reduced_motion`.
5. **Deterministic Soak Digest (`run_extreme_scale_chaos_soak`)**
   - Emits a 16-hex FNV-1a digest reusing
     `ef_mtg_politics::compute_ledger_digest_64` (zero new `fn fnv1a_*` helpers).

## Formal Kani Harnesses (`EXTREME_CHAOS_KANI_HARNESS_COUNT = 2`)

Both harnesses are unconditional (zero assumption-escape primitives):

1. `proof_token_draw_count_strictly_bounded`
   - Verifies `draws <= HARD_MAX_TOKEN_DRAW_CALLS` across all inputs.
2. `proof_consecutive_auto_pass_terminates_within_pod_seats`
   - Verifies `next < CHAOS_POD_SEATS` and clean reset to `0` on action or
     cycle close.

## Verification

Offline verification covers:

- `cargo fmt -p ef-commander-chaos-simulator -- --check`
- `cargo clippy --offline -j 2 -p ef-commander-chaos-simulator --all-targets -- -D warnings`
- `cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-commander-chaos-simulator`
- `cargo test --offline -j 2 -p ef-commander-chaos-simulator -- --nocapture`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room pure-ASCII scan (zero `U+2014`, zero absolute home-dir paths,
  zero AI attribution).
