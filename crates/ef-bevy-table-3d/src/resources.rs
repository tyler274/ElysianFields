//! Headless Bevy `0.20.1` tabletop runtime resources, camera rig math, and sync events.

use std::collections::BTreeMap;

use bevy::prelude::{Entity, Message, Resource};
use ef_arena_table_ux::{
    AnimClipState, ArenaTableLayoutFrame, CameraFocusTarget, DEFAULT_MAX_HERO_3D_MODELS,
    DEFAULT_MAX_TOTAL_3D_ENTITIES, ModelLodTier, TableViewportMode, TacticalClarityMode,
};
use ef_mtg_rules::{CardDefId, ObjectId, PlayerId};
use serde::{Deserialize, Serialize};

/// Default transition duration (`0.15` s = `150` ms) for clarity toggles (`Tab` / `V`).
pub const DEFAULT_CLARITY_TRANSITION_SECS: f32 = 0.15;

/// Default exponential damping constant for smooth camera framing.
pub const DEFAULT_CAMERA_DAMPING: f32 = 10.0;

/// Default duration in seconds for newly split swarm clusters to slide apart.
pub const DEFAULT_SPLIT_ANIM_DURATION_SECS: f32 = 0.25;

/// Default fixed simulation step (`60` Hz) for deterministic headless ticking.
pub const DEFAULT_FIXED_DT_SECS: f32 = 1.0 / 60.0;

/// Default maximum count of retained events inside [`VfxTriggerQueue`].
pub const DEFAULT_MAX_RETAINED_VFX_EVENTS: usize = 256;

/// Single-slot mailbox carrying the next [`ArenaTableLayoutFrame`] to ingest into ECS.
#[derive(Resource, Debug, Clone, Default)]
pub struct PendingTableFrame(pub Option<ArenaTableLayoutFrame>);

impl PendingTableFrame {
    /// Queues a frame for ingestion on the next ECS update tick.
    pub fn set(&mut self, frame: ArenaTableLayoutFrame) {
        self.0 = Some(frame);
    }

    /// Consumes and returns the queued frame, if present.
    pub fn take(&mut self) -> Option<ArenaTableLayoutFrame> {
        self.0.take()
    }
}

/// Active clarity mode and normalized transition progress (`0.0..=1.0`).
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClarityTransitionState {
    /// Target clarity mode currently active or transitioning into.
    pub active_mode: TacticalClarityMode,
    /// Linear transition progress normalized to `0.0..=1.0`.
    pub progress: f32,
    /// Duration of a full clarity transition in seconds (defaults to `0.15` s).
    pub transition_duration_secs: f32,
}

impl Default for ClarityTransitionState {
    fn default() -> Self {
        Self {
            active_mode: TacticalClarityMode::Cinematic3d,
            progress: 1.0,
            transition_duration_secs: DEFAULT_CLARITY_TRANSITION_SECS,
        }
    }
}

impl ClarityTransitionState {
    /// Starts a transition toward `mode`, resetting `progress` to `0.0` when changing modes.
    pub fn begin_transition(&mut self, mode: TacticalClarityMode) {
        if self.active_mode != mode {
            self.active_mode = mode;
            self.progress = 0.0;
        }
    }

    /// Returns the cubic ease-out value corresponding to the current linear progress.
    #[must_use]
    pub fn eased_progress(&self) -> f32 {
        ease_out_cubic(self.progress)
    }
}

/// Smoothly damped 1v1 or 4-player Commander tabletop camera rig.
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommanderCameraRig {
    /// Active viewport layout mode (1v1 vertical or adaptive multi-seat Commander).
    pub viewport_mode: TableViewportMode,
    /// Semantic camera target driving `target_eye` and `target_look_at`.
    pub focus_target: CameraFocusTarget,
    /// Current interpolated camera eye position `[x, y, z]`.
    pub current_eye: [f32; 3],
    /// Target camera eye position `[x, y, z]`.
    pub target_eye: [f32; 3],
    /// Current interpolated camera look-at point `[x, y, z]`.
    pub current_look_at: [f32; 3],
    /// Target camera look-at point `[x, y, z]`.
    pub target_look_at: [f32; 3],
    /// Exponential damping rate (higher settles faster without snapping).
    pub damping: f32,
}

