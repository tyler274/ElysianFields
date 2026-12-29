#![forbid(unsafe_code)]

//! Standalone pure-Rust performance benchmark suite and fail-closed JSON
//! differential regression ratchet.
//!
//! Covers twelve deterministic headless CPU workloads:
//! 1. `draw_odds_query` (`ef-mtg-bot-ai` 60-card and 99-card hypergeometric odds)
//! 2. `decklist_import_mtggoldfish` (`ef-decklist-import` multi-format parsing)
//! 3. `corpus_verify_all` (`ef-mtg-corpus-verifier` positive and negative corpus)
//! 4. `gemcut_round_brilliant_grade` (`bevy-gemcut-core` polyhedron and optics)
//! 5. `any_hair_groom_and_atlas` (`bevy-any-hair` guides, LOD cards, and atlas bake)
//! 6. `commander_token_swarm_1024` (`ef-commander-chaos-simulator` token swarm)
//! 7. `g111_bvh_raytrace_2k` (`bevy-raytraced-audio` 2k-tri BVH + box room trace)
//! 8. `g111_binaural_block_256_fdn8` (`bevy-binaural-dsp` 256-sample 16-tap FDN-8 block)
//! 9. `g112_vram_fps_estimator` (`ef-live-settings` VRAM/FPS + auto-tuner across 5 profiles)
//! 10. `g114_procedural_asset_pack` (`ef-procedural-card-art` 52-asset synthesis pack)
//! 11. `g118_card_anatomy_explainer` (`ef-arena-ux` Mana Font tokenizer + explainer stack)
//! 12. `g118_apnap_autopass_resolver` (`ef-commander-lobby` 4p APNAP auto-pass resolver)

pub mod benchmarks;
pub mod complex_board_ux_stress_bench;
pub mod metrics;
pub mod percentile_and_regression_bounds;
pub mod ratchet;
pub mod ux_hotloop_benches;

pub use complex_board_ux_stress_bench::{
    COMPLEX_BOARD_STRESS_NAMES, ComplexBoardStressReport, DEFAULT_STRESS_ITERATIONS,
    DEFAULT_STRESS_WARMUP, FRAME_BUDGET_60FPS_US, FRAME_BUDGET_120FPS_US, StressTimingSample,
    UxSubBudgetUs, run_complex_board_ux_stress_suite, sub_budget_for,
};
pub use percentile_and_regression_bounds::{
    BENCH_FRAME_BUDGET_60FPS_US, BENCH_FRAME_BUDGET_120FPS_US, DEFAULT_MAX_REGRESSION_BPS,
    HARD_MAX_REGRESSION_BPS, PercentileTripleUs, PerfBoundError, REGRESSION_BPS_SCALE,
    check_regression_gate_pure, clamp_regression_threshold_bps_pure,
    normalize_percentile_triple_pure, regression_delta_bps_pure, validate_percentile_triple_pure,
};

pub use benchmarks::{
    BENCH_NAMES, BenchConfig, BenchSuiteError, DEFAULT_BENCH_ITERATIONS, DEFAULT_WARMUP_ITERATIONS,
    MAX_BENCH_ITERATIONS, run_all_benchmarks, run_single_benchmark,
};
pub use metrics::{
    BenchMetric, DigestBuilder, HardwareClass, MetricsError, PerfReportV1, SCHEMA_VERSION,
    compute_metric_from_samples,
};
pub use ratchet::{
    BudgetCap, DEFAULT_MAX_REGRESSION_PCT, MAX_REPORT_JSON_BYTES, MetricDelta, MetricRegression,
    RatchetError, RatchetReport, check_report_budgets, compare_against_baseline,
    compare_json_reports,
};
pub use ux_hotloop_benches::{
    DEFAULT_UX_HOTLOOP_ITERATIONS, DEFAULT_UX_HOTLOOP_WARMUP, UX_HOTLOOP_BENCH_NAMES,
    UX_HOTLOOP_DEVICE_LABEL, UxHotloopConfig, UxHotloopError, default_ux_hotloop_budgets,
    run_ux_hotloop_benchmarks, run_ux_hotloop_with_budgets,
};
