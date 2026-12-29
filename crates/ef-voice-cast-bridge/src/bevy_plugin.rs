//! Opt-in Bevy `0.20.1` plugin exposing [`OfflineVoiceManifest`], OmniVoice non-verbal tag
//! formatting, pronunciation lexicon overrides, and the fail-closed Commercial narrator fallback
//! gate (`00613a3b-6460-4b4c-81df-13b06418310e`) over `bevy::audio`.

use bevy::app::{App, Plugin, Update};
use bevy::audio::{AudioPlugin, GlobalVolume, PlaybackMode, PlaybackSettings, Volume};
use bevy::ecs::component::Component;
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Commands, ResMut};
use ef_stage3d_core::{DistributionProfile, VocalFx};

use crate::manifest::{
    DEFAULT_FALLBACK_NARRATOR_ID, OfflineVoiceManifest, ResolvedVoiceCue, VoiceResolutionMode,
    resolve_voice_cue_for_profile,
};
use crate::tags::{NonVerbalTag, PronunciationLexicon, format_tagged_line};

/// Ordered [`Update`] stages registered by [`VoiceCastBridgeBevyPlugin`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VoiceCastSystemSet {
    /// Apply distribution profile and master volume commands.
    ApplyCommands,
    /// Resolve incoming speaker cues enforcing the Commercial fallback gate.
    ResolveCues,
    /// Synchronize master linear volume with `bevy::audio::GlobalVolume`.
    SyncAudio,
}

/// Switches the active [`DistributionProfile`] (`Commercial` enforces `DEFAULT_FALLBACK_NARRATOR_ID`).
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoiceCastProfileCommand {
    /// Target distribution profile.
    pub profile: DistributionProfile,
}

/// Updates the master linear gain applied to [`GlobalVolume`] and emitted [`PlaybackSettings`].
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub struct VoiceCastVolumeCommand {
    /// Linear amplitude ratio clamped to `[0.0, 1.0]`.
    pub master_linear_volume: f32,
}

/// Requests offline cue resolution for a speaker and optional dialogue line.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct VoiceCastResolveCommand {
    /// Canonical speaker ID inside [`OfflineVoiceManifest`].
    pub speaker_id: String,
    /// Optional raw dialogue text to annotate through [`PronunciationLexicon`].
    pub line_text: Option<String>,
    /// Optional OmniVoice non-verbal performance tags.
    pub tags: Vec<NonVerbalTag>,
}

/// Component attached to spawned voice cue entities alongside [`PlaybackSettings`].
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct VoiceCastCueEmission {
    /// Requested canonical speaker identifier.
    pub speaker_id: String,
    /// Display name for subtitles and stage UI.
    pub display_name: String,
    /// Active profile ID after licensing evaluation (`00613a3b-6460-4b4c-81df-13b06418310e` on fallback).
    pub resolved_profile_id: String,
    /// `true` when a non-commercial cloned voice fell back to the narrator profile.
    pub fallback_applied: bool,
    /// Resolution mode chosen by the offline resolver.
    pub mode: VoiceResolutionMode,
    /// Active distribution profile enforced during resolution.
    pub distribution_profile: DistributionProfile,
    /// Default vocal FX preset for the cue.
    pub vocal_fx: VocalFx,
    /// Optional lexicon-substituted, tag-formatted performance line.
    pub formatted_line: Option<String>,
}

/// Maximum retained resolved cues inside [`VoiceCastBridgeResource::resolved_cues`].
pub const MAX_RESOLVED_CUE_HISTORY: usize = 1024;

fn push_capped<T>(vec: &mut Vec<T>, item: T) {
    if vec.len() >= MAX_RESOLVED_CUE_HISTORY {
        let excess = vec
            .len()
            .saturating_add(1)
            .saturating_sub(MAX_RESOLVED_CUE_HISTORY)
            .min(vec.len());
        let _ = vec.drain(0..excess);
    }
    vec.push(item);
}

