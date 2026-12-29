//! Deterministic parallel ECS batch scheduler pairing Bevy `0.20.1`
//! `ComputeTaskPool` and `Query::par_iter_mut()` with entity-ID-ordered reduction.
//!
//! Guarantees bit-for-bit identical replay/multiplayer digests between serial
//! execution and multi-threaded worker execution across token swarms, character
//! wetness ODE stepping, and acoustic ray batch preparation.

use serde::{Deserialize, Serialize};

#[cfg(feature = "bevy-plugin")]
use bevy::app::{App, Plugin, Update};
#[cfg(feature = "bevy-plugin")]
use bevy::ecs::batching::BatchingStrategy;
#[cfg(feature = "bevy-plugin")]
use bevy::ecs::component::Component;
#[cfg(feature = "bevy-plugin")]
use bevy::ecs::resource::Resource;
#[cfg(feature = "bevy-plugin")]
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
#[cfg(feature = "bevy-plugin")]
use bevy::ecs::system::{Query, Res, ResMut};
#[cfg(feature = "bevy-plugin")]
use bevy::tasks::ComputeTaskPool;

/// Number of bounded zero-assumption `#[cfg(kani)]` harnesses in this module.
pub const PARALLEL_ECS_KANI_HARNESS_COUNT: usize = 3;

/// Default work-item chunk size for `ComputeTaskPool` and `par_iter_mut()` batching.
pub const DEFAULT_PARALLEL_CHUNK_SIZE: usize = 256;

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;
/// Representative ISO-inspired air absorption rates in dB/m (`250 Hz`, `1 kHz`, `4 kHz`).
const AIR_ALPHA_DB_PER_M: [f32; 3] = [0.001_2, 0.004_6, 0.029];

/// Contiguous half-open chunk slice `[start, end)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChunkRange {
    /// Inclusive start element index.
    pub start: usize,
    /// Exclusive end element index (`start <= end`).
    pub end: usize,
}

impl ChunkRange {
    /// Number of elements covered by this chunk.
    #[must_use]
    pub const fn len(self) -> usize {
        self.end.saturating_sub(self.start)
    }

    /// Returns `true` when this chunk contains zero elements.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.end <= self.start
    }
}

/// Partitions `total` items into contiguous non-overlapping chunks of at most `chunk_size`.
///
/// Guarantees `sum(c.len()) == total` for all valid inputs (falling back to `1` if `chunk_size == 0`).
#[must_use]
pub fn partition_chunks(total: usize, chunk_size: usize) -> Vec<ChunkRange> {
    if total == 0 {
        return Vec::new();
    }
    let step = chunk_size.max(1);
    let mut chunks = Vec::with_capacity(total.div_ceil(step));
    let mut start = 0usize;
    while start < total {
        let end = start.saturating_add(step).min(total);
        chunks.push(ChunkRange { start, end });
        start = end;
    }
    chunks
}

/// Configuration parameters shared across serial, `ComputeTaskPool`, and `par_iter_mut()` paths.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ParallelSchedulerConfig {
    /// Work-item count per worker batch.
    pub chunk_size: usize,
    /// Simulation timestep in seconds.
    pub dt_s: f32,
    /// Vertical gravity acceleration (m/s^2) applied to airborne tokens.
    pub gravity_y: f32,
    /// Containment arena radius (m) for token bounce wrapping.
    pub bound_radius_m: f32,
    /// Normalized rainfall rate `[0.0, 1.0]` for wetness stepping.
    pub rain_intensity: f32,
    /// Evaporation multiplier `[0.0, 10.0]` for wetness drying.
    pub drying_rate: f32,
    /// Iterations of kinematic/ODE sub-work per entity tick.
    pub substeps: u32,
}

impl Default for ParallelSchedulerConfig {
    fn default() -> Self {
        Self {
            chunk_size: DEFAULT_PARALLEL_CHUNK_SIZE,
            dt_s: 1.0 / 60.0,
            gravity_y: -9.81,
            bound_radius_m: 12.0,
            rain_intensity: 0.75,
            drying_rate: 0.25,
            substeps: 4,
        }
    }
}

