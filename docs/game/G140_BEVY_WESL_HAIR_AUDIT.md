# G140.380 Bevy WESL Hair Audit

## Scope

Audited and hardened `crates/bevy-wesl-hair/src/` (6 Rust files, 1544 lines pre-fix):

- `cpu_ref.rs`
- `hair_strand_and_roughness_bounds.rs`
- `lib.rs`
- `plugin.rs`
- `presets.rs`
- `uniforms.rs`

Branch: `feat/g140-bevy-wesl-hair-audit` (base `de591808`). No `Cargo.toml`, `Cargo.lock`, rules files, or `.wesl`/`.wgsl` shader assets were modified (all shader digests preserved).

## Findings and Fixes

1. **`crates/bevy-wesl-hair/src/cpu_ref.rs`**
   - Added `sanitize_finite` and `sanitize_nonneg` helpers.
   - `safe_normalize_or_up`: added `!len_sq.is_finite()` guard so `NaN` or overflowing vectors (`len_sq == inf`) return `[0.0, 1.0, 0.0]` instead of propagating `NaN` via `inf * 0.0`.
   - `smoothstep`, `longitudinal_gaussian`, `shift_tangent`, and `kajiya_kay_lobe`: guarded against non-finite inputs and exponents (returning `0.0` for invalid evaluations).
   - `evaluate_marschner_lobes` and `evaluate_angel_ring`: sanitized `shift_jitter`, `cuticle_tilt_rad`, lobe scales/shifts/exponents, `angel_ring_wrap`, and dot-product inputs so unvalidated/deserialized `HairOpticalConfig` structs stay finite and non-negative.
   - `apply_hair_tone_clamp`: sanitized non-finite RGB channels to `0.0` and non-finite `shoulder` to `1.0`, eliminating `inf / inf -> NaN` in the WebGL2 LDR shoulder formula.

2. **Static Checks**
   - Verified `#![forbid(unsafe_code)]`, 0 non-ASCII bytes across all 6 `src/*.rs` files, zero `.wesl`/`.wgsl` edits, and intact zero-escape `#[cfg(kani)]` harnesses in `hair_strand_and_roughness_bounds.rs`.

## Regression Tests

Added `crates/bevy-wesl-hair/tests/g140_bevy_wesl_hair_audit_tests.rs` (2 tests):

- `cpu_ref_hair_evaluators_stay_finite_on_non_finite_and_extreme_inputs`: exercises `f32::MAX`, `NaN`, `INFINITY`, and `NEG_INFINITY` across `shift_tangent`, `kajiya_kay_lobe`, `longitudinal_gaussian`, `evaluate_marschner_lobes`, and `evaluate_angel_ring`.
- `tone_clamp_sanitizes_non_finite_rgb_and_shoulder_without_nan`: verifies both LDR and HDR branches of `apply_hair_tone_clamp` stay finite and bounded (`[0.0, 1.0]` for LDR) under non-finite and `f32::MAX` inputs.

## Offline Verification Gates

Executed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p bevy-wesl-hair -- --check`: PASS
- `cargo clippy -j 2 -p bevy-wesl-hair --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 3.92s)
- `cargo test -j 2 -p bevy-wesl-hair --lib --test g140_bevy_wesl_hair_audit_tests --test g140_wesl_hair_qa_tests --test hair_strand_and_roughness_bounds_tests --test hair_wesl_tests --offline --locked`: PASS (15/15; build 30.44s)
  - `src/lib.rs` unit tests: 0 passed; 0 failed; 0 ignored (0.00s)
  - `tests/g140_bevy_wesl_hair_audit_tests.rs`: 2 passed; 0 failed; 0 ignored (0.00s)
  - `tests/g140_wesl_hair_qa_tests.rs`: 3 passed; 0 failed; 0 ignored (0.06s)
  - `tests/hair_strand_and_roughness_bounds_tests.rs`: 2 passed; 0 failed; 0 ignored (0.00s)
  - `tests/hair_wesl_tests.rs`: 8 passed; 0 failed; 0 ignored (0.10s)
- `python3 scripts/check_wall.py`: PASS (`3324 file(s) scanned, 0 violations`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `decklist_visibility_enum=2`, `Direct External Deps=0`, `Merge Candidates=0`)
