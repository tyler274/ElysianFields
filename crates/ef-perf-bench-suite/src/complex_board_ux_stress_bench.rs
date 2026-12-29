//! Complex board-state CPU stress profiler and UX frame-budget QA harness.
//!
//! All measurements execute strictly on CPU (`std::time::Instant` confined to
//! this benchmark harness, zero GPU claims) and report real `min`, `median`,
//! and `p95` microseconds checked against explicit 60 fps (`16_667 us`) and
//! 120 fps (`8_333 us`) UX sub-allocation budgets.

use std::collections::BTreeMap;
use std::hint::black_box;
use std::time::Instant;

use ef_commander_lobby::{AutoPassPolicy, PriorityPassResolver, SeatLegalActionSummary};
use ef_live_settings::{
    GameSettingsV1, GraphicsPreset, HardwarePreset, HardwareProfile, estimate_fps, estimate_vram,
    recommend_settings,
};
use ef_mtg_bot_ai::{compute_land_curve_odds, compute_remaining_land_curve_odds};
use serde::{Deserialize, Serialize};

use crate::benchmarks::{BenchSuiteError, MAX_BENCH_ITERATIONS};
use crate::metrics::DigestBuilder;

/// Full 60 fps frame period in microseconds (`16.667 ms`).
pub const FRAME_BUDGET_60FPS_US: u64 = 16_667;

/// Full 120 fps frame period in microseconds (`8.333 ms`).
pub const FRAME_BUDGET_120FPS_US: u64 = 8_333;

/// Default unmeasured warmup iterations per workload.
pub const DEFAULT_STRESS_WARMUP: u32 = 3;

/// Default measured iterations per workload.
pub const DEFAULT_STRESS_ITERATIONS: u32 = 25;

/// Canonical names of the four complex board-state CPU stress workloads.
pub const COMPLEX_BOARD_STRESS_NAMES: [&str; 4] = [
    "stress_500_token_compact_conserve",
    "stress_20_lifo_stack_4seat_autopass",
    "stress_100_hypergeom_draw_odds",
    "stress_live_settings_vram_sweep",
];

/// Conservative CPU-side sub-budget ceilings inside a 60 fps / 120 fps frame
/// (strictly leaving headroom for rendering, audio, and OS scheduling).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct UxSubBudgetUs {
    /// Target sub-budget for 60 fps (`16_667 us` total frame).
    pub max_60fps_sub_us: u64,
    /// Target sub-budget for 120 fps (`8_333 us` total frame).
    pub max_120fps_sub_us: u64,
}

/// Measured latency stats for one CPU stress workload (all values in microseconds).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StressTimingSample {
    pub name: String,
    pub iterations: u32,
    pub min_us: u64,
    pub median_us: u64,
    pub p95_us: u64,
    pub budget: UxSubBudgetUs,
    pub within_60fps_budget: bool,
    pub within_120fps_budget: bool,
    pub digest: u64,
}

/// Complete report emitted by [`run_complex_board_ux_stress_suite`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComplexBoardStressReport {
    pub host_label: String,
    pub profile_mode: String,
    pub results: Vec<StressTimingSample>,
    pub all_within_60fps_budget: bool,
    pub all_within_120fps_budget: bool,
    pub all_digests_deterministic: bool,
}

