//! Opt-in Bevy `0.20.1` plugin bridging multi-platform [`ViewportRenderPlan`]
//! DAG nodes and anti-moire hosiery optical specifications onto `bevy_render`
//! availability detection and `bevy_pbr` [`StandardMaterial`] handles.

use bevy::app::{App, Plugin, Update};
use bevy::asset::{Assets, Handle};
use bevy::color::Color;
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::query::With;
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Commands, Query, ResMut};
use bevy::pbr::StandardMaterial;
use bevy::render::RenderApp;

use crate::{
    HosieryFallbackPlan, HosieryPassSpec, HosieryWeaveKind, PlatformRenderTarget, RenderPassKind,
    ViewportRenderPlan, adapt_hosiery_spec_for_target, plan_viewport_render_graph,
    validate_hosiery_spec, validate_pass_dag,
};

/// Ordered [`Update`] sets registered by [`RenderViewportPlanBevyPlugin`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ViewportPlanSystemSet {
    /// Apply viewport target and hosiery specification updates.
    ApplyEvents,
    /// Reconcile pass-node ECS marker entities and lazy `bevy_pbr` materials.
    SyncGraphAndMaterials,
}

/// Active rendering backend mode detected by [`RenderViewportPlanBevyPlugin`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ViewportBackendMode {
    /// Upstream `bevy_render` `RenderApp` sub-app is present and active.
    RenderAppActive,
    /// Headless CPU planning fallback when no GPU `RenderApp` is registered.
    HeadlessPlanOnly,
}

/// ECS message replanning the viewport frame graph for a target platform and resolution.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplanViewportEvent {
    /// Target deployment architecture.
    pub target: PlatformRenderTarget,
    /// Viewport width in pixels.
    pub width: u32,
    /// Viewport height in pixels.
    pub height: u32,
    /// Number of active hero 3D character models.
    pub hero_count: usize,
}

/// ECS message updating the anti-moire anisotropic hosiery optical pass specification.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct UpdateHosierySpecEvent {
    /// Candidate hosiery specification to validate and adapt for the active target.
    pub spec: HosieryPassSpec,
}

/// Marker component representing one topologically sorted pass node in the active frame graph.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct ViewportPassNodeMarker {
    /// Topological execution order index.
    pub order_index: usize,
    /// Unique pass identifier.
    pub pass_id: String,
    /// Semantic render pass stage.
    pub kind: RenderPassKind,
    /// Estimated pass time in milliseconds.
    pub estimated_ms: f32,
    /// Tracked VRAM footprint in MiB.
    pub vram_mb: u32,
}

/// Cached `bevy_pbr` [`StandardMaterial`] handle derived from the active [`HosieryFallbackPlan`].
#[derive(Resource, Debug, Clone, Default)]
pub struct ViewportPbrMaterialCache {
    /// Active PBR material approximating the effective hosiery optical spec.
    pub hosiery_material: Option<Handle<StandardMaterial>>,
    /// Weave family baked into `hosiery_material`.
    pub weave_kind: Option<HosieryWeaveKind>,
    /// Total material rebuild operations executed.
    pub material_build_count: u64,
}

/// ECS resource owning the active [`ViewportRenderPlan`], DAG validity verdict,
/// `bevy_render` availability state, and platform-adapted hosiery plan.
#[derive(Resource, Debug, Clone)]
pub struct ViewportRenderPlanState {
    /// Active deployment rendering target.
    pub target: PlatformRenderTarget,
    /// Viewport width in pixels.
    pub width: u32,
    /// Viewport height in pixels.
    pub height: u32,
    /// Active hero 3D character count.
    pub hero_count: usize,
    /// Active topologically sorted viewport render-graph plan.
    pub active_plan: ViewportRenderPlan,
    /// True when [`validate_pass_dag`] verified the active graph is acyclic.
    pub dag_valid: bool,
    /// Active hosiery optical specification before platform adaptation.
    pub hosiery_spec: HosieryPassSpec,
    /// Effective platform-adapted hosiery fallback plan.
    pub hosiery_plan: HosieryFallbackPlan,
    /// Whether `bevy_render`'s `RenderApp` sub-app was detected at plugin build time.
    pub render_app_available: bool,
    /// Active backend mode derived from `render_app_available`.
    pub backend_mode: ViewportBackendMode,
    /// Last validation error encountered while updating hosiery specs.
    pub last_error: Option<String>,
    /// Monotonic revision triggering marker and material reconciliation.
    pub revision: u64,
    /// Last revision synced into ECS markers and PBR materials.
    pub synced_revision: u64,
}

impl Default for ViewportRenderPlanState {
    fn default() -> Self {
        let target = PlatformRenderTarget::DesktopHardwareRt;
        let active_plan = plan_viewport_render_graph(target, 1920, 1080, 2);
        let dag_valid = validate_pass_dag(&active_plan.passes).is_ok();
        let hosiery_spec = HosieryWeaveKind::SheerNylonDenier20.default_spec();
        let hosiery_plan = adapt_hosiery_spec_for_target(&hosiery_spec, target, 2);
        Self {
            target,
            width: 1920,
            height: 1080,
            hero_count: 2,
            active_plan,
            dag_valid,
            hosiery_spec,
            hosiery_plan,
            render_app_available: false,
            backend_mode: ViewportBackendMode::HeadlessPlanOnly,
            last_error: None,
            revision: 1,
            synced_revision: 0,
        }
    }
}

