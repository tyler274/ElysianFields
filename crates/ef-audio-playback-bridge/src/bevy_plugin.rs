//! Opt-in Bevy `0.20.1` playback bridge plugins.
//!
//! - [`EfAudioPlaybackPlugin`] (`bevy-plugin` feature): headless ECS plugin that wraps the
//!   deterministic `24 kHz` stereo RIFF/WAV bridge, syncs linear volumes from
//!   [`StemMixerResource`], enforces the fail-closed commercial voice gate, and spawns
//!   [`ActiveAudioEmitter`] descriptor entities without requiring an audio device.
//! - [`EfAudioPlaybackBevyPlugin`] (`bevy-audio-live` feature): extends
//!   [`EfAudioPlaybackPlugin`] with live `bevy::audio` (`AudioPlayer`, `AudioSource`,
//!   `PlaybackSettings`, `GlobalVolume`) synchronization.

use std::collections::BTreeMap;

use bevy::app::{App, Plugin, Update};
use bevy::ecs::component::Component;
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Commands, Res, ResMut};
use ef_audio_director::{CANONICAL_NARRATOR_FALLBACK_ID, DistributionProfile};
use ef_stem_mixer_hud::{
    EfStemMixerBevyPlugin, StemChannel, StemMixerResource, StemMixerSystemSet,
    centi_db_to_linear_gain,
};

use crate::error::AudioPlaybackError;
use crate::gate::enforce_voice_gate;
use crate::manifest::HsrAudioManifestBundle;
use crate::mixer::{
    MixerRenderConfig, RenderedMix, WavHeaderInfo, fnv1a_bytes, parse_and_verify_wav_header,
    render_boss_phase_mix,
};

/// Maps an optional effective gain in centi-dB (`None` when muted/solo-excluded) to a linear
/// amplitude suitable for `bevy::audio::GlobalVolume` / `Volume::Linear`.
#[must_use]
pub fn centi_db_opt_to_linear(output_cdb: Option<i32>) -> f32 {
    output_cdb.map_or(0.0, centi_db_to_linear_gain)
}

/// System ordering stages registered by [`EfAudioPlaybackPlugin`] in [`Update`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AudioPlaybackSystemSet {
    /// Pull effective centi-dB volumes and distribution profile from [`StemMixerResource`].
    SyncVolumes,
    /// Validate incoming [`AudioCueEvent`] messages and spawn [`ActiveAudioEmitter`] entities.
    ConsumeCues,
    /// Push newly spawned emitters and `GlobalVolume` to `bevy::audio` (`bevy-audio-live` only).
    SyncLiveAudio,
}

/// Bevy message requesting playback of a `24 kHz` stereo WAV cue or manifest-backed boss/dialogue cue.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct AudioCueEvent {
    /// Logical cue identifier (e.g. `"b-01"`, `"boss.doomsday_beast"`).
    pub cue_id: String,
    /// Mixer stem bus routing this cue.
    pub channel: StemChannel,
    /// Optional speaker ID for speech cues checked against the commercial voice gate.
    pub speaker: Option<String>,
    /// Optional boss transition ID for manifest-backed HOYO-MiX cues.
    pub boss_id: Option<String>,
    /// Optional pre-rendered RIFF/WAV PCM payload verified before spawning.
    pub wav_bytes: Option<Vec<u8>>,
    /// Optional 3D world emitter position `(x, y, z)` enabling spatial audio playback.
    pub world_position: Option<[f32; 3]>,
    /// Whether playback should loop continuously.
    pub looping: bool,
    /// Optional linear gain multiplier overriding the stem bus volume.
    pub volume_gain_override: Option<f32>,
}

