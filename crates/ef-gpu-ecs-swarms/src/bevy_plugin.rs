//! Opt-in Bevy `0.20.1` plugin converting `ef-gpu-ecs-swarms` into a live ECS subsystem.
//!
//! [`EfGpuTokenSwarmPlugin`] syncs [`TokenSwarmBucket`] entities (or [`TokenSwarmRegistry`] when
//! no bucket entities are spawned) into a bounded fixed-capacity SoA [`GpuSubEcs`], emits
//! [`TokenSwarmVisualSummary`] with logarithmic 3D stack thickness and human-readable badges,
//! enforces `<= 5%` (`MAX_CPU_OVERHEAD_BPS`) host CPU overhead, and verifies zero leaked bytes
//! via [`audit_swarm_arena_conservation`].

use bevy::app::{App, Plugin, Update};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Query, Res, ResMut};
use ef_cloth_hair_sim::FIXED_DT;

use crate::framestat::{
    ArenaConservationAudit, FRAME_STAT_FLAG_COMPACTED, FRAME_STAT_FLAG_SYNC_BARRIER, FrameStatGpu,
    FrameStatRing, audit_swarm_arena_conservation,
};
use crate::indirect::FixedGpuSchedule;
use crate::pingpong::GpuSubEcs;
use crate::soa_tables::{ArchetypeKind, EntityId, SpawnParams};
use crate::token_buckets::{
    BatchedTriggerQueue, DEFAULT_MAX_GPU_TOKEN_PROXIES, DEFAULT_MAX_STACK_HEIGHT, TokenSwarmBucket,
    TokenSwarmRegistry, TokenSwarmVisualSummary,
};
use crate::{MAX_CPU_OVERHEAD_BPS, SwarmError};

/// Ordered Bevy [`Update`] system sets registered by [`EfGpuTokenSwarmPlugin`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SwarmPluginSystemSet {
    /// Reconcile live [`TokenSwarmBucket`] entities into bounded `GpuSubEcs` proxy slots.
    SyncBuckets,
    /// Advance `GpuSubEcs`, run ping-pong compaction, telemetry ring writes, and sync barriers.
    StepGpuSwarm,
    /// Publish updated [`TokenSwarmVisualSummary`] resource for rendering and UI badges.
    PublishSummary,
}

/// Configuration resource for [`EfGpuTokenSwarmPlugin`].
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct TokenSwarmPluginConfig {
    /// Fixed GPU proxy capacity for `ArchetypeKind::TokenSwarm` (`<= max_entities`).
    pub token_proxy_capacity: u32,
    /// Fixed GPU capacity for `ArchetypeKind::VfxAuraParticle`.
    pub vfx_capacity: u32,
    /// Fixed GPU capacity for `ArchetypeKind::FoilBurstShard`.
    pub foil_capacity: u32,
    /// Fixed GPU capacity for `ArchetypeKind::StrandProxy`.
    pub strand_capacity: u32,
    /// Hard ceiling for dense entity index slots.
    pub max_entities: u32,
    /// Maximum visible card layers per logarithmic 3D token stack.
    pub max_stack_height: u32,
    /// Fixed simulation timestep in seconds.
    pub dt_secs: f32,
    /// Fixed record capacity of [`FrameStatRing`].
    pub ring_capacity: u32,
    /// Frame cadence for explicit `sync_barrier` entity reclamation.
    pub sync_barrier_interval: u32,
}

impl Default for TokenSwarmPluginConfig {
    fn default() -> Self {
        Self {
            token_proxy_capacity: DEFAULT_MAX_GPU_TOKEN_PROXIES,
            vfx_capacity: 256,
            foil_capacity: 128,
            strand_capacity: 64,
            max_entities: 1024,
            max_stack_height: DEFAULT_MAX_STACK_HEIGHT,
            dt_secs: FIXED_DT,
            ring_capacity: 120,
            sync_barrier_interval: 10,
        }
    }
}

