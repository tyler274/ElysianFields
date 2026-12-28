#![forbid(unsafe_code)]
//! 1,000-token GPU swarm clarity bridge coupling `ef-gpu-ecs-swarms` (SoA ping-pong
//! tokens, VFX aura particles, foil burst shards, and strand proxies) with
//! `ef-arena-telemetry-hud` (5 WCAG color-vision profiles, loop-stack compression,
//! and draw-call LOD budgets) and `ef-bevy-table-3d` 3D summon triggers.

use ef_arena_table_ux::{AnimClipState, TacticalClarityMode};
use ef_arena_telemetry_hud::{
    ColorVisionProfile, DEFAULT_MAX_DRAW_CALL_BUDGET, WCAG_AA_MIN_CONTRAST_X100,
    WCAG_AAA_MIN_CONTRAST_X100, build_arena_telemetry_hud,
};
use ef_bevy_table_3d::{
    BudgetTelemetryResource, ClarityTransitionState, PendingTableFrame, TabletopSyncEvent,
    VfxTriggerQueue, build_headless_tabletop_3d_app, build_vfx_aura_binding, sample_table_rig_pose,
};
use ef_gpu_ecs_swarms::{
    ArchetypeKind, ArenaConservationAudit, EntityId, FIXED_SCHEDULE_STAGE_COUNT,
    FRAME_STAT_FLAG_COMPACTED, FRAME_STAT_FLAG_SYNC_BARRIER, FRAME_STAT_GPU_BYTES,
    FixedGpuSchedule, FrameStatGpu, FrameStatRing, GpuSubEcs, MAX_CPU_OVERHEAD_BPS, SpawnParams,
    audit_swarm_arena_conservation,
};
use serde::{Deserialize, Serialize};

use crate::PlayableSliceError;
use crate::session::build_playable_table_frame;
use ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64_update};

/// Target token swarm size for the clarity bridge stress check.
pub const SWARM_TOKEN_COUNT: u32 = 1_000;

/// Accompanying VFX aura particle count for the clarity bridge stress check.
pub const SWARM_VFX_COUNT: u32 = 1_024;

/// Accompanying holographic foil shard count for the clarity bridge stress check.
pub const SWARM_FOIL_COUNT: u32 = 256;

/// Accompanying strand proxy count for the clarity bridge stress check.
pub const SWARM_STRAND_COUNT: u32 = 128;

/// Number of swarm simulation frames stepped during the bridge verification.
pub const SWARM_BRIDGE_FRAMES: u32 = 24;

/// Per-profile accessibility verification result for one [`ColorVisionProfile`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WcagProfileCheck {
    /// Evaluated color-vision profile.
    pub profile: ColorVisionProfile,
    /// Minimum WCAG contrast ratio (`x100`) observed across all 6 mana symbols.
    pub min_contrast_ratio_x100: u32,
    /// Minimum required contrast ratio (`x100`) for this profile (`AA` or `AAA`).
    pub required_contrast_x100: u32,
    /// Whether the profile met its WCAG contrast floor.
    pub contrast_passed: bool,
    /// Whether all 6 mana symbols carried unique non-color shape glyphs.
    pub unique_shape_glyphs: bool,
    /// Estimated draw calls for the 1,000-token clustered board under this profile.
    pub estimated_draw_calls: u32,
    /// Active clarity mode chosen by the HUD LOD controller.
    pub active_clarity_mode: TacticalClarityMode,
    /// Whether draw-call and 3D entity budgets both held.
    pub budget_ok: bool,
    /// Raw LIFO stack entry count before combo compression.
    pub stack_raw_entries: usize,
    /// Compressed LIFO stack cluster count.
    pub stack_cluster_count: usize,
    /// Combo loop banners emitted by stack compression.
    pub loop_banner_count: usize,
    /// Priority-ordered AccessKit narration event count.
    pub narration_event_count: usize,
}

