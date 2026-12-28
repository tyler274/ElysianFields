# Performance Baseline and Fail-Closed JSON Ratchet (`ef-perf-bench-suite`)

Standalone pure-Rust (`#![forbid(unsafe_code)]`, zero-Bevy-direct-dependency,
`wasm32`-clean `--lib`) benchmark harness and fail-closed JSON differential
regression ratchet implemented in `crates/ef-perf-bench-suite/` (`ef-perf-cli`).

## 1. Execution Class & Labeling Rule

Every benchmark report emitted by `ef-perf-cli` carries an explicit
`hardware_class` field:

| `hardware_class` | Description | Valid for GPU FPS Sign-Off? |
| --- | --- | --- |
| `headless-ci` | Pure CPU deterministic simulation, parser, corpus, optics, and groom workloads (no GPU context) | No |
| `software-webgpu` | Emulated/software WebGPU adapter (functional parity only) | No |
| `mobile-soc` | Named mobile SoC with driver version, thermal state, and render scale | Yes |
| `desktop-rt-gpu` | Discrete RT-core GPU with driver version, API, resolution, and upscaler state | Yes |

Measurements from different `hardware_class` values MUST NEVER be mixed,
averaged, or compared. The ratchet rejects any cross-class comparison with
`RatchetError::HardwareClassMismatch`.

## 2. Measured `headless-ci` Baselines (Unoptimized `dev` Profile)

Measured with:

```text
ef-perf-cli run --warmup 3 --iterations 20
```

Environment: `hardware_class = "headless-ci"`,
`device_label = "headless-cpu-deterministic"`, `schema_version = "1.0"`,
Cargo `dev` profile (`opt-level = 0`, workspace debuginfo `line-tables-only`).
These figures are pure CPU latency measurements and are **never** comparable to
GPU frame-time or FPS targets.

| Benchmark | Source Crate | Iters | `p50_ms` | `p95_ms` | `p99_ms` | `max_ms` | `ops_per_sec` | Deterministic Digest |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `draw_odds_query` | `ef-mtg-bot-ai` | 20 | 0.4760 | 0.5002 | 0.5281 | 0.5281 | 2082.64 | `0x58f78e248a2fe8d5` |
| `decklist_import_mtggoldfish` | `ef-decklist-import` | 20 | 2.6091 | 4.0454 | 4.1000 | 4.1000 | 344.73 | `0x3d610e016676ae75` |
| `corpus_verify_all` | `ef-mtg-corpus-verifier` | 20 | 10.0696 | 12.8476 | 12.9495 | 12.9495 | 94.79 | `0x22f6cbf71ec5e8eb` |
| `gemcut_round_brilliant_grade` | `bevy-gemcut-core` | 20 | 11.2131 | 11.8373 | 12.3781 | 12.3781 | 87.91 | `0x1b5acda28b2852e4` |
| `any_hair_groom_and_atlas` | `bevy-any-hair` | 20 | 26.6993 | 28.5283 | 28.5551 | 28.5551 | 37.07 | `0x4f7f42ed3a7ab843` |
| `commander_token_swarm_1024` | `ef-commander-chaos-simulator` | 20 | 11.6168 | 20.2069 | 20.3377 | 20.3377 | 76.82 | `0x7f073921f72c2359` |

Notes on each workload:

1. `draw_odds_query`: 8x repeat of 60-card and 99-card hypergeometric
   `compute_draw_odds_report`, `compute_land_curve_odds`, and
   `compute_remaining_land_curve_odds` queries with quantized micro-unit output
   folding.
2. `decklist_import_mtggoldfish`: 4x repeat of MTGGoldfish parse/export
   round-trip plus `showcase_import_report()` across Moxfield, Archidekt,
   MTGA, EDHREC, TappedOut, and Cockatrice formats.
3. `corpus_verify_all`: full `ef_mtg_corpus_verifier::run_verification(None)`
   spanning all built-in positive and negative corpus fixtures (asserts
   `all_passed == true`).
4. `gemcut_round_brilliant_grade`: `PresetCut::RoundBrilliant` `.asc` parse,
   half-space polyhedron build (`build_gem_mesh`), and deterministic spectral
   raytracing (`MineralKind::Diamond`, `grid_res = 16`, `max_bounces = 12`,
   `spectral_samples = 5`, 4 tilt angles).
5. `any_hair_groom_and_atlas`: end-to-end `build_hair_groom` (scalp ellipsoid
   proxy, center-part layered flow field, master guides, child clumps,
   monotonic LOD0-LOD2 card strips, and `128x128` RGBA8 multi-plane atlas
   bake).
