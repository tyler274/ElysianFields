# Wave G141 Live Settings & Cross-Platform Perf HUD QA

Targets: `crates/ef-live-settings` and `crates/ef-crossplatform-perf-hud` (branch `feat/g141-live-settings-perf-hud-qa` off `568fc887`).
Scope: test-only and documentation additions (`#![forbid(unsafe_code)]`, zero `Cargo.toml`/`Cargo.lock` edits, zero runtime code changes).

## Added Test Suites

- `crates/ef-live-settings/tests/g141_live_settings_qa.rs` (4 tests)
  - `zero_restart_transitions_cover_all_presets_and_hot_reload_flags`: verifies `all_setting_keys().len() == 32`, asserts `requires_app_restart == false` across every pair of built-in `GraphicsPreset` transitions (`Low`, `Medium`, `High`, `Ultra`, `Cinematic`), verifies `plan_dlss5_hot_reload` sets all 5 `CHANGE_FLAG_*` bits with `restart_required == false`, and rejects `style_lock_bps > MAX_HOT_RELOAD_STYLE_LOCK_BPS` (`10_000`) on both `prev` and `next`.
  - `vram_budget_estimation_and_mobile_clamping_hold`: checks `evaluate_dlss5_vram_budget` across all 5 `GpuVramTier` values and `extra_cache_mib` in `[0, 4_096, u32::MAX]`, verifying `MobileWebGpu` clamps `NativeSolariNeuralPt` to `MobileWebGpuNativePbrFallback` and overflow saturates cleanly; verifies `estimate_vram` (`sum_segments() == total_estimated_mb`, finite `usage_ratio`), finite bounded `estimate_fps` (`1.0..=500.0`), and `classify_vram_status` across all 5 `HardwarePreset` profiles via `recommend_settings(&profile, 60)`.
  - `non_finite_sanitization_validation_and_revert_guard`: checks `validate()` rejects `NaN`/`INFINITY`/`NEG_INFINITY`, out-of-range dB/scale/dimensions, and invalid `target_fps`; verifies `.sanitized()` recovers every field cleanly and passes `.validate()`; verifies `DisplayRevertGuard` rejects `NaN` `dt_s` and handles `confirm()`/`acknowledge()`.
  - `settings_envelope_checksum_and_hot_reload_digests_are_deterministic`: verifies byte-identical pure-ASCII `save_to_string()`/`load_from_string()` round-trips, `ChecksumMismatch` on tampered payload, `UnsupportedSchemaVersion` on version mismatch, and deterministic sensitive `hot_reload_snapshot_digest`.

- `crates/ef-crossplatform-perf-hud/tests/g141_perf_hud_qa.rs` (4 tests)
  - `vram_budget_estimation_clamping_and_frametime_verdicts`: verifies `platform_vram_budget_mb_pure`, `estimate_vram_budget_pure` saturation at `u32::MAX` across all 3 `PlatformTarget`s (`usage_pct == 100`, `headroom_mb == 0`, `OverBudget`), monotonic `apply_zero_restart_preset_pure` tiers `0..=3`, and `evaluate_p95_frametime_pure`/`highest_sustainable_fps_target_pure` across `144`/`120`/`60` FPS boundaries and `u64::MAX`.
  - `colorblind_palettes_meet_wcag_aaa_and_non_color_distinction`: verifies all 5 `ColorblindPalette::ALL` palettes produce 6 `ManaColor::ALL` glyphs with unique letters, shapes, and ASCII symbols, valid `#RRGGBB` hex values, and `contrast_ratio_x100 >= WCAG_AAA_MIN_CONTRAST_X100` (`700`); verifies `format_mana_cost_accessible("2WUBRGC")` and `0 ms` reduced-motion summon duration.
  - `zero_restart_hud_transitions_thermal_and_alarm_flags`: verifies Mobile `ThermalState::Serious` downgrade and `THERMAL_THROTTLE_ACTIVE`, Browser WASM `WASM_HEAP_BREACH`/`HIGH_NETWORK_RTT`/`BROWSER_WEBGPU_BUDGET_BREACH`, `GpuArenaTelemetry` leak latch and recovery, and ordered Desktop `FrameProfiler` percentiles across `FRAME_WINDOW_LEN` (`120`) frames.
  - `perf_hud_snapshot_and_showcase_json_are_deterministic`: confirms `showcase_crossplatform_perf_hud()` parity, pure-ASCII serialization, `min_palette_contrast_x100 >= 700`, and lossless byte-identical `CrossPlatformPerfHud::snapshot_json()` round-trip.

## Real Non-Blocking Gaps Observed

1. **`ef-live-settings` maintains two distinct VRAM budget models**:
   - `vram_estimator.rs` uses 9-segment `u64` MB buckets (`HardwarePreset`), while `dlss5_hot_reload_and_vram_budget.rs` uses simplified integer-MiB constants (`GpuVramTier`, `BASE_SCENE_VRAM_MIB = 1_536`, `NEURAL_PT_VRAM_COST_MIB = 3_072`, `RAYTRACED_AUDIO_VRAM_COST_MIB = 256`).
2. **`ef-crossplatform-perf-hud` uses a third simplified VRAM ceiling table**:
   - `vram_estimator_and_frametime_budget_bounds.rs` sets `DESKTOP_VRAM_BUDGET_MB = 8_192`, `WASM_VRAM_BUDGET_MB = 1_024`, and `MOBILE_VRAM_BUDGET_MB = 1_848` (distinct from `ef-live-settings`'s `24_576`/`2_048`/`4_096` total and `10%` headroom figures).

## Verification Results

Commands executed inside `nix develop <flake-dir> -c env CARGO_BUILD_JOBS=2 ...`:

- `cargo fmt -p ef-live-settings -p ef-crossplatform-perf-hud -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-live-settings -p ef-crossplatform-perf-hud --all-targets -- -D warnings`: PASS (0 warnings, `1.09s`)
- `cargo test -j 2 --offline --locked -p ef-live-settings -p ef-crossplatform-perf-hud --lib --tests`: PASS (`68/68`)
  - `ef-live-settings`: `20/20` (`lib`: 0, `bevy_plugin_tests`: 0, `dlss5_hot_reload_and_vram_budget_tests`: 2, `g140_live_settings_audit_tests`: 3, `g140_vram_tier_matrix_tests`: 3, `g141_live_settings_qa`: 4, `live_settings_tests`: 8)
  - `ef-crossplatform-perf-hud`: `48/48` (`lib`: 0, `bevy_plugin_tests`: 0, `g140_crossplatform_perf_hud_audit_tests`: 4, `g140_crossplatform_perf_hud_qa_tests`: 4, `g141_perf_hud_qa`: 4, `perf_hud_tests`: 34, `vram_estimator_and_frametime_budget_bounds_tests`: 2)
