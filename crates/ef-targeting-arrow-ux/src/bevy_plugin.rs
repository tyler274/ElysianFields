//! Opt-in Bevy `0.20.1` plugin driving `bevy_gizmos` Bezier targeting arrow cues
//! and `bevy_picking` pointer hover/click observers over [`TargetableAnchor`] entities.

use bevy::app::{App, Plugin, Update};
use bevy::color::{Alpha, Color};
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::message::{Message, MessageReader, MessageWriter};
use bevy::ecs::observer::On;
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs;
use bevy::ecs::schedule::common_conditions::resource_exists;
use bevy::ecs::system::{Query, Res, ResMut};
use bevy::gizmos::config::GizmoConfigStore;
use bevy::gizmos::prelude::Gizmos;
use bevy::math::Vec3;
use bevy::picking::events::{PointerClick, PointerOut, PointerOver};

use crate::evaluator::evaluate_target;
use crate::overlay::{
    ArrowLinkRequest, OverlayBuildOptions, RenderedArrow, TargetingOverlay,
    build_targeting_overlay, clear_overlay,
};
use crate::types::{Point2i, TargetCandidate, TargetEvaluation, TargetHighlightState, TargetQuery};

/// Number of linear segments used to tessellate each cubic Bezier gizmo arrow.
pub const BEZIER_GIZMO_SEGMENTS: usize = 16;

/// ECS component marking a pickable target entity on the battlefield or HUD.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct TargetableAnchor {
    /// Rules-engine object identifier corresponding to [`TargetCandidate::object_id`].
    pub object_id: u64,
    /// Optional cached target metadata for live legality evaluation on hover/click.
    pub candidate: TargetCandidate,
    /// World-space anchor height offset when rendering 3D Bezier arcs.
    pub height_mm: i32,
}

/// ECS message replacing or updating the active targeting arrow links.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct TargetingArrowSetLinksEvent {
    /// Arrow link requests to evaluate and render.
    pub requests: Vec<ArrowLinkRequest>,
    /// Target legality evaluations paired with the overlay.
    pub evaluations: Vec<TargetEvaluation>,
    /// Active targeting query used for pick-hover legality checks.
    pub query: Option<TargetQuery>,
}

/// ECS message clearing the active targeting overlay in `0 ms`.
#[derive(Message, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TargetingArrowClearEvent;

/// ECS message emitted when a pointer hovers or exits a [`TargetableAnchor`] entity.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct TargetingArrowHoverEvent {
    /// Entity receiving the pointer event.
    pub entity: Entity,
    /// Target candidate object ID.
    pub object_id: u64,
    /// `true` when pointer entered, `false` when pointer exited.
    pub hovered: bool,
    /// Optional evaluation result computed against the active [`TargetQuery`].
    pub evaluation: Option<TargetEvaluation>,
}

/// ECS message emitted when a pointer clicks a [`TargetableAnchor`] entity.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct TargetArrowSelectedEvent {
    /// Entity clicked by the pointer.
    pub entity: Entity,
    /// Target candidate object ID.
    pub object_id: u64,
    /// Highlight state derived from the active query, if any.
    pub state: Option<TargetHighlightState>,
}

/// Resource storing the active targeting overlay, pick-hover state, and gizmo telemetry.
#[derive(Resource, Debug, Clone)]
pub struct TargetingArrowState {
    /// Overlay options (ID scoping, canvas dimensions, opacity).
    pub options: OverlayBuildOptions,
    /// Optional active targeting query used to evaluate hovered/clicked anchors.
    pub active_query: Option<TargetQuery>,
    /// Pending link requests synced into `overlay`.
    pub requests: Vec<ArrowLinkRequest>,
    /// Pending evaluations synced into `overlay`.
    pub evaluations: Vec<TargetEvaluation>,
    /// Latest compiled deterministic [`TargetingOverlay`].
    pub overlay: TargetingOverlay,
    /// Object ID currently hovered via `bevy_picking`.
    pub hovered_object_id: Option<u64>,
    /// Last object ID clicked via `bevy_picking`.
    pub selected_object_id: Option<u64>,
    /// World-space pixel-to-meter scale used when projecting `Point2i` arrows into 3D gizmos.
    pub world_scale: f32,
    /// Number of gizmo arrow segments drawn in the most recent render pass.
    pub last_gizmo_segments: usize,
    /// Total `Update` ticks processed.
    pub update_ticks: u64,
}

