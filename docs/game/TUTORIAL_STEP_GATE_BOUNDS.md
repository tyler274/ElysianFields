# Tutorial Step-Gate and Skip-All Unlock Bounds

Pure-integer, zero-Bevy module in
`crates/ef-tutorial-campaign-coach/src/step_gate_and_skip_unlock_bounds.rs`.

## Guarantees

1. **Strict monotonic step gating (`try_complete_step_pure`)**:
   - Supports `1..=32` steps backed by a `u32` completion bitmask.
   - Rejects out-of-range steps, duplicate completions, and attempts to jump
     ahead of `current_step` (`PrerequisiteNotMet`).
2. **Hint cooldown throttling (`try_request_hint_pure`)**:
   - Reuses `HintTier` and clamps cooldowns to `500..=60_000` ms.
   - Fails closed with `HintOnCooldown` before cooldown elapses, including on
     clock rollback (`now_ms < last_hint_ms`).
3. **Confirmed skip-all vault preservation (`try_skip_all_tutorial_pure`)**:
   - Requires explicit confirmation (`SkipNotConfirmed` otherwise).
   - Unlocks features while preserving `completed_mask`, `starter_vault_cards`,
     and `starter_vault_intact` unchanged.
   - Reuses `ef_playable_shell::fnv1a_64_digest`.
4. **Kani harnesses (zero assumption-escape primitives)**:
   - `prove_step_gate_strict_monotonic_and_no_prereq_skip`
   - `prove_hint_cooldown_and_skip_all_preserves_vault`