impl AudioCueEvent {
    /// Constructs a manifest-backed boss battle music cue.
    #[must_use]
    pub fn music_boss_phase(
        cue_id: impl Into<String>,
        boss_id: impl Into<String>,
        looping: bool,
    ) -> Self {
        Self {
            cue_id: cue_id.into(),
            channel: StemChannel::Music,
            speaker: None,
            boss_id: Some(boss_id.into()),
            wav_bytes: None,
            world_position: None,
            looping,
            volume_gain_override: None,
        }
    }

    /// Constructs a dialogue or narration cue routed through the commercial voice gate.
    #[must_use]
    pub fn dialogue(
        cue_id: impl Into<String>,
        speaker: impl Into<String>,
        world_position: Option<[f32; 3]>,
    ) -> Self {
        Self {
            cue_id: cue_id.into(),
            channel: StemChannel::Voice,
            speaker: Some(speaker.into()),
            boss_id: None,
            wav_bytes: None,
            world_position,
            looping: false,
            volume_gain_override: None,
        }
    }

    /// Constructs a spoiler-safe Aeon Aha commercial narrator cue routed through the voice gate.
    #[must_use]
    pub fn narrator_callout(cue_id: impl Into<String>, world_position: Option<[f32; 3]>) -> Self {
        Self::dialogue(cue_id, "narrator", world_position)
    }

    /// Constructs a cue backed by an explicit RIFF/WAV byte buffer.
    #[must_use]
    pub fn wav(
        cue_id: impl Into<String>,
        channel: StemChannel,
        wav_bytes: Vec<u8>,
        world_position: Option<[f32; 3]>,
        looping: bool,
    ) -> Self {
        Self {
            cue_id: cue_id.into(),
            channel,
            speaker: None,
            boss_id: None,
            wav_bytes: Some(wav_bytes),
            world_position,
            looping,
            volume_gain_override: None,
        }
    }
}

/// Device-independent emitter descriptor synchronized from validated [`AudioCueEvent`] inputs.
#[derive(Debug, Clone, PartialEq)]
pub struct SpatialEmitterDescriptor {
    /// Cue identifier.
    pub cue_id: String,
    /// Target mixer stem channel.
    pub channel: StemChannel,
    /// World position `(x, y, z)` in meters (`[0.0, 0.0, 0.0]` for non-spatial 2D playback).
    pub position: [f32; 3],
    /// `true` when `world_position` was supplied and spatial attenuation should be enabled.
    pub spatial: bool,
    /// Whether the cue loops.
    pub looping: bool,
    /// Effective linear amplitude resolved from [`StemMixerResource`] or explicit override.
    pub linear_volume: f32,
    /// Verified WAV sample rate in Hertz (`24_000` for default bridge output).
    pub sample_rate_hz: u32,
    /// Verified WAV channel count (`2` for stereo).
    pub channels: u16,
    /// Verified WAV bit depth (`16` for PCM S16LE).
    pub bits_per_sample: u16,
    /// Verified stereo sample frame count.
    pub frame_count: usize,
    /// Deterministic FNV-1a 64-bit checksum of the verified WAV bytes.
    pub wav_fnv1a_checksum: u64,
    /// Safe voice profile ID resolved under the active [`DistributionProfile`], if speech.
    pub resolved_voice_id: Option<String>,
    /// `true` if a non-commercial cloned voice fell back to `Aha | Calibre narrator`.
    pub fallback_applied: bool,
}

/// ECS component attached to every spawned cue entity in both headless and live modes.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct ActiveAudioEmitter {
    /// Validated emitter descriptor synced to `bevy::audio` when `bevy-audio-live` is active.
    pub descriptor: SpatialEmitterDescriptor,
    /// Raw verified RIFF/WAV bytes retained until consumed by live `Assets<AudioSource>`.
    pub wav_bytes: Vec<u8>,
}

