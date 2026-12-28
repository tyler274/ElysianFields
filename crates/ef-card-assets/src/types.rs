//! Core input types, build configuration, and deterministic ID sanitization helpers.

use ef_asset_pipeline::DistributionProfile;
use ef_cloth_hair_sim::HosieryPreset;
use ef_hsr_sets::{CardRole, HsrCardSpec};
use ef_vfx_summon::{LinearColorRgba, element_palette, path_palette};
use serde::{Deserialize, Serialize};

use crate::error::CardAssetError;

/// 3D summon proxy category generated for a card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SummonProxyKind {
    /// Slab-only physical card mesh without a separate humanoid rig.
    SlabOnly,
    /// Skinned 5-bone humanoid hologram avatar proxy.
    HumanoidHologram,
    /// Skinned 5-bone boss encounter avatar proxy.
    BossAvatar,
    /// Curio, relic, or equipment prop proxy bound to a slab.
    RelicProp,
    /// Abstract dreamscape/location/event VFX anchor paired with a slab.
    DreamscapeVfx,
}

impl SummonProxyKind {
    /// Returns `true` when this proxy kind emits a skinned VRM humanoid summon rig.
    #[must_use]
    pub const fn requires_humanoid_rig(self) -> bool {
        matches!(self, Self::HumanoidHologram | Self::BossAvatar)
    }

    /// Stable snake_case label for manifests and sidecars.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SlabOnly => "slab_only",
            Self::HumanoidHologram => "humanoid_hologram",
            Self::BossAvatar => "boss_avatar",
            Self::RelicProp => "relic_prop",
            Self::DreamscapeVfx => "dreamscape_vfx",
        }
    }
}

/// Synthesized one-shot audio cue category emitted for a card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardAudioCueKind {
    /// Played when a permanent enters the battlefield.
    EnterBattlefield,
    /// Played when a Weakness Break triggers.
    WeaknessBreak,
    /// Played when a signature Ultimate activates.
    Ultimate,
    /// Played on a multi-phase boss encounter transition.
    BossPhase,
}

impl CardAudioCueKind {
    /// Canonical list of all four cue kinds.
    pub const ALL: [Self; 4] = [
        Self::EnterBattlefield,
        Self::WeaknessBreak,
        Self::Ultimate,
        Self::BossPhase,
    ];

    /// Stable snake_case label used for stem IDs and file suffixes.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::EnterBattlefield => "enter_battlefield",
            Self::WeaknessBreak => "weakness_break",
            Self::Ultimate => "ultimate",
            Self::BossPhase => "boss_phase",
        }
    }
}

/// Generic card asset input bridging any [`HsrCardSpec`] into the headless generator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardAssetInput {
    /// Source HSR card specification.
    pub spec: HsrCardSpec,
    /// Printed collector number (e.g. `"HSS-001"`).
    pub collector_number: String,
    /// Primary sRGB palette accent (`[R, G, B]`).
    pub palette_rgb: [u8; 3],
    /// Optional back-face card name for double-faced cards.
    pub back_face_name: Option<String>,
    /// 3D summon proxy category.
    pub summon_kind: SummonProxyKind,
    /// Optional `ef-cloth-hair-sim` hosiery preset key attached to the material sidecar.
    pub hosiery_preset_key: Option<String>,
    /// `ef-vfx-summon` preset binding key.
    pub vfx_preset_key: String,
    /// Audio synthesis profile identifier.
    pub audio_sfx_profile: String,
    /// Optional voice-line cue stem ID.
    pub voice_cue_id: Option<String>,
    /// `true` when `voice_cue_id` uses a cloned reference voice subject to commercial gating.
    pub cloned_voice: bool,
    /// Optional non-cloned fallback voice stem ID clearing commercial distribution.
    pub fallback_voice_id: Option<String>,
    /// Optional OST music bed stem ID linked to this card.
    pub ost_stem_id: Option<String>,
}