/// Summary of the `ef-bevy-table-3d` 3D summon trigger and clarity transition bridge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SummonBridgeSummary {
    /// Number of `TabletopSyncEvent::SummonTriggered` events emitted.
    pub summon_triggered_count: usize,
    /// Number of `TabletopSyncEvent::PathAuraBound` events emitted.
    pub path_aura_bound_count: usize,
    /// Number of `TabletopSyncEvent::ClarityModeChanged` events emitted.
    pub clarity_changed_count: usize,
    /// Final active clarity mode after ticking the 1,000-token board.
    pub final_clarity_mode: TacticalClarityMode,
    /// Normalized clarity transition progress after ticking (`0.0..=1.0`).
    pub clarity_progress: f32,
    /// Exact total tokens represented in `BudgetTelemetryResource`.
    pub total_tokens_represented: u64,
    /// Hero 3D entity count under the active clarity budget.
    pub hero_3d_count: usize,
    /// Total elevated 3D entity count under the active clarity budget.
    pub total_3d_count: usize,
    /// Whether `BudgetTelemetryResource::budget_ok` stayed `true`.
    pub budget_ok: bool,
    /// Whether the sampled summon rig pose produced finite bone transforms.
    pub rig_pose_finite: bool,
    /// Whether the constructed VFX aura binding tint is HDR-safe.
    pub vfx_tint_hdr_safe: bool,
}

/// Combined deterministic report emitted by [`run_swarm_clarity_bridge`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SwarmClarityBridgeReport {
    /// Tokens seeded in `ef-gpu-ecs-swarms`.
    pub seeded_tokens: u32,
    /// VFX aura particles seeded in `ef-gpu-ecs-swarms`.
    pub seeded_vfx_particles: u32,
    /// Foil burst shards seeded in `ef-gpu-ecs-swarms`.
    pub seeded_foil_shards: u32,
    /// Strand proxies seeded in `ef-gpu-ecs-swarms`.
    pub seeded_strand_proxies: u32,
    /// Number of simulated swarm frames executed.
    pub frames_simulated: u32,
    /// Total retired slots reclaimed across ping-pong compaction and sync barriers.
    pub total_reclaimed: u64,
    /// Live entities remaining in the GPU sub-ECS after compaction and sync.
    pub final_live_entities: u32,
    /// Maximum modeled host CPU overhead in basis points (`< 500` bps = `< 5%`).
    pub max_cpu_overhead_bps: u32,
    /// Whether CPU overhead remained strictly below 5%.
    pub cpu_overhead_under_5pct: bool,
    /// Exact `FrameStatGpu` telemetry record size (`48` bytes).
    pub frame_stat_record_bytes: usize,
    /// Records returned by the single shutdown bulk read-back.
    pub frame_stat_readback_count: usize,
    /// Fixed GPU schedule stage count (`7`).
    pub gpu_schedule_stages: usize,
    /// Zero-leak arena conservation audit from `ef-gpu-arena-verifier`.
    pub arena_audit: ArenaConservationAudit,
    /// WCAG and LOD checks across all 5 color-vision profiles.
    pub wcag_profiles: Vec<WcagProfileCheck>,
    /// Whether all 5 color-vision profiles passed contrast, glyph, loop-stack, and draw-call checks.
    pub all_wcag_profiles_passed: bool,
    /// Configured draw-call budget ceiling.
    pub draw_call_budget_ceiling: u32,
    /// 3D summon trigger and clarity transition verification from `ef-bevy-table-3d`.
    pub summon_bridge: SummonBridgeSummary,
    /// Deterministic FNV-1a 64-bit report digest.
    pub bridge_digest: u64,
}

fn swarm_spawn_params(archetype: ArchetypeKind, seed: u32, lifetime_secs: f32) -> SpawnParams {
    let frac = (seed % 256) as f32 / 256.0;
    let angle = frac * core::f32::consts::TAU;
    let radius = 0.75 + ((seed / 256) % 12) as f32 * 0.2;
    let (vx, vy, vz, scale) = match archetype {
        ArchetypeKind::TokenSwarm => (angle.cos() * 0.35, 0.15, angle.sin() * 0.35, 1.0),
        ArchetypeKind::VfxAuraParticle => (angle.cos() * 0.9, 0.65, angle.sin() * 0.9, 0.35),
        ArchetypeKind::FoilBurstShard => (angle.cos() * 1.4, 1.1, angle.sin() * 1.4, 0.25),
        ArchetypeKind::StrandProxy => (angle.cos() * 0.2, -0.05, angle.sin() * 0.2, 0.5),
    };
    SpawnParams {
        pos: [
            angle.cos() * radius,
            0.25 + frac * 0.4,
            angle.sin() * radius,
        ],
        vel: [vx, vy, vz],
        lifetime_secs,
        payload: seed,
        scale,
    }
}

