#![forbid(unsafe_code)]
//! Static and runtime Bevy `ecs` schedule verification for the playable arena slice.
//!
//! Models every wave boundary uniting onboarding/session FSM, tutorial guidance,
//! arena UX framing, GPU swarm compaction/sync, HUD accessibility narration,
//! tabletop 3D entity synchronization, and the 6-stage `EfRenderGraph`, then audits
//! the schedule with `ef-ecs-verifier` and confirms execution inside an upstream
//! `bevy::ecs` `World` + `Schedule` with explicit `ApplyDeferred` barriers.

use bevy::ecs::component::Component;
use bevy::ecs::query::With;
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{ApplyDeferred, IntoScheduleConfigs, Schedule};
use bevy::ecs::system::{Commands, Query, ResMut};
use bevy::ecs::world::World;
use ef_bevy_renderer::EfRenderNodeKind;
use ef_ecs_verifier::{
    ConflictKind, DeferredEventKind, ScheduleSpec, ScheduleVerificationReport, SyncBarrierSpec,
    SystemAccessSpec, build_ef_render_graph_schedule, build_live_client_loop_schedule,
    verify_schedule,
};
use serde::{Deserialize, Serialize};

use crate::PlayableSliceError;
use ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64_update};

/// Marker component spawned in the playable-slice Bevy `ecs` wave verification world.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
struct SliceWaveTokenEntity;

/// Resource recording observed entity counts across wave boundaries.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
struct SliceWaveExecutionLog {
    spawn_systems_run: u32,
    observer_systems_run: u32,
    observed_after_barrier: usize,
}

fn wave_spawn_system(mut commands: Commands, mut log: ResMut<SliceWaveExecutionLog>) {
    commands.spawn(SliceWaveTokenEntity);
    log.spawn_systems_run = log.spawn_systems_run.saturating_add(1);
}

fn wave_observe_system(
    query: Query<(), With<SliceWaveTokenEntity>>,
    mut log: ResMut<SliceWaveExecutionLog>,
) {
    log.observer_systems_run = log.observer_systems_run.saturating_add(1);
    log.observed_after_barrier = query.iter().count();
}

/// Runtime confirmation from executing the playable-slice barrier pattern in upstream `bevy::ecs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BevyWaveExecutionSummary {
    /// Number of spawning wave systems executed before `ApplyDeferred`.
    pub spawn_systems_run: u32,
    /// Number of observer wave systems executed after `ApplyDeferred`.
    pub observer_systems_run: u32,
    /// Exact number of entities visible immediately after the `ApplyDeferred` barrier.
    pub entities_visible_after_barrier: usize,
    /// Whether the barrier flushed deferred spawns cleanly before downstream readers ran.
    pub barrier_flush_verified: bool,
}

/// Complete static and runtime ECS schedule audit report for the playable arena slice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayableScheduleAuditReport {
    /// Full verification report for the unified playable-slice schedule descriptor.
    pub slice_schedule_audit: ScheduleVerificationReport,
    /// Verification report for the modeled 6-stage `EfRenderGraph`.
    pub render_graph_audit: ScheduleVerificationReport,
    /// Verification report for the modeled 10-screen `ef-live-client-loop` FSM.
    pub client_loop_audit: ScheduleVerificationReport,
    /// Negative probe confirming missing `ApplyDeferred` barriers are caught statically.
    pub unsynced_hazard_probe: ScheduleVerificationReport,
    /// Upstream `bevy::ecs` `World` + `Schedule` barrier execution confirmation.
    pub bevy_wave_execution: BevyWaveExecutionSummary,
    /// Whether every production schedule reported zero concurrent and zero residual conflicts.
    pub all_schedules_conflict_free: bool,
    /// Whether the unsynced negative probe caught `ResidualDirtyRead` and repaired it.
    pub hazard_detector_verified: bool,
    /// Deterministic FNV-1a 64-bit digest.
    pub audit_digest: u64,
}

