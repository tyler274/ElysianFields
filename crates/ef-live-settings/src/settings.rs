//! Versioned zero-restart settings schema, hot-reload classification, and
//! checksummed JSON persistence.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Current schema version for [`GameSettingsV1`].
pub const SETTINGS_SCHEMA_VERSION: u32 = 1;

/// Minimum allowed display render scale multiplier.
pub const MIN_RENDER_SCALE: f32 = 0.5;
/// Maximum allowed display render scale multiplier.
pub const MAX_RENDER_SCALE: f32 = 2.0;

/// Minimum allowed display width in physical pixels.
pub const MIN_DISPLAY_WIDTH: u32 = 640;
/// Maximum allowed display width in physical pixels.
pub const MAX_DISPLAY_WIDTH: u32 = 7680;
/// Minimum allowed display height in physical pixels.
pub const MIN_DISPLAY_HEIGHT: u32 = 360;
/// Maximum allowed display height in physical pixels.
pub const MAX_DISPLAY_HEIGHT: u32 = 4320;

/// Supported target frame rate caps.
pub const VALID_TARGET_FPS: [u32; 5] = [30, 60, 120, 144, 240];

/// Minimum allowed audio gain in decibels.
pub const MIN_VOLUME_DB: f32 = -60.0;
/// Maximum allowed audio gain in decibels.
pub const MAX_VOLUME_DB: f32 = 6.0;

/// Minimum allowed UI font scale multiplier.
pub const MIN_FONT_SCALE: f32 = 0.75;
/// Maximum allowed UI font scale multiplier.
pub const MAX_FONT_SCALE: f32 = 1.75;

/// Minimum allowed local card-art cache budget (MiB).
pub const MIN_CARD_ART_CACHE_MIB: u32 = 32;
/// Maximum allowed local card-art cache budget (MiB).
pub const MAX_CARD_ART_CACHE_MIB: u32 = 8192;

/// Returns all 37 setting keys managed by [`GameSettingsV1`].
#[must_use]
pub fn all_setting_keys() -> &'static [&'static str] {
    &[
        "display.width",
        "display.height",
        "display.present_mode",
        "display.window_mode",
        "display.render_scale",
        "display.target_fps",
        "graphics.preset",
        "graphics.texture_quality",
        "graphics.shadow_quality",
        "graphics.msaa",
        "graphics.upscaler",
        "graphics.upscaler_mode",
        "graphics.ray_tracing_tier",
        "graphics.volumetric_fog",
        "graphics.weather_wetness_quality",
        "graphics.hair_lod",
        "graphics.bloom",
        "graphics.depth_of_field",
        "graphics.motion_blur",
        "audio.listening_mode",
        "audio.raytraced_acoustics",
        "audio.master_db",
        "audio.music_db",
        "audio.sfx_db",
        "audio.voice_db",
        "audio.weather_db",
        "ux.kinetic_menu_style",
        "ux.reduced_motion",
        "ux.deaf_hoh_audio_visualizer",
        "ux.auto_pass_no_legal_moves",
        "ux.decklist_visibility_default",
        "ux.font_scale",
        "card_art.art_style",
        "card_art.preferred_resolution",
        "card_art.prefer_alternate_printings",
        "card_art.cache_max_mib",
        "card_art.auto_fallback_procedural",
    ]
}

/// Typed validation and persistence errors for [`GameSettingsV1`].
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SettingsError {
    /// Envelope JSON could not be parsed.
    #[error("malformed settings envelope JSON: {0}")]
    MalformedEnvelope(String),
    /// Inner payload JSON could not be parsed.
    #[error("malformed settings payload JSON: {0}")]
    MalformedPayload(String),
    /// Schema version is unsupported.
    #[error("unsupported settings schema version {found} (expected {expected})")]
    UnsupportedSchemaVersion {
        /// Version found in the document.
        found: u32,
        /// Version supported by this build.
        expected: u32,
    },
    /// FNV-1a checksum did not match payload bytes.
    #[error("settings checksum mismatch: expected {expected}, computed {actual}")]
    ChecksumMismatch {
        /// Hex checksum recorded in the envelope.
        expected: String,
        /// Hex checksum recomputed from `payload_json`.
        actual: String,
    },
    /// Display resolution fell outside supported bounds.
    #[error("invalid display dimensions {width}x{height} (expected 640..=7680 x 360..=4320)")]
    InvalidDimensions {
        /// Requested width in pixels.
        width: u32,
        /// Requested height in pixels.
        height: u32,
    },
    /// A numeric field was non-finite or outside its valid range.
    #[error("invalid value for {field}: {reason}")]
    InvalidField {
        /// Field path.
        field: &'static str,
        /// Human-readable validation reason.
        reason: String,
    },
    /// `target_fps` was not one of `[30, 60, 120, 144, 240]`.
    #[error("invalid target_fps {0} (expected one of 30, 60, 120, 144, 240)")]
    InvalidTargetFps(u32),
}

/// Top-level category of a setting knob.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SettingCategory {
    /// Resolution, presentation, windowing, render scale, and FPS cap.
    Display,
    /// Shaders, textures, shadows, upscaling, ray tracing, weather, hair, post-FX.
    Graphics,
    /// Spatial audio mode, ray-traced acoustics tier, and mixer gain levels.
    Audio,
    /// Kinetic menu theme, motion/audio accessibility, and tabletop ergonomics.
    Ux,
}

/// How a changed setting is applied while the game remains running.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ApplyMode {
    /// Takes effect on the next frame via uniform/resource mutation.
    HotApply,
    /// Rebuilds or resizes a render/audio pipeline with a seamless single-frame swap.
    SoftReconfigurePipeline,
}

