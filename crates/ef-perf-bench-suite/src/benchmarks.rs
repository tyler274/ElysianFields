//! Warmed-up deterministic benchmarks across six pure-Rust Elysian Fields crates.

use std::collections::BTreeMap;
use std::hint::black_box;

use bevy_any_hair::{
    AnyHairConfig, HairAtlasConfig, HairFlowField, ScalpEllipsoid, ScalpProxy, build_hair_groom,
};
use bevy_binaural_dsp::{BinauralSpatialProcessor, EarlyTapDsp, SpatialDspParams};
use bevy_gemcut_core::{
    MineralKind, MineralProfile, PresetCut, RaytraceConfig, build_gem_mesh, trace_gem_optics,
};
use bevy_raytraced_audio::material::MaterialPreset;
use bevy_raytraced_audio::math::{Ray, SplitMix64, Vec3, fibonacci_sphere_dir};
use bevy_raytraced_audio::scene::{AcousticScene, build_box_room};
use bevy_raytraced_audio::tracer::{AcousticConfig, AcousticRaytracer, EmitterPose, ListenerPose};
use bevy_raytraced_audio::{AcousticBvh, AcousticTriangle};
use ef_arena_ux::{CardAnatomyInput, build_card_render_spec};
use ef_commander_chaos_simulator::{TokenSwarmConfig, run_token_swarm_scenario};
use ef_commander_lobby::{AutoPassPolicy, PriorityPassResolver, SeatLegalActionSummary};
use ef_decklist_import::{export_mtggoldfish_text, parse_mtggoldfish_text, showcase_import_report};
use ef_live_settings::{
    GameSettingsV1, HardwarePreset, HardwareProfile, estimate_fps, estimate_vram,
    recommend_settings,
};
use ef_mtg_bot_ai::{
    DrawOddsCategory, DrawOddsQuery, LibraryCardEntry, LibraryOddsSnapshot,
    compute_draw_odds_report, compute_land_curve_odds, compute_remaining_land_curve_odds,
};
use ef_mtg_corpus_verifier::run_verification;
use ef_procedural_card_art::generate_procedural_asset_pack;
use thiserror::Error;

use crate::metrics::{
    BenchMetric, DigestBuilder, HardwareClass, MetricsError, PerfReportV1,
    compute_metric_from_samples,
};

/// Default unmeasured warmup iterations executed before timing begins.
pub const DEFAULT_WARMUP_ITERATIONS: u32 = 2;
/// Default measured iterations collected per benchmark.
pub const DEFAULT_BENCH_ITERATIONS: u32 = 10;
/// Upper bound on measured or warmup iterations to prevent OOM/hang on untrusted configs.
pub const MAX_BENCH_ITERATIONS: u32 = 100_000;

/// Ordered canonical names of all twelve suite benchmarks (original 6 + G110-G118 6).
pub const BENCH_NAMES: [&str; 12] = [
    "draw_odds_query",
    "decklist_import_mtggoldfish",
    "corpus_verify_all",
    "gemcut_round_brilliant_grade",
    "any_hair_groom_and_atlas",
    "commander_token_swarm_1024",
    "g111_bvh_raytrace_2k",
    "g111_binaural_block_256_fdn8",
    "g112_vram_fps_estimator",
    "g114_procedural_asset_pack",
    "g118_card_anatomy_explainer",
    "g118_apnap_autopass_resolver",
];

const MTGGOLDFISH_SAMPLE: &str = "\
Commander
1 Atraxa, Praetors' Voice

Deck
1 Sol Ring
1 Arcane Signet
1 Command Tower
1 Swords to Plowshares
1 Counterspell
1 Demonic Tutor
1 Cyclonic Rift
1 Rhystic Study
1 Smothering Tithe
1 Exotic Orchard
1 Breeding Pool
1 Hallowed Fountain
1 Watery Grave
1 Godless Shrine
1 Overgrown Tomb
1 Temple Garden
4 Plains
4 Island
4 Swamp
4 Forest

Sideboard
1 Swan Song
1 Dovin's Veto
";

