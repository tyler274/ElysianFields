# G140.417: `ef-deck-upgrade-advisor` Safety, Bounds & Clean-Room Audit

## Scope

Audited `crates/ef-deck-upgrade-advisor/src/` for integer overflow/underflow, unbounded allocation/OOM paths, color-identity legality, `#![forbid(unsafe_code)]`, pure-ASCII hygiene, and zero-escape Kani proofs. No `Cargo.toml`, `Cargo.lock`, or rules files were modified.

## Findings & Fixes

1. **`mana_base.rs` (`audit_mana_base_with_resolver`)**:
   - Replaced 7 unchecked `+=` `u32` map counter additions (`land_sources`, `spell_pips` across `color_pips`, colored/Phyrexian, and hybrid symbols, and `nonland_sources`) with `.saturating_add(...)`.
   - Replaced unchecked `.sum::<u32>()` calls for `total_colored_pips` and `total_colored_source_slots` with `.fold(0u32, u32::saturating_add)`.
2. **`pillars.rs` (`audit_commander_ratios_with_context`)**:
   - Added `MAX_LISTED_COPIES_PER_PILLAR_ENTRY = 256` to bound per-entry `list.push(...)` expansion and prevent OOM crashes/hangs on extreme `entry.quantity` values, while keeping exact saturated totals in `counts`.
   - Replaced unchecked `+= entry.quantity` updates to `counts` with `.saturating_add(entry.quantity)`.

## Verified Clean

- `#![forbid(unsafe_code)]` enabled at crate root (`src/lib.rs`).
- All 9 `src/*.rs` files are 100% pure ASCII with zero raw Unicode dashes.
- `diff.rs` already uses saturating arithmetic, `try_from` narrowing guards, and `checked_div`.
- `types.rs` `ascii_safe_text` normalizes rendered Markdown to pure ASCII.
- All 4 zero-escape `#[cfg(kani)]` harnesses in `lapidary_and_ante_advisor.rs` (2) and `mana_curve_and_gem_upgrade_bounds.rs` (2) remain intact.

## Regression Tests

Added `crates/ef-deck-upgrade-advisor/tests/g140_deck_upgrade_advisor_audit_tests.rs` (3 tests):
- `mana_base_audit_saturates_extreme_quantities_without_overflow`
- `ratio_audit_saturates_counts_and_caps_listed_copies`
- `mana_base_fixing_handles_empty_and_zero_totals`

## Verification Commands

- `rustfmt --edition 2024` on all touched `.rs` files
- `cargo fmt -p ef-deck-upgrade-advisor -- --check`
- `cargo clippy -j 2 -p ef-deck-upgrade-advisor --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-deck-upgrade-advisor --lib --test g140_deck_upgrade_advisor_audit_tests --test g140_deck_upgrade_advisor_qa_tests --test advisor_tests --test lapidary_and_ante_advisor_tests --test mana_curve_and_gem_upgrade_bounds_tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
