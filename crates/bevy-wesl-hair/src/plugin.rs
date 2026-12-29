//! Headless-safe Bevy `0.20.1` plugin, material descriptors, and shader registry.

use bevy::app::{App, Plugin};
use bevy::asset::Assets;
use bevy::ecs::message::Message;
use bevy::ecs::resource::Resource;
use bevy::shader::Shader;
use serde::{Deserialize, Serialize};

use crate::presets::HairPreset;
use crate::uniforms::{HAIR_SHADER_ASSET_PATH, HairMaterialExtension, HairMaterialUniforms};
use crate::{
    HairPermutation, HairShaderSuiteReport, compile_hair_wesl, validate_all_hair_permutations,
};

/// Material descriptor binding a built-in [`HairPreset`], shader permutation, and packed uniforms.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HairMaterialDescriptor {
    /// Logical material key.
    pub key: String,
    /// Built-in optical preset.
    pub preset: HairPreset,
    /// Target shader permutation.
    pub permutation: HairPermutation,
    /// Packed 224-byte GPU uniform payload.
    pub uniforms: HairMaterialUniforms,
}

impl HairMaterialDescriptor {
    /// Build a material descriptor for the given preset and permutation.
    #[must_use]
    pub fn from_preset(preset: HairPreset, permutation: HairPermutation) -> Self {
        Self {
            key: format!("{}_{}", preset.key(), permutation.label()),
            preset,
            permutation,
            uniforms: preset.to_uniforms(),
        }
    }
}

/// Headless-safe ECS message emitted when a hair material descriptor is registered.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct HairDescriptorRegistered {
    /// Logical descriptor key.
    pub key: String,
    /// Target permutation label.
    pub permutation_label: String,
}

/// Headless-safe ECS resource summarizing validated WESL hair permutations and presets.
#[derive(Resource, Debug, Clone)]
pub struct HairShaderRegistry {
    /// Offline `naga 30.0.2` validation report spanning all 8 permutations.
    pub suite_report: HairShaderSuiteReport,
    /// Primary shader permutation registered into `Assets<Shader>`.
    pub default_permutation: HairPermutation,
    /// Number of compiled shader assets registered into `Assets<Shader>`.
    pub shader_count: usize,
    /// Built-in material descriptors seeded during plugin build.
    pub descriptors: Vec<HairMaterialDescriptor>,
}

/// Headless-safe Bevy `0.20.1` plugin registering `HairMaterialExtension`, compiled WGSL
/// shader assets, and all six hair presets without requiring a GPU device or window.
#[derive(Debug, Clone, Copy)]
pub struct BevyWeslHairPlugin {
    /// Primary shader permutation loaded into `Assets<Shader>`.
    pub default_permutation: HairPermutation,
}

impl Default for BevyWeslHairPlugin {
    fn default() -> Self {
        Self {
            default_permutation: HairPermutation::DesktopStrandHdr,
        }
    }
}

impl Plugin for BevyWeslHairPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<Assets<Shader>>() {
            app.init_resource::<Assets<Shader>>();
        }
        if !app
            .world()
            .contains_resource::<Assets<HairMaterialExtension>>()
        {
            app.init_resource::<Assets<HairMaterialExtension>>();
        }

        let suite_report =
            validate_all_hair_permutations().expect("hair WESL permutations must validate");
        let primary = compile_hair_wesl(self.default_permutation)
            .expect("default hair WESL permutation must compile");
        let webgl2 = compile_hair_wesl(HairPermutation::Webgl2CardsLdr)
            .expect("webgl2 cards hair WESL permutation must compile");

        {
            let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
            let _ = shaders.add(Shader::from_wgsl(
                primary.wgsl_source,
                HAIR_SHADER_ASSET_PATH.to_owned(),
            ));
            let _ = shaders.add(Shader::from_wgsl(
                webgl2.wgsl_source,
                format!("{HAIR_SHADER_ASSET_PATH}?variant=webgl2_cards_ldr"),
            ));
        }

        let descriptors: Vec<HairMaterialDescriptor> = HairPreset::ALL
            .into_iter()
            .map(|preset| HairMaterialDescriptor::from_preset(preset, self.default_permutation))
            .collect();

        {
            let mut materials = app
                .world_mut()
                .resource_mut::<Assets<HairMaterialExtension>>();
            for desc in &descriptors {
                let _ = materials.add(HairMaterialExtension {
                    uniforms: desc.uniforms,
                });
            }
        }

        app.add_message::<HairDescriptorRegistered>()
            .insert_resource(HairShaderRegistry {
                suite_report,
                default_permutation: self.default_permutation,
                shader_count: 2,
                descriptors,
            });
    }
}