/// Execution settings for running the benchmark suite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BenchConfig {
    /// Unmeasured warmup iterations run prior to collecting samples.
    pub warmup_iterations: u32,
    /// Number of measured iterations per benchmark (must be >= 1).
    pub iterations: u32,
    /// Explicit hardware class label recorded in the resulting report.
    pub hardware_class: HardwareClass,
    /// Explicit device/environment string recorded in the resulting report.
    pub device_label: String,
}

impl Default for BenchConfig {
    fn default() -> Self {
        Self {
            warmup_iterations: DEFAULT_WARMUP_ITERATIONS,
            iterations: DEFAULT_BENCH_ITERATIONS,
            hardware_class: HardwareClass::HeadlessCi,
            device_label: "headless-cpu-deterministic".to_owned(),
        }
    }
}

/// Typed errors emitted while executing benchmark workloads.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum BenchSuiteError {
    /// Caller requested zero measured iterations.
    #[error("benchmark iterations must be at least 1, got {iterations}")]
    InvalidIterations { iterations: u32 },
    /// Unknown benchmark identifier requested.
    #[error("unknown benchmark '{name}'")]
    UnknownBenchmark { name: String },
    /// Workload produced different output digests across deterministic iterations.
    #[error("benchmark '{name}' digest mismatch: expected {expected:#018x}, got {actual:#018x}")]
    NondeterministicDigest {
        name: String,
        expected: u64,
        actual: u64,
    },
    /// Metric computation rejected samples.
    #[error(transparent)]
    Metrics(#[from] MetricsError),
    /// Decklist import or round-trip check failed.
    #[error("decklist import benchmark failed: {0}")]
    DecklistImport(String),
    /// Corpus verification reported one or more failing fixtures.
    #[error("corpus verification benchmark failed: {0}")]
    CorpusFailure(String),
    /// Gemcut parsing or mesh build failed.
    #[error("gemcut benchmark failed: {0}")]
    Gemcut(String),
    /// Hair groom or atlas bake failed.
    #[error("any-hair benchmark failed: {0}")]
    AnyHair(String),
    /// Commander token swarm simulation failed or violated conservation.
    #[error("commander token swarm benchmark failed: {0}")]
    ChaosSim(String),
    /// 3D acoustic raytracing or binaural DSP benchmark failed.
    #[error("audio benchmark failed: {0}")]
    Audio(String),
    /// Commander lobby player ID decode failed.
    #[error("lobby benchmark failed: {0}")]
    Lobby(String),
}

/// Executes all six suite benchmarks and returns a versioned [`PerfReportV1`].
pub fn run_all_benchmarks(config: &BenchConfig) -> Result<PerfReportV1, BenchSuiteError> {
    if config.iterations == 0 || config.iterations > MAX_BENCH_ITERATIONS {
        return Err(BenchSuiteError::InvalidIterations {
            iterations: config.iterations,
        });
    }
    if config.warmup_iterations > MAX_BENCH_ITERATIONS {
        return Err(BenchSuiteError::InvalidIterations {
            iterations: config.warmup_iterations,
        });
    }

    let mut metrics = Vec::with_capacity(BENCH_NAMES.len());
    for name in BENCH_NAMES {
        metrics.push(run_single_benchmark(name, config)?);
    }

    Ok(PerfReportV1::new(
        config.hardware_class,
        config.device_label.clone(),
        metrics,
    ))
}

