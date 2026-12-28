# G140 Loom Concurrency Audit (`ef-loom-concurrency`)

## Scope

Audited all 10 source files under `crates/ef-loom-concurrency/src/` on branch `feat/g140-loom-concurrency-audit` (base `866aa5ee`).

Modified files:
- `crates/ef-loom-concurrency/src/betrayal_and_subgame.rs`
- `crates/ef-loom-concurrency/src/ui_arbiter.rs`
- `crates/ef-loom-concurrency/src/gpu_handoff.rs`
- `crates/ef-loom-concurrency/src/net_handoff.rs`
- `crates/ef-loom-concurrency/src/dual_tlas.rs`

Added files:
- `crates/ef-loom-concurrency/tests/g140_loom_concurrency_audit_tests.rs`
- `docs/game/G140_LOOM_CONCURRENCY_AUDIT.md`

Unchanged:
- `Cargo.toml`, `Cargo.lock`, `assets/rules/`
- `crates/ef-loom-concurrency/src/lib.rs` (`#![forbid(unsafe_code)]`, pure ASCII)
- `crates/ef-loom-concurrency/src/asset_stream.rs`, `fence_lru.rs`, `sync.rs` (clean `Acquire`/`Release`/`AcqRel` orderings and unpoisoned locking)
- `crates/ef-loom-concurrency/src/epoch_slot_and_backpressure_bounds.rs` (`#![forbid(unsafe_code)]`, pure ASCII, both zero-escape `#[cfg(kani)]` harnesses intact)

## Findings and Fixes

1. **Epoch wraparound on rollback (`ui_arbiter.rs`)**:
   - `UiArbiterInner::rollback` checked `active_epoch.checked_add(1)` without `.filter(|e| *e <= MAX_EPOCH)`, unlike `begin_transition`, `commit`, and `request_cancel_or_pause`. Added `.filter(|e| *e <= MAX_EPOCH)` so rolling back at `MAX_EPOCH` cannot wrap the packed epoch back to `0`.
2. **Gold conservation on self-raise and near `u32::MAX`, pure ASCII (`betrayal_and_subgame.rs`)**:
   - Widened `CurrencyWarsEscrowAuction::place_bid` wallet/escrow math to `u64` with `u32::try_from` check on remaining balance, avoiding `saturating_add` gold loss if `wallets[seat] + escrowed[seat] > u32::MAX` and avoiding double-refund when `prev_seat == seat`.
   - Replaced `+=` increments in `SubgameGenBarrier::begin_subgame` and `EscrowAuctionSnapshot::total_gold` with `saturating_add`.
   - Replaced 3 `U+2014` em-dashes in module doc comments with ASCII `-`.
3. **Unbounded ring/queue allocation guards (`gpu_handoff.rs`, `net_handoff.rs`)**:
   - Added `MAX_GPU_RING_CAPACITY = 1 << 20` in `GpuFrameRing::new` so oversized power-of-two capacities fail closed instead of OOM-aborting.
   - Capped initial `VecDeque::with_capacity` in `SeatCommandQueue::new` to `capacity.min(4_096)` while preserving the caller's exact logical `capacity`.
4. **Saturating reader counter (`dual_tlas.rs`)**:
   - Switched `active_readers` in `DualTlasSwap::metrics` to `saturating_add`.

## Verification

- `cargo fmt -p ef-loom-concurrency -- --check`: PASS
- `cargo clippy -j 2 -p ef-loom-concurrency --lib --tests --offline --locked -- -D warnings`: PASS (1.92s)
- `cargo test -j 2 -p ef-loom-concurrency --lib --tests --offline --locked`: PASS (`21` lib + `3` bounds + `3` audit + `3` qa = `30 passed; 0 failed`)
- `python3 scripts/check_wall.py`: `Clean-room wall check OK: 3407 file(s) scanned, 0 violations.`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: `DRY Ratchet: PASS` (`merge_candidates=0`, `Direct External Deps=0`)
