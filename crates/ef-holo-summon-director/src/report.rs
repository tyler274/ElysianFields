//! Deterministic showcase runner and typed JSON report export for `[G47.4]` wiring.

use serde::{Deserialize, Serialize};

use crate::camera::{CameraKeyframe, CameraRailSpline, CameraSafeZone};
use crate::director::{HoloSummonPlayer, SummonRequest, compile_holo_summon, validate_holo_summon};
use crate::error::{HoloSummonError, Result};
use crate::hash::{FNV_OFFSET_BASIS, fnv_bool, fnv_u64};
use crate::types::{PaceMode, StageSlotHook, SummonPhase, SummonTier};

/// Deterministic showcase seed identifying the G47.1 holographic summon report.
pub const SHOWCASE_SEED: u64 = 0x4747_0001_484F_4C4F;

/// Per-`(tier, pace_mode)` summary entry embedded inside [`HoloSummonDirectorReport`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TierShowcaseEntry {
    /// Summon spectacle tier.
    pub tier: SummonTier,
    /// Playback pace mode.
    pub pace_mode: PaceMode,
    /// Compiled duration in milliseconds.
    pub total_duration_ms: u64,
    /// Blocking duration in milliseconds (`0` under `InstantTacticalSkip`).
    pub blocking_duration_ms: u64,
    /// Total keyframes emitted in this timeline.
    pub keyframe_count: usize,
    /// Peak particle count across all phases.
    pub peak_phase_particles: u32,
    /// Total hitstop duration across all phases.
    pub total_hitstop_ms: u32,
    /// True iff all sampled camera poses cleared safe-zone bounds and HUD boxes.
    pub clearance_ok: bool,
    /// True iff hitstop and particle budgets stayed within tier caps.
    pub budget_ok: bool,
    /// Bit-exact final board state digest.
    pub final_board_digest: u64,
    /// True iff `final_board_digest` matched the `Cinematic` baseline digest for this tier.
    pub skip_parity_ok: bool,
    /// Deterministic 64-bit FNV-1a digest of the compiled timeline.
    pub digest: u64,
}

/// Complete deterministic showcase verification report for `ef-holo-summon-director`.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoloSummonDirectorReport {
    /// Deterministic showcase seed.
    pub seed: u64,
    /// Total compiled `(tier, pace_mode)` timelines (`5 x 3 = 15`).
    pub total_entries: usize,
    /// Number of summon tiers exercised.
    pub tier_count: usize,
    /// Number of pace modes exercised.
    pub pace_mode_count: usize,
    /// Total keyframes compiled across all entries.
    pub total_keyframes: usize,
    /// True iff every compiled sequence passed chronological ordering validation.
    pub all_sorted_chronologically: bool,
    /// True iff every `InstantTacticalSkip` entry enforced `0 ms` duration and blocking time.
    pub all_skip_modes_zero_ms: bool,
    /// True iff every camera rail cleared the arena safe-zone envelope.
    pub all_safe_zones_clear: bool,
    /// True iff every timeline respected hitstop and particle budgets.
    pub all_budgets_within_cap: bool,
    /// True iff `Cinematic`, `FastTurbo`, `InstantTacticalSkip`, and mid-playback skip
    /// produced bit-exact identical final board digests for every tier.
    pub all_final_board_digests_match: bool,
    /// True iff Boss Phase 2 transformation mutated form ID and emitted mandatory stinger.
    pub boss_phase2_verified: bool,
    /// True iff Aeon Epiphany tier compiled within budget and safe-zone bounds.
    pub aeon_epiphany_verified: bool,
    /// True iff an intentionally clipping camera rail was rejected by safe-zone validation.
    pub rejected_clipping_verified: bool,
    /// Aggregate invariant status (`true` iff all checks passed).
    pub all_invariants_passed: bool,
    /// Per-entry summaries in deterministic order.
    pub entries: Vec<TierShowcaseEntry>,
    /// Deterministic 64-bit FNV-1a suite digest sealing the report.
    pub suite_digest: u64,
}

