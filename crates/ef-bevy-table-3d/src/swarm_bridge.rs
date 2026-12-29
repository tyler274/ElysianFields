#![forbid(unsafe_code)]
//! Dependency-free shared adapter bridging rules-layer token swarm badges into
//! `ef-bevy-table-3d` spatial clusters, logarithmic [`crate::TokenFanLayerMesh`] stacks,
//! and baked `160x224` pure-ASCII [`render_card_face_with_count_rgba8`] textures.
//!
//! `ef-bevy-table-3d` sits beneath `ef-gpu-arena-verifier` -> `ef-gpu-ecs-swarms` ->
//! `ef-bevy-rules-ecs`, so keeping [`SwarmBadgeAdapter`] here prevents any circular
//! crate dependency while `ef-bevy-rules-ecs` live-syncs `SwarmVisualBadge` into it.

use bevy::prelude::{Commands, Component, Entity, Query, Transform};
use ef_arena_table_ux::{AnimClipState, ModelLodTier};
use ef_mtg_rules::ObjectId;
use ef_procedural_card_art::{
    CardFaceRasterInput, Rgba8Buffer, format_ascii_count_badge, render_card_face_with_count_rgba8,
    sanitize_ascii_badge_label,
};
use serde::{Deserialize, Serialize};

use crate::components::{Card3dEntity, HeroRigController, SwarmClusterTransform};
use crate::fx_math::MAX_TOKEN_FAN_LAYERS;

/// Maximum visible card slab meshes allocated to any single swarm bucket (`1..=5`).
pub const SWARM_BADGE_MAX_DISPLAY_INSTANCES: usize = MAX_TOKEN_FAN_LAYERS;

/// Clean shared ECS adapter mirroring `ef_bevy_rules_ecs::SwarmVisualBadge` fields
/// plus optional face metadata without introducing a circular dependency.
#[derive(Component, Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SwarmBadgeAdapter {
    /// Logical token count represented by this swarm bucket.
    pub count: u64,
    /// Requested tabletop stack instances (clamped to `1..=5` during sync).
    pub display_instances: u8,
    /// Pure-ASCII compact badge label (e.g. `"x100"`, `"x10K"`, `"x1.0M"`).
    pub formatted_badge: String,
    /// Effective `(power, toughness)` after CR 613 continuous effects.
    pub cr_613_stats: (i32, i32),
    /// Optional rules cluster / bucket ID for deterministic placement and caching.
    pub cluster_id: Option<u64>,
    /// Optional rules external object ID.
    pub object_id: Option<ObjectId>,
    /// Optional ASCII-safe card display name driving procedural face generation.
    pub card_name: Option<String>,
    /// Optional ASCII-safe typeline driving frame styling.
    pub typeline: Option<String>,
    /// Optional WUBRG/`C` color identity code driving frame hue.
    pub color_identity: Option<String>,
    /// Whether this token permanent is legendary.
    pub is_legendary: bool,
}

impl SwarmBadgeAdapter {
    /// Constructs a [`SwarmBadgeAdapter`] from core badge fields with ASCII normalization
    /// and `display_instances` clamped to `1..=5`.
    #[must_use]
    pub fn new(
        count: u64,
        display_instances: u8,
        formatted_badge: impl Into<String>,
        cr_613_stats: (i32, i32),
    ) -> Self {
        let raw_badge = formatted_badge.into();
        let cleaned = sanitize_ascii_badge_label(&raw_badge);
        let badge = if cleaned.is_empty() {
            format_ascii_count_badge(count)
        } else {
            cleaned
        };
        let clamped = display_instances.clamp(1, SWARM_BADGE_MAX_DISPLAY_INSTANCES as u8);
        Self {
            count,
            display_instances: clamped,
            formatted_badge: badge,
            cr_613_stats,
            cluster_id: None,
            object_id: None,
            card_name: None,
            typeline: None,
            color_identity: None,
            is_legendary: false,
        }
    }

    /// Attaches optional cluster and object identifiers.
    #[must_use]
    pub const fn with_ids(mut self, cluster_id: u64, object_id: ObjectId) -> Self {
        self.cluster_id = Some(cluster_id);
        self.object_id = Some(object_id);
        self
    }

