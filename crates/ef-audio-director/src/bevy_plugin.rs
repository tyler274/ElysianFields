//! Opt-in Bevy `0.20.1` plugin wrapping [`CombatMusicDirector`], [`MixerState`],
//! and the fail-closed commercial voice licensing gate over `bevy::audio`.

use bevy::app::{App, Plugin, Update};
use bevy::audio::{AudioPlugin, GlobalVolume, PlaybackMode, PlaybackSettings, Volume};
use bevy::ecs::component::Component;
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Commands, Res, ResMut};

use crate::commercial_gate::{
    AssetGateDisposition, AudioAssetLicense, CANONICAL_NARRATOR_FALLBACK_ID,
    CommercialAudioGateReport, DistributionProfile, audit_commercial_audio_gate,
};
use crate::mixer::{AudioBus, MixerState, db_to_linear};
use crate::state_machine::{CombatMusicDirector, MusicCueEvent, MusicState, WorldAlbum};

/// System ordering stages registered by [`AudioDirectorBevyPlugin`] in [`Update`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AudioDirectorSystemSet {
    /// Consume transition, cue trigger, and licensing audit messages.
    ApplyCommands,
    /// Advance mixer ducking envelopes and music beat clock deterministically.
    StepSimulation,
    /// Synchronize [`GlobalVolume`] and per-bus linear gains with `bevy::audio`.
    SyncAudio,
}

/// Requests an adaptive music state transition via [`CombatMusicDirector`].
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct MusicTransitionCommand {
    /// Target adaptive music intensity state.
    pub next_state: MusicState,
    /// Whether to align the crossfade duration to the next bar downbeat.
    pub beat_sync: bool,
}

/// Triggers an active cue on a logical [`AudioBus`] (driving `-6.0 dB` music ducking for
/// `Voice` and `SfxMythic`).
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct TriggerBusCueCommand {
    /// Target mixer bus.
    pub bus: AudioBus,
    /// Logical cue identifier.
    pub cue_id: String,
    /// Playback duration in milliseconds.
    pub duration_ms: u32,
}

/// Advances both the music beat clock and mixer ducking envelopes by `dt_ms` milliseconds.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioDirectorTickCommand {
    /// Elapsed simulation time in milliseconds.
    pub dt_ms: u32,
}

/// Audits a batch of voice/audio asset licenses against the active [`DistributionProfile`].
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct LicenseAuditCommand {
    /// Assets to evaluate through the fail-closed commercial gate.
    pub assets: Vec<AudioAssetLicense>,
    /// Optional profile update applied before running the audit.
    pub profile: Option<DistributionProfile>,
}

/// Component attached to spawned audio cue entities alongside [`PlaybackSettings`].
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct AudioDirectorCueSettings {
    /// Logical cue identifier.
    pub cue_id: String,
    /// Logical mixer bus driving this cue's volume.
    pub bus: AudioBus,
    /// Resolved voice ID if this cue passed through the commercial licensing gate.
    pub resolved_voice_id: Option<String>,
}

/// ECS resource owning the adaptive music director, ducking mixer, and licensing gate state.
#[derive(Resource, Debug, Clone)]
pub struct AudioDirectorResource {
    /// Adaptive combat music state machine.
    pub music_director: CombatMusicDirector,
    /// Deterministic priority ducking mixer.
    pub mixer: MixerState,
    /// Active licensing profile (`Commercial` by default for fail-closed safety).
    pub distribution_profile: DistributionProfile,
    /// Master bus linear amplitude synced to [`GlobalVolume`].
    pub master_linear_volume: f32,
    /// Effective `Music` bus linear amplitude after ducking.
    pub music_linear_volume: f32,
    /// Ordered history of emitted [`MusicCueEvent`] values.
    pub emitted_music_cues: Vec<MusicCueEvent>,
    /// Most recent commercial/non-commercial audit report.
    pub latest_gate_report: Option<CommercialAudioGateReport>,
    /// Asset IDs blocked by fail-closed commercial gate enforcement.
    pub blocked_assets: Vec<String>,
    /// Count of assets substituted with the canonical narrator fallback ID.
    pub substituted_fallback_count: usize,
}