/// Bevy ECS resource managing the `24 kHz` stereo RIFF/WAV bridge, emitter descriptors, and
/// live linear volumes mapped from [`StemMixerResource`] centi-dB gains.
#[derive(Resource, Debug, Clone)]
pub struct AudioPlaybackBridgeResource {
    /// Embedded or custom offline HSR manifest bundle.
    pub bundle: HsrAudioManifestBundle,
    /// Render configuration for the `24 kHz` stereo Boss Phase 1 -> Phase 2 WAV mix.
    pub mixer_config: MixerRenderConfig,
    /// Active licensing profile synced from [`StemMixerResource`].
    pub profile: DistributionProfile,
    /// Cached `24 kHz` stereo mix rendered from `mixer_config`.
    pub last_rendered_mix: Option<RenderedMix>,
    /// Parsed and verified RIFF/WAV header for `last_rendered_mix`.
    pub last_wav_header: Option<WavHeaderInfo>,
    /// Effective global linear volume derived from `StemChannel::Master` centi-dB.
    pub global_linear_volume: f32,
    /// Effective per-channel linear volumes derived from [`StemMixerResource`].
    pub channel_linear_volumes: BTreeMap<StemChannel, f32>,
    /// `true` when automatic ducking is currently attenuating `Music` or `Ambient`.
    pub ducking_active: bool,
    /// Ordered descriptors of validated cues emitted during this session.
    pub active_emitters: Vec<SpatialEmitterDescriptor>,
    /// Diagnostic messages for cues rejected by WAV validation, missing boss ID, or licensing gate.
    pub rejected_cues: Vec<String>,
}

impl Default for AudioPlaybackBridgeResource {
    fn default() -> Self {
        let bundle = HsrAudioManifestBundle::embedded_default();
        let mixer_config = MixerRenderConfig::showcase_default(bundle.world_album);
        let mut resource = Self {
            bundle,
            mixer_config,
            profile: DistributionProfile::Commercial,
            last_rendered_mix: None,
            last_wav_header: None,
            global_linear_volume: 1.0,
            channel_linear_volumes: BTreeMap::new(),
            ducking_active: false,
            active_emitters: Vec::new(),
            rejected_cues: Vec::new(),
        };
        for ch in StemChannel::ALL {
            let _ = resource.channel_linear_volumes.insert(ch, 1.0);
        }
        resource
    }
}

impl AudioPlaybackBridgeResource {
    /// Renders and caches the `24 kHz` stereo Boss Phase 1 -> Phase 2 RIFF/WAV mix if not yet cached.
    pub fn ensure_rendered_mix(
        &mut self,
    ) -> Result<(&RenderedMix, &WavHeaderInfo), AudioPlaybackError> {
        if self.last_rendered_mix.is_none() || self.last_wav_header.is_none() {
            let mix = render_boss_phase_mix(&self.mixer_config)?;
            let header = parse_and_verify_wav_header(&mix.wav_bytes)?;
            self.last_rendered_mix = Some(mix);
            self.last_wav_header = Some(header);
        }
        let mix =
            self.last_rendered_mix
                .as_ref()
                .ok_or_else(|| AudioPlaybackError::InvalidWav {
                    reason: "rendered mix cache unexpectedly empty".to_owned(),
                })?;
        let header =
            self.last_wav_header
                .as_ref()
                .ok_or_else(|| AudioPlaybackError::InvalidWav {
                    reason: "WAV header cache unexpectedly empty".to_owned(),
                })?;
        Ok((mix, header))
    }

    /// Synchronizes global volume, per-stem linear volumes, ducking state, and licensing profile
    /// from [`StemMixerResource`].
    pub fn sync_volumes_from_stem_mixer(&mut self, mixer_res: &StemMixerResource) {
        self.profile = match mixer_res.mixer.distribution_profile() {
            ef_stem_mixer_hud::DistributionProfile::Commercial => DistributionProfile::Commercial,
            ef_stem_mixer_hud::DistributionProfile::NonCommercial => {
                DistributionProfile::NonCommercial
            }
        };
        let matrix = mixer_res.effective_gains();
        self.global_linear_volume = centi_db_opt_to_linear(matrix.output_cdb(StemChannel::Master));
        for ch in StemChannel::ALL {
            let linear = centi_db_opt_to_linear(matrix.output_cdb(ch));
            let _ = self.channel_linear_volumes.insert(ch, linear);
        }
        self.ducking_active = matrix
            .get(StemChannel::Music)
            .is_some_and(|entry| entry.duck_cdb < 0);
    }

