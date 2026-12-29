//! Opt-in Bevy `0.20.1` plugin exposing deterministic Arena camera presets,
//! `Camera3d` rig synchronization, zone/token anchor entities, and optional
//! `bevy_pbr` `StandardMaterial` palette handles.

use bevy::app::{App, Plugin, Update};
use bevy::asset::{Assets, Handle};
use bevy::camera::Camera3d;
use bevy::color::Color;
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Commands, Query, Res, ResMut};
use bevy::math::Vec3;
use bevy::pbr::StandardMaterial;
use bevy::transform::components::Transform;

use crate::engine::BoardPresetsEngine;
use crate::layout::{
    BoardLayoutPlan, CameraPreset, CameraRigBps, NormalizedRect, VIEWPORT_MAX_BPS, ZoneSlotKind,
};

/// Ordered [`Update`] sets registered by [`BoardPresetsBevyPlugin`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BoardPresetsSystemSet {
    /// Apply incoming preset-switch and viewer-rotation messages.
    ApplyRequests,
    /// Keep the canonical [`ArenaBoardCameraRig`] / [`Camera3d`] transform synchronized.
    SyncCameraRig,
    /// Reconcile [`ArenaZoneAnchor`], [`ArenaTokenStackNode`], and PBR material handles.
    SyncZonesAndTokens,
}

/// ECS message requesting a camera preset and seat-count change.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetBoardPresetEvent {
    /// Desired Arena camera/layout preset.
    pub preset: CameraPreset,
    /// Seat count for the target preset.
    pub seat_count: u8,
}

/// ECS message requesting a board perspective rotation to a new viewer seat.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct RotateBoardViewerEvent {
    /// Target viewer seat index (`0..seat_count`).
    pub viewer_seat: u8,
}

/// Canonical ECS resource wrapping [`BoardPresetsEngine`] and its validated layout plan.
#[derive(Resource, Debug, Clone)]
pub struct BoardPresetsState {
    /// Underlying deterministic board-presets engine.
    pub engine: BoardPresetsEngine,
    /// Latest validated non-overlapping layout plan.
    pub active_plan: BoardLayoutPlan,
    /// Number of successful preset or rotation synchronizations applied.
    pub sync_count: u64,
    /// Last validation error string emitted while processing an event, if any.
    pub last_error: Option<String>,
    /// Last computed FNV-1a 64-bit engine state digest.
    pub last_digest: u64,
}

impl BoardPresetsState {
    /// Constructs a new state from an existing validated [`BoardPresetsEngine`].
    #[must_use]
    pub fn from_engine(engine: BoardPresetsEngine) -> Self {
        let active_plan = engine
            .layout_plan()
            .unwrap_or_else(|err| panic!("BoardPresetsEngine invariant violated: {err}"));
        let last_digest = engine.digest_u64();
        Self {
            engine,
            active_plan,
            sync_count: 0,
            last_error: None,
            last_digest,
        }
    }
}

impl Default for BoardPresetsState {
    fn default() -> Self {
        let engine = BoardPresetsEngine::new(CameraPreset::OneVsOne, 2, 0)
            .unwrap_or_else(|err| panic!("default OneVsOne preset must be valid: {err}"));
        Self::from_engine(engine)
    }
}

/// Cached `bevy_pbr` `StandardMaterial` palette handles created when `Assets<StandardMaterial>`
/// is registered in the Bevy `App`.
#[derive(Resource, Debug, Clone, Default)]
pub struct BoardPresetMaterialPalette {
    /// Neutral matte tabletop surface material for battlefield anchors.
    pub battlefield_mat: Option<Handle<StandardMaterial>>,
    /// Slightly cooler material tint for land rows.
    pub land_mat: Option<Handle<StandardMaterial>>,
    /// Metallic-accent material for grouped token stack markers.
    pub token_mat: Option<Handle<StandardMaterial>>,
    /// Active preset represented by the cached palette handles.
    pub active_preset: Option<CameraPreset>,
}

/// Marker component attached to the canonical Arena [`Camera3d`] rig entity.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArenaBoardCameraRig {
    /// Active camera preset driving this rig.
    pub preset: CameraPreset,
    /// Active seat count.
    pub seat_count: u8,
    /// Active viewer seat index.
    pub viewer_seat: u8,
    /// Integer basis-point camera parameters synced to [`Transform`].
    pub camera_bps: CameraRigBps,
}

/// World-space anchor entity representing one rotated per-seat layout zone.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArenaZoneAnchor {
    /// Logical match seat owning this zone.
    pub seat: u8,
    /// Semantic zone slot identifier.
    pub zone: ZoneSlotKind,
    /// Normalized viewport rectangle in basis points (`0..=10_000`).
    pub rect: NormalizedRect,
}

/// Marker entity representing a grouped battlefield token stack.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct ArenaTokenStackNode {
    /// Deterministic group identifier from `TokenGroupKey::group_id`.
    pub group_id: String,
    /// Total tokens grouped into this stack.
    pub count: usize,
    /// Whether this stack is currently expanded.
    pub expanded: bool,
}

