#![forbid(unsafe_code)]
//! Standalone modular Bevy `0.20.1` WESL hair shader crate implementing
//! dual-lobe Marschner / Kajiya-Kay anisotropic specular (`R`, `TT`, `TRT`),
//! anime angel-ring tangent-shift highlight, flow-map hair cards, volumetric
//! strand ribbons, and WebGL2 LDR hue-preserving tone clamping.

pub mod cpu_ref;
pub mod hair_strand_and_roughness_bounds;
pub mod plugin;
pub mod presets;
pub mod uniforms;

use std::collections::BTreeMap;

use ef_shader_lab::{
    ShaderValidationReport, WeslCompileOptions, WeslError, WeslFeatureFlags, compile_wesl_source,
    validate_and_reflect_wgsl, verify_wesl_syntax_hygiene,
};
use serde::{Deserialize, Serialize};

pub use cpu_ref::{
    HairShadeFrame, MarschnerLobeSample, apply_hair_tone_clamp, evaluate_angel_ring,
    evaluate_marschner_lobes, kajiya_kay_lobe, longitudinal_gaussian, shift_tangent,
};
pub use hair_strand_and_roughness_bounds::{
    DEFAULT_AZIMUTHAL_ROUGHNESS_BPS, DEFAULT_CUTICLE_SHIFT_DECIDEG, DEFAULT_HAIR_STRANDS,
    DEFAULT_LONGITUDINAL_ROUGHNESS_BPS, HAIR_BOUNDS_KANI_HARNESS_COUNT, HAIR_BOUNDS_UNIFORM_BYTES,
    HAIR_PERMUTATION_COUNT, HAIR_PRESET_COUNT, HairBoundsError, HairStrandAllocation,
    HairStrandAndRoughnessParams, MAX_CUTICLE_SHIFT_DECIDEG, MAX_HAIR_STRANDS, MAX_ROUGHNESS_BPS,
    MIN_CUTICLE_SHIFT_DECIDEG, MIN_HAIR_STRANDS, MIN_ROUGHNESS_BPS,
    allocate_hair_strands_bounded_pure, clamp_cuticle_shift_decideg_pure, clamp_hair_params_pure,
    clamp_hair_strand_count_pure, clamp_roughness_bps_pure, validate_cuticle_shift_decideg,
    validate_hair_params, validate_hair_strand_count, validate_roughness_bps,
};
pub use plugin::{
    BevyWeslHairPlugin, HairDescriptorRegistered, HairMaterialDescriptor, HairShaderRegistry,
};
pub use presets::HairPreset;
pub use uniforms::{
    HAIR_SHADER_ASSET_PATH, HAIR_UNIFORM_BYTES, HairMaterialExtension, HairMaterialUniforms,
    HairOpticalConfig, HairParamError,
};

/// Embedded native Bevy `0.20.1` WESL source for dual-lobe Marschner/Kajiya-Kay hair.
pub const WESL_HAIR_MARSCHNER_CARDS: &str =
    include_str!("../assets/shaders/hair_marschner_cards.wesl");

/// Canonical WESL module path for `hair_marschner_cards.wesl`.
pub const HAIR_MODULE_PATH: &str = "package::hair_marschner_cards";

/// Compile-time `@if(...)` feature flags for `hair_marschner_cards.wesl` (`2^3 = 8` permutations).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct HairFeatureFlags {
    /// Enables the anime angel-ring tangent-shift highlight band (`ANGEL_RING`).
    pub angel_ring: bool,
    /// Selects volumetric strand ribbon expansion over flow-map hair cards (`VOLUMETRIC_STRANDS`).
    pub volumetric_strands: bool,
    /// Enables hue-preserving LDR tone clamp keeping peak `<= 1.0` (`WEBGL2_LDR`).
    pub webgl2_ldr: bool,
}

impl HairFeatureFlags {
    /// Deterministic compact permutation label.
    #[must_use]
    pub fn label(self) -> String {
        format!(
            "ring={}_strands={}_ldr={}",
            u8::from(self.angel_ring),
            u8::from(self.volumetric_strands),
            u8::from(self.webgl2_ldr),
        )
    }
}

/// All eight named compile-time permutations of `hair_marschner_cards.wesl`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum HairPermutation {
    /// Desktop HDR hair-card flow-map mode (no angel ring).
    DesktopCardsHdr,
    /// Desktop HDR volumetric strand ribbon mode (no angel ring).
    DesktopStrandHdr,
    /// WebGL2 / mobile LDR hair-card flow-map mode (`<= 1.0` peak).
    Webgl2CardsLdr,
    /// WebGL2 / mobile LDR volumetric strand ribbon mode (`<= 1.0` peak).
    Webgl2StrandLdr,
    /// Desktop HDR hair-card flow-map mode with anime angel ring.
    AngelRingCardsHdr,
    /// Desktop HDR volumetric strand ribbon mode with anime angel ring.
    AngelRingFull,
    /// WebGL2 / mobile LDR hair-card flow-map mode with anime angel ring.
    AngelRingCardsLdr,
    /// WebGL2 / mobile LDR volumetric strand ribbon mode with anime angel ring.
    AngelRingStrandLdr,
}

