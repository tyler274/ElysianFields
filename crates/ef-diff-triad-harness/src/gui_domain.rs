//! GUI and Accessibility domain differential runner composing `ef-diff-gui`,
//! `ef-arena-telemetry-hud`, and `ef-playable-shell`.

use ef_arena_telemetry_hud::{
    ColorVisionProfile, WCAG_AA_MIN_CONTRAST_X100, WCAG_AAA_MIN_CONTRAST_X100,
    build_arena_telemetry_hud, compute_wcag_contrast_ratio_x100,
};
use ef_diff_gui::run_gui_diff_suite;
use ef_playable_shell::{InputRouter, RawGamepadButton, ShellCommand, ShellError};
use serde::{Deserialize, Serialize};

use crate::DiffTriadError;
use crate::report::{DomainStatus, Fnv1a64, TriadDomainKind, TriadDomainSummary};

/// Default token density exercised by the clarity-collapse regression check.
pub const DEFAULT_CLARITY_TOKEN_COUNT: u32 = 1024;

/// Configuration for the GUI and AccessKit differential verification domain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuiDomainConfig {
    /// Battlefield token count used to verify clarity collapse (`1024` by default).
    pub clarity_token_count: u32,
    /// Simulated hesitation interval in seconds fed to the coaching hint prioritizer.
    pub hesitation_secs: u32,
    /// Optional foreground `#RRGGBB` probe checked against the standard HUD background.
    pub injected_wcag_fg_hex: Option<String>,
    /// Optional skip latency override (ms) simulating a non-zero blocking skip regression.
    pub injected_skip_latency_ms: Option<u64>,
}

impl Default for GuiDomainConfig {
    fn default() -> Self {
        Self {
            clarity_token_count: DEFAULT_CLARITY_TOKEN_COUNT,
            hesitation_secs: 60,
            injected_wcag_fg_hex: None,
            injected_skip_latency_ms: None,
        }
    }
}

/// Consolidated metrics and pass/fail verdict for the GUI/AccessKit domain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuiDomainReport {
    /// Fail-closed verdict for the GUI/AccessKit domain.
    pub status: DomainStatus,
    /// Number of sub-checks passed.
    pub checks_passed: usize,
    /// Total sub-checks evaluated.
    pub checks_total: usize,
    /// Number of detected regression deltas (must be `0` to pass).
    pub regression_delta_count: usize,
    /// Number of headless `ef-diff-gui` scenarios verified (`4`).
    pub gui_scenarios_executed: usize,
    /// Total AccessKit and dormant-clinic isolation violations reported.
    pub total_a11y_violations: usize,
    /// Number of color-vision profiles that passed WCAG AA/AAA + unique shape glyph checks.
    pub wcag_profiles_passed: usize,
    /// Total color-vision profiles evaluated (`5`).
    pub wcag_profiles_total: usize,
    /// Lowest WCAG 2.1 contrast ratio (`x100`) observed across all profiles (and any probe).
    pub global_min_contrast_x100: u32,
    /// Token count evaluated for clarity collapse (`1024`).
    pub clarity_token_count: u32,
    /// Number of visual clusters produced after clarity collapse.
    pub clarity_cluster_count: u32,
    /// Estimated draw calls after clarity collapse.
    pub estimated_draw_calls: u32,
    /// Configured draw-call ceiling.
    pub draw_call_budget: u32,
    /// Number of input devices verified for `0 ms` instant skip (`4`).
    pub instant_skip_devices_verified: usize,
    /// Maximum skip latency observed in milliseconds (`0` required).
    pub max_skip_latency_ms: u64,
    /// Whether all 4 guidance tiers remained pairwise distinct in AccessKit snapshots.
    pub guidance_matrix_distinct: bool,
    /// Whether 1,024-token clarity collapsed into `TacticalFlatOverlay` within draw budget.
    pub clarity_collapse_ok: bool,
    /// Whether `0 ms` instant skip and non-zero remap rejection both held.
    pub instant_skip_zero_ms: bool,
    /// FNV-1a digest from `ef-diff-gui`.
    pub gui_suite_hash: u64,
    /// Combined deterministic FNV-1a digest for the GUI/AccessKit domain.
    pub domain_digest: u64,
    /// Failure diagnostics (empty when passed).
    pub failure_reasons: Vec<String>,
}

impl GuiDomainReport {
    /// Projects this domain report into a uniform [`TriadDomainSummary`].
    #[must_use]
    pub fn summary(&self) -> TriadDomainSummary {
        TriadDomainSummary {
            domain: TriadDomainKind::GuiA11y,
            status: self.status,
            checks_passed: self.checks_passed,
            checks_total: self.checks_total,
            regression_delta_count: self.regression_delta_count,
            domain_digest: self.domain_digest,
            failure_reasons: self.failure_reasons.clone(),
        }
    }
}

