//! Opt-in Bevy `0.20.1` plugin exposing compiled [`CompiledGpuPassGraph`] render-pass
//! descriptors and packed 16-byte-aligned [`HosieryUniformBlock`] parameters mapped onto
//! upstream `bevy::render` (`TextureFormat`, `RenderApp`).

use bevy::app::{App, Plugin, Update};
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::ResMut;
use bevy::pbr::PbrPlugin;
use bevy::render::RenderApp;
use bevy::render::render_resource::TextureFormat;
use ef_render_viewport_plan::{HosieryWeaveKind, PlatformRenderTarget, plan_viewport_render_graph};

use crate::descriptors::{
    CompiledGpuPassGraph, TextureFormatDesc, compile_pass_descriptors, validate_pass_descriptors,
};
use crate::hosiery_uniforms::{HosieryUniformBlock, build_hosiery_uniform_block};

/// Summary of a pass's Bevy [`TextureFormat`] attachments (color targets + optional depth).
pub type PassFormatSummary = (String, Vec<TextureFormat>, Option<TextureFormat>);

/// Ordered [`Update`] stages registered by [`ViewportWgpuBridgeBevyPlugin`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ViewportWgpuSystemSet {
    /// Apply target platform and hosiery weave commands.
    ApplyCommands,
    /// Re-validate compiled pass descriptors against target compatibility rules.
    Validate,
}

/// Switches the active [`PlatformRenderTarget`], viewport dimensions, and hero count.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectViewportTargetCommand {
    /// Target rendering backend profile.
    pub target: PlatformRenderTarget,
    /// Viewport width in pixels.
    pub width: u32,
    /// Viewport height in pixels.
    pub height: u32,
    /// Number of hero rigs active in the viewport.
    pub hero_count: usize,
}

/// Updates the active [`HosieryWeaveKind`] and projected screen coverage in pixels.
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub struct SetHosieryWeaveCommand {
    /// Selected canonical hosiery weave family.
    pub weave: HosieryWeaveKind,
    /// Projected screen coverage in pixels (must be finite and `> 0.0`).
    pub coverage_px: f32,
}

/// Canonical ECS resource carrying the compiled [`CompiledGpuPassGraph`] and packed
/// [`HosieryUniformBlock`] ready for `bevy_render` / `bevy_pbr` binding.
#[derive(Resource, Debug, Clone)]
pub struct ViewportPassDescriptorResource {
    /// Active target rendering platform.
    pub target: PlatformRenderTarget,
    /// Active viewport width in pixels.
    pub width: u32,
    /// Active viewport height in pixels.
    pub height: u32,
    /// Number of active hero rigs.
    pub hero_count: usize,
    /// Topologically sorted and validated pass descriptor graph.
    pub compiled_graph: CompiledGpuPassGraph,
    /// Selected hosiery weave family.
    pub hosiery_weave: HosieryWeaveKind,
    /// Packed 48-byte, 16-byte-aligned uniform parameter block.
    pub hosiery_uniform: HosieryUniformBlock,
    /// Whether the active `compiled_graph` passed `validate_pass_descriptors`.
    pub validation_ok: bool,
    /// Whether a live Bevy `RenderApp` sub-app was detected during plugin `finish`.
    pub has_render_app: bool,
    /// Whether upstream `bevy_pbr::PbrPlugin` is registered on the host `App`.
    pub pbr_plugin_present: bool,
    /// Last validation or compilation error string, if any command failed closed.
    pub last_error: Option<String>,
    /// Monotonic count of applied commands and validation passes.
    pub update_count: u64,
}

impl Default for ViewportPassDescriptorResource {
    fn default() -> Self {
        Self::new(PlatformRenderTarget::DesktopHardwareRt, 1920, 1080, 2)
            .expect("default desktop viewport descriptor graph must compile")
    }
}

impl ViewportPassDescriptorResource {
    /// Compiles a fresh descriptor resource for the given platform target and dimensions.
    pub fn new(
        target: PlatformRenderTarget,
        width: u32,
        height: u32,
        hero_count: usize,
    ) -> Result<Self, crate::BridgeError> {
        if width == 0 || height == 0 {
            return Err(crate::BridgeError::InvalidDimensions { width, height });
        }
        let plan = plan_viewport_render_graph(target, width, height, hero_count);
        let compiled_graph = compile_pass_descriptors(&plan)?;
        let weave = HosieryWeaveKind::SheerNylonDenier20;
        let spec = weave.default_spec();
        let hosiery_uniform = build_hosiery_uniform_block(&spec, spec.max_screen_coverage_px)?;
        Ok(Self {
            target,
            width,
            height,
            hero_count,
            compiled_graph,
            hosiery_weave: weave,
            hosiery_uniform,
            validation_ok: true,
            has_render_app: false,
            pbr_plugin_present: false,
            last_error: None,
            update_count: 0,
        })
    }

    /// Re-validates the active [`CompiledGpuPassGraph`] against [`Self::target`].
    pub fn revalidate(&mut self) {
        match validate_pass_descriptors(self.target, &self.compiled_graph.passes) {
            Ok(()) => {
                self.validation_ok = true;
            }
            Err(err) => {
                self.validation_ok = false;
                self.last_error = Some(err.to_string());
            }
        }
    }
}