/// Per-entity work item for deterministic MTG token swarm stepping.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TokenSwarmWorkItem {
    /// Stable monotonic entity identifier used for deterministic reduction ordering.
    pub entity_id: u64,
    /// World-space position `[x, y, z]` in meters.
    pub pos: [f32; 3],
    /// World-space velocity `[vx, vy, vz]` in m/s.
    pub vel: [f32; 3],
    /// Base power statistic.
    pub power: i32,
    /// Base toughness statistic.
    pub toughness: i32,
    /// Whether this token remains active on the battlefield.
    pub alive: bool,
    /// Whether this token is tapped.
    pub tapped: bool,
    /// Visibility output flag populated during batch evaluation.
    pub visible: bool,
}

/// Per-entity work item for deterministic character wetness continuity stepping.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WetnessWorkItem {
    /// Stable monotonic entity identifier used for deterministic reduction ordering.
    pub entity_id: u64,
    /// Overhead shelter occlusion factor in `[0.0, 1.0]` (`1.0` = completely dry shelter).
    pub sky_occlusion: f32,
    /// Shoulder surface wetness in `[0.0, 1.0]`.
    pub shoulder: f32,
    /// Clavicle pooling wetness in `[0.0, 1.0]`.
    pub clavicle: f32,
    /// Upper bodice fabric wicking wetness in `[0.0, 1.0]`.
    pub bodice: f32,
    /// Lower skirt hem wetness in `[0.0, 1.0]`.
    pub skirt: f32,
    /// Computed mean torso/garment wetness in `[0.0, 1.0]`.
    pub mean_wetness: f32,
}

/// Per-entity work item for deterministic acoustic ray batch preparation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AcousticRayWorkItem {
    /// Stable monotonic entity identifier used for deterministic reduction ordering.
    pub entity_id: u64,
    /// Ray origin `[x, y, z]` in meters.
    pub origin: [f32; 3],
    /// Ray direction `[dx, dy, dz]`.
    pub dir: [f32; 3],
    /// Propagation distance in meters.
    pub distance_m: f32,
    /// Direct 3-band transmission gain `[low, mid, high]` after air absorption.
    pub band_gain: [f32; 3],
    /// Perceptually weighted attenuation scalar `[0.0, 1.0]`.
    pub perceptual_gain: f32,
}

/// Order-independent deterministic summary produced by serial or parallel execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ParallelBatchDigest {
    /// Exact number of entities processed.
    pub item_count: usize,
    /// Count of active/visible items (workload-dependent metric).
    pub active_count: usize,
    /// Number of worker chunks evaluated.
    pub chunk_count: usize,
    /// Bit-for-bit identical FNV-1a 64-bit digest sorted strictly by ascending `entity_id`.
    pub ordered_digest: u64,
}

/// Advances one [`TokenSwarmWorkItem`] deterministically with zero side effects.
pub fn step_token_item(item: &mut TokenSwarmWorkItem, cfg: &ParallelSchedulerConfig) {
    let dt = clamp_finite(cfg.dt_s, 0.0, 0.25);
    let substeps = cfg.substeps.max(1);
    let sub_dt = dt / (substeps as f32);
    let radius = clamp_finite(cfg.bound_radius_m, 0.5, 1_000.0);
    let gravity = clamp_finite(cfg.gravity_y, -50.0, 50.0);

    if !item.alive {
        item.visible = false;
        return;
    }

    for _ in 0..substeps {
        item.vel[1] = clamp_finite(item.vel[1] + gravity * sub_dt, -40.0, 40.0);
        for axis in 0..3 {
            item.pos[axis] =
                clamp_finite(item.pos[axis] + item.vel[axis] * sub_dt, -1000.0, 1000.0);
        }
        if item.pos[1] < 0.0 {
            item.pos[1] = 0.0;
            item.vel[1] = item.vel[1].abs() * 0.45;
        }
        let horiz_sq = item.pos[0] * item.pos[0] + item.pos[2] * item.pos[2];
        if horiz_sq > radius * radius {
            let len = horiz_sq.sqrt().max(1.0e-5);
            let scale = radius / len;
            item.pos[0] *= scale;
            item.pos[2] *= scale;
            item.vel[0] = -item.vel[0] * 0.7;
            item.vel[2] = -item.vel[2] * 0.7;
        }
    }

    let dist_sq = item.pos[0] * item.pos[0] + item.pos[1] * item.pos[1] + item.pos[2] * item.pos[2];
    item.visible = item.alive && item.toughness > 0 && dist_sq <= (radius * 1.5) * (radius * 1.5);
}

