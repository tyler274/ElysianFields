#![forbid(unsafe_code)]
//! Standalone Bevy `0.20.1` WESL spectral gemstone raytracer crate.
//!
//! Provides an analytical convex-polyhedron half-space intersection shader with
//! optional concave cylindrical mandrels, stratified Cauchy spectral dispersion,
//! exact dielectric Fresnel (plus Schlick fast path), iterative Total Internal
//! Reflection (TIR), Beer-Lambert spectral absorption with c-axis pleochroism,
//! WebGL2 LDR-safe hue-preserving tone clamping, and `naga 30.0.2` validation
//! across all compile-time permutations.

pub mod cpu_ref;
pub mod gemstone_dispersion_and_bounce_bounds;
pub mod plugin;
pub mod presets;
pub mod uniforms;

use std::collections::BTreeMap;

use ef_shader_lab::{
    ShaderValidationReport, WeslCompileOptions, WeslError, WeslFeatureFlags, compile_wesl_source,
    validate_and_reflect_wgsl, verify_wesl_syntax_hygiene,
};
use serde::{Deserialize, Serialize};

pub use gemstone_dispersion_and_bounce_bounds::{
    DEFAULT_ABBE_NUMBER, DEFAULT_DIAMOND_IOR_MILLI, GEMSTONE_BOUNDS_KANI_HARNESS_COUNT,
    GemstoneBoundsError, GemstoneOpticalBounds, MAX_ABBE_NUMBER, MAX_GEM_BOUNCES,
    MAX_GEMSTONE_IOR_MILLI, MIN_ABBE_NUMBER, MIN_GEM_BOUNCES, MIN_GEMSTONE_IOR_MILLI,
    clamp_abbe_number_pure, clamp_gem_bounces_pure, clamp_gemstone_ior_milli_pure,
    clamp_gemstone_optical_bounds_pure, default_profile_bounces_pure, dispersion_spread_milli_pure,
    validate_abbe_number_pure, validate_gem_bounces_pure, validate_gemstone_ior_milli_pure,
    validate_gemstone_optical_bounds_pure,
};

pub use plugin::{
    BevyGemstonePlugin, GEMSTONE_SHADER_ASSET_PATH, GemstoneDescriptorRegistered,
    GemstoneMaterialDescriptor, GemstoneShaderRegistry,
};
pub use presets::{GemstoneOpticalPreset, GemstoneOpticalSpec};
pub use uniforms::{
    ConcaveMandrelDescriptor, DEFAULT_AMBIENT_IOR, DEFAULT_DESKTOP_BOUNCES, DEFAULT_WEBGL2_BOUNCES,
    GEMSTONE_UNIFORM_BYTES, GemstoneParamError, GemstonePlaneUniforms, GemstoneUniformConfig,
    IntaglioShaderMode, MAX_GEMSTONE_BOUNCES, MAX_GEMSTONE_MANDRELS, MAX_GEMSTONE_PLANES,
};

/// Embedded native Bevy `0.20.1` WESL source for the spectral gemstone raytracer.
pub const WESL_GEMSTONE_SPECTRAL_RT: &str = include_str!("../shaders/gemstone_spectral_rt.wesl");

/// Canonical WESL module path for `gemstone_spectral_rt.wesl`.
pub const GEMSTONE_MODULE_PATH: &str = "package::gemstone_spectral_rt";

/// Compile-time `@if(...)` feature flags controlling `gemstone_spectral_rt.wesl`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct GemstoneFeatureFlags {
    /// Selects 3-band spectral sampling, 6-bounce default, Schlick default, and LDR clamp.
    pub webgl2_ldr: bool,
    /// Enables analytical concave cylindrical mandrel subtraction during exit intersection.
    pub concave_mandrel: bool,
    /// Enables optical c-axis Beer-Lambert pleochroism blending.
    pub pleochroic: bool,
    /// Selects incised intaglio / reverse-intaglio / Essex crystal relief ray-marching mode.
    pub intaglio_mode: IntaglioShaderMode,
}

impl GemstoneFeatureFlags {
    /// Compact deterministic label used for permutation diagnostics and asset keys.
    #[must_use]
    pub fn label(self) -> String {
        let (intaglio, reverse, essex) = self.intaglio_mode.feature_tuple();
        format!(
            "webgl2={}_mandrel={}_pleochroic={}_intaglio={}_rev={}_essex={}",
            u8::from(self.webgl2_ldr),
            u8::from(self.concave_mandrel),
            u8::from(self.pleochroic),
            u8::from(intaglio),
            u8::from(reverse),
            u8::from(essex),
        )
    }
}