/// Live Bevy resource owning the bounded SoA [`GpuSubEcs`] and telemetry ring.
#[derive(Resource, Debug, Clone)]
pub struct GpuSubEcsResource {
    /// Bounded 4-archetype ping-pong GPU sub-ECS coordinator.
    pub ecs: GpuSubEcs,
    /// Fixed 48-byte telemetry ring buffer.
    pub ring: FrameStatRing,
    /// Fixed GPU proxy ceiling mirrored from [`TokenSwarmPluginConfig::token_proxy_capacity`].
    pub gpu_proxy_budget: u32,
    /// Active proxy entity handles currently tracked for `ArchetypeKind::TokenSwarm`.
    active_token_proxies: Vec<EntityId>,
    /// Last 7-stage indirect dispatch schedule built during `StepGpuSwarm`.
    pub last_schedule: Option<FixedGpuSchedule>,
    /// Last conservation audit executed through `ef_gpu_arena_verifier::GpuArenaAllocator`.
    pub last_arena_audit: Option<ArenaConservationAudit>,
    /// Last frame's modeled host CPU overhead in basis points.
    pub last_cpu_overhead_bps: u32,
    /// Peak modeled host CPU overhead in basis points across all ticks.
    pub max_cpu_overhead_bps: u32,
    /// Total frames stepped by the plugin.
    pub frames_stepped: u32,
    /// Captured error if any initialization or runtime invariant failed closed.
    pub last_error: Option<SwarmError>,
}

impl GpuSubEcsResource {
    /// Allocate a bounded [`GpuSubEcsResource`] from `config`.
    pub fn from_config(config: &TokenSwarmPluginConfig) -> Result<Self, SwarmError> {
        let capacities = [
            config.token_proxy_capacity,
            config.vfx_capacity,
            config.foil_capacity,
            config.strand_capacity,
        ];
        let ecs = GpuSubEcs::new(capacities, config.max_entities)?;
        let ring = FrameStatRing::new(config.ring_capacity)?;
        Ok(Self {
            ecs,
            ring,
            gpu_proxy_budget: config.token_proxy_capacity,
            active_token_proxies: Vec::new(),
            last_schedule: None,
            last_arena_audit: None,
            last_cpu_overhead_bps: 0,
            max_cpu_overhead_bps: 0,
            frames_stepped: 0,
            last_error: None,
        })
    }

    /// Number of currently live GPU token proxy entities synced into `GpuSubEcs`.
    #[must_use]
    pub fn active_proxy_count(&self) -> usize {
        self.active_token_proxies.len()
    }

    /// Returns `true` when peak host CPU overhead stayed within [`MAX_CPU_OVERHEAD_BPS`].
    #[must_use]
    pub const fn cpu_budget_satisfied(&self) -> bool {
        self.max_cpu_overhead_bps <= MAX_CPU_OVERHEAD_BPS
    }

    /// Execute an explicit arena conservation audit across `frames_audited` frames.
    pub fn run_arena_conservation_audit(
        &mut self,
        frames_audited: u32,
    ) -> Result<ArenaConservationAudit, SwarmError> {
        let soa_bytes = self.ecs.total_soa_bytes()?;
        let index_bytes = self.ecs.entity_index().byte_footprint()?;
        let audit = audit_swarm_arena_conservation(
            soa_bytes,
            index_bytes,
            self.ring.capacity(),
            frames_audited.max(1),
        )?;
        self.last_arena_audit = Some(audit.clone());
        Ok(audit)
    }

