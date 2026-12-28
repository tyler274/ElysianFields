# G140 Audit Report: `ef-vfx-summon`

## Scope

- Crate: `crates/ef-vfx-summon`
- Branch: `feat/g140-vfx-summon-audit` (off `d9340ca4`)
- Source files audited in full (1,438 lines):
  - `src/audio.rs` (117 lines)
  - `src/lib.rs` (35 lines) - `#![forbid(unsafe_code)]`
  - `src/palette.rs` (85 lines)
  - `src/particle_budget_and_lod_bounds.rs` (453 lines) - 2 zero-escape `#[kani::proof]` harnesses untouched
  - `src/plugin.rs` (363 lines)
  - `src/sequence.rs` (266 lines)
  - `src/shaders.rs` (119 lines)

## Findings and Fixes

1. **Non-finite `f32` propagation in summon burst plugin (`src/plugin.rs`)**
   - `SummonBurstEntity::progress` returned `NaN` when `elapsed_secs` was `NaN` (`f32::NAN.clamp(0.0, 1.0)` preserves `NaN`). Now returns `0.0` for `NaN`/`<= 0.0` and `1.0` for `+Inf`.
   - `spawn_summon_bursts` copied `event.position` verbatim without checking finiteness. Non-finite coordinates now sanitize to `0.0`.
   - `advance_summon_bursts` used `time.delta_secs().max(0.0)`, which preserved `f32::INFINITY`; now guards `raw_dt.is_finite() && raw_dt > 0.0` and uses `saturating_add(1)` for `active_count`.

2. **Tampered `NaN` recovery in `SummonSequence::advance` (`src/sequence.rs`)**
   - When `elapsed_secs` arrived as `NaN` (e.g., via deserialization), `(self.elapsed_secs + dt).clamp(0.0, safe_duration)` stayed `NaN`. Normalized non-finite `elapsed_secs` to `0.0` before advancing.

3. **Checked brace depth accounting (`src/shaders.rs`)**
   - Switched `validate_wgsl_entry` brace depth counter from unchecked `i32` `+= 1` / `-= 1` to `usize` with `checked_add(1)` / `checked_sub(1)`, failing closed with `ShaderValidationError::UnbalancedBraces`.

## Non-Blocking Observations

- All 7 `src/*.rs` files were already 100% pure ASCII with crate-root `#![forbid(unsafe_code)]`, zero gated tokens, and both zero-escape Kani harnesses untouched.
- `BossPhaseAudioDirector::emitted_commands` keeps full history by design for caller inspection/dispatch.

## Regression Tests

- Added `crates/ef-vfx-summon/tests/g140_vfx_summon_audit_tests.rs` (`#![forbid(unsafe_code)]`, pure ASCII) covering:
  - `SummonBurstEntity::progress` on `NaN`/`+Inf` and `SummonBurstEvent` sanitization of non-finite `position`, `radius`, `duration_secs`, and `intensity`.
  - `SummonSequence::advance` recovery from tampered `NaN` `elapsed_secs`.
  - `ShaderAssetCatalog::embedded().validate_catalog()` under checked brace depth accounting.

## Verification

- `cargo fmt -p ef-vfx-summon -- --check`: PASS
- `cargo clippy -j 2 -p ef-vfx-summon --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 1.14s)
- `cargo test -j 2 -p ef-vfx-summon --lib --tests --offline --locked`: PASS (19/19: 0 lib, 3 audit, 3 qa, 2 particle_budget_and_lod_bounds_tests, 11 vfx_and_audio)
- `python3 scripts/check_wall.py`: PASS (3477 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`merge_candidates=0`, `Direct External Deps=0`)
- Clean-room scan (`src/*.rs` + owned files): PASS (`CLEAN_ROOM_DIFF_OK files=5 src_checked=7 escapes=0`)
