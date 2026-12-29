//! Opt-in Bevy `0.20.1` plugin wiring [`ChoreographyPlayer`] timelines into
//! `bevy_animation` [`AnimationPlayer`] drivers and `bevy_pbr` [`StandardMaterial`]
//! shader handles.

use std::collections::BTreeMap;

use bevy::animation::AnimationPlayer;
use bevy::app::{App, Plugin, Update};
use bevy::asset::{Assets, Handle};
use bevy::color::{Color, LinearRgba};
use bevy::ecs::component::Component;
use bevy::ecs::message::{Message, MessageReader, MessageWriter};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Query, Res, ResMut};
use bevy::pbr::StandardMaterial;
use bevy::time::Time;

use crate::timeline::{
    AnimationPaceMode, ChoreographyKeyframe, ChoreographyKind, ChoreographyPlayer,
    CompiledChoreography, KeyframeTrack, SHADER_HOLOGRAM_AVATAR, SHADER_SUMMON_CIRCLE,
    SHADER_WEAKNESS_BREAK_FLASH, compile_choreography, validate_choreography,
};

const DEFAULT_HEADLESS_STEP_MS: u64 = 16;

/// Ordered [`Update`] sets registered by [`VfxTimelineBevyPlugin`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VfxTimelineSystemSet {
    /// Enqueue or flush choreography playback messages.
    Enqueue,
    /// Advance active [`ChoreographyPlayer`] instances and emit keyframes.
    StepPlayers,
    /// Sync `bevy_animation` drivers and `bevy_pbr` shader materials.
    SyncVisuals,
}

/// Configuration controlling default pace mode and stepping for [`VfxTimelineBevyPlugin`].
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct VfxTimelineConfig {
    /// Pace mode used when [`EnqueueChoreographyMessage::pace_mode`] is `None`.
    pub default_pace_mode: AnimationPaceMode,
    /// Optional fixed millisecond step per tick for deterministic testing.
    pub fixed_step_ms: Option<u64>,
}

impl Default for VfxTimelineConfig {
    fn default() -> Self {
        Self {
            default_pace_mode: AnimationPaceMode::Cinematic,
            fixed_step_ms: None,
        }
    }
}

/// ECS resource owning active [`ChoreographyPlayer`] instances and playback counters.
#[derive(Resource, Debug, Clone, Default)]
pub struct VfxTimelineDirector {
    /// Currently playing multi-track choreography timelines.
    pub active_players: Vec<ChoreographyPlayer>,
    /// Total timelines played to completion.
    pub completed_count: u64,
    /// Total keyframes emitted across all timelines.
    pub emitted_keyframe_count: u64,
    /// Most recent validation or compile error message, if any.
    pub last_error: Option<String>,
    /// Most recent rig animation clip dispatched by a keyframe.
    pub last_rig_clip: Option<String>,
    /// Most recent VFX shader key dispatched by a keyframe.
    pub last_shader_id: Option<String>,
}

/// Cached `bevy_pbr` [`StandardMaterial`] handles keyed by VFX shader identifier.
#[derive(Resource, Debug, Clone, Default)]
pub struct VfxShaderPbrMaterials {
    /// Active PBR material handle per VFX shader ID.
    pub materials_by_shader: BTreeMap<String, Handle<StandardMaterial>>,
    /// Total material allocations executed by the plugin.
    pub build_count: u64,
}

/// ECS message compiling and starting a [`ChoreographyKind`] timeline.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct EnqueueChoreographyMessage {
    /// Choreography scenario to compile.
    pub kind: ChoreographyKind,
    /// Primary tabletop object ID hosting the rig and shader emitters.
    pub object_id: u64,
    /// Optional pace override; falls back to [`VfxTimelineConfig::default_pace_mode`].
    pub pace_mode: Option<AnimationPaceMode>,
}

/// ECS message enqueueing a pre-compiled [`CompiledChoreography`] after validation.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct EnqueueCompiledChoreographyMessage(pub CompiledChoreography);

/// ECS message flushing all active players immediately to completion.
#[derive(Message, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FlushActiveChoreographiesMessage;

/// ECS message emitted once per due [`ChoreographyKeyframe`].
#[derive(Message, Debug, Clone, PartialEq)]
pub struct VfxKeyframeEmittedMessage(pub ChoreographyKeyframe);

/// ECS message emitted when a choreography timeline finishes all keyframes and blocking time.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct VfxTimelineCompletedMessage {
    /// Completed scenario kind.
    pub kind: ChoreographyKind,
    /// Primary object ID owning the timeline.
    pub object_id: u64,
    /// Integrity digest of the completed timeline.
    pub digest: u64,
}

