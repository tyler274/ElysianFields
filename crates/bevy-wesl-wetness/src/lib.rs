#![forbid(unsafe_code)]
//! Standalone modular Bevy `0.20.1` WESL dynamic wetness and weather shader crate.
//!
//! Provides three clean-room WESL shaders validated through `naga 30.0.2` across
//! WGSL, SPIR-V, and MSL (`10` distinct permutations):
//! - `character_wetness_rivulets.wesl`: anime-face-preserving skin clearcoat (`IOR=1.333`),
//!   gravity-projected tangent rivulets, anatomical concavity pooling, neckline drip
//!   handoff, Lagarde porous cloth darkening/saturation boost, and wet satin boning ribs.
//! - `wet_ground_puddles.wesl`: wet cobblestone darkening, height-based puddle masking,
//!   animated concentric Voronoi raindrop impact ripples, and grazing Fresnel reflection.
//! - `rain_streaks_lightning.wesl`: wind-slanted soft motion-blurred rain streaks and
//!   HDR branching lightning bolt core/corona emissive.

pub mod cpu_ref;
#[cfg(feature = "bevy-plugin")]
pub mod plugin;
pub mod presets;
pub mod uniforms;
pub mod wetness_film_and_angle_bounds;

use std::collections::BTreeMap;

use ef_shader_lab::{
    ShaderValidationReport, WeslCompileOptions, WeslError, WeslFeatureFlags, compile_wesl_source,
    validate_and_reflect_wgsl, verify_wesl_syntax_hygiene,
};
use serde::{Deserialize, Serialize};

pub use cpu_ref::{
    PorousWetSample, PuddleRippleSample, RivuletSample, apply_ldr_hue_preserving_clamp,
    evaluate_clearcoat_energy, evaluate_concavity_pool, evaluate_face_wetness_mask,
    evaluate_neckline_drip_transfer, evaluate_porous_wet_fabric, evaluate_puddle_ripple,
    evaluate_rivulet_sample, evaluate_satin_boning_specular, evaluate_weather_fx_sample, ior_to_f0,
    project_gravity_tangent,
};
#[cfg(feature = "bevy-plugin")]
pub use plugin::{
    BevyWeslWetnessPlugin, WetnessDescriptorRegistered, WetnessMaterialDescriptor,
    WetnessShaderRegistry,
};
pub use presets::{PresetDomain, WetnessPreset};
pub use uniforms::{
    PUDDLE_SHADER_ASSET_PATH, PUDDLE_UNIFORM_BYTES, PuddleOpticalConfig, PuddleUniforms,
    WEATHER_FX_SHADER_ASSET_PATH, WEATHER_FX_UNIFORM_BYTES, WETNESS_SHADER_ASSET_PATH,
    WETNESS_UNIFORM_BYTES, WeatherFxOpticalConfig, WeatherFxUniforms, WetnessMaterialUniforms,
    WetnessOpticalConfig, WetnessParamError,
};
#[cfg(feature = "bevy-plugin")]
pub use uniforms::{PuddleMaterialExtension, WeatherFxMaterialExtension, WetnessMaterialExtension};
pub use wetness_film_and_angle_bounds::{
    DEFAULT_CONTACT_ANGLE_DDEG, DEFAULT_DRY_ROUGHNESS_BPS, DEFAULT_FILM_THICKNESS_UM,
    DEFAULT_WET_ROUGHNESS_BPS, MAX_CONTACT_ANGLE_DDEG, MAX_FILM_THICKNESS_UM, MAX_ROUGHNESS_BPS,
    MAX_WETNESS_BPS, MIN_CONTACT_ANGLE_DDEG, MIN_FILM_THICKNESS_UM, MIN_ROUGHNESS_BPS,
    MIN_WETNESS_BPS, WETNESS_BOUNDS_KANI_HARNESS_COUNT, WetnessBoundsError, WetnessFilmBounds,
    clamp_contact_angle_ddeg_pure, clamp_film_thickness_um_pure, clamp_roughness_bps_pure,
    clamp_wetness_bps_pure, is_wetness_roughness_monotonic_pure, modulate_roughness_bps_pure,
    validate_contact_angle_ddeg, validate_contact_angle_ddeg_pure, validate_film_thickness_um,
    validate_film_thickness_um_pure,
};

/// Embedded native Bevy `0.20.1` WESL source for character wetness and rivulets.
pub const WESL_CHARACTER_WETNESS_RIVULETS: &str =
    include_str!("../assets/shaders/character_wetness_rivulets.wesl");

