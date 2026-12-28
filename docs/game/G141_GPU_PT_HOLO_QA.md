# G141.79 QA Report: GPU Pathtrace Tabletop & Holo Summon Render

## Scope

- Crates inspected and tested:
  - `crates/ef-gpu-pathtrace-tabletop` (`tests/g141_gpu_pt_tabletop_qa.rs`)
  - `crates/ef-gpu-holo-summon-render` (`tests/g141_gpu_holo_render_qa.rs`)
- Zero `Cargo.toml`, `Cargo.lock`, or runtime source edits.

## Verified Invariants

### `ef-gpu-pathtrace-tabletop`

- **ReSTIR M-cap, ray-bounce, and tile-buffer bounds**: `clamp_restir_m_cap`, `clamp_restir_m`, `clamp_ray_bounces`, and `RestirTemporalState::accumulate_temporal` saturate and clamp strictly into configured limits; `align_up_checked_u64` rejects zero alignment and `u64::MAX` overflow; `checked_tile_buffer_bytes` rejects zero/oversized dimensions, out-of-range `bytes_per_pixel`, zero layers, and over-budget allocations while aligning to `TILE_BUFFER_ALIGN_BYTES`.
- **Uniform validation & `glam`-backed reference parity**: `TabletopPathtraceUniforms::validate` and `HosieryOpticsIIUniforms::validate` reject non-finite inputs (`NaN`, `INFINITY`); `render_scene9_cpu_reference` and `render_scene10_cpu_reference` return bit-identical strictly finite output across repeated calls.
- **DLSS 5 neural PT inputs & uniform ABI**: `build_scene11_inputs` produces identical strictly finite G-buffer, `TTB-DVSM` tile, history, and guide arrays across repeated calls; `radiance_uniforms_to_le_bytes` and `recon_uniforms_to_le_bytes` serialize to exact 64-byte layouts preserving `style_lock_bps` and `forbid_spatial_radius_halving == 1`.

### `ef-gpu-holo-summon-render`

- **Pass budget, layer stack, and opacity bounds**: `allocate_holo_pass_budget_pure` conserves `granted_us + deferred_us == pass_cost_us` inside clamped frame budgets; `push_foil_bloom_layers_pure` conserves `granted + rejected == add_layers` inside `[MIN_FOIL_BLOOM_LAYERS, MAX_FOIL_BLOOM_LAYERS]`; `blend_opacity_bps_pure` composes source-over opacity strictly in `0..=10_000` bps.
- **Shader reflection, uniform guards, and deterministic reference**: `validate_scene11_shader` passes cleanly with non-empty entry points and `HOLO_SUMMON_UNIFORM_BYTES == 64`; `HoloSummonUniforms::validate` rejects out-of-range `march_steps` and non-finite floats; `render_scene11_cpu_reference` produces bit-identical strictly finite pixels across repeated calls.

## Gaps Observed

- No blocking bugs were encountered during QA execution.

## Verification

Offline gates executed inside `nix develop`:
- `cargo fmt -p ef-gpu-pathtrace-tabletop -p ef-gpu-holo-summon-render -- --check`
- `cargo clippy -j 2 --offline --locked -p ef-gpu-pathtrace-tabletop -p ef-gpu-holo-summon-render --all-targets -- -D warnings`
- `cargo test -j 2 --offline --locked -p ef-gpu-pathtrace-tabletop -p ef-gpu-holo-summon-render --lib --tests`
- `python3 scripts/check_wall.py`
- Pure-ASCII and clean-room scan over all 3 added files.