/// Advances one [`WetnessWorkItem`] with finite `[0.0, 1.0]` continuity clamping.
pub fn step_wetness_item(item: &mut WetnessWorkItem, cfg: &ParallelSchedulerConfig) {
    let dt = clamp_finite(cfg.dt_s, 0.0, 0.25);
    let substeps = cfg.substeps.max(1);
    let sub_dt = dt / (substeps as f32);
    let rain = clamp_finite(cfg.rain_intensity, 0.0, 1.0);
    let dry = clamp_finite(cfg.drying_rate, 0.0, 10.0);
    let occ = clamp_finite(item.sky_occlusion, 0.0, 1.0);
    let intake = rain * (1.0 - occ);

    let mut shoulder = clamp_finite(item.shoulder, 0.0, 1.0);
    let mut clavicle = clamp_finite(item.clavicle, 0.0, 1.0);
    let mut bodice = clamp_finite(item.bodice, 0.0, 1.0);
    let mut skirt = clamp_finite(item.skirt, 0.0, 1.0);

    for _ in 0..substeps {
        shoulder = clamp_finite(
            shoulder + (intake * 0.35 - dry * 0.08 * shoulder) * sub_dt,
            0.0,
            1.0,
        );
        let flux_sc = (shoulder * 0.14 * sub_dt).min(shoulder);
        shoulder = clamp_finite(shoulder - flux_sc, 0.0, 1.0);
        clavicle = clamp_finite(
            clavicle + flux_sc - dry * 0.05 * clavicle * sub_dt,
            0.0,
            1.0,
        );

        let flux_cb = (clavicle * 0.16 * sub_dt).min(clavicle);
        clavicle = clamp_finite(clavicle - flux_cb, 0.0, 1.0);
        bodice = clamp_finite(bodice + flux_cb - dry * 0.03 * bodice * sub_dt, 0.0, 1.0);

        let flux_bs = (bodice * 0.10 * sub_dt).min(bodice);
        bodice = clamp_finite(bodice - flux_bs, 0.0, 1.0);
        skirt = clamp_finite(skirt + flux_bs - dry * 0.025 * skirt * sub_dt, 0.0, 1.0);
    }

    item.shoulder = shoulder;
    item.clavicle = clavicle;
    item.bodice = bodice;
    item.skirt = skirt;
    item.mean_wetness = clamp_finite((shoulder + clavicle + bodice + skirt) * 0.25, 0.0, 1.0);
}

/// Normalizes ray direction and computes ISO-inspired 3-band air absorption attenuation.
pub fn step_acoustic_ray_item(item: &mut AcousticRayWorkItem, substeps: u32) {
    let dx = f64::from(sanitize_finite(item.dir[0]));
    let dy = f64::from(sanitize_finite(item.dir[1]));
    let dz = f64::from(sanitize_finite(item.dir[2]));
    let len = (dx * dx + dy * dy + dz * dz).sqrt();
    if !len.is_finite() || len <= 1.0e-6 {
        item.dir = [0.0, 0.0, -1.0];
    } else {
        item.dir = [(dx / len) as f32, (dy / len) as f32, (dz / len) as f32];
    }

    let d = clamp_finite(item.distance_m, 0.0, 50_000.0);
    let steps = substeps.max(1) as f32;
    let step_d = d / steps;
    let mut gains = [1.0_f32; 3];
    for _ in 0..substeps.max(1) {
        for (band, alpha) in AIR_ALPHA_DB_PER_M.iter().enumerate() {
            let db = alpha * step_d;
            let att = clamp_finite(10.0_f32.powf(-db / 20.0), 0.0, 1.0);
            gains[band] = clamp_finite(gains[band] * att, 0.0, 1.0);
        }
    }
    item.band_gain = gains;
    item.perceptual_gain =
        clamp_finite(0.2 * gains[0] + 0.35 * gains[1] + 0.45 * gains[2], 0.0, 1.0);
}

