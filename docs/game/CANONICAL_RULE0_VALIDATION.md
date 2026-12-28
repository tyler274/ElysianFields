# Canonical Rule-0 Validation: Privacy, Partner CI & Starter Exemption

Module: `crates/ef-mtg-deckbuilder/src/canonical_rule0_validation.rs`

Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32-unknown-unknown`-clean, pure-integer (zero floating-point math), and strictly ASCII. Zero new crate dependencies added.

## 1. Privacy Projection (`DecklistVisibility`)

Reuses the canonical SSOT `crate::rule0::DecklistVisibility`:
- Under `DecklistVisibility::Closed`, `can_read_decklist` permits **only** `DecklistViewerRole::Owner` and `DecklistViewerRole::HostValidator`.
- `Opponent` and `Spectator` receive empty `visible_card_names` and empty `visible_violation_names` (preventing off-color card name leaks even when `ci_violation_count > 0`).

## 2. Partner / Friends-Forever / Background CI Union

`partner_ci_union(primary_mask, secondary_mask)` computes the symmetric 5-bit WUBRG union `(a | b) & WUBRG_CI_MASK`. `is_card_ci_legal(card_mask, union_mask)` verifies exact subset containment.

## 3. Ante Starter-Deck Exemption

`evaluate_ante_starter_exemption` guarantees starter decks are always `wager_exempt = true` with `can_be_lost_in_ante = false`, and `learned_designs_at_risk == 0` unconditionally.

## 4. Formal Kani Harnesses (Zero Escape)

Located in `kani_proofs` inside `canonical_rule0_validation.rs` (no assumption escapes):

1. `kani_closed_decklist_hidden_from_non_owner_non_host`: proves `Opponent` and `Spectator` can never read `Closed` decklists.
2. `kani_partner_ci_union_symmetric_and_monotonic`: proves `partner_ci_union` is symmetric and contains both individual masks.
