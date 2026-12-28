# Rule-0 Admin Banlist Presets, Override Diff, and Ante Exemption

Pure-integer, `wasm32`-clean Rule-0 preset and banlist override diff engine in
`crates/ef-format-ruleset-engine/src/rule0_presets_and_diff.rs`.

## Built-In Admin Presets (`Rule0AdminPreset`)

1. `ClassicCommander` (`40` life, Ante disabled, default `Closed` visibility)
2. `CompetitiveEdh` (`40` life, Ante disabled, default `Open` visibility)
3. `NoBannedListTest` (`40` life, Ante disabled, default banlist empty, `Open` visibility)
4. `AnteEnabledOptIn` (`40` life, `EnabledUnanimousOnly` Ante, `Closed` visibility)
5. `PauperCommander` (`30` life, Ante disabled, pauper rarity restriction, `Closed` visibility)

## Invariants

- **Starter-deck legality floor**: `starter_decks_always_legal == true`; banning any card
  listed in the protected starter-deck card set fails closed with
  `Rule0PresetError::StarterDeckCardBanned`.
- **Starter-deck Ante exemption**: `starter_decks_ante_exempt == true` across all presets.
- **Conflict rejection**: combining `Ban` and `Unban` for the same normalized card name
  fails closed with `Rule0PresetError::ConflictingBanAndUnban`.
- **Order-independent compatibility hash**: canonicalized sorted override diff hashed via
  `ef_commander_live_session::fnv1a_64` (backed by `ef-core`).
- **Decklist privacy compatibility**: respects `DecklistVisibility` overrides (`Closed` vs
  `Open`) and folds effective visibility into the compatibility hash.

## Formal Verification (`#[cfg(kani)]`)

Two unconditional harnesses (zero assumption-escape primitives):

- `verify_ban_unban_conflict_fails_closed`: proves any `Ban` + `Unban` conflict returns
  `Err(_)` and non-conflicting combinations return `Ok(())`.
- `verify_override_hash_order_independent_swap`: proves `order_independent_pair_hash(a, b)`
  equals `order_independent_pair_hash(b, a)` for all `u64` inputs.