/// Canonical ECS resource owning the offline voice manifest, lexicon, and commercial gate state.
#[derive(Resource, Debug, Clone)]
pub struct VoiceCastBridgeResource {
    /// Deterministic offline speaker manifest.
    pub manifest: OfflineVoiceManifest,
    /// Canonical pronunciation override lexicon.
    pub lexicon: PronunciationLexicon,
    /// Active distribution profile (defaults to `DistributionProfile::Commercial` - fail closed).
    pub distribution_profile: DistributionProfile,
    /// Master linear volume ratio synced to [`GlobalVolume`].
    pub master_linear_volume: f32,
    /// Ordered history of resolved voice cues.
    pub resolved_cues: Vec<ResolvedVoiceCue>,
    /// Last resolution error string when a speaker lookup failed closed.
    pub last_error: Option<String>,
}

impl Default for VoiceCastBridgeResource {
    fn default() -> Self {
        Self {
            manifest: OfflineVoiceManifest::canonical(),
            lexicon: PronunciationLexicon::canonical(),
            distribution_profile: DistributionProfile::Commercial,
            master_linear_volume: 1.0,
            resolved_cues: Vec::new(),
            last_error: None,
        }
    }
}

impl VoiceCastBridgeResource {
    /// Constructs a resource initialized with an explicit [`DistributionProfile`].
    #[must_use]
    pub fn with_profile(profile: DistributionProfile) -> Self {
        Self {
            distribution_profile: profile,
            ..Self::default()
        }
    }

    /// Builds Bevy `0.20.1` [`PlaybackSettings`] matching the current master volume.
    #[must_use]
    pub fn playback_settings(&self) -> PlaybackSettings {
        PlaybackSettings {
            mode: PlaybackMode::Despawn,
            volume: Volume::Linear(self.master_linear_volume.clamp(0.0, 1.0)),
            spatial: false,
            ..Default::default()
        }
    }

    /// Verifies that under [`DistributionProfile::Commercial`], zero cloned non-commercial
    /// asset paths leaked and every fallback routes to [`DEFAULT_FALLBACK_NARRATOR_ID`].
    #[must_use]
    pub fn commercial_gate_clean(&self) -> bool {
        if self.distribution_profile != DistributionProfile::Commercial {
            return true;
        }
        self.resolved_cues
            .iter()
            .filter(|cue| cue.distribution_profile == DistributionProfile::Commercial)
            .all(|cue| {
                !cue.non_commercial_only
                    || (cue.fallback_applied
                        && cue.resolved_profile_id == DEFAULT_FALLBACK_NARRATOR_ID
                        && cue.offline_asset_path.is_none()
                        && cue.mode == VoiceResolutionMode::OmniVoiceDesignFallback)
            })
    }
}

/// Opt-in Bevy `0.20.1` plugin exposing [`OfflineVoiceManifest`] resolution and the
/// Commercial narrator fallback gate (`00613a3b-6460-4b4c-81df-13b06418310e`) over `bevy::audio`.
#[derive(Debug, Clone, Copy)]
pub struct VoiceCastBridgeBevyPlugin {
    /// Initial [`DistributionProfile`] (defaults to fail-closed `Commercial`).
    pub initial_profile: DistributionProfile,
}

impl Default for VoiceCastBridgeBevyPlugin {
    fn default() -> Self {
        Self {
            initial_profile: DistributionProfile::Commercial,
        }
    }
}

impl VoiceCastBridgeBevyPlugin {
    /// Constructs a plugin with an explicit initial [`DistributionProfile`].
    #[must_use]
    pub const fn with_profile(initial_profile: DistributionProfile) -> Self {
        Self { initial_profile }
    }
}

