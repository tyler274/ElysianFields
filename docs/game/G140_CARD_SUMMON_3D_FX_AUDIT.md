# G140 Card Summon 3D FX Audit

Scope: `crates/ef-card-summon-3d-fx` (branch `feat/g140-card-summon-3d-fx-audit`, base `701ec44a`).

## Summary

Deep code, arithmetic-safety, bounds, and clean-room audit of all eight source modules under `crates/ef-card-summon-3d-fx/src/`:

- `src/bevy_plugin.rs` (459 lines; gated behind opt-in `bevy-plugin` feature)
- `src/builders.rs` (706 lines after fix)
- `src/choreographer.rs` (767 lines after fix)
- `src/governor.rs` (166 lines)
- `src/keyframes.rs` (591 lines)
- `src/lib.rs` (753 lines)
- `src/summon_timeline_and_fx_cap_bounds.rs` (361 lines; zero-escape `#[cfg(kani)]` harnesses untouched)
- `src/types.rs` (662 lines)

Crate-root `#![forbid(unsafe_code)]` is enabled, all eight `src/*.rs` files contain pure ASCII only, and both zero-escape `#[cfg(kani)]` harnesses in `summon_timeline_and_fx_cap_bounds.rs` remain untouched.

## Findings and Fixes

1. **`i32` overflow in timeline coordinate math (`src/builders.rs`)**:
   - `build_combat_fx_timeline` computed `mid_pos` via `(req.origin_mm + req.target_mm) / 2` and `+ 520` directly in `i32`, which panics on overflow in debug builds and wraps in release for extreme coordinates. Added widening `midpoint_i32(a, b)` using `i64` arithmetic and `.saturating_add(520)` on `y`.
   - `build_summon_timeline` computed `rise_pos.y` and `hover_pos.y` via unchecked `req.target_mm.y + 420` and `+ 180`. Replaced with `.saturating_add(420)` and `.saturating_add(180)`.
2. **Unbounded storm spell allocation and loop (`src/choreographer.rs`)**:
   `submit_storm_spell` passed `storm_count as usize` directly into `Vec::with_capacity(...)` and looped `0..storm_count`. Added `pub const MAX_STORM_BATCH_COUNT: u32 = 1_024` and clamped `eff_storm_count = storm_count.min(MAX_STORM_BATCH_COUNT)` while keeping `peak_storm_count` consistent with emitted outcomes.
3. **Unbounded unclustered token batch loop and `.expect()` panic site (`src/choreographer.rs`)**:
   When `cluster_identical_tokens` is `false`, `submit_token_batch` previously iterated `0..count` up to `u32::MAX` and ended with `last.expect("count >= 1 guaranteed")`. Added `MAX_UNCLUSTERED_TOKEN_BATCH = 256`, capped the iteration count to `count.min(MAX_UNCLUSTERED_TOKEN_BATCH)`, and replaced `.expect(...)` with `last.ok_or(SummonFxError::ZeroTokenCount)`.

## Regression Tests Added

Added `crates/ef-card-summon-3d-fx/tests/g140_card_summon_3d_fx_audit_tests.rs` (`#![forbid(unsafe_code)]`) covering:

- `build_combat_fx_timeline_handles_extreme_i32_coordinates_without_overflow`
- `build_summon_timeline_saturates_extreme_target_y_coordinates`
- `submit_storm_spell_caps_extreme_batch_count`
- `unclustered_token_batch_caps_iterations_without_panic`

## Verification Gates (Offline, Locked)

All commands executed inside `nix develop` with `CARGO_BUILD_JOBS=2` (default features):

- `cargo fmt -p ef-card-summon-3d-fx -- --check`: PASS
- `cargo clippy -j 2 -p ef-card-summon-3d-fx --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 1.60s)
- `cargo test -j 2 -p ef-card-summon-3d-fx --lib --test g140_card_summon_3d_fx_audit_tests --test g140_card_summon_3d_fx_qa_tests --test governor_bounds_tests --test summon_timeline_and_fx_cap_bounds_tests --offline --locked`: PASS (37/37: lib 25, `g140_card_summon_3d_fx_audit_tests` 4, `g140_card_summon_3d_fx_qa_tests` 3, `governor_bounds_tests` 2, `summon_timeline_and_fx_cap_bounds_tests` 3)
- `python3 scripts/check_wall.py`: PASS (3344 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `Direct External Deps=0`, `Merge Candidates=0`)

## Out-of-Scope Notes

- `src/bevy_plugin.rs` (`--features bevy-plugin`) was left unedited and uncompiled for host RAM hygiene. Follow-up note: `build_hologram_material` (lines 163-164) calls `solid_opacity.clamp(0.1, 1.0)` and `burst_intensity.clamp(0.0, 1.0)` without `is_finite()` guards, so `NaN` inputs propagate into `StandardMaterial`.
- `Cargo.toml`, `Cargo.lock`, and rules assets were not modified. No new duplicate hash or PRNG helpers were added.