/// Zero-restart application plan emitted for a changed setting field.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SettingChangePlan {
    /// Canonical dotted setting identifier.
    pub key: String,
    /// Functional settings category.
    pub category: SettingCategory,
    /// Live application strategy.
    pub apply_mode: ApplyMode,
    /// Guaranteed `false` for all v1 settings: zero full process restarts.
    pub requires_app_restart: bool,
    /// True when changing this field triggers the 15-second display revert guard.
    pub needs_display_confirm: bool,
    /// Short operator/UI description of the live transition.
    pub summary: String,
}

/// Swapchain presentation mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PresentMode {
    /// Chooses Mailbox/Fifo with vsync based on backend support.
    AutoVsync,
    /// Chooses Immediate/Mailbox without vsync based on backend support.
    AutoNoVsync,
    /// Strict vertical sync queue.
    Fifo,
    /// Low-latency triple-buffered mailbox.
    Mailbox,
}

/// Window presentation mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum WindowMode {
    /// Standard decorated desktop window.
    Windowed,
    /// Borderless fullscreen covering the active monitor.
    BorderlessFullscreen,
    /// Exclusive fullscreen mode.
    Fullscreen,
}

/// Named graphics quality presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum GraphicsPreset {
    /// Minimum GPU footprint for integrated/WebGPU/legacy hardware.
    Low,
    /// Balanced visual fidelity for mobile SoCs and entry GPUs.
    Medium,
    /// Default target fidelity for 6 GB - 8 GB mainstream GPUs.
    High,
    /// High fidelity with hybrid ray tracing and volumetric strands.
    Ultra,
    /// Maximum fidelity with full Solari path tracing.
    Cinematic,
    /// User-modified combination not matching a built-in preset.
    Custom,
}

/// Ordered quality tier used for textures and shadows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum QualityTier {
    /// Minimal resolution / sample budget.
    Low,
    /// Moderate resolution / sample budget.
    Medium,
    /// Standard crisp resolution / sample budget.
    High,
    /// Very high resolution / sample budget.
    Ultra,
    /// Archival / cinematic resolution / sample budget.
    Cinematic,
}

impl QualityTier {
    /// Numeric ordinal `0..=4` useful for monotonic formulas and proofs.
    #[must_use]
    pub const fn level(self) -> u8 {
        match self {
            Self::Low => 0,
            Self::Medium => 1,
            Self::High => 2,
            Self::Ultra => 3,
            Self::Cinematic => 4,
        }
    }
}

/// Multisample anti-aliasing level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum MsaaMode {
    /// MSAA disabled.
    Off,
    /// 2x MSAA.
    Sample2,
    /// 4x MSAA.
    Sample4,
    /// 8x MSAA.
    Sample8,
}

impl MsaaMode {
    /// Hardware sample count.
    #[must_use]
    pub const fn samples(self) -> u32 {
        match self {
            Self::Off => 1,
            Self::Sample2 => 2,
            Self::Sample4 => 4,
            Self::Sample8 => 8,
        }
    }
}

/// Temporal/spatial upscaling backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Upscaler {
    /// Native rendering without an upscaler.
    Off,
    /// Deep Learning Super Sampling backend.
    Dlss,
    /// FidelityFX Super Resolution backend.
    Fsr,
    /// Xe Super Sampling backend.
    Xess,
    /// Spatiotemporal Variance-Guided Filtering reconstruction.
    Svgf,
}

/// Internal render scale mode for active upscalers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum UpscalerMode {
    /// 100% internal resolution with temporal anti-aliasing.
    NativeAA,
    /// ~67% internal resolution per axis.
    Quality,
    /// ~58% internal resolution per axis.
    Balanced,
    /// 50% internal resolution per axis.
    Performance,
    /// ~33% internal resolution per axis.
    UltraPerformance,
}

impl UpscalerMode {
    /// Per-axis internal render scale in basis points (`33..=100`).
    #[must_use]
    pub const fn scale_percent(self) -> u64 {
        match self {
            Self::NativeAA => 100,
            Self::Quality => 67,
            Self::Balanced => 58,
            Self::Performance => 50,
            Self::UltraPerformance => 33,
        }
    }
}

/// Hardware/software ray tracing tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum RayTracingTier {
    /// Rasterized lighting and screen-space reflections only.
    Off,
    /// Hybrid BVH shadows, reflections, and diffuse probes.
    Hybrid,
    /// Full Solari path-traced lighting with ReSTIR reservoirs.
    FullSolariPt,
}

/// Volumetric fog resolution tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum VolumetricFogQuality {
    /// Volumetric fog disabled.
    Off,
    /// Half-resolution froxel grid.
    HalfRes,
    /// Full-resolution froxel grid.
    FullRes,
}

/// Dynamic weather surface wetness shader tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum WeatherWetnessQuality {
    /// Dry shaders only.
    Off,
    /// Simple roughness/albedo darkening wetness.
    Simple,
    /// Full animated rivulets, ripples, and raindrop splashes.
    RivuletsFull,
}

/// Character hair rendering and simulation LOD.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum HairLod {
    /// Low-density hair cards with simplified physics.
    CardsLow,
    /// High-density hair cards with anisotropic highlights.
    CardsHigh,
    /// Volumetric strand rendering with full dynamic simulation.
    VolumetricStrands,
}

/// Spatial audio output configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ListeningMode {
    /// Headphone-first Woodworth ITD/ILD and pinna HRTF spatializer.
    HeadphonesBinaural,
    /// Stereo loudspeaker pan/crossfeed mix.
    SpeakersStereo,
}

/// Ray-traced acoustic simulation quality tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum RaytracedAcousticsTier {
    /// Static occlusion and reverb presets only.
    Off,
    /// Low ray budget (cone occlusion + 4 early taps).
    Low,
    /// Balanced ray budget (multi-wall permeation + 8 early taps).
    Medium,
    /// Full ray budget (portal diffraction + 16 early taps + Eyring RT60).
    Ultra,
}