/// Canonical deterministic item hash for a [`TokenSwarmWorkItem`].
#[must_use]
pub fn hash_token_item(item: &TokenSwarmWorkItem) -> u64 {
    let mut h = FNV_OFFSET_BASIS;
    mix_u64(&mut h, item.entity_id);
    for c in item.pos {
        mix_f32(&mut h, c);
    }
    for v in item.vel {
        mix_f32(&mut h, v);
    }
    mix_u32(&mut h, item.power as u32);
    mix_u32(&mut h, item.toughness as u32);
    let flags =
        u32::from(item.alive) | (u32::from(item.tapped) << 1) | (u32::from(item.visible) << 2);
    mix_u32(&mut h, flags);
    h
}

/// Canonical deterministic item hash for a [`WetnessWorkItem`].
#[must_use]
pub fn hash_wetness_item(item: &WetnessWorkItem) -> u64 {
    let mut h = FNV_OFFSET_BASIS;
    mix_u64(&mut h, item.entity_id);
    mix_f32(&mut h, item.sky_occlusion);
    mix_f32(&mut h, item.shoulder);
    mix_f32(&mut h, item.clavicle);
    mix_f32(&mut h, item.bodice);
    mix_f32(&mut h, item.skirt);
    mix_f32(&mut h, item.mean_wetness);
    h
}

/// Canonical deterministic item hash for an [`AcousticRayWorkItem`].
#[must_use]
pub fn hash_acoustic_item(item: &AcousticRayWorkItem) -> u64 {
    let mut h = FNV_OFFSET_BASIS;
    mix_u64(&mut h, item.entity_id);
    for c in item.origin {
        mix_f32(&mut h, c);
    }
    for d in item.dir {
        mix_f32(&mut h, d);
    }
    mix_f32(&mut h, item.distance_m);
    for g in item.band_gain {
        mix_f32(&mut h, g);
    }
    mix_f32(&mut h, item.perceptual_gain);
    h
}

/// Sorts `(entity_id, item_hash)` pairs strictly by ascending `entity_id` and reduces them
/// into a single order-independent FNV-1a 64-bit digest.
#[must_use]
pub fn reduce_ordered_digest(entries: &mut [(u64, u64)]) -> u64 {
    entries.sort_unstable_by_key(|&(id, _)| id);
    let mut h = FNV_OFFSET_BASIS;
    mix_u64(&mut h, entries.len() as u64);
    for &(id, item_hash) in entries.iter() {
        mix_u64(&mut h, id);
        mix_u64(&mut h, item_hash);
    }
    h
}

/// Serial reference execution for token swarm stepping.
pub fn execute_tokens_serial(
    items: &mut [TokenSwarmWorkItem],
    cfg: &ParallelSchedulerConfig,
) -> ParallelBatchDigest {
    let mut pairs = Vec::with_capacity(items.len());
    let mut active_count = 0usize;
    for item in items.iter_mut() {
        step_token_item(item, cfg);
        if item.visible {
            active_count += 1;
        }
        pairs.push((item.entity_id, hash_token_item(item)));
    }
    ParallelBatchDigest {
        item_count: items.len(),
        active_count,
        chunk_count: usize::from(!items.is_empty()),
        ordered_digest: reduce_ordered_digest(&mut pairs),
    }
}

/// Serial reference execution for wetness stepping.
pub fn execute_wetness_serial(
    items: &mut [WetnessWorkItem],
    cfg: &ParallelSchedulerConfig,
) -> ParallelBatchDigest {
    let mut pairs = Vec::with_capacity(items.len());
    let mut active_count = 0usize;
    for item in items.iter_mut() {
        step_wetness_item(item, cfg);
        if item.mean_wetness > 0.05 {
            active_count += 1;
        }
        pairs.push((item.entity_id, hash_wetness_item(item)));
    }
    ParallelBatchDigest {
        item_count: items.len(),
        active_count,
        chunk_count: usize::from(!items.is_empty()),
        ordered_digest: reduce_ordered_digest(&mut pairs),
    }
}

