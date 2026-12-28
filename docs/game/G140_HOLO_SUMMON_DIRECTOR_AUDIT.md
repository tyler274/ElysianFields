# G140 Holo Summon Director Audit

## Scope

Audited all source files under `crates/ef-holo-summon-director/src/`:
- `lib.rs`
- `bevy_plugin.rs`
- `budget.rs`
- `camera.rs`
- `director.rs`
- `error.rs`
- `hash.rs`
- `report.rs`
- `summon_choreography_and_camera_bounds.rs`
- `types.rs`

Zero edits were made to `Cargo.toml`, `Cargo.lock`, `assets/rules/`, `hash.rs`, `bevy_plugin.rs`, or `summon_choreography_and_camera_bounds.rs` (both zero-escape `#[cfg(kani)]` harnesses remain intact).

## Findings and Fixes

1. **Whitespace bypass in `BossPhase2Transition::validate` (`src/budget.rs`)**
   - `self.from_form_id == self.to_form_id` compared untrimmed strings, allowing `"boss_phase1"` and `" boss_phase1 "` to pass as distinct forms.
   - Switched to `self.from_form_id.trim() == self.to_form_id.trim()`.

2. **Unsampled cubic `look_at` overflow in `CameraRailSpline::validate` (`src/camera.rs`)**
   - Control keyframes verified finite `look_at` coordinates, but Catmull-Rom interpolation across large finite values (e.g., `+/- f32::MAX / 2.0`) can overflow `look_at` to infinity or `NaN` on interior spline samples.
   - Added dense-sample finiteness checks for `pose.look_at` returning `HoloSummonError::NonFiniteParameter`.

3. **Unchecked board `card_positions` finiteness (`src/director.rs`)**
   - Neither `compile_holo_summon` nor `validate_holo_summon` verified that `card_positions[].position` coordinates were finite, allowing `NaN`/`Inf` positions to pass validation and be hashed into `final_board_digest`.
   - Added `validate_board_finiteness` and invoked it from both `compile_holo_summon` and `validate_holo_summon`.

4. **Saturating keyframe tally (`src/report.rs`)**
   - Switched `total_keyframes += compiled.keyframes.len()` to `saturating_add`.

## Regression Tests

Added `crates/ef-holo-summon-director/tests/g140_holo_summon_director_audit_tests.rs`:
- `boss_phase2_validation_rejects_trimmed_duplicate_form_ids`
- `camera_rail_validate_rejects_catmull_rom_look_at_overflow`
- `compile_and_validate_reject_non_finite_board_card_positions`

## Clean-Room & Safety Checklist

- `#![forbid(unsafe_code)]` enforced at crate root (`src/lib.rs`) and in the new audit test file.
- 100% pure ASCII across all `src/*.rs`, the audit test file, and this report.
- Zero `unsafe`, zero `.unwrap()`, zero `panic!`, zero Kani assumption escapes.
- No new duplicate hash helpers introduced.

## Deferred Notes

- `src/report.rs` retains two documented `# Panics` `.expect()` wrappers (`run_holo_summon_director_showcase` and `run_holo_summon_director_showcase_json`) delegating to `try_run_holo_summon_director_showcase` to preserve their public infallible signatures.
