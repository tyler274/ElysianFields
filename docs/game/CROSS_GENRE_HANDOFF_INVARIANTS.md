# Cross-Genre Handoff Invariants

This document specifies the pure-Rust, `wasm32`-clean cross-genre handoff
contract in
`crates/ef-inscryption-genre-bridge/src/cross_genre_handoff_invariants.rs`
(default zero-Bevy features).

## 1. Participating Modes (`HandoffMode`)

- `CommanderPod`: 2-6 player Commander tabletop pod.
- `HsrStoryEncounter`: Chapter-indexed HSR Story Campaign encounter.
- `RoguelikeExtraction`: Risk-bearing extraction raid.
- `LapidaryWorkshop`: Safe permanent GemCAD/Intaglio crafting workshop.

## 2. Preserved Carryover Invariants (`apply_cross_genre_handoff`)

Across every transition:

- **Unloseable starter decks**: `starter_decks_intact` is strictly immutable.
- **Permanent learned designs**: `learned_design_mask` updates strictly via
  bitwise OR (append-only, never decreases).
- **Safe banked stash vs pending loot**: leaving `RoguelikeExtraction` with
  `extraction_failed == true` discards only `pending_raid_shards`; clean
  extraction banks them into `banked_gem_shards`.
- **Rule-0 privacy**: `HandoffPrivacySetting` never changes implicitly on mode
  transition; it updates only when `explicit_admin_privacy_change` is `Some`.
- **Deterministic digest**: `handoff_state_fnv1a` emits a 16-hex-char FNV-1a
  64-bit digest reusing `FNV1A_64_OFFSET_BASIS` and `FNV1A_64_PRIME`.

## 3. Formal Harnesses (`#[cfg(kani)]`)

Two unconditional (zero assumption-escape) harnesses reside in
`crates/ef-inscryption-genre-bridge/src/cross_genre_handoff_invariants.rs`:

1. `prove_transition_preserves_starters_and_designs`: proves no transition can
   reduce starter deck count or learned GemCAD/Intaglio design count.
2. `prove_hidden_decklist_never_flips_open_implicitly`: proves hidden decklist
   privacy flags never flip open implicitly without an explicit admin override.
