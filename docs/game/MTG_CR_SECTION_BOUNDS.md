# MTG Comprehensive Rules Section Bounds

Pure-integer CR section-number validation (`100..=999`), subrule ordinal bounds
(`1..=99`), and deterministic bijective canonical sort-key encoding for
`ef-mtg-cr`.

## Invariants

- **Section & subrule bounds**: `validate_cr_section_pure` and
  `clamp_cr_section_pure` enforce `100..=999`; `validate_cr_subrule_pure` and
  `clamp_cr_subrule_pure` enforce `1..=99`; `validate_rule_number_bounds_pure`
  also enforces lowercase ASCII letters only when a subrule ordinal is present.
- **Canonical sort order**: `canonical_rule_sort_key_pure` and
  `canonical_sort_key_for_rule` compute a bijective, strictly order-preserving
  `u32` key matching natural CR `(major, sub, letter)` ordering.

## Kani Verification

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`CR_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_cr_section_and_subrule_bounds_exact`
- `kani_canonical_rule_sort_key_strictly_order_preserving`
