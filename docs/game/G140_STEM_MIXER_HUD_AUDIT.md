# G140 Audit Report: `ef-stem-mixer-hud`

## Scope

- Crate: `crates/ef-stem-mixer-hud`
- Branch: `feat/g140-stem-mixer-hud-audit` (off `b95ab2a4`)
- Source files audited in full (2,337 lines):
  - `src/bevy_plugin.rs` (543 lines)
  - `src/digest.rs` (42 lines) - reuses `ef_core::digest`
  - `src/error.rs` (51 lines)
  - `src/lib.rs` (45 lines) - `#![forbid(unsafe_code)]`
  - `src/licensing.rs` (326 lines)
  - `src/mixer.rs` (540 lines)
  - `src/stem_volume_and_mute_mask_bounds.rs` (167 lines) - 2 zero-escape `#[kani::proof]` harnesses untouched
  - `src/types.rs` (623 lines)

## Findings and Fixes

1. **Missing JSON size bound, `start_permille` validation, and `voice_bindings` key integrity (`src/mixer.rs`, `src/lib.rs`)**
   - Added and re-exported `MAX_MIXER_JSON_BYTES = 1024 * 1024`, rejecting oversized payloads in `StemMixerHud::from_json` before `serde_json::from_str`.
   - `StemMixerHud::validate` checked `depth_permille` and `target_permille` (`<= 1000`) but omitted `start_permille`; added `self.duck.start_permille > 1000`.
   - `StemMixerHud::validate` now verifies each `voice_bindings` map key equals `binding.stem_id`, rejecting tampered key/id mismatches.

2. **Tampered `DuckEngineState` clamping and `i128` interpolation (`src/types.rs`)**
   - Clamped `depth_permille` to `0..=FULL_PERMILLE` and `attenuation_cdb` to `GAIN_MIN_CDB..=0` inside `DuckEngineState::offset_cdb_for`.
   - Clamped interpolated output in `DuckEngineState::advance_ms` to `0..=FULL_PERMILLE` before casting `as u16`.
   - Widened `lerp_i64` intermediate arithmetic to `i128` with `saturating_mul` and explicit `i64` range clamping.

3. **Saturating licensing counter hygiene (`src/licensing.rs`)**
   - Switched counters in `evaluate_licensing` to `saturating_add(1)`.

## Non-Blocking Observations

- All 8 `src/*.rs` files were already 100% pure ASCII with crate-root `#![forbid(unsafe_code)]`, zero gated tokens, and both zero-escape Kani harnesses untouched.
- In `src/bevy_plugin.rs` (`apply_scene_phase_changed`), `ScenePhaseChanged::instant(...)` persistently enables `instant_skip_a11y = true` on the mixer resource; preserved to avoid changing existing plugin behavior contracts.

## Regression Tests

- Added `crates/ef-stem-mixer-hud/tests/g140_stem_mixer_hud_audit_tests.rs` (`#![forbid(unsafe_code)]`, pure ASCII) covering:
  - Oversized JSON payload, `start_permille > 1000`, and mismatched `voice_bindings` key vs `stem_id` rejected by `StemMixerHud::from_json`.
  - Tampered `DuckEngineState` with `depth_permille = 65535` and `attenuation_cdb = i32::MIN` clamped safely in `offset_cdb_for` and `advance_ms`.

## Verification

- `cargo fmt -p ef-stem-mixer-hud -- --check`: PASS
- `cargo clippy -j 2 -p ef-stem-mixer-hud --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 1.08s)
- `cargo test -j 2 -p ef-stem-mixer-hud --lib --tests --offline --locked`: PASS (36/36: 0 lib, 0 bevy_plugin_tests, 2 audit, 3 qa, 29 stem_mixer_hud_tests, 2 stem_volume_and_mute_mask_bounds_tests)
- `python3 scripts/check_wall.py`: PASS (3466 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`merge_candidates=0`, `Direct External Deps=0`)
- Clean-room scan (`src/*.rs` + owned files): PASS (`CLEAN_ROOM_DIFF_OK files=6 src_checked=8 escapes=0`)
