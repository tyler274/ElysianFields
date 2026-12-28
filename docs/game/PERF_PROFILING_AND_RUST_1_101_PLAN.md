# Performance Profiling Baseline and Rust 1.99.1 -> 1.101.0 Upgrade Plan

Task: `[G97.4]` (`DAB-1852`)
Active Toolchain Pin: `rustc 1.99.1` (`rust-toolchain.toml` intentionally NOT modified yet so offline `1.99.1` builds stay green)
Cargo Version: `cargo 1.99.0`
Build Profile for Baseline: `dev` (`opt-level = 0` workspace crates, `opt-level = 1` third-party dependencies, `debug = "line-tables-only"`)
Verification Flags: `CARGO_BUILD_JOBS=2`, `-j 2`, `--offline`

## 1. Zero-Allocation Frame Telemetry (`ef-crossplatform-perf-hud`)

Before `[G97.4]`, `FrameProfiler` stored samples in a heap-allocated `VecDeque<FrameSample>` and allocated a temporary `Vec<u64>` inside `percentiles()` on every `CrossPlatformPerfHud::record_frame()` call.

### 1.1 Implemented Changes

- **Fixed-size inline ring buffer** (`crates/ef-crossplatform-perf-hud/src/profiler.rs`):
  - Replaced `VecDeque<FrameSample>` with inline `[FrameSample; FRAME_WINDOW_LEN]` (`FRAME_WINDOW_LEN = 120`).
  - Added incrementally maintained `[u64; FRAME_WINDOW_LEN]` (`sorted_us`) and exact `u128` running sum (`sum_us`).
  - `FrameProfiler::push` updates the ring slot and moves at most `FRAME_WINDOW_LEN` `u64` entries inside a contiguous 960-byte L1-resident slice using `binary_search` / `partition_point` + `copy_within` (zero heap allocations).
  - `FrameProfiler::percentiles` computes exact nearest-rank integer P50/P95/P99, min, max, and average in `O(1)` time with zero heap allocation and zero sorting on read.
  - Custom `Serialize` / `Deserialize` uses a fixed stack buffer so JSON round-tripping stays compact, pure ASCII, order-independent, and zero-alloc even during decode.
  - Logical FIFO `PartialEq` / `Eq` ensures identical sample windows compare equal regardless of ring head rotation.
  - Capacity passed to `FrameProfiler::new(capacity)` is clamped to `1..=FRAME_WINDOW_LEN` to guarantee zero heap allocation.
- **Cache footprint check** (verified by `frame_profiler_cache_footprint_and_alarm_flag_size`):
  - `size_of::<FrameProfiler>() <= 4096` bytes (fits comfortably inside L1 data cache).
  - `size_of::<FrameBudgetAlarmFlags>() == 2` bytes (`u16` packed bitmask).
- **Zero-alloc platform budget alarm flags** (`FrameBudgetAlarmFlags` + `evaluate_alarm_flags`):
  - `FRAME_P95_BREACH` (`1 << 0`)
  - `FRAME_P99_SPIKE` (`1 << 1`)
  - `DESKTOP_RTX_BUDGET_BREACH` (`1 << 2`) -- Desktop Ultra Raytraced (8,333 us / 120 Hz) and High Solari (16,667 us / 60 Hz)
  - `BROWSER_WEBGPU_BUDGET_BREACH` (`1 << 3`) -- Browser WebGPU (16,667 us / 60 Hz)
  - `BROWSER_WEBGL2_BUDGET_BREACH` (`1 << 4`) -- Browser WebGL2 fallback (33,333 us / 30 Hz)
  - `MOBILE_BUDGET_BREACH` (`1 << 5`) -- Mobile Vulkan/Metal (16,667 us / 60 Hz) and ThermalSaver (33,333 us / 30 Hz)
  - `DRAW_CALL_BREACH` (`1 << 6`)
  - `HOLOGRAM_SUMMON_BREACH` (`1 << 7`)
  - `GPU_ARENA_WATERMARK_HIGH` (`1 << 8`)
  - `GPU_ARENA_LEAK_DETECTED` (`1 << 9`)
  - `WASM_HEAP_BREACH` (`1 << 10`)
  - `HIGH_NETWORK_RTT` (`1 << 11`)
  - `THERMAL_THROTTLE_ACTIVE` (`1 << 12`)
- **Invariants preserved**:
  - `#![forbid(unsafe_code)]` across library and test targets (no `unsafe` `GlobalAlloc` test shims).
  - `wasm32-unknown-unknown` clean (`cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-crossplatform-perf-hud` passes).
  - Pure ASCII labels, announcements, and serialized JSON snapshots.
  - Existing public APIs and `PerfHudSnapshot` JSON decoding remain backward compatible (`#[serde(default)]` on `alarm_flags` and `last_alarm_flags`).