/// Kinetic menu choreography style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum KineticMenuStyle {
    /// High-contrast cutout typography and razor-fast sweeps.
    PunkCutout,
    /// Painterly serif typography with tilted heroic framing.
    PainterlySerif,
    /// Playful sticker orbit choreography.
    StickerOrbit,
}

/// Default decklist drawer visibility when entering a match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum DecklistVisibility {
    /// Decklist drawer starts collapsed.
    Closed,
    /// Decklist drawer starts expanded.
    Open,
}

/// Display and swapchain settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplaySettings {
    /// Target viewport width in physical pixels.
    pub width: u32,
    /// Target viewport height in physical pixels.
    pub height: u32,
    /// Swapchain presentation mode.
    pub present_mode: PresentMode,
    /// Windowing mode.
    pub window_mode: WindowMode,
    /// Internal render scale multiplier in `[0.5, 2.0]`.
    pub render_scale: f32,
    /// Target frame rate cap (`30 | 60 | 120 | 144 | 240`).
    pub target_fps: u32,
}

impl Default for DisplaySettings {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
            present_mode: PresentMode::AutoVsync,
            window_mode: WindowMode::BorderlessFullscreen,
            render_scale: 1.0,
            target_fps: 60,
        }
    }
}

/// Real-time graphics and post-processing settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphicsSettings {
    /// Named preset tag (or `Custom` when individual knobs diverge).
    pub preset: GraphicsPreset,
    /// Texture streaming mip and residency tier.
    pub texture_quality: QualityTier,
    /// Shadow map atlas resolution and cascade count tier.
    pub shadow_quality: QualityTier,
    /// Multisample anti-aliasing sample count.
    pub msaa: MsaaMode,
    /// Active upscaler/reconstruction backend.
    pub upscaler: Upscaler,
    /// Active upscaler internal scale ratio.
    pub upscaler_mode: UpscalerMode,
    /// Ray tracing tier.
    pub ray_tracing_tier: RayTracingTier,
    /// Volumetric fog grid resolution.
    pub volumetric_fog: VolumetricFogQuality,
    /// Surface weather wetness quality.
    pub weather_wetness_quality: WeatherWetnessQuality,
    /// Hair geometry and simulation LOD.
    pub hair_lod: HairLod,
    /// HDR bloom post-process toggle.
    pub bloom: bool,
    /// Camera depth-of-field toggle.
    pub depth_of_field: bool,
    /// Per-object/camera motion blur toggle.
    pub motion_blur: bool,
}

impl GraphicsSettings {
    /// Builds the exact graphics profile for a named [`GraphicsPreset`].
    /// Passing [`GraphicsPreset::Custom`] returns the `High` baseline tagged `Custom`.
    #[must_use]
    pub const fn for_preset(preset: GraphicsPreset) -> Self {
        match preset {
            GraphicsPreset::Low => Self {
                preset: GraphicsPreset::Low,
                texture_quality: QualityTier::Low,
                shadow_quality: QualityTier::Low,
                msaa: MsaaMode::Off,
                upscaler: Upscaler::Off,
                upscaler_mode: UpscalerMode::Balanced,
                ray_tracing_tier: RayTracingTier::Off,
                volumetric_fog: VolumetricFogQuality::Off,
                weather_wetness_quality: WeatherWetnessQuality::Off,
                hair_lod: HairLod::CardsLow,
                bloom: false,
                depth_of_field: false,
                motion_blur: false,
            },
            GraphicsPreset::Medium => Self {
                preset: GraphicsPreset::Medium,
                texture_quality: QualityTier::Medium,
                shadow_quality: QualityTier::Medium,
                msaa: MsaaMode::Off,
                upscaler: Upscaler::Off,
                upscaler_mode: UpscalerMode::Quality,
                ray_tracing_tier: RayTracingTier::Off,
                volumetric_fog: VolumetricFogQuality::HalfRes,
                weather_wetness_quality: WeatherWetnessQuality::Simple,
                hair_lod: HairLod::CardsHigh,
                bloom: true,
                depth_of_field: false,
                motion_blur: false,
            },
            GraphicsPreset::High => Self {
                preset: GraphicsPreset::High,
                texture_quality: QualityTier::High,
                shadow_quality: QualityTier::High,
                msaa: MsaaMode::Sample2,
                upscaler: Upscaler::Off,
                upscaler_mode: UpscalerMode::Quality,
                ray_tracing_tier: RayTracingTier::Off,
                volumetric_fog: VolumetricFogQuality::HalfRes,
                weather_wetness_quality: WeatherWetnessQuality::Simple,
                hair_lod: HairLod::CardsHigh,
                bloom: true,
                depth_of_field: true,
                motion_blur: false,
            },
            GraphicsPreset::Ultra => Self {
                preset: GraphicsPreset::Ultra,
                texture_quality: QualityTier::Ultra,
                shadow_quality: QualityTier::Ultra,
                msaa: MsaaMode::Sample4,
                upscaler: Upscaler::Off,
                upscaler_mode: UpscalerMode::Quality,
                ray_tracing_tier: RayTracingTier::Hybrid,
                volumetric_fog: VolumetricFogQuality::FullRes,
                weather_wetness_quality: WeatherWetnessQuality::RivuletsFull,
                hair_lod: HairLod::VolumetricStrands,
                bloom: true,
                depth_of_field: true,
                motion_blur: true,
            },
            GraphicsPreset::Cinematic => Self {
                preset: GraphicsPreset::Cinematic,
                texture_quality: QualityTier::Cinematic,
                shadow_quality: QualityTier::Cinematic,
                msaa: MsaaMode::Sample8,
                upscaler: Upscaler::Off,
                upscaler_mode: UpscalerMode::NativeAA,
                ray_tracing_tier: RayTracingTier::FullSolariPt,
                volumetric_fog: VolumetricFogQuality::FullRes,
                weather_wetness_quality: WeatherWetnessQuality::RivuletsFull,
                hair_lod: HairLod::VolumetricStrands,
                bloom: true,
                depth_of_field: true,
                motion_blur: true,
            },
            GraphicsPreset::Custom => {
                let mut base = Self::for_preset(GraphicsPreset::High);
                base.preset = GraphicsPreset::Custom;
                base
            }
        }
    }

