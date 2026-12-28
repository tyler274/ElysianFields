# UX & Core Hot-Loop CPU Microbenchmarks

Module: `crates/ef-perf-bench-suite/src/ux_hotloop_benches.rs`
Tests: `crates/ef-perf-bench-suite/tests/ux_hotloop_bench_tests.rs`

## Execution Environment Notice

All numbers recorded here are **unoptimized `dev` CPU microbenchmarks** tagged
with `HardwareClass::HeadlessCi` and device label
`"dev CPU (headless pure-Rust, zero GPU claims)"`. They MUST NOT be mixed with
or presented as hardware GPU FPS or release-profile frame-time sign-off.

## Covered Workloads & Fail-Closed Budget Caps

| Benchmark | Target Module | Workload | Default `p99_ms` Cap |
| --- | --- | --- | --- |
| `ux_hotloop_card_anatomy_tokens` | `ef-arena-ux::card_anatomy` | 32x3 cards: `tokenize_mana_cost`, `tokenize_inline_text`, `extract_mechanics_from_text`, `build_explainer_stack_bounded`, `build_card_render_spec` | `50.0` ms |
| `ux_hotloop_lobby_autopass_privacy` | `ef-commander-lobby::auto_pass_and_visibility` | 128 APNAP cycles across 4 seats + all 6 `(DecklistPrivacyMode, is_owner)` `decklist_projection_mask` checks | `10.0` ms |
| `ux_hotloop_live_settings_diff_budget` | `ef-live-settings` | 32x5 preset transitions (`validate`, `detect_preset`, `requires_restart`) + 5 `HardwarePreset` VRAM/FPS/auto-tuner estimates + `step_remaining_s` | `25.0` ms |
| `ux_hotloop_procedural_kinetic_weather` | `ef-procedural-card-art::kinetic_and_weather` | `128x64` kinetic slash, halftone, jagged mask + `64x64` rain rivulet, wet cobblestone puddle, and lightning sprite sheet RGBA8 rasters | `150.0` ms |

## Measured `dev CPU` Baseline (5 iterations, 1 warmup)

| Benchmark | `p50_ms` | `p95_ms` | `p99_ms` | `max_ms` | `ops/s` | Deterministic Digest |
| --- | --- | --- | --- | --- | --- | --- |
| `ux_hotloop_card_anatomy_tokens` | `4.5757` | `4.9284` | `4.9284` | `4.9284` | `221.1` | `0xc3e9fb5740e1e925` |
| `ux_hotloop_lobby_autopass_privacy` | `0.1235` | `0.1367` | `0.1367` | `0.1367` | `7900.7` | `0x1bc545f50044b146` |
| `ux_hotloop_live_settings_diff_budget` | `1.4360` | `1.4789` | `1.4789` | `1.4789` | `693.8` | `0xe8276d997a404425` |
| `ux_hotloop_procedural_kinetic_weather` | `12.9002` | `15.6714` | `15.6714` | `15.6714` | `74.4` | `0xab1f13e20bbefd45` |

All four benchmarks produce repeatable FNV-1a 64-bit digests and pass the
default fail-closed `dev CPU` budget caps.
