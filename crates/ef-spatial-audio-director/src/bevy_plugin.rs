//! Opt-in Bevy `0.20.1` plugin exposing 3D HRTF/VBAP spatial audio panning, Stage3D cue
//! synchronization, and fail-closed commercial voice gating over `bevy::audio`.

use std::collections::BTreeMap;

use bevy::app::{App, Plugin, Update};
use bevy::audio::{AudioPlugin, GlobalVolume, PlaybackMode, PlaybackSettings, Volume};
use bevy::ecs::component::Component;
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Commands, ResMut};
use ef_audio_director::{CANONICAL_NARRATOR_FALLBACK_ID, DistributionProfile, WorldAlbum};
use ef_audio_playback_bridge::{HsrAudioManifestBundle, enforce_voice_gate};
use ef_stage3d_core::StageZone;

use crate::error::SpatialAudioError;
use crate::mixer::{
    RenderedSpatialMix, SpatialActorCue, SpatialCueBus, SpatialMixerConfig, render_spatial_mix,
};
use crate::pan::{
    ListenerPose, SpatialPanResult, compute_spatial_pan_from_basis,
    compute_spatial_pan_non_diegetic,
};

/// System ordering stages registered by [`SpatialAudioDirectorBevyPlugin`] in [`Update`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpatialAudioSystemSet {
    /// Apply listener, profile, cue registration, and explicit render commands.
    ApplyCommands,
    /// Recompute 3D panning descriptors and sync `bevy::audio` volumes.
    SyncSpatial,
}

/// Requests updating the 3D listener pose used for VBAP/stereo/ITD evaluation.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct UpdateListenerPoseCommand {
    /// New listener position and orientation.
    pub listener: ListenerPose,
}

/// Requests switching the active [`DistributionProfile`] (triggering commercial fallback checks).
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetSpatialDistributionProfileCommand {
    /// Target licensing profile.
    pub profile: DistributionProfile,
}

/// Registers a spatialized actor cue and optionally spawns a Bevy emitter entity carrying
/// [`SpatialEmitterSettings`] and [`PlaybackSettings`].
#[derive(Message, Debug, Clone, PartialEq)]
pub struct RegisterSpatialCueCommand {
    /// Actor cue to register with the spatial mixer.
    pub cue: SpatialActorCue,
    /// Whether to spawn an ECS entity for live `bevy::audio` playback settings.
    pub spawn_entity: bool,
    /// Whether playback should loop continuously.
    pub looping: bool,
}

/// Explicitly renders the full stereo + 5.1 spatial mix for diagnostics or playback export.
#[derive(Message, Debug, Clone, Default, PartialEq, Eq)]
pub struct RenderSpatialMixCommand {
    /// Optional boss ID override (defaults to [`SpatialAudioDirectorResource::boss_id`]).
    pub boss_id: Option<String>,
}

/// Snapshot of a single cue's resolved voice ID and evaluated 3D pan result.
#[derive(Debug, Clone, PartialEq)]
pub struct SpatialCuePanSnapshot {
    /// Logical cue identifier.
    pub cue_id: String,
    /// Original speaker key.
    pub speaker_id: String,
    /// Stage3D blocking zone.
    pub stage_zone: StageZone,
    /// `true` for offstage center-anchored narration.
    pub non_diegetic: bool,
    /// Resolved voice ID after commercial licensing enforcement.
    pub resolved_voice_id: String,
    /// `true` when rerouted to the canonical narrator fallback ID.
    pub fallback_applied: bool,
    /// Evaluated stereo/5.1/ITD pan result for the current listener pose.
    pub pan: SpatialPanResult,
}

/// ECS component attached to spawned spatial cue entities alongside [`PlaybackSettings`].
#[derive(Component, Debug, Clone, PartialEq)]
pub struct SpatialEmitterSettings {
    /// Logical cue identifier.
    pub cue_id: String,
    /// Stage3D blocking zone.
    pub stage_zone: StageZone,
    /// `true` when spatial attenuation is active.
    pub spatial: bool,
    /// Resolved voice ID after licensing gate enforcement.
    pub resolved_voice_id: String,
    /// `true` when rerouted to `CANONICAL_NARRATOR_FALLBACK_ID`.
    pub fallback_applied: bool,
    /// Current evaluated 3D pan result.
    pub pan: SpatialPanResult,
}

/// ECS resource owning the spatial audio mixer configuration, manifest bundle, and live pan cache.
#[derive(Resource, Debug, Clone)]
pub struct SpatialAudioDirectorResource {
    /// Offline HSR manifest bundle supplying cast entries and boss transitions.
    pub bundle: HsrAudioManifestBundle,
    /// Active spatial mixer configuration.
    pub config: SpatialMixerConfig,
    /// Default boss transition identifier used when rendering mixes.
    pub boss_id: String,
    /// Master linear gain applied to [`GlobalVolume`].
    pub master_linear_volume: f32,
    /// Current evaluated pan/gate snapshots for all configured cues.
    pub cue_snapshots: Vec<SpatialCuePanSnapshot>,
    /// Last rendered stereo + 5.1 mix, populated by [`RenderSpatialMixCommand`].
    pub last_rendered_mix: Option<RenderedSpatialMix>,
    /// Last non-fatal configuration or gating diagnostic message.
    pub last_error: Option<String>,
    /// `true` when listener pose, profile, or cues changed and require recomputation.
    pub dirty: bool,
}

