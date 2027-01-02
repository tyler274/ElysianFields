//! Opt-in Bevy `0.20.1` plugin exposing [`CardAssetPipeline`], a registered
//! [`CardArtCatalogManifestAsset`] in `Assets<CardArtCatalogManifestAsset>`, and
//! fail-closed `Commercial` voice fallback gating (`00613a3b-6460-4b4c-81df-13b06418310e`)
//! over `bevy::audio`.

use bevy::app::{App, Plugin, TaskPoolPlugin, Update};
use bevy::asset::{Asset, AssetApp, AssetPlugin, Assets, Handle};
use bevy::audio::{AudioPlugin, GlobalVolume, PlaybackMode, PlaybackSettings, Volume};
use bevy::ecs::component::Component;
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Commands, ResMut};
use bevy::reflect::TypePath;
use serde::{Deserialize, Serialize};

use crate::audio::{
    CANONICAL_NARRATOR_VOICE_ID, DistributionProfile, ResolvedVoiceCue, VoiceCueRequest,
    VoiceEngine, VoiceLicenseSpec, route_voice_cue,
};
use crate::card_art_cache::{CardArtDatabaseCache, CardArtSourceMode, CardArtStylePreference};
use crate::lfs::{GitLfsManifest, generate_git_lfs_manifest};
use crate::mirror::{AssetKind, LocalMirrorManifest, MirrorResolutionMode, ResolvedMirrorAsset};
use crate::{CardAssetBundle, CardAssetPipeline};

/// Ordered [`Update`] stages registered by [`CardArtAudioPipelineBevyPlugin`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CardArtAudioSystemSet {
    /// Apply profile, resolution-mode, and master volume commands.
    ApplyCommands,
    /// Resolve offline mirror lookups and voice cues enforcing the Commercial fallback gate.
    ResolveAssetsAndVoice,
    /// Synchronize master linear volume with `bevy::audio::GlobalVolume`.
    SyncAudio,
}

/// Bevy `Asset` wrapping the offline local mirror catalog and derived Git-LFS manifest.
#[derive(Asset, TypePath, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardArtCatalogManifestAsset {
    /// Content-addressed offline mirror index.
    pub mirror: LocalMirrorManifest,
    /// Deterministic Git-LFS pointer and pack manifest derived from `mirror`.
    pub lfs_manifest: GitLfsManifest,
    /// Active distribution profile stamped with this manifest snapshot.
    pub distribution_profile: DistributionProfile,
}

impl CardArtCatalogManifestAsset {
    /// Builds a manifest asset from a mirror catalog, LFS threshold, and distribution profile.
    #[must_use]
    pub fn from_mirror(
        mirror: LocalMirrorManifest,
        lfs_size_threshold_bytes: u64,
        distribution_profile: DistributionProfile,
    ) -> Self {
        let lfs_manifest = generate_git_lfs_manifest(&mirror, lfs_size_threshold_bytes);
        Self {
            mirror,
            lfs_manifest,
            distribution_profile,
        }
    }
}

/// Updates the active [`DistributionProfile`] and optionally [`MirrorResolutionMode`].
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardArtProfileCommand {
    /// Target distribution profile (`Commercial` enforces `CANONICAL_NARRATOR_VOICE_ID`).
    pub profile: DistributionProfile,
    /// Optional override for missing-asset resolution behavior.
    pub resolution_mode: Option<MirrorResolutionMode>,
}

/// Hot-swaps the active runtime [`CardArtSourceMode`] with zero restart.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardArtSourceModeCommand {
    /// Target runtime source mode (`OriginalHsr`, `ReferenceCache`, or `ProceduralFallback`).
    pub mode: CardArtSourceMode,
}

/// Updates the master linear gain applied to [`GlobalVolume`] and emitted [`PlaybackSettings`].
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub struct CardArtAudioVolumeCommand {
    /// Linear amplitude ratio clamped to `[0.0, 1.0]`.
    pub master_linear_volume: f32,
}

/// Requests offline mirror resolution for a single asset ID.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct CardArtMirrorResolveCommand {
    /// Logical asset identifier inside [`LocalMirrorManifest`].
    pub asset_id: String,
    /// Asset category used when constructing procedural placeholders.
    pub kind: AssetKind,
    /// Optional expected lowercase SHA-256 hex digest.
    pub expected_sha256: Option<String>,
}

