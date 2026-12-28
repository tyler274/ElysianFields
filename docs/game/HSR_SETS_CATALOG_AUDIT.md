# HSR Sets Catalog Integrity and Spoiler Firewall Audit

Pure-integer, `wasm32`-clean deterministic audit module in
`crates/ef-hsr-sets/src/catalog_integrity_and_spoiler_audit.rs`.

## Checks Performed (`audit_all_hsr_sets`)

1. **Card-ID uniqueness & non-empty metadata**: verifies every card across
   `full_catalog()` and `all_hsr_card_records()` has unique IDs and non-empty
   `id`, `name`, and `rules_summary` (using `BTreeSet`, zero `HashSet`).
2. **Color-identity & stat bounds**: verifies 5-bit WUBRG mask (`0..=0b11111`)
   and printed `(power, toughness)` within `0..=100`.
3. **Book 1-4B Spoiler Firewall**: delegates directly to
   `ef_core::spoiler_norm::contains_gated_spoiler(..., SPOILER_BOOK_5A_INDEX - 1)`
   across `name`, `rules_summary`, and `back_face_name`.
4. **Commercial fallback narrator UUID**: validates voiced card references preserve
   `00613a3b-6460-4b4c-81df-13b06418310e`.
5. **Deterministic digest**: reuses `ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64_update}`.

## Formal Verification (`#[cfg(kani)]`)

Two unconditional harnesses (zero assumption-escape primitives):

- `verify_wubrg_mask_and_pt_bounds_exact`
- `verify_commercial_fallback_uuid_locked`