/// Embedded native Bevy `0.20.1` WESL source for wet cobblestone puddles and ripples.
pub const WESL_WET_GROUND_PUDDLES: &str = include_str!("../assets/shaders/wet_ground_puddles.wesl");

/// Embedded native Bevy `0.20.1` WESL source for rain streaks and branching lightning.
pub const WESL_RAIN_STREAKS_LIGHTNING: &str =
    include_str!("../assets/shaders/rain_streaks_lightning.wesl");

/// Canonical WESL module path for `character_wetness_rivulets.wesl`.
pub const CHARACTER_WETNESS_MODULE_PATH: &str = "package::character_wetness_rivulets";

/// Canonical WESL module path for `wet_ground_puddles.wesl`.
pub const WET_GROUND_PUDDLES_MODULE_PATH: &str = "package::wet_ground_puddles";

/// Canonical WESL module path for `rain_streaks_lightning.wesl`.
pub const RAIN_STREAKS_LIGHTNING_MODULE_PATH: &str = "package::rain_streaks_lightning";

/// Identifies which of the three WESL shaders a permutation compiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum WetnessShaderKind {
    /// Character wetness, rivulets, Lagarde cloth, and satin boning.
    CharacterWetness,
    /// Wet cobblestones and Voronoi raindrop puddles.
    WetGroundPuddles,
    /// Slanted rain streaks and branching lightning bolt emissive.
    RainStreaksLightning,
}

impl WetnessShaderKind {
    /// Canonical `package::...` module path.
    #[must_use]
    pub const fn module_path(self) -> &'static str {
        match self {
            Self::CharacterWetness => CHARACTER_WETNESS_MODULE_PATH,
            Self::WetGroundPuddles => WET_GROUND_PUDDLES_MODULE_PATH,
            Self::RainStreaksLightning => RAIN_STREAKS_LIGHTNING_MODULE_PATH,
        }
    }

    /// Embedded raw WESL source text.
    #[must_use]
    pub const fn source(self) -> &'static str {
        match self {
            Self::CharacterWetness => WESL_CHARACTER_WETNESS_RIVULETS,
            Self::WetGroundPuddles => WESL_WET_GROUND_PUDDLES,
            Self::RainStreaksLightning => WESL_RAIN_STREAKS_LIGHTNING,
        }
    }
}

/// Compact bitmask representing active compile-time `@if(...)` shader flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct WetnessFeatureMask(u8);

impl WetnessFeatureMask {
    /// Character skin clearcoat and rivulets (`SKIN_MODE`).
    pub const SKIN_MODE: u8 = 1 << 0;
    /// Lagarde porosity-aware wet fabric response (`POROUS_CLOTH`).
    pub const POROUS_CLOTH: u8 = 1 << 1;
    /// Wet satin vertical boning specular ribs (`SATIN_BONING`).
    pub const SATIN_BONING: u8 = 1 << 2;
    /// Voronoi raindrop puddle impact ripples (`PUDDLE_RIPPLES`).
    pub const PUDDLE_RIPPLES: u8 = 1 << 3;
    /// Branching lightning bolt core/corona mode (`LIGHTNING_BOLT`).
    pub const LIGHTNING_BOLT: u8 = 1 << 4;
    /// Hue-preserving WebGL2 LDR clamp (`WEBGL2_LDR`).
    pub const WEBGL2_LDR: u8 = 1 << 5;

    /// Construct a feature mask from raw bits.
    #[must_use]
    pub const fn from_bits(bits: u8) -> Self {
        Self(bits)
    }

    /// Return true when the specified bit is active.
    #[must_use]
    pub const fn has(self, bit: u8) -> bool {
        (self.0 & bit) != 0
    }
}

/// All ten named compile-time permutations spanning the three WESL shaders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum WetnessPermutation {
    /// Character skin clearcoat HDR (`SKIN_MODE`).
    CharacterSkinHdr,
    /// Character skin clearcoat WebGL2 LDR (`SKIN_MODE`, `WEBGL2_LDR`).
    CharacterSkinLdr,
    /// Lagarde porous cloth HDR (`POROUS_CLOTH`).
    CharacterPorousHdr,
    /// Wet satin corset boning HDR (`SATIN_BONING`).
    CharacterSatinHdr,
    /// Combined skin + porous cloth + satin boning HDR.
    CharacterHybridHdr,
    /// Combined skin + porous cloth + satin boning WebGL2 LDR.
    CharacterHybridLdr,
    /// Wet cobblestone puddles with animated Voronoi ripples HDR (`PUDDLE_RIPPLES`).
    GroundPuddlesRipplesHdr,
    /// Wet cobblestone puddles without ripples WebGL2 LDR (`WEBGL2_LDR`).
    GroundPuddlesStaticLdr,
    /// Wind-slanted rain streak ribbons HDR.
    WeatherRainStreaksHdr,
    /// Branching lightning bolt core/corona WebGL2 LDR (`LIGHTNING_BOLT`, `WEBGL2_LDR`).
    WeatherLightningBoltLdr,
}

