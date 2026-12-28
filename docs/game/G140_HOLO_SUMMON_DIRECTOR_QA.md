# G140.129 -- Holo Summon Director Choreography, Budget, and Digest QA

Integration QA for `ef-holo-summon-director` verifying integer camera pose clamping,
beat-cue timeline monotonicity and caps, tier cut-in budgets, `0 ms` instant-skip
final-board parity across all tiers and pace modes, and deterministic showcase reports.

## Added Tests

File: `crates/ef-holo-summon-director/tests/g140_holo_summon_director_qa_tests.rs`

1. `camera_clamping_idempotency_and_cutin_budget_contracts`: verifies idempotent
   FOV/distance/pitch clamping across extreme inputs, non-decreasing tier cut-in
   durations within `MAX_CUTIN_MS`, and boundary checks on
   `is_cutin_budget_pair_valid_pure`.
2. `beat_cue_monotonicity_and_choreography_skip_parity`: verifies empty and
   `MAX_BEAT_CUES` equal-timestamp sequences, out-of-order and count-overflow
   rejections, and bit-exact final-board digest parity across all `SummonTier` and
   `PaceMode` combinations (with `0 ms` blocking time on `InstantTacticalSkip`).
3. `showcase_report_all_invariants_and_json_roundtrip_determinism`: verifies
   deterministic repeat `run_holo_summon_director_showcase()` output, all invariant
   flags, and pure-ASCII JSON round-trip.