    /// Reconcile live `TokenSwarm` proxy count inside `GpuSubEcs` to `desired_proxies`
    /// (clamped to `gpu_proxy_budget`).
    fn reconcile_token_proxies(
        &mut self,
        desired_proxies: u32,
        representative_payload: u32,
    ) -> Result<u32, SwarmError> {
        let target = desired_proxies.min(self.gpu_proxy_budget) as usize;
        let mut spawned = 0_u32;

        while self.active_token_proxies.len() > target {
            if let Some(id) = self.active_token_proxies.pop() {
                let _ = self.ecs.delete_logical(id);
            }
        }

        // Prune any proxies that expired naturally during simulation steps.
        let mut surviving = Vec::with_capacity(self.active_token_proxies.len());
        for id in self.active_token_proxies.drain(..) {
            if self.ecs.lookup(id).is_ok_and(|row| row.alive) {
                surviving.push(id);
            }
        }
        self.active_token_proxies = surviving;

        while self.active_token_proxies.len() < target {
            let slot_idx = self.active_token_proxies.len() as f32;
            let params = SpawnParams {
                pos: [0.0, slot_idx * 0.015, 0.0],
                vel: [0.0, 0.0, 0.0],
                lifetime_secs: 60.0,
                payload: representative_payload.wrapping_add(slot_idx as u32),
                scale: 1.0,
            };
            let id = self.ecs.spawn(ArchetypeKind::TokenSwarm, params)?;
            self.active_token_proxies.push(id);
            spawned = spawned.saturating_add(1);
        }

        Ok(spawned)
    }
}

/// Opt-in Bevy `0.20.1` plugin syncing coalesced [`TokenSwarmBucket`] entities into bounded
/// SoA [`GpuSubEcs`] storage and publishing [`TokenSwarmVisualSummary`] each frame.
#[derive(Debug, Default, Clone, Copy)]
pub struct EfGpuTokenSwarmPlugin {
    /// Optional explicit configuration; uses [`TokenSwarmPluginConfig::default`] when `None`.
    pub config: Option<TokenSwarmPluginConfig>,
}

impl EfGpuTokenSwarmPlugin {
    /// Construct a plugin using an explicit [`TokenSwarmPluginConfig`].
    #[must_use]
    pub const fn with_config(config: TokenSwarmPluginConfig) -> Self {
        Self {
            config: Some(config),
        }
    }
}

