#![cfg(feature = "bevy-plugin")]

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::asset::{AssetPlugin, Assets};
use bevy::shader::Shader;
use ef_shader_lab::{
    RegisterCustomWgslCommand, ShaderId, ShaderLabBevyPlugin, ShaderLabCatalogResource,
};

const VALID_CUSTOM_WGSL: &str = r#"
@group(0) @binding(0) var<uniform> scale: vec4<f32>;
@compute @workgroup_size(1)
fn main() {
    let _v = scale.x;
}
"#;

#[test]
fn plugin_validates_and_registers_all_canonical_wgsl_shaders() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.add_plugins(ShaderLabBevyPlugin::canonical_only());
    app.update();

    let catalog = app.world().resource::<ShaderLabCatalogResource>();
    let shaders = app.world().resource::<Assets<Shader>>();
    assert!(catalog.naga_validated_ok);
    assert!(catalog.suite_report.all_valid);
    assert_eq!(catalog.registered_count, ShaderId::ALL.len());
    for id in ShaderId::ALL {
        let handle = catalog
            .registered_handles
            .get(id.name())
            .expect("canonical shader handle must exist");
        assert!(shaders.get(handle).is_some());
    }
}

#[test]
fn plugin_registers_optional_compute_and_pathtrace_suites() {
    let mut app = App::new();
    app.add_plugins(ShaderLabBevyPlugin::default());
    app.update();

    let catalog = app.world().resource::<ShaderLabCatalogResource>();
    assert!(catalog.naga_validated_ok);
    assert_eq!(catalog.registered_count, 13);
    assert!(
        catalog
            .registered_handles
            .contains_key("xpbd_cloth_solve.wgsl")
    );
    assert!(
        catalog
            .registered_handles
            .contains_key("tabletop_card_pathtrace.wgsl")
    );
}

#[test]
fn custom_wgsl_validates_offline_and_rejects_broken_sources() {
    let mut app = App::new();
    app.add_plugins(ShaderLabBevyPlugin::canonical_only());

    app.world_mut().write_message(RegisterCustomWgslCommand {
        name: "broken.wgsl".to_owned(),
        source: "fn bad( -> vec4<f32> { return 1; }".to_owned(),
    });
    app.update();

    {
        let catalog = app.world().resource::<ShaderLabCatalogResource>();
        assert!(catalog.last_error.is_some());
        assert!(!catalog.registered_handles.contains_key("broken.wgsl"));
    }

    app.world_mut().write_message(RegisterCustomWgslCommand {
        name: "custom_ok.wgsl".to_owned(),
        source: VALID_CUSTOM_WGSL.to_owned(),
    });
    app.update();

    let catalog = app.world().resource::<ShaderLabCatalogResource>();
    let shaders = app.world().resource::<Assets<Shader>>();
    assert!(catalog.last_error.is_none());
    let handle = catalog
        .registered_handles
        .get("custom_ok.wgsl")
        .expect("valid custom shader must be registered");
    assert!(shaders.get(handle).is_some());
}
