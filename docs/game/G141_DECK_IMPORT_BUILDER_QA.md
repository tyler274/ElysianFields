# G141.25 Deck Import & Collection Manager QA

Crates:
- `crates/ef-decklist-import` (`tests/g141_deck_import_builder_qa.rs`)
- `crates/ef-deck-collection-manager` (`tests/g141_deck_collection_qa.rs`)

## Verified Invariants

### `ef-decklist-import`
1. **5-format round-trip & determinism**: `MoxfieldText`, `ArchidektText`, `MtgoText`, `MtgaText`, and `EdhrecText` export deterministically and reimport with exact card-count conservation and stable digests. CRLF line endings and UTF-8 BOM prefixes parse cleanly.
2. **Partner & color-identity pairing**: Validates empty command zone, solo, `Partner`, reciprocal `PartnerWith`, mismatched `PartnerWith`, and `>2` command-zone entries; checks 5-bit WUBRG union containment across commanders, mainboard, and sideboard.
3. **Gem-tag comment round-trip**: `CardGemTagMetadata::to_comment_tag` sanitizes `|`, `\n`, and `\r`, clamps socket counts to `MAX_GEM_SOCKETS` (`6`), and rejects bogus tier slugs and unknown keys on parse.
4. **Malformed / oversized / BiDi / pre-audit guards**: Empty/whitespace/BOM inputs fail closed; `MAX_IMPORT_BYTES` (`128 KiB`), `MAX_IMPORT_LINES` (`1_024`), negative quantities, quantities `> MAX_LINE_QUANTITY` (`100`), truncated quantity-only lines, and invalid color-identity masks (`> 0x1f`) fail closed. BiDi `U+202E` does not panic. `preaudit_commander_import` folds case-insensitive duplicates and flags singleton violations.

### `ef-deck-collection-manager`
1. **Duplicate protection & wildcard conservation**: Excess copies cap at `CONSTRUCTED_PLAYSET_CAP` (`4`) and credit saturating vault progress. Insufficient balances and `COMMANDER_SINGLETON_CAP` (`1`) fail closed without mutating balances. Valid crafts conserve total wildcard balances strictly.
2. **Search filter bounds**: `validate_search_filter` rejects `min_mv > max_mv`, `max_mv > MAX_FILTER_MANA_VALUE` (`20`), `allowed_ci_mask > 0x1f`, empty or oversized set codes (`> 8`), and non-ASCII-alphanumeric set codes. `filter_collection_records` filters off-color cards and returns sorted deduplicated IDs.
3. **Starter vault, permanent designs, and raid checkout**: `StarterVault` registration is idempotent on case-folded IDs and `attempt_remove_starter` always fails closed. `PermanentDesignRegistry::learn_design` forces `affects_competitive_stats = false` with no removal API. `LapidaryStashAccount::checkout_raid` banks pending loot on `Succeeded` and forfeits only pending loot on `Failed`/`Betrayed` while keeping starter decks, learned designs, and banked materials intact. `SoulboundStarter` blocks all 6 transfer actions; `check_ante_wager_eligibility` blocks learned designs, soulbound cards, and floor violations. Account FNV-1a digests are deterministic.

## Non-Blocking Observation

1. `ef-decklist-import` defines two separate size/line ceilings: `MAX_RAW_IMPORT_BYTES` (`4 MiB`) / `MAX_RAW_IMPORT_LINES` (`8_192`) in `import_decklist` and `import_universal_decklist`, versus `MAX_IMPORT_BYTES` (`128 KiB`) / `MAX_IMPORT_LINES` (`1_024`) in `validate_raw_decklist_bounds`. Callers validating raw user text before import should invoke `validate_raw_decklist_bounds` explicitly if the tighter ceiling is desired.

## Verification Results

- `cargo fmt -p ef-decklist-import -p ef-deck-collection-manager -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-decklist-import -p ef-deck-collection-manager --all-targets -- -D warnings`: PASS (0 warnings, 1.38s)
- `cargo test -j 2 --offline --locked -p ef-decklist-import -p ef-deck-collection-manager --lib --tests`: PASS (101/101: `ef-decklist-import` 55/55, `ef-deck-collection-manager` 46/46)
- `python3 scripts/check_wall.py`: PASS (3525 file(s) scanned, 0 violations)