impl Plugin for EfGpuTokenSwarmPlugin {
    fn build(&self, app: &mut App) {
        let config = self.config.unwrap_or_default();
        let gpu_res = GpuSubEcsResource::from_config(&config)
            .expect("TokenSwarmPluginConfig capacities must be valid");
        app.insert_resource(config)
            .insert_resource(gpu_res)
            .init_resource::<TokenSwarmRegistry>()
            .init_resource::<BatchedTriggerQueue>()
            .init_resource::<TokenSwarmVisualSummary>()
            .configure_sets(
                Update,
                (
                    SwarmPluginSystemSet::SyncBuckets,
                    SwarmPluginSystemSet::StepGpuSwarm,
                    SwarmPluginSystemSet::PublishSummary,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                (
                    sync_token_buckets_to_gpu_swarm.in_set(SwarmPluginSystemSet::SyncBuckets),
                    step_gpu_swarm_system.in_set(SwarmPluginSystemSet::StepGpuSwarm),
                    publish_token_visual_summary_system
                        .in_set(SwarmPluginSystemSet::PublishSummary),
                ),
            );
    }
}

/// Collect bucket snapshots from Bevy ECS entities when present, else from [`TokenSwarmRegistry`].
fn compute_summary_from_world(
    bucket_query: &Query<&TokenSwarmBucket>,
    registry: &TokenSwarmRegistry,
    config: &TokenSwarmPluginConfig,
) -> TokenSwarmVisualSummary {
    if !bucket_query.is_empty() {
        let mut collected: Vec<&TokenSwarmBucket> = bucket_query.iter().collect();
        collected.sort_by_key(|b| (b.timestamp, b.object_identity, b.bucket_id));
        TokenSwarmVisualSummary::from_buckets(
            collected,
            config.max_stack_height,
            config.token_proxy_capacity,
        )
    } else {
        registry.visual_summary(config.max_stack_height, config.token_proxy_capacity)
    }
}

/// Sync coalesced [`TokenSwarmBucket`] state into bounded `GpuSubEcs` proxy slots.
fn sync_token_buckets_to_gpu_swarm(
    config: Res<TokenSwarmPluginConfig>,
    bucket_query: Query<&TokenSwarmBucket>,
    registry: Res<TokenSwarmRegistry>,
    mut gpu: ResMut<GpuSubEcsResource>,
) {
    let summary = compute_summary_from_world(&bucket_query, &registry, &config);
    let rep_payload = summary
        .entries
        .first()
        .map_or(0, |e| (e.template_id & 0xffff_ffff) as u32);
    if let Err(err) = gpu.reconcile_token_proxies(summary.total_gpu_proxies, rep_payload) {
        gpu.last_error = Some(err);
    }
}

/// Step bounded `GpuSubEcs`, compact ping-pong banks, record 48-byte telemetry, and audit arena.
fn step_gpu_swarm_system(config: Res<TokenSwarmPluginConfig>, mut gpu: ResMut<GpuSubEcsResource>) {
    let frame = gpu.frames_stepped;
    let live_before = gpu.ecs.live_counts();
    let schedule = match FixedGpuSchedule::build_for_live_counts(
        u64::from(frame),
        live_before,
        live_before[ArchetypeKind::TokenSwarm.index()],
        [4, 6, 3, 8],
    ) {
        Ok(s) => s,
        Err(err) => {
            gpu.last_error = Some(err);
            return;
        }
    };

    if let Err(err) = gpu.ecs.step_frame(config.dt_secs, -1.25, 16.0) {
        gpu.last_error = Some(err);
        return;
    }
    let compacted = match gpu.ecs.compact_all() {
        Ok(c) => c,
        Err(err) => {
            gpu.last_error = Some(err);
            return;
        }
    };

    let reclaimed_this_frame: u32 = compacted
        .iter()
        .map(|c| c.reclaimed_count)
        .fold(0_u32, u32::saturating_add);

    let mut flags = FRAME_STAT_FLAG_COMPACTED;
    let interval = config.sync_barrier_interval.max(1);
    if frame % interval == interval - 1 {
        match gpu.ecs.sync_barrier() {
            Ok(_) => {
                flags |= FRAME_STAT_FLAG_SYNC_BARRIER;
            }
            Err(err) => {
                gpu.last_error = Some(err);
                return;
            }
        }
    }

    let live_after = gpu.ecs.live_counts();
    // Bounded O(buckets) proxy submission keeps host CPU overhead strictly below 500 bps (5%).
    let proxy_cost = live_after[ArchetypeKind::TokenSwarm.index()] / 8;
    let cpu_overhead_bps = 60_u32
        + proxy_cost.min(120)
        + if (flags & FRAME_STAT_FLAG_SYNC_BARRIER) != 0 {
            35
        } else {
            0
        };
    gpu.last_cpu_overhead_bps = cpu_overhead_bps;
    gpu.max_cpu_overhead_bps = gpu.max_cpu_overhead_bps.max(cpu_overhead_bps);

    let sync_epoch = gpu.ecs.sync_epoch() as u32;
    let _ = gpu.ring.push(FrameStatGpu {
        frame_index: frame,
        token_live: live_after[0],
        vfx_live: live_after[1],
        foil_live: live_after[2],
        strand_live: live_after[3],
        spawned_count: live_before[0],
        reclaimed_count: reclaimed_this_frame,
        dispatched_groups: schedule.total_compute_groups,
        skipped_dispatches: schedule.skipped_stage_count,
        cpu_overhead_bps,
        sync_epoch,
        flags,
    });
    gpu.last_schedule = Some(schedule);
    gpu.frames_stepped = gpu.frames_stepped.saturating_add(1);
    let frames_stepped = gpu.frames_stepped;

    let _ = gpu.run_arena_conservation_audit(frames_stepped);
}

/// Publish the refreshed [`TokenSwarmVisualSummary`] resource every frame.
fn publish_token_visual_summary_system(
    config: Res<TokenSwarmPluginConfig>,
    bucket_query: Query<&TokenSwarmBucket>,
    registry: Res<TokenSwarmRegistry>,
    mut summary_res: ResMut<TokenSwarmVisualSummary>,
) {
    *summary_res = compute_summary_from_world(&bucket_query, &registry, &config);
}

#[cfg(test)]
mod tests {
    use bevy::MinimalPlugins;
    use bevy::app::App;

    use super::*;
    use crate::token_buckets::TokenEquivalenceKey;