impl Default for SpatialAudioDirectorResource {
    fn default() -> Self {
        let bundle = HsrAudioManifestBundle::embedded_default();
        let config =
            SpatialMixerConfig::showcase_default(WorldAlbum::Jvi, DistributionProfile::Commercial);
        Self {
            bundle,
            config,
            boss_id: "doomsday_beast".to_owned(),
            master_linear_volume: 1.0,
            cue_snapshots: Vec::new(),
            last_rendered_mix: None,
            last_error: None,
            dirty: true,
        }
    }
}

impl SpatialAudioDirectorResource {
    /// Updates the listener pose and marks spatial pan snapshots dirty.
    pub fn set_listener(&mut self, listener: ListenerPose) {
        self.config.listener = listener;
        self.dirty = true;
    }

    /// Updates the distribution profile and marks voice resolutions dirty.
    pub fn set_distribution_profile(&mut self, profile: DistributionProfile) {
        self.config.distribution_profile = profile;
        self.dirty = true;
    }

    /// Sets the master linear volume (clamped to finite non-negative values).
    pub fn set_master_linear_volume(&mut self, linear: f32) {
        self.master_linear_volume = if linear.is_finite() {
            linear.max(0.0)
        } else {
            0.0
        };
    }

    /// Builds Bevy `0.20.1` [`PlaybackSettings`] for a resolved spatial cue snapshot.
    #[must_use]
    pub fn playback_settings_for(
        &self,
        snapshot: &SpatialCuePanSnapshot,
        looping: bool,
    ) -> PlaybackSettings {
        let raw_gain = snapshot.pan.attenuation_gain;
        let gain = if raw_gain.is_finite() {
            raw_gain.clamp(0.0, 1.0)
        } else {
            0.0
        };
        PlaybackSettings {
            mode: if looping {
                PlaybackMode::Loop
            } else {
                PlaybackMode::Despawn
            },
            volume: Volume::Linear(gain),
            spatial: !snapshot.non_diegetic,
            ..Default::default()
        }
    }

    /// Recomputes 3D pan results and fail-closed commercial voice resolutions for all cues.
    pub fn recompute_spatial_snapshots(&mut self) -> Result<(), SpatialAudioError> {
        let basis = self.config.listener.validate()?;
        self.config.attenuation.validate()?;

        let cast_entries: Vec<_> = self.bundle.cast.values().cloned().collect();
        let gate_outcome = match enforce_voice_gate(&cast_entries, self.config.distribution_profile)
        {
            Ok(outcome) => outcome,
            Err(err) => return Err(SpatialAudioError::Playback(err)),
        };

        let resolution_map: BTreeMap<&str, (&str, bool)> = gate_outcome
            .resolutions
            .iter()
            .map(|r| {
                (
                    r.speaker_id.as_str(),
                    (r.resolved_profile_id.as_str(), r.fallback_applied),
                )
            })
            .collect();

        let mut snapshots = Vec::with_capacity(self.config.actor_cues.len());
        for cue in &self.config.actor_cues {
            let (resolved_voice_id, fallback_applied) =
                match resolution_map.get(cue.speaker_id.as_str()) {
                    Some(&(id, fb)) => (id.to_owned(), fb),
                    None if self.config.distribution_profile == DistributionProfile::Commercial
                        || cue.bus == SpatialCueBus::Voice =>
                    {
                        (CANONICAL_NARRATOR_FALLBACK_ID.to_owned(), true)
                    }
                    None => (cue.speaker_id.clone(), false),
                };

            let pan = if cue.non_diegetic {
                compute_spatial_pan_non_diegetic()
            } else {
                compute_spatial_pan_from_basis(
                    &basis,
                    cue.position,
                    &self.config.attenuation,
                    self.config.sample_rate_hz,
                    &cue.cue_id,
                )?
            };

            snapshots.push(SpatialCuePanSnapshot {
                cue_id: cue.cue_id.clone(),
                speaker_id: cue.speaker_id.clone(),
                stage_zone: cue.stage_zone,
                non_diegetic: cue.non_diegetic,
                resolved_voice_id,
                fallback_applied,
                pan,
            });
        }

        self.cue_snapshots = snapshots;
        self.dirty = false;
        self.last_error = None;
        Ok(())
    }

    /// Executes the full stereo + 5.1 spatial mix renderer and caches the result.
    pub fn render_mix(
        &mut self,
        boss_id_override: Option<&str>,
    ) -> Result<&RenderedSpatialMix, SpatialAudioError> {
        let boss_id = boss_id_override.unwrap_or(&self.boss_id);
        let rendered = render_spatial_mix(&self.bundle, boss_id, &self.config)?;
        self.last_error = None;
        Ok(self.last_rendered_mix.insert(rendered))
    }
}