impl HairPermutation {
    /// Exhaustive list of all eight supported permutations.
    pub const ALL: [Self; 8] = [
        Self::DesktopCardsHdr,
        Self::DesktopStrandHdr,
        Self::Webgl2CardsLdr,
        Self::Webgl2StrandLdr,
        Self::AngelRingCardsHdr,
        Self::AngelRingFull,
        Self::AngelRingCardsLdr,
        Self::AngelRingStrandLdr,
    ];

    /// Resolve the compile-time `@if(...)` flags for this permutation.
    #[must_use]
    pub const fn feature_flags(self) -> HairFeatureFlags {
        match self {
            Self::DesktopCardsHdr => HairFeatureFlags {
                angel_ring: false,
                volumetric_strands: false,
                webgl2_ldr: false,
            },
            Self::DesktopStrandHdr => HairFeatureFlags {
                angel_ring: false,
                volumetric_strands: true,
                webgl2_ldr: false,
            },
            Self::Webgl2CardsLdr => HairFeatureFlags {
                angel_ring: false,
                volumetric_strands: false,
                webgl2_ldr: true,
            },
            Self::Webgl2StrandLdr => HairFeatureFlags {
                angel_ring: false,
                volumetric_strands: true,
                webgl2_ldr: true,
            },
            Self::AngelRingCardsHdr => HairFeatureFlags {
                angel_ring: true,
                volumetric_strands: false,
                webgl2_ldr: false,
            },
            Self::AngelRingFull => HairFeatureFlags {
                angel_ring: true,
                volumetric_strands: true,
                webgl2_ldr: false,
            },
            Self::AngelRingCardsLdr => HairFeatureFlags {
                angel_ring: true,
                volumetric_strands: false,
                webgl2_ldr: true,
            },
            Self::AngelRingStrandLdr => HairFeatureFlags {
                angel_ring: true,
                volumetric_strands: true,
                webgl2_ldr: true,
            },
        }
    }

    /// Stable snake_case permutation identifier.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::DesktopCardsHdr => "desktop_cards_hdr",
            Self::DesktopStrandHdr => "desktop_strand_hdr",
            Self::Webgl2CardsLdr => "webgl2_cards_ldr",
            Self::Webgl2StrandLdr => "webgl2_strand_ldr",
            Self::AngelRingCardsHdr => "angel_ring_cards_hdr",
            Self::AngelRingFull => "angel_ring_full",
            Self::AngelRingCardsLdr => "angel_ring_cards_ldr",
            Self::AngelRingStrandLdr => "angel_ring_strand_ldr",
        }
    }
}

/// Compiled and `naga 30.0.2`-validated WESL hair shader artifact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompiledHairWeslArtifact {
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

/// Consolidated validation summary spanning all 8 permutations of `hair_marschner_cards.wesl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HairShaderSuiteReport {
    /// Number of validated permutations (expected `8`).
    pub total_permutations: usize,
    /// `true` when every permutation passed syntax hygiene and backend codegen.
    pub all_valid: bool,
    /// Per-permutation `naga 30.0.2` reports.
    pub reports: Vec<ShaderValidationReport>,
}

/// Compile and strictly validate `hair_marschner_cards.wesl` for one permutation.
pub fn compile_hair_wesl(
    permutation: HairPermutation,
) -> Result<CompiledHairWeslArtifact, WeslError> {
    verify_wesl_syntax_hygiene(HAIR_MODULE_PATH, WESL_HAIR_MARSCHNER_CARDS)?;
    let flags = permutation.feature_flags();
    let mut extra_flags = BTreeMap::new();
    extra_flags.insert("ANGEL_RING".to_owned(), flags.angel_ring);
    extra_flags.insert("VOLUMETRIC_STRANDS".to_owned(), flags.volumetric_strands);
    extra_flags.insert("WEBGL2_LDR".to_owned(), flags.webgl2_ldr);

    let options = WeslCompileOptions {
        features: WeslFeatureFlags::default(),
        extra_flags,
        constants: WeslCompileOptions::default_constants(),
    };
    let (wgsl_source, resolved_modules) = compile_wesl_source(
        HAIR_MODULE_PATH,
        WESL_HAIR_MARSCHNER_CARDS,
        &BTreeMap::new(),
        &options,
    )?;
    let permutation_label = permutation.label().to_owned();
    let label = format!("{HAIR_MODULE_PATH}[{permutation_label}]");
    let report = validate_and_reflect_wgsl(&label, &wgsl_source)?;
    Ok(CompiledHairWeslArtifact {
        module_path: HAIR_MODULE_PATH.to_owned(),
        permutation_label,
        resolved_modules,
        wgsl_source,
        report,
    })
}

/// Validate all 8 compile-time permutations through `naga 30.0.2` (WGSL, SPIR-V, MSL).
pub fn validate_all_hair_permutations() -> Result<HairShaderSuiteReport, WeslError> {
    let mut reports = Vec::with_capacity(HairPermutation::ALL.len());
    for permutation in HairPermutation::ALL {
        reports.push(compile_hair_wesl(permutation)?.report);
    }
    Ok(HairShaderSuiteReport {
        total_permutations: reports.len(),
        all_valid: true,
        reports,
    })
}
