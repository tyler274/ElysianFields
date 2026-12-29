//! Headless Bevy 0.20.1 stage theater plugin, playback controller, animation driver, and systems.

use bevy::MinimalPlugins;
use bevy::ecs::message::Message;
use bevy::prelude::{
    App, Commands, Entity, IntoScheduleConfigs, MessageWriter, Plugin, Query, Res, ResMut,
    Resource, Update,
};
use ef_stage3d_core::{
    BeatEntry, Stage3dAct, StageZone, VocalFx, map_beat_to_vrm_pose, validate_act,
};
use serde::{Deserialize, Serialize};

use crate::error::StageTheaterError;
use crate::rig::{SpeakingState, StageActorRig, StageCameraRig, stage_zone_position};
use crate::voicebox::{VoiceboxCueRequest, build_voicebox_cue_request};

/// Playback lifecycle mode for [`StageTheaterController`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum StagePlaybackMode {
    #[default]
    Stopped,
    Playing,
    Paused,
    Completed,
}

/// ECS message emitted whenever stage playback advances onto a new beat.
#[derive(Message, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StageAnimationBeatEvent {
    pub actor_id: String,
    pub cue_id: String,
    pub stage_zone: StageZone,
    pub speaking: bool,
    pub vocal_fx: VocalFx,
    pub pause_ms: u32,
}

/// Aggregate playback telemetry updated each tick by [`StageTheaterPlugin`].
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StagePlaybackStats {
    pub total_ticks: u64,
    pub total_beats_advanced: u64,
    pub last_cue_id: Option<String>,
}

/// ECS component binding a [`StageActorRig`] to Bevy `0.20.1` `bevy_animation` / `bevy_gltf`
/// playback state (`vrm-animation` feature).
#[cfg(feature = "vrm-animation")]
#[derive(bevy::prelude::Component, Debug, Clone, PartialEq)]
pub struct StageActorAnimationDriver {
    /// glTF asset scene label (`GltfAssetLabel::Scene(0)` formatted string).
    pub gltf_scene_label: String,
    /// Active animation clip name (`"idle"` or `"speak_<vocal_fx>"`).
    pub active_clip_name: String,
    /// Blend weight in `0.0..=1.0`.
    pub clip_weight: f32,
    /// Cross-fade blend rate in weights per second.
    pub blend_speed: f32,
    /// True once an `AnimationPlayer` component is attached to this rig entity.
    pub animation_player_attached: bool,
}

#[cfg(feature = "vrm-animation")]
impl Default for StageActorAnimationDriver {
    fn default() -> Self {
        Self {
            gltf_scene_label: format!("{}", bevy::gltf::GltfAssetLabel::Scene(0)),
            active_clip_name: "idle".to_owned(),
            clip_weight: 1.0,
            blend_speed: 6.0,
            animation_player_attached: false,
        }
    }
}

/// ECS resource driving act loading, beat stepping, and Voicebox cue emission.
#[derive(Resource, Debug, Clone, Default)]
pub struct StageTheaterController {
    pub playback: StagePlaybackMode,
    pub act: Option<Stage3dAct>,
    pub beat_index: usize,
    pub emitted_voice_requests: Vec<VoiceboxCueRequest>,
    active_beat: Option<BeatEntry>,
    last_error: Option<StageTheaterError>,
    cast_needs_sync: bool,
}

impl StageTheaterController {
    /// Validates and loads a [`Stage3dAct`], resetting playback state and scheduling cast sync.
    pub fn load_act(&mut self, act: Stage3dAct) -> Result<(), StageTheaterError> {
        if let Err(errors) = validate_act(&act) {
            let messages = errors.into_iter().map(|err| err.to_string()).collect();
            return Err(StageTheaterError::ValidationFailed(messages));
        }

        self.playback = StagePlaybackMode::Stopped;
        self.act = Some(act);
        self.beat_index = 0;
        self.emitted_voice_requests.clear();
        self.active_beat = None;
        self.last_error = None;
        self.cast_needs_sync = true;
        Ok(())
    }

    /// Starts or resumes playback when an act is loaded and not yet completed.
    pub fn play(&mut self) {
        if self.act.is_some() && self.playback != StagePlaybackMode::Completed {
            self.playback = StagePlaybackMode::Playing;
            self.last_error = None;
        }
    }

