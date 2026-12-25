//! Headless Bevy `0.20.1` 3D animated card model, clarity transition, and 4p camera runtime.

pub mod components;
pub mod plugin;
pub mod resources;
pub mod rig_binding;
pub mod systems;

pub use components::{Card3dEntity, HeroRigController, SwarmClusterTransform};
pub use plugin::{Tabletop3dRuntimePlugin, build_headless_tabletop_3d_app};
pub use resources::{
    BudgetTelemetryResource, ClarityTransitionState, ClusterSyncMeta, CommanderCameraRig,
    DEFAULT_CAMERA_DAMPING, DEFAULT_CLARITY_TRANSITION_SECS, DEFAULT_FIXED_DT_SECS,
    DEFAULT_MAX_RETAINED_VFX_EVENTS, DEFAULT_SPLIT_ANIM_DURATION_SECS, PendingTableFrame,
    RuntimeTimeStep, TabletopClusterIndex, TabletopSyncEvent, VfxTriggerQueue, compute_camera_pose,
    default_seat_anchor, distance_3d, ease_out_cubic, lerp_3d,
};
pub use rig_binding::{
    RigClipSpec, VfxAuraBinding, build_vfx_aura_binding, rig_clip_spec, sample_table_rig_pose,
};
pub use systems::{
    advance_clarity_transition, step_hero_rig_and_camera, sync_arena_frame_to_ecs,
    update_budget_telemetry,
};
