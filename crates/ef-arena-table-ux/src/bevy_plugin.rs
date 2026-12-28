//! Opt-in Bevy `0.20.1` plugin wiring [`ArenaTableLayoutFrame`] to
//! `bevy_picking` cluster hover/select observers and `bevy_gizmos` Bezier arrows.

use bevy::app::{App, Plugin, Update};
use bevy::color::Color;
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::observer::On;
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::common_conditions::resource_exists;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Commands, Query, ResMut};
use bevy::gizmos::config::GizmoConfigStore;
use bevy::gizmos::prelude::Gizmos;
use bevy::math::Vec3;
use bevy::picking::events::{PointerClick, PointerOut, PointerOver};
use bevy::transform::components::Transform;

use crate::arrows_and_inspector::{
    ArrowFilterMode, ArrowKind, DEFAULT_ARROW_AUTO_FILTER_THRESHOLD, TableArrow, build_arrow_set,
};
use crate::clustering::{ClusterSplitRequest, split_cluster};
use crate::model_3d::TacticalClarityMode;
use crate::{ArenaTableLayoutFrame, PermanentCluster};

/// Number of line segments used when rendering each tabletop Bezier arrow gizmo.
pub const TABLE_ARROW_GIZMO_SEGMENTS: usize = 12;

/// Ordered [`Update`] sets registered by [`ArenaTableUxBevyPlugin`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TableUxSystemSet {
    /// Apply frame updates, clarity toggles, arrow filters, and cluster splits.
    ApplyEvents,
    /// Reconcile ECS cluster marker entities from the active frame.
    SyncClusters,
    /// Emit `bevy_gizmos` arrows and hover reticles when `GizmoConfigStore` is present.
    DrawGizmos,
}

/// Marker component attached to each rendered permanent cluster entity.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct TableClusterEntity {
    /// Unique deterministic cluster identifier.
    pub cluster_id: u64,
    /// Representative MTG object ID for picking and targeting arrows.
    pub representative_id: u64,
    /// Exact permanent count represented by this cluster.
    pub count: u64,
    /// Display name for inspection.
    pub name: String,
    /// True when this cluster represents a commander.
    pub is_commander: bool,
}

/// ECS message replacing the active [`ArenaTableLayoutFrame`].
#[derive(Message, Debug, Clone)]
pub struct SetTableLayoutFrameEvent {
    /// Complete tabletop frame snapshot to synchronize into ECS.
    pub frame: ArenaTableLayoutFrame,
}

/// ECS message toggling [`TacticalClarityMode`] on the active frame.
#[derive(Message, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ToggleTableClarityEvent;

/// ECS message changing the active [`ArrowFilterMode`] and auto-filter threshold.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetArrowFilterModeEvent {
    /// Requested arrow visibility mode.
    pub mode: ArrowFilterMode,
    /// Threshold above which `AllActive` auto-filters to prevent visual clutter.
    pub auto_filter_threshold: usize,
}

/// ECS message splitting `split_count` permanents off a clustered stack.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct SplitTableClusterEvent {
    /// Split request descriptor.
    pub request: ClusterSplitRequest,
}

/// ECS resource holding the live [`ArenaTableLayoutFrame`], unfiltered arrow list,
/// picking state, and gizmo draw telemetry.
#[derive(Resource, Debug, Clone, Default)]
pub struct TableUxState {
    /// Active tabletop layout frame, if loaded.
    pub frame: Option<ArenaTableLayoutFrame>,
    /// Unfiltered tabletop arrows used to re-evaluate hover/filter changes.
    pub source_arrows: Vec<TableArrow>,
    /// Requested arrow filter mode.
    pub arrow_filter_mode: ArrowFilterMode,
    /// Threshold for automatic arrow filtering.
    pub auto_filter_threshold: usize,
    /// Currently hovered representative object ID via `bevy_picking`.
    pub hovered_object_id: Option<u64>,
    /// Currently selected representative object ID via `bevy_picking`.
    pub selected_object_id: Option<u64>,
    /// Currently selected cluster ID via `bevy_picking`.
    pub selected_cluster_id: Option<u64>,
    /// Last cluster split or validation error message.
    pub last_error: Option<String>,
    /// Number of Bezier arrows emitted during the last gizmo draw pass.
    pub last_gizmo_arrow_count: usize,
    /// Monotonic revision triggering cluster marker reconciliation.
    pub revision: u64,
    /// Last revision reconciled into ECS cluster entities.
    pub synced_revision: u64,
    /// Total `Update` ticks processed.
    pub update_ticks: u64,
}

impl TableUxState {
    /// Creates a new state seeded with a frame and default arrow filter settings.
    #[must_use]
    pub fn from_frame(frame: ArenaTableLayoutFrame) -> Self {
        let source_arrows = frame.arrows.visible_arrows.clone();
        Self {
            frame: Some(frame),
            source_arrows,
            arrow_filter_mode: ArrowFilterMode::AllActive,
            auto_filter_threshold: DEFAULT_ARROW_AUTO_FILTER_THRESHOLD,
            hovered_object_id: None,
            selected_object_id: None,
            selected_cluster_id: None,
            last_error: None,
            last_gizmo_arrow_count: 0,
            revision: 1,
            synced_revision: 0,
            update_ticks: 0,
        }
    }