    /// Pauses active playback.
    pub fn pause(&mut self) {
        if self.playback == StagePlaybackMode::Playing {
            self.playback = StagePlaybackMode::Paused;
        }
    }

    /// Returns the beat currently staged on actor rigs, if any.
    #[must_use]
    pub fn active_beat(&self) -> Option<&BeatEntry> {
        self.active_beat.as_ref()
    }

    /// Returns the most recent playback error encountered during update ticks, if any.
    #[must_use]
    pub fn last_error(&self) -> Option<&StageTheaterError> {
        self.last_error.as_ref()
    }

    /// Advances the act by one beat, building and recording its [`VoiceboxCueRequest`].
    ///
    /// Returns `Ok(None)` and transitions to [`StagePlaybackMode::Completed`] once all
    /// beats have been played.
    pub fn step_beat(&mut self) -> Result<Option<VoiceboxCueRequest>, StageTheaterError> {
        let act = self.act.as_ref().ok_or(StageTheaterError::NoActiveAct)?;

        let Some(beat) = act.beats.get(self.beat_index).cloned() else {
            self.playback = StagePlaybackMode::Completed;
            self.active_beat = None;
            return Ok(None);
        };
        let request = build_voicebox_cue_request(act, &beat)?;
        self.beat_index = self.beat_index.saturating_add(1);
        self.active_beat = Some(beat);
        self.emitted_voice_requests.push(request.clone());
        Ok(Some(request))
    }
}

/// Headless Bevy plugin registering stage theater resources and per-tick rig systems.
#[derive(Debug, Default)]
pub struct StageTheaterPlugin;

impl Plugin for StageTheaterPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<StageTheaterController>()
            .init_resource::<StageCameraRig>()
            .init_resource::<StagePlaybackStats>()
            .add_message::<StageAnimationBeatEvent>()
            .add_systems(
                Update,
                (
                    sync_stage_cast_system,
                    advance_stage_playback_system,
                    apply_stage_rig_system,
                )
                    .chain(),
            );

        #[cfg(feature = "vrm-animation")]
        {
            if !app.is_plugin_added::<StageAnimationPlugin>() {
                app.add_plugins(StageAnimationPlugin);
            }
        }
    }
}

/// Bevy `0.20.1` plugin wiring `bevy_animation`, `bevy_gltf`, `Transform`, and optional
/// `bevy_gizmos` stage-zone markers onto [`StageActorRig`] entities (`vrm-animation` feature).
#[cfg(feature = "vrm-animation")]
#[derive(Debug, Default)]
pub struct StageAnimationPlugin;

#[cfg(feature = "vrm-animation")]
impl Plugin for StageAnimationPlugin {
    fn build(&self, app: &mut App) {
        use bevy::ecs::schedule::common_conditions::resource_exists;
        use bevy::gizmos::config::GizmoConfigStore;

        app.add_systems(
            Update,
            (
                sync_stage_animation_drivers.after(apply_stage_rig_system),
                draw_stage_zone_gizmos
                    .after(sync_stage_animation_drivers)
                    .run_if(resource_exists::<GizmoConfigStore>),
            ),
        );
    }
}

/// Builds a headless Bevy [`App`] configured with [`MinimalPlugins`] and [`StageTheaterPlugin`].
pub fn build_headless_stage_app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StageTheaterPlugin));
    app
}

fn sync_stage_cast_system(
    mut commands: Commands,
    mut controller: ResMut<StageTheaterController>,
    existing_actors: Query<Entity, bevy::prelude::With<StageActorRig>>,
) {
    if !controller.cast_needs_sync {
        return;
    }

    for entity in &existing_actors {
        commands.entity(entity).despawn();
    }

    if let Some(act) = &controller.act {
        for member in &act.cast {
            let rig = StageActorRig::new(member.id.clone(), member.default_stage_zone);
            #[cfg(feature = "vrm-animation")]
            {
                let pos = rig.world_position;
                commands.spawn((
                    rig,
                    StageActorAnimationDriver::default(),
                    bevy::animation::AnimationPlayer::default(),
                    bevy::transform::components::Transform::from_translation(pos),
                ));
            }
            #[cfg(not(feature = "vrm-animation"))]
            {
                commands.spawn(rig);
            }
        }
    }

    controller.cast_needs_sync = false;
}