/// Runs the deterministic G47.1 showcase returning a typed [`Result<HoloSummonDirectorReport>`].
pub fn try_run_holo_summon_director_showcase() -> Result<HoloSummonDirectorReport> {
    let safe_zone = CameraSafeZone::tabletop_default();
    let mut entries = Vec::with_capacity(SummonTier::ALL.len() * PaceMode::ALL.len());
    let mut total_keyframes = 0_usize;
    let mut all_sorted_chronologically = true;
    let mut all_skip_modes_zero_ms = true;
    let mut all_safe_zones_clear = true;
    let mut all_budgets_within_cap = true;
    let mut all_final_board_digests_match = true;
    let mut boss_phase2_verified = false;
    let mut aeon_epiphany_verified = false;

    for (idx, &tier) in SummonTier::ALL.iter().enumerate() {
        let card_id = 47_001_u64 + (idx as u64);
        let slot = StageSlotHook::ALL[(idx + 1) % StageSlotHook::ALL.len()];
        let mut tier_baseline_digest: Option<u64> = None;

        for &pace_mode in &PaceMode::ALL {
            let req = SummonRequest::canonical(
                format!("showcase_{}_{}", tier.label(), pace_mode.label()),
                format!("actor_{}", tier.label()),
                card_id,
                tier,
                pace_mode,
                slot,
            );
            let compiled = compile_holo_summon(&req, &safe_zone)?;
            validate_holo_summon(&compiled)?;

            let sorted = compiled
                .keyframes
                .windows(2)
                .all(|w| w[0].time_ms <= w[1].time_ms);
            all_sorted_chronologically &= sorted;
            all_safe_zones_clear &= compiled.clearance_audit.all_clear;
            all_budgets_within_cap &= compiled.budget_audit.all_within_budget;

            if pace_mode == PaceMode::InstantTacticalSkip {
                all_skip_modes_zero_ms &= compiled.total_duration_ms == 0
                    && compiled.blocking_duration_ms == 0
                    && compiled.skip_instant;
            }

            let skip_parity_ok = match tier_baseline_digest {
                None => {
                    tier_baseline_digest = Some(compiled.final_board_digest);
                    // Also verify mid-playback 0 ms instant skip parity against Cinematic.
                    let mut player = HoloSummonPlayer::new(compiled.clone());
                    let _ = player.step_ms(compiled.total_duration_ms / 3);
                    let settled = player.trigger_instant_skip();
                    settled.blocking_after_skip_ms == 0
                        && settled.final_board_digest == compiled.final_board_digest
                }
                Some(expected) => compiled.final_board_digest == expected,
            };
            all_final_board_digests_match &= skip_parity_ok;

            if tier == SummonTier::BossPhase2 && pace_mode == PaceMode::Cinematic {
                boss_phase2_verified = compiled.final_board.active_form_id
                    == "boss_form_phase2_awakened"
                    && compiled.boss_phase2.is_some()
                    && skip_parity_ok;
            }
            if tier == SummonTier::AeonEpiphany && pace_mode == PaceMode::Cinematic {
                aeon_epiphany_verified = compiled.clearance_audit.all_clear
                    && compiled.budget_audit.all_within_budget
                    && skip_parity_ok;
            }

            total_keyframes = total_keyframes.saturating_add(compiled.keyframes.len());
            entries.push(TierShowcaseEntry {
                tier,
                pace_mode,
                total_duration_ms: compiled.total_duration_ms,
                blocking_duration_ms: compiled.blocking_duration_ms,
                keyframe_count: compiled.keyframes.len(),
                peak_phase_particles: compiled.budget_audit.peak_phase_particles,
                total_hitstop_ms: compiled.budget_audit.total_hitstop_ms,
                clearance_ok: compiled.clearance_audit.all_clear,
                budget_ok: compiled.budget_audit.all_within_budget,
                final_board_digest: compiled.final_board_digest,
                skip_parity_ok,
                digest: compiled.digest,
            });
        }
    }

    let clipping_rail = CameraRailSpline {
        keyframes: vec![
            CameraKeyframe {
                time_norm: 0.0,
                position: [0.0, 9.5, 12.2],
                look_at: [0.0, 0.0, 0.0],
                fov_deg: 52.0,
                shake_intensity: 0.0,
                phase: SummonPhase::CardZoom,
                hologram_progress: 0.0,
                label: "clip_start".to_owned(),
            },
            CameraKeyframe {
                time_norm: 1.0,
                position: [0.0, 0.4, 2.0],
                look_at: [0.0, 0.0, 0.0],
                fov_deg: 52.0,
                shake_intensity: 0.0,
                phase: SummonPhase::Completed,
                hologram_progress: 1.0,
                label: "clip_too_low".to_owned(),
            },
        ],
    };
    let rejected_clipping_verified = matches!(
        clipping_rail.validate(&safe_zone),
        Err(HoloSummonError::SafeZoneClipping { .. })
    );

    let all_invariants_passed = all_sorted_chronologically
        && all_skip_modes_zero_ms
        && all_safe_zones_clear
        && all_budgets_within_cap
        && all_final_board_digests_match
        && boss_phase2_verified
        && aeon_epiphany_verified
        && rejected_clipping_verified;

    let mut suite_digest = FNV_OFFSET_BASIS;
    fnv_u64(&mut suite_digest, SHOWCASE_SEED);
    for entry in &entries {
        fnv_u64(&mut suite_digest, entry.digest);
        fnv_u64(&mut suite_digest, entry.final_board_digest);
        fnv_bool(&mut suite_digest, entry.skip_parity_ok);
    }
    fnv_bool(&mut suite_digest, all_invariants_passed);

    Ok(HoloSummonDirectorReport {
        seed: SHOWCASE_SEED,
        total_entries: entries.len(),
        tier_count: SummonTier::ALL.len(),
        pace_mode_count: PaceMode::ALL.len(),
        total_keyframes,
        all_sorted_chronologically,
        all_skip_modes_zero_ms,
        all_safe_zones_clear,
        all_budgets_within_cap,
        all_final_board_digests_match,
        boss_phase2_verified,
        aeon_epiphany_verified,
        rejected_clipping_verified,
        all_invariants_passed,
        entries,
        suite_digest,
    })
}

/// Runs the deterministic G47.1 showcase and returns [`HoloSummonDirectorReport`].
///
/// # Panics
///
/// Panics only if an internal showcase invariant unexpectedly fails.
#[must_use]
pub fn run_holo_summon_director_showcase() -> HoloSummonDirectorReport {
    try_run_holo_summon_director_showcase()
        .expect("G47.1 holo summon director showcase must succeed")
}

/// Runs the deterministic G47.1 showcase and serializes the report as pretty JSON.
///
/// # Panics
///
/// Panics only if showcase execution or JSON serialization unexpectedly fails.
#[must_use]
pub fn run_holo_summon_director_showcase_json() -> String {
    try_run_holo_summon_director_showcase()
        .and_then(|r| {
            serde_json::to_string_pretty(&r)
                .map_err(|e| HoloSummonError::Serialization(e.to_string()))
        })
        .expect("G47.1 holo summon director showcase JSON must serialize")
}