/// Converts a deterministic [`CameraRigBps`] into a world-space [`Transform`] looking
/// toward the table focus point.
#[must_use]
pub fn camera_rig_to_transform(rig: &CameraRigBps) -> Transform {
    let denom = VIEWPORT_MAX_BPS as f32;
    let focus_x = ((rig.focus_x_bps as f32 / denom) - 0.5) * 16.0;
    let focus_z = ((rig.focus_y_bps as f32 / denom) - 0.5) * 10.0;
    let focus = Vec3::new(focus_x, 0.0, focus_z);

    let zoom_scale = (denom / rig.zoom_bps.max(1_000) as f32).clamp(0.4, 3.0);
    let pitch_norm = (rig.pitch_bps.clamp(0, 9_500) as f32) / denom;
    let pitch_rad = pitch_norm * std::f32::consts::FRAC_PI_2;
    let yaw_rad = (rig.yaw_bps as f32 / denom) * std::f32::consts::PI;

    let distance = 12.0 * zoom_scale;
    let horiz = distance * pitch_rad.sin();
    let height = (distance * pitch_rad.cos()).max(1.5);
    let eye = focus + Vec3::new(horiz * yaw_rad.sin(), height, horiz * yaw_rad.cos());

    Transform::from_translation(eye).looking_at(focus, Vec3::Y)
}

const MAX_TABLE_EXTENT_M: f32 = 10_000.0;

/// Projects a normalized viewport rectangle center onto tabletop XZ world coordinates.
#[must_use]
pub fn rect_to_world_pos(rect: &NormalizedRect, table_width: f32, table_depth: f32) -> Vec3 {
    let safe_width = if table_width.is_finite() {
        table_width.clamp(-MAX_TABLE_EXTENT_M, MAX_TABLE_EXTENT_M)
    } else {
        0.0
    };
    let safe_depth = if table_depth.is_finite() {
        table_depth.clamp(-MAX_TABLE_EXTENT_M, MAX_TABLE_EXTENT_M)
    } else {
        0.0
    };
    let denom = VIEWPORT_MAX_BPS as f32;
    let (cx, cy) = rect.center();
    let x = ((cx as f32 / denom) - 0.5) * safe_width;
    let z = ((cy as f32 / denom) - 0.5) * safe_depth;
    Vec3::new(x, 0.0, z)
}

/// Opt-in Bevy `0.20.1` plugin synchronizing [`BoardPresetsEngine`] with a `Camera3d` rig,
/// per-seat zone anchors, token stack markers, and optional `bevy_pbr` materials.
#[derive(Debug, Default, Clone, Copy)]
pub struct BoardPresetsBevyPlugin;

impl Plugin for BoardPresetsBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<BoardPresetsState>() {
            app.init_resource::<BoardPresetsState>();
        }
        if !app
            .world()
            .contains_resource::<BoardPresetMaterialPalette>()
        {
            app.init_resource::<BoardPresetMaterialPalette>();
        }

        app.add_message::<SetBoardPresetEvent>()
            .add_message::<RotateBoardViewerEvent>()
            .configure_sets(
                Update,
                (
                    BoardPresetsSystemSet::ApplyRequests
                        .before(BoardPresetsSystemSet::SyncCameraRig),
                    BoardPresetsSystemSet::SyncCameraRig
                        .before(BoardPresetsSystemSet::SyncZonesAndTokens),
                ),
            )
            .add_systems(
                Update,
                apply_board_preset_events.in_set(BoardPresetsSystemSet::ApplyRequests),
            )
            .add_systems(
                Update,
                sync_board_camera_rig.in_set(BoardPresetsSystemSet::SyncCameraRig),
            )
            .add_systems(
                Update,
                (sync_board_zone_and_token_anchors, sync_board_pbr_palette)
                    .in_set(BoardPresetsSystemSet::SyncZonesAndTokens),
            );
    }
}

fn apply_board_preset_events(
    mut state: ResMut<BoardPresetsState>,
    mut preset_events: MessageReader<SetBoardPresetEvent>,
    mut rotate_events: MessageReader<RotateBoardViewerEvent>,
) {
    let mut dirty = false;

    for event in preset_events.read() {
        match state.engine.set_preset(event.preset, event.seat_count) {
            Ok(()) => {
                dirty = true;
                state.last_error = None;
            }
            Err(err) => {
                state.last_error = Some(err.to_string());
            }
        }
    }

    for event in rotate_events.read() {
        match state.engine.rotate_viewer(event.viewer_seat) {
            Ok(()) => {
                dirty = true;
                state.last_error = None;
            }
            Err(err) => {
                state.last_error = Some(err.to_string());
            }
        }
    }

    let current_digest = state.engine.digest_u64();
    if dirty || current_digest != state.last_digest {
        match state.engine.layout_plan() {
            Ok(plan) => {
                state.active_plan = plan;
                state.last_digest = current_digest;
                state.sync_count = state.sync_count.saturating_add(1);
            }
            Err(err) => {
                state.last_error = Some(err.to_string());
            }
        }
    }
}