    /// Active [`TacticalClarityMode`], defaulting to [`TacticalClarityMode::Cinematic3d`].
    #[must_use]
    pub fn active_clarity_mode(&self) -> TacticalClarityMode {
        self.frame
            .as_ref()
            .map_or(TacticalClarityMode::Cinematic3d, |f| f.clarity_mode)
    }

    /// Recomputes `frame.arrows` using `source_arrows`, current filter mode, and hover target.
    pub fn recompute_arrows(&mut self) {
        if let Some(frame) = &mut self.frame {
            let threshold = if self.auto_filter_threshold == 0 {
                DEFAULT_ARROW_AUTO_FILTER_THRESHOLD
            } else {
                self.auto_filter_threshold
            };
            frame.arrows = build_arrow_set(
                &self.source_arrows,
                self.arrow_filter_mode,
                threshold,
                self.hovered_object_id,
            );
        }
    }
}

/// Maps an [`ArrowKind`] to its high-visibility gizmo [`Color`].
#[must_use]
pub fn arrow_kind_color(kind: ArrowKind) -> Color {
    match kind {
        ArrowKind::AttackRed => Color::srgb(0.92, 0.24, 0.24),
        ArrowKind::BlockCyan => Color::srgb(0.18, 0.80, 0.90),
        ArrowKind::SpellTargetGold => Color::srgb(0.96, 0.78, 0.22),
        ArrowKind::TriggerLinkPurple => Color::srgb(0.72, 0.42, 0.95),
    }
}

/// Opt-in Bevy `0.20.1` plugin registering `bevy_picking` cluster observers and
/// `bevy_gizmos` relationship arrows for [`ArenaTableLayoutFrame`].
#[derive(Debug, Default, Clone, Copy)]
pub struct ArenaTableUxBevyPlugin;

impl Plugin for ArenaTableUxBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<TableUxState>() {
            app.insert_resource(TableUxState {
                auto_filter_threshold: DEFAULT_ARROW_AUTO_FILTER_THRESHOLD,
                ..Default::default()
            });
        }

        app.add_message::<SetTableLayoutFrameEvent>()
            .add_message::<ToggleTableClarityEvent>()
            .add_message::<SetArrowFilterModeEvent>()
            .add_message::<SplitTableClusterEvent>()
            .add_observer(on_cluster_pointer_over)
            .add_observer(on_cluster_pointer_out)
            .add_observer(on_cluster_pointer_click)
            .configure_sets(
                Update,
                (
                    TableUxSystemSet::ApplyEvents.before(TableUxSystemSet::SyncClusters),
                    TableUxSystemSet::SyncClusters.before(TableUxSystemSet::DrawGizmos),
                ),
            )
            .add_systems(
                Update,
                apply_table_ux_events.in_set(TableUxSystemSet::ApplyEvents),
            )
            .add_systems(
                Update,
                sync_table_cluster_entities.in_set(TableUxSystemSet::SyncClusters),
            )
            .add_systems(
                Update,
                draw_table_arrow_gizmos
                    .in_set(TableUxSystemSet::DrawGizmos)
                    .run_if(resource_exists::<GizmoConfigStore>),
            );
    }
}

fn on_cluster_pointer_over(
    event: On<PointerOver>,
    clusters: Query<&TableClusterEntity>,
    mut state: ResMut<TableUxState>,
) {
    let Ok(cluster) = clusters.get(event.entity) else {
        return;
    };
    state.hovered_object_id = Some(cluster.representative_id);
    state.recompute_arrows();
    state.revision = state.revision.saturating_add(1);
}

fn on_cluster_pointer_out(
    event: On<PointerOut>,
    clusters: Query<&TableClusterEntity>,
    mut state: ResMut<TableUxState>,
) {
    let Ok(cluster) = clusters.get(event.entity) else {
        return;
    };
    if state.hovered_object_id == Some(cluster.representative_id) {
        state.hovered_object_id = None;
        state.recompute_arrows();
        state.revision = state.revision.saturating_add(1);
    }
}

fn on_cluster_pointer_click(
    event: On<PointerClick>,
    clusters: Query<&TableClusterEntity>,
    mut state: ResMut<TableUxState>,
) {
    let Ok(cluster) = clusters.get(event.entity) else {
        return;
    };
    state.selected_cluster_id = Some(cluster.cluster_id);
    state.selected_object_id = Some(cluster.representative_id);
    state.revision = state.revision.saturating_add(1);
}

