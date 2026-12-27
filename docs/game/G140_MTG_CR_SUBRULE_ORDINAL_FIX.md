# G140 MTG CR Subrule Ordinal Bounds Fix

Scope: `crates/ef-mtg-cr` (zero `Cargo.toml`, `Cargo.lock`, or `assets/rules/MagicCompRules-20261106.txt` edits).

## Root Cause

`assets/rules/MagicCompRules-20261106.txt` contains 361 standard subrules with numeric ordinal `> 99`, peaking at CR `702.196` (`max_sub = 196`). The previous `MAX_CR_SUBRULE_ORDINAL = 99` rejected valid official rules in `validate_cr_subrule_pure` and `validate_rule_number_bounds_pure`.

## Fix

- Raised `MAX_CR_SUBRULE_ORDINAL` from `99` to `999` in `crates/ef-mtg-cr/src/cr_section_number_and_subrule_bounds.rs` (5x headroom above CR `702.196`).
- Raised `SECTION_STRIDE` from `3_000` to `30_000` so `999 * SUBRULE_STRIDE + 26 = 26_999 < 30_000` keeps `canonical_rule_sort_key_pure` strictly bijective and order-preserving across major sections (max key `999 * 30_000 + 26_999 = 29_996_999`, well within `u32`).
- Kept both `#[kani::proof]` harnesses completely intact (`CR_BOUNDS_KANI_HARNESS_COUNT == 2`).
- Updated `tests/cr_section_number_and_subrule_bounds_tests.rs` and `tests/g140_mtg_cr_qa_tests.rs` to assert every real rule in `assets/rules/MagicCompRules-20261106.txt` passes `validate_cr_subrule_pure` and `validate_rule_number_bounds_pure` with strictly ascending sort keys, while ordinals `> MAX_CR_SUBRULE_ORDINAL` fail closed with `CrBoundsError::SubruleOutOfRange`.