    /// Validates `cue` against the `24 kHz` RIFF/WAV bridge and fail-closed commercial voice gate,
    /// returning both the descriptor and the verified WAV payload.
    pub fn resolve_cue(
        &mut self,
        cue: &AudioCueEvent,
    ) -> Result<(SpatialEmitterDescriptor, Vec<u8>), AudioPlaybackError> {
        if let Some(boss_id) = &cue.boss_id {
            let _ = self.bundle.boss_transition(boss_id)?;
        }

        let (resolved_voice_id, fallback_applied) = if let Some(speaker) = &cue.speaker {
            let cast_vec: Vec<_> = self.bundle.cast.values().cloned().collect();
            let outcome = enforce_voice_gate(&cast_vec, self.profile)?;
            if let Some(resolved) = outcome
                .resolutions
                .iter()
                .find(|entry| entry.speaker_id == *speaker)
            {
                (
                    Some(resolved.resolved_profile_id.clone()),
                    resolved.fallback_applied,
                )
            } else if self.profile == DistributionProfile::Commercial {
                (Some(CANONICAL_NARRATOR_FALLBACK_ID.to_owned()), true)
            } else {
                (Some(speaker.clone()), false)
            }
        } else {
            (None, false)
        };

        let (wav_bytes, wav_header, checksum) = if let Some(bytes) = &cue.wav_bytes {
            let header = parse_and_verify_wav_header(bytes)?;
            let checksum = fnv1a_bytes(bytes);
            (bytes.clone(), header, checksum)
        } else {
            let (mix, header) = self.ensure_rendered_mix()?;
            (
                mix.wav_bytes.clone(),
                header.clone(),
                mix.wav_fnv1a_checksum,
            )
        };

        let block_align = usize::from(wav_header.block_align).max(1);
        let frame_count = (wav_header.data_bytes as usize) / block_align;
        let linear_volume = cue.volume_gain_override.unwrap_or_else(|| {
            self.channel_linear_volumes
                .get(&cue.channel)
                .copied()
                .unwrap_or(1.0)
        });
        let clamped_volume = if linear_volume.is_finite() {
            linear_volume.max(0.0)
        } else {
            0.0
        };

        let descriptor = SpatialEmitterDescriptor {
            cue_id: cue.cue_id.clone(),
            channel: cue.channel,
            position: cue.world_position.unwrap_or([0.0, 0.0, 0.0]),
            spatial: cue.world_position.is_some(),
            looping: cue.looping,
            linear_volume: clamped_volume,
            sample_rate_hz: wav_header.sample_rate_hz,
            channels: wav_header.channels,
            bits_per_sample: wav_header.bits_per_sample,
            frame_count,
            wav_fnv1a_checksum: checksum,
            resolved_voice_id,
            fallback_applied,
        };
        Ok((descriptor, wav_bytes))
    }
}

/// Headless Bevy `0.20.1` plugin wiring [`AudioPlaybackBridgeResource`], [`AudioCueEvent`],
/// and [`StemMixerResource`] volume/gate sync cleanly with zero audio-device requirement.
#[derive(Debug, Default, Clone, Copy)]
pub struct EfAudioPlaybackPlugin;

