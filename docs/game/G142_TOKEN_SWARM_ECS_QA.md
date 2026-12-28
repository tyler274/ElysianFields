# G142 GPU Token-Swarm & Bevy ECS Verifier QA (`DAB-3024`)

Pure-offline QA verification for `crates/ef-gpu-ecs-swarms` and
`crates/ef-ecs-verifier` (test + doc only; zero runtime, `Cargo.toml`,
`Cargo.lock`, or rules edits).

## Test Coverage Added

- `crates/ef-gpu-ecs-swarms/tests/g142_token_swarm_gpu_qa.rs`
  (`#![forbid(unsafe_code)]`, 3 tests):
  - `token_bucket_fold_unfold_remove_and_dispatch_bounds`: checks
    `MAX_TOKENS_PER_BUCKET` (`65_536`) overflow rejections, exact conservation
    across `fold_token_buckets`/`unfold_token_bucket`/`batch_remove_from_bucket`,
    zero-work skip, zero workgroup rejection, `u32::MAX` overflow-safe dispatch
    sizing, and `MAX_COMPACTION_BUCKETS` (`256`) batch cap.
  - `ping_pong_disjointness_conservation_and_non_finite_guards`: checks
    `ping_pong_swap`, overlapping slot rejection, exact
    `live_in == live_out + reclaimed` conservation, slot capacity enforcement,
    non-finite timestep/radius rejections on `SoaTable::step_all`, and 1D
    `DispatchIndirectArgs` alignment (`1_025 -> 17` groups of `64`).
  - `massive_swarm_showcase_and_1200_token_ecs_are_deterministic_and_zero_leak`:
    checks deterministic `run_gpu_ecs_swarm_showcase().report_digest`,
    `peak_tokens >= 1_024`, `peak_vfx_particles >= 2_048`,
    `max_cpu_overhead_bps <= 500`, `48`-byte `FrameStatGpu` record size,
    single shutdown bulk readback, `end_live_bytes == 0`, `leaked_bytes == 0`,
    and `1_200`-token `GpuSubEcs` compaction conservation.
- `crates/ef-ecs-verifier/tests/g142_ecs_verifier_qa.rs`
  (`#![forbid(unsafe_code)]`, 3 tests):
  - `archetype_capacity_generation_and_invariant_accounting_bounds`: checks
    `clamp_archetype_capacity`, capacity rejections, generation exhaustion at
    `u32::MAX` without wrap, and conserved `InvariantCheckAccounting`
    (`passed + failed + skipped == total > 0`) with overflow checks.
  - `schedule_verifier_catches_duplicates_cycles_and_unsynced_hazards`: checks
    duplicate system rejection, dependency cycle detection, marker-only barrier
    residual dirty-read detection, concurrent write-write detection, and sound
    wave-plan remediation.
  - `ecs_verifier_showcase_report_is_deterministic_and_sound`: checks
    deterministic `report_digest`, `all_production_audits_sound`,
    `residual_detector_verified`, and zero remaining dirty markers on both
    modeled schedules.

## Findings

Zero blocking bugs uncovered across either crate.

## Verified Offline Gates

- `cargo fmt -p ef-gpu-ecs-swarms -p ef-ecs-verifier -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-gpu-ecs-swarms -p ef-ecs-verifier --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-gpu-ecs-swarms -p ef-ecs-verifier --lib --tests`: PASS (`71/71`)
  - `ef-ecs-verifier`: `31/31` (`lib` 20, `archetype_and_invariant_bounds_tests` 2, `g140_ecs_verifier_audit_tests` 3, `g140_ecs_verifier_qa_tests` 3, `g142_ecs_verifier_qa` 3)
  - `ef-gpu-ecs-swarms`: `40/40` (`lib` 20, `g140_gpu_ecs_swarms_audit_tests` 4, `g140_gpu_ecs_swarms_qa_tests` 4, `g142_token_swarm_gpu_qa` 3, `massive_token_swarm_compaction_tests` 3, `parallel_ecs_tests` 0, `render_app_gpu_compute` 0, `token_swarm_stress` 6)
- `python3 scripts/check_wall.py`: PASS (`3688 file(s) scanned, 0 violations` prior to adding this doc; re-verified before commit)