/// Supported shader permutations validated via `ef-shader-lab` and `naga 30.0.2`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum GemstonePermutation {
    /// 6-band spectral HDR Desktop shader (12 default bounces, exact s+p Fresnel).
    DesktopHdr,
    /// 3-band spectral WebGL2 LDR shader (6 default bounces, hue-preserving clamp `<= 1.0`).
    Webgl2Ldr,
    /// 6-band Desktop HDR shader with analytical concave cylindrical mandrel subtraction.
    ConcaveMandrel,
    /// 6-band Desktop HDR shader with c-axis Beer-Lambert pleochroism blend.
    Pleochroic,
    /// 6-band Desktop HDR shader enabling both concave mandrels and pleochroism.
    DesktopFull,
    /// 3-band WebGL2 LDR shader enabling concave mandrels, pleochroism, and LDR clamp.
    Webgl2Full,
    /// 6-band Desktop HDR shader with front-table incised intaglio relief ray-marching.
    IntaglioFront,
    /// 6-band Desktop HDR shader with reverse-pavilion intaglio relief and tilt parallax.
    ReverseIntaglioHdr,
    /// 3-band WebGL2 LDR shader with reverse-pavilion intaglio relief and clamp `<= 1.0`.
    ReverseIntaglioWebgl2,
    /// 6-band Desktop HDR Essex crystal shader (reverse intaglio + dome + mandrels + pleochroism).
    EssexCrystalFull,
}

impl GemstonePermutation {
    /// Exhaustive list of all supported shader permutations.
    pub const ALL: [Self; 10] = [
        Self::DesktopHdr,
        Self::Webgl2Ldr,
        Self::ConcaveMandrel,
        Self::Pleochroic,
        Self::DesktopFull,
        Self::Webgl2Full,
        Self::IntaglioFront,
        Self::ReverseIntaglioHdr,
        Self::ReverseIntaglioWebgl2,
        Self::EssexCrystalFull,
    ];

    /// Stable lowercase permutation label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::DesktopHdr => "desktop_hdr",
            Self::Webgl2Ldr => "webgl2_ldr",
            Self::ConcaveMandrel => "concave_mandrel",
            Self::Pleochroic => "pleochroic",
            Self::DesktopFull => "desktop_full",
            Self::Webgl2Full => "webgl2_full",
            Self::IntaglioFront => "intaglio_front",
            Self::ReverseIntaglioHdr => "reverse_intaglio_hdr",
            Self::ReverseIntaglioWebgl2 => "reverse_intaglio_webgl2",
            Self::EssexCrystalFull => "essex_crystal_full",
        }
    }

    /// Resolve the compile-time `@if(...)` feature flags for this permutation.
    #[must_use]
    pub const fn feature_flags(self) -> GemstoneFeatureFlags {
        match self {
            Self::DesktopHdr => GemstoneFeatureFlags {
                webgl2_ldr: false,
                concave_mandrel: false,
                pleochroic: false,
                intaglio_mode: IntaglioShaderMode::None,
            },
            Self::Webgl2Ldr => GemstoneFeatureFlags {
                webgl2_ldr: true,
                concave_mandrel: false,
                pleochroic: false,
                intaglio_mode: IntaglioShaderMode::None,
            },
            Self::ConcaveMandrel => GemstoneFeatureFlags {
                webgl2_ldr: false,
                concave_mandrel: true,
                pleochroic: false,
                intaglio_mode: IntaglioShaderMode::None,
            },
            Self::Pleochroic => GemstoneFeatureFlags {
                webgl2_ldr: false,
                concave_mandrel: false,
                pleochroic: true,
                intaglio_mode: IntaglioShaderMode::None,
            },
            Self::DesktopFull => GemstoneFeatureFlags {
                webgl2_ldr: false,
                concave_mandrel: true,
                pleochroic: true,
                intaglio_mode: IntaglioShaderMode::None,
            },
            Self::Webgl2Full => GemstoneFeatureFlags {
                webgl2_ldr: true,
                concave_mandrel: true,
                pleochroic: true,
                intaglio_mode: IntaglioShaderMode::None,
            },
            Self::IntaglioFront => GemstoneFeatureFlags {
                webgl2_ldr: false,
                concave_mandrel: false,
                pleochroic: false,
                intaglio_mode: IntaglioShaderMode::Front,
            },
            Self::ReverseIntaglioHdr => GemstoneFeatureFlags {
                webgl2_ldr: false,
                concave_mandrel: false,
                pleochroic: false,
                intaglio_mode: IntaglioShaderMode::Reverse,
            },
            Self::ReverseIntaglioWebgl2 => GemstoneFeatureFlags {
                webgl2_ldr: true,
                concave_mandrel: false,
                pleochroic: false,
                intaglio_mode: IntaglioShaderMode::Reverse,
            },
            Self::EssexCrystalFull => GemstoneFeatureFlags {
                webgl2_ldr: false,
                concave_mandrel: true,
                pleochroic: true,
                intaglio_mode: IntaglioShaderMode::EssexCrystal,
            },
        }
    }

    /// Spectral band count compiled into this permutation.
    #[must_use]
    pub const fn spectral_bands(self) -> u32 {
        if self.feature_flags().webgl2_ldr {
            3
        } else {
            6
        }
    }

    /// Default max internal bounce count compiled into this permutation.
    #[must_use]
    pub const fn default_max_bounces(self) -> u32 {
        if self.feature_flags().webgl2_ldr {
            DEFAULT_WEBGL2_BOUNCES
        } else {
            DEFAULT_DESKTOP_BOUNCES
        }
    }
}