    /// Returns the matching built-in preset if all knobs match, else [`GraphicsPreset::Custom`].
    #[must_use]
    pub fn detect_preset(&self) -> GraphicsPreset {
        const BUILTINS: [GraphicsPreset; 5] = [
            GraphicsPreset::Low,
            GraphicsPreset::Medium,
            GraphicsPreset::High,
            GraphicsPreset::Ultra,
            GraphicsPreset::Cinematic,
        ];
        for candidate in BUILTINS {
            let ref_cfg = Self::for_preset(candidate);
            if self.matches_knobs(&ref_cfg) {
                return candidate;
            }
        }
        GraphicsPreset::Custom
    }

    fn matches_knobs(&self, other: &Self) -> bool {
        self.texture_quality == other.texture_quality
            && self.shadow_quality == other.shadow_quality
            && self.msaa == other.msaa
            && self.upscaler == other.upscaler
            && self.upscaler_mode == other.upscaler_mode
            && self.ray_tracing_tier == other.ray_tracing_tier
            && self.volumetric_fog == other.volumetric_fog
            && self.weather_wetness_quality == other.weather_wetness_quality
            && self.hair_lod == other.hair_lod
            && self.bloom == other.bloom
            && self.depth_of_field == other.depth_of_field
            && self.motion_blur == other.motion_blur
    }
}

impl Default for GraphicsSettings {
    fn default() -> Self {
        Self::for_preset(GraphicsPreset::High)
    }
}

/// Spatial audio and mixer gain settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioSettings {
    /// Headphone binaural vs stereo speakers output mode.
    pub listening_mode: ListeningMode,
    /// Ray-traced acoustics simulation tier.
    pub raytraced_acoustics: RaytracedAcousticsTier,
    /// Master bus gain in dB (`-60.0..=6.0`).
    pub master_db: f32,
    /// Music stem gain in dB (`-60.0..=6.0`).
    pub music_db: f32,
    /// Sound effects bus gain in dB (`-60.0..=6.0`).
    pub sfx_db: f32,
    /// Dialogue/voice bus gain in dB (`-60.0..=6.0`).
    pub voice_db: f32,
    /// Ambient weather bus gain in dB (`-60.0..=6.0`).
    pub weather_db: f32,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            listening_mode: ListeningMode::HeadphonesBinaural,
            raytraced_acoustics: RaytracedAcousticsTier::Medium,
            master_db: 0.0,
            music_db: -3.0,
            sfx_db: 0.0,
            voice_db: 0.0,
            weather_db: -6.0,
        }
    }
}

/// UX, menu choreography, and accessibility settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UxSettings {
    /// Kinetic menu transition and typography preset.
    pub kinetic_menu_style: KineticMenuStyle,
    /// Snaps camera sweeps and disables intense motion flashes.
    pub reduced_motion: bool,
    /// Enables directional surface-hit pulses and captions for Deaf/HoH play.
    pub deaf_hoh_audio_visualizer: bool,
    /// Automatically passes priority when no legal moves exist.
    pub auto_pass_no_legal_moves: bool,
    /// Initial visibility of the decklist drawer during matches.
    pub decklist_visibility_default: DecklistVisibility,
    /// UI text scaling multiplier (`0.75..=1.75`).
    pub font_scale: f32,
}

impl Default for UxSettings {
    fn default() -> Self {
        Self {
            kinetic_menu_style: KineticMenuStyle::PainterlySerif,
            reduced_motion: false,
            deaf_hoh_audio_visualizer: false,
            auto_pass_no_legal_moves: true,
            decklist_visibility_default: DecklistVisibility::Closed,
            font_scale: 1.0,
        }
    }
}

/// Card art lookup and rendering style preference (wire-compatible with
/// `ef_card_art_audio_pipeline::CardArtStylePreference`).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum CardArtStylePreference {
    /// Clean-room HSR AI-generated card artwork only.
    HsrGenerated,
    /// Locally cached downloaded reference art (personal local play only).
    CachedReference,
    /// Prefer HSR AI-generated art with cached reference or procedural fallback.
    #[default]
    HybridHsrWithFallback,
    /// Fully offline procedural card artwork.
    ProceduralOffline,
}

impl CardArtStylePreference {
    /// Canonical ordered list of all style preferences.
    pub const ALL: [Self; 4] = [
        Self::HsrGenerated,
        Self::CachedReference,
        Self::HybridHsrWithFallback,
        Self::ProceduralOffline,
    ];

    /// Stable pure-ASCII snake_case slug.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::HsrGenerated => "hsr_generated",
            Self::CachedReference => "cached_reference",
            Self::HybridHsrWithFallback => "hybrid_hsr_with_fallback",
            Self::ProceduralOffline => "procedural_offline",
        }
    }

    /// Short display label for settings UI selectors.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::HsrGenerated => "HSR Generated",
            Self::CachedReference => "Cached Reference",
            Self::HybridHsrWithFallback => "Hybrid",
            Self::ProceduralOffline => "Procedural",
        }
    }
}

/// Preferred cached card art resolution tier (wire-compatible with
/// `ef_card_art_audio_pipeline::CardArtResolution`).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum CardArtResolution {
    /// Compact thumbnail art (`146x204`).
    Small,
    /// Standard tabletop card art (`488x680`).
    #[default]
    Normal,
    /// High-resolution inspector art (`672x936`).
    Large,
    /// Borderless art crop (`626x457`).
    ArtCrop,
}

impl CardArtResolution {
    /// Canonical ordered list of all resolution tiers.
    pub const ALL: [Self; 4] = [Self::Small, Self::Normal, Self::Large, Self::ArtCrop];