impl CardAssetInput {
    /// Builds a deterministic [`CardAssetInput`] from any [`HsrCardSpec`] and 1-based/0-based index.
    #[must_use]
    pub fn from_hsr_spec(spec: &HsrCardSpec, index: usize) -> Self {
        let collector_number = format!("{}-{:03}", spec.set.as_code(), index.saturating_add(1));
        let path_color = path_palette(spec.path);
        let blended = match spec.element {
            Some(element) => {
                let elem_color = element_palette(element);
                LinearColorRgba::new(
                    0.55 * path_color.r + 0.45 * elem_color.r,
                    0.55 * path_color.g + 0.45 * elem_color.g,
                    0.55 * path_color.b + 0.45 * elem_color.b,
                    1.0,
                )
            }
            None => path_color,
        };
        let palette_rgb = linear_hdr_to_srgb_u8(blended);

        let summon_kind = match spec.role {
            CardRole::Trailblazer | CardRole::Companion => SummonProxyKind::HumanoidHologram,
            CardRole::Boss => SummonProxyKind::BossAvatar,
            CardRole::Relic => SummonProxyKind::RelicProp,
            CardRole::Location | CardRole::Event => SummonProxyKind::DreamscapeVfx,
            CardRole::Support => SummonProxyKind::SlabOnly,
        };

        let hosiery_preset_key = match spec.role {
            CardRole::Trailblazer => Some("denier_15_sheer_silk".to_owned()),
            CardRole::Companion if index.is_multiple_of(2) => {
                Some("denier_40_semi_opaque".to_owned())
            }
            CardRole::Companion => Some("lace_garter_trim".to_owned()),
            _ => None,
        };

        let vfx_preset_key = match spec.element {
            Some(el) => format!(
                "{}_{}",
                spec.path.label().to_ascii_lowercase(),
                el.label().to_ascii_lowercase()
            ),
            None => spec.path.label().to_ascii_lowercase(),
        };

        let audio_sfx_profile = format!(
            "{}_{}",
            spec.set.as_code().to_ascii_lowercase(),
            spec.path.label().to_ascii_lowercase()
        );

        let ost_stem_id = spec
            .boss_saga
            .as_ref()
            .and_then(|saga| saga.phases.first())
            .map(|phase| phase.music_track_id.clone());

        Self {
            spec: spec.clone(),
            collector_number,
            palette_rgb,
            back_face_name: None,
            summon_kind,
            hosiery_preset_key,
            vfx_preset_key,
            audio_sfx_profile,
            voice_cue_id: None,
            cloned_voice: false,
            fallback_voice_id: None,
            ost_stem_id,
        }
    }
}

/// Configuration controlling resolution, audio format, licensing gate, and optional outputs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardAssetBuildConfig {
    /// Width of generated card thumbnail PNGs in pixels.
    pub thumb_width: u32,
    /// Height of generated card thumbnail PNGs in pixels.
    pub thumb_height: u32,
    /// Maximum width/height allowed for the packed PoT atlas.
    pub max_atlas_dim: u32,
    /// Sample rate in Hz for synthesized PCM WAV cues.
    pub audio_sample_rate_hz: u32,
    /// Duration of each synthesized SFX cue in milliseconds.
    pub sfx_duration_ms: u32,
    /// Licensing profile enforced by `ef_asset_pipeline::validate_audio_graph`.
    pub distribution_profile: DistributionProfile,
    /// Emit procedural foil shimmer mask PNGs when `true`.
    pub write_foil_maps: bool,
    /// Emit 5-bone skinned humanoid summon proxy GLBs when `true`.
    pub write_summon_rigs: bool,
}

impl Default for CardAssetBuildConfig {
    fn default() -> Self {
        Self {
            thumb_width: 64,
            thumb_height: 90,
            max_atlas_dim: 2048,
            audio_sample_rate_hz: 24_000,
            sfx_duration_ms: 250,
            distribution_profile: DistributionProfile::NonCommercial,
            write_foil_maps: true,
            write_summon_rigs: true,
        }
    }
}