    /// Attaches optional procedural card face metadata (ASCII-sanitized).
    #[must_use]
    pub fn with_face_metadata(
        mut self,
        card_name: impl Into<String>,
        typeline: impl Into<String>,
        color_identity: impl Into<String>,
        is_legendary: bool,
    ) -> Self {
        let name = sanitize_ascii_badge_label(&card_name.into());
        let ty = sanitize_ascii_badge_label(&typeline.into());
        let color = sanitize_ascii_badge_label(&color_identity.into());
        self.card_name = (!name.is_empty()).then_some(name);
        self.typeline = (!ty.is_empty()).then_some(ty);
        self.color_identity = (!color.is_empty()).then_some(color);
        self.is_legendary = is_legendary;
        self
    }
}

/// Normalizes a [`SwarmBadgeAdapter::formatted_badge`] string to pure printable ASCII,
/// falling back to [`format_ascii_count_badge`] if empty after sanitization.
#[must_use]
pub fn sanitize_swarm_badge_ascii(badge: &SwarmBadgeAdapter) -> String {
    let cleaned = sanitize_ascii_badge_label(&badge.formatted_badge);
    if cleaned.is_empty() {
        format_ascii_count_badge(badge.count)
    } else {
        cleaned
    }
}

/// Returns the clamped tabletop mesh instance count (`1..=5`) requested by a [`SwarmBadgeAdapter`].
#[must_use]
pub fn clamped_swarm_display_instances(badge: &SwarmBadgeAdapter) -> usize {
    let max_u8 = SWARM_BADGE_MAX_DISPLAY_INSTANCES.min(usize::from(u8::MAX)) as u8;
    usize::from(badge.display_instances.clamp(1, max_u8))
}

/// Enforces a global mesh cap (such as `MAX_TOKEN_FAN_TOTAL_MESHES_AT_1M = 64`) over
/// per-cluster `(logical_count, desired_layers)` pairs.
///
/// Trims excess backing layers deterministically from smallest-count stacks first so the
/// largest swarm (e.g. `1,048,576` Scute Swarms) preserves its full 5-layer logarithmic fan.
#[must_use]
pub fn enforce_swarm_badge_mesh_budget(
    counts_and_layers: &[(u64, usize)],
    max_total_meshes: usize,
) -> Vec<usize> {
    let mut alloc: Vec<usize> = counts_and_layers
        .iter()
        .map(|&(_, desired)| desired.clamp(1, MAX_TOKEN_FAN_LAYERS))
        .collect();
    let mut total: usize = alloc.iter().copied().fold(0_usize, usize::saturating_add);
    if total <= max_total_meshes {
        return alloc;
    }

    let mut indices: Vec<usize> = (0..counts_and_layers.len()).collect();
    indices.sort_by_key(|&i| (counts_and_layers[i].0, i));
    for &idx in &indices {
        while total > max_total_meshes && alloc[idx] > 1 {
            alloc[idx] -= 1;
            total -= 1;
        }
        if total <= max_total_meshes {
            break;
        }
    }
    alloc
}

/// Replaces `NaN` or infinite floats with `fallback` so 3D transforms remain strictly finite.
#[must_use]
pub const fn sanitize_finite_f32(value: f32, fallback: f32) -> f32 {
    if value.is_finite() { value } else { fallback }
}

/// Replaces any non-finite component of a 3D vector with `0.0`.
#[must_use]
pub const fn sanitize_finite_vec3(vec: [f32; 3]) -> [f32; 3] {
    [
        sanitize_finite_f32(vec[0], 0.0),
        sanitize_finite_f32(vec[1], 0.0),
        sanitize_finite_f32(vec[2], 0.0),
    ]
}

/// Returns `true` when all translation, scale, and rotation components are finite.
#[must_use]
pub fn transform_is_finite(tf: &Transform) -> bool {
    tf.translation.is_finite() && tf.scale.is_finite() && tf.rotation.is_finite()
}