/// Returns the explicit CPU sub-allocation budget for each stress workload.
#[must_use]
pub const fn sub_budget_for(name: &str) -> UxSubBudgetUs {
    let b = name.as_bytes();
    if b.len() >= 10 && b[7] == b'5' {
        // 500-token compaction: 2.0 ms @ 60 fps, 1.0 ms @ 120 fps.
        UxSubBudgetUs {
            max_60fps_sub_us: 2_000,
            max_120fps_sub_us: 1_000,
        }
    } else if b.len() >= 10 && b[7] == b'2' {
        // 20-item LIFO stack + 4-seat autopass: 1.5 ms @ 60 fps, 0.75 ms @ 120 fps.
        UxSubBudgetUs {
            max_60fps_sub_us: 1_500,
            max_120fps_sub_us: 750,
        }
    } else if b.len() >= 10 && b[7] == b'1' {
        // 100 hypergeometric draw-odds queries: 4.0 ms @ 60 fps, 2.0 ms @ 120 fps.
        UxSubBudgetUs {
            max_60fps_sub_us: 4_000,
            max_120fps_sub_us: 2_000,
        }
    } else {
        // Live settings hot-reload + VRAM estimator sweep: 2.0 ms @ 60 fps, 1.0 ms @ 120 fps.
        UxSubBudgetUs {
            max_60fps_sub_us: 2_000,
            max_120fps_sub_us: 1_000,
        }
    }
}

fn percentile_sorted(sorted: &[u64], num: usize, den: usize) -> u64 {
    if sorted.is_empty() || den == 0 {
        return 0;
    }
    let idx_u128 = ((sorted.len() - 1) as u128).saturating_mul(num as u128) / (den as u128);
    let idx = usize::try_from(idx_u128)
        .unwrap_or(sorted.len() - 1)
        .min(sorted.len() - 1);
    sorted[idx]
}

fn measure_us<F>(
    name: &str,
    warmup: u32,
    iterations: u32,
    mut work: F,
) -> Result<(StressTimingSample, bool), BenchSuiteError>
where
    F: FnMut() -> Result<u64, BenchSuiteError>,
{
    let mut expected_digest: Option<u64> = None;
    let mut deterministic = true;

    for _ in 0..warmup {
        let d = black_box(work()?);
        if let Some(prev) = expected_digest {
            if prev != d {
                deterministic = false;
            }
        } else {
            expected_digest = Some(d);
        }
    }

    let mut samples = Vec::with_capacity(iterations as usize);
    for _ in 0..iterations {
        let t0 = Instant::now();
        let d = black_box(work()?);
        let elapsed_us = u64::try_from(t0.elapsed().as_micros()).unwrap_or(u64::MAX);
        if let Some(prev) = expected_digest {
            if prev != d {
                deterministic = false;
            }
        } else {
            expected_digest = Some(d);
        }
        samples.push(elapsed_us);
    }

    samples.sort_unstable();
    let min_us = samples[0];
    let median_us = percentile_sorted(&samples, 1, 2);
    let p95_us = percentile_sorted(&samples, 95, 100);
    let budget = sub_budget_for(name);

    Ok((
        StressTimingSample {
            name: name.to_owned(),
            iterations,
            min_us,
            median_us,
            p95_us,
            budget,
            within_60fps_budget: p95_us <= budget.max_60fps_sub_us,
            within_120fps_budget: p95_us <= budget.max_120fps_sub_us,
            digest: expected_digest.unwrap_or(0),
        },
        deterministic,
    ))
}

/// Workload 1: 500-token board tick + bucket folding + exact conservation check.
fn bench_500_token_compact_conserve() -> Result<u64, BenchSuiteError> {
    #[derive(Clone, Copy)]
    struct TokenEntry {
        bucket_id: u16,
        count: u32,
        power: i32,
        toughness: i32,
    }

    let mut tokens = Vec::with_capacity(500);
    for i in 0u32..500 {
        tokens.push(TokenEntry {
            bucket_id: (i % 12) as u16,
            count: 1,
            power: 1 + ((i % 4) as i32),
            toughness: 1 + ((i % 3) as i32),
        });
    }

    let total_in: u64 = tokens.iter().map(|t| u64::from(t.count)).sum();
    let mut folded: BTreeMap<u16, (u64, i64, i64)> = BTreeMap::new();
    for tok in &tokens {
        let entry = folded.entry(tok.bucket_id).or_insert((0, 0, 0));
        entry.0 = entry.0.saturating_add(u64::from(tok.count));
        entry.1 = entry.1.saturating_add(i64::from(tok.power));
        entry.2 = entry.2.saturating_add(i64::from(tok.toughness));
    }

    // Apply a board tick removing half of even buckets and verify exact conservation.
    let mut removed: u64 = 0;
    for (bucket_id, entry) in &mut folded {
        if bucket_id % 2 == 0 {
            let cut = entry.0 / 2;
            entry.0 -= cut;
            removed = removed.saturating_add(cut);
        }
    }
    let remaining: u64 = folded.values().map(|v| v.0).sum();
    if remaining + removed != total_in {
        return Err(BenchSuiteError::ChaosSim(format!(
            "token conservation broken: {remaining} + {removed} != {total_in}"
        )));
    }

    let mut digest = DigestBuilder::new();
    digest.write_u64(total_in);
    digest.write_u64(remaining);
    digest.write_u64(removed);
    for (id, (cnt, p, t)) in &folded {
        digest.write_u32(u32::from(*id));
        digest.write_u64(*cnt);
        digest.write_u64(*p as u64);
        digest.write_u64(*t as u64);
    }
    Ok(digest.finish())
}

