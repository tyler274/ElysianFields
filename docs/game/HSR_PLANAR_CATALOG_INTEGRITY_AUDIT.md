# HSR Planar Expansion Catalog Integrity Audit

Deterministic, zero-Bevy, `wasm32`-clean integrity auditing for the 60-card
HSR planar expansion (`BLB`, `XZA`, `AMC`, `AEC`) and planar ornaments in
`crates/ef-hsr-planar-expansion/src/catalog_integrity_audit.rs`.

## Checks

1. **Unique Card, Set & Ornament Identifiers**
   - Audits `ExpansionSetCode::ALL` codes and prefixes for uniqueness.
   - Verifies unique `card_id` and `name` across the expansion, enforces
     `<prefix>-` ID consistency, and audits optional `PlanarOrnamentEntry`
     batches for unique `ornament_id`s.

2. **Bounded Numeric Stats & 5-Bit WUBRG Color Identity**
   - Parses mana cost via `ef_mtg_cards::parse_mana_cost` and enforces
     `mana_value <= 20`, `spoiler_book_gate` in `1..=4`, and ornament
     `stat_bonus` in `-20..=20`.
   - Validates 5-bit WUBRG masks (`0x00..=0x1f`) via
     `color_identity_code_to_mask` and `is_valid_wubrg_mask`.

3. **Book 1-4B Spoiler Firewall**
   - Reuses `ef_core::spoiler_norm::{contains_gated_spoiler, scrub_gated_spoiler}`
     (confusable, zero-width, combining, leetspeak, and bidi RLO-safe; zero
     literal gated tokens).

4. **Order-Independent Deterministic Digest**
   - Sorts entries in a `BTreeMap` and hashes with
     `ef_core::digest::{fnv1a_64, fnv1a_64_update}` (zero new local hash
     helpers).

## Formal Harnesses (`#[cfg(kani)]`)

- `proof_wubrg_mask_validation_rejects_high_bits` (zero assumption escapes)
- `proof_bounded_stats_never_accept_out_of_range_gate_or_mv` (zero assumption escapes)

## Offline Verification

Run with `CARGO_BUILD_JOBS=2 -j 2`:

- `cargo fmt -p ef-hsr-planar-expansion -- --check`
- `cargo clippy -p ef-hsr-planar-expansion --all-targets --offline --locked -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-hsr-planar-expansion --offline --locked`
- `cargo test -p ef-hsr-planar-expansion --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