/// Synchronizes a [`SwarmBadgeAdapter`] onto a [`SwarmClusterTransform`] and enforces
/// strictly finite transform fields (`0` NaN/Inf propagation).
pub fn apply_swarm_badge_to_cluster_transform(
    badge: &SwarmBadgeAdapter,
    tf: &mut SwarmClusterTransform,
) {
    tf.count = badge.count;
    let label = sanitize_swarm_badge_ascii(badge);
    if tf.badge_label != label {
        tf.badge_label = label;
    }
    tf.current_pos = sanitize_finite_vec3(tf.current_pos);
    tf.target_pos = sanitize_finite_vec3(tf.target_pos);
    tf.current_elevation = sanitize_finite_f32(tf.current_elevation, 0.0).clamp(0.0, 1.0);
    tf.target_elevation = sanitize_finite_f32(tf.target_elevation, 0.0).clamp(0.0, 1.0);
    tf.current_opacity = sanitize_finite_f32(tf.current_opacity, 1.0).clamp(0.0, 1.0);
    tf.target_opacity = sanitize_finite_f32(tf.target_opacity, 1.0).clamp(0.0, 1.0);
    tf.split_anim_progress = sanitize_finite_f32(tf.split_anim_progress, 1.0).clamp(0.0, 1.0);
}

/// Applies a [`SwarmBadgeAdapter`]'s CR 613 `(power, toughness)` stats onto a card face spec
/// and guarantees ASCII-safe `name` and `typeline` labels for zero-tofu rasterization.
pub fn apply_swarm_badge_to_face_input(badge: &SwarmBadgeAdapter, face: &mut CardFaceRasterInput) {
    face.power_toughness = Some(badge.cr_613_stats);
    let safe_name = sanitize_ascii_badge_label(&face.name);
    if !safe_name.is_empty() && safe_name != face.name {
        face.name = safe_name;
    }
    let safe_typeline = sanitize_ascii_badge_label(&face.typeline);
    if !safe_typeline.is_empty() && safe_typeline != face.typeline {
        face.typeline = safe_typeline;
    }
}

/// Builds a pure-ASCII [`CardFaceRasterInput`] from a [`SwarmBadgeAdapter`].
#[must_use]
pub fn default_face_input_for_swarm(
    badge: &SwarmBadgeAdapter,
    fallback_name: &str,
) -> CardFaceRasterInput {
    let name = badge
        .card_name
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_name);
    let typeline = badge
        .typeline
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or("Token Creature");
    let color_identity = badge
        .color_identity
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or("C");

    let mut input = CardFaceRasterInput::new(name, typeline, color_identity);
    input.is_legendary = badge.is_legendary;
    apply_swarm_badge_to_face_input(badge, &mut input);
    input
}

/// Bakes a deterministic `160x224` RGBA8 card face texture combining `badge.cr_613_stats`
/// and the pure-ASCII `badge.count` stack pill (`x100`, `x10K`, `x1.0M`).
#[must_use]
pub fn bake_swarm_badge_face_rgba8(
    input: &CardFaceRasterInput,
    badge: &SwarmBadgeAdapter,
) -> Rgba8Buffer {
    let mut updated = input.clone();
    apply_swarm_badge_to_face_input(badge, &mut updated);
    render_card_face_with_count_rgba8(&updated, badge.count)
}

/// Deterministic finite tabletop grid coordinate derived from a swarm cluster ID.
#[must_use]
fn default_swarm_grid_pos(cluster_id: u64) -> [f32; 3] {
    let slot = (cluster_id % 64) as usize;
    let col = (slot % 8) as f32;
    let row = (slot / 8) as f32;
    let x = -4.2 + col * 1.2;
    let z = 1.6 + row * 1.45;
    [x, 0.0, z]
}

type SwarmClusterSyncQueryItem<'a> = (
    Entity,
    &'a SwarmBadgeAdapter,
    Option<&'a Card3dEntity>,
    Option<&'a HeroRigController>,
    Option<&'a mut SwarmClusterTransform>,
    Option<&'a mut Transform>,
);