impl Default for TargetingArrowState {
    fn default() -> Self {
        let options = OverlayBuildOptions::new("bevy-targeting-overlay");
        let overlay =
            build_targeting_overlay(&[], &[], &options).expect("default overlay options are valid");
        Self {
            options,
            active_query: None,
            requests: Vec::new(),
            evaluations: Vec::new(),
            overlay,
            hovered_object_id: None,
            selected_object_id: None,
            world_scale: 0.01,
            last_gizmo_segments: 0,
            update_ticks: 0,
        }
    }
}

impl TargetingArrowState {
    /// Recomputes `overlay` deterministically from `requests`, `evaluations`, and hover index.
    pub fn rebuild_overlay(&mut self) {
        self.options.hovered_arrow_index = self.hovered_object_id.and_then(|target_id| {
            self.requests
                .iter()
                .position(|req| req.target_id == target_id)
        });
        if let Ok(overlay) =
            build_targeting_overlay(&self.requests, &self.evaluations, &self.options)
        {
            self.overlay = overlay;
        }
    }

    /// Clears all arrows immediately in `0 ms`.
    pub fn clear_instant(&mut self) {
        self.requests.clear();
        self.evaluations.clear();
        self.hovered_object_id = None;
        self.selected_object_id = None;
        self.options.hovered_arrow_index = None;
        self.overlay = clear_overlay(&self.overlay);
    }

    /// Projects a 2D integer canvas coordinate into tabletop XZ+Y world space.
    #[must_use]
    pub fn project_point(&self, p: Point2i, y: f32) -> Vec3 {
        let half_w = self.options.canvas_width_px as f32 * 0.5;
        let half_h = self.options.canvas_height_px as f32 * 0.5;
        Vec3::new(
            (p.x as f32 - half_w) * self.world_scale,
            y,
            (p.y as f32 - half_h) * self.world_scale,
        )
    }
}

/// Bevy `0.20.1` plugin registering `bevy_gizmos` Bezier arrow rendering and
/// `bevy_picking` pointer hover/click observers for targeting cues.
#[derive(Debug, Default, Clone, Copy)]
pub struct TargetingArrowBevyPlugin;

impl Plugin for TargetingArrowBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<TargetingArrowState>() {
            app.init_resource::<TargetingArrowState>();
        }

        app.add_message::<TargetingArrowSetLinksEvent>()
            .add_message::<TargetingArrowClearEvent>()
            .add_message::<TargetingArrowHoverEvent>()
            .add_message::<TargetArrowSelectedEvent>()
            .add_observer(on_target_pointer_over)
            .add_observer(on_target_pointer_out)
            .add_observer(on_target_pointer_click)
            .add_systems(
                Update,
                (apply_targeting_link_events, apply_targeting_clear_events).chain(),
            )
            .add_systems(
                Update,
                draw_targeting_arrow_gizmos
                    .after(apply_targeting_clear_events)
                    .run_if(resource_exists::<GizmoConfigStore>),
            );
    }
}

fn on_target_pointer_over(
    event: On<PointerOver>,
    anchors: Query<&TargetableAnchor>,
    mut state: ResMut<TargetingArrowState>,
    mut hover_writer: MessageWriter<TargetingArrowHoverEvent>,
) {
    let Ok(anchor) = anchors.get(event.entity) else {
        return;
    };
    state.hovered_object_id = Some(anchor.object_id);
    let evaluation = state
        .active_query
        .as_ref()
        .map(|query| evaluate_target(&anchor.candidate, query));
    state.rebuild_overlay();
    hover_writer.write(TargetingArrowHoverEvent {
        entity: event.entity,
        object_id: anchor.object_id,
        hovered: true,
        evaluation,
    });
}

