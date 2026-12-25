//! Boss-phase music crossfade and stinger cue director.

use bevy::prelude::{Message, Resource};
use ef_hsr_sets::BossPhaseSaga;
use serde::{Deserialize, Serialize};

/// Canonical stinger cue ID fired during the surprise betrayal gag.
pub const BETRAYAL_STINGER_CUE_ID: &str = "aha-trashcan-betrayal-stinger";

/// Default crossfade duration when transitioning between boss battle phases.
pub const DEFAULT_BOSS_CROSSFADE_MS: u32 = 1_200;

/// Short crossfade duration used when firing an urgent betrayal stinger.
pub const DEFAULT_STINGER_CROSSFADE_MS: u32 = 180;

/// Fallback music bed ID used if the betrayal stinger triggers with no active track.
pub const DEFAULT_MISCHIEF_TRACK_ID: &str = "hoyo-elation-mischief";

/// Message emitted whenever the audio layer should crossfade tracks or fire a stinger cue.
#[derive(Message, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioCrossfadeCommand {
    /// Previously playing track identifier, if any.
    pub from_track: Option<String>,
    /// Target track identifier to fade into.
    pub to_track: String,
    /// Crossfade duration in milliseconds.
    pub crossfade_ms: u32,
    /// Optional one-shot stinger cue identifier overlaid on the transition.
    pub stinger_cue_id: Option<String>,
}

/// Stateful Bevy resource directing boss-phase music crossfades and betrayal stingers.
#[derive(Resource, Debug, Clone, Default)]
pub struct BossPhaseAudioDirector {
    /// Currently active music track identifier, if one has been triggered.
    pub active_track: Option<String>,
    /// Ordered history of emitted crossfade commands for inspection or playback dispatch.
    pub emitted_commands: Vec<AudioCrossfadeCommand>,
}

impl BossPhaseAudioDirector {
    /// Creates an idle audio director with no active track.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            active_track: None,
            emitted_commands: Vec::new(),
        }
    }

    /// Creates an audio director seeded with an already-playing background track.
    #[must_use]
    pub fn with_initial_track(track_id: impl Into<String>) -> Self {
        Self {
            active_track: Some(track_id.into()),
            emitted_commands: Vec::new(),
        }
    }

    /// Evaluates a [`BossPhaseSaga`] against `current_hp` and emits a crossfade command
    /// when a forward phase transition occurs.
    pub fn evaluate_boss_saga(
        &mut self,
        saga: &mut BossPhaseSaga,
        current_hp: i32,
    ) -> Option<AudioCrossfadeCommand> {
        let next_phase = saga.evaluate_phase_transition(current_hp)?;
        let command = AudioCrossfadeCommand {
            from_track: self.active_track.clone(),
            to_track: next_phase.music_track_id,
            crossfade_ms: DEFAULT_BOSS_CROSSFADE_MS,
            stinger_cue_id: Some(next_phase.stage3d_cue_id),
        };
        self.record_command(command)
    }

    /// Emits the betrayal stinger cue while preserving the active music bed
    /// (falling back to [`DEFAULT_MISCHIEF_TRACK_ID`] when silent).
    pub fn trigger_betrayal_stinger(&mut self) -> AudioCrossfadeCommand {
        let to_track = self
            .active_track
            .clone()
            .unwrap_or_else(|| DEFAULT_MISCHIEF_TRACK_ID.to_owned());
        let command = AudioCrossfadeCommand {
            from_track: self.active_track.clone(),
            to_track,
            crossfade_ms: DEFAULT_STINGER_CROSSFADE_MS,
            stinger_cue_id: Some(BETRAYAL_STINGER_CUE_ID.to_owned()),
        };
        self.active_track = Some(command.to_track.clone());
        self.emitted_commands.push(command.clone());
        command
    }

    /// Crossfades immediately from the currently active track into `track_id`.
    pub fn trigger_track(
        &mut self,
        track_id: impl Into<String>,
        crossfade_ms: u32,
    ) -> AudioCrossfadeCommand {
        let command = AudioCrossfadeCommand {
            from_track: self.active_track.clone(),
            to_track: track_id.into(),
            crossfade_ms,
            stinger_cue_id: None,
        };
        self.active_track = Some(command.to_track.clone());
        self.emitted_commands.push(command.clone());
        command
    }

    fn record_command(&mut self, command: AudioCrossfadeCommand) -> Option<AudioCrossfadeCommand> {
        self.active_track = Some(command.to_track.clone());
        self.emitted_commands.push(command.clone());
        Some(command)
    }
}
