# G140.426 `ef-currency-wars` Audit Report

## Scope
Audited all 7 modules in `crates/ef-currency-wars/src/` with zero `Cargo.toml`/`Cargo.lock` edits, zero new duplicate hash/PRNG helpers, and zero changes to existing zero-escape Kani harnesses (`currency_conversion_and_sink_bounds.rs`).

## Findings & Fixes
1. **`src/lib.rs`**:
   - Promoted `#![forbid(unsafe_code)]` to crate root.
2. **`src/coop.rs` (`CoOpRaidLedger::scale_archenemy_boss`)**:
   - **Phase 2 HP threshold saturation bug**: `max_hp.saturating_mul(2) / 3` saturated to `u32::MAX / 3` (matching `phase_3_hp_threshold`) whenever `max_hp > u32::MAX / 2`. **Fix**: widen the multiplication to `u64`: `((u64::from(max_hp) * 2) / 3) as u32`.
3. **`src/roster.rs`**:
   - **Duplicate `instance_id` at `u64::MAX` in `CurrencyBoard::allocate_instance_id`**: `saturating_add(1)` pinned `next_instance_id` at `u64::MAX`, emitting duplicate unit instance IDs once saturated. **Fix**: when `id == u64::MAX` is already in use, pick the first unused ID in `1..u64::MAX`.
   - **Pure ASCII**: Replaced 33 non-ASCII bytes (star symbols and en-dashes in doc comments) with pure ASCII (`1-star`/`2-star`/`3-star`, `2-3`, `4-5`). All 7 `src/*.rs` files are now 100% pure ASCII.

## Clean Modules Verified
- `src/currency_conversion_and_sink_bounds.rs`: Pure integer, zero floats, `#![forbid(unsafe_code)]`, 2 intact zero-escape Kani harnesses (left untouched).
- `src/economy.rs`, `src/equipment.rs`, `src/error.rs`: Pure ASCII, zero `unsafe`, zero `.unwrap()`/`.expect()`/`panic!`.

## Tests Added
- `crates/ef-currency-wars/tests/g140_currency_wars_audit_tests.rs` (2 tests covering `scale_archenemy_boss` phase-2 threshold precision at `u32::MAX` and unique `allocate_instance_id` at `u64::MAX`).