impl Default for CommanderCameraRig {
    fn default() -> Self {
        let (eye, look_at) = compute_camera_pose(
            TableViewportMode::Duel1v1Vertical,
            CameraFocusTarget::Overview,
            None,
        );
        Self {
            viewport_mode: TableViewportMode::Duel1v1Vertical,
            focus_target: CameraFocusTarget::Overview,
            current_eye: eye,
            target_eye: eye,
            current_look_at: look_at,
            target_look_at: look_at,
            damping: DEFAULT_CAMERA_DAMPING,
        }
    }
}

impl CommanderCameraRig {
    /// Updates the camera target pose for `viewport_mode` and `focus_target`.
    ///
    /// Returns `true` when either the viewport mode or focus target changed.
    pub fn retarget(
        &mut self,
        viewport_mode: TableViewportMode,
        focus_target: CameraFocusTarget,
        world_focus_hint: Option<[f32; 3]>,
    ) -> bool {
        let changed = self.viewport_mode != viewport_mode || self.focus_target != focus_target;
        self.viewport_mode = viewport_mode;
        self.focus_target = focus_target;
        let (eye, look_at) = compute_camera_pose(viewport_mode, focus_target, world_focus_hint);
        self.target_eye = eye;
        self.target_look_at = look_at;
        changed
    }

    /// Computes Euclidean distance between current and target eye positions.
    #[must_use]
    pub fn eye_distance_to_target(&self) -> f32 {
        distance_3d(self.current_eye, self.target_eye)
    }

    /// Computes Euclidean distance between current and target look-at points.
    #[must_use]
    pub fn look_at_distance_to_target(&self) -> f32 {
        distance_3d(self.current_look_at, self.target_look_at)
    }
}

/// Live ECS entity count, 3D density budget enforcement, and token conservation telemetry.
#[derive(Resource, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetTelemetryResource {
    /// Total live `Card3dEntity` cluster entities in the ECS world.
    pub active_entities: usize,
    /// Number of entities using `ModelLodTier::Hero3dFull`.
    pub hero_3d_count: usize,
    /// Number of entities using `Hero3dFull` or `HologramBust3d`.
    pub total_3d_count: usize,
    /// Configured maximum full hero 3D rigs allowed simultaneously.
    pub max_hero_budget: usize,
    /// Configured maximum elevated 3D entities allowed simultaneously.
    pub max_total_budget: usize,
    /// `true` when both `hero_3d_count` and `total_3d_count` are within budget.
    pub budget_ok: bool,
    /// Exact sum of `SwarmClusterTransform::count` across all live entities.
    pub total_tokens_represented: u64,
    /// Cumulative number of layout frames ingested by the sync system.
    pub sync_ticks: u64,
}

impl Default for BudgetTelemetryResource {
    fn default() -> Self {
        Self {
            active_entities: 0,
            hero_3d_count: 0,
            total_3d_count: 0,
            max_hero_budget: DEFAULT_MAX_HERO_3D_MODELS,
            max_total_budget: DEFAULT_MAX_TOTAL_3D_ENTITIES,
            budget_ok: true,
            total_tokens_represented: 0,
            sync_ticks: 0,
        }
    }
}

/// Deterministic fixed timestep delta used by headless runtime systems.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RuntimeTimeStep {
    /// Frame delta time in seconds.
    pub dt_secs: f32,
}

impl Default for RuntimeTimeStep {
    fn default() -> Self {
        Self {
            dt_secs: DEFAULT_FIXED_DT_SECS,
        }
    }
}

/// Structured presentation, rig, VFX, and lifecycle events emitted by the tabletop runtime.
#[derive(Message, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TabletopSyncEvent {
    /// A new cluster entity was spawned from an incoming layout frame.
    ClusterSpawned {
        cluster_id: u64,
        object_id: ObjectId,
        count: u64,
        path_aura_id: Option<String>,
        lod_tier: ModelLodTier,
    },
    /// A cluster entity originated from splitting an existing cluster.
    ClusterSplit {
        cluster_id: u64,
        source_cluster_id: Option<u64>,
        count: u64,
    },
    /// A cluster entity was removed and despawned from the ECS world.
    ClusterDespawned {
        cluster_id: u64,
        object_id: ObjectId,
    },
    /// Clarity mode transitioned (`Tab` / `V` toggle).
    ClarityModeChanged {
        previous: TacticalClarityMode,
        next: TacticalClarityMode,
        transition_duration_secs: f32,
    },
    /// A Path aura VFX tag was bound or changed on a cluster entity.
    PathAuraBound {
        cluster_id: u64,
        object_id: ObjectId,
        path_aura_id: String,
        anim_clip: AnimClipState,
    },
    /// A summon entrance VFX burst should trigger for a newly entered entity.
    SummonTriggered {
        cluster_id: u64,
        object_id: ObjectId,
        path_aura_id: Option<String>,
        clip: AnimClipState,
    },
    /// A rig's active animation clip changed.
    AnimClipChanged {
        cluster_id: u64,
        object_id: ObjectId,
        previous: AnimClipState,
        next: AnimClipState,
    },
    /// The Commander camera rig retargeted to a new viewport mode or focus target.
    CameraTargetChanged {
        viewport_mode: TableViewportMode,
        focus_target: CameraFocusTarget,
    },
}