/// Builds the playable arena slice's unified Bevy `ecs` schedule descriptor across
/// onboarding/session, tutorial, tabletop UX, GPU swarm, HUD narration, 3D sync, and
/// the 6-stage `EfRenderGraph`.
#[must_use]
pub fn build_playable_slice_schedule() -> ScheduleSpec {
    let bvh_name = EfRenderNodeKind::EfBvhRefitNode.label();
    let gbuf_name = EfRenderNodeKind::EfGbufferHosieryNode.label();
    let restir_name = EfRenderNodeKind::EfRestirDiGiNode.label();
    let nrc_name = EfRenderNodeKind::EfNrcCacheNode.label();
    let upscale_name = EfRenderNodeKind::EfUpscalerCompositeNode.label();
    let vfx_name = EfRenderNodeKind::EfVfxTabletopNode.label();

    ScheduleSpec::new("ef_arena_playable_slice_schedule")
        // Wave 1: Client session FSM + tutorial guidance (disjoint writes, safe parallel pair).
        .with_system(
            SystemAccessSpec::new("session_fsm_tick")
                .with_reads(["player_profile", "input_events"])
                .with_writes(["client_session_state"])
                .with_deferred(DeferredEventKind::Create, "pending_session_transitions"),
        )
        .with_system(
            SystemAccessSpec::new("tutorial_director_tick")
                .with_reads(["input_events", "lesson_curriculum"])
                .with_writes(["tutorial_director_state"])
                .with_deferred(DeferredEventKind::AddComponent, "tutorial_prompt_queue"),
        )
        .with_parallel_group(["session_fsm_tick", "tutorial_director_tick"])
        .with_sync_barrier(SyncBarrierSpec::full("sync_after_session_and_tutorial"))
        // Wave 2: Arena UX layout framing + GPU swarm simulation/compaction (disjoint archetypes).
        .with_system(
            SystemAccessSpec::new("arena_table_ux_frame_builder")
                .with_reads([
                    "client_session_state",
                    "pending_session_transitions",
                    "tutorial_prompt_queue",
                ])
                .with_writes(["pending_table_frame"])
                .after(["session_fsm_tick", "tutorial_director_tick"]),
        )
        .with_system(
            SystemAccessSpec::new("gpu_swarm_step_and_compact")
                .with_reads(["swarm_spawn_requests"])
                .with_writes(["gpu_swarm_pingpong_banks", "framestat_ring"])
                .with_deferred(DeferredEventKind::Destroy, "retired_swarm_entities")
                .after(["session_fsm_tick"]),
        )
        .with_parallel_group(["arena_table_ux_frame_builder", "gpu_swarm_step_and_compact"])
        .with_sync_barrier(SyncBarrierSpec::full("sync_after_ux_and_gpu_swarm"))
        // Wave 3: Tabletop 3D ECS sync + WCAG telemetry HUD (both read synced outputs cleanly).
        .with_system(
            SystemAccessSpec::new("sync_arena_frame_to_ecs")
                .with_reads(["pending_table_frame", "retired_swarm_entities"])
                .with_writes(["tabletop_cluster_index", "vfx_trigger_queue"])
                .with_deferred(DeferredEventKind::Create, "card_3d_entities")
                .after(["arena_table_ux_frame_builder", "gpu_swarm_step_and_compact"]),
        )
        .with_system(
            SystemAccessSpec::new("telemetry_hud_wcag_narrate")
                .with_reads(["pending_table_frame", "framestat_ring"])
                .with_writes(["accessible_narration_stream", "hud_lod_metrics"])
                .after(["arena_table_ux_frame_builder", "gpu_swarm_step_and_compact"]),
        )
        .with_parallel_group(["sync_arena_frame_to_ecs", "telemetry_hud_wcag_narrate"])
        .with_sync_barrier(SyncBarrierSpec::full("sync_apply_deferred_card_3d"))
        // Wave 4: Clarity transition, hero rig/camera damping, and budget telemetry.
        .with_system(
            SystemAccessSpec::new("advance_clarity_transition")
                .with_reads(["card_3d_entities"])
                .with_writes(["clarity_transition_state"])
                .after(["sync_arena_frame_to_ecs", "telemetry_hud_wcag_narrate"]),
        )
        .with_system(
            SystemAccessSpec::new("step_hero_rig_and_camera")
                .with_reads(["card_3d_entities", "clarity_transition_state"])
                .with_writes(["commander_camera_rig", "hero_rig_poses"])
                .after(["advance_clarity_transition"]),
        )
        .with_system(
            SystemAccessSpec::new("update_budget_telemetry")
                .with_reads(["card_3d_entities", "hud_lod_metrics"])
                .with_writes(["budget_telemetry_resource"])
                .after(["step_hero_rig_and_camera"]),
        )
        // Wave 5+: Renderer 6-stage graph chained after tabletop state stabilizes.
        .with_system(
            SystemAccessSpec::new(bvh_name)
                .with_reads(["hero_rig_poses", "budget_telemetry_resource"])
                .with_writes(["dual_tlas_build_slot"])
                .with_deferred(DeferredEventKind::AddComponent, "blas_instance_table")
                .after(["update_budget_telemetry"]),
        )
        .with_sync_barrier(SyncBarrierSpec::full("sync_after_bvh_refit"))
        .with_system(
            SystemAccessSpec::new(gbuf_name)
                .with_reads(["blas_instance_table", "hero_rig_poses"])
                .with_writes(["gbuffer_targets", "hosiery_uniform_slab"])
                .after([bvh_name]),
        )
        .with_system(
            SystemAccessSpec::new(restir_name)
                .with_reads([
                    "gbuffer_targets",
                    "hosiery_uniform_slab",
                    "dual_tlas_read_slot",
                ])
                .with_writes(["restir_reservoir_buffer"])
                .with_deferred(DeferredEventKind::Create, "gi_probe_samples")
                .after([gbuf_name]),
        )
        .with_sync_barrier(SyncBarrierSpec::full("sync_after_restir_di_gi"))
        .with_system(
            SystemAccessSpec::new(nrc_name)
                .with_reads(["gi_probe_samples", "gbuffer_targets"])
                .with_writes(["nrc_radiance_ring"])
                .after([restir_name]),
        )
        .with_system(
            SystemAccessSpec::new(upscale_name)
                .with_reads([
                    "restir_reservoir_buffer",
                    "nrc_radiance_ring",
                    "gbuffer_targets",
                ])
                .with_writes(["composite_color_target"])
                .after([nrc_name]),
        )
        .with_system(
            SystemAccessSpec::new(vfx_name)
                .with_reads(["composite_color_target", "vfx_trigger_queue"])
                .with_writes(["final_present_target"])
                .with_deferred(DeferredEventKind::Destroy, "expired_vfx_emitters")
                .after([upscale_name]),
        )
        .with_sync_barrier(SyncBarrierSpec::full("sync_end_of_slice_frame"))
}

