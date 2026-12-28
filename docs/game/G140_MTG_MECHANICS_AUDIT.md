# G140 Audit Report: `ef-mtg-mechanics`

## Scope

Audited all 10 source files under `crates/ef-mtg-mechanics/src/`:

- `lib.rs`
- `error.rs`
- `battles.rs`
- `dfcs.rs`
- `legend_rule.rs`
- `sagas.rs`
- `alt_costs.rs`
- `attachments.rs`
- `planeswalkers.rs`
- `legend_saga_dfc_layer_guards.rs`

Baseline invariants verified: `#![forbid(unsafe_code)]` at crate root, zero floating-point arithmetic, zero `unsafe` blocks, zero production `unwrap()`/`expect()`/`panic!`, and both zero-escape Kani harnesses in `legend_saga_dfc_layer_guards.rs` preserved intact.

## Findings and Remediations

1. **MEDIUM -- `cast_foretold` skipped `face_down` check (`alt_costs.rs`)**
   - Issue: `cast_foretold` verified `current_turn > state.foretold_turn` but did not confirm `state.face_down == true` (CR 702.143a), allowing a deserialized or already-turned-face-up `ForetoldCardState` to be cast via Foretell.
   - Fix: Added `if !state.face_down` check returning `MechanicError::InvalidAltCostKind`.

2. **MEDIUM -- `resolve_legend_rule_choice` accepted duplicate `ObjectId`s (`legend_rule.rs`)**
   - Issue: A caller passing a `LegendRuleViolation` with duplicate `ObjectId`s directly to `resolve_legend_rule_choice` (bypassing `audit_legend_resolution_uniqueness`) silently filtered out the duplicate and returned `Ok`.
   - Fix: Checked uniqueness of `violation.permanents` with a `BTreeSet`, returning `MechanicError::InvalidLegendRuleKeep` on duplicate IDs.

3. **LOW -- Non-ASCII en-dash in `planeswalkers.rs` doc comment**
   - Issue: Line 1 contained a literal `U+2013` en-dash (`CR 306.5-306.9`).
   - Fix: Replaced with ASCII `-`; all 10 `src/*.rs` files are now strictly pure ASCII.

Note: `activate_loyalty_ability` uses `ability.delta.unsigned_abs()` so even `i32::MIN` deltas fail cleanly with `InsufficientLoyalty` instead of panicking (covered by regression test).

## Verification

Added regression suite `crates/ef-mtg-mechanics/tests/g140_mtg_mechanics_audit_tests.rs` (3 tests) and verified offline with `cargo fmt --check`, `cargo clippy --lib --tests --offline --locked -- -D warnings`, `cargo test --lib --tests --offline --locked`, `scripts/check_wall.py`, `scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`, and clean-room ASCII scans.
