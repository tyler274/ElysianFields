# MTG Card Catalog Integrity and WUBRG Audit

Pure-Rust, zero-`unsafe`, `wasm32`-clean catalog audit module in
`crates/ef-mtg-cards/src/catalog_integrity_audit.rs`.

## Checks

1. **ID and Name Uniqueness**: Rejects empty/whitespace IDs or names and
   duplicate `CardDefId` entries (`DuplicateCardId`).
2. **5-Bit WUBRG and Mana-Value Consistency**: Rejects mask bits outside `0x1f`,
   verifies mana cost colors are a subset of declared `ColorIdentity`, checks
   mana value against bounds (`MAX_BOUNDED_MANA_VALUE = 30`) and optional
   expected values, and bounds creature `(power, toughness)`.
3. **Typed Singleton Exemptions**: Explicit `SingletonExemption` enum
   (`SingletonOnly`, `BasicLand`, `RepeatableRuleText { max_copies }`) verified
   against `CardTypeLine::is_basic_land()` with zero string magic.
4. **Order-Independent Digest**: Deterministic 64-bit digest sorted by canonical
   card ID with zero new `fn fnv1a_*` helpers.

## Verification

- `cargo fmt -p ef-mtg-cards -- --check`
- `cargo clippy -p ef-mtg-cards --all-targets --offline --locked -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-mtg-cards --offline --locked`
- `cargo test -p ef-mtg-cards --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`

Two unconditional zero-escape `#[cfg(kani)]` harnesses verify WUBRG mask
rejection of reserved bits and singleton-only copy bounds.