/// Maps a backend-agnostic [`TextureFormatDesc`] onto Bevy's upstream [`TextureFormat`].
#[must_use]
pub const fn to_bevy_texture_format(fmt: TextureFormatDesc) -> TextureFormat {
    match fmt {
        TextureFormatDesc::Rgba8UnormSrgb => TextureFormat::Rgba8UnormSrgb,
        TextureFormatDesc::Rgba16Float => TextureFormat::Rgba16Float,
        TextureFormatDesc::Depth32Float => TextureFormat::Depth32Float,
        TextureFormatDesc::R32Float => TextureFormat::R32Float,
        TextureFormatDesc::Rg16Float => TextureFormat::Rg16Float,
    }
}

/// Extracts a Bevy [`TextureFormat`] attachment summary for every pass in execution order.
#[must_use]
pub fn extract_pass_format_summary(graph: &CompiledGpuPassGraph) -> Vec<PassFormatSummary> {
    graph
        .passes
        .iter()
        .map(|pass| {
            let colors = pass
                .color_attachments
                .iter()
                .map(|c| to_bevy_texture_format(c.format))
                .collect();
            let depth = pass
                .depth_attachment
                .as_ref()
                .map(|d| to_bevy_texture_format(d.format));
            (pass.pass_id.clone(), colors, depth)
        })
        .collect()
}

/// Opt-in Bevy `0.20.1` plugin registering [`ViewportPassDescriptorResource`] and
/// validating pass descriptors without requiring a live GPU surface.
#[derive(Debug, Default, Clone, Copy)]
pub struct ViewportWgpuBridgeBevyPlugin {
    /// Optional initial `(target, width, height, hero_count)` configuration.
    pub initial_config: Option<(PlatformRenderTarget, u32, u32, usize)>,
}

impl ViewportWgpuBridgeBevyPlugin {
    /// Constructs a plugin pre-configured for an explicit target profile and resolution.
    #[must_use]
    pub const fn with_target(
        target: PlatformRenderTarget,
        width: u32,
        height: u32,
        hero_count: usize,
    ) -> Self {
        Self {
            initial_config: Some((target, width, height, hero_count)),
        }
    }
}

impl Plugin for ViewportWgpuBridgeBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app
            .world()
            .contains_resource::<ViewportPassDescriptorResource>()
        {
            let resource = match self.initial_config {
                Some((target, width, height, hero_count)) => {
                    ViewportPassDescriptorResource::new(target, width, height, hero_count)
                        .unwrap_or_else(|err| ViewportPassDescriptorResource {
                            last_error: Some(err.to_string()),
                            ..Default::default()
                        })
                }
                None => ViewportPassDescriptorResource::default(),
            };
            app.insert_resource(resource);
        }

        app.add_message::<SelectViewportTargetCommand>()
            .add_message::<SetHosieryWeaveCommand>()
            .configure_sets(
                Update,
                ViewportWgpuSystemSet::ApplyCommands.before(ViewportWgpuSystemSet::Validate),
            )
            .add_systems(
                Update,
                (apply_target_commands, apply_hosiery_commands)
                    .chain()
                    .in_set(ViewportWgpuSystemSet::ApplyCommands),
            )
            .add_systems(
                Update,
                revalidate_descriptors.in_set(ViewportWgpuSystemSet::Validate),
            );
    }

    fn finish(&self, app: &mut App) {
        let has_render_app = app.get_sub_app(RenderApp).is_some();
        let pbr_plugin_present = app.is_plugin_added::<PbrPlugin>();
        let mut res = app
            .world_mut()
            .resource_mut::<ViewportPassDescriptorResource>();
        res.has_render_app = has_render_app;
        res.pbr_plugin_present = pbr_plugin_present;
    }
}

fn apply_target_commands(
    mut commands: MessageReader<SelectViewportTargetCommand>,
    mut res: ResMut<ViewportPassDescriptorResource>,
) {
    for cmd in commands.read() {
        if cmd.width == 0 || cmd.height == 0 {
            res.last_error = Some(
                crate::BridgeError::InvalidDimensions {
                    width: cmd.width,
                    height: cmd.height,
                }
                .to_string(),
            );
            res.update_count = res.update_count.saturating_add(1);
            continue;
        }
        let plan = plan_viewport_render_graph(cmd.target, cmd.width, cmd.height, cmd.hero_count);
        match compile_pass_descriptors(&plan) {
            Ok(graph) => {
                res.target = cmd.target;
                res.width = cmd.width;
                res.height = cmd.height;
                res.hero_count = cmd.hero_count;
                res.compiled_graph = graph;
                res.validation_ok = true;
                res.last_error = None;
            }
            Err(err) => {
                res.last_error = Some(err.to_string());
            }
        }
        res.update_count = res.update_count.saturating_add(1);
    }
}

fn apply_hosiery_commands(
    mut commands: MessageReader<SetHosieryWeaveCommand>,
    mut res: ResMut<ViewportPassDescriptorResource>,
) {
    for cmd in commands.read() {
        let spec = cmd.weave.default_spec();
        match build_hosiery_uniform_block(&spec, cmd.coverage_px) {
            Ok(block) => {
                res.hosiery_weave = cmd.weave;
                res.hosiery_uniform = block;
                res.last_error = None;
            }
            Err(err) => {
                res.last_error = Some(err.to_string());
            }
        }
        res.update_count = res.update_count.saturating_add(1);
    }
}

fn revalidate_descriptors(mut res: ResMut<ViewportPassDescriptorResource>) {
    res.revalidate();
}
