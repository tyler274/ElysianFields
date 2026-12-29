//! Opt-in Bevy `0.20.1` plugin exposing [`VoiceEmoteDirector`] cooldown scheduling,
//! priority preemption, anti-spam ducking, and the fail-closed commercial fallback gate
//! (`00613a3b-6460-4b4c-81df-13b06418310e`) over `bevy::audio`.

use bevy::app::{App, Plugin, Update};
use bevy::audio::{AudioPlugin, GlobalVolume, PlaybackMode, PlaybackSettings, Volume};
use bevy::ecs::component::Component;
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Commands, ResMut};
use ef_stage3d_core::DistributionProfile;

use crate::director::VoiceEmoteDirector;
use crate::types::{
    AHA_NARRATOR_SPEAKER_ID, BPS_SCALE, CuePriority, DispatchDecision, FALLBACK_VOICE_ID,
    VoiceDirectorConfig, VoiceEventKind,
};

/// System ordering stages registered by [`VoiceEmoteDirectorBevyPlugin`] in [`Update`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VoiceEmoteSystemSet {
    /// Apply profile changes and dispatch incoming voice/emote events.
    ApplyCommands,
    /// Advance internal cooldown and ducking release timers.
    StepClock,
    /// Synchronize [`GlobalVolume`] and BGM ducking linear gains with `bevy::audio`.
    SyncAudio,
}

/// Switches the active [`DistributionProfile`] (`Commercial` enforces `FALLBACK_VOICE_ID`).
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoiceEmoteProfileCommand {
    /// Target distribution profile.
    pub profile: DistributionProfile,
}

/// Submits a live tabletop event to [`VoiceEmoteDirector`].
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct VoiceEmoteEventCommand {
    /// Tabletop event category.
    pub event_kind: VoiceEventKind,
    /// Optional preferred speaker key (e.g. `"stelle"`, `"dan_heng"`, `"aha_narrator"`).
    pub speaker_id: Option<String>,
    /// Elapsed milliseconds to advance before evaluating cooldowns and ducking.
    pub delta_ms: u64,
}

/// Advances the director's monotonic clock by `delta_ms` milliseconds.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoiceEmoteTickCommand {
    /// Milliseconds to advance.
    pub delta_ms: u64,
}

/// Component attached to spawned voice cue entities alongside [`PlaybackSettings`].
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct VoiceEmoteCueEmission {
    /// Resolved cue identifier.
    pub cue_id: String,
    /// Resolved speaker identifier (`aha_narrator` when commercial fallback fires).
    pub speaker_id: String,
    /// Commercial-safe voice identifier (`FALLBACK_VOICE_ID` when fallback applied).
    pub resolved_voice_id: String,
    /// `true` when a non-commercial cloned line fell back to `FALLBACK_VOICE_ID`.
    pub fallback_applied: bool,
    /// Priority tier of the played cue.
    pub priority: CuePriority,
}

/// Converts basis points (`0..=10_000`) to a linear amplitude ratio in `[0.0, 1.0]`.
#[must_use]
pub fn voice_bps_to_linear(bps: u16) -> f32 {
    f32::from(bps.min(BPS_SCALE)) / f32::from(BPS_SCALE)
}

/// ECS resource wrapping [`VoiceEmoteDirector`], ducking linear gain, and commercial fallback state.
#[derive(Resource, Debug, Clone)]
pub struct VoiceEmoteDirectorResource {
    /// Deterministic voice/emote scheduler.
    pub director: VoiceEmoteDirector,
    /// Current monotonic timestamp in milliseconds.
    pub current_time_ms: u64,
    /// Master linear gain synced to [`GlobalVolume`].
    pub master_linear_volume: f32,
    /// Effective BGM ducking multiplier (`1.0` when idle, `< 1.0` while speaking).
    pub bgm_duck_linear_volume: f32,
    /// `true` while an active voice cue is holding background music ducked.
    pub duck_active: bool,
    /// Ordered history of dispatch decisions emitted through this resource.
    pub dispatched_decisions: Vec<DispatchDecision>,
}

impl Default for VoiceEmoteDirectorResource {
    fn default() -> Self {
        let config = VoiceDirectorConfig {
            distribution_profile: DistributionProfile::Commercial,
            ..VoiceDirectorConfig::default()
        };
        let director =
            VoiceEmoteDirector::new(config).expect("canonical voice-emote catalog is valid");
        Self {
            director,
            current_time_ms: 0,
            master_linear_volume: 1.0,
            bgm_duck_linear_volume: 1.0,
            duck_active: false,
            dispatched_decisions: Vec::new(),
        }
    }
}

impl VoiceEmoteDirectorResource {
    /// Updates the active distribution profile (`Commercial` fails closed to `FALLBACK_VOICE_ID`).
    pub fn set_distribution_profile(&mut self, profile: DistributionProfile) {
        self.director.set_distribution_profile(profile);
    }

    /// Recomputes cached BGM ducking state from [`VoiceEmoteDirector::duck_state`].
    pub fn sync_audio_state(&mut self) {
        let duck = self.director.duck_state();
        self.duck_active = duck.duck_active;
        self.bgm_duck_linear_volume = if duck.duck_active {
            voice_bps_to_linear(duck.target_gain_bps)
        } else {
            1.0
        };
    }

    /// Returns the effective ducked BGM [`Volume::Linear`] value.
    #[must_use]
    pub fn bgm_volume(&self) -> Volume {
        Volume::Linear(self.bgm_duck_linear_volume)
    }

