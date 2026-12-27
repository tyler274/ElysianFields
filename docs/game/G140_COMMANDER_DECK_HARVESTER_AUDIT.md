# G140 Commander Deck Harvester Audit

Scope: `crates/ef-commander-deck-harvester` (branch `feat/g140-commander-deck-harvester-audit`, base `a8a565d8`).

## Summary

Deep code, offline-safety, legality-logic, bounds, and clean-room audit of all ten source modules under `crates/ef-commander-deck-harvester/src/`:

- `src/archidekt.rs` (211 lines after fix)
- `src/edhrec.rs` (267 lines after fix)
- `src/error.rs` (113 lines)
- `src/fixtures.rs` (295 lines)
- `src/harvester_quota_and_dedup_bounds.rs` (527 lines after fix; zero-escape `#[cfg(kani)]` harnesses untouched)
- `src/lib.rs` (42 lines)
- `src/moxfield.rs` (207 lines after fix)
- `src/report.rs` (145 lines after fix)
- `src/schema.rs` (499 lines after fix)
- `src/spellbook.rs` (302 lines after fix)

Crate-root `#![forbid(unsafe_code)]` is enabled, all ten `src/*.rs` files contain pure ASCII only with zero `.unwrap()`, `.expect()`, `panic!`, or network URLs, and both zero-escape `#[cfg(kani)]` harnesses in `harvester_quota_and_dedup_bounds.rs` remain untouched.

## Findings and Fixes

1. **Unbounded offline JSON payload parsing (`src/schema.rs`, `src/archidekt.rs`, `src/moxfield.rs`, `src/edhrec.rs`, `src/spellbook.rs`)**:
   All four parsers called `serde_json::from_str(raw_json)` without an input byte cap. Added `MAX_HARVESTER_PAYLOAD_BYTES` (`16 * 1024 * 1024`) and shared `check_payload_size(source_site, raw_json)` in `schema.rs`, invoked at the entry of `parse_moxfield_deck_json`, `parse_archidekt_deck_json`, `parse_edhrec_average_deck_json`, and `parse_spellbook_variants_json`.
2. **Spellbook combo linker ignored required card quantity (`src/spellbook.rs`)**:
   `link_combos_to_deck` checked `deck.contains_card(&u.card_name)`, matching combos even when the deck carried fewer copies than `u.quantity`. Added `deck_card_quantity` (with `saturating_add` and ASCII-safe name matching) and required `deck_card_quantity(deck, &u.card_name) >= u.quantity`.
3. **Explicit colorless `"C"` rejected in `HarvestedCommanderDeck::validate` (`src/schema.rs`)**:
   Cards explicitly carrying `"C"` in `color_identity` failed `commander_set.contains(&upper)` with `ColorIdentityViolation`. Skipped `"C"` during subset validation and changed command-zone count addition to `saturating_add`.
4. **Parent traversal accepted in `canonical_deck_key` (`src/harvester_quota_and_dedup_bounds.rs`)**:
   Rejected `..` segments inside `canonical_deck_key` alongside existing whitespace, control, non-ASCII, `:`, and `\` checks.
5. **Unchecked summary accumulators (`src/report.rs`)**:
   Switched `total_combos_linked` and `total_cards_bridged` accumulation to `saturating_add`.

## Regression Tests Added

Added `crates/ef-commander-deck-harvester/tests/g140_commander_deck_harvester_audit_tests.rs` (`#![forbid(unsafe_code)]`) covering:

- `all_four_parsers_reject_oversized_payloads_before_json_deserialization`
- `spellbook_linker_enforces_required_card_quantity`
- `validate_accepts_explicit_colorless_symbol_on_card_entry`
- `canonical_deck_key_rejects_parent_traversal`

## Verification Gates (Offline, Locked)

All commands executed inside `nix develop` with `CARGO_BUILD_JOBS=2`:

- `cargo fmt -p ef-commander-deck-harvester -- --check`: PASS
- `cargo clippy -j 2 -p ef-commander-deck-harvester --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 5.42s)
- `cargo test -j 2 -p ef-commander-deck-harvester --lib --test g140_commander_deck_harvester_audit_tests --test g140_commander_deck_harvester_qa_tests --test deck_harvester_tests --test harvester_quota_and_dedup_bounds_tests --offline --locked`: PASS (29/29: lib 0, `deck_harvester_tests` 18, `g140_commander_deck_harvester_audit_tests` 4, `g140_commander_deck_harvester_qa_tests` 4, `harvester_quota_and_dedup_bounds_tests` 3)
- `python3 scripts/check_wall.py`: PASS (3350 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `Direct External Deps=0`, `Merge Candidates=0`)

## Out-of-Scope Notes

- `Cargo.toml`, `Cargo.lock`, and rules assets were not modified. No new duplicate hash or PRNG helpers were added.