6. `commander_token_swarm_1024`: `run_token_swarm_scenario` with
   `TokenSwarmConfig::default()` (1,024+ live tokens, cap 4,096, 64 ticks,
   asserting `all_buckets_conserved == true`).

## 3. JSON Ratchet Schema (`PerfReportV1`)

The schema is strictly timestamp-free and deterministic:

```json
{
  "schema_version": "1.0",
  "hardware_class": "headless-ci",
  "device_label": "headless-cpu-deterministic",
  "metrics": [
    {
      "name": "draw_odds_query",
      "iterations": 20,
      "p50_ms": 0.476746,
      "p95_ms": 0.492086,
      "p99_ms": 0.541606,
      "max_ms": 0.541606,
      "ops_per_sec": 2082.47,
      "deterministic_digest": 6410748882173552853
    }
  ]
}
```

### Fail-Closed Ratchet Rules

`compare_against_baseline(baseline, candidate, max_regression_pct)` fails
closed with a typed `RatchetError` on any of the following conditions:

- malformed JSON input (`JsonParse`),
- negative or non-finite `max_regression_pct` (`InvalidThreshold`),
- `schema_version != "1.0"` on either side (`SchemaMismatch`),
- `baseline.hardware_class != candidate.hardware_class` (`HardwareClassMismatch`),
- empty baseline metrics list (`EmptyBaseline`),
- duplicate metric names on either side (`DuplicateMetric`),
- missing baseline metric in candidate (`MissingMetric`),
- `NaN`, `Inf`, or negative value on `p50_ms`/`p95_ms`/`p99_ms`/`max_ms`/`ops_per_sec` (`InvalidMetricValue`),
- violated percentile ordering `0.0 <= p50 <= p95 <= p99 <= max` or `iterations == 0` (`InvalidPercentileOrder`),
- `deterministic_digest` mismatch for any metric (`DigestMismatch`),
- any `p50_ms`, `p95_ms`, or `p99_ms` delta strictly greater than `max_regression_pct` (`RegressionExceeded`), including `0.0 -> >0.0` transitions.

## 4. CLI Usage (`ef-perf-cli`)

```text
# Run all six benchmarks and print a summary table (or --json)
ef-perf-cli run [--iterations N] [--warmup W] [--hardware-class CLASS] [--device-label LABEL] [--json]

# Record a versioned JSON baseline
ef-perf-cli write-baseline <path> [--iterations N] [--warmup W] [--hardware-class CLASS] [--device-label LABEL]

# Fail-closed differential check against a baseline JSON
ef-perf-cli check-ratchet <baseline> <candidate> [--max-pct P] [--json]
```

## 5. Offline Verification Gates

Executed offline (`CARGO_BUILD_JOBS=2 -j 2`):

- `cargo metadata --offline --locked --format-version 1 > /dev/null`
- `cargo fmt -p ef-perf-bench-suite -- --check`
- `cargo clippy --offline -j 2 -p ef-perf-bench-suite --all-targets -- -D warnings`
- `cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-perf-bench-suite --lib`
- `cargo test --offline -j 2 -p ef-perf-bench-suite -- --nocapture` (1 unit + 6 integration tests passed)
- `python3 scripts/check_wall.py` (2,255 files scanned, 0 violations)

## 6. Security-Invariant Preservation Audit

- **Memory safety**: `#![forbid(unsafe_code)]` enforced on both `src/lib.rs` and
  `src/main.rs`; zero `unsafe` blocks anywhere in the crate.
- **Offline & zero network**: Zero HTTP clients, sockets, or network calls.
  Every benchmark executes purely in memory on deterministic fixtures.
- **Supply-chain isolation**: Zero external crates added to `Cargo.lock` (only
  one internal `[[package]]` stanza for `ef-perf-bench-suite`).
- **Wasm safety**: `src/lib.rs` gates `std::time::Instant` behind
  `#[cfg(not(target_arch = "wasm32"))]` so `--lib` never panics on
  `wasm32-unknown-unknown`. All filesystem I/O is confined to the native CLI
  binary `src/main.rs`.
- **Fail-closed parsing and comparison**: No `unwrap()`/`expect()` on untrusted
  JSON inputs; malformed JSON, non-finite floats (`NaN`/`Inf`), missing keys,
  digest drift, and cross-hardware comparisons all return typed errors and exit
  non-zero.
- **Clean-room & ASCII hygiene**: Pure ASCII across all crate files and this
  document; zero host checkout paths, zero internal issue tracker IDs in
  `crates/`, zero restricted spoiler literals, and zero wall violations.
