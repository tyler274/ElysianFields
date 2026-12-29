//! Focused pure-Rust hot-loop CPU microbenchmarks for UI, lobby privacy,
//! live settings, and procedural kinetic/weather asset synthesis.
//!
//! All measurements execute strictly on CPU (`HardwareClass::HeadlessCi`,
//! explicit `dev CPU` labeling, zero GPU claims) and are gated by fail-closed
//! [`BudgetCap`] ceilings via [`check_report_budgets`].

use std::collections::BTreeMap;
use std::hint::black_box;
use std::time::Instant;

use ef_arena_ux::card_anatomy::{
    CardAnatomyInput, MAX_EXPLAINER_CARDS, MAX_EXPLAINER_DEPTH, build_card_render_spec,
    build_explainer_stack_bounded, extract_mechanics_from_text, tokenize_inline_text,
    tokenize_mana_cost,
};
use ef_commander_lobby::auto_pass_and_visibility::{
    AutoPassPolicy, DecklistPrivacyMode, PriorityPassResolver, SeatLegalActionSummary,
    decklist_projection_mask,
};
use ef_live_settings::{
    GameSettingsV1, GraphicsPreset, GraphicsSettings, HardwarePreset, HardwareProfile,
    estimate_fps, estimate_vram, recommend_settings, step_remaining_s,
};
use ef_procedural_card_art::kinetic_and_weather::{
    HalftoneConfig, JaggedMaskConfig, KineticSlashConfig, render_halftone_dot_screen_rgba8,
    render_jagged_panel_mask_rgba8, render_kinetic_slash_banner_rgba8,
    render_lightning_sprite_sheet_rgba8, render_rain_rivulet_normal_flow_rgba8,
    render_wet_cobblestone_puddle_rgba8,
};

use crate::benchmarks::{BenchSuiteError, MAX_BENCH_ITERATIONS};
use crate::metrics::{
    BenchMetric, DigestBuilder, HardwareClass, PerfReportV1, compute_metric_from_samples,
};
use crate::ratchet::{BudgetCap, RatchetError, check_report_budgets};

/// Default unmeasured warmup iterations for UX hot-loop benchmarks.
pub const DEFAULT_UX_HOTLOOP_WARMUP: u32 = 2;

/// Default measured iterations for UX hot-loop benchmarks.
pub const DEFAULT_UX_HOTLOOP_ITERATIONS: u32 = 15;

/// Explicit hardware label ensuring `dev CPU` runs are never mistaken for GPU FPS sign-off.
pub const UX_HOTLOOP_DEVICE_LABEL: &str = "dev CPU (headless pure-Rust, zero GPU claims)";

/// Canonical names of the four UX/core hot-loop CPU benchmarks.
pub const UX_HOTLOOP_BENCH_NAMES: [&str; 4] = [
    "ux_hotloop_card_anatomy_tokens",
    "ux_hotloop_lobby_autopass_privacy",
    "ux_hotloop_live_settings_diff_budget",
    "ux_hotloop_procedural_kinetic_weather",
];

/// Configuration for executing the UX/core hot-loop CPU microbenchmarks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UxHotloopConfig {
    /// Unmeasured warmup iterations prior to timing.
    pub warmup_iterations: u32,
    /// Measured iterations per benchmark (must be >= 1).
    pub iterations: u32,
    /// Hardware class tag (always `HeadlessCi` by default; zero GPU claims).
    pub hardware_class: HardwareClass,
    /// Explicit environment label recorded in the generated [`PerfReportV1`].
    pub device_label: String,
}

impl Default for UxHotloopConfig {
    fn default() -> Self {
        Self {
            warmup_iterations: DEFAULT_UX_HOTLOOP_WARMUP,
            iterations: DEFAULT_UX_HOTLOOP_ITERATIONS,
            hardware_class: HardwareClass::HeadlessCi,
            device_label: UX_HOTLOOP_DEVICE_LABEL.to_owned(),
        }
    }
}

/// Returns conservative fail-closed `dev CPU` `p99_ms` budget caps for all four
/// UX/core hot-loop benchmarks.
///
/// These ceilings catch order-of-magnitude regressions on unoptimized `dev` CPU
/// builds without conflating CPU microbenchmark latency with hardware GPU FPS.
#[must_use]
pub fn default_ux_hotloop_budgets() -> Vec<BudgetCap> {
    vec![
        BudgetCap {
            name: UX_HOTLOOP_BENCH_NAMES[0].to_owned(),
            max_p99_ms: 50.0,
        },
        BudgetCap {
            name: UX_HOTLOOP_BENCH_NAMES[1].to_owned(),
            max_p99_ms: 10.0,
        },
        BudgetCap {
            name: UX_HOTLOOP_BENCH_NAMES[2].to_owned(),
            max_p99_ms: 25.0,
        },
        BudgetCap {
            name: UX_HOTLOOP_BENCH_NAMES[3].to_owned(),
            max_p99_ms: 150.0,
        },
    ]
}

