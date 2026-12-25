//! Headless Bevy `0.20.1` 3D tabletop runtime components.

use bevy::prelude::Component;
use ef_arena_table_ux::{AnimClipState, ModelLodTier};
use ef_mtg_rules::ObjectId;
use serde::{Deserialize, Serialize};

/// Core identity and LOD tier binding for a rendered 3D card/cluster entity.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card3dEntity {
    /// Representative rules object identifier for this entity or cluster champion.
    pub object_id: ObjectId,
    /// Stable cluster identifier shared with `PermanentCluster::cluster_id`.
    pub cluster_id: u64,
    /// Allocated mesh fidelity tier respecting the active density budget.
    pub lod_tier: ModelLodTier,
    /// Optional Path aura identifier driving VFX palette and shader binding.
    pub path_aura_id: Option<String>,
}

/// Rig playback, secondary cloth/hair LOD, and Path VFX state for a card model.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeroRigController {
    /// Currently active animation clip.
    pub anim_clip: AnimClipState,
    /// Current playback cursor inside `anim_clip` in seconds.
    pub clip_time_secs: f32,
    /// Whether cloth/hair secondary simulation LOD is active on this rig.
    pub cloth_hair_lod_active: bool,
    /// Whether Path aura VFX emitters are active on this rig.
    pub vfx_aura_active: bool,
    /// Deterministic allocation priority score driving LOD ranking.
    pub rig_priority_score: u32,
}

/// Spatial transform, swarm count badge, clarity interpolation, and split progress
/// for one battlefield permanent cluster.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SwarmClusterTransform {
    /// Stable cluster identifier matching `Card3dEntity::cluster_id`.
    pub cluster_id: u64,
    /// Exact number of permanents represented by this cluster.
    pub count: u64,
    /// Compact display badge (for example, `×12` or `×1.5k`).
    pub badge_label: String,
    /// Interpolated world-space position `[x, y, z]`.
    pub current_pos: [f32; 3],
    /// Desired world-space position `[x, y, z]`.
    pub target_pos: [f32; 3],
    /// Interpolated vertical elevation multiplier (`0.0` when flattened).
    pub current_elevation: f32,
    /// Target vertical elevation multiplier.
    pub target_elevation: f32,
    /// Interpolated mesh opacity normalized to `0.0..=1.0`.
    pub current_opacity: f32,
    /// Target mesh opacity normalized to `0.0..=1.0`.
    pub target_opacity: f32,
    /// Cluster split slide-out animation progress in `0.0..=1.0`.
    pub split_anim_progress: f32,
}

impl SwarmClusterTransform {
    /// Returns `true` when elevation is flattened and opacity respects the tactical ghost ceiling.
    #[must_use]
    pub fn is_flat_tactical(&self, max_opacity: f32) -> bool {
        self.current_elevation.abs() <= f32::EPSILON && self.current_opacity <= max_opacity
    }
}