/// Builds a `bevy_pbr` [`StandardMaterial`] approximating a [`HosieryFallbackPlan`].
#[must_use]
pub fn build_hosiery_preview_material(plan: &HosieryFallbackPlan) -> StandardMaterial {
    let spec = &plan.effective_spec;
    let [r, g, b] = spec.skin_transmission_tint;
    let alpha = (spec.denier / 120.0).clamp(0.18, 0.96);
    StandardMaterial {
        base_color: Color::srgba(
            r.clamp(0.0, 1.0),
            g.clamp(0.0, 1.0),
            b.clamp(0.0, 1.0),
            alpha,
        ),
        metallic: 0.0,
        perceptual_roughness: (1.0 - spec.anisotropic_ratio * 0.45).clamp(0.2, 0.92),
        reflectance: spec.energy_conserving_fresnel.clamp(0.0, 0.45),
        ..Default::default()
    }
}

/// Opt-in Bevy `0.20.1` plugin integrating viewport render-graph planning with
/// `bevy_render` sub-app detection and `bevy_pbr` material caching.
#[derive(Debug, Default, Clone, Copy)]
pub struct RenderViewportPlanBevyPlugin;

impl Plugin for RenderViewportPlanBevyPlugin {
    fn build(&self, app: &mut App) {
        let render_app_available = app.get_sub_app(RenderApp).is_some();
        let backend_mode = if render_app_available {
            ViewportBackendMode::RenderAppActive
        } else {
            ViewportBackendMode::HeadlessPlanOnly
        };

        if !app.world().contains_resource::<ViewportRenderPlanState>() {
            app.insert_resource(ViewportRenderPlanState {
                render_app_available,
                backend_mode,
                ..Default::default()
            });
        } else if let Some(mut state) = app
            .world_mut()
            .get_resource_mut::<ViewportRenderPlanState>()
        {
            state.render_app_available = render_app_available;
            state.backend_mode = backend_mode;
        }

        if !app.world().contains_resource::<ViewportPbrMaterialCache>() {
            app.init_resource::<ViewportPbrMaterialCache>();
        }

        app.add_message::<ReplanViewportEvent>()
            .add_message::<UpdateHosierySpecEvent>()
            .configure_sets(
                Update,
                ViewportPlanSystemSet::ApplyEvents
                    .before(ViewportPlanSystemSet::SyncGraphAndMaterials),
            )
            .add_systems(
                Update,
                apply_viewport_plan_events.in_set(ViewportPlanSystemSet::ApplyEvents),
            )
            .add_systems(
                Update,
                sync_viewport_graph_and_materials
                    .in_set(ViewportPlanSystemSet::SyncGraphAndMaterials),
            );
    }
}

fn apply_viewport_plan_events(
    mut replan_events: MessageReader<ReplanViewportEvent>,
    mut hosiery_events: MessageReader<UpdateHosierySpecEvent>,
    mut state: ResMut<ViewportRenderPlanState>,
) {
    let mut dirty = false;

    for ev in replan_events.read() {
        let plan = plan_viewport_render_graph(ev.target, ev.width, ev.height, ev.hero_count);
        state.dag_valid = validate_pass_dag(&plan.passes).is_ok();
        state.target = ev.target;
        state.width = ev.width;
        state.height = ev.height;
        state.hero_count = ev.hero_count;
        state.active_plan = plan;
        state.hosiery_plan =
            adapt_hosiery_spec_for_target(&state.hosiery_spec, ev.target, ev.hero_count);
        state.last_error = None;
        dirty = true;
    }

    for ev in hosiery_events.read() {
        match validate_hosiery_spec(&ev.spec, state.target) {
            Ok(_) => {
                state.hosiery_spec = ev.spec.clone();
                state.hosiery_plan =
                    adapt_hosiery_spec_for_target(&ev.spec, state.target, state.hero_count);
                state.last_error = None;
                dirty = true;
            }
            Err(err) => {
                state.last_error = Some(err.to_string());
            }
        }
    }

    if dirty {
        state.revision = state.revision.saturating_add(1);
    }
}

fn sync_viewport_graph_and_materials(
    mut commands: Commands,
    mut state: ResMut<ViewportRenderPlanState>,
    mut cache: ResMut<ViewportPbrMaterialCache>,
    materials: Option<ResMut<Assets<StandardMaterial>>>,
    existing_passes: Query<Entity, With<ViewportPassNodeMarker>>,
) {
    if state.synced_revision == state.revision {
        return;
    }

    for entity in &existing_passes {
        commands.entity(entity).despawn();
    }

    for (order_index, node) in state.active_plan.passes.iter().enumerate() {
        commands.spawn(ViewportPassNodeMarker {
            order_index,
            pass_id: node.pass_id.clone(),
            kind: node.kind,
            estimated_ms: node.estimated_ms,
            vram_mb: node.vram_mb,
        });
    }

    if let Some(mut asset_store) = materials {
        cache.hosiery_material =
            Some(asset_store.add(build_hosiery_preview_material(&state.hosiery_plan)));
        cache.weave_kind = Some(state.hosiery_plan.effective_spec.weave_kind);
        cache.material_build_count = cache.material_build_count.saturating_add(1);
    }

    state.synced_revision = state.revision;
}
