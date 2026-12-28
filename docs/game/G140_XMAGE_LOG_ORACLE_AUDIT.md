# G140 XMage Log Oracle Audit (`ef-xmage-log-oracle`)

## Scope

Full read-through security, bounds, overflow/underflow, panic safety,
determinism, `#![forbid(unsafe_code)]`, pure-ASCII, and clean-room audit of
`crates/ef-xmage-log-oracle` (`commander_parity.rs`, `diff.rs`, `error.rs`,
`fixtures.rs`, `ir.rs`, `lib.rs`, `log_turn_order_and_action_bounds.rs`,
`logs.rs`, `report.rs`, `xmage_dsl.rs`).

## Findings and Fixes

1. **`xmage_dsl.rs` (High - slice panic on reversed parentheses and OOM count)**:
   - `parse_xmage_java_test` sliced `&stmt[open_paren + 1..close_paren]`
     without verifying `close_paren > open_paren`, allowing malformed input
     such as `foo)(;` to panic. Added an explicit `close_paren <= open_paren`
     guard returning `XmageOracleError::SyntaxError`.
   - Enforced `MAX_ORACLE_INPUT_BYTES` (`16 * 1024 * 1024`) on input size and
     `MAX_PLACE_CARD_COPIES` (`1024`) on `addCard` counts.

2. **`logs.rs` (High - `i32::MIN` negation overflow and unbounded log input)**:
   - `parse_card_forge_log` and `parse_mtgo_mort_log` negated parsed `i32` life
     loss amounts via `-amount`, risking overflow/panic on `i32::MIN`. Switched
     to `amount.saturating_neg()`.
   - Added `check_log_size` enforcing `MAX_ORACLE_INPUT_BYTES` across
     `parse_card_forge_log`, `parse_mtgo_mort_log`, and `parse_cockatrice_log`.

3. **`ir.rs` (Medium - copy-expansion DoS, integer truncation, ASCII doc)**:
   - Added and re-exported `MAX_ORACLE_INPUT_BYTES` and `MAX_PLACE_CARD_COPIES`
     (in `lib.rs`), enforcing `MAX_PLACE_CARD_COPIES` inside
     `OracleTrace::to_scenario_builder`.
   - Replaced truncating `as u32` casts in `OracleTrace::player_id_map` and
     `OracleTrace::simulate_snapshot` counter accumulation with checked
     `u32::try_from(...).unwrap_or(u32::MAX)`.
   - Replaced `U+2013` in doc comment with ASCII `-`.

4. **`commander_parity.rs` (Medium - safe conversions and ASCII docs)**:
   - Replaced `(holder.0 - 1) as usize` with
     `usize::try_from(holder.0.saturating_sub(1)).unwrap_or(0)` and switched
     priority/response counters to `saturating_add(1)`.
   - Switched `spec.casts as u32` to `u32::try_from(spec.casts).unwrap_or(u32::MAX)`.
   - Replaced two `U+2013` doc glyphs with ASCII `-`.

5. **`diff.rs`, `error.rs`, and `report.rs` (Low - ASCII docs and saturation)**:
   - Replaced six `U+2192` glyphs in `diff.rs` and one `U+2013` in `error.rs`
     with pure ASCII (`->` and `-`).
   - Switched `fields_checked` (`diff.rs`), `total_events`, and
     `total_assertions` (`report.rs`) to `saturating_add`.

## Preserved Invariants

- `#![forbid(unsafe_code)]` remains active at crate root (`lib.rs`).
- `log_turn_order_and_action_bounds.rs` and both zero-escape `#[cfg(kani)]`
  harnesses are untouched.
- Zero new dependencies, zero `Cargo.toml` or `Cargo.lock` modifications.

## Verification

- `crates/ef-xmage-log-oracle/tests/g140_xmage_log_oracle_audit_tests.rs`
  verifies reversed-paren error handling, oversized input rejection,
  `MAX_PLACE_CARD_COPIES` enforcement, `i32::MIN` life-loss saturation, and
  `u32::MAX` counter saturation.
- Gate verification results are recorded in the commit review handoff.