fn apply_table_ux_events(
    mut set_frame: MessageReader<SetTableLayoutFrameEvent>,
    mut toggle_clarity: MessageReader<ToggleTableClarityEvent>,
    mut set_filter: MessageReader<SetArrowFilterModeEvent>,
    mut split_events: MessageReader<SplitTableClusterEvent>,
    mut state: ResMut<TableUxState>,
) {
    state.update_ticks = state.update_ticks.saturating_add(1);
    let mut dirty = false;

    for ev in set_frame.read() {
        state.source_arrows = ev.frame.arrows.visible_arrows.clone();
        state.arrow_filter_mode = ev.frame.arrows.requested_filter_mode;
        state.auto_filter_threshold = ev.frame.arrows.auto_filter_threshold;
        state.frame = Some(ev.frame.clone());
        state.last_error = None;
        dirty = true;
    }

    for _ in toggle_clarity.read() {
        if let Some(frame) = &mut state.frame {
            frame.toggle_clarity_mode();
            dirty = true;
        }
    }

    for ev in set_filter.read() {
        state.arrow_filter_mode = ev.mode;
        state.auto_filter_threshold = ev.auto_filter_threshold;
        state.recompute_arrows();
        dirty = true;
    }

    for ev in split_events.read() {
        if let Some(frame) = &mut state.frame {
            match split_cluster(&frame.clusters, &ev.request) {
                Ok(updated) => {
                    frame.clusters = updated;
                    state.last_error = None;
                    dirty = true;
                }
                Err(err) => {
                    state.last_error = Some(err.to_string());
                }
            }
        }
    }

    if dirty {
        state.revision = state.revision.saturating_add(1);
    }
}

fn cluster_world_position(idx: usize, total: usize, cluster: &PermanentCluster) -> Vec3 {
    let cols = total.clamp(1, 8);
    let col = idx % cols;
    let row = idx / cols;
    let x = (col as f32 - (cols.saturating_sub(1) as f32) * 0.5) * 1.6;
    let z = if cluster.is_commander {
        -2.8
    } else if cluster.is_land {
        2.6 + row as f32 * 0.9
    } else {
        row as f32 * 1.15 - 0.6
    };
    Vec3::new(x, 0.15, z)
}

fn sync_table_cluster_entities(
    mut commands: Commands,
    mut state: ResMut<TableUxState>,
    existing: Query<Entity, WithTableCluster>,
) {
    if state.synced_revision == state.revision {
        return;
    }

    for entity in &existing {
        commands.entity(entity).despawn();
    }

    if let Some(frame) = &state.frame {
        let total = frame.clusters.len();
        for (idx, cluster) in frame.clusters.iter().enumerate() {
            let pos = cluster_world_position(idx, total, cluster);
            commands.spawn((
                TableClusterEntity {
                    cluster_id: cluster.cluster_id,
                    representative_id: cluster.representative_id.0,
                    count: cluster.count,
                    name: cluster.display_name.clone(),
                    is_commander: cluster.is_commander,
                },
                Transform::from_translation(pos),
            ));
        }
    }

    state.synced_revision = state.revision;
}

type WithTableCluster = bevy::ecs::query::With<TableClusterEntity>;

fn draw_table_arrow_gizmos(
    mut gizmos: Gizmos,
    mut state: ResMut<TableUxState>,
    clusters: Query<(&TableClusterEntity, &Transform)>,
) {
    let Some(frame) = &state.frame else {
        state.last_gizmo_arrow_count = 0;
        return;
    };

    let mut positions = std::collections::BTreeMap::new();
    for (cluster, transform) in &clusters {
        positions.insert(cluster.representative_id, transform.translation);
    }

    let mut drawn = 0usize;
    for arrow in &frame.arrows.visible_arrows {
        let start = positions
            .get(&arrow.source_object_id.0)
            .copied()
            .unwrap_or(Vec3::new(-1.5, 0.25, 1.0));
        let end = arrow
            .target_object_id
            .and_then(|id| positions.get(&id.0).copied())
            .unwrap_or(Vec3::new(0.0, 0.25, -2.5));
        let mid = (start + end) * 0.5 + Vec3::Y * 1.25;
        let color = arrow_kind_color(arrow.kind);

        let mut prev = start;
        for step in 1..=TABLE_ARROW_GIZMO_SEGMENTS {
            let t = step as f32 / TABLE_ARROW_GIZMO_SEGMENTS as f32;
            let inv = 1.0 - t;
            let next = start * (inv * inv) + mid * (2.0 * inv * t) + end * (t * t);
            gizmos.line(prev, next, color);
            prev = next;
        }
        drawn = drawn.saturating_add(1);
    }

    if let Some(hovered_id) = state.hovered_object_id
        && let Some(pos) = positions.get(&hovered_id).copied()
    {
        gizmos.circle(
            bevy::math::Isometry3d::from_translation(pos + Vec3::Y * 0.05),
            0.55,
            Color::srgb(0.98, 0.92, 0.36),
        );
    }

    state.last_gizmo_arrow_count = drawn;
}