fn sync_board_camera_rig(
    state: Res<BoardPresetsState>,
    mut commands: Commands,
    mut rigs: Query<(&mut ArenaBoardCameraRig, &mut Transform)>,
    existing_cameras: Query<Entity, bevy::ecs::query::With<Camera3d>>,
) {
    let desired = ArenaBoardCameraRig {
        preset: state.active_plan.preset,
        seat_count: state.active_plan.seat_count,
        viewer_seat: state.active_plan.viewer_seat,
        camera_bps: state.active_plan.camera,
    };
    let desired_tf = camera_rig_to_transform(&desired.camera_bps);

    if let Some((mut rig, mut transform)) = rigs.iter_mut().next() {
        if *rig != desired {
            *rig = desired;
            *transform = desired_tf;
        }
    } else if existing_cameras.is_empty() {
        commands.spawn((Camera3d::default(), desired, desired_tf));
    } else {
        commands.spawn((desired, desired_tf));
    }
}

fn sync_board_zone_and_token_anchors(
    state: Res<BoardPresetsState>,
    mut commands: Commands,
    zone_query: Query<(Entity, &ArenaZoneAnchor)>,
    token_query: Query<(Entity, &ArenaTokenStackNode)>,
) {
    let mut desired_zones: Vec<(ArenaZoneAnchor, Transform)> = Vec::new();
    for seat in &state.active_plan.seat_layouts {
        for slot in &seat.zones {
            let pos = rect_to_world_pos(&slot.rect, 16.0, 10.0);
            desired_zones.push((
                ArenaZoneAnchor {
                    seat: slot.seat,
                    zone: slot.zone,
                    rect: slot.rect,
                },
                Transform::from_translation(pos),
            ));
        }
    }

    let zones_match = zone_query.iter().count() == desired_zones.len()
        && zone_query
            .iter()
            .all(|(_, existing)| desired_zones.iter().any(|(d, _)| d == existing));

    if !zones_match {
        for (entity, _) in &zone_query {
            commands.entity(entity).despawn();
        }
        for (anchor, transform) in desired_zones {
            commands.spawn((anchor, transform));
        }
    }

    let desired_tokens: Vec<ArenaTokenStackNode> = state
        .engine
        .grouped_tokens()
        .into_iter()
        .map(|stack| ArenaTokenStackNode {
            group_id: stack.group_id,
            count: stack.count,
            expanded: stack.expanded,
        })
        .collect();

    let tokens_match = token_query.iter().count() == desired_tokens.len()
        && token_query
            .iter()
            .all(|(_, existing)| desired_tokens.iter().any(|d| d == existing));

    if !tokens_match {
        for (entity, _) in &token_query {
            commands.entity(entity).despawn();
        }
        for (idx, node) in desired_tokens.into_iter().enumerate() {
            let offset_x = (idx as f32) * 1.4 - 3.5;
            commands.spawn((node, Transform::from_xyz(offset_x, 0.05, 0.0)));
        }
    }
}

fn sync_board_pbr_palette(
    state: Res<BoardPresetsState>,
    mut palette: ResMut<BoardPresetMaterialPalette>,
    materials: Option<ResMut<Assets<StandardMaterial>>>,
) {
    let preset = state.active_plan.preset;
    if palette.active_preset == Some(preset) && palette.battlefield_mat.is_some() {
        return;
    }
    let Some(mut materials) = materials else {
        return;
    };

    let (bf_rgb, land_rgb, token_rgb) = match preset {
        CameraPreset::OneVsOne => ((0.14, 0.16, 0.21), (0.10, 0.13, 0.17), (0.85, 0.72, 0.36)),
        CameraPreset::Commander2x2 => ((0.12, 0.15, 0.19), (0.09, 0.12, 0.15), (0.78, 0.64, 0.32)),
        CameraPreset::TwoHeadedGiant => {
            ((0.15, 0.14, 0.20), (0.11, 0.11, 0.16), (0.48, 0.76, 0.90))
        }
        CameraPreset::CompactMobile => ((0.13, 0.15, 0.18), (0.09, 0.11, 0.14), (0.90, 0.68, 0.42)),
        CameraPreset::SpectatorBroadcast => {
            ((0.08, 0.10, 0.14), (0.06, 0.08, 0.11), (0.62, 0.84, 0.96))
        }
    };

    palette.battlefield_mat = Some(materials.add(StandardMaterial {
        base_color: Color::srgb(bf_rgb.0, bf_rgb.1, bf_rgb.2),
        perceptual_roughness: 0.78,
        metallic: 0.08,
        ..Default::default()
    }));
    palette.land_mat = Some(materials.add(StandardMaterial {
        base_color: Color::srgb(land_rgb.0, land_rgb.1, land_rgb.2),
        perceptual_roughness: 0.84,
        metallic: 0.04,
        ..Default::default()
    }));
    palette.token_mat = Some(materials.add(StandardMaterial {
        base_color: Color::srgb(token_rgb.0, token_rgb.1, token_rgb.2),
        perceptual_roughness: 0.32,
        metallic: 0.78,
        ..Default::default()
    }));
    palette.active_preset = Some(preset);
}