impl Plugin for EfAudioPlaybackPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<StemMixerResource>() {
            app.add_plugins(EfStemMixerBevyPlugin::default());
        }
        if !app
            .world()
            .contains_resource::<AudioPlaybackBridgeResource>()
        {
            app.init_resource::<AudioPlaybackBridgeResource>();
        }

        app.add_message::<AudioCueEvent>()
            .configure_sets(
                Update,
                (
                    StemMixerSystemSet::SyncGate.before(AudioPlaybackSystemSet::SyncVolumes),
                    AudioPlaybackSystemSet::SyncVolumes.before(AudioPlaybackSystemSet::ConsumeCues),
                    AudioPlaybackSystemSet::ConsumeCues
                        .before(AudioPlaybackSystemSet::SyncLiveAudio),
                ),
            )
            .add_systems(
                Update,
                sync_global_and_channel_volumes.in_set(AudioPlaybackSystemSet::SyncVolumes),
            )
            .add_systems(
                Update,
                consume_audio_cue_events.in_set(AudioPlaybackSystemSet::ConsumeCues),
            );
    }
}

fn sync_global_and_channel_volumes(
    mixer_res: Res<StemMixerResource>,
    mut bridge: ResMut<AudioPlaybackBridgeResource>,
) {
    bridge.sync_volumes_from_stem_mixer(&mixer_res);
}

fn consume_audio_cue_events(
    mut events: MessageReader<AudioCueEvent>,
    mut bridge: ResMut<AudioPlaybackBridgeResource>,
    mut commands: Commands,
) {
    for cue in events.read() {
        match bridge.resolve_cue(cue) {
            Ok((descriptor, wav_bytes)) => {
                bridge.active_emitters.push(descriptor.clone());
                commands.spawn(ActiveAudioEmitter {
                    descriptor,
                    wav_bytes,
                });
            }
            Err(err) => {
                bridge.rejected_cues.push(format!("{}: {err}", cue.cue_id));
            }
        }
    }
}

/// Synchronized Bevy `0.20.1` global volume mirror resource updated every frame from
/// [`StemMixerResource`]'s `Master` effective centi-dB gain alongside [`bevy::audio::GlobalVolume`].
#[cfg(feature = "bevy-audio-live")]
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct LiveGlobalVolume {
    /// Master effective linear gain (`0.0` when muted, `~ 0.5012` at `-6.00 dB`, `1.0` at unity).
    pub linear: f32,
    /// Master effective centi-dB value (`None` when silenced).
    pub centi_db: Option<i32>,
}

#[cfg(feature = "bevy-audio-live")]
impl Default for LiveGlobalVolume {
    fn default() -> Self {
        Self {
            linear: 1.0,
            centi_db: Some(0),
        }
    }
}

/// Ready-to-dispatch `AudioPlayer` + `PlaybackSettings` + spatial `Transform` binding component.
#[cfg(feature = "bevy-audio-live")]
#[derive(Component, Debug, Clone, PartialEq)]
pub struct LiveAudioPlayerBinding {
    /// Cue identifier.
    pub cue_id: String,
    /// Looping playback mode (`true` => `PlaybackMode::Loop`, `false` => `PlaybackMode::Despawn`).
    pub looping: bool,
    /// Spatial attenuation flag (`true` when `world_position` was specified).
    pub spatial: bool,
    /// World-space emitter position `(x, y, z)` in meters.
    pub position: [f32; 3],
    /// Linear amplitude for `Volume::Linear`.
    pub linear_volume: f32,
    /// Verified WAV byte length attached to `AudioSource { bytes }`.
    pub wav_byte_len: usize,
    /// Deterministic FNV-1a checksum matching [`SpatialEmitterDescriptor::wav_fnv1a_checksum`].
    pub wav_fnv1a_checksum: u64,
    /// True once real `bevy::audio::AudioPlayer<AudioSource>` and `PlaybackSettings` were inserted.
    pub bevy_audio_attached: bool,
}

/// Live Bevy `0.20.1` playback plugin extending [`EfAudioPlaybackPlugin`] with real
/// `bevy::audio` (`AudioPlugin`, `AudioPlayer`, `AudioSource`, `PlaybackSettings`, `GlobalVolume`)
/// synchronization while keeping the Commercial narrator fallback gate intact.
#[cfg(feature = "bevy-audio-live")]
#[derive(Debug, Default, Clone, Copy)]
pub struct EfAudioPlaybackBevyPlugin;

