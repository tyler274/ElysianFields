//! Headless Bevy 0.20.1 stage theater plugin, playback controller, and systems.

use bevy::MinimalPlugins;
use bevy::prelude::{
    App, Commands, Entity, IntoScheduleConfigs, Plugin, Query, Res, ResMut, Resource, Update,
};
use ef_stage3d_core::{BeatEntry, Stage3dAct, VocalFx, map_beat_to_vrm_pose, validate_act};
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

        if self.beat_index >= act.beats.len() {
            self.playback = StagePlaybackMode::Completed;
            self.active_beat = None;
            return Ok(None);
        }

        let beat = act.beats[self.beat_index].clone();
        let request = build_voicebox_cue_request(act, &beat)?;
        self.beat_index += 1;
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
            .add_systems(
                Update,
                (
                    sync_stage_cast_system,
                    advance_stage_playback_system,
                    apply_stage_rig_system,
                )
                    .chain(),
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
            commands.spawn(StageActorRig::new(
                member.id.clone(),
                member.default_stage_zone,
            ));
        }
    }

    controller.cast_needs_sync = false;
}

fn advance_stage_playback_system(mut controller: ResMut<StageTheaterController>) {
    if controller.playback != StagePlaybackMode::Playing {
        return;
    }

    if let Err(err) = controller.step_beat() {
        controller.playback = StagePlaybackMode::Stopped;
        controller.active_beat = None;
        controller.last_error = Some(err);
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