/// Bounded queue capturing emitted [`TabletopSyncEvent`] values for headless inspection
/// and downstream `ef-vfx-summon` consumption.
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VfxTriggerQueue {
    /// Retained emitted events in chronological order.
    pub events: Vec<TabletopSyncEvent>,
    /// Maximum number of events retained before evicting the oldest entries.
    pub max_retained: usize,
}

impl Default for VfxTriggerQueue {
    fn default() -> Self {
        Self {
            events: Vec::new(),
            max_retained: DEFAULT_MAX_RETAINED_VFX_EVENTS,
        }
    }
}

impl VfxTriggerQueue {
    /// Appends an event while enforcing `max_retained`.
    pub fn push(&mut self, event: TabletopSyncEvent) {
        if self.max_retained == 0 {
            return;
        }
        if self.events.len() >= self.max_retained {
            let overflow = self
                .events
                .len()
                .saturating_add(1)
                .saturating_sub(self.max_retained);
            self.events.drain(..overflow);
        }
        self.events.push(event);
    }

    /// Drains and returns all queued events.
    pub fn drain_all(&mut self) -> Vec<TabletopSyncEvent> {
        std::mem::take(&mut self.events)
    }

    /// Returns the number of currently queued events.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.events.len()
    }

    /// Returns `true` when no events are queued.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    /// Clears all queued events.
    pub fn clear(&mut self) {
        self.events.clear();
    }
}

/// Cached bookkeeping entry used for $O(N)$ diffing, split detection, and clean despawning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterSyncMeta {
    /// Spawned Bevy ECS entity for this cluster.
    pub entity: Entity,
    /// Representative object identifier.
    pub object_id: ObjectId,
    /// Controlling player seat.
    pub controller: PlayerId,
    /// Card definition identifier.
    pub card_def_id: CardDefId,
    /// Previous permanent count inside this cluster.
    pub count: u64,
    /// Member object IDs previously grouped inside this cluster.
    pub member_ids: Vec<ObjectId>,
    /// Previous active animation clip.
    pub anim_clip: AnimClipState,
    /// Previous bound Path aura identifier.
    pub path_aura_id: Option<String>,
}

/// Resource indexing live cluster entities by `cluster_id`.
#[derive(Resource, Debug, Clone, Default)]
pub struct TabletopClusterIndex {
    /// Active cluster metadata keyed by `cluster_id`.
    pub entries: BTreeMap<u64, ClusterSyncMeta>,
}

/// Computes deterministic camera `(eye, look_at)` coordinates for 1v1 or multi-seat Commander.
#[must_use]
pub fn compute_camera_pose(
    viewport_mode: TableViewportMode,
    focus_target: CameraFocusTarget,
    world_focus_hint: Option<[f32; 3]>,
) -> ([f32; 3], [f32; 3]) {
    let is_commander = viewport_mode == TableViewportMode::CommanderAdaptiveSeats;
    let safe_focus_hint = world_focus_hint.map(crate::swarm_bridge::sanitize_finite_vec3);
    match focus_target {
        CameraFocusTarget::Overview => {
            if is_commander {
                ([0.0, 12.0, 13.5], [0.0, 0.0, -0.5])
            } else {
                ([0.0, 9.5, 11.0], [0.0, 0.0, 0.0])
            }
        }
        CameraFocusTarget::ActiveSeat(player_id) => {
            let seat_pos =
                safe_focus_hint.unwrap_or_else(|| default_seat_anchor(player_id, is_commander));
            (
                [
                    seat_pos[0],
                    if is_commander { 6.2 } else { 5.8 },
                    seat_pos[2] + 6.4,
                ],
                [seat_pos[0], 0.0, seat_pos[2]],
            )
        }
        CameraFocusTarget::CombatLane => {
            if is_commander {
                ([0.0, 6.4, 7.2], [0.0, 0.25, 0.0])
            } else {
                ([0.0, 5.5, 6.0], [0.0, 0.2, 0.0])
            }
        }
        CameraFocusTarget::StackCenter => {
            if is_commander {
                ([2.4, 5.2, 6.6], [0.0, 1.4, 0.0])
            } else {
                ([2.0, 4.6, 5.8], [0.0, 1.2, 0.0])
            }
        }
        CameraFocusTarget::InspectCard(_object_id) => {
            let card_pos = safe_focus_hint.unwrap_or([0.0, 0.4, 0.8]);
            (
                [card_pos[0], card_pos[1] + 2.6, card_pos[2] + 3.2],
                [card_pos[0], card_pos[1] + 0.35, card_pos[2]],
            )
        }
    }
}

