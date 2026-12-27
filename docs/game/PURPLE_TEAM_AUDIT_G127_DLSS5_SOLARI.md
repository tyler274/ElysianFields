# Purple-Team Adversarial Audit: G127 DLSS 5 + Solari Neural PT Stack

**Scope**: Strictly read-only adversarial audit of 6 modules (`1,681` total lines)
covering the Bevy `0.20.1` neural render-graph bridge, WGSL compute shaders,
uniform ABI validators, `TTB-DVSM` zero-KV-cache fast-weight adapter, and
dual-TLAS ReSTIR PT style-lock contracts.

## Audited Files

1. `crates/ef-bevy-renderer/src/neural_frontier.rs` (`389` lines)
2. `crates/ef-shader-lab/assets/shaders/dlss5_3d_guided_neural_radiance.wgsl` (`137` lines)
3. `crates/ef-shader-lab/assets/shaders/dlss5_neural_ray_reconstruction.wgsl` (`104` lines)
4. `crates/ef-shader-lab/src/dlss5_neural_pt.rs` (`392` lines)
5. `crates/ef-neural-render-frontier/src/dlss5_semantic_adapter.rs` (`350` lines)
6. `crates/ef-render-pathtrace/src/neural_pt_style_lock.rs` (`309` lines)

## Severity Summary

| Severity | Count | Finding IDs |
| --- | --- | --- |
| Critical | 0 | (none) |
| High | 3 | `PT-G127-01`, `PT-G127-02`, `PT-G127-03` |
| Medium | 5 | `PT-G127-04`, `PT-G127-05`, `PT-G127-06`, `PT-G127-07`, `PT-G127-08` |
| Low | 4 | `PT-G127-09`, `PT-G127-10`, `PT-G127-11`, `PT-G127-12` |
| Info | 2 | `PT-G127-13`, `PT-G127-14` |
| **Total** | **14** | `13 FIXED + 1 PASS`, `0 DEFERRED` |

## Remediation Status Table

| ID | Severity | Status | Notes |
| --- | --- | --- | --- |
| `PT-G127-01` | High | `FIXED` | Unified semantic class IDs to canonical `0..=7` across `ef-render-pathtrace`, `ef-upscaler-framegen-bridge`, `ef-shader-lab`, and `ef-neural-render-frontier`. |
| `PT-G127-02` | High | `FIXED` | Added `is_finite_f32` rejecting `NaN` and `+/-Inf` and clamped floats before `u32(...)` / `i32(round(...))` casts in both WGSL shaders. |
| `PT-G127-03` | High | `FIXED` | Added `arrayLength(...)` bounds checks before storage buffer reads/writes in both WGSL shaders and `<= 16_384` viewport caps in Rust validators. |
| `PT-G127-04` | Medium | `FIXED` | `forbid_spatial_radius_halving == 0u` now outputs explicit `confidence = 0.0` instead of `1.0`. |
| `PT-G127-05` | Medium | `FIXED` | Enforced `num_fast_weight_tiles` multiple-of-8 & cap, `1..=16_384` viewport bounds, and padding vector finiteness; default tile count aligned to `8`. |
| `PT-G127-06` | Medium | `FIXED` | `validate_dlss5_adapter_dispatch` now re-validates `tile_width`, `coefficients.len()`, `byte_len`, and coefficient finiteness/`abs() <= 2.0`. |
| `PT-G127-07` | Medium | `FIXED` | `NeuralFrontierRenderState::from_config` now records `last_error = Some(err.to_string())` and forces `status = NeuralRenderGraphStatus::DeferredPbrFallback` whenever `compute_neural_dispatch_budget(config)` returns `Err(err)`. |
| `PT-G127-08` | Medium | `FIXED` | Canonical `0..=7` IDs unified across all 4 zero-Bevy crates; default `Default = 0` entry aligned consistently. |
| `PT-G127-09` | Low | `FIXED` | Clamped `indirect_est` strictly against `energy_budget` in `dlss5_3d_guided_neural_radiance.wgsl`. |
| `PT-G127-10` | Low | `FIXED` | `validate_dual_tlas_reservoir` now rejects `m_count == 0`, `jacobian_micro == 0`, and `tlas_pair_epoch == 0` when `weight_sum_micro > 0`. |
| `PT-G127-11` | Low | `FIXED` | Added compile-time `core::mem::offset_of!` assertions for `Dlss5NeuralRadianceUniforms`, `Dlss5RayReconUniforms`, and `CompactDualTlasReservoir`. |
| `PT-G127-12` | Low | `FIXED` | Expanded Kani proofs in `dlss5_neural_pt.rs` and `neural_pt_style_lock.rs` to cover rejection branches symbolically (`0` assumption escapes), and added 2 unconditional zero-escape `#[cfg(kani)]` harnesses in `ef-bevy-renderer/src/neural_frontier.rs` (`prove_neural_config_validate_scalar_bounds`, `prove_dispatch_budget_workgroups_bounded`). |
| `PT-G127-13` | Info | `PASS` | Clean-room, safety, determinism, and zero-escape scan clean. |
| `PT-G127-14` | Info | `FIXED` | Added canonical `DLSS5_RADIANCE_SHADER_STEM` (`"dlss5_3d_guided_neural_radiance"`) and `DLSS5_RAY_RECON_SHADER_STEM` (`"dlss5_neural_ray_reconstruction"`), pointed backward-compatible `NEURAL_FRONTIER_SHADER_STEM` to `DLSS5_RADIANCE_SHADER_STEM`, and wired both stems inside `NeuralFrontierNodeDescriptor`. |

