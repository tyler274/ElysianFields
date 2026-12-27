# G140 Commander Deck Harvester QA

Integration test suite for `ef-commander-deck-harvester` added in
`crates/ef-commander-deck-harvester/tests/g140_commander_deck_harvester_qa_tests.rs`
(complementing `tests/deck_harvester_tests.rs` and
`tests/harvester_quota_and_dedup_bounds_tests.rs`).

## Scope and Coverage

1. **Offline batch bounds, key validation, and token conservation**
   - Verifies `clamp_batch_quota_pure` and `clamp_bucket_capacity_pure` bounds.
   - Verifies `canonical_deck_key` rejects empty, whitespace, tab/newline,
     colon, backslash, and non-ASCII identifiers, and scopes keys by
     `HarvestSource`.
   - Verifies duplicates, invalid keys, and quota rejections do not consume
     rate-limit tokens, while rate-limit rejection leaves `seen_keys` untouched
     until refill.
   - Verifies `try_step_harvester_pure` returns `CounterOverflow` on all three
     `CandidateKind` paths when counters are saturated at `u32::MAX`.

2. **Malformed entry rejection across all four offline parsers**
   - Moxfield: missing deck object, blank `id`, unsupported non-commander
     format.
   - Archidekt: missing `id`, custom category with `includedInDeck: false`
     ignored, `Commander` tag takes precedence over `Maybeboard`, zero quantity
     rejected.
   - EDHREC: nested `container.json_dict.card` fallback with `slugify_name`,
     malformed plain-text line rejected via `DecklistParse`, zero quantity
     rejected.
   - Spellbook: blank `id`, empty `uses`, blank card name, zero quantity, and
     invalid color symbol rejected.

3. **Commander legality checks**
   - Verifies `normalize_color_identity` ignores `C` and separators,
     deduplicates, and outputs canonical WUBRG order.
   - Verifies a colorless commander rejects any colored mainboard card (`U` vs
     `C`).
   - Verifies cross-zone duplicate detection (commander duplicated in mainboard
     with differing case/whitespace).
   - Verifies `u32::MAX` basic-land quantity saturates safely and still fails
     the 100-card `InvalidDeckSize` check.

4. **Deterministic provenance digests and combo-link idempotency**
   - Verifies all fixture `provenance_sha` fields are 64-character lowercase
     hex digests, reproducible on identical input and sensitive to raw payload
     changes.
   - Verifies repeated `link_combos_to_deck` calls do not duplicate
     `combo_tags`.
   - Verifies `run_deck_harvester_showcase` and
     `run_deck_harvester_showcase_json` are byte-for-byte deterministic.

## Observed Boundaries (No `src/` Changes)

- `HarvestedCommanderDeck::validate` counts command-zone size from
  `commander_names.len() + partner_names.len()` rather than cross-checking
  `HarvestedCardRole` entry counts directly.
- All parsers reuse `ef_mtg_importer::sha256_hex`; no local hash helpers are
  defined in this crate or its QA tests.
