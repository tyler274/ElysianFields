//! Pure-Rust offline card art, HOYO-MiX OST phase-transition, voice-cue,
//! anisotropic foil & sheer/fishnet hosiery material, and Git-LFS pointer manifest pipeline.

#![forbid(unsafe_code)]

pub mod archetype_map;
pub mod audio;
#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod card_art_cache;
pub mod error;
pub mod lfs;
pub mod material;
pub mod mirror;
pub mod mirror_commercial_gate;

pub use archetype_map::{
    ARCHETYPE_ART_MAP_SCHEMA_VERSION, ArchetypeArtEntry, ArchetypeArtMap, ArchetypeArtRecord,
};
pub use audio::{
    AudioCueBundle, AudioTriggerKind, BossPhaseCrossfadeSpec, CANONICAL_NARRATOR_LABEL,
    CANONICAL_NARRATOR_VOICE_ID, DistributionProfile, ResolvedVoiceCue, StemBus, StemCrossfade,
    StemLayer, VoiceCueRequest, VoiceEngine, VoiceLicenseSpec, build_boss_phase_crossfade,
    canonical_belobog_cocolia_bundle, route_voice_cue,
};
#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    CardArtAudioPipelineBevyPlugin, CardArtAudioPipelineResource, CardArtAudioSystemSet,
    CardArtAudioVoiceCommand, CardArtAudioVoiceEmission, CardArtAudioVolumeCommand,
    CardArtCatalogManifestAsset, CardArtDatabaseCacheRes, CardArtMirrorResolveCommand,
    CardArtProfileCommand, CardArtSourceModeCommand,
};
pub use card_art_cache::{
    ArtHydrationSource, ArtOrigin, CARD_ART_CACHE_SCHEMA_VERSION, CardArtCacheCoverageSummary,
    CardArtCacheEntry, CardArtCacheKey, CardArtCommercialBlocker, CardArtCommercialGateReport,
    CardArtDatabaseCache, CardArtDownloadPlan, CardArtDownloadPlanItem, CardArtResolution,
    CardArtResolutionOutcome, CardArtSourceMode, CardArtStylePreference,
    MIN_CARD_ART_DOWNLOAD_RATE_LIMIT_MS, MissingArtRequest, normalize_card_name,
};
pub use error::AssetPipelineError;
pub use lfs::{
    GIT_LFS_MANIFEST_SCHEMA_VERSION, GIT_LFS_POINTER_VERSION, GitLfsManifest, GitLfsPack,
    GitLfsPointer, generate_git_lfs_manifest,
};
pub use material::{
    AnisotropicFoilParams, CardFrameDescriptor, CardMaterialInput, CardMaterialRecipe,
    FoilTreatment, FrameKind, HosieryShaderBinding, HosieryStyle, HsrPath, ManaColor,
    build_card_material_recipe, resolve_foil_params, resolve_frame_descriptor,
    resolve_hosiery_binding,
};
pub use mirror::{
    AssetKind, LicenseTag, LocalMirrorManifest, MIRROR_SCHEMA_VERSION, MirrorAssetEntry,
    MirrorResolutionMode, ProceduralPlaceholder, ResolvedMirrorAsset, build_procedural_placeholder,
    sha256_hex, validate_relative_path, validate_sha256_hex,
};
pub use mirror_commercial_gate::{
    COMMERCIAL_ART_FALLBACK_ID, MIRROR_COMMERCIAL_GATE_KANI_HARNESS_COUNT, MirrorGateAssetInput,
    MirrorGateDecision, MirrorGateOutcome, check_mirror_gate_pure, verify_and_gate_mirror_asset,
};
use serde::{Deserialize, Serialize};

/// Resolved card bundle uniting mirror lookup, material recipe, audio cues, and LFS manifest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CardAssetBundle {
    /// Card identifier.
    pub card_id: String,
    /// Resolved main art CG (or procedural placeholder).
    pub art_resolution: ResolvedMirrorAsset,
    /// Resolved portrait (or procedural placeholder).
    pub portrait_resolution: ResolvedMirrorAsset,
    /// Resolved card frame, anisotropic foil, and hosiery material recipe.
    pub material_recipe: CardMaterialRecipe,
    /// Encounter audio cue bundle (OST phase transitions + voice cues).
    pub audio_bundle: AudioCueBundle,
    /// Deterministic Git-LFS pointer and pack manifest.
    pub lfs_manifest: GitLfsManifest,
}

/// Top-level offline orchestrator binding mirror policy and voice distribution profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardAssetPipeline {
    /// Content-addressed local mirror manifest.
    pub mirror: LocalMirrorManifest,
    /// Resolution policy when an asset is missing offline.
    pub resolution_mode: MirrorResolutionMode,
    /// Voice licensing distribution gate (`Commercial` vs `NonCommercial`).
    pub distribution_profile: DistributionProfile,
    /// Byte threshold for Git-LFS pointer tracking.
    pub lfs_size_threshold_bytes: u64,
}

impl CardAssetPipeline {
    /// Constructs a new pipeline instance.
    #[must_use]
    pub const fn new(
        mirror: LocalMirrorManifest,
        resolution_mode: MirrorResolutionMode,
        distribution_profile: DistributionProfile,
    ) -> Self {
        Self {
            mirror,
            resolution_mode,
            distribution_profile,
            lfs_size_threshold_bytes: 1_024,
        }
    }

