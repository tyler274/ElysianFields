//! Opt-in Bevy `0.20.1` plugin registering `naga`-validated WGSL shaders from
//! [`ef_shader_lab`](crate) into Bevy's `Assets<Shader>` registry (`bevy_asset` / `bevy_pbr`).
//!
//! Offline `naga 30.0.2` validation remains mandatory and fails closed before any shader
//! asset handle is inserted into the ECS world.

use std::collections::BTreeMap;

use bevy::app::{App, Plugin, Update};
use bevy::asset::{Assets, Handle};
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::ResMut;
use bevy::shader::Shader;

use crate::catalog::{
    CLOTH_HAIR_COMPUTE_SHADERS, PATHTRACE_TABLETOP_SHADERS, ShaderId, ShaderSuiteReport,
    validate_all_shaders, validate_cloth_hair_compute_shaders,
};
use crate::reflector::{ShaderValidationReport, validate_and_reflect_wgsl};

/// Ordered [`Update`] stages registered by [`ShaderLabBevyPlugin`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShaderLabSystemSet {
    /// Validate incoming custom WGSL sources through the offline `naga` validator.
    Validate,
    /// Register validated [`Shader`] assets into [`Assets<Shader>`].
    RegisterAssets,
}

/// Requests offline `naga` validation and Bevy `Assets<Shader>` registration of a WGSL source.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct RegisterCustomWgslCommand {
    /// Logical shader filename / asset path identifier.
    pub name: String,
    /// WGSL source code text to validate and register.
    pub source: String,
}

/// ECS resource holding the `naga` validation reports and Bevy `Handle<Shader>` registry.
#[derive(Resource, Debug, Clone)]
pub struct ShaderLabCatalogResource {
    /// Offline `naga` validation report spanning all 9 canonical [`ShaderId::ALL`] shaders.
    pub suite_report: ShaderSuiteReport,
    /// Map from shader name to registered Bevy [`Handle<Shader>`].
    pub registered_handles: BTreeMap<String, Handle<Shader>>,
    /// Validation reports for accepted custom WGSL shaders and optional suites.
    pub extra_reports: BTreeMap<String, ShaderValidationReport>,
    /// Total count of validated shaders currently registered in `Assets<Shader>`.
    pub registered_count: usize,
    /// Whether the canonical 9-shader `naga` suite passed offline validation.
    pub naga_validated_ok: bool,
    /// Most recent validation error string when a custom WGSL command failed closed.
    pub last_error: Option<String>,
    /// Pending validated custom shaders awaiting asset insertion during [`ShaderLabSystemSet::RegisterAssets`].
    pending_registrations: Vec<(String, String)>,
}

/// Constructs a Bevy `0.20.1` [`Shader`] asset directly from validated WGSL text.
#[must_use]
pub fn build_bevy_shader(name: &str, source: &str) -> Shader {
    Shader::from_wgsl(source.to_owned(), format!("ef-shader-lab://{name}"))
}

/// Opt-in Bevy `0.20.1` plugin validating canonical WGSL shaders offline with `naga`
/// and registering them into `Assets<Shader>` for `bevy_pbr` / `bevy_render` consumption.
#[derive(Debug, Clone, Copy)]
pub struct ShaderLabBevyPlugin {
    /// Also validate and register the G40 cloth/hair compute shaders (`xpbd_cloth_solve`, `lss_hair_strand_step`).
    pub include_cloth_hair_compute: bool,
    /// Also validate and register the G43 path-traced tabletop shaders.
    pub include_pathtrace_tabletop: bool,
}

impl Default for ShaderLabBevyPlugin {
    fn default() -> Self {
        Self {
            include_cloth_hair_compute: true,
            include_pathtrace_tabletop: true,
        }
    }
}

impl ShaderLabBevyPlugin {
    /// Registers only the 9 canonical [`ShaderId::ALL`] shaders.
    #[must_use]
    pub const fn canonical_only() -> Self {
        Self {
            include_cloth_hair_compute: false,
            include_pathtrace_tabletop: false,
        }
    }
}

impl Plugin for ShaderLabBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<Assets<Shader>>() {
            app.init_resource::<Assets<Shader>>();
        }

        let suite_report = validate_all_shaders()
            .expect("canonical 9-shader catalog must pass offline naga validation");
        let naga_validated_ok = suite_report.all_valid;

        let mut registered_handles = BTreeMap::new();
        let mut extra_reports = BTreeMap::new();
        {
            let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
            for id in ShaderId::ALL {
                let handle = shaders.add(build_bevy_shader(id.name(), id.source()));
                registered_handles.insert(id.name().to_owned(), handle);
            }

            if self.include_cloth_hair_compute
                && let Ok(reports) = validate_cloth_hair_compute_shaders()
            {
                for ((name, source), report) in CLOTH_HAIR_COMPUTE_SHADERS.iter().zip(reports) {
                    let handle = shaders.add(build_bevy_shader(name, source));
                    registered_handles.insert((*name).to_owned(), handle);
                    extra_reports.insert((*name).to_owned(), report);
                }
            }

            if self.include_pathtrace_tabletop {
                for (name, source) in PATHTRACE_TABLETOP_SHADERS {
                    if let Ok(report) = validate_and_reflect_wgsl(name, source) {
                        let handle = shaders.add(build_bevy_shader(name, source));
                        registered_handles.insert(name.to_owned(), handle);
                        extra_reports.insert(name.to_owned(), report);
                    }
                }
            }
        }

        let registered_count = registered_handles.len();
        if !app.world().contains_resource::<ShaderLabCatalogResource>() {
            app.insert_resource(ShaderLabCatalogResource {
                suite_report,
                registered_handles,
                extra_reports,
                registered_count,
                naga_validated_ok,
                last_error: None,
                pending_registrations: Vec::new(),
            });
        }

        app.add_message::<RegisterCustomWgslCommand>()
            .configure_sets(
                Update,
                ShaderLabSystemSet::Validate.before(ShaderLabSystemSet::RegisterAssets),
            )
            .add_systems(
                Update,
                validate_custom_wgsl_commands.in_set(ShaderLabSystemSet::Validate),
            )
            .add_systems(
                Update,
                register_validated_custom_shaders.in_set(ShaderLabSystemSet::RegisterAssets),
            );
    }
}

fn validate_custom_wgsl_commands(
    mut commands: MessageReader<RegisterCustomWgslCommand>,
    mut catalog: ResMut<ShaderLabCatalogResource>,
) {
    for cmd in commands.read() {
        match validate_and_reflect_wgsl(&cmd.name, &cmd.source) {
            Ok(report) => {
                catalog.extra_reports.insert(cmd.name.clone(), report);
                catalog
                    .pending_registrations
                    .push((cmd.name.clone(), cmd.source.clone()));
                catalog.last_error = None;
            }
            Err(err) => {
                catalog.last_error = Some(err.to_string());
            }
        }
    }
}

fn register_validated_custom_shaders(
    mut catalog: ResMut<ShaderLabCatalogResource>,
    mut shaders: ResMut<Assets<Shader>>,
) {
    if catalog.pending_registrations.is_empty() {
        return;
    }
    let pending = std::mem::take(&mut catalog.pending_registrations);
    for (name, source) in pending {
        let handle = shaders.add(build_bevy_shader(&name, &source));
        catalog.registered_handles.insert(name, handle);
    }
    catalog.registered_count = catalog.registered_handles.len();
}