/// Bevy `0.20.1` plugin exposing 3D HRTF/VBAP spatial audio panning and commercial voice gating
/// over `bevy::audio` (`AudioPlugin`, `GlobalVolume`, `Volume`, `PlaybackSettings`).
#[derive(Debug, Default, Clone, Copy)]
pub struct SpatialAudioDirectorBevyPlugin;

impl Plugin for SpatialAudioDirectorBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app
            .world()
            .contains_resource::<SpatialAudioDirectorResource>()
        {
            app.init_resource::<SpatialAudioDirectorResource>();
        }
        ensure_bevy_audio_plugin(app);

        app.add_message::<UpdateListenerPoseCommand>()
            .add_message::<SetSpatialDistributionProfileCommand>()
            .add_message::<RegisterSpatialCueCommand>()
            .add_message::<RenderSpatialMixCommand>()
            .configure_sets(
                Update,
                SpatialAudioSystemSet::ApplyCommands.before(SpatialAudioSystemSet::SyncSpatial),
            )
            .add_systems(
                Update,
                (
                    apply_listener_pose_commands,
                    apply_distribution_profile_commands,
                    apply_register_spatial_cue_commands,
                    apply_render_spatial_mix_commands,
                )
                    .chain()
                    .in_set(SpatialAudioSystemSet::ApplyCommands),
            )
            .add_systems(
                Update,
                sync_spatial_audio_state.in_set(SpatialAudioSystemSet::SyncSpatial),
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

fn apply_listener_pose_commands(
    mut events: MessageReader<UpdateListenerPoseCommand>,
    mut spatial: ResMut<SpatialAudioDirectorResource>,
) {
    for cmd in events.read() {
        spatial.set_listener(cmd.listener);
    }
}

fn apply_distribution_profile_commands(
    mut events: MessageReader<SetSpatialDistributionProfileCommand>,
    mut spatial: ResMut<SpatialAudioDirectorResource>,
) {
    for cmd in events.read() {
        spatial.set_distribution_profile(cmd.profile);
    }
}

fn apply_register_spatial_cue_commands(
    mut events: MessageReader<RegisterSpatialCueCommand>,
    mut spatial: ResMut<SpatialAudioDirectorResource>,
    mut commands: Commands,
) {
    let mut queued_spawns = Vec::new();
    for cmd in events.read() {
        spatial.config.actor_cues.push(cmd.cue.clone());
        spatial.dirty = true;
        if cmd.spawn_entity {
            queued_spawns.push((cmd.cue.cue_id.clone(), cmd.looping));
        }
    }

    if !queued_spawns.is_empty() {
        if let Err(err) = spatial.recompute_spatial_snapshots() {
            spatial.last_error = Some(err.to_string());
            return;
        }
        for (cue_id, looping) in queued_spawns {
            if let Some(snapshot) = spatial
                .cue_snapshots
                .iter()
                .rev()
                .find(|s| s.cue_id == cue_id)
            {
                let settings = spatial.playback_settings_for(snapshot, looping);
                commands.spawn((
                    SpatialEmitterSettings {
                        cue_id: snapshot.cue_id.clone(),
                        stage_zone: snapshot.stage_zone,
                        spatial: !snapshot.non_diegetic,
                        resolved_voice_id: snapshot.resolved_voice_id.clone(),
                        fallback_applied: snapshot.fallback_applied,
                        pan: snapshot.pan,
                    },
                    settings,
                ));
            }
        }
    }
}

fn apply_render_spatial_mix_commands(
    mut events: MessageReader<RenderSpatialMixCommand>,
    mut spatial: ResMut<SpatialAudioDirectorResource>,
) {
    for cmd in events.read() {
        if let Err(err) = spatial.render_mix(cmd.boss_id.as_deref()) {
            spatial.last_error = Some(err.to_string());
        }
    }
}

fn sync_spatial_audio_state(
    mut spatial: ResMut<SpatialAudioDirectorResource>,
    global_volume: Option<ResMut<GlobalVolume>>,
    mut emitters: bevy::ecs::system::Query<(&mut SpatialEmitterSettings, &mut PlaybackSettings)>,
) {
    if spatial.dirty
        && let Err(err) = spatial.recompute_spatial_snapshots()
    {
        spatial.last_error = Some(err.to_string());
        spatial.dirty = false;
    }

    if let Some(mut gvol) = global_volume {
        gvol.volume = Volume::Linear(spatial.master_linear_volume);
    }

    for (mut emitter, mut settings) in &mut emitters {
        if let Some(snapshot) = spatial
            .cue_snapshots
            .iter()
            .find(|s| s.cue_id == emitter.cue_id)
        {
            emitter.pan = snapshot.pan;
            emitter
                .resolved_voice_id
                .clone_from(&snapshot.resolved_voice_id);
            emitter.fallback_applied = snapshot.fallback_applied;
            emitter.spatial = !snapshot.non_diegetic;
            settings.spatial = !snapshot.non_diegetic;
            let raw_gain = snapshot.pan.attenuation_gain;
            let gain = if raw_gain.is_finite() {
                raw_gain.clamp(0.0, 1.0)
            } else {
                0.0
            };
            settings.volume = Volume::Linear(gain);
        }
    }
}