/// Executes one named suite benchmark with warmup, timing, and digest verification.
pub fn run_single_benchmark(
    name: &str,
    config: &BenchConfig,
) -> Result<BenchMetric, BenchSuiteError> {
    if config.iterations == 0 || config.iterations > MAX_BENCH_ITERATIONS {
        return Err(BenchSuiteError::InvalidIterations {
            iterations: config.iterations,
        });
    }
    if config.warmup_iterations > MAX_BENCH_ITERATIONS {
        return Err(BenchSuiteError::InvalidIterations {
            iterations: config.warmup_iterations,
        });
    }

    match name {
        "draw_odds_query" => measure_benchmark(
            name,
            config.warmup_iterations,
            config.iterations,
            bench_draw_odds_query,
        ),
        "decklist_import_mtggoldfish" => measure_benchmark(
            name,
            config.warmup_iterations,
            config.iterations,
            bench_decklist_import_mtggoldfish,
        ),
        "corpus_verify_all" => measure_benchmark(
            name,
            config.warmup_iterations,
            config.iterations,
            bench_corpus_verify_all,
        ),
        "gemcut_round_brilliant_grade" => measure_benchmark(
            name,
            config.warmup_iterations,
            config.iterations,
            bench_gemcut_round_brilliant_grade,
        ),
        "any_hair_groom_and_atlas" => measure_benchmark(
            name,
            config.warmup_iterations,
            config.iterations,
            bench_any_hair_groom_and_atlas,
        ),
        "commander_token_swarm_1024" => measure_benchmark(
            name,
            config.warmup_iterations,
            config.iterations,
            bench_commander_token_swarm_1024,
        ),
        "g111_bvh_raytrace_2k" => measure_benchmark(
            name,
            config.warmup_iterations,
            config.iterations,
            bench_g111_bvh_raytrace_2k,
        ),
        "g111_binaural_block_256_fdn8" => measure_benchmark(
            name,
            config.warmup_iterations,
            config.iterations,
            bench_g111_binaural_block_256_fdn8,
        ),
        "g112_vram_fps_estimator" => measure_benchmark(
            name,
            config.warmup_iterations,
            config.iterations,
            bench_g112_vram_fps_estimator,
        ),
        "g114_procedural_asset_pack" => measure_benchmark(
            name,
            config.warmup_iterations,
            config.iterations,
            bench_g114_procedural_asset_pack,
        ),
        "g118_card_anatomy_explainer" => measure_benchmark(
            name,
            config.warmup_iterations,
            config.iterations,
            bench_g118_card_anatomy_explainer,
        ),
        "g118_apnap_autopass_resolver" => measure_benchmark(
            name,
            config.warmup_iterations,
            config.iterations,
            bench_g118_apnap_autopass_resolver,
        ),
        other => Err(BenchSuiteError::UnknownBenchmark {
            name: other.to_owned(),
        }),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn time_call<T, F: FnOnce() -> T>(f: F) -> (T, f64) {
    let start = std::time::Instant::now();
    let out = black_box(f());
    let elapsed_ms = start.elapsed().as_secs_f64() * 1_000.0;
    (out, elapsed_ms)
}

#[cfg(target_arch = "wasm32")]
fn time_call<T, F: FnOnce() -> T>(f: F) -> (T, f64) {
    let out = black_box(f());
    (out, 0.0)
}

fn measure_benchmark<F>(
    name: &str,
    warmup: u32,
    iterations: u32,
    mut work: F,
) -> Result<BenchMetric, BenchSuiteError>
where
    F: FnMut() -> Result<u64, BenchSuiteError>,
{
    let mut expected_digest: Option<u64> = None;

    for _ in 0..warmup {
        let digest = black_box(work()?);
        if let Some(prev) = expected_digest {
            if prev != digest {
                return Err(BenchSuiteError::NondeterministicDigest {
                    name: name.to_owned(),
                    expected: prev,
                    actual: digest,
                });
            }
        } else {
            expected_digest = Some(digest);
        }
    }

    let mut samples_ms = Vec::with_capacity(iterations as usize);
    for _ in 0..iterations {
        let (res, elapsed_ms) = time_call(&mut work);
        let digest = black_box(res?);
        if let Some(prev) = expected_digest {
            if prev != digest {
                return Err(BenchSuiteError::NondeterministicDigest {
                    name: name.to_owned(),
                    expected: prev,
                    actual: digest,
                });
            }
        } else {
            expected_digest = Some(digest);
        }
        samples_ms.push(elapsed_ms);
    }

    let final_digest = expected_digest.unwrap_or(0);
    Ok(compute_metric_from_samples(
        name,
        &samples_ms,
        final_digest,
    )?)
}

fn build_60_card_snapshot() -> LibraryOddsSnapshot {
    let cards = vec![
        LibraryCardEntry {
            card_id: "land_basic".to_owned(),
            card_name: "Basic Land".to_owned(),
            copies_remaining: 24,
            categories: vec![DrawOddsCategory::Land],
        },
        LibraryCardEntry {
            card_id: "creature_core".to_owned(),
            card_name: "Core Creature".to_owned(),
            copies_remaining: 20,
            categories: vec![DrawOddsCategory::Creature],
        },
        LibraryCardEntry {
            card_id: "removal_spell".to_owned(),
            card_name: "Spot Removal".to_owned(),
            copies_remaining: 8,
            categories: vec![DrawOddsCategory::Removal],
        },
        LibraryCardEntry {
            card_id: "counter_spell".to_owned(),
            card_name: "Counter Spell".to_owned(),
            copies_remaining: 4,
            categories: vec![DrawOddsCategory::Counterspell],
        },
        LibraryCardEntry {
            card_id: "combo_piece".to_owned(),
            card_name: "Combo Piece".to_owned(),
            copies_remaining: 4,
            categories: vec![DrawOddsCategory::ComboPiece],
        },
    ];
    LibraryOddsSnapshot::new(60, cards, true)
}

fn build_99_card_snapshot() -> LibraryOddsSnapshot {
    let cards = vec![
        LibraryCardEntry {
            card_id: "edh_land".to_owned(),
            card_name: "Command Land".to_owned(),
            copies_remaining: 36,
            categories: vec![DrawOddsCategory::Land],
        },
        LibraryCardEntry {
            card_id: "edh_creature".to_owned(),
            card_name: "Value Creature".to_owned(),
            copies_remaining: 28,
            categories: vec![DrawOddsCategory::Creature],
        },
        LibraryCardEntry {
            card_id: "edh_ramp".to_owned(),
            card_name: "Mana Rock".to_owned(),
            copies_remaining: 10,
            categories: vec![DrawOddsCategory::Ramp],
        },
        LibraryCardEntry {
            card_id: "edh_removal".to_owned(),
            card_name: "Flexible Removal".to_owned(),
            copies_remaining: 10,
            categories: vec![DrawOddsCategory::Removal],
        },
        LibraryCardEntry {
            card_id: "edh_wipe".to_owned(),
            card_name: "Mass Sweeper".to_owned(),
            copies_remaining: 4,
            categories: vec![DrawOddsCategory::BoardWipe],
        },
        LibraryCardEntry {
            card_id: "edh_counter".to_owned(),
            card_name: "Stack Answer".to_owned(),
            copies_remaining: 7,
            categories: vec![DrawOddsCategory::Counterspell],
        },
        LibraryCardEntry {
            card_id: "edh_combo".to_owned(),
            card_name: "Win Condition".to_owned(),
            copies_remaining: 4,
            categories: vec![DrawOddsCategory::ComboPiece],
        },
    ];
    LibraryOddsSnapshot::new(99, cards, false)
}

fn bench_draw_odds_query() -> Result<u64, BenchSuiteError> {
    let snap60 = build_60_card_snapshot();
    let snap99 = build_99_card_snapshot();
    let query60 = DrawOddsQuery {
        on_play: true,
        current_lands_secured: 2,
        min_target_hits: 1,
        remaining_outs_card_ids: vec!["removal_spell".to_owned(), "combo_piece".to_owned()],
        ..DrawOddsQuery::default()
    };
    let query99 = DrawOddsQuery {
        on_play: false,
        current_lands_secured: 3,
        min_target_hits: 1,
        remaining_outs_card_ids: vec!["edh_wipe".to_owned(), "edh_combo".to_owned()],
        ..DrawOddsQuery::default()
    };

    let mut digest = DigestBuilder::new();
    for _ in 0..8 {
        let r60 = compute_draw_odds_report(&snap60, &query60);
        let r99 = compute_draw_odds_report(&snap99, &query99);
        let curve60 = compute_land_curve_odds(60, 24, 7, true);
        let rem99 = compute_remaining_land_curve_odds(92, 33, 3, false);

        digest.write_u32(r60.remaining_library);
        digest.write_u32(r99.remaining_library);
        for cat in &r60.categories {
            digest.write_u32(cat.remaining_copies);
            digest.write_quantized_f64(cat.remaining_share);
            for h in &cat.horizons {
                digest.write_quantized_f64(h.at_least_one);
                digest.write_quantized_f64(h.expected_hits);
            }
        }
        for cat in &r99.categories {
            digest.write_u32(cat.remaining_copies);
            for h in &cat.horizons {
                digest.write_quantized_f64(h.at_least_one);
                digest.write_quantized_f64(h.at_least_two);
            }
        }
        for turn in curve60.iter().chain(rem99.iter()) {
            digest.write_u32(turn.turn);
            digest.write_quantized_f64(turn.probability_hit_on_curve);
        }
        digest.write_u32(r60.remaining_outs.matching_outs_remaining);
        digest.write_u32(r99.remaining_outs.matching_outs_remaining);
    }

    Ok(digest.finish())
}

fn bench_decklist_import_mtggoldfish() -> Result<u64, BenchSuiteError> {
    let mut digest = DigestBuilder::new();
    for _ in 0..4 {
        let parsed = parse_mtggoldfish_text(MTGGOLDFISH_SAMPLE)
            .map_err(|err| BenchSuiteError::DecklistImport(err.to_string()))?;
        let exported = export_mtggoldfish_text(&parsed);
        let roundtrip = parse_mtggoldfish_text(&exported)
            .map_err(|err| BenchSuiteError::DecklistImport(err.to_string()))?;
        if roundtrip.total_cards() != parsed.total_cards() {
            return Err(BenchSuiteError::DecklistImport(format!(
                "round-trip card count mismatch: {} vs {}",
                roundtrip.total_cards(),
                parsed.total_cards()
            )));
        }

        let showcase = showcase_import_report();
        if !showcase.all_roundtrips_ok {
            return Err(BenchSuiteError::DecklistImport(
                "multi-format showcase round-trip check failed".to_owned(),
            ));
        }

        digest.write_u64(parsed.digest);
        digest.write_u32(roundtrip.total_cards());
        digest.write_usize(showcase.formats_tested);
        for s in &showcase.summaries {
            digest.write_u64(s.digest);
            digest.write_u32(s.total_cards);
            digest.write_bool(s.roundtrip_ok);
        }
    }

    Ok(digest.finish())
}

fn bench_corpus_verify_all() -> Result<u64, BenchSuiteError> {
    let report = run_verification(None);
    if !report.all_passed {
        return Err(BenchSuiteError::CorpusFailure(format!(
            "{} of {} fixture(s) failed",
            report.failed_fixtures, report.total_fixtures
        )));
    }

    let mut digest = DigestBuilder::new();
    digest.write_usize(report.total_fixtures);
    digest.write_usize(report.passed_fixtures);
    digest.write_usize(report.coverage.unique_card_count);
    for result in &report.results {
        digest.write_bytes(result.id.as_bytes());
        digest.write_u64(result.deck_digest);
        digest.write_u64(result.ruleset_hash);
        digest.write_bool(result.passed);
    }

    Ok(digest.finish())
}

fn bench_gemcut_round_brilliant_grade() -> Result<u64, BenchSuiteError> {
    let design = PresetCut::RoundBrilliant
        .to_design()
        .map_err(|err| BenchSuiteError::Gemcut(err.to_string()))?;
    let mesh = build_gem_mesh(&design).map_err(|err| BenchSuiteError::Gemcut(err.to_string()))?;
    let profile = MineralProfile::from_kind(MineralKind::Diamond);
    let config = RaytraceConfig {
        grid_res: 16,
        max_bounces: 12,
        spectral_samples: 5,
        tilt_angles_deg: vec![0.0, 5.0, 10.0, 15.0],
    };
    let optics = trace_gem_optics(&mesh, &profile, &config);

    let mut digest = DigestBuilder::new();
    digest.write_usize(mesh.faces.len());
    digest.write_usize(optics.rays_traced);
    digest.write_quantized_f64(optics.iso_brightness);
    digest.write_quantized_f64(optics.cos_brightness);
    digest.write_quantized_f64(optics.fire);
    digest.write_quantized_f64(optics.scintillation);
    digest.write_quantized_f64(optics.windowing);

    Ok(digest.finish())
}

fn bench_any_hair_groom_and_atlas() -> Result<u64, BenchSuiteError> {
    let scalp = ScalpProxy::from_ellipsoid(ScalpEllipsoid::default());
    let flow = HairFlowField::center_part_layered();
    let config = AnyHairConfig {
        atlas: HairAtlasConfig {
            width: 128,
            height: 128,
            ..HairAtlasConfig::default()
        },
        ..AnyHairConfig::default()
    };
    let groom = build_hair_groom(scalp, flow, None, config)
        .map_err(|err| BenchSuiteError::AnyHair(err.to_string()))?;

    if !groom.cards.is_monotonic() {
        return Err(BenchSuiteError::AnyHair(
            "hair card LOD triangle counts are not monotonic".to_owned(),
        ));
    }

    let mut digest = DigestBuilder::new();
    digest.write_usize(groom.strands.master_guides.len());
    digest.write_usize(groom.strands.child_strands.len());
    digest.write_usize(groom.cards.lod0.triangle_count());
    digest.write_usize(groom.cards.lod1.triangle_count());
    digest.write_usize(groom.cards.lod2.triangle_count());
    digest.write_usize(groom.atlas.albedo_alpha.width);
    digest.write_usize(groom.atlas.albedo_alpha.height);
    digest.write_bytes(&groom.atlas.albedo_alpha.pixels);
    digest.write_bytes(&groom.atlas.normal_flow.pixels);
    digest.write_bytes(&groom.atlas.strand_data.pixels);

    Ok(digest.finish())
}

fn bench_commander_token_swarm_1024() -> Result<u64, BenchSuiteError> {
    let config = TokenSwarmConfig::default();
    let report = run_token_swarm_scenario(&config)
        .map_err(|err| BenchSuiteError::ChaosSim(err.to_string()))?;

    if !report.all_buckets_conserved {
        return Err(BenchSuiteError::ChaosSim(
            "token swarm bucket conservation invariant failed".to_owned(),
        ));
    }
    if report.peak_live_tokens < config.target_min_tokens {
        return Err(BenchSuiteError::ChaosSim(format!(
            "peak live tokens {} below target {}",
            report.peak_live_tokens, config.target_min_tokens
        )));
    }

    let mut digest = DigestBuilder::new();
    digest.write_usize(report.peak_live_tokens);
    digest.write_usize(report.final_live_tokens);
    digest.write_usize(report.final_distinct_buckets);
    digest.write_u64(report.replay_hash);
    digest.write_bool(report.all_buckets_conserved);

    Ok(digest.finish())
}

fn bench_g111_bvh_raytrace_2k() -> Result<u64, BenchSuiteError> {
    let mut rng = SplitMix64::new(0xB111_2026_1153_0001);
    let mat_id = MaterialPreset::Stone.id();
    let mut tris = Vec::with_capacity(2_000);
    for i in 0..2_000 {
        let cx = rng.next_range_f32(-30.0, 30.0);
        let cy = rng.next_range_f32(-5.0, 15.0);
        let cz = rng.next_range_f32(-30.0, 30.0);
        let s = rng.next_range_f32(0.5, 2.0);
        tris.push(AcousticTriangle::new(
            Vec3::new(cx, cy, cz),
            Vec3::new(cx + s, cy + 0.2 * s, cz + 0.3 * s),
            Vec3::new(cx + 0.25 * s, cy + 0.9 * s, cz + s),
            mat_id,
            (i % 32) as u32,
        ));
    }
    let bvh = AcousticBvh::build(tris);
    let mut digest = DigestBuilder::new();
    digest.write_usize(bvh.node_count());
    let mut hit_count = 0usize;
    for i in 0..128 {
        let dir = fibonacci_sphere_dir(i, 128);
        let ray = Ray::new(Vec3::new(0.0, 2.0, 0.0), dir);
        if let Some(hit) = bvh.closest_hit(ray, 0.01, 150.0) {
            hit_count += 1;
            digest.write_usize(hit.tri_index);
            digest.write_quantized_f64(f64::from(hit.t));
        }
    }
    digest.write_usize(hit_count);

    let room = AcousticScene::from_mesh(build_box_room(
        Vec3::new(0.0, 2.0, 0.0),
        Vec3::new(12.0, 4.0, 10.0),
        mat_id,
        1,
    ));
    let tracer = AcousticRaytracer::new(AcousticConfig::default())
        .map_err(|err| BenchSuiteError::Audio(err.to_string()))?;
    let res = tracer.trace_emitter(
        &room,
        ListenerPose::default(),
        EmitterPose::new(1, Vec3::new(3.5, 1.4, -3.0)),
    );
    digest.write_quantized_f64(f64::from(res.muffle_cutoff_hz));
    digest.write_usize(res.early_reflections.len());
    Ok(digest.finish())
}

fn bench_g111_binaural_block_256_fdn8() -> Result<u64, BenchSuiteError> {
    let mut proc =
        BinauralSpatialProcessor::new(48_000).map_err(|e| BenchSuiteError::Audio(e.to_string()))?;
    let taps: Vec<EarlyTapDsp> = (0..16)
        .map(|i| EarlyTapDsp {
            delay_s: 0.008 + i as f32 * 0.006,
            direction_local: [(i as f32 * 0.5).sin(), 0.12, -(i as f32 * 0.5).cos()],
            gain: [0.22, 0.18, 0.14],
        })
        .collect();
    let params = SpatialDspParams {
        direction_local: [0.65, 0.1, -0.75],
        direct_gain: [0.95, 0.9, 0.85],
        muffle_cutoff_hz: 6_500.0,
        propagation_delay_s: 0.015,
        doppler_ratio: 1.0,
        early_taps: taps,
        rt60_s: [1.1, 0.85, 0.55],
        room_volume_m3: 280.0,
        outdoor_factor: 0.0,
    };
    proc.set_params_immediate(&params);

    let mono: Vec<f32> = (0..256).map(|n| ((n as f32) * 0.13).sin() * 0.35).collect();
    let mut stereo = vec![[0.0_f32; 2]; 256];
    let mut digest = DigestBuilder::new();
    for _ in 0..4 {
        proc.process_block(&mono, &mut stereo);
    }
    for &[l, r] in &stereo {
        digest.write_quantized_f64(f64::from(l));
        digest.write_quantized_f64(f64::from(r));
    }
    Ok(digest.finish())
}

fn bench_g112_vram_fps_estimator() -> Result<u64, BenchSuiteError> {
    let presets = [
        HardwarePreset::DesktopRtx4090_24Gb,
        HardwarePreset::MidRange_8Gb,
        HardwarePreset::Laptop_6Gb,
        HardwarePreset::MobileSoc_4Gb,
        HardwarePreset::IntegratedWebGpu_2Gb,
    ];
    let base_settings = GameSettingsV1::default();
    let mut digest = DigestBuilder::new();
    for _ in 0..64 {
        for preset in presets {
            let profile = HardwareProfile::from_preset(preset);
            let rec60 = recommend_settings(&profile, 60);
            let rec120 = recommend_settings(&profile, 120);
            let vram = estimate_vram(&profile, &rec60);
            let fps = estimate_fps(&profile, &base_settings, &rec60);
            digest.write_u64(vram.total_estimated_mb);
            digest.write_quantized_f64(f64::from(fps.estimated_fps));
            digest.write_u32(rec120.display.width);
        }
    }
    Ok(digest.finish())
}

fn bench_g114_procedural_asset_pack() -> Result<u64, BenchSuiteError> {
    let pack = generate_procedural_asset_pack(0xA114_2026_1153_0002);
    let mut digest = DigestBuilder::new();
    digest.write_usize(pack.assets.len());
    digest.write_u64(pack.total_bytes);
    for asset in &pack.assets {
        digest.write_bytes(asset.slot_id.as_bytes());
        digest.write_u64(asset.size_bytes);
        digest.write_bytes(asset.sha256_hex.as_bytes());
    }
    Ok(digest.finish())
}

fn bench_g118_card_anatomy_explainer() -> Result<u64, BenchSuiteError> {
    let inputs = [
        CardAnatomyInput {
            name: "Astral Paragon".to_owned(),
            mana_cost_text: "{2}{W}{U}{B/P}{G/U}".to_owned(),
            supertypes: vec!["Legendary".to_owned()],
            card_types: vec!["Creature".to_owned()],
            subtypes: vec!["Wizard".to_owned()],
            oracle_text: "Flying, vigilance, ward {2}, lifelink\n{T}, {R/G}: Add {C}{C}. Monarch enters. Deal 2 damage with trample and deathtouch. Goad target creature.".to_owned(),
            ..CardAnatomyInput::default()
        },
        CardAnatomyInput {
            name: "Storm Reliquary".to_owned(),
            mana_cost_text: "{X}{1}{R}{U}{2/W}".to_owned(),
            card_types: vec!["Artifact".to_owned()],
            oracle_text: "Flash, indestructible, haste, menace, reach, first strike, double strike. Partner with Astral Paragon. Commander tax increases by {2}. Ante cards remain locked in starter decks.".to_owned(),
            ..CardAnatomyInput::default()
        },
    ];
    let mut digest = DigestBuilder::new();
    for _ in 0..32 {
        for input in &inputs {
            let spec = build_card_render_spec(input);
            digest.write_usize(spec.title_bar.mana_cost_strip.len());
            digest.write_usize(spec.oracle_box.tokens.len());
            digest.write_usize(spec.explainer_stack.len());
            digest.write_u32(spec.oracle_box.fit.total_height_px);
        }
    }
    Ok(digest.finish())
}

fn bench_g118_apnap_autopass_resolver() -> Result<u64, BenchSuiteError> {
    let p1 = serde_json::from_str("1").map_err(|e| BenchSuiteError::Lobby(e.to_string()))?;
    let p2 = serde_json::from_str("2").map_err(|e| BenchSuiteError::Lobby(e.to_string()))?;
    let p3 = serde_json::from_str("3").map_err(|e| BenchSuiteError::Lobby(e.to_string()))?;
    let p4 = serde_json::from_str("4").map_err(|e| BenchSuiteError::Lobby(e.to_string()))?;
    let seats = [p1, p2, p3, p4];
    let mut resolver = PriorityPassResolver::new(&seats);
    let _ = resolver.set_policy(p1, AutoPassPolicy::SmartAutoPassNoLegalMoves);
    let _ = resolver.set_policy(p2, AutoPassPolicy::YieldUntilEndOfTurn);
    let _ = resolver.set_policy(p3, AutoPassPolicy::HoldFullControl);
    let _ = resolver.set_policy(p4, AutoPassPolicy::Disabled);

    let mut digest = DigestBuilder::new();
    for round in 0..64u32 {
        if round % 8 == 0 {
            resolver.begin_new_turn();
            let _ = resolver.set_policy(p2, AutoPassPolicy::YieldUntilEndOfTurn);
        }
        if round % 5 == 0 {
            let _ = resolver.notify_new_stack_item();
        }
        let mut actions = BTreeMap::new();
        actions.insert(p1, SeatLegalActionSummary::new(round % 2, 0));
        actions.insert(p2, SeatLegalActionSummary::new(0, round % 3));
        actions.insert(p3, SeatLegalActionSummary::new(1, 1));
        actions.insert(p4, SeatLegalActionSummary::new(0, 0));
        let trace = resolver.resolve_apnap_cycle(seats[(round as usize) % 4], &actions);
        digest.write_usize(trace.decisions.len());
        digest.write_bool(matches!(
            trace.outcome,
            ef_commander_lobby::PriorityRoundOutcome::AllPassed
        ));
    }
    Ok(digest.finish())
}