/// ECS component bridging `KeyframeTrack::RigClip` and `VfxShader` keyframes to a Bevy
/// `bevy_animation` [`AnimationPlayer`] rig entity.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct VfxRigAnimationDriver {
    /// Tabletop object identifier matched against keyframe `target_object_id`.
    pub object_id: u64,
    /// Most recent rig clip name triggered on this entity.
    pub active_clip_name: String,
    /// Most recent VFX shader key active on this entity.
    pub active_shader_id: String,
    /// Normalized shader intensity in `0.0..=1.0`.
    pub shader_intensity: f32,
    /// Latest camera shake impulse intensity applied to this object's beat.
    pub camera_shake_intensity: f32,
    /// True when a Bevy [`AnimationPlayer`] component is attached to this entity.
    pub animation_player_attached: bool,
}

impl VfxRigAnimationDriver {
    /// Creates a new driver bound to `object_id` with idle defaults.
    #[must_use]
    pub fn new(object_id: u64) -> Self {
        Self {
            object_id,
            active_clip_name: "idle".to_owned(),
            active_shader_id: SHADER_SUMMON_CIRCLE.to_owned(),
            shader_intensity: 0.0,
            camera_shake_intensity: 0.0,
            animation_player_attached: false,
        }
    }
}

/// Builds a `bevy_pbr` [`StandardMaterial`] corresponding to a canonical VFX shader key.
#[must_use]
pub fn build_vfx_shader_material(shader_id: &str, intensity: f32) -> StandardMaterial {
    let clamped = if intensity.is_finite() {
        intensity.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let gain = 0.5 + clamped * 3.5;
    let (base, emissive_rgb) = match shader_id {
        SHADER_SUMMON_CIRCLE => (
            Color::srgba(0.28, 0.72, 1.0, (0.35 + clamped * 0.65).clamp(0.1, 1.0)),
            (0.25, 0.75, 1.0),
        ),
        SHADER_HOLOGRAM_AVATAR => (
            Color::srgba(0.55, 0.85, 1.0, (0.4 + clamped * 0.6).clamp(0.1, 1.0)),
            (0.45, 0.9, 1.0),
        ),
        SHADER_WEAKNESS_BREAK_FLASH => (
            Color::srgba(1.0, 0.78, 0.25, (0.5 + clamped * 0.5).clamp(0.1, 1.0)),
            (1.0, 0.72, 0.2),
        ),
        _ => (
            Color::srgba(0.85, 0.65, 1.0, (0.35 + clamped * 0.6).clamp(0.1, 1.0)),
            (0.75, 0.5, 1.0),
        ),
    };

    StandardMaterial {
        base_color: base,
        emissive: LinearRgba::new(
            emissive_rgb.0 * gain,
            emissive_rgb.1 * gain,
            emissive_rgb.2 * gain,
            1.0,
        ),
        perceptual_roughness: 0.2,
        metallic: 0.1,
        ..Default::default()
    }
}

/// Opt-in Bevy `0.20.1` plugin orchestrating [`ChoreographyPlayer`] timelines with
/// `bevy_animation` drivers and `bevy_pbr` shader materials.
#[derive(Debug, Default)]
pub struct VfxTimelineBevyPlugin;

impl Plugin for VfxTimelineBevyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<VfxTimelineConfig>()
            .init_resource::<VfxTimelineDirector>()
            .init_resource::<VfxShaderPbrMaterials>()
            .add_message::<EnqueueChoreographyMessage>()
            .add_message::<EnqueueCompiledChoreographyMessage>()
            .add_message::<FlushActiveChoreographiesMessage>()
            .add_message::<VfxKeyframeEmittedMessage>()
            .add_message::<VfxTimelineCompletedMessage>()
            .configure_sets(
                Update,
                (
                    VfxTimelineSystemSet::Enqueue,
                    VfxTimelineSystemSet::StepPlayers,
                    VfxTimelineSystemSet::SyncVisuals,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                (
                    enqueue_choreography_messages.in_set(VfxTimelineSystemSet::Enqueue),
                    step_choreography_players.in_set(VfxTimelineSystemSet::StepPlayers),
                    sync_rig_animation_drivers.in_set(VfxTimelineSystemSet::SyncVisuals),
                ),
            );
    }
}

