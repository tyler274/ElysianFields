#![forbid(unsafe_code)]
//! Standalone modular Bevy `0.20.1` WESL shaders and `MaterialExtension` descriptors
//! for sheer/fishnet/lace hosiery optics, SDF-driven garter-strap skindentation,
//! wet-cloth response, and multi-layer parallax starry-void abyssal materials.

pub mod abyssal_material;
pub mod formal_proofs;
pub mod hosiery_material;

use std::collections::BTreeMap;

use bevy::app::{App, Plugin};
use bevy::asset::Assets;
use bevy::ecs::message::Message;
use bevy::ecs::resource::Resource;
use bevy::shader::Shader;
use ef_shader_lab::{
    ShaderValidationReport, WeslCompileOptions, WeslError, WeslFeatureFlags, compile_wesl_source,
    validate_and_reflect_wgsl, verify_wesl_syntax_hygiene,
};
use serde::{Deserialize, Serialize};

pub use abyssal_material::{
    ABYSSAL_REDUCED_MOTION_SCALE, ABYSSAL_SHADER_ASSET_PATH, ABYSSAL_SOLARI_GAIN,
    ABYSSAL_UNIFORM_BYTES, AbyssalLayerSample, AbyssalVoidMaterialExtension, AbyssalVoidParams,
    AbyssalVoidUniforms, evaluate_abyssal_layer_sample, evaluate_parallax_uv_offset,
    evaluate_rift_border_glow,
};
pub use hosiery_material::{
    CompressionBunchingSample, HOSIERY_SHADER_ASSET_PATH, HOSIERY_UNIFORM_BYTES,
    HosieryMaterialExtension, HosieryOpticalProfile, HosieryPatternKind, HosieryUniforms,
    MaterialParamError, SkindentationParams, SkindentationSample, WetnessResponse,
    evaluate_compression_bunching, evaluate_dual_lobe_sheen, evaluate_opacity,
    evaluate_skindentation_profile, evaluate_transmittance, evaluate_wetness_albedo,
};

/// Embedded native Bevy `0.20.1` WESL source for hosiery optics, wet cloth, and skindentation.
pub const WESL_HOSIERY_SKINDENTATION: &str =
    include_str!("../assets/shaders/hosiery_skindentation.wesl");

/// Embedded native Bevy `0.20.1` WESL source for multi-layer starry-void abyssal parallax.
pub const WESL_ABYSSAL_VOID_PARALLAX: &str =
    include_str!("../assets/shaders/abyssal_void_parallax.wesl");

/// Canonical module path for `hosiery_skindentation.wesl`.
pub const HOSIERY_MODULE_PATH: &str = "package::hosiery_skindentation";

/// Canonical module path for `abyssal_void_parallax.wesl`.
pub const ABYSSAL_MODULE_PATH: &str = "package::abyssal_void_parallax";

/// Compile-time `@if(...)` feature flags for `hosiery_skindentation.wesl` (`2^3 = 8` permutations).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct HosieryFeatureFlags {
    /// Enables live Solari bounce gain (`SOLARI_LIVE`).
    pub solari_live: bool,
    /// Enables vertex displacement under garter straps/cuffs (`SKINDENTATION_DISPLACE`).
    pub skindentation_displace: bool,
    /// Enables wet-cloth darkening and sheen preservation (`WET_CLOTH`).
    pub wet_cloth: bool,
}

impl HosieryFeatureFlags {
    /// Exhaustive list of all `8` feature permutations.
    #[must_use]
    pub const fn all_permutations() -> [Self; 8] {
        [
            Self {
                solari_live: false,
                skindentation_displace: false,
                wet_cloth: false,
            },
            Self {
                solari_live: true,
                skindentation_displace: false,
                wet_cloth: false,
            },
            Self {
                solari_live: false,
                skindentation_displace: true,
                wet_cloth: false,
            },
            Self {
                solari_live: true,
                skindentation_displace: true,
                wet_cloth: false,
            },
            Self {
                solari_live: false,
                skindentation_displace: false,
                wet_cloth: true,
            },
            Self {
                solari_live: true,
                skindentation_displace: false,
                wet_cloth: true,
            },
            Self {
                solari_live: false,
                skindentation_displace: true,
                wet_cloth: true,
            },
            Self {
                solari_live: true,
                skindentation_displace: true,
                wet_cloth: true,
            },
        ]
    }

