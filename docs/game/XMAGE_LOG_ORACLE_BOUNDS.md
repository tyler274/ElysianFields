# XMage Log Oracle Turn Order & Action Bounds

Module: `ef_xmage_log_oracle::log_turn_order_and_action_bounds`

## Invariants

1. **Monotonic turn-number progression (`next >= prev`, `turn <= MAX_LOG_TURN_CAP`)**:
   - `clamp_turn_cap_pure` idempotently clamps turn ceilings into `1..=MAX_LOG_TURN_CAP` (`500`), with `DEFAULT_LOG_TURN_CAP = 100`.
   - `validate_monotonic_turn_pure` and `validate_turn_sequence` reject backward turn regressions and turns beyond the effective ceiling.
2. **Bounded per-turn action count ceiling**:
   - `clamp_actions_per_turn_cap_pure` clamps action caps into `1..=MAX_ACTIONS_PER_TURN_CAP` (`512`), with `DEFAULT_ACTIONS_PER_TURN_CAP = 64`.
   - `validate_turn_action_count_pure` fails closed on counts exceeding the effective ceiling.
3. **Exact parsed/ignored/error action conservation (`parsed + ignored + error == total`)**:
   - `LogActionAccounting::record_pure` updates counters atomically using checked `u32` arithmetic.
   - `validate_action_conservation_pure` and `LogActionAccounting::is_conserved` reject any mismatch or `u32` overflow.

## Verification

- Integration tests cover turn regressions, ceiling rejection, action-cap bounds, and `u32::MAX` overflow safety.
- `XMAGE_LOG_BOUNDS_KANI_HARNESS_COUNT = 2` unconditional zero-escape `#[cfg(kani)]` harnesses verify turn/action bounds and exact action conservation.
- The module enforces `#![forbid(unsafe_code)]`, pure integer math, zero unordered maps, zero clocks or randomness, and `wasm32-unknown-unknown` compatibility.