---

## High Findings

### `PT-G127-01` (High) - Cross-crate semantic material class ID shift (`0..=6` vs `0..=7`)
- **Locations**:
  - `crates/ef-shader-lab/assets/shaders/dlss5_3d_guided_neural_radiance.wgsl:48-77`
  - `crates/ef-shader-lab/src/dlss5_neural_pt.rs:29-46`
  - `crates/ef-neural-render-frontier/src/dlss5_semantic_adapter.rs:34-46`
  - `crates/ef-render-pathtrace/src/neural_pt_style_lock.rs:58-77`
- **Issue**: Three crates define **8** semantic classes (`0=Default, 1=Skin, 2=Hosiery, 3=Velvet, 4=Satin, 5=ClearVinyl, 6=Gemstone, 7=Foil`), whereas `neural_pt_style_lock.rs` defines **7** classes shifted by `-1` (`0=Skin, 1=Hosiery, ..., 6=Foil`).
- **Minimal Reproducer**: Construct `CompactDualTlasReservoir { semantic_class_id: SemanticMaterialGuideClass::Hosiery.id(), .. }` (`id == 1`). Passing it to `dlss5_3d_guided_neural_radiance.wgsl` hits `if (class_id == 1u)` (Skin subsurface warmth instead of Hosiery sheen). Passing `SEMANTIC_CLASS_FOIL` (`7`) to `SemanticMaterialGuideClass::from_id(7)` returns `None`.
- **Fix**: Add `Default = 0` to `SemanticMaterialGuideClass` (aligning all IDs to `0..=7`: `Skin=1..Foil=7`), or reuse `ef_shader_lab::dlss5_neural_pt::SEMANTIC_CLASS_*` constants across all crates.

### `PT-G127-02` (High) - WGSL `Inf` handling and float-to-integer conversion overflow
- **Locations**:
  - `crates/ef-shader-lab/assets/shaders/dlss5_3d_guided_neural_radiance.wgsl:34-39, 87-92, 117`
  - `crates/ef-shader-lab/assets/shaders/dlss5_neural_ray_reconstruction.wgsl:26-31, 77-78`
- **Issue**:
  1. Guards use `x == x`, which rejects `NaN` but treats `+Inf` / `-Inf` as valid: `clamp(+Inf, 0.0, upper)` silently saturates to `upper` (e.g., `eval_dvsm_tile_modulation` turns `+Inf` fast-weight coefficients into `+2.0` instead of `0.0`).
  2. `u32(max(sample.roughness_class.y, 0.0))` converts arbitrary float to `u32` without checking finiteness or upper bound (`NaN`/`+Inf` conversion is indeterminate in WGSL/backend compilers).
  3. `i32(round(select(0.0, mv.x, mv.x == mv.x)))` overflows `i32` if `mv.x` is `+Inf`, `-Inf`, or `|mv.x| >= 2^31`, producing indeterminate pixel coordinates before `in_bounds`.
- **Minimal Reproducer**: Feed `sample.roughness_class.y = +Inf` or `guide.x = 1e12` (huge motion vector) into the compute pass.
- **Fix**: Add `fn is_finite(x: f32) -> bool { return (x == x) && (abs(x) < 3.402823e38); }` (or clamp to safe range before conversion: `clamp(mv.x, -f32(params.width), f32(params.width))` and `clamp(sample.roughness_class.y, 0.0, 7.0)` prior to `i32(...)` / `u32(...)`).

