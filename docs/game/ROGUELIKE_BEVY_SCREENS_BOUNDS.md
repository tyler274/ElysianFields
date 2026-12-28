# Roguelike Bevy Screens Transition and Depth Bounds

This document summarizes the deterministic bounds enforced by
`ef_roguelike_bevy_screens::screen_transition_and_depth_bounds`.

## Invariants

1. **Zero Unsafe & Pure Integer Arithmetic**
   - Crate and module enforce `#![forbid(unsafe_code)]`.
   - Pure integer arithmetic only (zero floats, zero `HashMap`/`HashSet`,
     zero `std::time`, zero randomness).
   - Compatible with `wasm32-unknown-unknown` under default features (`[]`).

2. **Map-Node Depth Clamping**
   - Reuses `ACT_COUNT` and `MAX_REGULAR_FLOORS` from
     `ef_divergent_roguelike_session`.
   - `clamp_map_depth_pure` and `validate_map_depth_pure` bound map depths
     strictly to `0..=MAX_MAP_DEPTH`.

3. **Fail-Closed Screen Transition Matrix**
   - Reuses `ActiveScreen`.
   - `is_screen_transition_allowed_pure` rejects self-transitions and
     unlisted cross-modal jumps while allowing `StarMap` hub navigation,
     `BlessingDraft <-> ShopRespite`, and `Occurrence -> BlessingDraft`.

4. **Bounded History Back-Stack Symmetry**
   - `clamp_screen_history_cap_pure` clamps back-stack capacities into
     `[1, 64]` (default `16`).
   - `ScreenHistoryStack` preserves exact push/pop symmetry and leaves state
     unchanged on disallowed transitions, full-stack pushes, or empty pops.

5. **Formal Verification Hooks**
   - Includes two unconditional zero-escape `#[cfg(kani)]` harnesses:
     - `kani_map_depth_clamp_and_screen_transition_matrix`
     - `kani_screen_history_cap_and_depth_symmetry`