/// Serial reference execution for acoustic ray batch preparation.
pub fn execute_acoustic_serial(
    items: &mut [AcousticRayWorkItem],
    cfg: &ParallelSchedulerConfig,
) -> ParallelBatchDigest {
    let mut pairs = Vec::with_capacity(items.len());
    let mut active_count = 0usize;
    for item in items.iter_mut() {
        step_acoustic_ray_item(item, cfg.substeps);
        if item.perceptual_gain > 0.05 {
            active_count += 1;
        }
        pairs.push((item.entity_id, hash_acoustic_item(item)));
    }
    ParallelBatchDigest {
        item_count: items.len(),
        active_count,
        chunk_count: usize::from(!items.is_empty()),
        ordered_digest: reduce_ordered_digest(&mut pairs),
    }
}

/// Parallel `ComputeTaskPool` token swarm stepping with deterministic entity-ID-ordered reduction.
#[cfg(feature = "bevy-plugin")]
pub fn execute_tokens_compute_pool(
    items: &mut [TokenSwarmWorkItem],
    cfg: &ParallelSchedulerConfig,
) -> ParallelBatchDigest {
    let chunk_size = cfg.chunk_size.max(1);
    let pool = ComputeTaskPool::get();
    let chunk_results: Vec<(usize, Vec<(u64, u64)>)> = pool.scope(|scope| {
        for chunk in items.chunks_mut(chunk_size) {
            scope.spawn(async move {
                let mut pairs = Vec::with_capacity(chunk.len());
                let mut active = 0usize;
                for item in chunk.iter_mut() {
                    step_token_item(item, cfg);
                    if item.visible {
                        active += 1;
                    }
                    pairs.push((item.entity_id, hash_token_item(item)));
                }
                (active, pairs)
            });
        }
    });
    let chunk_count = chunk_results.len();
    let mut active_count = 0usize;
    let mut all_pairs = Vec::with_capacity(items.len());
    for (active, mut pairs) in chunk_results {
        active_count += active;
        all_pairs.append(&mut pairs);
    }
    ParallelBatchDigest {
        item_count: items.len(),
        active_count,
        chunk_count,
        ordered_digest: reduce_ordered_digest(&mut all_pairs),
    }
}

/// Parallel `ComputeTaskPool` wetness stepping with deterministic entity-ID-ordered reduction.
#[cfg(feature = "bevy-plugin")]
pub fn execute_wetness_compute_pool(
    items: &mut [WetnessWorkItem],
    cfg: &ParallelSchedulerConfig,
) -> ParallelBatchDigest {
    let chunk_size = cfg.chunk_size.max(1);
    let pool = ComputeTaskPool::get();
    let chunk_results: Vec<(usize, Vec<(u64, u64)>)> = pool.scope(|scope| {
        for chunk in items.chunks_mut(chunk_size) {
            scope.spawn(async move {
                let mut pairs = Vec::with_capacity(chunk.len());
                let mut active = 0usize;
                for item in chunk.iter_mut() {
                    step_wetness_item(item, cfg);
                    if item.mean_wetness > 0.05 {
                        active += 1;
                    }
                    pairs.push((item.entity_id, hash_wetness_item(item)));
                }
                (active, pairs)
            });
        }
    });
    let chunk_count = chunk_results.len();
    let mut active_count = 0usize;
    let mut all_pairs = Vec::with_capacity(items.len());
    for (active, mut pairs) in chunk_results {
        active_count += active;
        all_pairs.append(&mut pairs);
    }
    ParallelBatchDigest {
        item_count: items.len(),
        active_count,
        chunk_count,
        ordered_digest: reduce_ordered_digest(&mut all_pairs),
    }
}