    /// Deterministic compact permutation label.
    #[must_use]
    pub fn label(self) -> String {
        format!(
            "solari={}_displace={}_wet={}",
            u8::from(self.solari_live),
            u8::from(self.skindentation_displace),
            u8::from(self.wet_cloth),
        )
    }
}

/// Compile-time `@if(...)` feature flags for `abyssal_void_parallax.wesl` (`2^2 = 4` permutations).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct AbyssalFeatureFlags {
    /// Enables live Solari HDR emission boost (`SOLARI_LIVE`).
    pub solari_live: bool,
    /// Clamps turbulence drift speed for motion sensitivity (`REDUCED_MOTION`).
    pub reduced_motion: bool,
}

impl AbyssalFeatureFlags {
    /// Exhaustive list of all `4` feature permutations.
    #[must_use]
    pub const fn all_permutations() -> [Self; 4] {
        [
            Self {
                solari_live: false,
                reduced_motion: false,
            },
            Self {
                solari_live: true,
                reduced_motion: false,
            },
            Self {
                solari_live: false,
                reduced_motion: true,
            },
            Self {
                solari_live: true,
                reduced_motion: true,
            },
        ]
    }

    /// Deterministic compact permutation label.
    #[must_use]
    pub fn label(self) -> String {
        format!(
            "solari={}_reduced={}",
            u8::from(self.solari_live),
            u8::from(self.reduced_motion),
        )
    }
}

/// Compiled and `naga 30.0.2`-validated WESL shader output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompiledWeslArtifact {
    /// Logical shader module path.
    pub module_path: String,
    /// Feature permutation label.
    pub feature_label: String,
    /// Resolved dependency module paths in topological order.
    pub resolved_modules: Vec<String>,
    /// Final pure WGSL source emitted before `naga` validation.
    pub wgsl_source: String,
    /// Strict `naga 30.0.2` validation report (WGSL, SPIR-V, MSL).
    pub report: ShaderValidationReport,
}

/// Consolidated validation summary spanning all 12 permutations (8 hosiery + 4 abyssal).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrateShaderSuiteReport {
    /// Number of hosiery permutations validated (expected `8`).
    pub hosiery_permutations: usize,
    /// Number of abyssal void permutations validated (expected `4`).
    pub abyssal_permutations: usize,
    /// Total `naga 30.0.2` validations completed (expected `12`).
    pub total_permutations: usize,
    /// `true` when all syntax hygiene and backend compiles succeeded.
    pub all_valid: bool,
    /// Per-permutation validation reports.
    pub reports: Vec<ShaderValidationReport>,
}

/// Canonical `constants::...` map extending `ef_shader_lab` defaults with `HALF_SQRT3`.
#[must_use]
pub fn default_wesl_constants() -> BTreeMap<String, String> {
    let mut map = WeslCompileOptions::default_constants();
    map.insert("HALF_SQRT3".to_owned(), "0.86602540".to_owned());
    map
}