/// Headless Bevy system keeping [`SwarmClusterTransform`] synchronized with live
/// [`SwarmBadgeAdapter`] components and promoting standalone swarm entities into valid
/// 3D cluster entities with strictly finite transforms.
pub fn sync_swarm_badge_adapters_to_clusters(
    mut commands: Commands,
    mut query: Query<SwarmClusterSyncQueryItem<'_>>,
) {
    for (entity, badge, card_opt, rig_opt, cluster_tf_opt, transform_opt) in &mut query {
        let cluster_id = badge
            .cluster_id
            .or_else(|| card_opt.map(|c| c.cluster_id))
            .or_else(|| badge.object_id.map(|id| id.0))
            .unwrap_or_else(|| entity.to_bits());
        let object_id = badge
            .object_id
            .or_else(|| card_opt.map(|c| c.object_id))
            .unwrap_or(ObjectId(cluster_id));

        if let Some(mut cluster_tf) = cluster_tf_opt {
            apply_swarm_badge_to_cluster_transform(badge, &mut cluster_tf);
        } else {
            let pos = default_swarm_grid_pos(cluster_id);
            let mut tf = SwarmClusterTransform {
                cluster_id,
                count: badge.count,
                badge_label: sanitize_swarm_badge_ascii(badge),
                current_pos: pos,
                target_pos: pos,
                current_elevation: 0.0,
                target_elevation: 0.0,
                current_opacity: 1.0,
                target_opacity: 1.0,
                split_anim_progress: 1.0,
            };
            apply_swarm_badge_to_cluster_transform(badge, &mut tf);
            commands.entity(entity).insert(tf);
        }

        if card_opt.is_none() {
            commands.entity(entity).insert(Card3dEntity {
                object_id,
                cluster_id,
                lod_tier: ModelLodTier::TacticalCardSlab,
                path_aura_id: None,
            });
        }

        if rig_opt.is_none() {
            commands.entity(entity).insert(HeroRigController {
                anim_clip: AnimClipState::Idle,
                clip_time_secs: 0.0,
                cloth_hair_lod_active: false,
                vfx_aura_active: false,
                rig_priority_score: 5,
            });
        }

        if let Some(mut tf) = transform_opt {
            if !tf.translation.is_finite() {
                tf.translation = bevy::math::Vec3::from_array(default_swarm_grid_pos(cluster_id));
            }
            if !tf.scale.is_finite() {
                tf.scale = bevy::math::Vec3::ONE;
            }
            if !tf.rotation.is_finite() {
                tf.rotation = bevy::math::Quat::IDENTITY;
            }
        } else {
            let pos = default_swarm_grid_pos(cluster_id);
            commands
                .entity(entity)
                .insert(Transform::from_xyz(pos[0], pos[1], pos[2]));
        }
    }
}

#[cfg(feature = "3d-pbr")]
type SwarmFaceSpecQueryItem<'a> = (
    Entity,
    &'a SwarmBadgeAdapter,
    Option<&'a Card3dEntity>,
    Option<&'a mut crate::scene_3d::Card3dFaceSpec>,
);

#[cfg(feature = "3d-pbr")]
type SwarmFaceSpecDirtyFilter = bevy::ecs::query::Or<(
    bevy::ecs::query::Changed<SwarmBadgeAdapter>,
    bevy::ecs::query::Without<crate::scene_3d::Card3dFaceSpec>,
)>;

/// Synchronizes [`crate::Card3dFaceSpec`] components for every changed or newly spawned
/// entity carrying a [`SwarmBadgeAdapter`], ensuring CR 613 `(power, toughness)` and
/// ASCII-safe labels flow into [`crate::CardFaceTextureCache::get_or_insert_material_with_count`].
#[cfg(feature = "3d-pbr")]
pub fn sync_swarm_badge_adapters_to_face_specs(
    mut commands: Commands,
    mut query: Query<SwarmFaceSpecQueryItem<'_>, SwarmFaceSpecDirtyFilter>,
) {
    for (entity, badge, card_opt, face_spec_opt) in &mut query {
        if let Some(mut face_spec) = face_spec_opt {
            let mut next = face_spec.input.clone();
            apply_swarm_badge_to_face_input(badge, &mut next);
            if next != face_spec.input {
                face_spec.input = next;
            }
        } else {
            let input = if badge.card_name.is_some() || badge.typeline.is_some() {
                default_face_input_for_swarm(badge, "Token")
            } else if let Some(card) = card_opt {
                let mut base = crate::scene_3d::default_face_spec_for_entity(card);
                apply_swarm_badge_to_face_input(badge, &mut base);
                base
            } else {
                default_face_input_for_swarm(badge, "Token")
            };
            commands
                .entity(entity)
                .insert(crate::scene_3d::Card3dFaceSpec { input });
        }
    }
}