impl Plugin for VoiceCastBridgeBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<VoiceCastBridgeResource>() {
            app.insert_resource(VoiceCastBridgeResource::with_profile(self.initial_profile));
        }
        ensure_bevy_audio_plugin(app);

        app.add_message::<VoiceCastProfileCommand>()
            .add_message::<VoiceCastVolumeCommand>()
            .add_message::<VoiceCastResolveCommand>()
            .configure_sets(
                Update,
                (
                    VoiceCastSystemSet::ApplyCommands.before(VoiceCastSystemSet::ResolveCues),
                    VoiceCastSystemSet::ResolveCues.before(VoiceCastSystemSet::SyncAudio),
                ),
            )
            .add_systems(
                Update,
                (apply_profile_commands, apply_volume_commands)
                    .chain()
                    .in_set(VoiceCastSystemSet::ApplyCommands),
            )
            .add_systems(
                Update,
                apply_resolve_commands.in_set(VoiceCastSystemSet::ResolveCues),
            )
            .add_systems(
                Update,
                sync_global_volume.in_set(VoiceCastSystemSet::SyncAudio),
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
    mut commands: MessageReader<VoiceCastProfileCommand>,
    mut res: ResMut<VoiceCastBridgeResource>,
) {
    for cmd in commands.read() {
        res.distribution_profile = cmd.profile;
    }
}

fn apply_volume_commands(
    mut commands: MessageReader<VoiceCastVolumeCommand>,
    mut res: ResMut<VoiceCastBridgeResource>,
) {
    for cmd in commands.read() {
        if cmd.master_linear_volume.is_finite() {
            res.master_linear_volume = cmd.master_linear_volume.clamp(0.0, 1.0);
        }
    }
}

fn apply_resolve_commands(
    mut commands: MessageReader<VoiceCastResolveCommand>,
    mut res: ResMut<VoiceCastBridgeResource>,
    mut ecs_commands: Commands,
) {
    let profile = res.distribution_profile;
    let settings = res.playback_settings();
    for cmd in commands.read() {
        match resolve_voice_cue_for_profile(&res.manifest, &cmd.speaker_id, profile) {
            Ok(cue) => {
                let formatted_line = cmd
                    .line_text
                    .as_deref()
                    .map(|text| format_tagged_line(text, &cmd.tags, &res.lexicon).rendered_prompt);
                ecs_commands.spawn((
                    VoiceCastCueEmission {
                        speaker_id: cue.speaker_id.clone(),
                        display_name: cue.display_name.clone(),
                        resolved_profile_id: cue.resolved_profile_id.clone(),
                        fallback_applied: cue.fallback_applied,
                        mode: cue.mode,
                        distribution_profile: cue.distribution_profile,
                        vocal_fx: cue.vocal_fx,
                        formatted_line,
                    },
                    settings,
                ));
                push_capped(&mut res.resolved_cues, cue);
                res.last_error = None;
            }
            Err(err) => {
                res.last_error = Some(err.to_string());
            }
        }
    }
}

fn sync_global_volume(
    res: ResMut<VoiceCastBridgeResource>,
    global_volume: Option<ResMut<GlobalVolume>>,
) {
    if let Some(mut gvol) = global_volume {
        gvol.volume = Volume::Linear(res.master_linear_volume.clamp(0.0, 1.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolved_cues_cap_at_1024_fifo() {
        let mut app = App::new();
        app.add_plugins(VoiceCastBridgeBevyPlugin::default());

        let total = MAX_RESOLVED_CUE_HISTORY + 10;
        for i in 0..total {
            app.world_mut().write_message(VoiceCastResolveCommand {
                speaker_id: "narrator".to_owned(),
                line_text: Some(format!("line-{i}")),
                tags: Vec::new(),
            });
            app.update();
        }

        let res = app.world().resource::<VoiceCastBridgeResource>();
        assert_eq!(res.resolved_cues.len(), MAX_RESOLVED_CUE_HISTORY);
        assert!(res.commercial_gate_clean());
    }
}