    /// Stable pure-ASCII snake_case slug.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::Normal => "normal",
            Self::Large => "large",
            Self::ArtCrop => "art_crop",
        }
    }

    /// Short display label for settings UI selectors.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Small => "Small",
            Self::Normal => "Normal",
            Self::Large => "Large",
            Self::ArtCrop => "Art Crop",
        }
    }
}

/// Zero-restart local card-art cache and style preference settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CardArtSettings {
    /// Active card-art style preference.
    pub art_style: CardArtStylePreference,
    /// Preferred cached image resolution tier.
    pub preferred_resolution: CardArtResolution,
    /// Prefer alternate/showcase printings when cached locally.
    pub prefer_alternate_printings: bool,
    /// Local card-art cache disk/residency budget cap in MiB (`32..=8192`).
    pub cache_max_mib: u32,
    /// Automatically fall back to procedural rendering when cached art is missing.
    pub auto_fallback_procedural: bool,
}

impl Default for CardArtSettings {
    fn default() -> Self {
        Self {
            art_style: CardArtStylePreference::HybridHsrWithFallback,
            preferred_resolution: CardArtResolution::Normal,
            prefer_alternate_printings: false,
            cache_max_mib: 512,
            auto_fallback_procedural: true,
        }
    }
}

/// Complete schema-versioned zero-restart game settings payload (`v1`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameSettingsV1 {
    /// Schema revision identifier (`SETTINGS_SCHEMA_VERSION == 1`).
    pub schema_version: u32,
    /// Display and swapchain knobs.
    pub display: DisplaySettings,
    /// Graphics quality and post-FX knobs.
    pub graphics: GraphicsSettings,
    /// Spatial audio and mixer gain knobs.
    pub audio: AudioSettings,
    /// UX and accessibility knobs.
    pub ux: UxSettings,
    /// Local card-art cache and style knobs (defaulted for backward compatibility).
    #[serde(default)]
    pub card_art: CardArtSettings,
}

impl Default for GameSettingsV1 {
    fn default() -> Self {
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            display: DisplaySettings::default(),
            graphics: GraphicsSettings::default(),
            audio: AudioSettings::default(),
            ux: UxSettings::default(),
            card_art: CardArtSettings::default(),
        }
    }
}

impl GameSettingsV1 {
    /// Constructs default v1 settings tuned to a named graphics preset.
    #[must_use]
    pub fn from_preset(preset: GraphicsPreset) -> Self {
        let mut settings = Self::default();
        settings.apply_preset(preset);
        settings
    }

    /// Applies a named graphics preset and scales acoustic tier sensibly.
    /// Passing [`GraphicsPreset::Custom`] updates only the preset tag.
    pub fn apply_preset(&mut self, preset: GraphicsPreset) {
        if preset == GraphicsPreset::Custom {
            self.graphics.preset = GraphicsPreset::Custom;
            return;
        }
        self.graphics = GraphicsSettings::for_preset(preset);
        self.audio.raytraced_acoustics = match preset {
            GraphicsPreset::Low => RaytracedAcousticsTier::Off,
            GraphicsPreset::Medium => RaytracedAcousticsTier::Low,
            GraphicsPreset::High => RaytracedAcousticsTier::Medium,
            GraphicsPreset::Ultra | GraphicsPreset::Cinematic => RaytracedAcousticsTier::Ultra,
            GraphicsPreset::Custom => self.audio.raytraced_acoustics,
        };
    }