/// Compile and strictly validate `hosiery_skindentation.wesl` for a specific feature permutation.
pub fn compile_hosiery_wesl(flags: HosieryFeatureFlags) -> Result<CompiledWeslArtifact, WeslError> {
    verify_wesl_syntax_hygiene(HOSIERY_MODULE_PATH, WESL_HOSIERY_SKINDENTATION)?;
    let mut extra_flags = BTreeMap::new();
    extra_flags.insert(
        "SKINDENTATION_DISPLACE".to_owned(),
        flags.skindentation_displace,
    );
    extra_flags.insert("WET_CLOTH".to_owned(), flags.wet_cloth);
    let options = WeslCompileOptions {
        features: WeslFeatureFlags {
            solari_live: flags.solari_live,
            hosiery_aniso: false,
            reduced_motion: false,
        },
        extra_flags,
        constants: default_wesl_constants(),
    };
    let (wgsl_source, resolved_modules) = compile_wesl_source(
        HOSIERY_MODULE_PATH,
        WESL_HOSIERY_SKINDENTATION,
        &BTreeMap::new(),
        &options,
    )?;
    let feature_label = flags.label();
    let label = format!("{HOSIERY_MODULE_PATH}[{feature_label}]");
    let report = validate_and_reflect_wgsl(&label, &wgsl_source)?;
    Ok(CompiledWeslArtifact {
        module_path: HOSIERY_MODULE_PATH.to_owned(),
        feature_label,
        resolved_modules,
        wgsl_source,
        report,
    })
}

/// Compile and strictly validate `abyssal_void_parallax.wesl` for a specific feature permutation.
pub fn compile_abyssal_wesl(flags: AbyssalFeatureFlags) -> Result<CompiledWeslArtifact, WeslError> {
    verify_wesl_syntax_hygiene(ABYSSAL_MODULE_PATH, WESL_ABYSSAL_VOID_PARALLAX)?;
    let options = WeslCompileOptions {
        features: WeslFeatureFlags {
            solari_live: flags.solari_live,
            hosiery_aniso: false,
            reduced_motion: flags.reduced_motion,
        },
        extra_flags: BTreeMap::new(),
        constants: default_wesl_constants(),
    };
    let (wgsl_source, resolved_modules) = compile_wesl_source(
        ABYSSAL_MODULE_PATH,
        WESL_ABYSSAL_VOID_PARALLAX,
        &BTreeMap::new(),
        &options,
    )?;
    let feature_label = flags.label();
    let label = format!("{ABYSSAL_MODULE_PATH}[{feature_label}]");
    let report = validate_and_reflect_wgsl(&label, &wgsl_source)?;
    Ok(CompiledWeslArtifact {
        module_path: ABYSSAL_MODULE_PATH.to_owned(),
        feature_label,
        resolved_modules,
        wgsl_source,
        report,
    })
}

/// Validate all 8 feature permutations of `hosiery_skindentation.wesl`.
pub fn validate_all_hosiery_permutations() -> Result<Vec<ShaderValidationReport>, WeslError> {
    let mut reports = Vec::with_capacity(8);
    for flags in HosieryFeatureFlags::all_permutations() {
        reports.push(compile_hosiery_wesl(flags)?.report);
    }
    Ok(reports)
}

/// Validate all 4 feature permutations of `abyssal_void_parallax.wesl`.
pub fn validate_all_abyssal_permutations() -> Result<Vec<ShaderValidationReport>, WeslError> {
    let mut reports = Vec::with_capacity(4);
    for flags in AbyssalFeatureFlags::all_permutations() {
        reports.push(compile_abyssal_wesl(flags)?.report);
    }
    Ok(reports)
}

/// Validate both `.wesl` shaders across all 12 `@if(...)` permutations via `naga 30.0.2`.
pub fn validate_all_crate_shaders() -> Result<CrateShaderSuiteReport, WeslError> {
    let hosiery = validate_all_hosiery_permutations()?;
    let abyssal = validate_all_abyssal_permutations()?;
    let hosiery_permutations = hosiery.len();
    let abyssal_permutations = abyssal.len();
    let mut reports = Vec::with_capacity(hosiery_permutations + abyssal_permutations);
    reports.extend(hosiery);
    reports.extend(abyssal);
    let total_permutations = reports.len();
    Ok(CrateShaderSuiteReport {
        hosiery_permutations,
        abyssal_permutations,
        total_permutations,
        all_valid: true,
        reports,
    })
}

