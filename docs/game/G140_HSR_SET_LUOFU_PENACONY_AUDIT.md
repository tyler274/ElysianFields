# G140.451: `ef-hsr-set-luofu-penacony` Safety, Bounds & Clean-Room Audit

## Scope

Audited `crates/ef-hsr-set-luofu-penacony/src/` for card/set/collector/rarity validation, strict Spoiler Firewall compliance (zero v4.x gated name leaks in Books 1-4B prose/names), `#![forbid(unsafe_code)]`, pure-ASCII hygiene, and zero-escape Kani proofs. No `Cargo.toml`, `Cargo.lock`, or rules files were modified.

## Findings & Fixes

1. **`penacony.rs` & `xianzhou_luofu.rs`**:
   - Replaced 2 raw `U+2014` em dashes in module doc headers (line 1 of each file) with ASCII `-` so all 5 `src/*.rs` files are 100% pure ASCII.
2. **`set_collector_number_and_rarity_bounds.rs` (`validate_pack_collector_and_rarity`)**:
   - Added an explicit `if set_size > MAX_SET_COLLECTOR_SIZE` check so oversized packs (`1025..=65535` cards) fail closed with `SetBoundsError::CollectorOutOfRange`.

## Verified Clean

- `#![forbid(unsafe_code)]` enabled at crate root (`src/lib.rs`).
- All 28 `XLF` cards (`min_spoiler_book = 2`), all 28 `PNC` cards (`min_spoiler_book = 3`), both encounters, both precons, and all 8 relics are 100% pure ASCII with zero v4.x gated spoiler token leaks.
- Both zero-escape `#[cfg(kani)]` harnesses in `set_collector_number_and_rarity_bounds.rs` remain intact.

## Regression Tests

Added `crates/ef-hsr-set-luofu-penacony/tests/g140_hsr_set_luofu_penacony_audit_tests.rs` (2 tests):
- `packs_are_pure_ascii_spoiler_clean_and_properly_gated`
- `collector_number_parser_and_max_set_size_fail_closed`

## Verification Commands

- `rustfmt --edition 2024` on all touched `.rs` files
- `cargo fmt -p ef-hsr-set-luofu-penacony -- --check`
- `cargo clippy -j 2 -p ef-hsr-set-luofu-penacony --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-hsr-set-luofu-penacony --lib --tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