/// Compiled and `naga 30.0.2`-validated gemstone WESL shader artifact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompiledGemstoneShader {
    /// Selected permutation.
    pub permutation: GemstonePermutation,
    /// Logical module path.
    pub module_path: String,
    /// Resolved module paths in topological order.
    pub resolved_modules: Vec<String>,
    /// Final pure WGSL source emitted before `naga` validation.
    pub wgsl_source: String,
    /// Strict `naga 30.0.2` validation report (WGSL, SPIR-V, MSL).
    pub report: ShaderValidationReport,
}

/// Consolidated validation report across all [`GemstonePermutation::ALL`] variants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GemstoneShaderSuiteReport {
    /// Total permutations validated (expected `10`).
    pub total_permutations: usize,
    /// `true` when every permutation passed syntax hygiene and `naga 30.0.2` validation.
    pub all_valid: bool,
    /// Per-permutation reports in deterministic order.
    pub reports: Vec<ShaderValidationReport>,
}

/// Canonical `constants::...` map extending `ef_shader_lab` defaults with `GEM_RAY_EPS`.
#[must_use]
pub fn default_gemstone_constants() -> BTreeMap<String, String> {
    let mut map = WeslCompileOptions::default_constants();
    map.insert("GEM_RAY_EPS".to_owned(), "0.0001".to_owned());
    map
}

/// Compile and validate `gemstone_spectral_rt.wesl` for the requested permutation.
pub fn compile_gemstone_wesl(
    permutation: GemstonePermutation,
) -> Result<CompiledGemstoneShader, WeslError> {
    verify_wesl_syntax_hygiene(GEMSTONE_MODULE_PATH, WESL_GEMSTONE_SPECTRAL_RT)?;
    let flags = permutation.feature_flags();
    let mut extra_flags = BTreeMap::new();
    extra_flags.insert("WEBGL2_LDR".to_owned(), flags.webgl2_ldr);
    extra_flags.insert("CONCAVE_MANDREL".to_owned(), flags.concave_mandrel);
    extra_flags.insert("PLEOCHROIC".to_owned(), flags.pleochroic);
    let (intaglio, reverse_intaglio, essex_crystal) = flags.intaglio_mode.feature_tuple();
    extra_flags.insert("INTAGLIO".to_owned(), intaglio);
    extra_flags.insert("REVERSE_INTAGLIO".to_owned(), reverse_intaglio);
    extra_flags.insert("ESSEX_CRYSTAL".to_owned(), essex_crystal);
    let options = WeslCompileOptions {
        features: WeslFeatureFlags::default(),
        extra_flags,
        constants: default_gemstone_constants(),
    };
    let (wgsl_source, resolved_modules) = compile_wesl_source(
        GEMSTONE_MODULE_PATH,
        WESL_GEMSTONE_SPECTRAL_RT,
        &BTreeMap::new(),
        &options,
    )?;
    let label = format!("{}[{}]", GEMSTONE_MODULE_PATH, permutation.label());
    let report = validate_and_reflect_wgsl(&label, &wgsl_source)?;
    Ok(CompiledGemstoneShader {
        permutation,
        module_path: GEMSTONE_MODULE_PATH.to_owned(),
        resolved_modules,
        wgsl_source,
        report,
    })
}

/// Validate all ten [`GemstonePermutation::ALL`] variants via `naga 30.0.2`.
pub fn validate_all_gemstone_permutations() -> Result<GemstoneShaderSuiteReport, WeslError> {
    let mut reports = Vec::with_capacity(GemstonePermutation::ALL.len());
    for permutation in GemstonePermutation::ALL {
        reports.push(compile_gemstone_wesl(permutation)?.report);
    }
    Ok(GemstoneShaderSuiteReport {
        total_permutations: reports.len(),
        all_valid: true,
        reports,
    })
}
