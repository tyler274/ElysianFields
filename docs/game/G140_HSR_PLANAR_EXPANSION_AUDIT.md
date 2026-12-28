# G140.447: `ef-hsr-planar-expansion` Safety, Bounds & Clean-Room Audit

## Scope

Audited `crates/ef-hsr-planar-expansion/src/` for Spoiler Firewall evasion, hash delimiter collisions, bounds/stat validation, `#![forbid(unsafe_code)]`, pure-ASCII hygiene, and zero-escape Kani proofs. No `Cargo.toml`, `Cargo.lock`, or rules files were modified.

## Findings & Fixes

1. **`catalog.rs` (`contains_forbidden_spoiler`)**:
   - Added `ef_core::spoiler_norm::contains_gated_spoiler(text, 1)` ahead of the FNV-1a ASCII window scan so confusable and zero-width-split spoiler tokens are blocked inside `validate_expansion_against_base`.
2. **`catalog_integrity_audit.rs` (`audit_planar_expansion_catalog`, `audit_planar_ornaments`)**:
   - Switched `canonical` map key from pipe-delimited `String` (`card_id|set_code|name`) to tuple `(&str, &str, &str)` to prevent collisions when names contain `|` and eliminate per-card allocation.
   - Added `card_id`, `path_tag`, and `ornament_id` to the `contains_gated_spoiler` checks.
   - Length-prefixed string fields in both order-independent FNV-1a digest loops to eliminate boundary-shift collisions (`label="ab", rules="c"` vs `label="a", rules="bc"`).

## Verified Clean

- `#![forbid(unsafe_code)]` enabled at crate root (`src/lib.rs`) and in `catalog_integrity_audit.rs`.
- All 5 `src/*.rs` files are 100% pure ASCII with zero raw Unicode dashes and zero gated spoiler literals.
- Both zero-escape `#[cfg(kani)]` harnesses in `catalog_integrity_audit.rs` remain intact.

## Regression Tests

Added `crates/ef-hsr-planar-expansion/tests/g140_hsr_planar_expansion_audit_tests.rs` (3 tests):
- `ornament_audit_digest_distinguishes_label_and_rules_boundaries`
- `ornament_audit_blocks_spoiler_token_in_ornament_id`
- `catalog_validator_blocks_zero_width_split_spoiler_token`

## Verification Commands

- `rustfmt --edition 2024` on all touched `.rs` files
- `cargo fmt -p ef-hsr-planar-expansion -- --check`
- `cargo clippy -j 2 -p ef-hsr-planar-expansion --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-hsr-planar-expansion --lib --tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