/// Workload 2: 20-item LIFO stack push/resolve + 4-seat smart auto-pass evaluation.
fn bench_20_lifo_stack_4seat_autopass() -> Result<u64, BenchSuiteError> {
    let p1 = serde_json::from_str("1").map_err(|e| BenchSuiteError::Lobby(e.to_string()))?;
    let p2 = serde_json::from_str("2").map_err(|e| BenchSuiteError::Lobby(e.to_string()))?;
    let p3 = serde_json::from_str("3").map_err(|e| BenchSuiteError::Lobby(e.to_string()))?;
    let p4 = serde_json::from_str("4").map_err(|e| BenchSuiteError::Lobby(e.to_string()))?;
    let seats = [p1, p2, p3, p4];
    let mut resolver = PriorityPassResolver::new(&seats);
    let _ = resolver.set_policy(p1, AutoPassPolicy::SmartAutoPassNoLegalMoves);
    let _ = resolver.set_policy(p2, AutoPassPolicy::SmartAutoPassNoLegalMoves);
    let _ = resolver.set_policy(p3, AutoPassPolicy::YieldUntilEndOfTurn);
    let _ = resolver.set_policy(p4, AutoPassPolicy::HoldFullControl);

    let mut stack: Vec<u32> = Vec::with_capacity(20);
    let mut digest = DigestBuilder::new();

    for item in 1u32..=20 {
        stack.push(item);
        let _ = resolver.notify_new_stack_item();
        let mut actions = BTreeMap::new();
        actions.insert(p1, SeatLegalActionSummary::none());
        actions.insert(
            p2,
            if item.is_multiple_of(3) {
                SeatLegalActionSummary::new(1, 0)
            } else {
                SeatLegalActionSummary::none()
            },
        );
        actions.insert(p3, SeatLegalActionSummary::none());
        actions.insert(p4, SeatLegalActionSummary::new(0, 1));
        let trace = resolver.resolve_apnap_cycle(seats[(item as usize) % 4], &actions);
        digest.write_usize(trace.decisions.len());
    }

    let mut prev_item = u32::MAX;
    while let Some(top) = stack.pop() {
        if top >= prev_item {
            return Err(BenchSuiteError::Lobby("LIFO order violated".to_owned()));
        }
        prev_item = top;
        digest.write_u32(top);
    }

    Ok(digest.finish())
}

/// Workload 3: 100 hypergeometric draw-odds batch queries.
fn bench_100_hypergeom_draw_odds() -> u64 {
    let mut digest = DigestBuilder::new();
    for q in 0u32..100 {
        let lib = 40 + (q % 55);
        let outs = 4 + (q % 32);
        let secured = q % 4;
        let on_play = q.is_multiple_of(2);
        let rem = compute_remaining_land_curve_odds(lib, outs, secured, on_play);
        for turn in &rem {
            digest.write_u32(turn.turn);
            digest.write_quantized_f64(turn.probability_hit_on_curve);
        }
        if q.is_multiple_of(5) {
            let curve = compute_land_curve_odds(60, 24, 7, on_play);
            for turn in &curve {
                digest.write_u32(turn.turn);
                digest.write_quantized_f64(turn.probability_hit_on_curve);
            }
        }
    }
    digest.finish()
}