/// Builds a deliberately unsynced negative probe omitting `ApplyDeferred` between
/// `sync_arena_frame_to_ecs` and `advance_clarity_transition`.
#[must_use]
pub fn build_unsynced_slice_hazard_probe() -> ScheduleSpec {
    ScheduleSpec::new("ef_arena_playable_slice_unsynced_probe")
        .with_system(
            SystemAccessSpec::new("sync_arena_frame_to_ecs")
                .with_writes(["tabletop_cluster_index"])
                .with_deferred(DeferredEventKind::Create, "card_3d_entities"),
        )
        .with_system(
            SystemAccessSpec::new("advance_clarity_transition")
                .with_reads(["card_3d_entities"])
                .with_writes(["clarity_transition_state"]),
        )
}

/// Runs a concrete upstream `bevy::ecs` `World` + `Schedule` barrier flush check matching
/// the playable slice's deferred spawn-then-observe wave boundary.
#[must_use]
pub fn run_bevy_wave_execution_check() -> BevyWaveExecutionSummary {
    let mut world = World::new();
    world.insert_resource(SliceWaveExecutionLog::default());

    let mut schedule = Schedule::default();
    schedule.add_systems((wave_spawn_system, ApplyDeferred, wave_observe_system).chain());
    schedule.run(&mut world);

    let log = *world.resource::<SliceWaveExecutionLog>();
    let barrier_flush_verified = log.spawn_systems_run == 1
        && log.observer_systems_run == 1
        && log.observed_after_barrier == 1;

    BevyWaveExecutionSummary {
        spawn_systems_run: log.spawn_systems_run,
        observer_systems_run: log.observer_systems_run,
        entities_visible_after_barrier: log.observed_after_barrier,
        barrier_flush_verified,
    }
}

/// Audits the unified playable slice schedule alongside `EfRenderGraph`, `ef-live-client-loop`,
/// and the negative unsynced hazard probe.
pub fn run_playable_schedule_audit() -> Result<PlayableScheduleAuditReport, PlayableSliceError> {
    let slice_schedule_audit = verify_schedule(&build_playable_slice_schedule())?;
    let render_graph_audit = verify_schedule(&build_ef_render_graph_schedule())?;
    let client_loop_audit = verify_schedule(&build_live_client_loop_schedule())?;
    let unsynced_hazard_probe = verify_schedule(&build_unsynced_slice_hazard_probe())?;
    let bevy_wave_execution = run_bevy_wave_execution_check();

    let all_schedules_conflict_free = slice_schedule_audit.is_sound
        && slice_schedule_audit.concurrent_conflicts.is_empty()
        && slice_schedule_audit.residual_conflicts.is_empty()
        && slice_schedule_audit.wave_plan_verified_sound
        && slice_schedule_audit.bevy_probe.remaining_dirty_markers == 0
        && render_graph_audit.is_sound
        && render_graph_audit.wave_plan_verified_sound
        && client_loop_audit.is_sound
        && client_loop_audit.wave_plan_verified_sound
        && bevy_wave_execution.barrier_flush_verified;

    let hazard_detector_verified = !unsynced_hazard_probe.is_sound
        && unsynced_hazard_probe
            .residual_conflicts
            .iter()
            .any(|c| c.kind == ConflictKind::ResidualDirtyRead)
        && unsynced_hazard_probe.wave_plan_verified_sound;

    let mut audit_digest = FNV1A_OFFSET_BASIS_64;
    audit_digest = fnv1a_64_update(audit_digest, &slice_schedule_audit.digest.to_le_bytes());
    audit_digest = fnv1a_64_update(audit_digest, &render_graph_audit.digest.to_le_bytes());
    audit_digest = fnv1a_64_update(audit_digest, &client_loop_audit.digest.to_le_bytes());
    audit_digest = fnv1a_64_update(audit_digest, &unsynced_hazard_probe.digest.to_le_bytes());
    audit_digest = fnv1a_64_update(
        audit_digest,
        &[
            u8::from(all_schedules_conflict_free),
            u8::from(hazard_detector_verified),
            u8::from(bevy_wave_execution.barrier_flush_verified),
        ],
    );

    Ok(PlayableScheduleAuditReport {
        slice_schedule_audit,
        render_graph_audit,
        client_loop_audit,
        unsynced_hazard_probe,
        bevy_wave_execution,
        all_schedules_conflict_free,
        hazard_detector_verified,
        audit_digest,
    })
}
