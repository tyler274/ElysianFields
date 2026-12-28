#![forbid(unsafe_code)]
//! Live headless Bevy `0.20.1` playable arena slice uniting player onboarding,
//! adaptive tutorial hand-holding, tabletop UX framing, 1,000-token GPU swarm clarity,
//! 5-profile WCAG accessibility narration, 3D summon triggers, and statically verified
//! ECS wave scheduling.

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod schedule_audit;
pub mod session;
pub mod slice_turn_and_legal_action_bounds;
pub mod swarm_clarity;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::ArenaPlayableSliceBevyPlugin;

use ef_arena_telemetry_hud::TelemetryHudError;
use ef_ecs_verifier::VerifierError;
use ef_gpu_ecs_swarms::SwarmError;
use ef_live_client_loop::ClientError;
use ef_mtg_tutorial::DirectorError;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use schedule_audit::{
    BevyWaveExecutionSummary, PlayableScheduleAuditReport, build_playable_slice_schedule,
    build_unsynced_slice_hazard_probe, run_bevy_wave_execution_check, run_playable_schedule_audit,
};
pub use session::{
    DEFAULT_PLAYER_NAME, DEFAULT_SLICE_SEED, MAX_PLAYABLE_FRAME_TOKENS, MatchTableFrameSummary,
    PlayableSessionReport, SlicePhase, TutorialWalkthroughSummary, build_playable_table_frame,
    run_playable_arena_session, run_tutorial_walkthrough,
};
pub use slice_turn_and_legal_action_bounds::{
    DEFAULT_SLICE_STARTING_LIFE, DEFAULT_SLICE_TURN_CAP, MAX_SLICE_HAND_SIZE, MAX_SLICE_LIFE,
    MAX_SLICE_TURNS, MIN_SLICE_LIFE, SLICE_BOUNDS_KANI_HARNESS_COUNT, SLICE_DEFAULT_HAND_LIMIT,
    SliceBoundsError, apply_life_delta_clamped_pure, clamp_hand_size_pure, clamp_life_total_pure,
    clamp_slice_turn_cap_pure, validate_hand_size_pure, validate_legal_action_index_pure,
    validate_slice_turn_pure,
};
pub use swarm_clarity::{
    SWARM_BRIDGE_FRAMES, SWARM_FOIL_COUNT, SWARM_STRAND_COUNT, SWARM_TOKEN_COUNT, SWARM_VFX_COUNT,
    SummonBridgeSummary, SwarmClarityBridgeReport, WcagProfileCheck, audit_all_wcag_profiles,
    run_swarm_clarity_bridge,
};

