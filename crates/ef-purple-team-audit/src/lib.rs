//! Independent purple-team adversarial security audit helpers and zero-escape Kani proof
//! models covering bot AI draw odds, LLM prompt/decision validation, decklist import hygiene,
//! Rule-0 policy precedence, corpus redaction determinism, kinetic SFX safety bounds,
//! weather dynamics safety mirrors, and 3D ray-traced audio / binaural DSP hardening.

#![forbid(unsafe_code)]

pub mod kani_proofs;
pub mod weather_audio_audit;

use serde::{Deserialize, Serialize};

pub use kani_proofs::{
    BAN_FLAG_DISABLE, BAN_FLAG_HOUSE, BAN_FLAG_STANDARD, BAN_FLAG_UNBANNED, KANI_HARNESS_COUNT,
    WAV_HEADER_BYTES, checked_wav_total_len, closed_visibility_non_leaking,
    hypergeom_domain_is_valid, model_hypergeom_bounds_u8, model_pan_gains_are_bounded,
    project_visibility_record, rule0_card_is_banned_flags,
};
pub use weather_audio_audit::{
    LatencyStatsUs, MirrorLightningMode, MirrorLightningPhase, MirrorLightningSample,
    MirrorLightningScheduler, MirrorThunderEvent, MirrorWeatherDirector, MirrorWeatherParameters,
    MirrorWetnessOdeParams, MirrorWetnessState, REDUCED_MOTION_MAX_FLASH_DELTA,
    REDUCED_MOTION_MAX_FLASH_LEVEL, REDUCED_MOTION_MIN_COOLDOWN_S,
    WEATHER_AUDIO_KANI_HARNESS_COUNT, WEATHER_SPEED_OF_SOUND_MPS, check_real_audio_safety_bounds,
    check_real_doppler_bounds, check_real_fdn_feedback_gain, check_reduced_motion_flash_caps,
    check_thunder_delay_monotone, check_wetness_ode_step_bounds, compute_latency_stats_us,
    mirror_clamp_finite, mirror_conservative_flux_transfer, mirror_effective_rain_intake,
    mirror_evaluate_face_wetness, mirror_evaluate_flash_envelope, mirror_thunder_delay_seconds,
    weather_audio_findings,
};

/// Severity classification matching the companion security audit report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditSeverity {
    /// Informational defense-in-depth note.
    Info,
    /// Low-severity hardening or trust-boundary gap.
    Low,
    /// Medium-severity availability, integrity, or bypass risk.
    Medium,
    /// High-severity confidentiality, legality, or crash risk.
    High,
}

/// Structured record describing one purple-team audit finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditFinding {
    /// Stable finding identifier (e.g. `"PT-001"`).
    pub id: String,
    /// Severity level.
    pub severity: AuditSeverity,
    /// Audited crate and module name.
    pub target: String,
    /// Concise pure-ASCII summary.
    pub summary: String,
    /// Whether the audited code required remediation.
    pub remediation_required: bool,
}

/// Deterministic summary of the standalone audit crate's model checks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PurpleTeamAuditSummary {
    /// Count of `#[cfg(kani)]` proof harnesses in this crate (zero assumption escapes).
    pub kani_harness_count: usize,
    /// Number of pure-Rust model self-checks passed.
    pub model_checks_passed: usize,
    /// Total number of pure-Rust model self-checks executed.
    pub model_checks_total: usize,
    /// Whether every model self-check passed.
    pub all_model_checks_passed: bool,
}

/// Runs deterministic witness checks for all modeled invariants proven in [`kani_proofs`].
#[must_use]
pub fn run_purple_team_model_summary() -> PurpleTeamAuditSummary {
    let checks = [
        model_pan_gains_are_bounded(0.0),
        model_pan_gains_are_bounded(-1.0),
        model_pan_gains_are_bounded(1.0),
        model_pan_gains_are_bounded(f32::NAN),
        model_pan_gains_are_bounded(f32::INFINITY),
        model_pan_gains_are_bounded(-1.0e9),
        model_hypergeom_bounds_u8(0, 0, 0, 0),
        model_hypergeom_bounds_u8(10, 4, 3, 2),
        model_hypergeom_bounds_u8(5, 9, 2, 1),
        rule0_card_is_banned_flags(
            BAN_FLAG_DISABLE | BAN_FLAG_STANDARD | BAN_FLAG_UNBANNED | BAN_FLAG_HOUSE,
        ),
        !rule0_card_is_banned_flags(BAN_FLAG_DISABLE | BAN_FLAG_STANDARD),
        closed_visibility_non_leaking([1, 2, 3, 4], [5, 6, 7, 8], [9, 10], [11, 12]),
        checked_wav_total_len(0) == Some(WAV_HEADER_BYTES),
        checked_wav_total_len(u32::MAX).is_none(),
    ];
    let model_checks_total = checks.len();
    let model_checks_passed = checks.iter().filter(|&&ok| ok).count();

    PurpleTeamAuditSummary {
        kani_harness_count: KANI_HARNESS_COUNT,
        model_checks_passed,
        model_checks_total,
        all_model_checks_passed: model_checks_passed == model_checks_total,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_summary_passes_all_checks() {
        let summary = run_purple_team_model_summary();
        assert_eq!(summary.kani_harness_count, KANI_HARNESS_COUNT);
        assert!(summary.all_model_checks_passed);
        assert_eq!(summary.model_checks_passed, summary.model_checks_total);

        let json = serde_json::to_string(&summary).expect("serialize summary");
        let back: PurpleTeamAuditSummary =
            serde_json::from_str(&json).expect("deserialize summary");
        assert_eq!(back, summary);
    }
}
