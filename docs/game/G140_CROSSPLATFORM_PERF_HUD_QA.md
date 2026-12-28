# G140.208 QA Report: `ef-crossplatform-perf-hud`

- **Ticket**: `DAB-2546` (`[G140.208]`)
- **Branch**: `feat/g140-crossplatform-perf-hud-qa` (local commit only; not pushed)
- **Base**: `bfb7800b` (`ef-g63-unified`)
- **Owned Files**:
  - `crates/ef-crossplatform-perf-hud/tests/g140_crossplatform_perf_hud_qa_tests.rs`
  - `docs/game/G140_CROSSPLATFORM_PERF_HUD_QA.md`
- **Source / Cargo / Rules Edits**: None

## Scope & Verification Matrix

| Area | Test | Verified Behavior |
| --- | --- | --- |
| VRAM estimator & frametime budget math | `vram_estimator_and_frametime_budget_overflow_safety` | `platform_vram_budget_mb_pure` matches `8_192 / 1_024 / 1_848` MiB ceilings. `estimate_vram_budget_pure` sums four `u32::MAX` inputs in `u64` without overflow (`usage_pct == 100`, `headroom_mb == 0`, `OverBudget`). Exact `Safe` (`84%`), `Warn` (`85%`), and `OverBudget` (`95%`) boundaries hold on WASM (`1_024` MiB). `apply_zero_restart_preset_pure` clamps quality tiers `>= 3` to Ultra. `evaluate_p95_frametime_pure` and `highest_sustainable_fps_target_pure` handle `u64::MAX` cleanly with exact 60/120/144 FPS boundaries. |
| Platform tier clamping & hysteresis | `platform_tier_negotiation_clamping_and_hysteresis` | Priority ranks remain strictly `Desktop (1) < BrowserWasm (2) < Mobile (3)`. Low-VRAM desktop falls back to `DesktopHighSolari`. Browser WASM clamps declared heap to `<= 256` MB. Mobile clamps `touch_target_dp >= 48` dp even when accessibility requests `12` dp. `FrameProfiler::new` clamps capacity to `1..=120`. `GpuArenaTelemetry` handles `budget_bytes == 0`, `u64::MAX` saturating alloc, underflow-safe free, and leak latch/clear. `AdaptiveQualityController` downgrades within its platform family and never crosses platforms. |
| Integer telemetry & NaN/Inf safety | `integer_telemetry_and_accessibility_finiteness` | `FrameProfiler` computes exact `u128` averages for `u64::MAX` frame samples with zero overflow. `nearest_rank_percentile` clamps `0 -> 1` and `101/usize::MAX -> 100`. The only floating-point API in the default crate (`relative_luminance`) stays strictly finite in `0.0..=1.0`; `compute_wcag_contrast_ratio_x100` is symmetric (`#000000` vs `#FFFFFF` = `Some(2_100)`) and returns `None` on invalid hex. |
| Deterministic snapshot & alarm flags | `deterministic_snapshot_serialization_and_alarm_flags` | Identically driven `CrossPlatformPerfHud` instances emit equal `PerfHudSnapshot` values and byte-identical `snapshot_json()`. `FrameBudgetAlarmFlags` tracks `BROWSER_WEBGPU_BUDGET_BREACH` before thermal downgrade and `BROWSER_WEBGL2_BUDGET_BREACH` after thermal downgrade alongside draw-call, hologram, arena watermark, leak, WASM heap, RTT, and thermal alarms; `from_bits_truncate(u16::MAX)` clears reserved bits above bit 12. `showcase_crossplatform_perf_hud()` is deterministic and clears `WCAG_AAA_MIN_CONTRAST_X100`. |

## Observed Scope Notes (No `src/` Edits)

- **NaN/Inf representation**: All frame-time, VRAM, arena, percentile, and alarm computations use pure integer arithmetic (`u8`/`u16`/`u32`/`u64`/`u128`), so NaN/Inf are unrepresentable in telemetry math. Only `accessibility::relative_luminance` returns `f64` (bounded finite inputs `0..=255`).
- **Digest surface**: `ef-crossplatform-perf-hud` does not expose a standalone hash digest function. Determinism is verified via exact struct equality and byte-identical `snapshot_json()` output.

## Offline Gate Results

- `cargo fmt -p ef-crossplatform-perf-hud -- --check`: PASS
- `cargo clippy -j 2 -p ef-crossplatform-perf-hud --all-targets --offline --locked -- -D warnings`: PASS
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-crossplatform-perf-hud --offline --locked`: PASS
- `cargo test -j 2 -p ef-crossplatform-perf-hud --offline --locked`: PASS (40/40: `lib` 0, `bevy_plugin_tests` 0, `g140_crossplatform_perf_hud_qa_tests` 4, `perf_hud_tests` 34, `vram_estimator_and_frametime_budget_bounds_tests` 2, doc-tests 0)
- `python3 scripts/check_wall.py`: PASS (3184 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn`: 93, `sha256_fn`: 17, `merge_candidates`: 0, direct external deps: 0)
- Clean-room pure-ASCII & gated-token scan on owned files: PASS (`CLEAN_ROOM_PASS`)