    /// Clamps and sanitizes all numeric fields into valid ranges without failing.
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        self.schema_version = SETTINGS_SCHEMA_VERSION;
        self.display.width = self
            .display
            .width
            .clamp(MIN_DISPLAY_WIDTH, MAX_DISPLAY_WIDTH);
        self.display.height = self
            .display
            .height
            .clamp(MIN_DISPLAY_HEIGHT, MAX_DISPLAY_HEIGHT);
        self.display.render_scale = clamp_finite(
            self.display.render_scale,
            MIN_RENDER_SCALE,
            MAX_RENDER_SCALE,
            1.0,
        );
        self.display.target_fps = snap_target_fps(self.display.target_fps);
        self.audio.master_db =
            clamp_finite(self.audio.master_db, MIN_VOLUME_DB, MAX_VOLUME_DB, 0.0);
        self.audio.music_db = clamp_finite(self.audio.music_db, MIN_VOLUME_DB, MAX_VOLUME_DB, -3.0);
        self.audio.sfx_db = clamp_finite(self.audio.sfx_db, MIN_VOLUME_DB, MAX_VOLUME_DB, 0.0);
        self.audio.voice_db = clamp_finite(self.audio.voice_db, MIN_VOLUME_DB, MAX_VOLUME_DB, 0.0);
        self.audio.weather_db =
            clamp_finite(self.audio.weather_db, MIN_VOLUME_DB, MAX_VOLUME_DB, -6.0);
        self.ux.font_scale = clamp_finite(self.ux.font_scale, MIN_FONT_SCALE, MAX_FONT_SCALE, 1.0);
        self.card_art.cache_max_mib = self
            .card_art
            .cache_max_mib
            .clamp(MIN_CARD_ART_CACHE_MIB, MAX_CARD_ART_CACHE_MIB);
        self
    }

    /// Validates schema version, numeric finiteness, ranges, and target FPS cap.
    pub fn validate(&self) -> Result<(), SettingsError> {
        if self.schema_version != SETTINGS_SCHEMA_VERSION {
            return Err(SettingsError::UnsupportedSchemaVersion {
                found: self.schema_version,
                expected: SETTINGS_SCHEMA_VERSION,
            });
        }
        if !(MIN_DISPLAY_WIDTH..=MAX_DISPLAY_WIDTH).contains(&self.display.width)
            || !(MIN_DISPLAY_HEIGHT..=MAX_DISPLAY_HEIGHT).contains(&self.display.height)
        {
            return Err(SettingsError::InvalidDimensions {
                width: self.display.width,
                height: self.display.height,
            });
        }
        validate_range(
            "display.render_scale",
            self.display.render_scale,
            MIN_RENDER_SCALE,
            MAX_RENDER_SCALE,
        )?;
        if !VALID_TARGET_FPS.contains(&self.display.target_fps) {
            return Err(SettingsError::InvalidTargetFps(self.display.target_fps));
        }
        validate_range(
            "audio.master_db",
            self.audio.master_db,
            MIN_VOLUME_DB,
            MAX_VOLUME_DB,
        )?;
        validate_range(
            "audio.music_db",
            self.audio.music_db,
            MIN_VOLUME_DB,
            MAX_VOLUME_DB,
        )?;
        validate_range(
            "audio.sfx_db",
            self.audio.sfx_db,
            MIN_VOLUME_DB,
            MAX_VOLUME_DB,
        )?;
        validate_range(
            "audio.voice_db",
            self.audio.voice_db,
            MIN_VOLUME_DB,
            MAX_VOLUME_DB,
        )?;
        validate_range(
            "audio.weather_db",
            self.audio.weather_db,
            MIN_VOLUME_DB,
            MAX_VOLUME_DB,
        )?;
        validate_range(
            "ux.font_scale",
            self.ux.font_scale,
            MIN_FONT_SCALE,
            MAX_FONT_SCALE,
        )?;
        if !(MIN_CARD_ART_CACHE_MIB..=MAX_CARD_ART_CACHE_MIB).contains(&self.card_art.cache_max_mib)
        {
            return Err(SettingsError::InvalidField {
                field: "card_art.cache_max_mib",
                reason: format!(
                    "value {} outside [{MIN_CARD_ART_CACHE_MIB}, {MAX_CARD_ART_CACHE_MIB}]",
                    self.card_art.cache_max_mib
                ),
            });
        }
        Ok(())
    }

    /// Diffs `self` against `other` and returns a live application plan for every changed field.
    ///
    /// Every setting in [`GameSettingsV1`] has `requires_app_restart == false`.
    #[must_use]
    pub fn requires_restart(&self, other: &Self) -> Vec<SettingChangePlan> {
        let mut plans = Vec::new();
        self.diff_display(other, &mut plans);
        self.diff_graphics(other, &mut plans);
        self.diff_audio(other, &mut plans);
        self.diff_ux(other, &mut plans);
        self.diff_card_art(other, &mut plans);
        plans
    }

    fn diff_display(&self, other: &Self, out: &mut Vec<SettingChangePlan>) {
        if self.display.width != other.display.width {
            out.push(plan_for_key("display.width"));
        }
        if self.display.height != other.display.height {
            out.push(plan_for_key("display.height"));
        }
        if self.display.present_mode != other.display.present_mode {
            out.push(plan_for_key("display.present_mode"));
        }
        if self.display.window_mode != other.display.window_mode {
            out.push(plan_for_key("display.window_mode"));
        }
        if float_changed(self.display.render_scale, other.display.render_scale) {
            out.push(plan_for_key("display.render_scale"));
        }
        if self.display.target_fps != other.display.target_fps {
            out.push(plan_for_key("display.target_fps"));
        }
    }

    fn diff_graphics(&self, other: &Self, out: &mut Vec<SettingChangePlan>) {
        if self.graphics.preset != other.graphics.preset {
            out.push(plan_for_key("graphics.preset"));
        }
        if self.graphics.texture_quality != other.graphics.texture_quality {
            out.push(plan_for_key("graphics.texture_quality"));
        }
        if self.graphics.shadow_quality != other.graphics.shadow_quality {
            out.push(plan_for_key("graphics.shadow_quality"));
        }
        if self.graphics.msaa != other.graphics.msaa {
            out.push(plan_for_key("graphics.msaa"));
        }
        if self.graphics.upscaler != other.graphics.upscaler {
            out.push(plan_for_key("graphics.upscaler"));
        }
        if self.graphics.upscaler_mode != other.graphics.upscaler_mode {
            out.push(plan_for_key("graphics.upscaler_mode"));
        }
        if self.graphics.ray_tracing_tier != other.graphics.ray_tracing_tier {
            out.push(plan_for_key("graphics.ray_tracing_tier"));
        }
        if self.graphics.volumetric_fog != other.graphics.volumetric_fog {
            out.push(plan_for_key("graphics.volumetric_fog"));
        }
        if self.graphics.weather_wetness_quality != other.graphics.weather_wetness_quality {
            out.push(plan_for_key("graphics.weather_wetness_quality"));
        }
        if self.graphics.hair_lod != other.graphics.hair_lod {
            out.push(plan_for_key("graphics.hair_lod"));
        }
        if self.graphics.bloom != other.graphics.bloom {
            out.push(plan_for_key("graphics.bloom"));
        }
        if self.graphics.depth_of_field != other.graphics.depth_of_field {
            out.push(plan_for_key("graphics.depth_of_field"));
        }
        if self.graphics.motion_blur != other.graphics.motion_blur {
            out.push(plan_for_key("graphics.motion_blur"));
        }
    }

    fn diff_audio(&self, other: &Self, out: &mut Vec<SettingChangePlan>) {
        if self.audio.listening_mode != other.audio.listening_mode {
            out.push(plan_for_key("audio.listening_mode"));
        }
        if self.audio.raytraced_acoustics != other.audio.raytraced_acoustics {
            out.push(plan_for_key("audio.raytraced_acoustics"));
        }
        if float_changed(self.audio.master_db, other.audio.master_db) {
            out.push(plan_for_key("audio.master_db"));
        }
        if float_changed(self.audio.music_db, other.audio.music_db) {
            out.push(plan_for_key("audio.music_db"));
        }
        if float_changed(self.audio.sfx_db, other.audio.sfx_db) {
            out.push(plan_for_key("audio.sfx_db"));
        }
        if float_changed(self.audio.voice_db, other.audio.voice_db) {
            out.push(plan_for_key("audio.voice_db"));
        }
        if float_changed(self.audio.weather_db, other.audio.weather_db) {
            out.push(plan_for_key("audio.weather_db"));
        }
    }

    fn diff_ux(&self, other: &Self, out: &mut Vec<SettingChangePlan>) {
        if self.ux.kinetic_menu_style != other.ux.kinetic_menu_style {
            out.push(plan_for_key("ux.kinetic_menu_style"));
        }
        if self.ux.reduced_motion != other.ux.reduced_motion {
            out.push(plan_for_key("ux.reduced_motion"));
        }
        if self.ux.deaf_hoh_audio_visualizer != other.ux.deaf_hoh_audio_visualizer {
            out.push(plan_for_key("ux.deaf_hoh_audio_visualizer"));
        }
        if self.ux.auto_pass_no_legal_moves != other.ux.auto_pass_no_legal_moves {
            out.push(plan_for_key("ux.auto_pass_no_legal_moves"));
        }
        if self.ux.decklist_visibility_default != other.ux.decklist_visibility_default {
            out.push(plan_for_key("ux.decklist_visibility_default"));
        }
        if float_changed(self.ux.font_scale, other.ux.font_scale) {
            out.push(plan_for_key("ux.font_scale"));
        }
    }

    fn diff_card_art(&self, other: &Self, out: &mut Vec<SettingChangePlan>) {
        if self.card_art.art_style != other.card_art.art_style {
            out.push(plan_for_key("card_art.art_style"));
        }
        if self.card_art.preferred_resolution != other.card_art.preferred_resolution {
            out.push(plan_for_key("card_art.preferred_resolution"));
        }
        if self.card_art.prefer_alternate_printings != other.card_art.prefer_alternate_printings {
            out.push(plan_for_key("card_art.prefer_alternate_printings"));
        }
        if self.card_art.cache_max_mib != other.card_art.cache_max_mib {
            out.push(plan_for_key("card_art.cache_max_mib"));
        }
        if self.card_art.auto_fallback_procedural != other.card_art.auto_fallback_procedural {
            out.push(plan_for_key("card_art.auto_fallback_procedural"));
        }
    }

    /// Serializes `self` into a checksummed JSON envelope string suitable for
    /// atomic write-to-temp + rename persistence.
    pub fn save_to_string(&self) -> Result<String, SettingsError> {
        self.validate()?;
        let payload_json = serde_json::to_string(self)
            .map_err(|e| SettingsError::MalformedPayload(e.to_string()))?;
        let checksum = format!("{:016x}", fnv1a_64(payload_json.as_bytes()));
        let envelope = SettingsEnvelope {
            schema_version: self.schema_version,
            fnv1a_64_hex: checksum,
            payload_json,
        };
        serde_json::to_string_pretty(&envelope)
            .map_err(|e| SettingsError::MalformedEnvelope(e.to_string()))
    }

    /// Loads and verifies a checksummed JSON envelope string, rejecting corruption
    /// or unsupported schema versions fail-closed.
    pub fn load_from_string(raw: &str) -> Result<Self, SettingsError> {
        let envelope: SettingsEnvelope = serde_json::from_str(raw)
            .map_err(|e| SettingsError::MalformedEnvelope(e.to_string()))?;
        if envelope.schema_version != SETTINGS_SCHEMA_VERSION {
            return Err(SettingsError::UnsupportedSchemaVersion {
                found: envelope.schema_version,
                expected: SETTINGS_SCHEMA_VERSION,
            });
        }
        let actual_checksum = format!("{:016x}", fnv1a_64(envelope.payload_json.as_bytes()));
        if !envelope.fnv1a_64_hex.eq_ignore_ascii_case(&actual_checksum) {
            return Err(SettingsError::ChecksumMismatch {
                expected: envelope.fnv1a_64_hex,
                actual: actual_checksum,
            });
        }
        let settings: Self = serde_json::from_str(&envelope.payload_json)
            .map_err(|e| SettingsError::MalformedPayload(e.to_string()))?;
        settings.validate()?;
        Ok(settings)
    }
}

