# `ef-pvpve-raccoon-mode` Extraction Pool, Betrayal Caps, and Starter-Deck QA

Integration QA report for `crates/ef-pvpve-raccoon-mode/tests/g140_ante_extraction_starter_qa_tests.rs`.

## Scope and Verified Invariants

- **Extraction pool exact conservation**: chained `extract_checked` and `forfeit_checked` transitions preserve `extracted + forfeited + remaining == total` using `u128`-checked accounting, including pools up to `u64::MAX`. Exhausted pools fail closed with `InsufficientRemaining`; corrupted inputs fail closed with `PoolConservationMismatch`.
- **Unconditional starter-deck protection**: `can_forfeit_starter_deck()` and `can_forfeit_deck_item(true)` always return `false`. `forfeit_checked(amount, true)` returns `Err(RaccoonBoundsError::StarterDeckProtected)` for zero, partial, full, over-remaining, and `u64::MAX` amounts, and is checked before pool-state validation so starter decks can never be wagered or lost.
- **Ante-style wager gating**: non-starter items (`can_forfeit_deck_item(false)`) may be forfeited only when the pool is conserved and has sufficient remaining balance. Note that this crate covers the self-contained raid/extraction ledger; external Lapidary extraction and MTG CompRules Ante engines live in separate workspace crates outside `ef-pvpve-raccoon-mode`'s dependency graph.
- **Betrayal cooldown and stack caps**: `clamp_betrayal_cooldown_pure` stays in `[DEFAULT_DOUBLE_BETRAYAL_COOLDOWN_TURNS, MAX_BETRAYAL_COOLDOWN_TURNS]`, `tick_betrayal_cooldown_pure` decrements monotonically and saturates at `0`, `clamp_betrayal_stacks_pure` caps at `MAX_BETRAYAL_STACK_CAP`, and `can_trigger_betrayal_pure` enforces every turn/vault/cooldown/stack boundary.
- **Live raid conservation**: verifies `showcase_pvpve_raccoon_mode()` and an explicit 2-player `RaccoonRaidSession` block Turn-1 betrayal (`BetrayalTooEarly`), block empty-vault betrayal (`VaultEmptyForBetrayal`), and maintain exact fragment and curio-ID conservation across loot deposit, betrayal warning, loyalist `FortifyStash` response, and fracture finalization.
