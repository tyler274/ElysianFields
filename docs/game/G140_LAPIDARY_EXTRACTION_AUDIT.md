# G140 Lapidary Extraction Audit

## Scope

Audited all source files under `crates/ef-lapidary-extraction/src/`:
- `lib.rs`
- `ante.rs`
- `ascendancy.rs`
- `bench.rs`
- `collection.rs`
- `escrow_conservation_guards.rs`
- `formal_proofs.rs`
- `intaglio_escrow_and_starter_protection.rs`
- `model.rs`

Zero edits were made to `Cargo.toml`, `Cargo.lock`, `assets/rules/`, `formal_proofs.rs` (5 zero-escape Kani harnesses), `escrow_conservation_guards.rs` (2 zero-escape Kani harnesses), or the 2 zero-escape Kani harnesses in `intaglio_escrow_and_starter_protection.rs`.

## Findings and Fixes

1. **Missing `stake.seat == seat_key` check in `AnteEscrow::lock` (`src/ante.rs`)**
   - `AnteEscrow::lock` indexed `seat_starter_deck_counts` by the `BTreeMap` key `seat_key` without confirming `stake.seat == seat_key`, allowing a mismatched stake record to pass starter-deck floor validation under another seat's key.
   - Added `stake.seat != seat_key` rejection returning `AnteError::NonUnanimousConsent { seat: seat_key }`.

2. **Unvalidated `pool.seat_count` before slicing in `settle_ante_escrow_pool` (`src/intaglio_escrow_and_starter_protection.rs`)**
   - A deserialized `LockedEscrowPool` carrying `seat_count > MAX_ESCROW_SEATS` or `< MIN_ESCROW_SEATS` could panic on slice indexing (`pool.seats[..pool.seat_count]`).
   - Added upfront `MIN_ESCROW_SEATS..=MAX_ESCROW_SEATS` validation returning `IntaglioEscrowError::InvalidSeatCount`.

## Verified Invariants

- Unanimous opt-in Ante consent enforced unconditionally; default `AntePolicy::disabled()`.
- `CardProvenance::SoulboundStarter` rejects every transfer, wager, trade, theft, drop, and sacrifice action; `PlayerVault::legal_starter_deck_count() >= 1` maintained across wipes and transfers.
- `LapidaryGrimoire` is strictly monotonic and append-only (no removal/clear/overwrite API).
- Fixed-point optical scoring in `ascendancy.rs` uses widened `u64` integer math bounded in `0..=10_000` BPS; all float boundary helpers in `ascendancy.rs` and `bench.rs` reject/clamp non-finite inputs.
- `RaidMaterialLedger` and `compute_npc_escrow_split` preserve exact integer conservation.

## Regression Tests

Added `crates/ef-lapidary-extraction/tests/g140_lapidary_extraction_audit_tests.rs`:
- `ante_escrow_lock_rejects_mismatched_stake_seat_key`
- `settle_ante_escrow_pool_rejects_tampered_seat_count_without_panic`

## Clean-Room & Safety Checklist

- `#![forbid(unsafe_code)]` enforced at crate root (`src/lib.rs`), `intaglio_escrow_and_starter_protection.rs`, and the new audit test file.
- 100% pure ASCII across all `src/*.rs`, the audit test file, and this report.
- Zero `.unwrap()`, zero `.expect()`, zero `panic!`, zero `unsafe`, zero Kani assumption escapes.
- Zero new duplicate hash/PRNG helpers.