impl Default for AudioDirectorResource {
    fn default() -> Self {
        Self::new(
            WorldAlbum::Pnc,
            MusicState::ExplorationAmbient,
            DistributionProfile::Commercial,
        )
    }
}

impl AudioDirectorResource {
    /// Constructs a new resource initialized for `album`, `initial_state`, and `profile`.
    #[must_use]
    pub fn new(album: WorldAlbum, initial_state: MusicState, profile: DistributionProfile) -> Self {
        let music_director = CombatMusicDirector::from_album(album, initial_state);
        let initial_cue = music_director.start_initial();
        let mixer = MixerState::new();
        let master_linear_volume = db_to_linear(mixer.effective_bus_gain_db(AudioBus::Master));
        let music_linear_volume = mixer.effective_music_gain_linear();
        Self {
            music_director,
            mixer,
            distribution_profile: profile,
            master_linear_volume,
            music_linear_volume,
            emitted_music_cues: vec![initial_cue],
            latest_gate_report: None,
            blocked_assets: Vec::new(),
            substituted_fallback_count: 0,
        }
    }

    /// Recomputes cached linear volumes from [`MixerState`].
    pub fn sync_volumes(&mut self) {
        let master = db_to_linear(self.mixer.effective_bus_gain_db(AudioBus::Master));
        let music = self.mixer.effective_music_gain_linear();
        self.master_linear_volume = if master.is_finite() {
            master.max(0.0)
        } else {
            0.0
        };
        self.music_linear_volume = if music.is_finite() {
            music.max(0.0)
        } else {
            0.0
        };
    }

    /// Converts the effective gain of `bus` into a Bevy `0.20.1` [`Volume::Linear`].
    #[must_use]
    pub fn bus_volume(&self, bus: AudioBus) -> Volume {
        let linear = db_to_linear(self.mixer.effective_bus_gain_db(bus));
        let safe = if linear.is_finite() {
            linear.max(0.0)
        } else {
            0.0
        };
        Volume::Linear(safe)
    }

    /// Builds Bevy `0.20.1` [`PlaybackSettings`] routed at `bus`'s current effective gain.
    #[must_use]
    pub fn playback_settings_for(
        &self,
        bus: AudioBus,
        looping: bool,
        spatial: bool,
    ) -> PlaybackSettings {
        PlaybackSettings {
            mode: if looping {
                PlaybackMode::Loop
            } else {
                PlaybackMode::Despawn
            },
            volume: self.bus_volume(bus),
            spatial,
            ..Default::default()
        }
    }

    /// Evaluates `assets` through [`audit_commercial_audio_gate`] under the active profile,
    /// recording blocked assets and narrator fallback substitutions.
    pub fn audit_licenses(&mut self, assets: &[AudioAssetLicense]) -> &CommercialAudioGateReport {
        let report = audit_commercial_audio_gate(assets, self.distribution_profile);
        self.blocked_assets.clone_from(&report.blocked_assets);
        self.substituted_fallback_count = report
            .decisions
            .iter()
            .filter(|d| {
                d.disposition == AssetGateDisposition::SubstitutedWithFallback
                    && d.resolved_voice_id.as_deref() == Some(CANONICAL_NARRATOR_FALLBACK_ID)
            })
            .count();
        self.latest_gate_report = Some(report);
        self.latest_gate_report
            .as_ref()
            .expect("latest_gate_report just populated")
    }
}

/// Bevy `0.20.1` plugin integrating [`CombatMusicDirector`], [`MixerState`], and the
/// commercial licensing gate with `bevy::audio` (`AudioPlugin`, `GlobalVolume`, `Volume`,
/// `PlaybackSettings`).
#[derive(Debug, Default, Clone, Copy)]
pub struct AudioDirectorBevyPlugin;

