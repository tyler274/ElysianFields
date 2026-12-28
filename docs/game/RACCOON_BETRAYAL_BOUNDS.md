# Raccoon Betrayal Bounty and Truce Timer Bounds

Pure-integer, zero-Bevy module in
`crates/ef-raccoon-betrayal-director/src/betrayal_bounty_and_truce_timer_bounds.rs`.

## Guarantees

1. **Exact bounty pool conservation (`split_bounty_pool_exact_pure`)**:
   - Rejects `recipient_count == 0` or `> MAX_RAID_SEATS` (`4`).
   - Enforces `per_recipient * recipient_count + remainder == pool_total` in
     `u128` with `remainder < recipient_count` (zero mint, loss, or overflow).
2. **Monotonic truce cooldown (`tick_truce_cooldown_pure`)**:
   - Clamps truce duration to `0..=12` turns and counts strictly downward via
     saturating subtraction.
3. **Fail-closed self-betrayal and expired-truce guards**:
   - `validate_betrayal_target_pure` rejects out-of-range seats, self-betrayal
     (`SelfBetrayalForbidden`), and betrayal during an active truce
     (`TruceStillActive`).
   - `validate_truce_protection_pure` fails closed on `0` remaining turns
     (`TruceExpired`).
4. **Kani harnesses (zero assumption-escape primitives)**:
   - `prove_bounty_pool_exact_conservation`
   - `prove_truce_timer_monotonic_and_self_betrayal_blocked`