### `PT-G127-03` (High) - Missing `arrayLength(...)` bounds checks on WGSL storage buffers
- **Locations**:
  - `crates/ef-shader-lab/assets/shaders/dlss5_3d_guided_neural_radiance.wgsl:83-85, 106, 135`
  - `crates/ef-shader-lab/assets/shaders/dlss5_neural_ray_reconstruction.wgsl:34-37, 46-47, 86, 98`
- **Issue**: Both shaders index `gbuffer_guide`, `dvsm_fast_weights`, `radiance_out`, `current_radiance`, `history_radiance`, `guide_signals`, and `recon_out` using `params.width * params.height` or `params.num_fast_weight_tiles` without checking `arrayLength(&buf)`. Additionally, `i32(params.width) - 1` at `dlss5_neural_ray_reconstruction.wgsl:35` wraps negative if `params.width > i32::MAX` (no upper bound is enforced on `width`/`height` in Rust validators).
- **Minimal Reproducer**: Bind a 64-element `dvsm_fast_weights` buffer with `params.num_fast_weight_tiles = 1024`, or bind a smaller `history_radiance` buffer than `width * height`.
- **Fix**: Clamp tile index by `min(max(params.num_fast_weight_tiles, 1u), max(arrayLength(&dvsm_fast_weights), 1u))`, guard pixel reads/writes against `arrayLength(...)`, and cap `width`/`height` to `<= 16_384` in both Rust uniform validators.

---

## Medium Findings

### `PT-G127-04` (Medium) - Silent early-return bypass when `forbid_spatial_radius_halving == 0`
- **Location**: `crates/ef-shader-lab/assets/shaders/dlss5_neural_ray_reconstruction.wgsl:71-74`
- **Issue**: When `params.forbid_spatial_radius_halving == 0u`, the shader shares the `reset_history` early return and emits `vec4<f32>(sharpened, 1.0)` with full confidence `1.0`, masking a policy violation as a normal frame.
- **Fix**: Emit `confidence = 0.0` (or sentinel diagnostic alpha) when policy violation triggers on GPU, while keeping host-side validation fail-closed.

### `PT-G127-05` (Medium) - Incomplete Rust uniform validation (`num_fast_weight_tiles`, padding NaNs, max resolution)
- **Location**: `crates/ef-shader-lab/src/dlss5_neural_pt.rs:188-297`
- **Issue**: `validate_dlss5_radiance_uniforms` only checks `num_fast_weight_tiles == 0` (not `<= 65_536` or multiple-of-8 alignment). Neither validator checks `width <= 16_384`, `height <= 16_384`, nor finiteness of `class_boost_pad` / `jitter_and_pad`.
- **Fix**: Enforce `width/height` in `1..=16_384`, `num_fast_weight_tiles` in `1..=65_536` and divisible by `8`, and `.iter().all(|v| v.is_finite())` on padding vectors.

### `PT-G127-06` (Medium) - `validate_dlss5_adapter_dispatch` trusts deserialized `PackedDvsmFastWeights`
- **Location**: `crates/ef-neural-render-frontier/src/dlss5_semantic_adapter.rs:256-306`
- **Issue**: While `pack_dvsm_fast_weight_tiles` validates coefficients and computes `byte_len`, `validate_dlss5_adapter_dispatch` never checks `packed.coefficients.len() == packed.tile_count`, `packed.byte_len == packed.tile_count * 16`, or coefficient finiteness/`abs() <= 2.0` (exploitable if deserialized via `serde`).
- **Fix**: Re-validate `tile_width == COOP_VEC_TILE_WIDTH`, `coefficients.len() == tile_count`, `byte_len == tile_count * DVSM_FAST_WEIGHT_SLOT_BYTES`, and coefficient finiteness/bounds inside `validate_dlss5_adapter_dispatch`.

### `PT-G127-07` (Medium) - `NeuralFrontierRenderPlugin` accepts invalid initial config without recording `last_error`
- **Location**: `crates/ef-bevy-renderer/src/neural_frontier.rs:256-289, 315-326`
- **Issue**: `NeuralFrontierRenderState::from_config` swallows `compute_neural_dispatch_budget` failure into a fallback budget with `finite_verified: false` while unconditionally setting `last_error: None`. `build()` inserts that unvalidated config directly into main world and `RenderApp`.
- **Fix**: Store `err.to_string()` in `last_error` and force `status = NeuralRenderGraphStatus::DeferredPbrFallback` when `compute_neural_dispatch_budget(config)` returns `Err(err)`.