/// Workload 4: zero-restart live settings hot-reload + integer-MiB VRAM estimator sweep.
fn bench_live_settings_vram_sweep() -> u64 {
    let hw_presets = [
        HardwarePreset::DesktopRtx4090_24Gb,
        HardwarePreset::MidRange_8Gb,
        HardwarePreset::Laptop_6Gb,
        HardwarePreset::MobileSoc_4Gb,
        HardwarePreset::IntegratedWebGpu_2Gb,
    ];
    let gfx_presets = [
        GraphicsPreset::Low,
        GraphicsPreset::Medium,
        GraphicsPreset::High,
        GraphicsPreset::Ultra,
        GraphicsPreset::Cinematic,
    ];
    let base = GameSettingsV1::default();
    let mut digest = DigestBuilder::new();

    for hw_preset in hw_presets {
        let hw = HardwareProfile::from_preset(hw_preset);
        let rec = recommend_settings(&hw, 60);
        digest.write_u64(u64::from(rec.graphics.preset as u8));
        for gfx_preset in gfx_presets {
            let mut next = base.clone();
            next.graphics.preset = gfx_preset;
            let vram = estimate_vram(&hw, &next);
            let fps = estimate_fps(&hw, &base, &next);
            digest.write_u64(vram.total_estimated_mb);
            digest.write_u64(u64::from(fps.estimated_fps.round() as u32));
        }
    }
    digest.finish()
}

/// Run all four complex board-state CPU stress workloads and emit honest measurements.
pub fn run_complex_board_ux_stress_suite(
    host_label: &str,
    warmup: u32,
    iterations: u32,
) -> Result<ComplexBoardStressReport, BenchSuiteError> {
    if iterations == 0 || iterations > MAX_BENCH_ITERATIONS {
        return Err(BenchSuiteError::InvalidIterations { iterations });
    }
    if warmup > MAX_BENCH_ITERATIONS {
        return Err(BenchSuiteError::InvalidIterations { iterations: warmup });
    }

    let profile_mode = if cfg!(debug_assertions) {
        "debug (unoptimized)"
    } else {
        "release (optimized)"
    };

    let mut results = Vec::with_capacity(COMPLEX_BOARD_STRESS_NAMES.len());
    let mut all_det = true;

    let (r0, d0) = measure_us(
        COMPLEX_BOARD_STRESS_NAMES[0],
        warmup,
        iterations,
        bench_500_token_compact_conserve,
    )?;
    results.push(r0);
    all_det &= d0;

    let (r1, d1) = measure_us(
        COMPLEX_BOARD_STRESS_NAMES[1],
        warmup,
        iterations,
        bench_20_lifo_stack_4seat_autopass,
    )?;
    results.push(r1);
    all_det &= d1;

    let (r2, d2) = measure_us(COMPLEX_BOARD_STRESS_NAMES[2], warmup, iterations, || {
        Ok(bench_100_hypergeom_draw_odds())
    })?;
    results.push(r2);
    all_det &= d2;

    let (r3, d3) = measure_us(COMPLEX_BOARD_STRESS_NAMES[3], warmup, iterations, || {
        Ok(bench_live_settings_vram_sweep())
    })?;
    results.push(r3);
    all_det &= d3;

    let all_within_60fps_budget = results.iter().all(|r| r.within_60fps_budget);
    let all_within_120fps_budget = results.iter().all(|r| r.within_120fps_budget);

    Ok(ComplexBoardStressReport {
        host_label: host_label.to_owned(),
        profile_mode: profile_mode.to_owned(),
        results,
        all_within_60fps_budget,
        all_within_120fps_budget,
        all_digests_deterministic: all_det,
    })
}
