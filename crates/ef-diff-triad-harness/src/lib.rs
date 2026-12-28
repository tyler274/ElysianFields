//! Unified 3-domain differential regression runner across render, gameplay, and GUI/AccessKit domains.
//!
//! Composes `ef-diff-render`, `ef-gpu-arena-verifier`, `ef-diff-gameplay`,
//! `ef-xmage-log-oracle`, `ef-mtg-full-rules-audit`, `ef-diff-gui`,
//! `ef-arena-telemetry-hud`, and `ef-playable-shell` into a deterministic,
//! fail-closed, `wasm32`-clean JSON diff report and FNV-1a digest.

#![forbid(unsafe_code)]

pub mod gameplay_domain;
pub mod gui_domain;
pub mod render_domain;
pub mod report;
pub mod triad_diff_mismatch_and_budget_bounds;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use gameplay_domain::{
    GameplayDomainConfig, GameplayDomainReport, run_gameplay_domain, run_rfc6901_diff_probe,
};
pub use gui_domain::{
    DEFAULT_CLARITY_TOKEN_COUNT, GuiDomainConfig, GuiDomainReport, probe_wcag_aa_contrast,
    run_gui_domain,
};
pub use render_domain::{
    RenderDomainConfig, RenderDomainReport, run_render_domain, verify_render_frame_against_golden,
};
pub use report::{
    DomainStatus, TRIAD_REPORT_SCHEMA_VERSION, TriadDiffReport, TriadDomainKind,
    TriadDomainSummary, assemble_triad_report,
};
pub use triad_diff_mismatch_and_budget_bounds::{
    MAX_TRIAD_COMPARISON_BUDGET, TRIAD_BPS_SCALE, TRIAD_DIFF_BOUNDS_KANI_HARNESS_COUNT,
    TriadDiffBoundsError, TriadParityAccounting, check_triad_parity_accounting_pure,
    clamp_mismatch_threshold_bps_pure, evaluate_domain_checks_strict, evaluate_triad_parity_pure,
    mismatch_rate_bps_pure,
};

/// Typed errors emitted by the unified 3-domain differential regression harness.
#[derive(Debug, Error)]
pub enum DiffTriadError {
    /// Render differential suite or metric evaluation failed.
    #[error("render domain error: {0}")]
    Render(#[from] ef_diff_render::DiffRenderError),
    /// XMage/Forge/MTGO/Cockatrice cross-log oracle failed.
    #[error("xmage log oracle error: {0}")]
    XmageOracle(#[from] ef_xmage_log_oracle::XmageOracleError),
    /// Headless Bevy GUI/AccessKit suite failed.
    #[error("gui domain error: {0}")]
    Gui(#[from] ef_diff_gui::DiffGuiError),
    /// Accessibility telemetry HUD or WCAG validation failed.
    #[error("telemetry hud error: {0}")]
    TelemetryHud(#[from] ef_arena_telemetry_hud::TelemetryHudError),
    /// Color hex parsing or contrast evaluation failed.
    #[error("accessibility color error: {0}")]
    Accessibility(#[from] ef_arena_telemetry_hud::AccessibilityError),
    /// JSON serialization failed.
    #[error("triad report serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}

/// Top-level configuration spanning all three differential regression domains.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TriadConfig {
    /// Render domain configuration.
    pub render: RenderDomainConfig,
    /// Gameplay/rules domain configuration.
    pub gameplay: GameplayDomainConfig,
    /// GUI/AccessKit domain configuration.
    pub gui: GuiDomainConfig,
}

/// Executes all three differential verification domains and returns a fail-closed
/// [`TriadDiffReport`].
pub fn run_diff_triad(cfg: &TriadConfig) -> Result<TriadDiffReport, DiffTriadError> {
    let render = run_render_domain(&cfg.render)?;
    let gameplay = run_gameplay_domain(&cfg.gameplay)?;
    let gui = run_gui_domain(&cfg.gui)?;
    Ok(assemble_triad_report(render, gameplay, gui))
}

/// Executes the canonical default 3-domain differential regression showcase.
///
/// Never panics on runtime errors: if any domain fails to initialize, returns a
/// fail-closed [`TriadDiffReport`] with `all_domains_passed == false` and the
/// error detail recorded in `failure_reasons`.
#[must_use]
pub fn run_diff_triad_harness_showcase() -> TriadDiffReport {
    let cfg = TriadConfig::default();
    match run_diff_triad(&cfg) {
        Ok(report) => report,
        Err(err) => failed_showcase_report(&err.to_string()),
    }
}

/// Serializes [`run_diff_triad_harness_showcase`] as deterministic pretty JSON.
pub fn run_diff_triad_harness_showcase_json() -> Result<String, DiffTriadError> {
    let report = run_diff_triad_harness_showcase();
    Ok(serde_json::to_string_pretty(&report)?)
}

fn failed_showcase_report(reason: &str) -> TriadDiffReport {
    let render = RenderDomainReport {
        status: DomainStatus::Failed,
        checks_passed: 0,
        checks_total: 4,
        regression_delta_count: 1,
        resolution: 0,
        scene_comparisons: 0,
        min_psnr_db: 0.0,
        min_ssim: 0.0,
        max_perceptual_edge_err: 0.0,
        nan_or_inf_count: 0,
        heatmap_png_bytes: 0,
        heatmap_png_valid: false,
        arena_soak_frames: 0,
        arena_leaked_bytes: 0,
        render_suite_hash: 0,
        arena_digest: 0,
        domain_digest: 0,
        failure_reasons: vec![reason.to_owned()],
    };
    let gameplay = GameplayDomainReport {
        status: DomainStatus::Failed,
        checks_passed: 0,
        checks_total: 5,
        regression_delta_count: 1,
        oracles_executed: 0,
        cross_log_fixtures_parsed: 0,
        total_divergences: 0,
        fuzz_steps_executed: 0,
        rfc6901_probe_deltas: 0,
        replay_deterministic: false,
        loop_guard_verified: false,
        gameplay_suite_hash: 0,
        fuzz_hash: 0,
        xmage_oracle_digest: 0,
        domain_digest: 0,
        failure_reasons: vec![reason.to_owned()],
    };
    let gui = GuiDomainReport {
        status: DomainStatus::Failed,
        checks_passed: 0,
        checks_total: 4,
        regression_delta_count: 1,
        gui_scenarios_executed: 0,
        total_a11y_violations: 0,
        wcag_profiles_passed: 0,
        wcag_profiles_total: 5,
        global_min_contrast_x100: 0,
        clarity_token_count: 0,
        clarity_cluster_count: 0,
        estimated_draw_calls: 0,
        draw_call_budget: 0,
        instant_skip_devices_verified: 0,
        max_skip_latency_ms: 0,
        guidance_matrix_distinct: false,
        clarity_collapse_ok: false,
        instant_skip_zero_ms: false,
        gui_suite_hash: 0,
        domain_digest: 0,
        failure_reasons: vec![reason.to_owned()],
    };
    assemble_triad_report(render, gameplay, gui)
}