/// Typed errors emitted by the playable arena slice showcase and subsystems.
#[derive(Debug, Error)]
pub enum PlayableSliceError {
    /// Invalid configuration or boundary parameter.
    #[error("invalid playable slice configuration: {0}")]
    InvalidConfig(&'static str),
    /// Synthesizing an `ArenaTableLayoutFrame` failed JSON decoding.
    #[error("table frame synthesis failed: {0}")]
    FrameSynthesis(String),
    /// Tutorial walkthrough ended without completing every step of the active lesson.
    #[error("tutorial lesson `{lesson}` did not complete cleanly")]
    TutorialIncomplete {
        /// Identifier of the incomplete lesson.
        lesson: String,
    },
    /// Upstream `ef-live-client-loop` error.
    #[error("client loop error: {0}")]
    ClientLoop(#[from] ClientError),
    /// Upstream `ef-mtg-tutorial` director error.
    #[error("tutorial director error: {0}")]
    TutorialDirector(#[from] DirectorError),
    /// Upstream `ef-gpu-ecs-swarms` error.
    #[error("gpu swarm error: {0}")]
    Swarm(#[from] SwarmError),
    /// Upstream `ef-arena-telemetry-hud` error.
    #[error("telemetry HUD error: {0}")]
    TelemetryHud(#[from] TelemetryHudError),
    /// Upstream `ef-ecs-verifier` error.
    #[error("ECS schedule verifier error: {0}")]
    EcsVerifier(#[from] VerifierError),
}

/// Consolidated deterministic report emitted by [`run_playable_arena_slice_showcase`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayableArenaSliceReport {
    /// End-to-end onboarding -> tutorial -> match -> victory -> rematch session report.
    pub session: PlayableSessionReport,
    /// 1,000-token GPU swarm + 5 WCAG profile + 3D summon bridge report.
    pub swarm_clarity: SwarmClarityBridgeReport,
    /// Static and runtime Bevy `ecs` wave conflict-freedom audit report.
    pub schedule_audit: PlayableScheduleAuditReport,
    /// `true` only when session, swarm clarity, WCAG profiles, summon bridge, and schedule audit all passed.
    pub all_checks_passed: bool,
    /// Deterministic FNV-1a 64-bit report digest covering every subsystem digest.
    pub report_digest: u64,
}

/// Run the full deterministic playable arena slice showcase covering:
/// 1. Onboarding -> tutorial hand-holding -> live match -> victory -> rematch loop.
/// 2. 1,000-token GPU swarm ping-pong soak + 5 WCAG profiles + loop-stack compression + 3D summons.
/// 3. Static `ef-ecs-verifier` + runtime `bevy::ecs` barrier audit proving zero conflicts.
pub fn run_playable_arena_slice_showcase() -> Result<PlayableArenaSliceReport, PlayableSliceError> {
    let session = run_playable_arena_session(DEFAULT_SLICE_SEED, DEFAULT_PLAYER_NAME)?;
    let swarm_clarity = run_swarm_clarity_bridge()?;
    let schedule_audit = run_playable_schedule_audit()?;

    let session_ok = session.tutorial.lesson_complete
        && session.tutorial.gentle_recovery_verified
        && session.tutorial.hesitation_assist_verified
        && session.tutorial.on_demand_coach_verified
        && session.pause_resume_verified
        && session.disconnect_reconnect_verified
        && session.all_client_modes_verified
        && session.rematch_reset_distinct
        && session.initial_match.ecs_budget_ok
        && session.rematch.ecs_budget_ok
        && session.initial_match.render_graph_node_count == 6;

    let swarm_ok = swarm_clarity.all_wcag_profiles_passed
        && swarm_clarity.cpu_overhead_under_5pct
        && swarm_clarity.arena_audit.conservation_verified
        && swarm_clarity.arena_audit.leaked_bytes == 0
        && swarm_clarity.frame_stat_record_bytes == 48
        && swarm_clarity.gpu_schedule_stages == 7
        && swarm_clarity.summon_bridge.summon_triggered_count >= 1
        && swarm_clarity.summon_bridge.path_aura_bound_count >= 1
        && swarm_clarity.summon_bridge.budget_ok
        && swarm_clarity.summon_bridge.rig_pose_finite
        && swarm_clarity.summon_bridge.vfx_tint_hdr_safe;

    let schedule_ok =
        schedule_audit.all_schedules_conflict_free && schedule_audit.hazard_detector_verified;

    let all_checks_passed = session_ok && swarm_ok && schedule_ok;

    let mut report_digest = ef_core::digest::FNV1A_OFFSET_BASIS_64;
    report_digest =
        ef_core::digest::fnv1a_64_update(report_digest, &session.session_digest.to_le_bytes());
    report_digest =
        ef_core::digest::fnv1a_64_update(report_digest, &swarm_clarity.bridge_digest.to_le_bytes());
    report_digest =
        ef_core::digest::fnv1a_64_update(report_digest, &schedule_audit.audit_digest.to_le_bytes());
    report_digest = ef_core::digest::fnv1a_64_update(report_digest, &[u8::from(all_checks_passed)]);

    Ok(PlayableArenaSliceReport {
        session,
        swarm_clarity,
        schedule_audit,
        all_checks_passed,
        report_digest,
    })
}

/// Serialize [`run_playable_arena_slice_showcase`] as deterministic pretty-printed JSON.
pub fn run_playable_arena_slice_showcase_json() -> Result<String, serde_json::Error> {
    let report = run_playable_arena_slice_showcase().map_err(serde::ser::Error::custom)?;
    serde_json::to_string_pretty(&report)
}

#[cfg(test)]
mod tests {
    use ef_arena_table_ux::TacticalClarityMode;
    use ef_arena_telemetry_hud::ColorVisionProfile;
    use ef_ecs_verifier::{ConflictKind, verify_schedule};
    use ef_gpu_ecs_swarms::MAX_CPU_OVERHEAD_BPS;
    use ef_live_client_loop::ClientScreen;
    use ef_mtg_tutorial::{GuidanceLevel, LessonId};

    use super::*;

    #[test]
    fn tutorial_walkthrough_verifies_recovery_hesitation_coach_and_completion() {
        let summary = run_tutorial_walkthrough().expect("tutorial walkthrough");
        assert_eq!(summary.lesson_id, LessonId::ManaAndCasting);
        assert_eq!(summary.starting_guidance, GuidanceLevel::HandHeld);
        assert!(summary.gentle_recovery_verified);
        assert!(summary.hesitation_assist_verified);
        assert!(summary.on_demand_coach_verified);
        assert!(summary.steps_completed >= 3);
        assert!(summary.lesson_complete);
    }

    #[test]
    fn playable_table_frame_builds_real_clusters_hand_phase_stack_and_arrows() {
        let mut frame = build_playable_table_frame(1, 24, TacticalClarityMode::Cinematic3d)
            .expect("table frame");
        let total: u64 = frame.clusters.iter().map(|c| c.count).sum();
        assert_eq!(total, 24);
        assert_eq!(frame.hand_fan.slots.len(), 3);
        assert_eq!(frame.phase_strip.steps.len(), 12);
        assert_eq!(frame.stack_overlay.total_raw_entries, 2);
        assert_eq!(frame.stack_overlay.clusters.len(), 1);
        assert_eq!(frame.arrows.visible_arrows.len(), 1);
        assert_eq!(frame.clarity_mode, TacticalClarityMode::Cinematic3d);

        frame.toggle_clarity_mode();
        assert_ne!(frame.clarity_mode, TacticalClarityMode::Cinematic3d);
        assert!(!frame.active_sfx_cues.is_empty());
    }

    #[test]
    fn playable_table_frame_rejects_zero_token_count() {
        assert!(matches!(
            build_playable_table_frame(1, 0, TacticalClarityMode::Cinematic3d),
            Err(PlayableSliceError::InvalidConfig(_))
        ));
    }

    #[test]
    fn session_traverses_onboarding_tutorial_match_victory_rematch_and_title() {
        let report =
            run_playable_arena_session(DEFAULT_SLICE_SEED, "Stelle").expect("playable session");
        assert_eq!(
            report.phases_traversed,
            vec![
                SlicePhase::Onboarding,
                SlicePhase::TutorialHandHolding,
                SlicePhase::LiveMatchTable,
                SlicePhase::VictorySettled,
                SlicePhase::RematchActive,
                SlicePhase::ReturnedToTitle,
            ]
        );
        assert_eq!(report.screens_visited.first(), Some(&ClientScreen::Title));
        assert_eq!(report.screens_visited.last(), Some(&ClientScreen::Title));
        assert!(report.screens_visited.contains(&ClientScreen::MatchTable));
        assert!(
            report
                .screens_visited
                .contains(&ClientScreen::Stage3dTheater)
        );
        assert!(report.screens_visited.contains(&ClientScreen::MetaProgress));
    }

    #[test]
    fn session_verifies_pause_disconnect_all_modes_and_distinct_rematch() {
        let report =
            run_playable_arena_session(DEFAULT_SLICE_SEED, "March 7th").expect("playable session");
        assert!(report.pause_resume_verified);
        assert!(report.disconnect_reconnect_verified);
        assert!(report.all_client_modes_verified);
        assert!(report.rematch_reset_distinct);
        assert_eq!(report.initial_match.match_index, 1);
        assert_eq!(report.rematch.match_index, 2);
        assert_ne!(
            report.initial_match.match_digest,
            report.rematch.match_digest
        );
        assert_eq!(report.initial_match.ecs_tokens_represented, 24);
        assert_eq!(report.rematch.ecs_tokens_represented, 42);
        assert!(report.initial_match.ecs_budget_ok);
        assert!(report.rematch.ecs_budget_ok);
        assert_eq!(report.initial_match.render_graph_node_count, 6);
        assert!(report.initial_match.summon_triggers_emitted >= 1);
    }

    #[test]
    fn session_diverges_on_different_seeds_and_matches_on_same_seed() {
        let a = run_playable_arena_session(101, "Dan Heng").expect("run a");
        let b = run_playable_arena_session(101, "Dan Heng").expect("run b");
        let c = run_playable_arena_session(202, "Dan Heng").expect("run c");
        assert_eq!(a, b);
        assert_eq!(a.session_digest, b.session_digest);
        assert_ne!(a.session_digest, c.session_digest);
    }

    #[test]
    fn swarm_clarity_runs_1000_tokens_with_zero_leak_and_sub_5pct_cpu() {
        let report = run_swarm_clarity_bridge().expect("swarm clarity bridge");
        assert_eq!(report.seeded_tokens, 1_000);
        assert_eq!(report.seeded_vfx_particles, 1_024);
        assert_eq!(report.seeded_foil_shards, 256);
        assert_eq!(report.seeded_strand_proxies, 128);
        assert_eq!(report.frames_simulated, SWARM_BRIDGE_FRAMES);
        assert!(report.total_reclaimed > 0);
        assert!(report.max_cpu_overhead_bps < MAX_CPU_OVERHEAD_BPS);
        assert!(report.cpu_overhead_under_5pct);
        assert_eq!(report.frame_stat_record_bytes, 48);
        assert_eq!(
            report.frame_stat_readback_count,
            SWARM_BRIDGE_FRAMES as usize
        );
        assert_eq!(report.gpu_schedule_stages, 7);
        assert!(report.arena_audit.conservation_verified);
        assert_eq!(report.arena_audit.leaked_bytes, 0);
    }

    #[test]
    fn all_five_wcag_profiles_pass_contrast_glyphs_loop_compression_and_draw_budget() {
        let checks = audit_all_wcag_profiles(1_000, 18).expect("wcag checks");
        assert_eq!(checks.len(), ColorVisionProfile::ALL.len());
        for check in checks {
            assert!(
                check.contrast_passed,
                "profile {} failed WCAG floor",
                check.profile
            );
            assert!(check.unique_shape_glyphs);
            assert!(check.budget_ok);
            assert!(check.estimated_draw_calls <= 128);
            assert_eq!(
                check.active_clarity_mode,
                TacticalClarityMode::TacticalFlatOverlay
            );
            assert!(check.stack_raw_entries > check.stack_cluster_count);
            assert!(check.loop_banner_count >= 1);
            assert!(check.narration_event_count >= 4);
        }
    }

    #[test]
    fn summon_bridge_emits_summon_aura_and_clarity_events_with_exact_conservation() {
        let report = run_swarm_clarity_bridge().expect("swarm clarity bridge");
        let s = &report.summon_bridge;
        assert!(s.summon_triggered_count >= 1);
        assert!(s.path_aura_bound_count >= 1);
        assert!(s.clarity_changed_count >= 1);
        assert_eq!(
            s.final_clarity_mode,
            TacticalClarityMode::TacticalFlatOverlay
        );
        assert!((s.clarity_progress - 1.0).abs() < 1e-4);
        assert_eq!(s.total_tokens_represented, 1_000);
        assert!(s.budget_ok);
        assert!(s.rig_pose_finite);
        assert!(s.vfx_tint_hdr_safe);
    }

    #[test]
    fn playable_slice_schedule_has_zero_concurrent_and_zero_residual_conflicts() {
        let spec = build_playable_slice_schedule();
        assert_eq!(spec.systems().count(), 15);
        let report = verify_schedule(&spec).expect("verify playable slice schedule");
        assert!(report.is_sound, "unexpected conflicts: {report:?}");
        assert!(report.concurrent_conflicts.is_empty());
        assert!(report.residual_conflicts.is_empty());
        assert!(report.wave_plan_verified_sound);
        assert_eq!(report.bevy_probe.remaining_dirty_markers, 0);
        assert_eq!(report.bevy_probe.system_entities_verified, 15);
    }

    #[test]
    fn unsynced_slice_probe_catches_residual_dirty_read_and_auto_repairs() {
        let report =
            verify_schedule(&build_unsynced_slice_hazard_probe()).expect("verify hazard probe");
        assert!(!report.is_sound);
        assert!(
            report
                .residual_conflicts
                .iter()
                .any(|c| c.kind == ConflictKind::ResidualDirtyRead)
        );
        assert!(report.wave_plan.sync_barriers_inserted >= 1);
        assert!(report.wave_plan_verified_sound);
    }

    #[test]
    fn schedule_audit_confirms_slice_render_graph_client_loop_and_bevy_barrier() {
        let audit = run_playable_schedule_audit().expect("schedule audit");
        assert!(audit.all_schedules_conflict_free);
        assert!(audit.hazard_detector_verified);
        assert!(audit.render_graph_audit.is_sound);
        assert!(audit.client_loop_audit.is_sound);
        assert!(audit.bevy_wave_execution.barrier_flush_verified);
        assert_eq!(audit.bevy_wave_execution.entities_visible_after_barrier, 1);
        assert_ne!(audit.audit_digest, 0);
    }

    #[test]
    fn showcase_passes_all_checks_and_is_bit_for_bit_deterministic() {
        let first = run_playable_arena_slice_showcase().expect("first showcase");
        let second = run_playable_arena_slice_showcase().expect("second showcase");
        assert!(first.all_checks_passed);
        assert_eq!(first, second);
        assert_eq!(first.report_digest, second.report_digest);
        assert_ne!(first.report_digest, 0);
    }

    #[test]
    fn showcase_report_roundtrips_through_serde_json() {
        let report = run_playable_arena_slice_showcase().expect("showcase");
        let json = run_playable_arena_slice_showcase_json().expect("serialize json");
        let decoded: PlayableArenaSliceReport =
            serde_json::from_str(&json).expect("deserialize json");
        assert_eq!(report, decoded);
    }

    #[test]
    fn bevy_wave_execution_check_flushes_spawned_entity_across_apply_deferred() {
        let exec = run_bevy_wave_execution_check();
        assert_eq!(exec.spawn_systems_run, 1);
        assert_eq!(exec.observer_systems_run, 1);
        assert_eq!(exec.entities_visible_after_barrier, 1);
        assert!(exec.barrier_flush_verified);
    }

    #[test]
    fn playable_session_initial_match_toggles_clarity_with_sfx() {
        let report =
            run_playable_arena_session(DEFAULT_SLICE_SEED, "Himeko").expect("playable session");
        assert_eq!(
            report.initial_match.initial_clarity_mode,
            TacticalClarityMode::Cinematic3d
        );
        assert_ne!(
            report.initial_match.toggled_clarity_mode,
            report.initial_match.initial_clarity_mode
        );
        assert!(report.initial_match.clarity_toggle_sfx_emitted);
        assert_eq!(report.initial_match.phase_strip_steps, 12);
    }

    #[test]
    fn wcag_audit_rejects_zero_token_count() {
        assert!(matches!(
            audit_all_wcag_profiles(0, 10),
            Err(PlayableSliceError::TelemetryHud(_))
        ));
    }

    #[test]
    fn schedule_audit_is_deterministic_across_repeated_runs() {
        let a = run_playable_schedule_audit().expect("audit a");
        let b = run_playable_schedule_audit().expect("audit b");
        assert_eq!(a, b);
        assert_eq!(a.audit_digest, b.audit_digest);
    }

    #[test]
    fn session_report_roundtrips_through_serde_json() {
        let report = run_playable_arena_session(4242, "Welt").expect("session");
        let json = serde_json::to_string(&report).expect("serialize session");
        let decoded: PlayableSessionReport =
            serde_json::from_str(&json).expect("deserialize session");
        assert_eq!(report, decoded);
    }

    #[test]
    fn swarm_clarity_report_roundtrips_through_serde_json() {
        let report = run_swarm_clarity_bridge().expect("swarm clarity");
        let json = serde_json::to_string(&report).expect("serialize swarm clarity");
        let decoded: SwarmClarityBridgeReport =
            serde_json::from_str(&json).expect("deserialize swarm clarity");
        assert_eq!(report, decoded);
    }
}
