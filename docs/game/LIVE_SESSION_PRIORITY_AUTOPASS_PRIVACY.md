# Live Session Priority, Auto-Pass, and Privacy Coordinator

This document specifies the pure-Rust, `wasm32`-clean coordinator module in
`crates/ef-commander-live-session/src/priority_autopass_privacy_coord.rs`
(zero Bevy dependency, reuses `ef_core::digest::fnv1a_64`).

## 1. 4-Seat Priority & Smart Auto-Pass

- `LiveAutoPassMode`: `SmartAutoPassNoLegalMoves` (default),
  `YieldUntilEndOfTurn`, `HoldFullControl`.
- `evaluate_live_seat_priority` and `LivePriorityCoordinator`:
  - Skips seats strictly when zero legal plays exist and no stack interrupt is
    pending (or when yielding with no stack interrupt).
  - `notify_stack_push(actor_seat)` increments `stack_revision` and sets
    interrupt overrides for all non-actor seats.
  - `begin_new_turn()` clears `YieldUntilEndOfTurn` while preserving
    `HoldFullControl`.
  - Seals each APNAP cycle report with a deterministic 16-hex FNV-1a digest
    via `ef_core::digest::fnv1a_64`.

## 2. Rule-0 Decklist Privacy Guard

`can_inspect_live_decklist(is_owner, is_host_validator, decklists_visible)` and
`project_live_decklist_view` withhold `visible_card_names` (`decklist_redacted: true`)
from non-owners and non-hosts whenever `decklists_visible == false`, exposing
only `total_card_count` and `is_validated_legal`.

## 3. Starter-Deck Safety Across Extractions

`settle_live_extraction_transition` preserves `starter_decks_intact` and
`permanent_designs_count` unconditionally; `pending_raid_shards` bank on
success and forfeit on failure without touching safe banked shards.

## 4. Formal Harnesses (`#[cfg(kani)]`)

Two unconditional (zero assumption-escape) harnesses reside in
`crates/ef-commander-live-session/src/priority_autopass_privacy_coord.rs`:

1. `prove_auto_pass_skips_only_zero_action_non_interrupting_seats`
2. `prove_non_host_cannot_inspect_hidden_decklist`
