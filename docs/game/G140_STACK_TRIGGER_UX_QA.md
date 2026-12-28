# G140.178 QA: `ef-stack-trigger-ux`

Clean-room integration QA suite verifying LIFO stack depth and split-second
bounds, 4-seat APNAP trigger ordering and seat-grouped drag-reorder guards,
auto-pass stack interrupt banner transitions, and deterministic digests.

## Test File

- `crates/ef-stack-trigger-ux/tests/g140_stack_trigger_ux_qa_tests.rs`

## Coverage

1. `lifo_stack_depth_cap_split_second_and_resolution_order`: verifies
   `BoundedLifoStack` pushing to `MAX_STACK_DEPTH`, overflow and empty-pop
   errors, seat range checks, CR 702.61a split-second blocking with mana-ability
   and special-action bypass, lock clearance on pop, `lifo_resolves_order`
   edges, and deterministic/sensitive 16-hex `digest_hex()`.
2. `apnap_trigger_ordering_drag_reorder_and_cross_seat_guards`: verifies
   `sort_triggers_apnap_push_order` and `push_apnap_triggers_onto_stack` across
   non-zero `active_seat`, atomic depth-overflow rejection, duplicate/range
   errors, CR 603.3b seat-grouped `reorder_seat_trigger` bijection and digest
   sensitivity, cross-seat drag rejection, and `TriggerOrderQueue::auto_order_optimal`.
3. `autopass_stack_interrupt_banner_and_deterministic_showcase_digest`:
   verifies `AutoPassInterruptBanner` gating and action transitions,
   `ResolveAllExceptTriggers` / always-yield / phase-turn resets, cyclic
   `next_seat_needing_priority`, bounded `build_lifo_chain_layout` arcs and
   digest, and pure-ASCII `showcase_stack_trigger_ux_json()` round-trips.