/// Requests routing a spoken cue through the fail-closed voice licensing gate.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct CardArtAudioVoiceCommand {
    /// Spoken cue payload and trigger metadata.
    pub request: VoiceCueRequest,
    /// Licensing metadata governing commercial fallback eligibility.
    pub spec: VoiceLicenseSpec,
}

/// Component attached to spawned voice cue entities alongside [`PlaybackSettings`].
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct CardArtAudioVoiceEmission {
    /// Unique cue identifier.
    pub cue_id: String,
    /// Logical speaker identifier.
    pub speaker_id: String,
    /// Engine selected after applying the distribution licensing gate.
    pub effective_engine: VoiceEngine,
    /// Effective voice ID (`00613a3b-6460-4b4c-81df-13b06418310e` on commercial fallback).
    pub effective_voice_id: String,
    /// `true` when the commercial gate rerouted a non-commercial cloned voice.
    pub fallback_applied: bool,
    /// `true` when the resolved cue remains restricted to non-commercial builds.
    pub non_commercial_only: bool,
    /// Optional local mirror WAV asset ID (`None` when rerouted under Commercial mode).
    pub asset_id: Option<String>,
    /// Optional OmniVoice design prompt active for commercial-safe synthesis.
    pub effective_design_prompt: Option<String>,
}

/// Bevy `Resource` holding the deterministic local [`CardArtDatabaseCache`].
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct CardArtDatabaseCacheRes {
    /// Local card-art cache index, printing overrides, and style preference.
    pub cache: CardArtDatabaseCache,
}

impl CardArtDatabaseCacheRes {
    /// Updates the active card-art style preference without restarting.
    pub fn set_style_preference(&mut self, style: CardArtStylePreference) {
        self.cache.active_style = style;
    }

    /// Returns the active runtime [`CardArtSourceMode`].
    #[must_use]
    pub const fn source_mode(&self) -> CardArtSourceMode {
        self.cache.active_source_mode()
    }

    /// Hot-swaps the active runtime [`CardArtSourceMode`] with zero restart.
    pub fn set_source_mode(&mut self, mode: CardArtSourceMode) {
        self.cache.set_source_mode(mode);
    }
}

/// Canonical ECS resource owning the offline pipeline, catalog asset handle, and licensing state.
#[derive(Resource, Debug, Clone)]
pub struct CardArtAudioPipelineResource {
    /// Underlying offline card art, mirror, and audio pipeline.
    pub pipeline: CardAssetPipeline,
    /// Handle to the registered [`CardArtCatalogManifestAsset`] in `Assets<_>`.
    pub catalog_handle: Option<Handle<CardArtCatalogManifestAsset>>,
    /// Master linear volume ratio synced to [`GlobalVolume`].
    pub master_linear_volume: f32,
    /// Ordered history of resolved mirror lookups.
    pub resolved_assets: Vec<ResolvedMirrorAsset>,
    /// Ordered history of resolved voice cues.
    pub resolved_voice_cues: Vec<ResolvedVoiceCue>,
    /// Ordered history of compiled card asset bundles.
    pub resolved_bundles: Vec<CardAssetBundle>,
    /// Most recent fail-closed mirror or voice licensing error.
    pub last_error: Option<String>,
}

impl Default for CardArtAudioPipelineResource {
    fn default() -> Self {
        Self::new(
            LocalMirrorManifest::sample_offline_catalog(),
            MirrorResolutionMode::FailClosed,
            DistributionProfile::Commercial,
        )
    }
}

impl CardArtAudioPipelineResource {
    /// Constructs a resource initialized with explicit mirror, resolution mode, and profile.
    #[must_use]
    pub fn new(
        mirror: LocalMirrorManifest,
        resolution_mode: MirrorResolutionMode,
        distribution_profile: DistributionProfile,
    ) -> Self {
        Self {
            pipeline: CardAssetPipeline::new(mirror, resolution_mode, distribution_profile),
            catalog_handle: None,
            master_linear_volume: 1.0,
            resolved_assets: Vec::new(),
            resolved_voice_cues: Vec::new(),
            resolved_bundles: Vec::new(),
            last_error: None,
        }
    }

    /// Builds Bevy `0.20.1` [`PlaybackSettings`] matching the current master volume.
    #[must_use]
    pub fn playback_settings(&self) -> PlaybackSettings {
        let vol = if self.master_linear_volume.is_finite() {
            self.master_linear_volume.clamp(0.0, 1.0)
        } else {
            0.0
        };
        PlaybackSettings {
            mode: PlaybackMode::Despawn,
            volume: Volume::Linear(vol),
            spatial: false,
            ..Default::default()
        }
    }