fn enqueue_choreography_messages(
    config: Res<VfxTimelineConfig>,
    mut director: ResMut<VfxTimelineDirector>,
    mut enqueue_reader: MessageReader<EnqueueChoreographyMessage>,
    mut compiled_reader: MessageReader<EnqueueCompiledChoreographyMessage>,
) {
    for msg in enqueue_reader.read() {
        let pace = msg.pace_mode.unwrap_or(config.default_pace_mode);
        let compiled = compile_choreography(msg.kind, msg.object_id, pace);
        if let Err(err) = validate_choreography(&compiled) {
            director.last_error = Some(err.to_string());
            continue;
        }
        director
            .active_players
            .push(ChoreographyPlayer::new(compiled));
        director.last_error = None;
    }

    for msg in compiled_reader.read() {
        if let Err(err) = validate_choreography(&msg.0) {
            director.last_error = Some(err.to_string());
            continue;
        }
        director
            .active_players
            .push(ChoreographyPlayer::new(msg.0.clone()));
        director.last_error = None;
    }
}

#[allow(clippy::too_many_arguments)]
fn step_choreography_players(
    config: Res<VfxTimelineConfig>,
    time: Option<Res<Time>>,
    mut flush_reader: MessageReader<FlushActiveChoreographiesMessage>,
    mut director: ResMut<VfxTimelineDirector>,
    mut materials_cache: ResMut<VfxShaderPbrMaterials>,
    mut material_assets: Option<ResMut<Assets<StandardMaterial>>>,
    mut keyframe_writer: MessageWriter<VfxKeyframeEmittedMessage>,
    mut completed_writer: MessageWriter<VfxTimelineCompletedMessage>,
    mut drivers: Query<&mut VfxRigAnimationDriver>,
) {
    let flush_all = flush_reader.read().next().is_some();
    let dt_ms = config.fixed_step_ms.unwrap_or_else(|| {
        time.map_or(DEFAULT_HEADLESS_STEP_MS, |t| {
            let millis = t.delta().as_millis();
            u64::try_from(millis)
                .unwrap_or(u64::MAX)
                .max(DEFAULT_HEADLESS_STEP_MS)
        })
    });

    let mut still_active = Vec::with_capacity(director.active_players.len());
    let mut newly_emitted = Vec::new();
    let mut newly_completed = Vec::new();

    for mut player in director.active_players.drain(..) {
        let emitted = if flush_all {
            player.flush_remaining()
        } else {
            player.step_ms(dt_ms)
        };
        newly_emitted.extend(emitted);
        if player.is_finished() {
            let c = player.choreography();
            newly_completed.push(VfxTimelineCompletedMessage {
                kind: c.kind,
                object_id: c.object_id,
                digest: c.digest,
            });
        } else {
            still_active.push(player);
        }
    }

    director.active_players = still_active;

    for kf in newly_emitted {
        match &kf.track {
            KeyframeTrack::RigClip {
                rig_clip_name,
                target_object_id,
                ..
            } => {
                director.last_rig_clip = Some(rig_clip_name.clone());
                for mut driver in &mut drivers {
                    if driver.object_id == *target_object_id {
                        driver.active_clip_name = rig_clip_name.clone();
                    }
                }
            }
            KeyframeTrack::VfxShader {
                shader_id,
                intensity,
                target_object_id,
                ..
            } => {
                director.last_shader_id = Some(shader_id.clone());
                for mut driver in &mut drivers {
                    if driver.object_id == *target_object_id {
                        driver.active_shader_id = shader_id.clone();
                        driver.shader_intensity = *intensity;
                    }
                }
                if let Some(assets) = material_assets.as_deref_mut() {
                    let mat = build_vfx_shader_material(shader_id, *intensity);
                    if let Some(handle) = materials_cache.materials_by_shader.get(shader_id) {
                        if let Some(mut existing_mat) = assets.get_mut(handle) {
                            *existing_mat = mat;
                        }
                    } else {
                        let handle = assets.add(mat);
                        materials_cache
                            .materials_by_shader
                            .insert(shader_id.clone(), handle);
                        materials_cache.build_count = materials_cache.build_count.saturating_add(1);
                    }
                }
            }
            KeyframeTrack::CameraBeat {
                shake_intensity, ..
            } => {
                for mut driver in &mut drivers {
                    driver.camera_shake_intensity = *shake_intensity;
                }
            }
            KeyframeTrack::AudioSfx { .. } | KeyframeTrack::VoiceLineCue { .. } => {}
        }
        director.emitted_keyframe_count = director.emitted_keyframe_count.saturating_add(1);
        keyframe_writer.write(VfxKeyframeEmittedMessage(kf));
    }

    for done in newly_completed {
        director.completed_count = director.completed_count.saturating_add(1);
        completed_writer.write(done);
    }
}

fn sync_rig_animation_drivers(
    mut drivers: Query<(&mut VfxRigAnimationDriver, Option<&AnimationPlayer>)>,
) {
    for (mut driver, player) in &mut drivers {
        driver.animation_player_attached = player.is_some();
    }
}