/// Evaluates an arbitrary foreground/background hex pair against the WCAG AA `4.5:1` floor.
pub fn probe_wcag_aa_contrast(fg_hex: &str, bg_hex: &str) -> Result<(u32, bool), DiffTriadError> {
    let ratio_x100 = compute_wcag_contrast_ratio_x100(fg_hex, bg_hex)?;
    Ok((ratio_x100, ratio_x100 >= WCAG_AA_MIN_CONTRAST_X100))
}

/// Executes all GUI/AccessKit domain checks: headless AccessKit node/action parity,
/// WCAG AA/AAA contrast across 5 color-vision profiles, 1,024-token clarity collapse,
/// and `0 ms` instant skip guarantee across all 4 input device families.
pub fn run_gui_domain(cfg: &GuiDomainConfig) -> Result<GuiDomainReport, DiffTriadError> {
    let gui_suite = run_gui_diff_suite()?;

    let mut wcag_profiles_passed = 0_usize;
    let wcag_profiles_total = ColorVisionProfile::ALL.len();
    let mut global_min_contrast_x100 = u32::MAX;
    let mut clarity_cluster_count = 0_u32;
    let mut estimated_draw_calls = 0_u32;
    let mut draw_call_budget = 0_u32;
    let mut clarity_collapse_ok = true;
    let mut hud_digest_acc = Fnv1a64::new();
    let mut wcag_failures = Vec::new();

    for profile in ColorVisionProfile::ALL {
        let hud = build_arena_telemetry_hud(profile, cfg.clarity_token_count, cfg.hesitation_secs)?;
        let required_min = if profile == ColorVisionProfile::HighContrast {
            WCAG_AAA_MIN_CONTRAST_X100
        } else {
            WCAG_AA_MIN_CONTRAST_X100
        };
        global_min_contrast_x100 = global_min_contrast_x100.min(hud.min_contrast_ratio_x100);
        hud_digest_acc.write_u64(hud.digest);

        if hud.min_contrast_ratio_x100 >= required_min && hud.all_shape_glyphs_unique {
            wcag_profiles_passed += 1;
        } else {
            wcag_failures.push(format!(
                "profile `{}` failed WCAG/glyph audit (contrast={}/100, required={}/100, unique_glyphs={})",
                profile.as_str(),
                hud.min_contrast_ratio_x100,
                required_min,
                hud.all_shape_glyphs_unique
            ));
        }

        if profile == ColorVisionProfile::Standard {
            let lod = &hud.hud_lod_telemetry;
            clarity_cluster_count = lod.cluster_count;
            estimated_draw_calls = lod.estimated_draw_calls;
            draw_call_budget = lod.draw_call_budget;
            let flat_mode = format!("{:?}", lod.active_clarity_mode) == "TacticalFlatOverlay";
            clarity_collapse_ok = lod.budget_ok
                && lod.token_count == cfg.clarity_token_count
                && lod.cluster_count < lod.token_count
                && lod.estimated_draw_calls <= lod.draw_call_budget
                && (cfg.clarity_token_count < 800 || flat_mode);
        }
    }

    let mut wcag_probe_failed = false;
    if let Some(fg_hex) = &cfg.injected_wcag_fg_hex {
        let (ratio_x100, ok) =
            probe_wcag_aa_contrast(fg_hex, ColorVisionProfile::Standard.background_hex())?;
        global_min_contrast_x100 = global_min_contrast_x100.min(ratio_x100);
        if !ok {
            wcag_probe_failed = true;
            wcag_failures.push(format!(
                "injected WCAG probe `{fg_hex}` contrast {ratio_x100}/100 below AA floor {WCAG_AA_MIN_CONTRAST_X100}/100"
            ));
        }
    }
    if global_min_contrast_x100 == u32::MAX {
        global_min_contrast_x100 = 0;
    }

    // Verify 0 ms instant skip and fail-closed remap guard across all 4 input device families.
    let mut router = InputRouter::default();
    let skip_audit = router.audit_instant_skip_guarantee();
    let kb_audit = router.audit_keyboard_only_parity();
    let non_zero_remap_rejected = matches!(
        router.bindings.remap_gamepad(
            RawGamepadButton::West,
            ShellCommand::SkipInstant { latency_ms: 1 }
        ),
        Err(ShellError::SkipLatencyViolation { latency_ms: 1 })
    );
    let max_skip_latency_ms = cfg
        .injected_skip_latency_ms
        .unwrap_or(skip_audit.max_skip_latency_ms);
    let instant_skip_zero_ms = skip_audit.zero_ms_skip_guaranteed
        && max_skip_latency_ms == 0
        && non_zero_remap_rejected
        && kb_audit.all_interactions_keyboard_reachable;

    let mut checks_total = 0_usize;
    let mut checks_passed = 0_usize;
    let mut regression_delta_count = 0_usize;
    let mut failure_reasons = Vec::new();

    // Check 1: Headless Bevy AccessKit node/action parity and guidance-tier matrix.
    checks_total += 1;
    if gui_suite.passed
        && gui_suite.guidance_matrix_distinct
        && gui_suite.total_a11y_violations == 0
    {
        checks_passed += 1;
    } else {
        let delta = gui_suite.total_a11y_violations.max(1);
        regression_delta_count = regression_delta_count.saturating_add(delta);
        failure_reasons.push(format!(
            "GUI AccessKit suite failed (passed={}, guidance_distinct={}, a11y_violations={})",
            gui_suite.passed, gui_suite.guidance_matrix_distinct, gui_suite.total_a11y_violations
        ));
    }

    // Check 2: WCAG AA/AAA contrast across all 5 color-vision profiles (+ optional probe).
    checks_total += 1;
    if wcag_profiles_passed == wcag_profiles_total && !wcag_probe_failed {
        checks_passed += 1;
    } else {
        let delta = wcag_profiles_total
            .saturating_sub(wcag_profiles_passed)
            .saturating_add(usize::from(wcag_probe_failed));
        regression_delta_count = regression_delta_count.saturating_add(delta.max(1));
        failure_reasons.extend(wcag_failures);
    }

    // Check 3: 1,024-token clarity collapse within draw-call budget.
    checks_total += 1;
    if clarity_collapse_ok {
        checks_passed += 1;
    } else {
        regression_delta_count = regression_delta_count.saturating_add(1);
        failure_reasons.push(format!(
            "clarity collapse failed for {} tokens (clusters={clarity_cluster_count}, draw_calls={estimated_draw_calls}/{draw_call_budget})",
            cfg.clarity_token_count
        ));
    }

    // Check 4: 0 ms instant skip guarantee and keyboard-only parity.
    checks_total += 1;
    if instant_skip_zero_ms {
        checks_passed += 1;
    } else {
        regression_delta_count = regression_delta_count.saturating_add(1);
        failure_reasons.push(format!(
            "instant skip / keyboard parity failed (devices={}, max_latency_ms={max_skip_latency_ms}, kb_ok={}, remap_guard={non_zero_remap_rejected})",
            skip_audit.verified_devices.len(),
            kb_audit.all_interactions_keyboard_reachable
        ));
    }

    let status = DomainStatus::from_outcome(checks_passed == checks_total, regression_delta_count);

    let mut hasher = Fnv1a64::new();
    hasher.write_str(TriadDomainKind::GuiA11y.as_str());
    hasher.write_bool(status.is_passed());
    hasher.write_usize(gui_suite.scenarios.len());
    hasher.write_usize(gui_suite.total_a11y_violations);
    hasher.write_bool(gui_suite.guidance_matrix_distinct);
    hasher.write_usize(wcag_profiles_passed);
    hasher.write_usize(wcag_profiles_total);
    hasher.write_u32(global_min_contrast_x100);
    hasher.write_u32(cfg.clarity_token_count);
    hasher.write_u32(clarity_cluster_count);
    hasher.write_u32(estimated_draw_calls);
    hasher.write_u32(draw_call_budget);
    hasher.write_bool(clarity_collapse_ok);
    hasher.write_usize(skip_audit.verified_devices.len());
    hasher.write_u64(max_skip_latency_ms);
    hasher.write_bool(instant_skip_zero_ms);
    hasher.write_u64(gui_suite.suite_hash);
    hasher.write_u64(hud_digest_acc.finish());
    hasher.write_usize(regression_delta_count);

    Ok(GuiDomainReport {
        status,
        checks_passed,
        checks_total,
        regression_delta_count,
        gui_scenarios_executed: gui_suite.scenarios.len(),
        total_a11y_violations: gui_suite.total_a11y_violations,
        wcag_profiles_passed,
        wcag_profiles_total,
        global_min_contrast_x100,
        clarity_token_count: cfg.clarity_token_count,
        clarity_cluster_count,
        estimated_draw_calls,
        draw_call_budget,
        instant_skip_devices_verified: skip_audit.verified_devices.len(),
        max_skip_latency_ms,
        guidance_matrix_distinct: gui_suite.guidance_matrix_distinct,
        clarity_collapse_ok,
        instant_skip_zero_ms,
        gui_suite_hash: gui_suite.suite_hash,
        domain_digest: hasher.finish(),
        failure_reasons,
    })
}