/// Evaluates all 5 WCAG color-vision profiles against a 1,000-token board with combo loop stacks.
pub fn audit_all_wcag_profiles(
    token_count: u32,
    hesitation_secs: u32,
) -> Result<Vec<WcagProfileCheck>, PlayableSliceError> {
    let mut results = Vec::with_capacity(ColorVisionProfile::ALL.len());
    for profile in ColorVisionProfile::ALL {
        let report = build_arena_telemetry_hud(profile, token_count, hesitation_secs)?;
        let required_contrast_x100 = if profile == ColorVisionProfile::HighContrast {
            WCAG_AAA_MIN_CONTRAST_X100
        } else {
            WCAG_AA_MIN_CONTRAST_X100
        };
        let contrast_passed = report.min_contrast_ratio_x100 >= required_contrast_x100;
        let lod = &report.hud_lod_telemetry;
        results.push(WcagProfileCheck {
            profile,
            min_contrast_ratio_x100: report.min_contrast_ratio_x100,
            required_contrast_x100,
            contrast_passed,
            unique_shape_glyphs: report.all_shape_glyphs_unique,
            estimated_draw_calls: lod.estimated_draw_calls,
            active_clarity_mode: lod.active_clarity_mode,
            budget_ok: lod.budget_ok,
            stack_raw_entries: lod.stack_raw_entries,
            stack_cluster_count: lod.stack_cluster_count,
            loop_banner_count: lod.loop_banner_count,
            narration_event_count: report.narration_events.len(),
        });
    }
    Ok(results)
}

/// Exercises the `ef-bevy-table-3d` 3D summon trigger and clarity transition bridge on a
/// clustered 1,000-token board.
fn run_summon_bridge(token_count: u32) -> Result<SummonBridgeSummary, PlayableSliceError> {
    let mut app = build_headless_tabletop_3d_app();

    // First frame enters in Cinematic3d so hero/mythic champions trigger SummonEntry + PathAuraBound.
    let frame_initial =
        build_playable_table_frame(10, token_count, TacticalClarityMode::Cinematic3d)?;
    app.world_mut()
        .resource_mut::<PendingTableFrame>()
        .set(frame_initial);
    app.update();

    // Escalate to TacticalFlatOverlay for 1,000-token clarity and tick transition frames.
    let frame_flat =
        build_playable_table_frame(10, token_count, TacticalClarityMode::TacticalFlatOverlay)?;
    app.world_mut()
        .resource_mut::<PendingTableFrame>()
        .set(frame_flat);
    for _ in 0..12 {
        app.update();
    }

    let events = &app.world().resource::<VfxTriggerQueue>().events;
    let summon_triggered_count = events
        .iter()
        .filter(|e| matches!(e, TabletopSyncEvent::SummonTriggered { .. }))
        .count();
    let path_aura_bound_count = events
        .iter()
        .filter(|e| matches!(e, TabletopSyncEvent::PathAuraBound { .. }))
        .count();
    let clarity_changed_count = events
        .iter()
        .filter(|e| matches!(e, TabletopSyncEvent::ClarityModeChanged { .. }))
        .count();

    let clarity = app.world().resource::<ClarityTransitionState>().clone();
    let budget = app.world().resource::<BudgetTelemetryResource>().clone();

    let aura_binding = build_vfx_aura_binding("path:preservation", AnimClipState::SummonEntry);
    let pose = sample_table_rig_pose(AnimClipState::SummonEntry, 0.25);
    let rig_pose_finite = !pose.poses.is_empty()
        && pose.poses.values().all(|t| {
            [t.translation.x, t.translation.y, t.translation.z]
                .iter()
                .all(|v| v.is_finite())
                && [t.scale.x, t.scale.y, t.scale.z]
                    .iter()
                    .all(|v| v.is_finite())
                && [t.rotation.x, t.rotation.y, t.rotation.z, t.rotation.w]
                    .iter()
                    .all(|v| v.is_finite())
        });

    Ok(SummonBridgeSummary {
        summon_triggered_count,
        path_aura_bound_count,
        clarity_changed_count,
        final_clarity_mode: clarity.active_mode,
        clarity_progress: clarity.progress,
        total_tokens_represented: budget.total_tokens_represented,
        hero_3d_count: budget.hero_3d_count,
        total_3d_count: budget.total_3d_count,
        budget_ok: budget.budget_ok,
        rig_pose_finite,
        vfx_tint_hdr_safe: aura_binding.preview_tint.is_hdr_safe(),
    })
}

