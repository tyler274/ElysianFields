//! Opt-in Bevy `0.20.1` plugin driving holographic summon rigs, camera rails,
//! `FixedUpdate` deterministic progression, and `0 ms` instant tactical skip.

use bevy::app::{App, FixedUpdate, Plugin, Update};
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Commands, Query, Res, ResMut};
use bevy::time::{Fixed, Time};
use bevy::transform::components::Transform;

use crate::camera::{CameraRailPose, CameraSafeZone};
use crate::director::{HoloSummonPlayer, SummonRequest, compile_holo_summon};
use crate::types::{CueKeyframe, SummonPhase, SummonTier};

/// System ordering sets registered by [`HoloSummonDirectorPlugin`] in [`Update`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HoloSummonSystemSet {
    /// Compile and spawn incoming [`HoloSummonSpawnEvent`] requests.
    Spawn,
    /// Apply guaranteed `0 ms` [`HoloSummonSkipEvent`] settlements.
    Skip,
    /// Synchronize [`HoloSummonRigEntity`] and `Transform` from active camera/board poses.
    SyncTransforms,
}

/// ECS message requesting compilation and playback of a holographic summon sequence.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct HoloSummonSpawnEvent {
    /// Request specification compiled via [`compile_holo_summon`].
    pub request: SummonRequest,
}

/// ECS message requesting immediate `0 ms` tactical skip for a summon (or all active summons).
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct HoloSummonSkipEvent {
    /// Specific summon ID to skip, or `None` to skip all active summons.
    pub summon_id: Option<String>,
}

/// ECS component attached to every active holographic summon entity.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct HoloSummonRigEntity {
    /// Logical summon identifier.
    pub summon_id: String,
    /// Bound Stage3D actor identifier.
    pub actor_id: String,
    /// Spectacle tier.
    pub tier: SummonTier,
    /// Current phase along the choreography timeline.
    pub phase: SummonPhase,
    /// Normalized playback progress in `0.0..=1.0`.
    pub progress: f32,
    /// Normalized hologram rise progress in `0.0..=1.0`.
    pub hologram_progress: f32,
    /// Active damped camera shake intensity in `0.0..=1.0`.
    pub shake_intensity: f32,
}

/// Bevy ECS resource managing active [`HoloSummonPlayer`] instances and telemetry.
#[derive(Resource, Debug, Clone, Default)]
pub struct ActiveHoloSummons {
    /// Currently playing summon players.
    pub players: Vec<HoloSummonPlayer>,
    /// Bit-exact `(summon_id, final_board_digest)` entries for finished or skipped summons.
    pub completed_board_digests: Vec<(String, u64)>,
    /// Diagnostics for requests rejected by safe-zone or budget validation.
    pub rejected_requests: Vec<String>,
    /// Newly emitted choreography cues recorded during playback.
    pub emitted_cues: Vec<CueKeyframe>,
    /// Most recently sampled camera rail pose across active summons.
    pub latest_camera_pose: Option<CameraRailPose>,
    /// Total summons settled via guaranteed `0 ms` instant tactical skip.
    pub skipped_count: u64,
    /// Total deterministic `FixedUpdate` ticks executed.
    pub fixed_ticks: u64,
}

impl ActiveHoloSummons {
    /// Number of currently active summon players.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.players.len()
    }

    /// True when no summon players are active.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.players.is_empty()
    }
}

/// Bevy `0.20.1` plugin integrating holographic summon choreography with `FixedUpdate`,
/// `Transform`, and optional `bevy_gizmos` / `bevy_pbr` render layers.
#[derive(Debug, Default, Clone, Copy)]
pub struct HoloSummonDirectorPlugin;