## 2. Exact Baseline Benchmark Numbers (`rustc 1.99.1`, `dev` profile)

Source suite: `crates/ef-commander-full-corpus/tests/g97_perf_benchmark_tests.rs` (zero `Cargo.toml` edits).
Command:

```bash
CARGO_BUILD_JOBS=2 cargo test --offline -j 2 -p ef-commander-full-corpus --test g97_perf_benchmark_tests -- --nocapture
```

Measured output (4 passed, 0 failed, wall time `0.13s`):

| Benchmark | Iterations / Scale | Algorithmic Bound | Elapsed (us) | Per-Unit Cost | Throughput | Deterministic Digest / Result |
| --- | --- | --- | ---: | ---: | ---: | --- |
| `1m_token_swarm_step` | `iters=2000` (1,000,000 tokens, 16 clusters) | `O(clusters)` (`ops_per_step=16`, invariant 1K -> 100K -> 1M) | `887` | `443 ns/step` | `2,252,665 steps/sec` | `590cc0d0cb0967e5` |
| `100card_hypergeometric_snapshot` | `snapshots=2000` (`queries=8000`, 4 categories/deck) | `O(min(K,n) - max(0,n-(N-K)) + 1)` (`buckets_per_snapshot=29`, exact `u128` Vandermonde) | `17,818` | `8,909 ns/snapshot` | `448,970 queries/sec` | `bps=[5246, 6074, 7102, 1414]` |
| `cr613_layer_solver` | `iters=1000` (`solves=5000`, `cycles_detected=2000`) | 5 canonical CR 613 cases per iter (Humility/Opalescence both orders, Blood Moon/Urborg both orders, full 7 layers) | `119,399` | `23,879 ns/solve` | `41,876 solves/sec` | `418e1049d01686a6` |
| `4p_commander_sim` | `iters=50` (`pods=1400`, 28 archetypes/suite) | 28 distinct 4p archetype differential runs, 0 divergences | `27,496` | `549 us/suite` | `1,818 suites/sec` | `57fca0b55299488e` |
| `4p_smart_autopass` | `iters=100` | 4-seat priority-window audit, 0 missed responses | `7,000` | `70 us/suite` | `14,285 suites/sec` | `1cfe4238d389e5f2` |
| `4p_replay_codec` | `iters=50` (`json_bytes=15112`) | Byte-exact ASCII JSON encode + decode round-trip | `16,936` | `338 us/roundtrip` | `2,952 roundtrips/sec` | `6f87fe39a4d607ba` |

Additional test verification (`rustc 1.99.1`, `dev` profile):

- `cargo fmt -p ef-crossplatform-perf-hud -p ef-commander-full-corpus --check`: PASS
- `cargo clippy --offline -j 2 -p ef-crossplatform-perf-hud -p ef-commander-full-corpus --all-targets -- -D warnings`: PASS
- `cargo test --offline -j 2 -p ef-crossplatform-perf-hud`: 34 passed, 0 failed (`0.08s`, including 20,000 `record_frame` calls in `hot_path_record_frame_throughput_sanity`)
- `cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-crossplatform-perf-hud`: PASS (`5.50s`)

Note on build profile: baseline numbers above are measured in `dev` profile (`opt-level = 0` for workspace crates). Release-profile (`--release`, ThinLTO, `strip = "symbols"`) measurements should be captured on the same benchmark binary during the Rust `1.101.0` cutover before and after enabling the optimization flags below.

## 3. Rust 1.99.1 -> 1.101.0 Upgrade and Optimization Matrix

This matrix maps Rust `1.101.0` language, library, codegen, and lint capabilities directly to Elysian Fields crates and bottlenecks. Do not flip `rust-toolchain.toml` until offline Nix/CI artifacts for `1.101.0` are cached and the cutover checklist in Section 4 is complete.

