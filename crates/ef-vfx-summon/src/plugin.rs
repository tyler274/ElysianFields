//! Bevy `0.20.1` plugin advancing active summon sequences and ECS VFX bursts.

use bevy::MinimalPlugins;
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::prelude::{
    App, Commands, Component, Entity, Plugin, Query, Res, ResMut, Resource, Update,
};
use bevy::state::app::StatesPlugin;
use bevy::time::Time;
use ef_hsr_sets::{ElementalType, PathIdentity};
use serde::{Deserialize, Serialize};

use crate::audio::{AudioCrossfadeCommand, BossPhaseAudioDirector};
use crate::palette::{LinearColorRgba, element_palette, path_palette};
use crate::sequence::{CameraRailPose, SummonPhase, SummonSequence};
use crate::shaders::ShaderAssetCatalog;

/// System ordering stages registered by [`SummonVfxPlugin`] in [`Update`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SummonBurstSystemSet {
    /// Drain incoming [`SummonBurstEvent`] messages and spawn [`SummonBurstEntity`] actors.
    SpawnBursts,
    /// Advance active summon sequences and burst lifetimes.
    AdvanceBursts,
}

/// ECS message emitted when a summon, spell cast, or boss-phase transition triggers a VFX burst.
#[derive(Message, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SummonBurstEvent {
    /// Unique identifier for this VFX burst instance.
    pub burst_id: String,
    /// Path identity governing the arcane ring color.
    pub path: PathIdentity,
    /// Optional elemental accent color overriding the Path color.
    pub element: Option<ElementalType>,
    /// World-space origin `[x, y, z]` in meters.
    pub position: [f32; 3],
    /// Initial outer ring radius in meters.
    pub radius: f32,
    /// Total lifetime in seconds before despawn.
    pub duration_secs: f32,
    /// HDR emissive intensity multiplier (`>= 0.0`).
    pub intensity: f32,
    /// True when this burst signals a Boss Phase 1 -> Phase 2 transformation.
    pub is_boss_phase_transition: bool,
}

impl SummonBurstEvent {
    /// Resolves the HDR accent color for this burst from its element or Path identity.
    #[must_use]
    pub const fn accent_color(&self) -> LinearColorRgba {
        match self.element {
            Some(element) => element_palette(element),
            None => path_palette(self.path),
        }
    }
}

/// Active ECS VFX burst entity spawned in response to [`SummonBurstEvent`].
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SummonBurstEntity {
    /// Logical burst identifier.
    pub burst_id: String,
    /// Resolved HDR accent color.
    pub accent_color: LinearColorRgba,
    /// World-space origin `[x, y, z]`.
    pub position: [f32; 3],
    /// Current expanded radius in meters.
    pub radius: f32,
    /// Elapsed lifetime in seconds.
    pub elapsed_secs: f32,
    /// Total lifetime in seconds.
    pub duration_secs: f32,
    /// Current HDR emissive intensity.
    pub intensity: f32,
    /// True when marking a Boss Phase transition burst.
    pub is_boss_phase_transition: bool,
}

impl SummonBurstEntity {
    /// Normalized lifetime progress in `0.0..=1.0`.
    #[must_use]
    pub fn progress(&self) -> f32 {
        if self.duration_secs <= 0.0 || !self.duration_secs.is_finite() {
            return 1.0;
        }
        if self.elapsed_secs.is_nan() || self.elapsed_secs <= 0.0 {
            return 0.0;
        }
        if !self.elapsed_secs.is_finite() {
            return 1.0;
        }
        (self.elapsed_secs / self.duration_secs).clamp(0.0, 1.0)
    }
}

/// Aggregate ECS telemetry for spawned and retired summon VFX bursts.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VfxBurstMetrics {
    /// Total burst entities spawned across the session.
    pub total_spawned: u64,
    /// Total burst entities retired after completing their lifetime.
    pub total_retired: u64,
    /// Currently active burst entity count.
    pub active_count: usize,
}

/// Resource holding all active holographic summon sequences and recently retired IDs.
#[derive(Resource, Debug, Clone, Default)]
pub struct ActiveSummons {
    /// Currently playing summon sequences.
    pub sequences: Vec<SummonSequence>,
    /// Identifiers of sequences that have finished and been drained.
    pub completed_ids: Vec<String>,
    /// Most recently sampled camera rail pose, if any sequence has ticked.
    pub latest_pose: Option<CameraRailPose>,
}