impl WetnessPermutation {
    /// Exhaustive list of all ten supported permutations.
    pub const ALL: [Self; 10] = [
        Self::CharacterSkinHdr,
        Self::CharacterSkinLdr,
        Self::CharacterPorousHdr,
        Self::CharacterSatinHdr,
        Self::CharacterHybridHdr,
        Self::CharacterHybridLdr,
        Self::GroundPuddlesRipplesHdr,
        Self::GroundPuddlesStaticLdr,
        Self::WeatherRainStreaksHdr,
        Self::WeatherLightningBoltLdr,
    ];

    /// Target shader file for this permutation.
    #[must_use]
    pub const fn shader_kind(self) -> WetnessShaderKind {
        match self {
            Self::CharacterSkinHdr
            | Self::CharacterSkinLdr
            | Self::CharacterPorousHdr
            | Self::CharacterSatinHdr
            | Self::CharacterHybridHdr
            | Self::CharacterHybridLdr => WetnessShaderKind::CharacterWetness,
            Self::GroundPuddlesRipplesHdr | Self::GroundPuddlesStaticLdr => {
                WetnessShaderKind::WetGroundPuddles
            }
            Self::WeatherRainStreaksHdr | Self::WeatherLightningBoltLdr => {
                WetnessShaderKind::RainStreaksLightning
            }
        }
    }

    /// Resolve the compile-time `@if(...)` feature bitmask.
    #[must_use]
    pub const fn feature_mask(self) -> WetnessFeatureMask {
        match self {
            Self::CharacterSkinHdr => WetnessFeatureMask::from_bits(WetnessFeatureMask::SKIN_MODE),
            Self::CharacterSkinLdr => WetnessFeatureMask::from_bits(
                WetnessFeatureMask::SKIN_MODE | WetnessFeatureMask::WEBGL2_LDR,
            ),
            Self::CharacterPorousHdr => {
                WetnessFeatureMask::from_bits(WetnessFeatureMask::POROUS_CLOTH)
            }
            Self::CharacterSatinHdr => {
                WetnessFeatureMask::from_bits(WetnessFeatureMask::SATIN_BONING)
            }
            Self::CharacterHybridHdr => WetnessFeatureMask::from_bits(
                WetnessFeatureMask::SKIN_MODE
                    | WetnessFeatureMask::POROUS_CLOTH
                    | WetnessFeatureMask::SATIN_BONING,
            ),
            Self::CharacterHybridLdr => WetnessFeatureMask::from_bits(
                WetnessFeatureMask::SKIN_MODE
                    | WetnessFeatureMask::POROUS_CLOTH
                    | WetnessFeatureMask::SATIN_BONING
                    | WetnessFeatureMask::WEBGL2_LDR,
            ),
            Self::GroundPuddlesRipplesHdr => {
                WetnessFeatureMask::from_bits(WetnessFeatureMask::PUDDLE_RIPPLES)
            }
            Self::GroundPuddlesStaticLdr => {
                WetnessFeatureMask::from_bits(WetnessFeatureMask::WEBGL2_LDR)
            }
            Self::WeatherRainStreaksHdr => WetnessFeatureMask::from_bits(0),
            Self::WeatherLightningBoltLdr => WetnessFeatureMask::from_bits(
                WetnessFeatureMask::LIGHTNING_BOLT | WetnessFeatureMask::WEBGL2_LDR,
            ),
        }
    }

    /// Stable snake_case permutation identifier.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::CharacterSkinHdr => "character_skin_hdr",
            Self::CharacterSkinLdr => "character_skin_ldr",
            Self::CharacterPorousHdr => "character_porous_hdr",
            Self::CharacterSatinHdr => "character_satin_hdr",
            Self::CharacterHybridHdr => "character_hybrid_hdr",
            Self::CharacterHybridLdr => "character_hybrid_ldr",
            Self::GroundPuddlesRipplesHdr => "ground_puddles_ripples_hdr",
            Self::GroundPuddlesStaticLdr => "ground_puddles_static_ldr",
            Self::WeatherRainStreaksHdr => "weather_rain_streaks_hdr",
            Self::WeatherLightningBoltLdr => "weather_lightning_bolt_ldr",
        }
    }
}

