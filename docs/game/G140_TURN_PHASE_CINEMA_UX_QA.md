# G140.184 QA: `ef-turn-phase-cinema-ux`

Clean-room integration QA suite verifying MTG CR 500 turn/phase ordering,
auto-pass skip semantics, kinetic animation duration clamping and
reduced-motion zero-delay overrides, and deterministic showcase digests.

## Test File

- `crates/ef-turn-phase-cinema-ux/tests/g140_turn_phase_cinema_ux_qa_tests.rs`

## Coverage

1. `mtg_turn_phase_order_skip_flags_and_extra_turn_lifo`: verifies all 12 steps
   of `MtgTurnStep12` round-trip indices and project cleanly, full-turn wrap
   advances turn and active seat, `Cleanup` is never skipped even under
   `u16::MAX` masks, `SKIP_COMBAT`/`SKIP_UPKEEP`/`SKIP_DRAW` counts match,
   `new_turn_fsm_state` rejects invalid seat counts/indices, CR 500.7 LIFO
   extra-turn queue enforces `MAX_EXTRA_TURN_QUEUE`, and `turn_transition_digest`
   is deterministic and state-sensitive.
2. `auto_pass_skip_semantics_phase_stops_and_interrupts`: verifies
   `PhaseRailState` default/pinned/F2/F6/FullControl stop semantics, stack
   interrupt handling, cleanup-wrap reset, `evaluate_step_stop` precedence, and
   deterministic 16-hex `plan_fast_forward_timeline` digests.
3. `animation_duration_clamping_reduced_motion_and_showcase_digest`: verifies
   `effective_transition_duration_ms_pure` clamping at `800 ms` and `0 ms`
   under `reduced_motion`, combat duration offset and zero-motion overrides in
   `compute_kinetic_transition`, immediate `BannerQueue` skipping with bounded
   history, and pure-ASCII `showcase_turn_phase_cinema_ux_json()` round-trips.