/// Runs all four UX/core hot-loop CPU benchmarks and returns a timestamp-free [`PerfReportV1`].
pub fn run_ux_hotloop_benchmarks(
    config: &UxHotloopConfig,
) -> Result<PerfReportV1, BenchSuiteError> {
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

    let mut metrics = Vec::with_capacity(UX_HOTLOOP_BENCH_NAMES.len());
    for name in UX_HOTLOOP_BENCH_NAMES {
        metrics.push(run_ux_hotloop_single(name, config)?);
    }

    Ok(PerfReportV1::new(
        config.hardware_class,
        config.device_label.clone(),
        metrics,
    ))
}

/// Executes all four UX/core hot-loop benchmarks and enforces `caps` fail-closed.
pub fn run_ux_hotloop_with_budgets(
    config: &UxHotloopConfig,
    caps: &[BudgetCap],
) -> Result<PerfReportV1, UxHotloopError> {
    let report = run_ux_hotloop_benchmarks(config)?;
    check_report_budgets(&report, caps)?;
    Ok(report)
}

/// Combined error returned by [`run_ux_hotloop_with_budgets`].
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum UxHotloopError {
    /// Benchmark execution failed.
    #[error(transparent)]
    Bench(#[from] BenchSuiteError),
    /// Fail-closed budget cap or report validation failed.
    #[error(transparent)]
    Budget(#[from] RatchetError),
}

fn run_ux_hotloop_single(
    name: &str,
    config: &UxHotloopConfig,
) -> Result<BenchMetric, BenchSuiteError> {
    let mut expected_digest = 0u64;
    for _ in 0..config.warmup_iterations {
        expected_digest = black_box(dispatch_hotloop(name)?);
    }

    let mut samples_ms = Vec::with_capacity(config.iterations as usize);
    for _ in 0..config.iterations {
        let start = Instant::now();
        let digest = black_box(dispatch_hotloop(name)?);
        let elapsed_ms = start.elapsed().as_secs_f64() * 1_000.0;
        if config.warmup_iterations == 0 && samples_ms.is_empty() {
            expected_digest = digest;
        } else if digest != expected_digest {
            return Err(BenchSuiteError::NondeterministicDigest {
                name: name.to_owned(),
                expected: expected_digest,
                actual: digest,
            });
        }
        samples_ms.push(elapsed_ms);
    }

    compute_metric_from_samples(name, &samples_ms, expected_digest).map_err(BenchSuiteError::from)
}

fn dispatch_hotloop(name: &str) -> Result<u64, BenchSuiteError> {
    match name {
        "ux_hotloop_card_anatomy_tokens" => Ok(bench_card_anatomy_hotloop()),
        "ux_hotloop_lobby_autopass_privacy" => bench_lobby_autopass_privacy_hotloop(),
        "ux_hotloop_live_settings_diff_budget" => bench_live_settings_diff_budget_hotloop(),
        "ux_hotloop_procedural_kinetic_weather" => Ok(bench_procedural_kinetic_weather_hotloop()),
        other => Err(BenchSuiteError::UnknownBenchmark {
            name: other.to_owned(),
        }),
    }
}

fn bench_card_anatomy_hotloop() -> u64 {
    let cards = [
        CardAnatomyInput {
            name: "Silvermane Sentinel".to_owned(),
            mana_cost_text: "{1}{W}{U}{2/W}".to_owned(),
            supertypes: vec!["Legendary".to_owned()],
            card_types: vec!["Creature".to_owned()],
            subtypes: vec!["Knight".to_owned()],
            oracle_text: "Flying, vigilance, ward {2}, lifelink. When Silvermane Sentinel enters, investigate. Partner.".to_owned(),
            ..CardAnatomyInput::default()
        },
        CardAnatomyInput {
            name: "Aether Prism Reactor".to_owned(),
            mana_cost_text: "{X}{2}{R}{G}{B/P}".to_owned(),
            card_types: vec!["Artifact".to_owned()],
            oracle_text: "Haste, trample, menace, deathtouch. {T}: Add {C}{C}. Goad target creature. Commander tax increases by {2}.".to_owned(),
            ..CardAnatomyInput::default()
        },
        CardAnatomyInput {
            name: "Astral Decree".to_owned(),
            mana_cost_text: "{3}{U}{U}".to_owned(),
            card_types: vec!["Instant".to_owned()],
            oracle_text: "Flash. Counter target spell unless its controller pays {3}. Scry 2. Monarch enters.".to_owned(),
            ..CardAnatomyInput::default()
        },
    ];

    let mut digest = DigestBuilder::new();
    for _ in 0..32 {
        for card in &cards {
            let cost_strip = tokenize_mana_cost(&card.mana_cost_text);
            let inline_tokens = tokenize_inline_text(&card.oracle_text);
            let type_line = card.card_types.join(" ");
            let mechanics = extract_mechanics_from_text(&[], &[], &card.oracle_text, &type_line);
            let stack =
                build_explainer_stack_bounded(&mechanics, MAX_EXPLAINER_DEPTH, MAX_EXPLAINER_CARDS);
            let spec = build_card_render_spec(card);
            digest.write_usize(cost_strip.len());
            digest.write_usize(inline_tokens.len());
            digest.write_usize(mechanics.len());
            digest.write_usize(stack.len());
            digest.write_u32(spec.oracle_box.fit.total_height_px);
            digest.write_usize(spec.explainer_stack.len());
        }
    }
    digest.finish()
}

fn bench_lobby_autopass_privacy_hotloop() -> Result<u64, BenchSuiteError> {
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

    let privacy_modes = [
        DecklistPrivacyMode::HostValidationOnly,
        DecklistPrivacyMode::RevealCommandersOnly,
        DecklistPrivacyMode::FullOpenDecklists,
    ];

    let mut digest = DigestBuilder::new();
    for round in 0..128u32 {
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

        for mode in privacy_modes {
            for is_owner in [false, true] {
                let mask = decklist_projection_mask(mode, is_owner);
                digest.write_bool(mask.exposes_commanders());
                digest.write_bool(mask.exposes_decklist_cards());
                digest.write_bool(mask.exposes_validation_messages());
                digest.write_bool(mask.is_redacted());
            }
        }
    }
    Ok(digest.finish())
}

fn bench_live_settings_diff_budget_hotloop() -> Result<u64, BenchSuiteError> {
    let presets = [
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
    let base_settings = GameSettingsV1::default();
    let mut digest = DigestBuilder::new();

    for _ in 0..32 {
        for gfx_preset in gfx_presets {
            let mut next = base_settings.clone();
            next.graphics = GraphicsSettings::for_preset(gfx_preset);
            next.validate()
                .map_err(|e| BenchSuiteError::Lobby(e.to_string()))?;
            let detected = next.graphics.detect_preset();
            let plans = base_settings.requires_restart(&next);
            digest.write_usize(plans.len());
            digest.write_bool(detected == gfx_preset);
            digest.write_bool(plans.iter().all(|p| !p.requires_app_restart));
        }

        for preset in presets {
            let profile = HardwareProfile::from_preset(preset);
            let rec60 = recommend_settings(&profile, 60);
            let vram = estimate_vram(&profile, &rec60);
            let fps = estimate_fps(&profile, &base_settings, &rec60);
            digest.write_u64(vram.total_estimated_mb);
            digest.write_quantized_f64(f64::from(fps.estimated_fps));
        }

        let (remaining, expired) = step_remaining_s(15.0, 0.25);
        digest.write_quantized_f64(f64::from(remaining));
        digest.write_bool(expired);
    }

    Ok(digest.finish())
}

fn bench_procedural_kinetic_weather_hotloop() -> u64 {
    let slash_cfg = KineticSlashConfig {
        width: 128,
        height: 64,
        ..KineticSlashConfig::default()
    };
    let halftone_cfg = HalftoneConfig {
        width: 128,
        height: 64,
        ..HalftoneConfig::default()
    };
    let jagged_cfg = JaggedMaskConfig {
        width: 128,
        height: 64,
        ..JaggedMaskConfig::default()
    };

    let slash = render_kinetic_slash_banner_rgba8(&slash_cfg);
    let halftone = render_halftone_dot_screen_rgba8(&halftone_cfg);
    let jagged = render_jagged_panel_mask_rgba8(&jagged_cfg);
    let rain = render_rain_rivulet_normal_flow_rgba8(64, 0x1241_6001);
    let puddle = render_wet_cobblestone_puddle_rgba8(64, 0x1241_6002);
    let lightning = render_lightning_sprite_sheet_rgba8(64, 0x1241_6003);

    let mut digest = DigestBuilder::new();
    for buf in [&slash, &halftone, &jagged, &rain, &puddle, &lightning] {
        digest.write_u32(buf.width);
        digest.write_u32(buf.height);
        digest.write_usize(buf.pixels.len());
        // Sample strided bytes across the buffer for fast deterministic verification.
        for chunk in buf.pixels.chunks(197) {
            if let Some(&b) = chunk.first() {
                digest.write_bytes(&[b]);
            }
        }
    }
    digest.finish()
}