#[cfg(feature = "bevy-audio-live")]
impl Plugin for EfAudioPlaybackBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app
            .world()
            .contains_resource::<AudioPlaybackBridgeResource>()
        {
            app.add_plugins(EfAudioPlaybackPlugin);
        }
        if !app.is_plugin_added::<bevy::audio::AudioPlugin>() {
            if !app.is_plugin_added::<bevy::asset::AssetPlugin>()
                && app.is_plugin_added::<bevy::app::TaskPoolPlugin>()
            {
                app.add_plugins(bevy::asset::AssetPlugin::default());
            }
            if app.is_plugin_added::<bevy::asset::AssetPlugin>() {
                app.add_plugins(bevy::audio::AudioPlugin::default());
            } else if !app.world().contains_resource::<bevy::audio::GlobalVolume>() {
                app.insert_resource(bevy::audio::GlobalVolume::default());
            }
        }
        app.init_resource::<LiveGlobalVolume>().add_systems(
            Update,
            (sync_live_global_volume, attach_live_audio_players)
                .chain()
                .in_set(AudioPlaybackSystemSet::SyncLiveAudio),
        );
    }
}

#[cfg(feature = "bevy-audio-live")]
fn sync_live_global_volume(
    mixer_res: Res<StemMixerResource>,
    mut global_volume: ResMut<LiveGlobalVolume>,
    bevy_global: Option<ResMut<bevy::audio::GlobalVolume>>,
) {
    let centi_db = mixer_res.output_cdb(StemChannel::Master);
    let linear = centi_db_opt_to_linear(centi_db);
    global_volume.centi_db = centi_db;
    global_volume.linear = linear;
    if let Some(mut gvol) = bevy_global {
        gvol.volume = bevy::audio::Volume::Linear(linear);
    }
}

#[cfg(feature = "bevy-audio-live")]
fn attach_live_audio_players(
    mut commands: Commands,
    mut audio_sources: Option<ResMut<bevy::asset::Assets<bevy::audio::AudioSource>>>,
    pending: bevy::ecs::system::Query<
        (bevy::ecs::entity::Entity, &ActiveAudioEmitter),
        bevy::ecs::query::Without<LiveAudioPlayerBinding>,
    >,
) {
    for (entity, emitter) in &pending {
        let mut bevy_audio_attached = false;
        let mut entity_cmds = commands.entity(entity);

        if let Some(sources) = audio_sources.as_deref_mut() {
            let source_handle = sources.add(bevy::audio::AudioSource {
                bytes: std::sync::Arc::from(emitter.wav_bytes.as_slice()),
            });
            let settings = bevy::audio::PlaybackSettings {
                mode: if emitter.descriptor.looping {
                    bevy::audio::PlaybackMode::Loop
                } else {
                    bevy::audio::PlaybackMode::Despawn
                },
                volume: bevy::audio::Volume::Linear(emitter.descriptor.linear_volume),
                spatial: emitter.descriptor.spatial,
                ..Default::default()
            };
            entity_cmds.insert((bevy::audio::AudioPlayer::new(source_handle), settings));
            bevy_audio_attached = true;
        }

        entity_cmds.insert(LiveAudioPlayerBinding {
            cue_id: emitter.descriptor.cue_id.clone(),
            looping: emitter.descriptor.looping,
            spatial: emitter.descriptor.spatial,
            position: emitter.descriptor.position,
            linear_volume: emitter.descriptor.linear_volume,
            wav_byte_len: emitter.wav_bytes.len(),
            wav_fnv1a_checksum: emitter.descriptor.wav_fnv1a_checksum,
            bevy_audio_attached,
        });
    }
}
