# G140 MTG Cards QA Report

## Scope

- Crate: `ef-mtg-cards`
- Owned test file: `crates/ef-mtg-cards/tests/g140_mtg_cards_qa_tests.rs`
- Owned doc file: `docs/game/G140_MTG_CARDS_QA.md`
- Source edits: none

## Verified Invariants

1. **Catalog Integrity, WUBRG Bitmasks, Mana Value, and Stat Bounds**
   - Exhaustively checked `is_valid_wubrg_mask_pure` across all `0..=255u8` values (`mask <= 0x1f`).
   - Verified `audit_evergreen_staples_catalog` reports exact counts (`card_count == 16`, `basic_land_count == 5`, `repeatable_count == 0`), 16-hex digest, and JSON round-trip equality.
   - Verified `audit_single_card` rejects blank `id`, blank `name`, and `BasicLand` overrides on non-land `Basic` creatures, while `check_mana_value_consistency` and `are_stats_bounded_pure` enforce exact `MAX_BOUNDED_MANA_VALUE` (30), `MIN_BOUNDED_STAT` (-20), and `MAX_BOUNDED_STAT` (100) ceilings.
   - Verified `SingletonExemption` copy legality for `SingletonOnly`, `BasicLand`, capped `RepeatableRuleText`, and unlimited `RepeatableRuleText`, plus `repeatable_count` accounting inside `audit_card_catalog`.
2. **Color Identity and Oracle Metadata Parsing**
   - Verified `parse_mana_cost` handles hybrid (`{W/U}`), Phyrexian (`{B/P}`), colorless (`{C}`), variable X (`{X}`), and surrounding whitespace, computing the exact unioned `ColorIdentity` and rejecting malformed symbols.
   - Verified `parse_mtgjson_set_json` rejects invalid color identities and type-only-supertype lines, parses en-dash subtype separators, detects `"can be your commander"` eligibility on legendary planeswalkers, formats `CardTypeLine` with `\u{2014}`, and compiles all remaining subset AST clauses (`DrawCards`, `DestroyTarget`, `ExileTarget`, `LoseLife`) with explicit diagnostics for unsupported clauses.
3. **Registry Color-Identity Filtering and Order-Independent Digest**
   - Verified `CardRegistry::by_color_identity` returns 3 staples for colorless (`EMPTY`) and all 16 for five-color.
   - Verified `catalog_order_independent_digest` is deterministic on empty and permuted inputs and sensitive to card `name` and `power_toughness` changes.

## Verification

Gates run offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-mtg-cards -- --check`
- `cargo clippy -j 2 -p ef-mtg-cards --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-mtg-cards --offline --locked`
- `cargo test -j 2 -p ef-mtg-cards --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room scan (pure ASCII, zero forbidden paths/tokens, zero duplicate hash helpers, zero AI attribution)
