# Arena Playable Slice Turn & Legal-Action Bounds

Module: `ef_arena_playable_slice::slice_turn_and_legal_action_bounds`

## Invariants

1. **Playable-slice turn cap clamping (`1..=MAX_SLICE_TURNS`)**:
   - `clamp_slice_turn_cap_pure` idempotently clamps turn caps into `1..=100` (`DEFAULT_SLICE_TURN_CAP = 20`).
   - `validate_slice_turn_pure` rejects turn `0` and any turn above the clamped cap.
2. **Legal-action index bounds (`index < legal_count`)**:
   - `validate_legal_action_index_pure` fails closed on empty menus and out-of-range indices.
3. **Life-total and hand-size sanity clamping**:
   - `clamp_life_total_pure` and `apply_life_delta_clamped_pure` saturate and clamp life into `-100..=1_000`.
   - `clamp_hand_size_pure` and `validate_hand_size_pure` bound hand sizes into `0..=60`.

## Verification

- Integration tests cover turn caps, legal-action bounds, `i32::MIN`/`i32::MAX` life saturation, and hand limits.
- `SLICE_BOUNDS_KANI_HARNESS_COUNT = 2` unconditional zero-escape `#[cfg(kani)]` harnesses verify turn/action bounds and life/hand clamping.
- The module enforces `#![forbid(unsafe_code)]`, pure integer math, zero unordered maps, zero clocks or randomness, and `wasm32-unknown-unknown` compatibility.