| # | Feature / Optimization | Target Crates / Files | Expected Impact | Risk / Gate | Adoption Action After 1.101.0 |
| --- | --- | --- | --- | --- | --- |
| 1 | Never type (`!`) stabilization | `ef-crossplatform-perf-hud`, `ef-commander-tcp-net`, `ef-commander-dedicated-server`, `ef-format-ruleset-engine` | Removes dead fallback branches and unreachable `match` arms on infallible conversions (`Result<T, !>`); cleaner error enums | Low; audit generic `From<!>` / trait impl inference changes in third-party deps (e.g., `serde`, `bevy`) | Replace dummy empty error enums where safe; re-run full clippy `-D warnings` |
| 2 | Core Allocator API (`core::alloc::Allocator`) | `ef-crossplatform-perf-hud`, `ef-commander-full-corpus`, `ef-mtg-rules`, `ef-bevy-rules-ecs` | Enables arena-backed `Vec<T, &BumpArena>` / `Box<T, &Arena>` scratch buffers for CR 613 graph solves and temporary replay decoding without global heap churn | Medium; Bevy/serde ecosystem traits default to `Global` allocator | Keep public APIs on `Global`; adopt explicit arena parameters inside internal solver and replay scratch paths |
| 3 | `aligned_fields_in_packed` | `ef-bevy-renderer`, `ef-solari-lighting`, `ef-commander-tcp-net`, `ef-render-pathtrace` | Safer FFI/GPU uniform buffer (UBO/SSBO) and compact wire-header structs without manual padding arrays or UB unaligned-ref hazards | Low; verify `bytemuck::Pod` / `encase` / `naga` WGSL layout offsets remain byte-identical | Audit `#[repr(packed)]` structs and add compile-time `size_of` / `align_of` / `offset_of!` assertions |
| 4 | `std::sync::SyncView` | `ef-crossplatform-perf-hud`, `ef-commander-dedicated-server`, `ef-replicon-transport` | Low-contention read-side snapshots of telemetry rings, lobby state, and replay cursors across render/net/audio threads | Low-Medium; verify `wasm32-unknown-unknown` fallback behavior without COOP/COEP `SharedArrayBuffer` | Guard multi-thread `SyncView` usage with `#[cfg(not(target_arch = "wasm32"))]` or single-thread WASM wrapper |
| 5 | `#[optimize(speed)]` on hot kernels | `ef-commander-full-corpus` (swarm & hypergeometric), `ef-mtg-full-rules-audit` (CR 613 solver), `ef-crossplatform-perf-hud` (`FrameProfiler::push`), `ef-xmage-log-oracle` | Forces aggressive inlining/loop optimization on small numeric kernels even in mixed-optimization profiles (`dev`/`wasm` size builds) | Low; monitor compile time and binary growth on WASM target | Apply selectively to `step_evaluate`, `binom_u128` / `hypergeom_odds_snapshot`, CR 613 cycle/toposort loops, and `FrameProfiler::push`; re-benchmark against Section 2 |
| 6 | `#[optimize(size)]` on WASM UI cold paths | `ef-bevy-web-app` (`bevy_app.wasm`), `ef-wasm-web-client`, cold HUD/settings/onboarding/tutorial formatters in `ef-arena-bevy-gui` and `ef-crossplatform-perf-hud` (`accessibility.rs` narration formatting) | Targets shrinking the `89M` `bevy_app.wasm` bundle (built on demand by `scripts/build_bevy_wasm.sh` into `crates/ef-wasm-web-client/web/bevy_pkg/`; not committed in git) alongside existing `[profile.release]` `strip = "symbols"` and `lto = "thin"` | Low; avoid applying to hot ECS tick or frame-time paths | Pair with `opt-level = "z"` package overrides for UI-only crates in a dedicated release-size PR; measure raw + gzip/brotli `bevy_app.wasm` delta |
| 7 | `trim-paths = "object"` | Workspace `Cargo.toml` (`[profile.release]`), `.cargo/config.toml`, CI Nix builds | Strips host `/home/...` and `/nix/store/...` build paths from compiled objects; improves reproducibility and shrinks debug/WASM string sections | Low; verify panic backtraces remain readable in local `dev` builds | Enable `trim-paths = "object"` for `release` and WASM builds while leaving `dev` line-tables usable for local debugging |
| 8 | `wasm32` wide-arithmetic (`u128` / `i128` lowering) | `ef-commander-full-corpus` (hypergeometric `u128` binomials, `i128` swarm power), `ef-crossplatform-perf-hud` (`u128` running sum) | Faster LLVM lowering of 128-bit multiply/divide/carry operations on `wasm32-unknown-unknown`, reducing browser frame spikes during deck-odds overlay and swarm turns | Low; verify identical integer outputs between x86_64 and `wasm32` | Run exact Vandermonde + swarm digest checks in Node/wasmtime or headless browser harness after `1.101.0` upgrade |
| 9 | `let_underscore_drop_guard` lint | Entire workspace (especially Bevy plugins, `ef-commander-dedicated-server`, `ef-replicon-transport`, `ef-audio-director`) | Catches accidental immediate drops of lock guards, tracing spans, and frame-scope guards (`let _ = mutex.lock();`) | Low; may surface a handful of intentional ignores requiring explicit `drop(...)` or `_guard` binding | Enable as `warn` first, fix findings cleanly, then promote to `deny` via workspace `[workspace.lints]` |
| 10 | Nix / CI `rust-toolchain.toml` cutover | `rust-toolchain.toml`, `flake.nix`, GitHub Actions workflows, `scripts/build_bevy_wasm.sh` | Atomic toolchain jump across local dev, Nix devShell, and CI with reproducible `wasm-bindgen` lockstep | Medium; offline air-gapped devShell breaks if Nix store does not yet contain `1.101.0` | Execute only via the cutover checklist in Section 4 |