impl Plugin for AudioDirectorBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<AudioDirectorResource>() {
            app.init_resource::<AudioDirectorResource>();
        }
        ensure_bevy_audio_plugin(app);

        app.add_message::<MusicTransitionCommand>()
            .add_message::<TriggerBusCueCommand>()
            .add_message::<AudioDirectorTickCommand>()
            .add_message::<LicenseAuditCommand>()
            .configure_sets(
                Update,
                (
                    AudioDirectorSystemSet::ApplyCommands
                        .before(AudioDirectorSystemSet::StepSimulation),
                    AudioDirectorSystemSet::StepSimulation
                        .before(AudioDirectorSystemSet::SyncAudio),
                ),
            )
            .add_systems(
                Update,
                (
                    apply_license_audit_commands,
                    apply_music_transition_commands,
                    apply_trigger_bus_cue_commands,
                )
                    .chain()
                    .in_set(AudioDirectorSystemSet::ApplyCommands),
            )
            .add_systems(
                Update,
                step_audio_director.in_set(AudioDirectorSystemSet::StepSimulation),
            )
            .add_systems(
                Update,
                sync_bevy_audio_volumes.in_set(AudioDirectorSystemSet::SyncAudio),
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

fn apply_license_audit_commands(
    mut events: MessageReader<LicenseAuditCommand>,
    mut director: ResMut<AudioDirectorResource>,
) {
    for cmd in events.read() {
        if let Some(profile) = cmd.profile {
            director.distribution_profile = profile;
        }
        let _ = director.audit_licenses(&cmd.assets);
    }
}

fn apply_music_transition_commands(
    mut events: MessageReader<MusicTransitionCommand>,
    mut director: ResMut<AudioDirectorResource>,
) {
    for cmd in events.read() {
        let cues = director
            .music_director
            .transition_to(cmd.next_state, cmd.beat_sync);
        director.emitted_music_cues.extend(cues);
    }
}

fn apply_trigger_bus_cue_commands(
    mut events: MessageReader<TriggerBusCueCommand>,
    mut director: ResMut<AudioDirectorResource>,
    mut commands: Commands,
) {
    for cmd in events.read() {
        director
            .mixer
            .trigger_cue(cmd.bus, cmd.cue_id.clone(), cmd.duration_ms);
        let settings = director.playback_settings_for(cmd.bus, false, false);
        let resolved_voice_id = if cmd.bus == AudioBus::Voice
            && director.distribution_profile == DistributionProfile::Commercial
        {
            Some(CANONICAL_NARRATOR_FALLBACK_ID.to_owned())
        } else {
            None
        };
        commands.spawn((
            AudioDirectorCueSettings {
                cue_id: cmd.cue_id.clone(),
                bus: cmd.bus,
                resolved_voice_id,
            },
            settings,
        ));
    }
}

fn step_audio_director(
    mut events: MessageReader<AudioDirectorTickCommand>,
    mut director: ResMut<AudioDirectorResource>,
) {
    for cmd in events.read() {
        if cmd.dt_ms > 0 {
            director.music_director.advance_ms(u64::from(cmd.dt_ms));
            director.mixer.step_ms(cmd.dt_ms);
        }
    }
}

fn sync_bevy_audio_volumes(
    mut director: ResMut<AudioDirectorResource>,
    global_volume: Option<ResMut<GlobalVolume>>,
    mut active_settings: bevy::ecs::system::Query<(
        &AudioDirectorCueSettings,
        &mut PlaybackSettings,
    )>,
) {
    director.sync_volumes();
    if let Some(mut gvol) = global_volume {
        gvol.volume = Volume::Linear(director.master_linear_volume);
    }
    let music_vol = director.bus_volume(AudioBus::Music);
    for (cue_meta, mut settings) in &mut active_settings {
        settings.volume = if cue_meta.bus == AudioBus::Music {
            music_vol
        } else {
            director.bus_volume(cue_meta.bus)
        };
    }
}

/// Convenience helper returning the canonical fallback voice ID for commercial narration checks.
#[must_use]
pub const fn canonical_narrator_fallback_id() -> &'static str {
    CANONICAL_NARRATOR_FALLBACK_ID
}

/// Reads the current master linear volume stored in a Bevy [`GlobalVolume`] resource.
#[must_use]
pub fn read_global_volume_linear(global_volume: Res<'_, GlobalVolume>) -> f32 {
    global_volume.volume.to_linear()
}