fn on_target_pointer_out(
    event: On<PointerOut>,
    anchors: Query<&TargetableAnchor>,
    mut state: ResMut<TargetingArrowState>,
    mut hover_writer: MessageWriter<TargetingArrowHoverEvent>,
) {
    let Ok(anchor) = anchors.get(event.entity) else {
        return;
    };
    if state.hovered_object_id == Some(anchor.object_id) {
        state.hovered_object_id = None;
        state.rebuild_overlay();
    }
    hover_writer.write(TargetingArrowHoverEvent {
        entity: event.entity,
        object_id: anchor.object_id,
        hovered: false,
        evaluation: None,
    });
}

fn on_target_pointer_click(
    event: On<PointerClick>,
    anchors: Query<&TargetableAnchor>,
    mut state: ResMut<TargetingArrowState>,
    mut select_writer: MessageWriter<TargetArrowSelectedEvent>,
) {
    let Ok(anchor) = anchors.get(event.entity) else {
        return;
    };
    state.selected_object_id = Some(anchor.object_id);
    let highlight = state
        .active_query
        .as_ref()
        .map(|query| evaluate_target(&anchor.candidate, query).state);
    select_writer.write(TargetArrowSelectedEvent {
        entity: event.entity,
        object_id: anchor.object_id,
        state: highlight,
    });
}

fn apply_targeting_link_events(
    mut events: MessageReader<TargetingArrowSetLinksEvent>,
    mut state: ResMut<TargetingArrowState>,
) {
    state.update_ticks = state.update_ticks.saturating_add(1);
    for event in events.read() {
        state.requests.clone_from(&event.requests);
        state.evaluations.clone_from(&event.evaluations);
        if event.query.is_some() {
            state.active_query.clone_from(&event.query);
        }
        state.rebuild_overlay();
    }
}

fn apply_targeting_clear_events(
    mut events: MessageReader<TargetingArrowClearEvent>,
    mut state: ResMut<TargetingArrowState>,
) {
    for _ in events.read() {
        state.clear_instant();
    }
}

fn highlight_color(arrow: &RenderedArrow) -> Color {
    let base = match arrow.highlight {
        TargetHighlightState::Legal => Color::srgb(0.13, 0.77, 0.37),
        TargetHighlightState::LegalWithWard => Color::srgb(0.96, 0.62, 0.04),
        TargetHighlightState::Illegal => Color::srgb(0.94, 0.27, 0.27),
    };
    if arrow.is_dimmed {
        base.with_alpha(f32::from(arrow.opacity_percent) / 100.0)
    } else {
        base
    }
}

fn sample_cubic_bezier(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, t: f32) -> Vec3 {
    let u = 1.0 - t;
    p0 * (u * u * u) + p1 * (3.0 * u * u * t) + p2 * (3.0 * u * t * t) + p3 * (t * t * t)
}

fn draw_targeting_arrow_gizmos(
    mut gizmos: Gizmos,
    state: Res<TargetingArrowState>,
    anchors: Query<&TargetableAnchor>,
) {
    if state.overlay.is_cleared || state.overlay.arrows.is_empty() {
        return;
    }

    let _anchor_count = anchors.iter().count();
    for arrow in &state.overlay.arrows {
        let color = highlight_color(arrow);
        let arc_y = (arrow.curve.arc_height_px as f32 * state.world_scale).max(0.15);
        let p0 = state.project_point(arrow.curve.start, 0.05);
        let p1 = state.project_point(arrow.curve.control_1, arc_y);
        let p2 = state.project_point(arrow.curve.control_2, arc_y);
        let p3 = state.project_point(arrow.curve.end, 0.05);

        let mut prev = p0;
        for step in 1..=BEZIER_GIZMO_SEGMENTS {
            let t = step as f32 / BEZIER_GIZMO_SEGMENTS as f32;
            let next = sample_cubic_bezier(p0, p1, p2, p3, t);
            gizmos.line(prev, next, color);
            prev = next;
        }

        let tip = state.project_point(arrow.curve.arrowhead_tip, 0.05);
        let left = state.project_point(arrow.curve.arrowhead_left, 0.05);
        let right = state.project_point(arrow.curve.arrowhead_right, 0.05);
        gizmos.line(tip, left, color);
        gizmos.line(tip, right, color);
    }
}
