# Stack LIFO Order, APNAP Triggers & Split-Second Bounds

Module: `crates/ef-stack-trigger-ux/src/lifo_order_and_apnap_trigger_bounds.rs`

Pure-integer, zero-float, zero-`unsafe`, `wasm32`-clean bounds for strict LIFO
stack resolution, 4-seat Commander APNAP trigger sorting, and split-second
locking.

## Guarantees

1. **Strict LIFO Depth Cap & Split-Second Lock**: `BoundedLifoStack` enforces
   `MAX_STACK_DEPTH = 64` and blocks spells/non-mana activated abilities while
   any split-second object occupies the stack (allowing mana abilities and
   special actions without stack growth).
2. **4-Seat APNAP Trigger Ordering**: `sort_triggers_apnap_push_order` and
   `push_apnap_triggers_onto_stack` place the active player on the bottom of
   the stack (resolves last) and furthest non-active players on top (resolve
   first), rejecting duplicate trigger IDs and out-of-range seats.
3. **Deterministic Digest**: Reuses `crate::fnv1a_64` for stack state digests.

## Formal Proof Harnesses

- `proof_apnap_distance_places_active_player_bottom` (zero escapes)
- `proof_split_second_and_depth_cap_fail_closed` (zero escapes)
