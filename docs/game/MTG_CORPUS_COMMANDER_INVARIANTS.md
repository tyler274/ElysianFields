# Commander Corpus Permutation & Rule-0 Legality Audit

Deterministic, zero-Bevy, `wasm32`-clean invariant auditing in
`crates/ef-mtg-corpus/src/commander_corpus_invariants.rs` (re-exported from
`ef_mtg_corpus`).

## Guarantees

1. **4-Seat Turn-Order / Seating Permutation Audit**
   - `is_valid_four_seat_permutation` and `canonical_four_seat_mapping` validate
     that a 4-seat permutation is a bijection on `0..4` and compute its exact
     inverse mapping.
   - `four_seat_permutation_digest` hashes the validated permutation with a
     domain tag via `ef_core::digest::fnv1a_64` (zero new hash helpers).
   - `verify_all_four_seat_permutations` verifies all `4! = 24` permutations are
     bijective and produce 24 pairwise distinct 64-bit digests.

2. **Commander Color-Identity Bitmask & Singleton Legality**
   - Pure 5-bit WUBRG mask (`COLOR_BIT_WHITE` .. `COLOR_BIT_GREEN`,
     `COLOR_BIT_MASK_ALL = 0x1f`).
   - `audit_commander_deck_legality` checks exact deck size
     (`COMMANDER_TOTAL_DECK_SIZE = 100` including 1-2 commanders), rejects
     invalid color mask bits, rejects off-color entries, aggregates duplicate
     `card_id` rows via deterministic `BTreeMap`, and rejects non-basic
     duplicates unless marked `DeckCardCopyRule::RepeatableAnyNumber` or
     `DeckCardCopyRule::BasicLand`.

3. **Rule-0 Custom Banlist Override Audit Trail**
   - `build_rule0_banlist_audit` canonicalizes admin `AllowBanned` and
     `BanLegal` overrides in a `BTreeSet` (order- and duplicate-independent),
     surfaces conflicting opposite overrides per `card_id`, and hashes the
     effective banlist with `ef_core::digest::fnv1a_64`.
   - `check_pod_rule0_hash_parity` confirms all 4 seats agree on the exact
     effective banlist hash before match start.

## Formal Harnesses (`#[cfg(kani)]`)

- `proof_valid_four_seat_permutation_is_bijection` (zero assumption escapes)
- `proof_off_color_card_mask_never_fits_commander_identity` (zero assumption escapes)

## Offline Verification

Run with `CARGO_BUILD_JOBS=2 -j 2`:

- `cargo fmt -p ef-mtg-corpus -- --check`
- `cargo clippy -p ef-mtg-corpus --all-targets --offline --locked -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-mtg-corpus --offline --locked`
- `cargo test -p ef-mtg-corpus --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