/// Parallel `ComputeTaskPool` acoustic ray prep with deterministic entity-ID-ordered reduction.
#[cfg(feature = "bevy-plugin")]
pub fn execute_acoustic_compute_pool(
    items: &mut [AcousticRayWorkItem],
    cfg: &ParallelSchedulerConfig,
) -> ParallelBatchDigest {
    let chunk_size = cfg.chunk_size.max(1);
    let pool = ComputeTaskPool::get();
    let chunk_results: Vec<(usize, Vec<(u64, u64)>)> = pool.scope(|scope| {
        for chunk in items.chunks_mut(chunk_size) {
            scope.spawn(async move {
                let mut pairs = Vec::with_capacity(chunk.len());
                let mut active = 0usize;
                for item in chunk.iter_mut() {
                    step_acoustic_ray_item(item, cfg.substeps);
                    if item.perceptual_gain > 0.05 {
                        active += 1;
                    }
                    pairs.push((item.entity_id, hash_acoustic_item(item)));
                }
                (active, pairs)
            });
        }
    });
    let chunk_count = chunk_results.len();
    let mut active_count = 0usize;
    let mut all_pairs = Vec::with_capacity(items.len());
    for (active, mut pairs) in chunk_results {
        active_count += active;
        all_pairs.append(&mut pairs);
    }
    ParallelBatchDigest {
        item_count: items.len(),
        active_count,
        chunk_count,
        ordered_digest: reduce_ordered_digest(&mut all_pairs),
    }
}

/// ECS component wrapping [`TokenSwarmWorkItem`] for `Query::par_iter_mut()` scheduling.
#[cfg(feature = "bevy-plugin")]
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ParallelTokenComponent(pub TokenSwarmWorkItem);

/// ECS component wrapping [`WetnessWorkItem`] for `Query::par_iter_mut()` scheduling.
#[cfg(feature = "bevy-plugin")]
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ParallelWetnessComponent(pub WetnessWorkItem);

/// ECS component wrapping [`AcousticRayWorkItem`] for `Query::par_iter_mut()` scheduling.
#[cfg(feature = "bevy-plugin")]
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ParallelAcousticRayComponent(pub AcousticRayWorkItem);

/// Ordered system sets for [`ParallelEcsSchedulerPlugin`].
#[cfg(feature = "bevy-plugin")]
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ParallelEcsSystems {
    /// Parallel `par_iter_mut()` step for token swarm entities.
    StepTokens,
    /// Parallel `par_iter_mut()` step for character wetness entities.
    StepWetness,
    /// Parallel `par_iter_mut()` step for acoustic ray preparation entities.
    StepAcousticRays,
    /// Deterministic entity-ID-ordered digest reduction across all three domains.
    ReduceDigests,
}

/// Bevy resource storing parallel scheduler configuration and deterministic frame digests.
#[cfg(feature = "bevy-plugin")]
#[derive(Resource, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ParallelEcsSchedulerState {
    /// Active simulation and batching parameters.
    pub config: ParallelSchedulerConfig,
    /// Most recent deterministic token swarm digest.
    pub last_token_digest: ParallelBatchDigest,
    /// Most recent deterministic wetness digest.
    pub last_wetness_digest: ParallelBatchDigest,
    /// Most recent deterministic acoustic ray prep digest.
    pub last_acoustic_digest: ParallelBatchDigest,
    /// Total completed scheduler ticks.
    pub tick_count: u64,
}

/// Headless-safe Bevy `0.20.1` plugin running `Query::par_iter_mut()` batches followed by
/// deterministic entity-ID-ordered digest reduction.
#[cfg(feature = "bevy-plugin")]
#[derive(Debug, Clone, Default)]
pub struct ParallelEcsSchedulerPlugin {
    /// Initial configuration installed into [`ParallelEcsSchedulerState`].
    pub config: ParallelSchedulerConfig,
}

#[cfg(feature = "bevy-plugin")]
impl ParallelEcsSchedulerPlugin {
    /// Creates a plugin configured with explicit batching and simulation parameters.
    #[must_use]
    pub const fn new(config: ParallelSchedulerConfig) -> Self {
        Self { config }
    }
}