/// Checksummed outer JSON persistence envelope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsEnvelope {
    /// Envelope schema version.
    pub schema_version: u32,
    /// Lowercase 16-hex-digit FNV-1a 64-bit digest of `payload_json`.
    pub fnv1a_64_hex: String,
    /// Canonical JSON encoding of [`GameSettingsV1`].
    pub payload_json: String,
}

/// Canonical 64-bit FNV-1a digest re-exported from `ef-core`.
pub use ef_core::digest::fnv1a_64;

/// Returns the zero-restart [`SettingChangePlan`] descriptor for a setting key.
#[must_use]
pub fn plan_for_key(key: &'static str) -> SettingChangePlan {
    let make =
        |category, apply_mode, needs_display_confirm, summary: &'static str| SettingChangePlan {
            key: key.to_string(),
            category,
            apply_mode,
            requires_app_restart: false,
            needs_display_confirm,
            summary: summary.to_string(),
        };
    match key {
        "display.width" => make(
            SettingCategory::Display,
            ApplyMode::SoftReconfigurePipeline,
            true,
            "Resize window and swapchain targets seamlessly",
        ),
        "display.height" => make(
            SettingCategory::Display,
            ApplyMode::SoftReconfigurePipeline,
            true,
            "Resize window and swapchain targets seamlessly",
        ),
        "display.present_mode" => make(
            SettingCategory::Display,
            ApplyMode::SoftReconfigurePipeline,
            true,
            "Reconfigure swapchain presentation mode live",
        ),
        "display.window_mode" => make(
            SettingCategory::Display,
            ApplyMode::SoftReconfigurePipeline,
            true,
            "Switch window mode with 15-second revert guard",
        ),
        "display.render_scale" => make(
            SettingCategory::Display,
            ApplyMode::SoftReconfigurePipeline,
            false,
            "Resize internal render targets with single-frame transition",
        ),
        "display.target_fps" => make(
            SettingCategory::Display,
            ApplyMode::HotApply,
            false,
            "Update frame-pacer deadline immediately",
        ),
        "graphics.preset" => make(
            SettingCategory::Graphics,
            ApplyMode::HotApply,
            false,
            "Update active preset badge",
        ),
        "graphics.texture_quality" => make(
            SettingCategory::Graphics,
            ApplyMode::SoftReconfigurePipeline,
            false,
            "Adjust texture streaming mip bias and residency budget",
        ),
        "graphics.shadow_quality" => make(
            SettingCategory::Graphics,
            ApplyMode::SoftReconfigurePipeline,
            false,
            "Reallocate directional and point shadow atlases live",
        ),
        "graphics.msaa" => make(
            SettingCategory::Graphics,
            ApplyMode::SoftReconfigurePipeline,
            false,
            "Swap MSAA render pipeline cache variants",
        ),
        "graphics.upscaler" => make(
            SettingCategory::Graphics,
            ApplyMode::SoftReconfigurePipeline,
            false,
            "Rebind upscaler reconstruction pass seamlessly",
        ),
        "graphics.upscaler_mode" => make(
            SettingCategory::Graphics,
            ApplyMode::SoftReconfigurePipeline,
            false,
            "Resize internal jittered render target ratio",
        ),
        "graphics.ray_tracing_tier" => make(
            SettingCategory::Graphics,
            ApplyMode::SoftReconfigurePipeline,
            false,
            "Toggle hybrid/Solari path-tracing graph node live",
        ),
        "graphics.volumetric_fog" => make(
            SettingCategory::Graphics,
            ApplyMode::SoftReconfigurePipeline,
            false,
            "Rebuild froxel fog grid buffer at new resolution",
        ),
        "graphics.weather_wetness_quality" => make(
            SettingCategory::Graphics,
            ApplyMode::HotApply,
            false,
            "Swap weather wetness shader specialization uniform",
        ),
        "graphics.hair_lod" => make(
            SettingCategory::Graphics,
            ApplyMode::SoftReconfigurePipeline,
            false,
            "Switch hair card vs volumetric strand arena live",
        ),
        "graphics.bloom" => make(
            SettingCategory::Graphics,
            ApplyMode::HotApply,
            false,
            "Toggle HDR bloom post-process pass",
        ),
        "graphics.depth_of_field" => make(
            SettingCategory::Graphics,
            ApplyMode::HotApply,
            false,
            "Toggle depth-of-field post-process pass",
        ),
        "graphics.motion_blur" => make(
            SettingCategory::Graphics,
            ApplyMode::HotApply,
            false,
            "Toggle motion blur post-process pass",
        ),
        "audio.listening_mode" => make(
            SettingCategory::Audio,
            ApplyMode::SoftReconfigurePipeline,
            false,
            "Switch binaural HRTF vs stereo output graph crossfade",
        ),
        "audio.raytraced_acoustics" => make(
            SettingCategory::Audio,
            ApplyMode::SoftReconfigurePipeline,
            false,
            "Adjust acoustic ray budget and early-reflection tap count",
        ),
        "audio.master_db" | "audio.music_db" | "audio.sfx_db" | "audio.voice_db"
        | "audio.weather_db" => make(
            SettingCategory::Audio,
            ApplyMode::HotApply,
            false,
            "Ramp mixer bus gain smoothly on next audio buffer",
        ),
        "ux.kinetic_menu_style" => make(
            SettingCategory::Ux,
            ApplyMode::HotApply,
            false,
            "Swap kinetic menu theme resources live",
        ),
        "ux.reduced_motion"
        | "ux.deaf_hoh_audio_visualizer"
        | "ux.auto_pass_no_legal_moves"
        | "ux.decklist_visibility_default"
        | "ux.font_scale" => make(
            SettingCategory::Ux,
            ApplyMode::HotApply,
            false,
            "Apply UX and accessibility preference immediately",
        ),
        "card_art.art_style"
        | "card_art.preferred_resolution"
        | "card_art.prefer_alternate_printings"
        | "card_art.cache_max_mib"
        | "card_art.auto_fallback_procedural" => make(
            SettingCategory::Graphics,
            ApplyMode::HotApply,
            false,
            "Switch local card-art cache style and atlas budget live with zero restart",
        ),
        _ => make(
            SettingCategory::Ux,
            ApplyMode::HotApply,
            false,
            "Apply setting live without restart",
        ),
    }
}

/// Snaps an arbitrary FPS target to the closest supported value in [`VALID_TARGET_FPS`].
#[must_use]
pub fn snap_target_fps(raw: u32) -> u32 {
    let mut best = VALID_TARGET_FPS[1];
    let mut best_dist = u32::MAX;
    for candidate in VALID_TARGET_FPS {
        let dist = raw.abs_diff(candidate);
        if dist < best_dist {
            best = candidate;
            best_dist = dist;
        }
    }
    best
}

fn float_changed(a: f32, b: f32) -> bool {
    if !a.is_finite() || !b.is_finite() {
        return !(a.is_nan() && b.is_nan()) && a.to_bits() != b.to_bits();
    }
    (a - b).abs() > 1.0e-5
}

fn clamp_finite(value: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}

fn validate_range(
    field: &'static str,
    value: f32,
    min: f32,
    max: f32,
) -> Result<(), SettingsError> {
    if !value.is_finite() {
        return Err(SettingsError::InvalidField {
            field,
            reason: "value must be finite".to_string(),
        });
    }
    if !(min..=max).contains(&value) {
        return Err(SettingsError::InvalidField {
            field,
            reason: format!("value {value} outside [{min}, {max}]"),
        });
    }
    Ok(())
}