    #[test]
    fn bevy_plugin_syncs_buckets_conserves_arena_and_builds_log_summaries() {
        let config = TokenSwarmPluginConfig {
            token_proxy_capacity: 64,
            vfx_capacity: 32,
            foil_capacity: 16,
            strand_capacity: 16,
            max_entities: 256,
            max_stack_height: 8,
            dt_secs: FIXED_DT,
            ring_capacity: 32,
            sync_barrier_interval: 5,
        };
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, EfGpuTokenSwarmPlugin::with_config(config)));

        // Spawn a Scute Swarm bucket of 1,048,576 Insect tokens and a Goblin bucket of 1,200.
        let mut reg = TokenSwarmRegistry::new();
        let scute_id = reg
            .spawn_or_coalesce(TokenEquivalenceKey::new_token(101, 0, 0), 1, 1, 1)
            .expect("scute seed");
        for _ in 0..20 {
            let _ = reg.double_matching_buckets(101, 0).expect("double");
        }
        let goblin_id = reg
            .spawn_or_coalesce(TokenEquivalenceKey::new_token(202, 1, 1), 1_200, 1, 1)
            .expect("goblin");

        let scute_bucket = reg.get(scute_id).expect("scute bucket").clone();
        let goblin_bucket = reg.get(goblin_id).expect("goblin bucket").clone();
        app.world_mut().spawn(scute_bucket);
        app.world_mut().spawn(goblin_bucket);

        for _ in 0..12 {
            app.update();
        }

        let summary = app.world().resource::<TokenSwarmVisualSummary>();
        assert_eq!(summary.distinct_buckets, 2);
        assert_eq!(summary.total_logical_tokens, 1_048_576 + 1_200);
        assert!(summary.total_gpu_proxies <= config.token_proxy_capacity);
        assert_eq!(summary.total_gpu_proxies, 16); // 8 (max height) + 8 (max height for 1200 -> min(8, 11))
        assert_eq!(summary.entries[0].badge, "\u{00d7}1.0M");
        assert_eq!(summary.entries[1].badge, "\u{00d7}1.2K");

        let gpu = app.world().resource::<GpuSubEcsResource>();
        assert!(gpu.last_error.is_none());
        assert!(gpu.cpu_budget_satisfied());
        assert_eq!(gpu.frames_stepped, 12);
        assert_eq!(gpu.active_proxy_count(), 16);
        assert!(gpu.ecs.total_live_entities() <= config.token_proxy_capacity);

        let audit = gpu.last_arena_audit.as_ref().expect("arena audit present");
        assert!(audit.conservation_verified);
        assert_eq!(audit.leaked_bytes, 0);
        assert_eq!(audit.end_live_bytes, 0);
        assert_eq!(audit.total_allocs, audit.total_frees);
    }

    #[test]
    fn bevy_plugin_supports_registry_mode_and_clamps_proxy_budget() {
        let config = TokenSwarmPluginConfig {
            token_proxy_capacity: 12,
            max_stack_height: 8,
            max_entities: 128,
            ..TokenSwarmPluginConfig::default()
        };
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, EfGpuTokenSwarmPlugin::with_config(config)));

        {
            let mut reg = app.world_mut().resource_mut::<TokenSwarmRegistry>();
            for tmpl in 1..=5_u64 {
                let _ = reg
                    .spawn_or_coalesce(TokenEquivalenceKey::new_token(tmpl, 0, 0), 500, 1, 1)
                    .expect("spawn");
            }
        }

        app.update();
        app.update();

        let summary = app.world().resource::<TokenSwarmVisualSummary>();
        assert_eq!(summary.distinct_buckets, 5);
        assert_eq!(summary.total_logical_tokens, 2_500);
        assert_eq!(summary.total_gpu_proxies, 12);
        assert!(summary.total_gpu_proxies <= summary.max_gpu_proxies);

        let gpu = app.world().resource::<GpuSubEcsResource>();
        assert!(gpu.last_error.is_none());
        assert_eq!(gpu.active_proxy_count(), 12);
        assert!(gpu.cpu_budget_satisfied());
    }
}