    /// Resolves art, portrait, material recipe, audio cues, and LFS manifest for a card.
    pub fn build_card_bundle(
        &self,
        material_input: CardMaterialInput,
        audio_bundle: AudioCueBundle,
    ) -> Result<CardAssetBundle, AssetPipelineError> {
        let art_resolution = self.mirror.resolve(
            &material_input.art_asset_id,
            AssetKind::CardArtCg,
            None,
            self.resolution_mode,
            None,
        )?;
        let portrait_resolution = self.mirror.resolve(
            &material_input.portrait_asset_id,
            AssetKind::CharacterPortrait,
            None,
            self.resolution_mode,
            None,
        )?;
        let card_id = material_input.card_id.clone();
        let material_recipe = build_card_material_recipe(material_input);
        let lfs_manifest = generate_git_lfs_manifest(&self.mirror, self.lfs_size_threshold_bytes);

        Ok(CardAssetBundle {
            card_id,
            art_resolution,
            portrait_resolution,
            material_recipe,
            audio_bundle,
            lfs_manifest,
        })
    }
}

/// Deterministic summary snapshot returned by [`showcase_card_art_audio_pipeline`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CardArtAudioShowcase {
    /// Number of mirrored offline entries in the sample catalog.
    pub mirror_entry_count: usize,
    /// Number of distinct SHA-256 digests in the sample catalog.
    pub unique_digest_count: usize,
    /// Sample card material recipes exercising HSR Path foil and sheer/fishnet hosiery bindings.
    pub material_recipes: Vec<CardMaterialRecipe>,
    /// Belobog Cocolia audio bundle built under `NonCommercial`.
    pub non_commercial_audio: AudioCueBundle,
    /// Belobog Cocolia audio bundle built under `Commercial` (cloned voices rerouted to fallback).
    pub commercial_audio: AudioCueBundle,
    /// Deterministic Git-LFS pointer and pack manifest summary.
    pub lfs_manifest: GitLfsManifest,
    /// Count of assets that fell back procedurally during the preview lookup.
    pub fallback_preview_count: usize,
}

/// Runs a deterministic offline showcase exercising mirror resolution, WUBRG/Path foil &
/// hosiery material recipes, Belobog Cocolia Phase 1 -> Phase 2 Wildfire vocal drop,
/// `Commercial` vs `NonCommercial` voice licensing gates, and Git-LFS manifest generation.
#[must_use]
pub fn showcase_card_art_audio_pipeline() -> CardArtAudioShowcase {
    let mirror = LocalMirrorManifest::sample_offline_catalog();
    let mirror_entry_count = mirror.entries.len();
    let unique_digest_count = mirror.unique_digest_count();

    let stelle_recipe = build_card_material_recipe(CardMaterialInput {
        card_id: "hsr.stelle.preservation_lance".to_owned(),
        card_name: "Stelle, Lance of Preservation".to_owned(),
        frame_kind: FrameKind::HsrPath(HsrPath::Preservation),
        foil_treatment: FoilTreatment::AnisotropicHolographic,
        hosiery_style: HosieryStyle::SheerBlack20D,
        art_asset_id: "art.astral.stelle.preservation".to_owned(),
        portrait_asset_id: "portrait.stelle.deadpan".to_owned(),
        emissive_pulse_hz: 0.75,
    });

    let cocolia_recipe = build_card_material_recipe(CardMaterialInput {
        card_id: "hsr.cocolia.mother_of_deception".to_owned(),
        card_name: "Cocolia, Mother of Deception".to_owned(),
        frame_kind: FrameKind::Multicolor(vec![
            ManaColor::White,
            ManaColor::Blue,
            ManaColor::Black,
        ]),
        foil_treatment: FoilTreatment::PathPrismatic,
        hosiery_style: HosieryStyle::FishnetMicro,
        art_asset_id: "art.belobog.cocolia.phase2".to_owned(),
        portrait_asset_id: "portrait.cocolia.mother_of_deception".to_owned(),
        emissive_pulse_hz: 1.25,
    });

    let non_commercial_audio = canonical_belobog_cocolia_bundle(DistributionProfile::NonCommercial)
        .expect("canonical Belobog non-commercial bundle is valid");
    let commercial_audio = canonical_belobog_cocolia_bundle(DistributionProfile::Commercial)
        .expect("canonical Belobog commercial bundle falls back cleanly");

    let missing_preview = mirror
        .resolve(
            "art.missing.preview_card",
            AssetKind::CardArtCg,
            None,
            MirrorResolutionMode::ProceduralFallback,
            None,
        )
        .expect("procedural fallback resolves missing asset");
    let fallback_preview_count = usize::from(matches!(
        missing_preview,
        ResolvedMirrorAsset::Fallback { .. }
    ));

    let lfs_manifest = generate_git_lfs_manifest(&mirror, 1_024);

    CardArtAudioShowcase {
        mirror_entry_count,
        unique_digest_count,
        material_recipes: vec![stelle_recipe, cocolia_recipe],
        non_commercial_audio,
        commercial_audio,
        lfs_manifest,
        fallback_preview_count,
    }
}