### `PT-G127-08` (Medium) - Semantic class weight & BPS type drift across crates
- **Locations**:
  - `crates/ef-shader-lab/src/dlss5_neural_pt.rs:26` (`u32` BPS, default `style_lock_bps = 2_500`)
  - `crates/ef-neural-render-frontier/src/dlss5_semantic_adapter.rs:94-156` (`u32` BPS, per-class profiles)
  - `crates/ef-render-pathtrace/src/neural_pt_style_lock.rs:19, 83-94` (`u16` BPS, per-class defaults `6_500..=9_200`)
- **Issue**: Default style-lock strength and material profiles diverge between crates with no single canonical source of truth.
- **Fix**: Consolidate semantic class IDs and default style-lock weights into one shared table once `PT-G127-01` aligns `0..=7`.

---

## Low Findings

### `PT-G127-09` (Low) - `indirect_est` additive boost can exceed `primary + energy_cap`
- **Location**: `crates/ef-shader-lab/assets/shaders/dlss5_3d_guided_neural_radiance.wgsl:129-133`
- **Issue**: `semantic_tint` (up to `1.12`) times `dvsm_mod` (up to `~1.8`) times `bounce_gain * 0.25` (up to `1.0`) allows `indirect_est` to exceed `energy_cap` before final `max_rad` clamp.
- **Fix**: Clamp `indirect_est` to `energy_budget` or document clearly that `energy_cap` bounds albedo budget rather than total bounced radiance.

### `PT-G127-10` (Low) - Degenerate `CompactDualTlasReservoir` fields permitted
- **Location**: `crates/ef-render-pathtrace/src/neural_pt_style_lock.rs:193-219`
- **Issue**: `validate_dual_tlas_reservoir` accepts `m_count == 0`, `jacobian_micro == 0`, or `tlas_pair_epoch == 0` alongside `weight_sum_micro > 0`.
- **Fix**: Reject `weight_sum_micro > 0 && (m_count == 0 || jacobian_micro == 0)` and document whether `tlas_pair_epoch == 0` is reserved as invalid.

### `PT-G127-11` (Low) - Missing explicit field-offset assertions for GPU ABI structs
- **Locations**: `crates/ef-shader-lab/src/dlss5_neural_pt.rs:365-372`, `crates/ef-render-pathtrace/src/neural_pt_style_lock.rs:159-161`
- **Issue**: Total struct size is asserted (`64 B` and `48 B`), but individual field offsets (and `Dlss5GbufferSample` 80-byte stride) are not statically checked against WGSL layout.
- **Fix**: Add `core::mem::offset_of!` assertions (or rely on `naga` layout reflection assertions per field) in unit tests.

### `PT-G127-12` (Low) - Incomplete Kani proof coverage on rejection branches
- **Locations**:
  - `crates/ef-shader-lab/src/dlss5_neural_pt.rs:360-389` (no proof calling `validate_dlss5_radiance_uniforms` / `validate_dlss5_ray_recon_uniforms`)
  - `crates/ef-render-pathtrace/src/neural_pt_style_lock.rs:278-307` (`semantic_class_id`, `weight_sum_micro`, `target_pdf_micro`, and `reserved_flags` are hardcoded to valid constants)
  - `crates/ef-bevy-renderer/src/neural_frontier.rs` (`0` `#[cfg(kani)]` harnesses)
- **Fix**: Parameterize `CompactDualTlasReservoir` rejection branches symbolically in Kani, and add pure scalar bounds proofs for `NeuralFrontierRenderConfig::validate` (zero assumption escapes).

---

## Info Findings

### `PT-G127-13` (Info) - Clean-room, safety, determinism, and Kani escape scan PASS
- Across all `1,681` lines of the 6 audited files: `0` `unsafe` blocks, `0` `HashMap`/`HashSet`, `0` `std::time`/`rand`, `0` assumption-escape primitives, `0` proprietary SDK blobs, and `0` literal gated tokens.

### `PT-G127-14` (Info) - Placeholder shader stem in `neural_frontier.rs`
- **Location**: `crates/ef-bevy-renderer/src/neural_frontier.rs:34`
- **Issue**: `NEURAL_FRONTIER_SHADER_STEM` is `"ttb_dvsm_8dna_hosiery_psr"`, while the validated shaders in `ef-shader-lab` are `"dlss5_3d_guided_neural_radiance"` and `"dlss5_neural_ray_reconstruction"`.
- **Fix**: Wire both validated shader stems explicitly when attaching live `RenderApp` compute pipelines.
