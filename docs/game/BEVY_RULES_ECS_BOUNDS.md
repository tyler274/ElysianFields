# Bevy Rules ECS Layer-Order, SBA, and Trigger-Queue Bounds

Clean-room specification for `crates/ef-bevy-rules-ecs/src/layer_order_and_sba_bounds.rs`.

## Invariants

- **CR 613 layer/sublayer ordering**: maps `layer` in `1..=7` (reusing `ef_layer_dependency_solver::{MIN_CR613_LAYER_INDEX, MAX_CR613_LAYER_INDEX, Layer, cr613_layer_index_of}`) and ASCII sublayer `b'a'..=b'e'` to injective, strictly order-preserving key `layer * 8 + sublayer_rank` inside `8..=60`.
- **SBA iteration cap**: clamps into `1..=1_024` with default aligned to `crate::schedule::MAX_SBA_FIXED_POINT_ITERATIONS` (`32`). `step_sba_iteration_pure` always stays `<= eff_cap` and reports `capped == true` at termination.
- **Trigger-queue depth cap**: clamps into `1..=4_096` (default `256`). `admit_triggers_bounded_pure` enforces `new_depth <= eff_cap`, `admitted + dropped == incoming`, and `min(current_depth, eff_cap) + admitted == new_depth`.
- **Determinism & hygiene**: `#![forbid(unsafe_code)]`, pure integer, zero floats, zero unordered maps, zero wall-clock reads, zero PRNG state, `wasm32`-clean, pure ASCII.

## Formal Harnesses

Two unconditional Kani harnesses with zero assumption-escape primitives (`RULES_ECS_BOUNDS_KANI_HARNESS_COUNT = 2`):

1. `kani_cr613_layer_sublayer_key_strict_order`: proves strict lexicographic order preservation and fail-closed validation across all `(layer, sublayer)` byte pairs.
2. `kani_sba_cap_and_trigger_queue_bounds_conservation`: proves SBA cap closure, step termination bound, trigger-queue cap idempotence, and exact admitted/dropped conservation.