/// Headless-safe ECS message emitted when a hosiery or abyssal preset descriptor is registered.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct MaterialDescriptorRegistered {
    /// Logical material preset key.
    pub key: String,
    /// Shader module path backing this preset.
    pub module_path: String,
}

/// Headless-safe ECS resource summarizing registered WESL shaders and material presets.
#[derive(Resource, Debug, Clone)]
pub struct WeslHosieryRegistry {
    /// Offline `naga 30.0.2` validation report across all 12 permutations.
    pub suite_report: CrateShaderSuiteReport,
    /// Default hosiery feature permutation loaded into `Assets<Shader>`.
    pub hosiery_features: HosieryFeatureFlags,
    /// Default abyssal void feature permutation loaded into `Assets<Shader>`.
    pub abyssal_features: AbyssalFeatureFlags,
    /// Registered shader asset handles by logical module path.
    pub shader_count: usize,
    /// Number of registered material descriptor presets.
    pub preset_count: usize,
}

/// Headless-safe Bevy `0.20.1` plugin registering `HosieryMaterialExtension`,
/// `AbyssalVoidMaterialExtension`, compiled WGSL shader assets, and metadata resources
/// without requiring a GPU device or window.
#[derive(Debug, Clone, Copy)]
pub struct BevyWeslHosieryPlugin {
    /// Default feature flags compiled for `hosiery_skindentation.wesl`.
    pub hosiery_features: HosieryFeatureFlags,
    /// Default feature flags compiled for `abyssal_void_parallax.wesl`.
    pub abyssal_features: AbyssalFeatureFlags,
}

impl Default for BevyWeslHosieryPlugin {
    fn default() -> Self {
        Self {
            hosiery_features: HosieryFeatureFlags {
                solari_live: false,
                skindentation_displace: true,
                wet_cloth: true,
            },
            abyssal_features: AbyssalFeatureFlags {
                solari_live: false,
                reduced_motion: false,
            },
        }
    }
}

impl Plugin for BevyWeslHosieryPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<Assets<Shader>>() {
            app.init_resource::<Assets<Shader>>();
        }
        if !app
            .world()
            .contains_resource::<Assets<HosieryMaterialExtension>>()
        {
            app.init_resource::<Assets<HosieryMaterialExtension>>();
        }
        if !app
            .world()
            .contains_resource::<Assets<AbyssalVoidMaterialExtension>>()
        {
            app.init_resource::<Assets<AbyssalVoidMaterialExtension>>();
        }

        let suite_report =
            validate_all_crate_shaders().expect("WESL hosiery/abyssal shaders must validate");
        let hosiery_compiled = compile_hosiery_wesl(self.hosiery_features)
            .expect("default hosiery WESL compilation must succeed");
        let abyssal_compiled = compile_abyssal_wesl(self.abyssal_features)
            .expect("default abyssal WESL compilation must succeed");

        {
            let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
            let _ = shaders.add(Shader::from_wgsl(
                hosiery_compiled.wgsl_source,
                HOSIERY_SHADER_ASSET_PATH.to_owned(),
            ));
            let _ = shaders.add(Shader::from_wgsl(
                abyssal_compiled.wgsl_source,
                ABYSSAL_SHADER_ASSET_PATH.to_owned(),
            ));
        }

        let preset_count = {
            let mut hosiery_assets = app
                .world_mut()
                .resource_mut::<Assets<HosieryMaterialExtension>>();
            let _ = hosiery_assets.add(HosieryMaterialExtension::default());
            let mut abyssal_assets = app
                .world_mut()
                .resource_mut::<Assets<AbyssalVoidMaterialExtension>>();
            let _ = abyssal_assets.add(AbyssalVoidMaterialExtension::default());
            2
        };

        app.add_message::<MaterialDescriptorRegistered>()
            .insert_resource(WeslHosieryRegistry {
                suite_report,
                hosiery_features: self.hosiery_features,
                abyssal_features: self.abyssal_features,
                shader_count: 2,
                preset_count,
            });
    }
}