fn advance_stage_playback_system(
    mut controller: ResMut<StageTheaterController>,
    mut stats: ResMut<StagePlaybackStats>,
    mut beat_events: MessageWriter<StageAnimationBeatEvent>,
) {
    stats.total_ticks = stats.total_ticks.saturating_add(1);
    if controller.playback != StagePlaybackMode::Playing {
        return;
    }

    match controller.step_beat() {
        Ok(Some(_req)) => {
            stats.total_beats_advanced = stats.total_beats_advanced.saturating_add(1);
            if let Some(beat) = controller.active_beat() {
                stats.last_cue_id = Some(beat.audio_cue_id.clone());
                let _ = beat_events.write(StageAnimationBeatEvent {
                    actor_id: beat.speaker.clone(),
                    cue_id: beat.audio_cue_id.clone(),
                    stage_zone: beat.stage_zone,
                    speaking: true,
                    vocal_fx: beat.vocal_fx,
                    pause_ms: beat.pause_ms,
                });
            }
        }
        Ok(None) => {}
        Err(err) => {
            controller.playback = StagePlaybackMode::Stopped;
            controller.active_beat = None;
            controller.last_error = Some(err);
        }
    }
}

fn apply_stage_rig_system(
    controller: Res<StageTheaterController>,
    mut camera: ResMut<StageCameraRig>,
    mut actors: Query<&mut StageActorRig>,
) {
    if let Some(beat) = controller.active_beat() {
        let pose = map_beat_to_vrm_pose(beat);
        let target_pos = stage_zone_position(beat.stage_zone);

        for mut rig in &mut actors {
            if rig.actor_id == beat.speaker {
                rig.stage_zone = beat.stage_zone;
                rig.world_position = target_pos;
                rig.vrm_pose = pose;
                rig.active_vocal_fx = beat.vocal_fx;
                rig.speaking_state = SpeakingState::Speaking;
            } else {
                rig.speaking_state = SpeakingState::Idle;
                rig.active_vocal_fx = VocalFx::None;
            }
        }

        camera.apply_shot(beat.camera_shot, target_pos);
    } else if matches!(
        controller.playback,
        StagePlaybackMode::Completed | StagePlaybackMode::Stopped
    ) {
        for mut rig in &mut actors {
            rig.speaking_state = SpeakingState::Idle;
            rig.active_vocal_fx = VocalFx::None;
        }
    }
}

#[cfg(feature = "vrm-animation")]
fn sync_stage_animation_drivers(
    mut actors: Query<(
        &StageActorRig,
        &mut StageActorAnimationDriver,
        Option<&bevy::animation::AnimationPlayer>,
        &mut bevy::transform::components::Transform,
    )>,
) {
    for (rig, mut driver, player, mut transform) in &mut actors {
        transform.translation = rig.world_position;
        driver.animation_player_attached = player.is_some();
        driver.active_clip_name = match rig.speaking_state {
            SpeakingState::Speaking => format!("speak_{:?}", rig.active_vocal_fx).to_lowercase(),
            SpeakingState::Idle => "idle".to_owned(),
        };
        driver.clip_weight = match rig.speaking_state {
            SpeakingState::Speaking => 1.0,
            SpeakingState::Idle => 0.35,
        };
    }
}

#[cfg(feature = "vrm-animation")]
fn draw_stage_zone_gizmos(
    mut gizmos: bevy::gizmos::prelude::Gizmos,
    actors: Query<&StageActorRig>,
) {
    use bevy::color::Color;
    use bevy::math::{Isometry3d, Quat};

    for rig in &actors {
        let color = match rig.speaking_state {
            SpeakingState::Speaking => Color::srgb(0.95, 0.82, 0.25),
            SpeakingState::Idle => Color::srgba(0.45, 0.65, 0.85, 0.55),
        };
        let iso = Isometry3d::new(
            rig.world_position,
            Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
        );
        gizmos.circle(iso, 0.65, color);
    }
}