    /// Returns `true` when zero non-commercial cloned voices leaked under `Commercial` mode.
    #[must_use]
    pub fn commercial_gate_clean(&self) -> bool {
        if self.pipeline.distribution_profile != DistributionProfile::Commercial {
            return true;
        }
        self.resolved_voice_cues.iter().all(|cue| {
            let was_clone = cue.requested_engine == VoiceEngine::WikiOggClone;
            if !was_clone && !cue.non_commercial_only {
                return true;
            }
            cue.fallback_applied
                && !cue.non_commercial_only
                && cue.effective_engine == VoiceEngine::CanonicalNarratorFallback
                && cue.effective_voice_id == CANONICAL_NARRATOR_VOICE_ID
                && cue.asset_id.is_none()
        })
    }
}

/// Opt-in Bevy `0.20.1` plugin exposing [`CardAssetPipeline`], a registered
/// [`CardArtCatalogManifestAsset`], and fail-closed `Commercial` voice fallback gating.
#[derive(Debug, Clone, Copy)]
pub struct CardArtAudioPipelineBevyPlugin {
    /// Initial distribution profile (defaults to fail-closed `Commercial`).
    pub initial_profile: DistributionProfile,
    /// Initial mirror resolution policy (defaults to fail-closed `FailClosed`).
    pub initial_resolution_mode: MirrorResolutionMode,
}

impl Default for CardArtAudioPipelineBevyPlugin {
    fn default() -> Self {
        Self {
            initial_profile: DistributionProfile::Commercial,
            initial_resolution_mode: MirrorResolutionMode::FailClosed,
        }
    }
}

impl CardArtAudioPipelineBevyPlugin {
    /// Constructs a plugin with explicit initial profile and mirror resolution policy.
    #[must_use]
    pub const fn with_policy(
        initial_profile: DistributionProfile,
        initial_resolution_mode: MirrorResolutionMode,
    ) -> Self {
        Self {
            initial_profile,
            initial_resolution_mode,
        }
    }
}

impl Plugin for CardArtAudioPipelineBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<CardArtDatabaseCacheRes>() {
            app.init_resource::<CardArtDatabaseCacheRes>();
        }
        if !app
            .world()
            .contains_resource::<CardArtAudioPipelineResource>()
        {
            app.insert_resource(CardArtAudioPipelineResource::new(
                LocalMirrorManifest::sample_offline_catalog(),
                self.initial_resolution_mode,
                self.initial_profile,
            ));
        }

        ensure_asset_and_audio_plugins(app);
        let handle = register_catalog_manifest_asset(app);
        app.world_mut()
            .resource_mut::<CardArtAudioPipelineResource>()
            .catalog_handle = Some(handle);

        app.add_message::<CardArtProfileCommand>()
            .add_message::<CardArtSourceModeCommand>()
            .add_message::<CardArtAudioVolumeCommand>()
            .add_message::<CardArtMirrorResolveCommand>()
            .add_message::<CardArtAudioVoiceCommand>()
            .configure_sets(
                Update,
                (
                    CardArtAudioSystemSet::ApplyCommands
                        .before(CardArtAudioSystemSet::ResolveAssetsAndVoice),
                    CardArtAudioSystemSet::ResolveAssetsAndVoice
                        .before(CardArtAudioSystemSet::SyncAudio),
                ),
            )
            .add_systems(
                Update,
                (
                    apply_profile_commands,
                    apply_source_mode_commands,
                    apply_volume_commands,
                )
                    .chain()
                    .in_set(CardArtAudioSystemSet::ApplyCommands),
            )
            .add_systems(
                Update,
                (apply_mirror_resolve_commands, apply_voice_commands)
                    .in_set(CardArtAudioSystemSet::ResolveAssetsAndVoice),
            )
            .add_systems(
                Update,
                sync_global_volume.in_set(CardArtAudioSystemSet::SyncAudio),
            );
    }
}

fn ensure_asset_and_audio_plugins(app: &mut App) {
    if !app.is_plugin_added::<AssetPlugin>() && app.is_plugin_added::<TaskPoolPlugin>() {
        app.add_plugins(AssetPlugin::default());
    }
    if app.is_plugin_added::<AssetPlugin>() {
        app.init_asset::<CardArtCatalogManifestAsset>();
        if !app.is_plugin_added::<AudioPlugin>() {
            app.add_plugins(AudioPlugin::default());
        }
    } else {
        app.init_resource::<Assets<CardArtCatalogManifestAsset>>();
        if !app.world().contains_resource::<GlobalVolume>() {
            app.insert_resource(GlobalVolume::default());
        }
    }
}