/// Hard upper bound on generated card image dimensions in pixels.
pub const MAX_CARD_IMAGE_DIM: u32 = 4_096;
/// Hard upper bound on synthesized audio sample rate in Hz.
pub const MAX_AUDIO_SAMPLE_RATE_HZ: u32 = 192_000;
/// Hard upper bound on synthesized SFX cue duration in milliseconds.
pub const MAX_SFX_DURATION_MS: u32 = 30_000;

impl CardAssetBuildConfig {
    /// Validates all numeric bounds before starting generation.
    pub fn validate(&self) -> Result<(), CardAssetError> {
        if self.thumb_width == 0
            || self.thumb_height == 0
            || self.thumb_width > MAX_CARD_IMAGE_DIM
            || self.thumb_height > MAX_CARD_IMAGE_DIM
        {
            return Err(CardAssetError::InvalidConfig {
                reason: format!("thumb_width and thumb_height must be in 1..={MAX_CARD_IMAGE_DIM}"),
            });
        }
        if self.max_atlas_dim == 0 || !self.max_atlas_dim.is_power_of_two() {
            return Err(CardAssetError::InvalidConfig {
                reason: format!(
                    "max_atlas_dim ({}) must be a positive power of two",
                    self.max_atlas_dim
                ),
            });
        }
        if self.audio_sample_rate_hz == 0 || self.audio_sample_rate_hz > MAX_AUDIO_SAMPLE_RATE_HZ {
            return Err(CardAssetError::InvalidConfig {
                reason: format!("audio_sample_rate_hz must be in 1..={MAX_AUDIO_SAMPLE_RATE_HZ}"),
            });
        }
        if self.sfx_duration_ms == 0 || self.sfx_duration_ms > MAX_SFX_DURATION_MS {
            return Err(CardAssetError::InvalidConfig {
                reason: format!("sfx_duration_ms must be in 1..={MAX_SFX_DURATION_MS}"),
            });
        }
        Ok(())
    }
}

/// Sanitizes any identifier into lowercase `[a-z0-9_-]` suitable for safe filenames.
#[must_use]
pub fn sanitize_card_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_dash = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if ch == '_' {
            out.push('_');
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches(|c| c == '-' || c == '_');
    if trimmed.is_empty() {
        "card".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Resolves a canonical snake_case preset key to an [`ef_cloth_hair_sim::HosieryPreset`].
#[must_use]
pub fn resolve_hosiery_preset(key: &str) -> Option<HosieryPreset> {
    match key.trim().to_ascii_lowercase().as_str() {
        "denier_5_ultra_sheer" => Some(HosieryPreset::Denier5UltraSheer),
        "denier_15_sheer_silk" => Some(HosieryPreset::Denier15SheerSilk),
        "denier_40_semi_opaque" => Some(HosieryPreset::Denier40SemiOpaque),
        "denier_80_matte_tights" => Some(HosieryPreset::Denier80MatteTights),
        "fishnet_fine" => Some(HosieryPreset::FishnetFine),
        "fishnet_wide" => Some(HosieryPreset::FishnetWide),
        "lace_garter_trim" => Some(HosieryPreset::LaceGarterTrim),
        _ => None,
    }
}

/// Canonical 64-bit FNV-1a helpers re-exported from `ef-core`.
pub use ef_core::digest::{FNV1A_OFFSET_BASIS_64 as FNV_OFFSET_BASIS, fnv1a_64};

/// Reinhard-tonemaps an HDR linear RGBA color into sRGB `[u8; 3]`.
#[must_use]
fn linear_hdr_to_srgb_u8(color: LinearColorRgba) -> [u8; 3] {
    let map = |v: f32| -> u8 {
        let safe = if v.is_finite() { v.max(0.0) } else { 0.0 };
        let mapped = safe / (1.0 + safe * 0.55);
        let srgb = if mapped <= 0.003_130_8 {
            mapped * 12.92
        } else {
            1.055 * mapped.powf(1.0 / 2.4) - 0.055
        };
        (srgb.clamp(0.0, 1.0) * 255.0).round() as u8
    };
    [map(color.r), map(color.g), map(color.b)]
}