#[cfg(feature = "bevy-plugin")]
impl Plugin for ParallelEcsSchedulerPlugin {
    fn build(&self, app: &mut App) {
        let state = ParallelEcsSchedulerState {
            config: self.config,
            ..ParallelEcsSchedulerState::default()
        };
        app.insert_resource(state)
            .configure_sets(
                Update,
                (
                    ParallelEcsSystems::StepTokens,
                    ParallelEcsSystems::StepWetness,
                    ParallelEcsSystems::StepAcousticRays,
                    ParallelEcsSystems::ReduceDigests,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                parallel_step_tokens_system.in_set(ParallelEcsSystems::StepTokens),
            )
            .add_systems(
                Update,
                parallel_step_wetness_system.in_set(ParallelEcsSystems::StepWetness),
            )
            .add_systems(
                Update,
                parallel_step_acoustic_rays_system.in_set(ParallelEcsSystems::StepAcousticRays),
            )
            .add_systems(
                Update,
                reduce_parallel_digests_system.in_set(ParallelEcsSystems::ReduceDigests),
            );
    }
}

/// Steps all [`ParallelTokenComponent`] entities in parallel via `Query::par_iter_mut()`.
#[cfg(feature = "bevy-plugin")]
pub fn parallel_step_tokens_system(
    state: Res<ParallelEcsSchedulerState>,
    mut query: Query<&mut ParallelTokenComponent>,
) {
    let cfg = state.config;
    let batch = BatchingStrategy::fixed(cfg.chunk_size.max(1));
    query
        .par_iter_mut()
        .batching_strategy(batch)
        .for_each(|mut token| {
            step_token_item(&mut token.0, &cfg);
        });
}

/// Steps all [`ParallelWetnessComponent`] entities in parallel via `Query::par_iter_mut()`.
#[cfg(feature = "bevy-plugin")]
pub fn parallel_step_wetness_system(
    state: Res<ParallelEcsSchedulerState>,
    mut query: Query<&mut ParallelWetnessComponent>,
) {
    let cfg = state.config;
    let batch = BatchingStrategy::fixed(cfg.chunk_size.max(1));
    query
        .par_iter_mut()
        .batching_strategy(batch)
        .for_each(|mut wetness| {
            step_wetness_item(&mut wetness.0, &cfg);
        });
}

/// Steps all [`ParallelAcousticRayComponent`] entities in parallel via `Query::par_iter_mut()`.
#[cfg(feature = "bevy-plugin")]
pub fn parallel_step_acoustic_rays_system(
    state: Res<ParallelEcsSchedulerState>,
    mut query: Query<&mut ParallelAcousticRayComponent>,
) {
    let cfg = state.config;
    let batch = BatchingStrategy::fixed(cfg.chunk_size.max(1));
    query
        .par_iter_mut()
        .batching_strategy(batch)
        .for_each(|mut ray| {
            step_acoustic_ray_item(&mut ray.0, cfg.substeps);
        });
}

/// Reduces all parallel-stepped entities strictly by ascending `entity_id` for replay determinism.
#[cfg(feature = "bevy-plugin")]
pub fn reduce_parallel_digests_system(
    mut state: ResMut<ParallelEcsSchedulerState>,
    tokens: Query<&ParallelTokenComponent>,
    wetness: Query<&ParallelWetnessComponent>,
    rays: Query<&ParallelAcousticRayComponent>,
) {
    let chunk_size = state.config.chunk_size.max(1);

    let mut token_pairs = Vec::new();
    let mut token_active = 0usize;
    for t in &tokens {
        if t.0.visible {
            token_active += 1;
        }
        token_pairs.push((t.0.entity_id, hash_token_item(&t.0)));
    }
    state.last_token_digest = ParallelBatchDigest {
        item_count: token_pairs.len(),
        active_count: token_active,
        chunk_count: if token_pairs.is_empty() {
            0
        } else {
            token_pairs.len().div_ceil(chunk_size)
        },
        ordered_digest: reduce_ordered_digest(&mut token_pairs),
    };

    let mut wetness_pairs = Vec::new();
    let mut wetness_active = 0usize;
    for w in &wetness {
        if w.0.mean_wetness > 0.05 {
            wetness_active += 1;
        }
        wetness_pairs.push((w.0.entity_id, hash_wetness_item(&w.0)));
    }
    state.last_wetness_digest = ParallelBatchDigest {
        item_count: wetness_pairs.len(),
        active_count: wetness_active,
        chunk_count: if wetness_pairs.is_empty() {
            0
        } else {
            wetness_pairs.len().div_ceil(chunk_size)
        },
        ordered_digest: reduce_ordered_digest(&mut wetness_pairs),
    };

    let mut ray_pairs = Vec::new();
    let mut ray_active = 0usize;
    for r in &rays {
        if r.0.perceptual_gain > 0.05 {
            ray_active += 1;
        }
        ray_pairs.push((r.0.entity_id, hash_acoustic_item(&r.0)));
    }
    state.last_acoustic_digest = ParallelBatchDigest {
        item_count: ray_pairs.len(),
        active_count: ray_active,
        chunk_count: if ray_pairs.is_empty() {
            0
        } else {
            ray_pairs.len().div_ceil(chunk_size)
        },
        ordered_digest: reduce_ordered_digest(&mut ray_pairs),
    };

    state.tick_count = state.tick_count.wrapping_add(1);
}

#[inline]
fn sanitize_finite(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

#[inline]
fn clamp_finite(v: f32, lo: f32, hi: f32) -> f32 {
    if v.is_nan() {
        lo
    } else if v.is_infinite() {
        if v.is_sign_positive() { hi } else { lo }
    } else {
        v.clamp(lo, hi)
    }
}

#[inline]
fn mix_u32(h: &mut u64, v: u32) {
    for b in v.to_le_bytes() {
        *h ^= u64::from(b);
        *h = h.wrapping_mul(FNV_PRIME);
    }
}

#[inline]
fn mix_u64(h: &mut u64, v: u64) {
    for b in v.to_le_bytes() {
        *h ^= u64::from(b);
        *h = h.wrapping_mul(FNV_PRIME);
    }
}

#[inline]
fn mix_f32(h: &mut u64, v: f32) {
    let canonical = if v == 0.0 || !v.is_finite() { 0.0 } else { v };
    mix_u32(h, canonical.to_bits());
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    #[kani::unwind(12)]
    fn verify_chunk_partition_conservation() {
        let total: usize = kani::any();
        let chunk_size: usize = kani::any();
        if total > 10 || chunk_size == 0 || chunk_size > 10 {
            return;
        }
        let chunks = partition_chunks(total, chunk_size);
        let mut cursor = 0usize;
        let mut sum = 0usize;
        for c in chunks {
            assert!(c.start == cursor);
            assert!(c.end > c.start);
            assert!(c.len() <= chunk_size);
            cursor = c.end;
            sum += c.len();
        }
        assert!(sum == total);
        assert!(cursor == total);
    }

    #[kani::proof]
    fn verify_reduction_order_invariance() {
        let a: (u64, u64) = (kani::any(), kani::any());
        let b: (u64, u64) = (kani::any(), kani::any());
        let c: (u64, u64) = (kani::any(), kani::any());
        if a.0 == b.0 || b.0 == c.0 || a.0 == c.0 {
            return;
        }
        let mut order1 = [a, b, c];
        let mut order2 = [c, a, b];
        let d1 = reduce_ordered_digest(&mut order1);
        let d2 = reduce_ordered_digest(&mut order2);
        assert!(d1 == d2);
    }

    #[kani::proof]
    #[kani::unwind(4)]
    fn verify_wetness_step_unit_bounded() {
        let mut item = WetnessWorkItem {
            entity_id: 1,
            sky_occlusion: kani::any(),
            shoulder: kani::any(),
            clavicle: kani::any(),
            bodice: kani::any(),
            skirt: kani::any(),
            mean_wetness: 0.0,
        };
        let cfg = ParallelSchedulerConfig {
            substeps: 1,
            dt_s: 0.016,
            rain_intensity: 0.8,
            drying_rate: 0.2,
            ..ParallelSchedulerConfig::default()
        };
        step_wetness_item(&mut item, &cfg);
        assert!(item.shoulder.is_finite() && (0.0..=1.0).contains(&item.shoulder));
        assert!(item.clavicle.is_finite() && (0.0..=1.0).contains(&item.clavicle));
        assert!(item.bodice.is_finite() && (0.0..=1.0).contains(&item.bodice));
        assert!(item.skirt.is_finite() && (0.0..=1.0).contains(&item.skirt));
        assert!(item.mean_wetness.is_finite() && (0.0..=1.0).contains(&item.mean_wetness));
    }
}
