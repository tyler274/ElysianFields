# Starter Vault, Permanent Gem-Design Registry, and Raid-Satchel Checkout

This document specifies the pure-Rust, `wasm32`-clean persistence primitives in
`crates/ef-deck-collection-manager/src/starter_vault_and_lapidary_stash.rs`
(zero Bevy dependency).

## 1. Unloseable Starter-Deck Vault (`StarterVault`)

- Guarantees every player retains at least `MIN_LEGAL_STARTER_DECK_FLOOR` (`1`)
  intact starter deck after Ante losses, trades, betrayals, or failed
  extractions.
- `attempt_remove_starter` unconditionally fails closed with
  `VaultCheckoutError::StarterVaultImmutable`.

## 2. Permanent Learned Gem-Design Registry (`PermanentDesignRegistry`)

- Tracks `GemCad`, `Intaglio`, `ReverseIntaglio`, and `EssexCrystal`
  blueprints.
- Strictly append-only (no removal API exists) and forces
  `affects_competitive_stats = false` so designs never grant pay-to-win
  constructed stat bonuses.

## 3. Raid-Satchel Pending Loot vs. Banked Stash Checkout

`LapidaryStashAccount::checkout_raid(outcome)`:

- `ExtractionOutcome::Succeeded`: moves every unit from `pending_satchel` into
  `banked_materials`.
- `ExtractionOutcome::Failed` / `ExtractionOutcome::Betrayed`: forfeits ONLY
  `pending_satchel`; `banked_materials`, `starter_vault`, and `design_registry`
  remain completely intact.
- `digest_hex()` seals state with a deterministic 16-hex-char FNV-1a 64-bit
  digest via `ef_core::digest::fnv1a_64`.

## 4. Ante Wager Eligibility Filter

`check_ante_wager_eligibility(provenance, is_learned_design, remaining_starter_decks)`
blocks `SoulboundStarter`, permanently learned designs, and floor violations
(`remaining_starter_decks < 1`), permitting only `EarnedTradable` and
`ForgedVariant` items when the playable floor remains satisfied.

## 5. Formal Harnesses (`#[cfg(kani)]`)

Two unconditional (zero assumption-escape) harnesses reside in
`crates/ef-deck-collection-manager/src/starter_vault_and_lapidary_stash.rs`:

1. `prove_learned_design_count_monotonic`: proves learned design bitmasks and
   counts never decrease across arbitrary raid outcomes.
2. `prove_failed_extraction_preserves_starters_and_banked_stash`: proves
   checkout drains pending loot to zero while preserving starters and banked
   materials unconditionally.