    /// Builds Bevy `0.20.1` [`PlaybackSettings`] for a played voice cue decision.
    #[must_use]
    pub fn playback_settings_for_decision(
        &self,
        decision: &DispatchDecision,
    ) -> Option<PlaybackSettings> {
        if !decision.played {
            return None;
        }
        decision.cue.as_ref()?;
        Some(PlaybackSettings {
            mode: PlaybackMode::Despawn,
            volume: Volume::Linear(self.master_linear_volume.clamp(0.0, 1.0)),
            spatial: false,
            ..Default::default()
        })
    }

    /// Verifies that under [`DistributionProfile::Commercial`], every played cue resolves to
    /// a commercial-safe descriptor (and any fallback routes to `aha_narrator` / `FALLBACK_VOICE_ID`).
    #[must_use]
    pub fn commercial_gate_clean(&self) -> bool {
        if self.director.config().distribution_profile != DistributionProfile::Commercial {
            return true;
        }
        self.dispatched_decisions
            .iter()
            .filter_map(|d| d.cue.as_ref())
            .all(|cue| {
                cue.commercial_safe
                    && (!cue.fallback_applied
                        || (cue.speaker_id == AHA_NARRATOR_SPEAKER_ID
                            && cue.fallback_voice_id == FALLBACK_VOICE_ID))
            })
    }
}

/// Bevy `0.20.1` plugin exposing [`VoiceEmoteDirector`] cooldowns, anti-spam ducking,
/// and the Commercial fallback gate (`00613a3b-6460-4b4c-81df-13b06418310e`) over `bevy::audio`.
#[derive(Debug, Default, Clone, Copy)]
pub struct VoiceEmoteDirectorBevyPlugin;

impl Plugin for VoiceEmoteDirectorBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app
            .world()
            .contains_resource::<VoiceEmoteDirectorResource>()
        {
            app.init_resource::<VoiceEmoteDirectorResource>();
        }
        ensure_bevy_audio_plugin(app);

        app.add_message::<VoiceEmoteProfileCommand>()
            .add_message::<VoiceEmoteEventCommand>()
            .add_message::<VoiceEmoteTickCommand>()
            .configure_sets(
                Update,
                (
                    VoiceEmoteSystemSet::ApplyCommands.before(VoiceEmoteSystemSet::StepClock),
                    VoiceEmoteSystemSet::StepClock.before(VoiceEmoteSystemSet::SyncAudio),
                ),
            )
            .add_systems(
                Update,
                (apply_profile_commands, apply_voice_emote_events)
                    .chain()
                    .in_set(VoiceEmoteSystemSet::ApplyCommands),
            )
            .add_systems(
                Update,
                apply_voice_emote_ticks.in_set(VoiceEmoteSystemSet::StepClock),
            )
            .add_systems(
                Update,
                sync_voice_emote_audio.in_set(VoiceEmoteSystemSet::SyncAudio),
            );
    }
}

fn ensure_bevy_audio_plugin(app: &mut App) {
    if !app.is_plugin_added::<AudioPlugin>() {
        if !app.is_plugin_added::<bevy::asset::AssetPlugin>()
            && app.is_plugin_added::<bevy::app::TaskPoolPlugin>()
        {
            app.add_plugins(bevy::asset::AssetPlugin::default());
        }
        if app.is_plugin_added::<bevy::asset::AssetPlugin>() {
            app.add_plugins(AudioPlugin::default());
        } else if !app.world().contains_resource::<GlobalVolume>() {
            app.insert_resource(GlobalVolume::default());
        }
    }
}

fn apply_profile_commands(
    mut events: MessageReader<VoiceEmoteProfileCommand>,
    mut res: ResMut<VoiceEmoteDirectorResource>,
) {
    for cmd in events.read() {
        res.set_distribution_profile(cmd.profile);
    }
}

fn apply_voice_emote_events(
    mut events: MessageReader<VoiceEmoteEventCommand>,
    mut res: ResMut<VoiceEmoteDirectorResource>,
    mut commands: Commands,
) {
    for cmd in events.read() {
        res.current_time_ms = res.current_time_ms.saturating_add(cmd.delta_ms);
        let ts = res.current_time_ms;
        let decision = match cmd.speaker_id.as_deref() {
            Some(speaker) => res
                .director
                .dispatch_from_speaker(cmd.event_kind, speaker, ts),
            None => res.director.dispatch_event(cmd.event_kind, ts),
        };
        if let (Some(cue), Some(settings)) = (
            decision.cue.as_ref(),
            res.playback_settings_for_decision(&decision),
        ) {
            commands.spawn((
                VoiceEmoteCueEmission {
                    cue_id: cue.cue_id.clone(),
                    speaker_id: cue.speaker_id.clone(),
                    resolved_voice_id: cue.fallback_voice_id.clone(),
                    fallback_applied: cue.fallback_applied,
                    priority: cue.priority,
                },
                settings,
            ));
        }
        res.dispatched_decisions.push(decision);
    }
}

fn apply_voice_emote_ticks(
    mut events: MessageReader<VoiceEmoteTickCommand>,
    mut res: ResMut<VoiceEmoteDirectorResource>,
) {
    for cmd in events.read() {
        if cmd.delta_ms > 0 {
            res.current_time_ms = res.current_time_ms.saturating_add(cmd.delta_ms);
            let ts = res.current_time_ms;
            let _ = res.director.tick(ts);
        }
    }
}

fn sync_voice_emote_audio(
    mut res: ResMut<VoiceEmoteDirectorResource>,
    global_volume: Option<ResMut<GlobalVolume>>,
) {
    res.sync_audio_state();
    if let Some(mut gvol) = global_volume {
        gvol.volume = Volume::Linear(res.master_linear_volume.clamp(0.0, 1.0));
    }
}
