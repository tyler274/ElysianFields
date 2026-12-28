# `ef-vrm-stage` Deep Security, Bounds, and Determinism Audit

## Scope

- Crate: `crates/ef-vrm-stage`
- Audited source files: `src/error.rs`, `src/lib.rs`, `src/plugin.rs`, `src/rig.rs`, `src/stage_camera_and_light_bounds.rs`, `src/voicebox.rs`
- Existing formal harnesses preserved untouched: `kani_stage_camera_distance_and_fov_clamping`, `kani_stage_light_cap_and_pool_bounds` (0 `kani::assume` / proof escapes).

## Findings and Fixes

1. **HTTP/CRLF control and whitespace injection in loopback URL validation (`src/voicebox.rs`)**:
   - `VoiceboxEndpoint::parse_loopback` rejected leading/trailing whitespace, backslashes, non-`http://` schemes, userinfo (`@`), non-loopback hosts, and port `0`, but allowed embedded ASCII control characters (including `\r`, `\n`, `\0`, ESC) and internal whitespace inside path/query/fragment components.
   - Fix: reject any URL where `trimmed.chars().any(|c| c.is_control() || c.is_whitespace())`.
2. **Non-finite target poisoning in camera rig (`src/rig.rs`)**:
   - `StageCameraRig::apply_shot` added `target` directly to preset offsets, allowing `NaN` or `+/-Inf` target coordinates to poison `position` and `look_at`.
   - Fix: sanitize each component of `target` with `is_finite()`, falling back to `0.0` per non-finite axis before computing `position` and `look_at`.
3. **Bounds-checked beat indexing and saturating increment (`src/plugin.rs`)**:
   - Replaced the guard + direct slice index in `StageTheaterController::step_beat` with `act.beats.get(self.beat_index).cloned()` and switched `self.beat_index += 1` to `self.beat_index.saturating_add(1)`.

## Non-Blocking Observations

- `StageTheaterController::emitted_voice_requests` retains all emitted requests for the active session. Callers/tests inspect the full history, so no cap was imposed here.
- `crates/ef-vrm-stage` already enforces `#![forbid(unsafe_code)]`, pure ASCII, and zero non-loopback endpoints.

## Verification

- `cargo fmt -p ef-vrm-stage -- --check`: PASS
- `cargo clippy -j 2 -p ef-vrm-stage --lib --tests --offline --locked -- -D warnings`: PASS (19.22s)
- `cargo test -j 2 -p ef-vrm-stage --lib --tests --offline --locked`: PASS (`17/17`: 0 lib, 3 `g140_vrm_stage_audit_tests`, 3 `g140_vrm_stage_qa_tests`, 2 `stage_camera_and_light_bounds_tests`, 9 `vrm_stage_theater`)
- `python3 scripts/check_wall.py`: PASS (`3482` file(s) scanned, `0` violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`merge_candidates=0`, `direct_external_deps=0`)
- Clean-room scan: `CLEAN_ROOM_DIFF_OK files=5 src_checked=6 escapes=0`
