# G140 4-Player Commander Chaos & Permutation QA

Integration QA summary for `crates/ef-commander-chaos-simulator/tests/g140_commander_chaos_qa_tests.rs`.

## Verified Scenarios

1. **Seed determinism & divergence** (`same_seed_produces_identical_outcomes_and_different_seeds_diverge`):
   - Every `ChaosScenario` produces byte-for-byte identical `(PodState, PodResult)` under identical seeds in `TournamentFormat::Commander4p`.
   - Batch runs produce identical `batch_digest` and counters under identical seeds, distinct digests across different seeds, and zero invariant violations.
2. **Turn-cap termination** (`turn_cap_termination_holds_across_seeds_and_bounded_pods`):
   - `BoundedChaosPod` terminates strictly at `turn_cap` with `ChaosTerminationReason::TurnCapReached`, rejects post-termination advances fail-closed, preserves token conservation, and matches replay `digest_u64()`.
   - Full `simulate_chaos_pod` runs across 24 distinct seeds respect `max_turns_per_pod` with zero panics and zero invariant violations.
3. **Seat, life, outcome, & token conservation** (`seat_life_outcome_and_win_rate_conservation_across_permutations`):
   - Initial 4-player seats start at `40` life, `alive = true`, and commander damage threshold `21`.
   - Across 60 permuted 4-player pods and a 120-pod batch, every outcome partitions cleanly (`winner_pods + simultaneous_draw_pods + mandatory_loop_draw_pods + loop_step_cap_pods + turn_cap_pods == total_pods`) and `winner_player_id` is always in `1..=4` when decided.
   - `BoundedChaosPod` preserves `granted + dropped == requested` and `active + destroyed == granted`, and transitions cleanly to `TokenStormCapExceeded` and `SingleSurvivor`.