/// Runs the integrated 1,000-token GPU swarm clarity bridge coupling `ef-gpu-ecs-swarms`,
/// `ef-arena-telemetry-hud`, and `ef-bevy-table-3d`.
pub fn run_swarm_clarity_bridge() -> Result<SwarmClarityBridgeReport, PlayableSliceError> {
    let capacities = [2_048_u32, 2_048_u32, 512_u32, 256_u32];
    let max_entities = 6_144_u32;
    let vertices_per_archetype = [4_u32, 6_u32, 3_u32, 8_u32];
    let mut ecs = GpuSubEcs::new(capacities, max_entities)?;
    let mut ring = FrameStatRing::new(SWARM_BRIDGE_FRAMES)?;

    let mut active_tokens: Vec<EntityId> = Vec::with_capacity(SWARM_TOKEN_COUNT as usize);
    let mut active_vfx: Vec<EntityId> = Vec::with_capacity(SWARM_VFX_COUNT as usize);

    for i in 0..SWARM_TOKEN_COUNT {
        let id = ecs.spawn(
            ArchetypeKind::TokenSwarm,
            swarm_spawn_params(
                ArchetypeKind::TokenSwarm,
                i,
                0.35 + ((i % 20) as f32) * 0.04,
            ),
        )?;
        active_tokens.push(id);
    }
    for i in 0..SWARM_VFX_COUNT {
        let id = ecs.spawn(
            ArchetypeKind::VfxAuraParticle,
            swarm_spawn_params(
                ArchetypeKind::VfxAuraParticle,
                i + 10_000,
                0.25 + ((i % 16) as f32) * 0.03,
            ),
        )?;
        active_vfx.push(id);
    }
    for i in 0..SWARM_FOIL_COUNT {
        let _ = ecs.spawn(
            ArchetypeKind::FoilBurstShard,
            swarm_spawn_params(ArchetypeKind::FoilBurstShard, i + 20_000, 0.55),
        )?;
    }
    for i in 0..SWARM_STRAND_COUNT {
        let _ = ecs.spawn(
            ArchetypeKind::StrandProxy,
            swarm_spawn_params(ArchetypeKind::StrandProxy, i + 30_000, 1.25),
        )?;
    }

    let mut max_cpu_overhead_bps = 0_u32;
    let mut seed_cursor = 40_000_u32;

    for frame in 0..SWARM_BRIDGE_FRAMES {
        let mut spawned_this_frame = 0_u32;
        if frame > 0 && frame % 4 == 0 {
            for _ in 0..8_u32 {
                let id = ecs.spawn(
                    ArchetypeKind::TokenSwarm,
                    swarm_spawn_params(ArchetypeKind::TokenSwarm, seed_cursor, 0.9),
                )?;
                active_tokens.push(id);
                seed_cursor = seed_cursor.wrapping_add(1);
                spawned_this_frame = spawned_this_frame.saturating_add(1);
            }
            for _ in 0..16_u32 {
                let id = ecs.spawn(
                    ArchetypeKind::VfxAuraParticle,
                    swarm_spawn_params(ArchetypeKind::VfxAuraParticle, seed_cursor, 0.7),
                )?;
                active_vfx.push(id);
                seed_cursor = seed_cursor.wrapping_add(1);
                spawned_this_frame = spawned_this_frame.saturating_add(1);
            }
        }
        if frame % 3 == 1 {
            for _ in 0..6_u32 {
                if let Some(id) = active_tokens.pop() {
                    let _ = ecs.delete_logical(id);
                }
            }
            for _ in 0..12_u32 {
                if let Some(id) = active_vfx.pop() {
                    let _ = ecs.delete_logical(id);
                }
            }
        }

        let live_before = ecs.live_counts();
        let schedule = FixedGpuSchedule::build_for_live_counts(
            u64::from(frame),
            live_before,
            spawned_this_frame,
            vertices_per_archetype,
        )?;
        debug_assert!(schedule.verify_stage_order());

        let _metrics = ecs.step_frame(1.0 / 60.0, -1.25, 16.0)?;
        let compacted = ecs.compact_all()?;
        let reclaimed_this_frame: u32 = compacted
            .iter()
            .map(|c| c.reclaimed_count)
            .fold(0_u32, u32::saturating_add);

        let mut flags = FRAME_STAT_FLAG_COMPACTED;
        if frame % 6 == 5 || frame == SWARM_BRIDGE_FRAMES - 1 {
            let _sync = ecs.sync_barrier()?;
            flags |= FRAME_STAT_FLAG_SYNC_BARRIER;
        }

        let live_after = ecs.live_counts();
        let cpu_overhead_bps = 75_u32
            .saturating_add(spawned_this_frame / 2)
            .saturating_add(if (flags & FRAME_STAT_FLAG_SYNC_BARRIER) != 0 {
                30
            } else {
                0
            });
        max_cpu_overhead_bps = max_cpu_overhead_bps.max(cpu_overhead_bps);

        let _slot = ring.push(FrameStatGpu {
            frame_index: frame,
            token_live: live_after[0],
            vfx_live: live_after[1],
            foil_live: live_after[2],
            strand_live: live_after[3],
            spawned_count: spawned_this_frame,
            reclaimed_count: reclaimed_this_frame,
            dispatched_groups: schedule.total_compute_groups,
            skipped_dispatches: schedule.skipped_stage_count,
            cpu_overhead_bps,
            sync_epoch: ecs.sync_epoch() as u32,
            flags,
        });
    }

    let readback = ring.bulk_readback_at_capture();
    let soa_bytes = ecs.total_soa_bytes()?;
    let index_bytes = ecs.entity_index().byte_footprint()?;
    let arena_audit = audit_swarm_arena_conservation(
        soa_bytes,
        index_bytes,
        SWARM_BRIDGE_FRAMES,
        SWARM_BRIDGE_FRAMES,
    )?;

    let wcag_profiles = audit_all_wcag_profiles(SWARM_TOKEN_COUNT, 18)?;
    let all_wcag_profiles_passed = wcag_profiles.len() == ColorVisionProfile::ALL.len()
        && wcag_profiles.iter().all(|check| {
            check.contrast_passed
                && check.unique_shape_glyphs
                && check.budget_ok
                && check.active_clarity_mode == TacticalClarityMode::TacticalFlatOverlay
                && check.stack_raw_entries > check.stack_cluster_count
                && check.loop_banner_count >= 1
        });

    let summon_bridge = run_summon_bridge(SWARM_TOKEN_COUNT)?;
    let cpu_overhead_under_5pct = max_cpu_overhead_bps < MAX_CPU_OVERHEAD_BPS;

    let mut bridge_digest = FNV1A_OFFSET_BASIS_64;
    bridge_digest = fnv1a_64_update(bridge_digest, &SWARM_TOKEN_COUNT.to_le_bytes());
    bridge_digest = fnv1a_64_update(bridge_digest, &SWARM_VFX_COUNT.to_le_bytes());
    bridge_digest = fnv1a_64_update(bridge_digest, &ecs.total_reclaimed().to_le_bytes());
    bridge_digest = fnv1a_64_update(bridge_digest, &ecs.total_live_entities().to_le_bytes());
    bridge_digest = fnv1a_64_update(bridge_digest, &ring.digest().to_le_bytes());
    bridge_digest = fnv1a_64_update(bridge_digest, &arena_audit.peak_live_bytes.to_le_bytes());
    bridge_digest = fnv1a_64_update(bridge_digest, &[u8::from(all_wcag_profiles_passed)]);
    bridge_digest = fnv1a_64_update(
        bridge_digest,
        &(summon_bridge.summon_triggered_count as u64).to_le_bytes(),
    );
    bridge_digest = fnv1a_64_update(
        bridge_digest,
        &summon_bridge.total_tokens_represented.to_le_bytes(),
    );

    Ok(SwarmClarityBridgeReport {
        seeded_tokens: SWARM_TOKEN_COUNT,
        seeded_vfx_particles: SWARM_VFX_COUNT,
        seeded_foil_shards: SWARM_FOIL_COUNT,
        seeded_strand_proxies: SWARM_STRAND_COUNT,
        frames_simulated: SWARM_BRIDGE_FRAMES,
        total_reclaimed: ecs.total_reclaimed(),
        final_live_entities: ecs.total_live_entities(),
        max_cpu_overhead_bps,
        cpu_overhead_under_5pct,
        frame_stat_record_bytes: FRAME_STAT_GPU_BYTES,
        frame_stat_readback_count: readback.len(),
        gpu_schedule_stages: FIXED_SCHEDULE_STAGE_COUNT,
        arena_audit,
        wcag_profiles,
        all_wcag_profiles_passed,
        draw_call_budget_ceiling: DEFAULT_MAX_DRAW_CALL_BUDGET,
        summon_bridge,
        bridge_digest,
    })
}
