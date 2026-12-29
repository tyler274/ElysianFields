//! Headless-safe Bevy `0.20.1` plugin, material descriptors, and shader registry.

use bevy::app::{App, Plugin};
use bevy::asset::Assets;
use bevy::ecs::message::Message;
use bevy::ecs::resource::Resource;
use bevy::shader::Shader;
use serde::{Deserialize, Serialize};

use crate::presets::{PresetDomain, WetnessPreset};
use crate::uniforms::{
    PUDDLE_SHADER_ASSET_PATH, PuddleMaterialExtension, WEATHER_FX_SHADER_ASSET_PATH,
    WETNESS_SHADER_ASSET_PATH, WeatherFxMaterialExtension, WetnessMaterialExtension,
};
use crate::{
    WetnessPermutation, WetnessShaderSuiteReport, compile_wetness_wesl,
    validate_all_wetness_permutations,
};

/// Material descriptor binding a built-in [`WetnessPreset`] and target WESL permutation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WetnessMaterialDescriptor {
    /// Logical material key.
    pub key: String,
    /// Built-in preset identifier.
    pub preset: WetnessPreset,
    /// Shader domain (character, ground, weather FX).
    pub domain: PresetDomain,
    /// Target shader permutation.
    pub permutation: WetnessPermutation,
}

impl WetnessMaterialDescriptor {
    /// Build a descriptor using the preset's recommended shader permutation.
    #[must_use]
    pub fn from_preset(preset: WetnessPreset) -> Self {
        let permutation = preset.default_permutation();
        Self {
            key: format!("{}_{}", preset.key(), permutation.label()),
            preset,
            domain: preset.domain(),
            permutation,
        }
    }
}

/// Headless-safe ECS message emitted when a wetness material descriptor is registered.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct WetnessDescriptorRegistered {
    /// Logical descriptor key.
    pub key: String,
    /// Target permutation label.
    pub permutation_label: String,
}

/// Headless-safe ECS resource summarizing validated WESL wetness permutations and presets.
#[derive(Resource, Debug, Clone)]
pub struct WetnessShaderRegistry {
    /// Offline `naga 30.0.2` validation report spanning all 10 permutations.
    pub suite_report: WetnessShaderSuiteReport,
    /// Number of compiled shader assets registered into `Assets<Shader>`.
    pub shader_count: usize,
    /// Built-in material descriptors seeded during plugin build.
    pub descriptors: Vec<WetnessMaterialDescriptor>,
}

/// Headless-safe Bevy `0.20.1` plugin registering wetness, puddle, and weather FX
/// `MaterialExtension` assets, compiled WGSL shader assets, and all eight presets
/// without requiring a GPU device or window.
#[derive(Debug, Clone, Copy, Default)]
pub struct BevyWeslWetnessPlugin;

impl Plugin for BevyWeslWetnessPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<Assets<Shader>>() {
            app.init_resource::<Assets<Shader>>();
        }
        if !app
            .world()
            .contains_resource::<Assets<WetnessMaterialExtension>>()
        {
            app.init_resource::<Assets<WetnessMaterialExtension>>();
        }
        if !app
            .world()
            .contains_resource::<Assets<PuddleMaterialExtension>>()
        {
            app.init_resource::<Assets<PuddleMaterialExtension>>();
        }
        if !app
            .world()
            .contains_resource::<Assets<WeatherFxMaterialExtension>>()
        {
            app.init_resource::<Assets<WeatherFxMaterialExtension>>();
        }

        let suite_report =
            validate_all_wetness_permutations().expect("wetness WESL permutations must validate");

        let char_primary = compile_wetness_wesl(WetnessPermutation::CharacterHybridHdr)
            .expect("character hybrid wetness WESL must compile");
        let char_ldr = compile_wetness_wesl(WetnessPermutation::CharacterHybridLdr)
            .expect("character hybrid LDR wetness WESL must compile");
        let puddle_primary = compile_wetness_wesl(WetnessPermutation::GroundPuddlesRipplesHdr)
            .expect("ground puddle WESL must compile");
        let rain_primary = compile_wetness_wesl(WetnessPermutation::WeatherRainStreaksHdr)
            .expect("rain streaks WESL must compile");
        let bolt_ldr = compile_wetness_wesl(WetnessPermutation::WeatherLightningBoltLdr)
            .expect("lightning bolt WESL must compile");

        {
            let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
            let _ = shaders.add(Shader::from_wgsl(
                char_primary.wgsl_source,
                WETNESS_SHADER_ASSET_PATH.to_owned(),
            ));
            let _ = shaders.add(Shader::from_wgsl(
                char_ldr.wgsl_source,
                format!("{WETNESS_SHADER_ASSET_PATH}?variant=hybrid_ldr"),
            ));
            let _ = shaders.add(Shader::from_wgsl(
                puddle_primary.wgsl_source,
                PUDDLE_SHADER_ASSET_PATH.to_owned(),
            ));
            let _ = shaders.add(Shader::from_wgsl(
                rain_primary.wgsl_source,
                WEATHER_FX_SHADER_ASSET_PATH.to_owned(),
            ));
            let _ = shaders.add(Shader::from_wgsl(
                bolt_ldr.wgsl_source,
                format!("{WEATHER_FX_SHADER_ASSET_PATH}?variant=lightning_bolt_ldr"),
            ));
        }

        let descriptors: Vec<WetnessMaterialDescriptor> = WetnessPreset::ALL
            .into_iter()
            .map(WetnessMaterialDescriptor::from_preset)
            .collect();

        for preset in WetnessPreset::ALL {
            if let Some(uniforms) = preset.to_wetness_uniforms() {
                let mut assets = app
                    .world_mut()
                    .resource_mut::<Assets<WetnessMaterialExtension>>();
                let _ = assets.add(WetnessMaterialExtension { uniforms });
            }
            if let Some(uniforms) = preset.to_puddle_uniforms() {
                let mut assets = app
                    .world_mut()
                    .resource_mut::<Assets<PuddleMaterialExtension>>();
                let _ = assets.add(PuddleMaterialExtension { uniforms });
            }
            if let Some(uniforms) = preset.to_weather_fx_uniforms() {
                let mut assets = app
                    .world_mut()
                    .resource_mut::<Assets<WeatherFxMaterialExtension>>();
                let _ = assets.add(WeatherFxMaterialExtension { uniforms });
            }
        }

        app.add_message::<WetnessDescriptorRegistered>()
            .insert_resource(WetnessShaderRegistry {
                suite_report,
                shader_count: 5,
                descriptors,
            });
    }
}
