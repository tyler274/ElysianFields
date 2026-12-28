# G140 VFX Timeline Audit

Crate: `crates/ef-vfx-timeline`
Scope: `src/`, `tests/g140_vfx_timeline_audit_tests.rs`, `docs/game/G140_VFX_TIMELINE_AUDIT.md`
Base commit: `49c854dd`

## Findings and Fixes

1. **Choreography validation bounds (`src/timeline.rs`)**:
   - Added `TimelineError::DurationTooLong`, `TimelineError::BlockingPastEnd`, and `TimelineError::ParameterOutOfRange`.
   - Updated `validate_choreography` to reject `total_duration_ms > MAX_VFX_DURATION_MS`, `blocking_duration_ms > total_duration_ms`, `intensity` or `shake_intensity` outside `0.0..=1.0`, and positive `duck_music_db > 0.0`.
2. **NaN-safe shader material clamping (`src/bevy_plugin.rs`)**:
   - Guarded `build_vfx_shader_material` with `intensity.is_finite()` before `.clamp(0.0, 1.0)` so `NaN` falls back to `0.0` instead of poisoning `StandardMaterial` color and emissive values.
   - Note: `bevy_plugin.rs` is feature-gated behind `bevy-plugin` (disabled under default features).
3. **Saturating arithmetic (`src/timeline.rs`)**:
   - Switched `ChoreographyPlayer::step_ms` `next_index` increment and `compile_vfx_choreography_showcase` `object_id` and `total_keyframes` updates to `saturating_add`.
4. **ASCII hygiene (`src/timeline.rs`)**:
   - Replaced non-ASCII multiplication sign in doc comment (`5 x 3 = 15`).
5. **Preserved invariants**:
   - Crate-root `#![forbid(unsafe_code)]`, 100% pure ASCII across all `src/*.rs`, and both unconditional zero-escape `#[cfg(kani)]` harnesses in `src/vfx_keyframe_and_duration_bounds.rs` remain intact.

## Tests Added

`crates/ef-vfx-timeline/tests/g140_vfx_timeline_audit_tests.rs` (4 tests):
- `validate_choreography_rejects_excess_duration_and_blocking_past_end`
- `validate_choreography_rejects_out_of_range_parameters`
- `scale_duration_and_player_handle_u64_max_without_panicking`
- `showcase_labels_are_ascii_and_free_of_gated_tokens`

## Verification

- `cargo fmt -p ef-vfx-timeline -- --check`: PASS
- `cargo clippy -j 2 -p ef-vfx-timeline --lib --tests --offline --locked -- -D warnings`: PASS
- `cargo test -j 2 -p ef-vfx-timeline --lib --tests --offline --locked`: 26 passed, 0 failed (`16` unit, `0` `bevy_plugin_tests`, `4` `g140_vfx_timeline_audit_tests`, `4` `g140_vfx_timeline_qa_tests`, `2` `vfx_keyframe_and_duration_bounds_tests`)
- `python3 scripts/check_wall.py`: 3478 files scanned, 0 violations
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `decklist_visibility_enum=2`, `merge_candidates=0`, `Direct External Deps=0`)
