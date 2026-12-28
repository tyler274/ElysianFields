# Recursive Subgame Depth & Stack Bounds

Module: `ef_recursive_subgame_engine::subgame_depth_and_stack_bounds`

## Invariants

1. **Subgame nesting depth clamping (`0..=MAX_SUBGAME_DEPTH`)**:
   - Reuses `types::MAX_SUBGAME_DEPTH` (`4`) and idempotently clamps depth caps via `clamp_subgame_depth_cap_pure`.
   - `push_subgame_depth_pure` fails closed at or beyond the effective cap; `pop_subgame_depth_pure` fails closed at root depth `0`.
2. **Exact enter/exit stack symmetry**:
   - Every successful `push_subgame_depth_pure(depth, cap) -> Ok(next)` is exactly inverted by `pop_subgame_depth_pure(next) -> Ok(depth)`.
   - `SubgameDepthState` preserves `current_depth <= depth_cap <= MAX_SUBGAME_DEPTH` across all transitions.
3. **Card-count partition conservation (`subgame + remaining == total`)**:
   - `partition_cards_pure`, `validate_card_partition_conservation_pure`, and `restore_parent_cards_pure` enforce checked `u32` conservation with zero overflow or card loss.

## Verification

- Integration tests cover full push/pop stack round-trips up to `MAX_SUBGAME_DEPTH`, root underflow rejection, and `u32::MAX` conservation overflow rejection.
- `SUBGAME_BOUNDS_KANI_HARNESS_COUNT = 2` unconditional zero-escape `#[cfg(kani)]` harnesses verify depth symmetry and partition conservation.
- The module enforces `#![forbid(unsafe_code)]`, pure integer math, zero unordered maps, zero clocks or randomness, and `wasm32-unknown-unknown` compatibility.
