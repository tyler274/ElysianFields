# G141 QA: VFX Timeline and Summon Choreography

## Scope

Targeted QA integration tests covering `ef-vfx-timeline` and `ef-vfx-summon`
without modifying runtime code or manifests.

## Tests Added

1. `crates/ef-vfx-timeline/tests/g141_vfx_timeline_qa.rs` (2 tests):
   - `all_kinds_and_pace_modes_are_deterministic_and_bounded`: verifies all
     `ChoreographyKind` and `AnimationPaceMode` combinations compile
     deterministically inside `MAX_VFX_DURATION_MS`, pass
     `validate_choreography`, and finish in `0 ms` under
     `InstantTacticalSkip`.
   - `duration_keyframe_and_active_vfx_slot_bounds_fail_closed`: verifies
     `DurationTooLong`, non-monotonic keyframe rejection, `clamp_intensity_bps_pure`,
     `clamp_active_vfx_cap_pure`, and active-VFX slot acquire/release overflow
     and underflow guards.

2. `crates/ef-vfx-summon/tests/g141_vfx_summon_qa.rs` (3 tests):
   - `summon_sequence_sanitizes_non_finite_times_and_stays_deterministic`
   - `particle_budget_pool_conserves_counts_across_lod_and_tier_changes`
   - `shader_asset_catalog_validates_all_builtin_summon_shaders`

## Verification

Executed offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:
- `cargo fmt -p ef-vfx-timeline -p ef-vfx-summon -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-vfx-timeline -p ef-vfx-summon --all-targets -- -D warnings`: PASS
- `cargo test -j 2 --offline --locked -p ef-vfx-timeline -p ef-vfx-summon --lib --tests`: PASS (50/50 total: `ef-vfx-timeline` 28/28, `ef-vfx-summon` 22/22)
- `python3 scripts/check_wall.py`: PASS (3544 files scanned, 0 violations)