impl ActiveSummons {
    /// Enqueues a new summon sequence for playback.
    pub fn push(&mut self, sequence: SummonSequence) {
        self.sequences.push(sequence);
    }

    /// Returns the number of currently active sequences.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.sequences.len()
    }

    /// Returns `true` when no summon sequences are active.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.sequences.is_empty()
    }

    /// Takes and clears the accumulated list of completed sequence IDs.
    pub fn drain_completed_ids(&mut self) -> Vec<String> {
        std::mem::take(&mut self.completed_ids)
    }
}

/// Cached PBR emissive material handles keyed by burst ID (`vfx-pbr` feature).
#[cfg(feature = "vfx-pbr")]
#[derive(Resource, Debug, Default)]
pub struct VfxPbrMaterialCatalog {
    /// Active `StandardMaterial` handles created for spawned bursts.
    pub materials:
        std::collections::BTreeMap<String, bevy::asset::Handle<bevy::pbr::StandardMaterial>>,
}

/// Bevy plugin registering summon sequence resources, VFX bursts, shader catalog,
/// and audio crossfade messages.
#[derive(Debug, Default)]
pub struct SummonVfxPlugin;

impl Plugin for SummonVfxPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ActiveSummons>()
            .init_resource::<BossPhaseAudioDirector>()
            .init_resource::<ShaderAssetCatalog>()
            .init_resource::<VfxBurstMetrics>()
            .add_message::<AudioCrossfadeCommand>()
            .add_message::<SummonBurstEvent>()
            .configure_sets(
                Update,
                SummonBurstSystemSet::SpawnBursts.before(SummonBurstSystemSet::AdvanceBursts),
            )
            .add_systems(
                Update,
                spawn_summon_bursts.in_set(SummonBurstSystemSet::SpawnBursts),
            )
            .add_systems(
                Update,
                (advance_active_summons, advance_summon_bursts)
                    .in_set(SummonBurstSystemSet::AdvanceBursts),
            );

        #[cfg(feature = "vfx-gizmos")]
        {
            use bevy::ecs::schedule::common_conditions::resource_exists;
            use bevy::gizmos::config::GizmoConfigStore;

            app.add_systems(
                Update,
                draw_summon_burst_gizmos
                    .after(SummonBurstSystemSet::AdvanceBursts)
                    .run_if(resource_exists::<GizmoConfigStore>),
            );
        }

        #[cfg(feature = "vfx-pbr")]
        {
            app.init_resource::<VfxPbrMaterialCatalog>().add_systems(
                Update,
                sync_vfx_pbr_materials.after(SummonBurstSystemSet::SpawnBursts),
            );
        }
    }
}

/// Builds a headless Bevy `0.20.1` application configured with `MinimalPlugins`,
/// `StatesPlugin`, and [`SummonVfxPlugin`].
pub fn build_headless_vfx_app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, SummonVfxPlugin));
    app
}

/// Advances every active summon sequence by `dt` seconds, updates `latest_pose`,
/// and drains completed sequences into `completed_ids`.
pub fn advance_summons_by(active: &mut ActiveSummons, dt: f32) {
    let mut remaining = Vec::with_capacity(active.sequences.len());
    let mut next_pose = None;

    for mut sequence in active.sequences.drain(..) {
        let phase = sequence.advance(dt);
        let pose = sequence.current_pose();
        if next_pose.is_none() {
            next_pose = Some(pose);
        }
        if phase == SummonPhase::Completed {
            active.completed_ids.push(sequence.sequence_id);
        } else {
            remaining.push(sequence);
        }
    }

    active.sequences = remaining;
    if next_pose.is_some() {
        active.latest_pose = next_pose;
    }
}

