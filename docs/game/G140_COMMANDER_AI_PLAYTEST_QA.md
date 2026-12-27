# G140 Commander AI Playtest QA

Integration QA suite `crates/ef-commander-ai-playtest/tests/g140_commander_ai_playtest_qa_tests.rs`
validates three contracts strictly through the public API of `ef-commander-ai-playtest`
(`#![forbid(unsafe_code)]`, pure ASCII):

1. **Config validation and zero-limit guards**:
   Confirms `validate_config`, `run_commander_ai_playtest`, `run_commander_ai_pods`,
   `simulate_single_pod`, and `run_playtest_invariants_soak` reject zero pod, match, turn,
   action, or cycle limits fail-closed. (This harness simulates seeded AI pods and validates
   configuration limits rather than accepting external player move inputs.)
2. **Seed reproducibility, fairness conservation, and soak bounds**:
   Verifies identical seeds produce identical `PlaytestFairnessReport` structs while distinct
   seeds diverge in `report_digest`, exact `TOTAL_BASIS_POINTS` (`10_000`) seat win-rate
   conservation, zero hidden-info leaks, `step_autopass_cycle_passes` staying `<= 4`,
   unconditional retention of `StarterDeck` and `LearnedDesign` assets on defeat, and
   repeat equality plus JSON round-tripping for `run_playtest_invariants_soak()`.
3. **Complex pod QA damage, tax, and redaction contracts**:
   Verifies commander tax steps, BPS clamping, lethal commander damage threshold (`21`), and
   repeat determinism with zero redaction leaks in `run_complex_pod_qa_suite()`.
