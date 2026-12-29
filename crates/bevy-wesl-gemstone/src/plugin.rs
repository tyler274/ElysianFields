//! Headless-safe Bevy `0.20.1` plugin, material descriptor, and permutation registry.

use bevy::app::{App, Plugin};
use bevy::asset::Assets;
use bevy::ecs::message::Message;
use bevy::ecs::resource::Resource;
use bevy::shader::Shader;
use serde::{Deserialize, Serialize};

use crate::presets::GemstoneOpticalPreset;
use crate::uniforms::GemstonePlaneUniforms;
use crate::{
    GemstonePermutation, GemstoneShaderSuiteReport, compile_gemstone_wesl,
    validate_all_gemstone_permutations,
};

/// Canonical embedded shader asset URI for `gemstone_spectral_rt.wesl`.
pub const GEMSTONE_SHADER_ASSET_PATH: &str =
    "embedded://bevy_wesl_gemstone/gemstone_spectral_rt.wesl";

/// Material descriptor binding a mineral preset, shader permutation, and packed plane uniforms.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GemstoneMaterialDescriptor {
    /// Logical material key.
    pub key: String,
    /// Selected optical mineral preset.
    pub preset: GemstoneOpticalPreset,
    /// Target shader permutation.
    pub permutation: GemstonePermutation,
    /// Packed 2480-byte GPU uniform payload.
    pub uniforms: GemstonePlaneUniforms,
}

impl GemstoneMaterialDescriptor {
    /// Create a descriptor from a mineral preset and target permutation.
    #[must_use]
    pub fn from_preset(preset: GemstoneOpticalPreset, permutation: GemstonePermutation) -> Self {
        let webgl2_ldr = permutation.feature_flags().webgl2_ldr;
        let uniforms = preset.to_uniforms(webgl2_ldr);
        Self {
            key: format!("{}_{}", preset.key(), permutation.label()),
            preset,
            permutation,
            uniforms,
        }
    }
}

/// ECS message emitted when a gemstone material descriptor is registered.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct GemstoneDescriptorRegistered {
    /// Logical descriptor key.
    pub key: String,
    /// Target permutation label.
    pub permutation_label: String,
}

/// Headless-safe ECS resource caching validation reports and loaded shader count.
#[derive(Resource, Debug, Clone)]
pub struct GemstoneShaderRegistry {
    /// Offline `naga 30.0.2` validation report spanning all permutations.
    pub suite_report: GemstoneShaderSuiteReport,
    /// Default shader permutation loaded into `Assets<Shader>`.
    pub default_permutation: GemstonePermutation,
    /// Number of compiled shader assets registered into `Assets<Shader>`.
    pub shader_count: usize,
    /// Built-in material descriptors seeded during plugin startup.
    pub descriptors: Vec<GemstoneMaterialDescriptor>,
}

/// Headless-safe Bevy `0.20.1` plugin registering compiled `gemstone_spectral_rt.wesl`
/// shaders and default mineral descriptors without requiring a GPU device or window.
#[derive(Debug, Clone, Copy)]
pub struct BevyGemstonePlugin {
    /// Primary shader permutation loaded into `Assets<Shader>`.
    pub default_permutation: GemstonePermutation,
}

impl Default for BevyGemstonePlugin {
    fn default() -> Self {
        Self {
            default_permutation: GemstonePermutation::DesktopHdr,
        }
    }
}

impl Plugin for BevyGemstonePlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<Assets<Shader>>() {
            app.init_resource::<Assets<Shader>>();
        }

        let suite_report = validate_all_gemstone_permutations()
            .expect("gemstone spectral WESL permutations must validate");
        let primary = compile_gemstone_wesl(self.default_permutation)
            .expect("default gemstone WESL permutation must compile");
        let webgl2 = compile_gemstone_wesl(GemstonePermutation::Webgl2Ldr)
            .expect("webgl2 gemstone WESL permutation must compile");

        {
            let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
            let _ = shaders.add(Shader::from_wgsl(
                primary.wgsl_source,
                GEMSTONE_SHADER_ASSET_PATH.to_owned(),
            ));
            let _ = shaders.add(Shader::from_wgsl(
                webgl2.wgsl_source,
                format!("{GEMSTONE_SHADER_ASSET_PATH}?variant=webgl2_ldr"),
            ));
        }

        let descriptors: Vec<GemstoneMaterialDescriptor> = GemstoneOpticalPreset::ALL
            .into_iter()
            .map(|preset| GemstoneMaterialDescriptor::from_preset(preset, self.default_permutation))
            .collect();

        app.add_message::<GemstoneDescriptorRegistered>()
            .insert_resource(GemstoneShaderRegistry {
                suite_report,
                default_permutation: self.default_permutation,
                shader_count: 2,
                descriptors,
            });
    }
}
