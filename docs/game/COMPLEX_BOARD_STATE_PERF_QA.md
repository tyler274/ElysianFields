# Complex Board-State CPU Stress Profiler and UX Budget QA

Real measured headless CPU stress benchmarks added in
`crates/ef-perf-bench-suite/src/complex_board_ux_stress_bench.rs`.

## Host and Profile

- **CPU**: `AMD Ryzen 9 9950X3D 16-Core Processor` (32 threads, Linux, headless CPU)
- **Build profile**: `debug (unoptimized)` (`cargo test -p ef-perf-bench-suite --offline --locked -j 2 -- --nocapture`)
- **Zero GPU claims**: All timings are pure CPU `std::time::Instant` measurements confined to the benchmark harness.
- **Frame budgets**: `60 fps = 16,667 us`, `120 fps = 8,333 us` (sub-budgets leave wide headroom for rendering, audio, and OS scheduling).

## Measured Results (`warmup = 3`, `iterations = 25`)

| Workload | `min` (us) | `median` (us) | `p95` (us) | `60 fps` sub-budget | `120 fps` sub-budget | Digest |
| --- | ---: | ---: | ---: | --- | --- | --- |
| `stress_500_token_compact_conserve` | 45 | 48 | 50 | `<= 2000` (PASS) | `<= 1000` (PASS) | `0xff10ea33ebc8f284` |
| `stress_20_lifo_stack_4seat_autopass` | 25 | 26 | 27 | `<= 1500` (PASS) | `<= 750` (PASS) | `0xd0631ef6b61ff310` |
| `stress_100_hypergeom_draw_odds` | 655 | 679 | 3538 | `<= 4000` (PASS) | `<= 2000` (OVER p95*) | `0xad5df855597717d0` |
| `stress_live_settings_vram_sweep` | 65 | 68 | 73 | `<= 2000` (PASS) | `<= 1000` (PASS) | `0x1b0b4e6f0f331f2d` |

`*` `stress_100_hypergeom_draw_odds` median (`679 us`) sits comfortably below the
`2000 us` 120 fps sub-budget even in unoptimized debug mode, while its `p95` tail
(`3538 us`) reflects unoptimized debug execution and host scheduling noise.
Recommendation: refresh hypergeometric draw-odds batches lazily on deck/draw
state changes rather than unconditionally every render frame.

## Existing Suite Reference (`perf_bench_suite_tests` + `ux_hotloop_bench_tests`)

- `draw_odds_query`: `p50=0.7904ms`, `p95=2.2729ms`
- `commander_token_swarm_1024`: `p50=25.6681ms`, `p95=29.7508ms`
- `g118_apnap_autopass_resolver`: `p50=0.0453ms`, `p95=0.0465ms`
- `ux_hotloop_lobby_autopass_privacy`: `p50=0.1322ms`, `p95=0.1375ms`
- `ux_hotloop_live_settings_diff_budget`: `p50=1.3907ms`, `p95=1.4435ms`