fn spawn_summon_bursts(
    mut events: MessageReader<SummonBurstEvent>,
    mut commands: Commands,
    mut metrics: ResMut<VfxBurstMetrics>,
) {
    for event in events.read() {
        let safe_duration = if event.duration_secs.is_finite() && event.duration_secs > 0.0 {
            event.duration_secs
        } else {
            0.5
        };
        let safe_radius = if event.radius.is_finite() && event.radius > 0.0 {
            event.radius
        } else {
            1.0
        };
        let safe_intensity = if event.intensity.is_finite() && event.intensity >= 0.0 {
            event.intensity
        } else {
            1.0
        };
        let safe_position = event
            .position
            .map(|coord| if coord.is_finite() { coord } else { 0.0 });
        let burst = SummonBurstEntity {
            burst_id: event.burst_id.clone(),
            accent_color: event.accent_color(),
            position: safe_position,
            radius: safe_radius,
            elapsed_secs: 0.0,
            duration_secs: safe_duration,
            intensity: safe_intensity,
            is_boss_phase_transition: event.is_boss_phase_transition,
        };
        #[cfg_attr(
            not(any(feature = "vfx-gizmos", feature = "vfx-pbr")),
            allow(unused_mut)
        )]
        let mut entity_cmds = commands.spawn(burst);
        #[cfg(any(feature = "vfx-gizmos", feature = "vfx-pbr"))]
        {
            entity_cmds.insert(bevy::transform::components::Transform::from_xyz(
                event.position[0],
                event.position[1],
                event.position[2],
            ));
        }
        let _ = entity_cmds;
        metrics.total_spawned = metrics.total_spawned.saturating_add(1);
        metrics.active_count = metrics.active_count.saturating_add(1);
    }
}

fn advance_active_summons(time: Res<Time>, mut active: ResMut<ActiveSummons>) {
    advance_summons_by(&mut active, time.delta_secs());
}

fn advance_summon_bursts(
    time: Res<Time>,
    mut commands: Commands,
    mut metrics: ResMut<VfxBurstMetrics>,
    mut bursts: Query<(Entity, &mut SummonBurstEntity)>,
) {
    let raw_dt = time.delta_secs();
    let dt = if raw_dt.is_finite() && raw_dt > 0.0 {
        raw_dt
    } else {
        0.0
    };
    let mut active_count = 0usize;
    for (entity, mut burst) in &mut bursts {
        burst.elapsed_secs += dt;
        let expansion = if burst.is_boss_phase_transition {
            2.4
        } else {
            1.2
        };
        burst.radius += expansion * dt;
        if burst.elapsed_secs >= burst.duration_secs {
            commands.entity(entity).despawn();
            metrics.total_retired = metrics.total_retired.saturating_add(1);
        } else {
            active_count = active_count.saturating_add(1);
        }
    }
    metrics.active_count = active_count;
}

#[cfg(feature = "vfx-gizmos")]
fn draw_summon_burst_gizmos(
    mut gizmos: bevy::gizmos::prelude::Gizmos,
    bursts: Query<&SummonBurstEntity>,
) {
    use bevy::color::{Color, LinearRgba};
    use bevy::math::{Isometry3d, Quat, Vec3};

    for burst in &bursts {
        let fade = (1.0 - burst.progress()).clamp(0.0, 1.0);
        let c = burst.accent_color;
        let color = Color::LinearRgba(LinearRgba::new(
            c.r * burst.intensity,
            c.g * burst.intensity,
            c.b * burst.intensity,
            (c.a * fade).clamp(0.0, 1.0),
        ));
        let center = Vec3::from_array(burst.position);
        let flat_iso = Isometry3d::new(center, Quat::from_rotation_x(std::f32::consts::FRAC_PI_2));
        gizmos.circle(flat_iso, burst.radius, color);
        if burst.is_boss_phase_transition {
            gizmos.line(center, center + Vec3::Y * (burst.radius * 1.5), color);
        }
    }
}

#[cfg(feature = "vfx-pbr")]
fn sync_vfx_pbr_materials(
    mut catalog: ResMut<VfxPbrMaterialCatalog>,
    materials: Option<ResMut<bevy::asset::Assets<bevy::pbr::StandardMaterial>>>,
    bursts: Query<&SummonBurstEntity>,
) {
    let Some(mut materials) = materials else {
        return;
    };
    for burst in &bursts {
        if !catalog.materials.contains_key(&burst.burst_id) {
            let c = burst.accent_color;
            let linear = bevy::color::LinearRgba::new(c.r, c.g, c.b, c.a);
            let handle = materials.add(bevy::pbr::StandardMaterial {
                base_color: bevy::color::Color::LinearRgba(linear),
                emissive: bevy::color::LinearRgba::new(
                    c.r * burst.intensity,
                    c.g * burst.intensity,
                    c.b * burst.intensity,
                    c.a,
                ),
                alpha_mode: bevy::material::AlphaMode::Blend,
                ..Default::default()
            });
            let _ = catalog.materials.insert(burst.burst_id.clone(), handle);
        }
    }
}