/// Canonical world-space zone tower anchors for a single 4-player Commander seat.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CommanderSeatZoneLayout {
    /// Library deck tower world position.
    pub library: [f32; 3],
    /// Graveyard tower world position.
    pub graveyard: [f32; 3],
    /// Command zone pedestal world position.
    pub command_zone: [f32; 3],
}

/// Returns a deterministic world-space anchor aligned with each seat's lane trim strip.
#[must_use]
pub fn default_seat_anchor(player_id: PlayerId, is_commander: bool) -> [f32; 3] {
    if !is_commander {
        return match player_id.0 % 2 {
            0 => [0.0, 0.0, 3.0],
            _ => [0.0, 0.0, -3.0],
        };
    }
    match player_id.0 % 4 {
        0 => [0.0, 0.0, 4.2],
        1 => [-5.6, 0.0, -0.4],
        2 => [0.0, 0.0, -4.2],
        _ => [5.6, 0.0, -0.4],
    }
}

/// Returns the non-overlapping 4-player pinwheel zone tower layout for `seat_index % 4`.
///
/// Every coordinate sits strictly inside its own seat quadrant so West (P2) and East (P4)
/// towers flank their own lanes rather than crowding North (P3).
#[must_use]
pub const fn commander_seat_zone_layout(seat_index: u8) -> CommanderSeatZoneLayout {
    match seat_index % 4 {
        0 => CommanderSeatZoneLayout {
            library: [-3.15, 0.0, 4.25],
            graveyard: [-2.05, 0.0, 4.25],
            command_zone: [3.15, 0.0, 4.25],
        },
        1 => CommanderSeatZoneLayout {
            library: [-6.35, 0.0, -2.45],
            graveyard: [-6.35, 0.0, -1.35],
            command_zone: [-6.35, 0.0, 1.65],
        },
        2 => CommanderSeatZoneLayout {
            library: [3.15, 0.0, -4.35],
            graveyard: [2.05, 0.0, -4.35],
            command_zone: [-3.15, 0.0, -4.35],
        },
        _ => CommanderSeatZoneLayout {
            library: [6.35, 0.0, 1.65],
            graveyard: [6.35, 0.0, 0.55],
            command_zone: [6.35, 0.0, -2.45],
        },
    }
}

/// Cubic ease-out curve clamped cleanly to `0.0..=1.0`.
#[must_use]
pub fn ease_out_cubic(t: f32) -> f32 {
    if !t.is_finite() {
        return 0.0;
    }
    let clamped = t.clamp(0.0, 1.0);
    let inv = 1.0 - clamped;
    1.0 - inv * inv * inv
}

/// Linearly interpolates two 3D vectors.
#[must_use]
pub fn lerp_3d(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let alpha = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let out = [
        a[0] + (b[0] - a[0]) * alpha,
        a[1] + (b[1] - a[1]) * alpha,
        a[2] + (b[2] - a[2]) * alpha,
    ];
    [
        if out[0].is_finite() { out[0] } else { 0.0 },
        if out[1].is_finite() { out[1] } else { 0.0 },
        if out[2].is_finite() { out[2] } else { 0.0 },
    ]
}

/// Computes Euclidean distance between two 3D points.
#[must_use]
pub fn distance_3d(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let dz = b[2] - a[2];
    let d = (dx * dx + dy * dy + dz * dz).sqrt();
    if d.is_finite() { d } else { 0.0 }
}
