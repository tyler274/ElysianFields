# Divergent Roguelike Session Floor, HP, and Curio Bounds

This document summarizes the deterministic bounds enforced by
`ef_divergent_roguelike_session::roguelike_floor_hp_and_curio_bounds`.

## Invariants

1. **Zero Unsafe & Pure Integer Arithmetic**
   - Module enforces `#![forbid(unsafe_code)]`.
   - Pure integer arithmetic only (zero floats, zero `HashMap`/`HashSet`,
     zero `std::time`, zero randomness).
   - Compatible with `wasm32-unknown-unknown` under default features.

2. **Monotonic Floor Progression Bounds**
   - Reuses `ACT_COUNT`, `MIN_REGULAR_FLOORS`, `DEFAULT_REGULAR_FLOORS`, and
     `MAX_REGULAR_FLOORS` from `star_map`.
   - `advance_run_floor_pure` enforces `1 <= clamped_current <= next <= eff_max`.
   - `validate_floor_step_pure` permits only single-step or same-floor forward
     transitions inside `[1, eff_max]`.

3. **Player HP Conservation & Zero-Max-HP Guard**
   - Reuses `DEFAULT_STARTING_HP` from `session`.
   - `validate_player_hp_state_pure` and `apply_hp_delta_pure` fail closed when
     `max_hp <= 0` or `max_hp > MAX_ALLOWED_PLAYER_HP` and clamp `hp` strictly
     into `[0, max_hp]`.

4. **Bounded Curio Inventory Cap**
   - `clamp_curio_cap_pure` clamps capacities into `[1, 64]` (default `16`).
   - `grant_curios_bounded_pure` guarantees `count_after <= cap` and
     `granted + rejected == add_count`.
   - `try_insert_unique_curio` uses a deterministic `BTreeSet` to reject empty,
     duplicate, and over-capacity curio insertions.

5. **Formal Verification Hooks**
   - Includes two unconditional zero-escape `#[cfg(kani)]` harnesses:
     - `kani_floor_progression_and_curio_cap_bounded`
     - `kani_player_hp_conservation_and_zero_max_guard`