fn register_catalog_manifest_asset(app: &mut App) -> Handle<CardArtCatalogManifestAsset> {
    let manifest_asset = {
        let res = app.world().resource::<CardArtAudioPipelineResource>();
        CardArtCatalogManifestAsset::from_mirror(
            res.pipeline.mirror.clone(),
            res.pipeline.lfs_size_threshold_bytes,
            res.pipeline.distribution_profile,
        )
    };
    app.world_mut()
        .resource_mut::<Assets<CardArtCatalogManifestAsset>>()
        .add(manifest_asset)
}

fn apply_profile_commands(
    mut commands: MessageReader<CardArtProfileCommand>,
    mut res: ResMut<CardArtAudioPipelineResource>,
    mut assets: ResMut<Assets<CardArtCatalogManifestAsset>>,
) {
    for cmd in commands.read() {
        res.pipeline.distribution_profile = cmd.profile;
        if let Some(mode) = cmd.resolution_mode {
            res.pipeline.resolution_mode = mode;
        }
        if let Some(handle) = res.catalog_handle.as_ref()
            && let Some(mut asset) = assets.get_mut(handle)
        {
            asset.distribution_profile = cmd.profile;
        }
    }
}

fn apply_source_mode_commands(
    mut commands: MessageReader<CardArtSourceModeCommand>,
    mut cache_res: ResMut<CardArtDatabaseCacheRes>,
) {
    for cmd in commands.read() {
        cache_res.set_source_mode(cmd.mode);
    }
}

fn apply_volume_commands(
    mut commands: MessageReader<CardArtAudioVolumeCommand>,
    mut res: ResMut<CardArtAudioPipelineResource>,
) {
    for cmd in commands.read() {
        if cmd.master_linear_volume.is_finite() {
            res.master_linear_volume = cmd.master_linear_volume.clamp(0.0, 1.0);
        }
    }
}

fn scrub_ascii_diag(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii() && (0x20..=0x7e).contains(&(c as u8)) {
                c
            } else {
                '?'
            }
        })
        .collect()
}

fn apply_mirror_resolve_commands(
    mut commands: MessageReader<CardArtMirrorResolveCommand>,
    mut res: ResMut<CardArtAudioPipelineResource>,
) {
    for cmd in commands.read() {
        match res.pipeline.mirror.resolve(
            &cmd.asset_id,
            cmd.kind,
            cmd.expected_sha256.as_deref(),
            res.pipeline.resolution_mode,
            None,
        ) {
            Ok(resolved) => {
                res.resolved_assets.push(resolved);
                res.last_error = None;
            }
            Err(err) => {
                res.last_error = Some(scrub_ascii_diag(&err.to_string()));
            }
        }
    }
}

fn apply_voice_commands(
    mut commands: MessageReader<CardArtAudioVoiceCommand>,
    mut res: ResMut<CardArtAudioPipelineResource>,
    mut ecs_commands: Commands,
) {
    let profile = res.pipeline.distribution_profile;
    let settings = res.playback_settings();
    for cmd in commands.read() {
        match route_voice_cue(cmd.request.clone(), &cmd.spec, profile) {
            Ok(cue) => {
                ecs_commands.spawn((
                    CardArtAudioVoiceEmission {
                        cue_id: cue.cue_id.clone(),
                        speaker_id: cue.speaker_id.clone(),
                        effective_engine: cue.effective_engine,
                        effective_voice_id: cue.effective_voice_id.clone(),
                        fallback_applied: cue.fallback_applied,
                        non_commercial_only: cue.non_commercial_only,
                        asset_id: cue.asset_id.clone(),
                        effective_design_prompt: cue.effective_design_prompt.clone(),
                    },
                    settings,
                ));
                res.resolved_voice_cues.push(cue);
                res.last_error = None;
            }
            Err(err) => {
                res.last_error = Some(scrub_ascii_diag(&err.to_string()));
            }
        }
    }
}

fn sync_global_volume(
    res: ResMut<CardArtAudioPipelineResource>,
    global_volume: Option<ResMut<GlobalVolume>>,
) {
    if let Some(mut gvol) = global_volume {
        let vol = if res.master_linear_volume.is_finite() {
            res.master_linear_volume.clamp(0.0, 1.0)
        } else {
            0.0
        };
        gvol.volume = Volume::Linear(vol);
    }
}
