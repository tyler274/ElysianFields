# G140.343 Audit and Hardening: `ef-solari-lighting`

Pure-ASCII audit and hardening of `crates/ef-solari-lighting/src/` covering hierarchical 2D envmap CDF bounds, dielectric specular-lobe overflow safety, VRPT ray-budget conservation under extreme finite inputs, dual-TLAS arena lifecycle checks, and source hygiene.

## Findings & Fixes

1. **Pure-ASCII & `unsafe` hygiene (PASS)**: All 9 `src/*.rs` files are 100% pure ASCII with `#![forbid(unsafe_code)]`.
2. **Unchecked dimensions & overflow in `EnvMapCdf2D::sample` / `verify_normalization` (`src/envmap_cdf.rs`, FIXED)**:
   - Previously `verify_normalization` used unchecked `self.width * self.height` and neither `sample` nor `verify_normalization` rejected `width == 0 || height == 0` (nor did `sample` verify slice lengths), permitting integer overflow, underflow (`self.height - 1`), or out-of-bounds panics on malformed/deserialized tables.
   - Added non-zero dimension guards, `checked_mul` overflow checks, and slice-length validation to both methods.
3. **`f32` sum overflow in `specular_lobe_sampling_probability` (`src/policy.rs`, FIXED)**:
   - When both `spec_lum` and `diff_lum` were finite extreme values (`f32::MAX`), `spec_lum + diff_lum` overflowed to `f32::INFINITY`, distorting `energy_prob` to `0.0` instead of `0.5`.
   - Widened the ratio computation to `f64` before casting/clamping back to `f32` `[0.0, 1.0]`.
4. **VRPT extreme finite variance overflow & `NaN` weight guard (`src/vrpt_clusters.rs`, FIXED)**:
   - In `allocate_vrpt_ray_budget`, finite extreme `variance` (`f32::MAX`) overflowed `variance * 4.0` to `f32::INFINITY`, causing `weight_sum = Inf` and `scores[idx] / weight_sum = NaN`.
   - Widened priority scoring to `f64` and clamped finite scores into `[1.0e-4, 1.0e12]` (mapping non-finite results to `1.0e12`), preserving exact proportionality and strict ray-budget conservation.
   - In `score_skinned_cluster_priorities`, guarded `raw_weight = radius / dist` with `is_finite()` before clamping into `[0.05, 4.0]`.
5. **Dual-TLAS lifecycle & policy guardrails verified (PASS)**:
   - `DualTlasArena::new(0)` fails closed with `SolariError::TlasCapacityExceeded`, `audit_soak` verifies zero-leak reclamation and conservation, and `validate_policy` bans `allow_spatial_radius_halving`.

## Files Changed

- `crates/ef-solari-lighting/src/envmap_cdf.rs`: non-zero dim, `checked_mul`, and slice-length checks in `sample` and `verify_normalization`.
- `crates/ef-solari-lighting/src/policy.rs`: `f64` ratio calculation in `specular_lobe_sampling_probability`.
- `crates/ef-solari-lighting/src/vrpt_clusters.rs`: `f64` clamped priority scoring in `allocate_vrpt_ray_budget` and `is_finite()` guard in `score_skinned_cluster_priorities`.
- `crates/ef-solari-lighting/tests/g140_solari_lighting_audit_tests.rs`: 4 regression tests covering malformed/overflowing CDFs, `f32::MAX` specular probability, extreme finite VRPT conservation, and dual-TLAS zero-capacity/soak checks.
- `docs/game/G140_SOLARI_LIGHTING_AUDIT.md`: this report.

## Gate Results (Offline, Locked, `CARGO_BUILD_JOBS=2`)

- `cargo fmt -p ef-solari-lighting -- --check`: PASS
- `cargo clippy -j 2 -p ef-solari-lighting --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 6.95s)
- `cargo test -j 2 -p ef-solari-lighting --lib --test g140_solari_lighting_audit_tests --test g140_solari_lighting_qa_tests --test dlss5_neural_policy_tests --offline --locked`: PASS (38/38: lib 29/29 [0.02s], `dlss5_neural_policy_tests` 2/2 [0.00s], `g140_solari_lighting_audit_tests` 4/4 [0.00s], `g140_solari_lighting_qa_tests` 3/3 [0.00s]; build 24.49s)
- `python3 scripts/check_wall.py`: PASS (`3286 file(s) scanned, 0 violations`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`merge_candidates=0`, `Direct External Deps=0`, `fnv1a_fn=93`, `sha256_fn=17`, `decklist_visibility_enum=2`)
- Clean-room diff scan: PASS (`CLEAN_ROOM_DIFF_OK added_lines=160`)