## 4. Nix / CI `rust-toolchain.toml` Cutover Checklist

**Current status: NOT executed yet.** `rust-toolchain.toml` remains pinned to `1.99.1` with components `["rustfmt", "clippy"]` and target `["wasm32-unknown-unknown"]` so offline `1.99.1` builds stay green.

1. **Pre-cache offline toolchain**:
   - Mirror `rustc 1.101.0`, `cargo`, `rustfmt`, `clippy`, and `rust-std` for `x86_64-unknown-linux-gnu` and `wasm32-unknown-unknown` into the Nix store / binary cache before updating the pin.
   - Verify `nix develop` opens offline with `rustc --version` reporting `1.101.0`.
2. **Check `wasm-bindgen` parity**:
   - `scripts/build_bevy_wasm.sh` enforces exact CLI version equality between `wasm-bindgen --version` and `Cargo.lock`.
   - Confirm `wasm-bindgen` CLI and `wasm-opt` work cleanly against `1.101.0` WASM output (including `wide-arithmetic` feature support if enabled).
3. **Update `rust-toolchain.toml` and `flake.nix` in one PR**:
   - Change `channel = "1.99.1"` -> `channel = "1.101.0"`.
   - Update any hardcoded toolchain hashes/pins in `flake.nix` and CI workflow cache keys (include `1.101.0` in cache key suffix to prevent stale artifact mixing).
4. **Workspace lint and compile gate** (always with `CARGO_BUILD_JOBS=2 -j 2`):
   - `cargo fmt --all -- --check`
   - `cargo clippy --offline -j 2 -p ef-crossplatform-perf-hud -p ef-commander-full-corpus --all-targets -- -D warnings`
   - Check for new `never_type` (`!`) and `let_underscore_drop_guard` warnings/errors across workspace crates.
   - `cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-crossplatform-perf-hud`
5. **Benchmark & WASM size delta gate**:
   - Re-run `g97_perf_benchmark_tests -- --nocapture` (both `dev` and `--release` if budget allows) and record side-by-side deltas against Section 2 (`1m_token_swarm_step`, `100card_hypergeometric_snapshot`, `cr613_layer_solver`, `4p_commander_sim`, `4p_smart_autopass`, `4p_replay_codec`).
   - Verify all deterministic FNV-1a digests remain **bit-identical** across `1.99.1` and `1.101.0`:
     - `1m_token_swarm_step`: `590cc0d0cb0967e5`
     - `cr613_layer_solver`: `418e1049d01686a6`
     - `4p_commander_sim`: `57fca0b55299488e`
     - `4p_smart_autopass`: `1cfe4238d389e5f2`
     - `4p_replay_codec`: `6f87fe39a4d607ba`
     - `100card_hypergeometric_snapshot`: `bps=[5246, 6074, 7102, 1414]`
   - Build `bevy_app.wasm` via `scripts/build_bevy_wasm.sh` and record raw, gzip, and brotli byte sizes vs the `89M` baseline before and after `#[optimize(size)]` + `trim-paths = "object"`.
6. **Rollback plan**:
   - Revert the single cutover commit restoring `rust-toolchain.toml` to `1.99.1` and the prior `flake.nix` pin; CI cache keys remain version-isolated so rollback hits warm `1.99.1` caches immediately.

## 5. Profiling Hygiene and Non-Goals

- Never add `unsafe` global allocators to `#![forbid(unsafe_code)]` crates solely for allocation-count tests; rely on inline fixed-size structures, `size_of` bounds, and external allocator profilers when needed.
- Always guard cargo commands with `CARGO_BUILD_JOBS=2` and `-j 2` on memory-constrained hosts.
- Keep all benchmark digests free of wall-clock timestamps (`Instant` / `SystemTime`) so repeated runs produce identical hashes and pure-ASCII logs.
- Keep Commercial narrator fallback UUID `00613a3b-6460-4b4c-81df-13b06418310e` intact and keep strict spoiler-firewall hygiene across all docs and tests.
