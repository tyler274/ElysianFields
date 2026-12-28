# G140.122: `ef-deck-collection-manager` QA Verification

## Scope
Integration QA suite in `crates/ef-deck-collection-manager/tests/g140_deck_collection_manager_qa_tests.rs` exercising the public API of `ef-deck-collection-manager` with zero source edits and zero new dependencies.

## Verified Invariants
- **Collection Ownership Caps, Wildcard Conservation, and Filter Bounds**:
  - `apply_copy_with_vault_pure` enforces `CONSTRUCTED_PLAYSET_CAP` (`4`) and `COMMANDER_SINGLETON_CAP` (`1`), routing overflow copies into rarity-scaled vault progress.
  - `craft_with_wildcards` conserves wildcard totals and fails closed without mutating balances on `PlaysetCapExceeded` or `InsufficientWildcards`.
  - `filter_collection_records` applies deterministic case-insensitive set matching and rejects out-of-range WUBRG CI masks, invalid mana-value ranges, over-length set codes, and non-ASCII set codes.
- **Starter-Deck Non-Loss Floor, Sticky Soulbound Provenance, and Vault Immutability**:
  - `CollectionCardProvenance::SoulboundStarter` blocks every transfer action and cannot be downgraded via `set_provenance`.
  - `can_stake_or_trade` protects both soulbound cards and the final legal starter deck (`FloorViolation`), while allowing staking of spare tradable duplicates.
  - `StarterVault::attempt_remove_starter` fails closed with `StarterVaultImmutable`, and `check_ante_wager_eligibility` blocks permanent designs, soulbound starters, and floor-violating wagers.
- **Deck Lifecycle, Determinism, Pure ASCII, and JSON Round-Trip**:
  - Replaying identical deck slot create/tag/favorite/clone/gap-check/delete sequences yields identical `digest()` values and pure-ASCII `to_json()`/`from_json()` round-trips.
  - `showcase_deck_collection_manager()` and `showcase_deck_collection_manager_json()` are deterministic, pure ASCII, non-zero digested, and round-trip cleanly.