impl Plugin for HoloSummonDirectorPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<ActiveHoloSummons>() {
            app.init_resource::<ActiveHoloSummons>();
        }
        app.add_message::<HoloSummonSpawnEvent>()
            .add_message::<HoloSummonSkipEvent>()
            .configure_sets(
                Update,
                (
                    HoloSummonSystemSet::Spawn.before(HoloSummonSystemSet::Skip),
                    HoloSummonSystemSet::Skip.before(HoloSummonSystemSet::SyncTransforms),
                ),
            )
            .add_systems(
                Update,
                spawn_holo_summons.in_set(HoloSummonSystemSet::Spawn),
            )
            .add_systems(Update, skip_holo_summons.in_set(HoloSummonSystemSet::Skip))
            .add_systems(
                Update,
                sync_holo_summon_transforms.in_set(HoloSummonSystemSet::SyncTransforms),
            )
            .add_systems(FixedUpdate, advance_holo_summons_fixed);

        #[cfg(feature = "holo-gizmos")]
        {
            use bevy::ecs::schedule::common_conditions::resource_exists;
            use bevy::gizmos::config::GizmoConfigStore;

            app.add_systems(
                Update,
                draw_holo_summon_gizmos
                    .after(HoloSummonSystemSet::SyncTransforms)
                    .run_if(resource_exists::<GizmoConfigStore>),
            );
        }

        #[cfg(feature = "holo-pbr")]
        {
            app.init_resource::<HoloSummonPbrVeil>().add_systems(
                Update,
                sync_holo_pbr_veil.after(HoloSummonSystemSet::SyncTransforms),
            );
        }
    }
}

/// Cached PBR veil material handle for holographic summons (`holo-pbr` feature).
#[cfg(feature = "holo-pbr")]
#[derive(Resource, Debug, Default)]
pub struct HoloSummonPbrVeil {
    /// Emissive `StandardMaterial` handle created when `Assets<StandardMaterial>` is present.
    pub material: Option<bevy::asset::Handle<bevy::pbr::StandardMaterial>>,
}

fn spawn_holo_summons(
    mut events: MessageReader<HoloSummonSpawnEvent>,
    mut active: ResMut<ActiveHoloSummons>,
    mut commands: Commands,
) {
    for event in events.read() {
        let summon_id = event.request.summon_id.clone();
        let safe_zone = CameraSafeZone::tabletop_default();
        match compile_holo_summon(&event.request, &safe_zone) {
            Ok(compiled) => {
                let actor_id = compiled.actor_id.clone();
                let tier = compiled.tier;
                let player = HoloSummonPlayer::new(compiled);
                let pose = player.current_camera_pose();
                active.latest_camera_pose = Some(pose.clone());
                active.players.push(player);
                commands.spawn((
                    HoloSummonRigEntity {
                        summon_id,
                        actor_id,
                        tier,
                        phase: pose.phase,
                        progress: 0.0,
                        hologram_progress: pose.hologram_progress,
                        shake_intensity: pose.shake_intensity,
                    },
                    Transform::from_xyz(pose.position[0], pose.position[1], pose.position[2]),
                ));
            }
            Err(err) => {
                active.rejected_requests.push(format!("{summon_id}: {err}"));
            }
        }
    }
}

fn skip_holo_summons(
    mut events: MessageReader<HoloSummonSkipEvent>,
    mut active: ResMut<ActiveHoloSummons>,
    mut commands: Commands,
    rigs: Query<(Entity, &HoloSummonRigEntity)>,
) {
    for event in events.read() {
        let drained = std::mem::take(&mut active.players);
        let mut remaining = Vec::with_capacity(drained.len());
        let mut skipped_ids = Vec::new();
        for mut player in drained {
            let matches = event
                .summon_id
                .as_deref()
                .is_none_or(|target| target == player_summon_id(&player));
            if matches {
                let id = player_summon_id(&player).to_owned();
                let settlement = player.trigger_instant_skip();
                active.emitted_cues.extend(settlement.settle_cues);
                active
                    .completed_board_digests
                    .push((id.clone(), settlement.final_board_digest));
                active.skipped_count = active.skipped_count.saturating_add(1);
                skipped_ids.push(id);
            } else {
                remaining.push(player);
            }
        }
        active.players = remaining;

        for (entity, rig) in &rigs {
            if skipped_ids.iter().any(|id| id == &rig.summon_id) {
                commands.entity(entity).despawn();
            }
        }
    }
}

