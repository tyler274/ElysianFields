# Tabletop Hand-Fan Positioning and Hitbox Bounds

Pure-integer, zero-Bevy default module in
`crates/ef-tabletop-hand-layout/src/hand_fan_overlap_and_hit_bounds.rs`.

## Guarantees

1. **Bounded 1..=60 card fan positioning (`compute_hand_fan_bounds`)**:
   - Rejects `0` cards, `> 60` cards, zero-height viewports, and spans too
     narrow to allocate at least `1 px` per card.
   - Clamps every card body strictly inside `1318x768` desktop and `390x844`
     mobile viewports with zero clipping.
2. **Disjoint non-zero hitbox strips & hover z-lift isolation**:
   - `solve_fan_horizontal_pure` guarantees every card receives a strictly
     positive (`>= 1 px`), pairwise disjoint `[hitbox_left_px, hitbox_right_px)`
     strip.
   - Hovered card receives `HOVER_Z_LIFT_ORDER` (`200`), strictly above every
     resting card (`10..70`), and is lifted vertically with `y_px >= 0`.
   - Reuses `digest::fnv1a_64` for deterministic layout digests.
3. **Kani harnesses (zero assumption-escape primitives)**:
   - `prove_hand_fan_slot_clipped_and_nonzero_hitbox`
   - `prove_hand_fan_hover_z_isolation_and_strict_order`