/// Compiled and `naga 30.0.2`-validated WESL wetness shader artifact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompiledWetnessWeslArtifact {
    /// Logical shader module path.
    pub module_path: String,
    /// Permutation label.
    pub permutation_label: String,
    /// Resolved dependency module paths in topological order.
    pub resolved_modules: Vec<String>,
    /// Final pure WGSL emitted before `naga` validation.
    pub wgsl_source: String,
    /// Strict `naga 30.0.2` validation report (WGSL, SPIR-V, MSL).
    pub report: ShaderValidationReport,
}

/// Consolidated validation summary spanning all ten permutations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WetnessShaderSuiteReport {
    /// Number of validated permutations (expected `10`).
    pub total_permutations: usize,
    /// `true` when every permutation passed syntax hygiene and backend codegen.
    pub all_valid: bool,
    /// Per-permutation `naga 30.0.2` reports.
    pub reports: Vec<ShaderValidationReport>,
}

/// Compile and strictly validate one WESL wetness or weather permutation.
pub fn compile_wetness_wesl(
    permutation: WetnessPermutation,
) -> Result<CompiledWetnessWeslArtifact, WeslError> {
    let kind = permutation.shader_kind();
    let module_path = kind.module_path();
    let source = kind.source();
    verify_wesl_syntax_hygiene(module_path, source)?;

    let mask = permutation.feature_mask();
    let mut extra_flags = BTreeMap::new();
    match kind {
        WetnessShaderKind::CharacterWetness => {
            extra_flags.insert(
                "SKIN_MODE".to_owned(),
                mask.has(WetnessFeatureMask::SKIN_MODE),
            );
            extra_flags.insert(
                "POROUS_CLOTH".to_owned(),
                mask.has(WetnessFeatureMask::POROUS_CLOTH),
            );
            extra_flags.insert(
                "SATIN_BONING".to_owned(),
                mask.has(WetnessFeatureMask::SATIN_BONING),
            );
            extra_flags.insert(
                "WEBGL2_LDR".to_owned(),
                mask.has(WetnessFeatureMask::WEBGL2_LDR),
            );
        }
        WetnessShaderKind::WetGroundPuddles => {
            extra_flags.insert(
                "PUDDLE_RIPPLES".to_owned(),
                mask.has(WetnessFeatureMask::PUDDLE_RIPPLES),
            );
            extra_flags.insert(
                "WEBGL2_LDR".to_owned(),
                mask.has(WetnessFeatureMask::WEBGL2_LDR),
            );
        }
        WetnessShaderKind::RainStreaksLightning => {
            extra_flags.insert(
                "LIGHTNING_BOLT".to_owned(),
                mask.has(WetnessFeatureMask::LIGHTNING_BOLT),
            );
            extra_flags.insert(
                "WEBGL2_LDR".to_owned(),
                mask.has(WetnessFeatureMask::WEBGL2_LDR),
            );
        }
    }

    let options = WeslCompileOptions {
        features: WeslFeatureFlags::default(),
        extra_flags,
        constants: WeslCompileOptions::default_constants(),
    };
    let (wgsl_source, resolved_modules) =
        compile_wesl_source(module_path, source, &BTreeMap::new(), &options)?;
    let permutation_label = permutation.label().to_owned();
    let label = format!("{module_path}[{permutation_label}]");
    let report = validate_and_reflect_wgsl(&label, &wgsl_source)?;
    Ok(CompiledWetnessWeslArtifact {
        module_path: module_path.to_owned(),
        permutation_label,
        resolved_modules,
        wgsl_source,
        report,
    })
}

/// Validate all ten compile-time permutations through `naga 30.0.2` (WGSL, SPIR-V, MSL).
pub fn validate_all_wetness_permutations() -> Result<WetnessShaderSuiteReport, WeslError> {
    let mut reports = Vec::with_capacity(WetnessPermutation::ALL.len());
    for permutation in WetnessPermutation::ALL {
        reports.push(compile_wetness_wesl(permutation)?.report);
    }
    Ok(WetnessShaderSuiteReport {
        total_permutations: reports.len(),
        all_valid: true,
        reports,
    })
}