fn advance_holo_summons_fixed(time: Res<Time<Fixed>>, mut active: ResMut<ActiveHoloSummons>) {
    let dt_secs = time.delta_secs();
    let dt_ms = if dt_secs.is_finite() && dt_secs > 0.0 {
        (dt_secs * 1000.0).round() as u64
    } else {
        0
    };
    active.fixed_ticks = active.fixed_ticks.saturating_add(1);
    if dt_ms == 0 {
        return;
    }

    let drained = std::mem::take(&mut active.players);
    let mut remaining = Vec::with_capacity(drained.len());
    let mut latest_pose = None;
    for mut player in drained {
        let cues = player.step_ms(dt_ms);
        active.emitted_cues.extend(cues);
        let pose = player.current_camera_pose();
        if latest_pose.is_none() {
            latest_pose = Some(pose.clone());
        }
        if player.progress() >= 1.0 {
            let id = player_summon_id(&player).to_owned();
            let settlement = player.trigger_instant_skip();
            active
                .completed_board_digests
                .push((id, settlement.final_board_digest));
        } else {
            remaining.push(player);
        }
    }
    active.players = remaining;
    if latest_pose.is_some() {
        active.latest_camera_pose = latest_pose;
    }
}

fn sync_holo_summon_transforms(
    active: Res<ActiveHoloSummons>,
    mut commands: Commands,
    mut rigs: Query<(Entity, &mut HoloSummonRigEntity, &mut Transform)>,
) {
    for (entity, mut rig, mut transform) in &mut rigs {
        if let Some(player) = active
            .players
            .iter()
            .find(|p| player_summon_id(p) == rig.summon_id)
        {
            let pose = player.current_camera_pose();
            rig.phase = pose.phase;
            rig.progress = player.progress();
            rig.hologram_progress = pose.hologram_progress;
            rig.shake_intensity = pose.shake_intensity;
            transform.translation =
                bevy::math::Vec3::new(pose.position[0], pose.position[1], pose.position[2]);
        } else {
            commands.entity(entity).despawn();
        }
    }
}

fn player_summon_id(player: &HoloSummonPlayer) -> &str {
    player.compiled_summon_id()
}

#[cfg(feature = "holo-gizmos")]
fn draw_holo_summon_gizmos(
    mut gizmos: bevy::gizmos::prelude::Gizmos,
    rigs: Query<(&HoloSummonRigEntity, &Transform)>,
) {
    use bevy::color::Color;
    use bevy::math::Vec3;

    for (rig, transform) in &rigs {
        let color = Color::srgb(0.35, 0.85, 1.0);
        let origin = transform.translation;
        gizmos.line(
            origin,
            origin + Vec3::Y * (1.0 + rig.hologram_progress * 2.0),
            color,
        );
    }
}

#[cfg(feature = "holo-pbr")]
fn sync_holo_pbr_veil(
    mut veil: ResMut<HoloSummonPbrVeil>,
    materials: Option<ResMut<bevy::asset::Assets<bevy::pbr::StandardMaterial>>>,
    rigs: Query<&HoloSummonRigEntity>,
) {
    if veil.material.is_some() || rigs.is_empty() {
        return;
    }
    let Some(mut materials) = materials else {
        return;
    };
    veil.material = Some(materials.add(bevy::pbr::StandardMaterial {
        base_color: bevy::color::Color::srgba(0.25, 0.72, 1.0, 0.35),
        emissive: bevy::color::LinearRgba::new(0.4, 1.1, 1.8, 1.0),
        alpha_mode: bevy::material::AlphaMode::Blend,
        ..Default::default()
    }));
}
