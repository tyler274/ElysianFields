# Decklist Import Parser Bounds and Commander Pre-Audit

Pure-Rust, zero-`unsafe`, `wasm32`-clean hardening module in
`crates/ef-decklist-import/src/parser_bounds_and_preaudit.rs`.

## Guarantees

1. **Parser Bounds** (`validate_raw_decklist_bounds`): Enforces
   `MAX_IMPORT_BYTES` (`128 KiB`), `MAX_IMPORT_LINES` (`1_024`), and
   `MAX_LINE_QUANTITY` (`100`) with zero-panic rejection on empty, truncated,
   zero-quantity, negative, or oversized inputs.
2. **Duplicate Folding and Commander Pre-Audit** (`fold_duplicate_entries`,
   `preaudit_commander_import`): Deterministically folds duplicate normalized
   card names, validates 5-bit WUBRG color-identity masks (`<= 0x1f`) and
   containment against commander identity, detects non-basic singleton
   violations, and checks exact 100-card Commander size.

## Verification

- `cargo fmt -p ef-decklist-import -- --check`
- `cargo clippy -p ef-decklist-import --all-targets --offline --locked -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-decklist-import --offline --locked`
- `cargo test -p ef-decklist-import --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`

Two unconditional zero-escape `#[cfg(kani)]` harnesses verify exact input
bounds/quantity limits and 5-bit WUBRG color-identity containment soundness.
