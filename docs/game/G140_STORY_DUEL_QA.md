# G140 Story Duel Script Steps, Checkpoint Seal, and Spoiler Firewall QA

Integration QA suite added at
`crates/ef-story-duel/tests/g140_story_duel_qa_tests.rs` exercising
`ef-story-duel` public APIs under default features and `wasm32`.

## Verified Invariants

1. **Script Step Bounds & Checkpoint Integrity Seal**:
   - Validates `validate_script_step_bounds_pure` (`1..=256` total steps,
     `current_step <= total_steps`) and strict single-step monotonic
     `advance_script_step_pure`.
   - Verifies `save_encounter_checkpoint` / `compute_checkpoint_seal`
     determinism and fail-closed `CheckpointCorrupted` rejection on tampered
     payload fields.
2. **Stelle Canonical Protagonist & Book 1-4B Spoiler Firewall**:
   - Confirms `hss-act-00-doomsday-beast` seats `Stelle` as lead protagonist.
   - Verifies every built-in encounter passes `validate_spoiler_firewall()` with
     zero occurrence of the gated v4.x token (constructed at runtime from hex
     bytes), and checks `check_dialogue_line_allowed` blocks pre-5A restricted
     aliases while unlocking at Book `5`.
3. **Deterministic Pod Turn-Loop Simulation**:
   - Confirms repeated `run_pod_turn_loop` executions return identical
     `PodSimulationReport` results.
