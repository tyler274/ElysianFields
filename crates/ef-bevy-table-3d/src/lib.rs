#![forbid(unsafe_code)]
//! Headless Bevy `0.20.1` 3D animated card model, clarity transition, and 4p camera runtime.

pub mod card_face_compose;
pub mod commander_frame_optics;
pub mod components;
pub mod fx_math;
pub mod gemcut_bridge;
pub mod live_material_bridge;
pub mod plugin;
pub mod resources;
pub mod rig_binding;
#[cfg(feature = "3d-pbr")]
pub mod scene_3d;
pub mod swarm_bridge;
pub mod systems;
pub mod table_slot_and_orbit_bounds;
pub mod weather_gem_bridge;

pub use fx_math::{
    ATTACK_LUNGE_DURATION_SECS, BLOCK_LUNGE_DURATION_SECS, CombatLungeKind, CombatLungeState,
    MAX_TOKEN_FAN_LAYERS, MAX_TOKEN_FAN_TOTAL_MESHES_AT_1M, SPELL_STACK_ANCHOR,
    SPELL_STACK_MAX_VISIBLE_SLOTS, SPELL_STACK_STAGGER_X, SPELL_STACK_STAGGER_Z,
    SPELL_STACK_STEP_HEIGHT, SpellStackItemSpec, SpellStackSlotPose, StackManaColor,
    TokenFanLayerOffset, compute_spell_stack_poses, compute_token_fan_offsets,
    compute_token_fan_offsets_for_total_layers, ease_in_out_cubic,
    enforce_global_token_fan_mesh_budget, logarithmic_token_fan_count, tap_angle_eased,
};

#[cfg(feature = "3d-pbr")]
pub use scene_3d::{
    ARENA_TABLE_DEPTH, ARENA_TABLE_WIDTH, ArenaSeatLane, ArenaTableSurface,
    BattlefieldTargetingArc, BurstTriggerTracker, CARD_SLAB_LENGTH, CARD_SLAB_THICKNESS,
    CARD_SLAB_WIDTH, Card3dCommanderHalo, Card3dFaceSpec, Card3dHoloPrism, Card3dInspectState,
    Card3dLandHalo, Card3dMesh, Card3dMotionState, Card3dRimGlow, Card3dRole, CardBurstKind,
    CardBurstRing, CardFaceCacheKey, CardFaceTextureCache, CardPointerState, CombatLungeRequest,
    EfTabletop3dScenePlugin, MIN_UNOBSTRUCTED_TABLE_RATIO, SeatZoneCounts, SpellStackRimBorder,
    SpellStackTowerCard, Table3dBurstRingQueue, Table3dCombatLungeQueue, Table3dInteractionEvent,
    Table3dSceneAssets, Table3dSceneConfig, Table3dSpellStackQueue, Table3dTargetingArcQueue,
    Table3dZoneTowers, Tabletop3dCamera, TargetingArcKind, TokenFanLayerMesh, ZoneTower3d,
    ZoneTowerKind, animate_holo_prisms_and_towers, build_card_slab_mesh, build_commander_halo_mesh,
    build_procedural_arena_table_texture, card_target_motion, cubic_bezier_3d,
    default_commander_demo_arcs, default_face_spec_for_entity, draw_burst_gizmo_rings,
    draw_spell_stack_resolve_beams, draw_targeting_gizmo_arcs, on_card_pointer_click,
    on_card_pointer_out, on_card_pointer_over, setup_tabletop_3d_scene, step_burst_rings,
    sync_3d_camera_from_rig, sync_card_3d_meshes, sync_spell_stack_tower, targeting_arc_colors,
    targeting_arc_controls, tower_height_for_count,
};

pub use card_face_compose::{
    CARD_FACE_PIP_GAP_PX, CARD_FACE_PIP_RENDER_PX, CARD_FACE_PIP_RIGHT_MARGIN_PX,
    CARD_FACE_PIP_TARGET_PX, CARD_FACE_PIP_TOP_Y, MAX_CARD_FACE_PIP_TOKENS,
    apply_arena_frame_bevel_rgba8, card_face_pixel_fnv1a64, compose_card_face_with_pips_and_bevel,
    composite_mana_pips_rgba8, parse_mana_cost_tokens, sanitize_mana_cost_for_base_raster,
};
pub use commander_frame_optics::{
    CommanderFrameOpticsInput, CommanderFrameOpticsUniforms, FRAME_MAX_CLEARCOAT,
    FRAME_MAX_DECAY_DT_SECS, FRAME_MAX_IOR, FRAME_MAX_REFRACTION_RIM_GAIN, FRAME_MAX_ROUGHNESS,
    FRAME_MIN_CLEARCOAT, FRAME_MIN_IOR, FRAME_MIN_ROUGHNESS, FRAME_STORM_FLASH_DECAY_RATE,
    compute_commander_frame_optics, step_storm_flash_peak,
};
pub use components::{Card3dEntity, HeroRigController, SwarmClusterTransform};
pub use gemcut_bridge::{
    GEM_STELLARON_ALPHA_MAX, GEM_STELLARON_ALPHA_MIN, GEM_STELLARON_LDR_MAX_BASE_EMISSIVE,
    GEM_STELLARON_MAX_HDR_EMISSIVE, GemCrystalMeshBuffers, GemcutBridgeError,
    GemstoneCrystalDescriptor, StellaronGemVariant, build_gem_crystal_buffers,
    build_gemcut_crystal_asset, build_gemstone_crystal_descriptor, build_preset_crystal_buffers,
    clamp_emissive_preserving_hue,
};
#[cfg(feature = "3d-pbr")]
pub use gemcut_bridge::{
    build_bevy_gem_material, build_bevy_gem_mesh, build_stellaron_preset_mesh,
};
pub use live_material_bridge::{
    BRIDGE_MAX_DENIER, BRIDGE_MAX_DISPERSION, BRIDGE_MAX_HDR_EMISSIVE,
    BRIDGE_MAX_INTAGLIO_RELIEF_UM, BRIDGE_MAX_IOR, BRIDGE_MAX_ROUGHNESS, BRIDGE_MIN_DENIER,
    BRIDGE_MIN_IOR, BRIDGE_MIN_ROUGHNESS, BRIDGE_REDUCED_MOTION_FLASH_CAP,
    TabletopLiveMaterialDescriptor, TabletopLiveMaterialInput, TabletopMaterialProfileKind,
    build_tabletop_live_material_descriptor, build_tabletop_live_material_from_atmosphere,
};
pub use plugin::{Tabletop3dRuntimePlugin, Tabletop3dScheduleSet, build_headless_tabletop_3d_app};
pub use resources::{
    BudgetTelemetryResource, ClarityTransitionState, ClusterSyncMeta, CommanderCameraRig,
    CommanderSeatZoneLayout, DEFAULT_CAMERA_DAMPING, DEFAULT_CLARITY_TRANSITION_SECS,
    DEFAULT_FIXED_DT_SECS, DEFAULT_MAX_RETAINED_VFX_EVENTS, DEFAULT_SPLIT_ANIM_DURATION_SECS,
    PendingTableFrame, RuntimeTimeStep, TabletopClusterIndex, TabletopSyncEvent, VfxTriggerQueue,
    commander_seat_zone_layout, compute_camera_pose, default_seat_anchor, distance_3d,
    ease_out_cubic, lerp_3d,
};
pub use rig_binding::{
    RigClipSpec, VfxAuraBinding, build_vfx_aura_binding, rig_clip_spec, sample_table_rig_pose,
};
#[cfg(feature = "3d-pbr")]
pub use swarm_bridge::sync_swarm_badge_adapters_to_face_specs;
pub use swarm_bridge::{
    SWARM_BADGE_MAX_DISPLAY_INSTANCES, SwarmBadgeAdapter, apply_swarm_badge_to_cluster_transform,
    apply_swarm_badge_to_face_input, bake_swarm_badge_face_rgba8, clamped_swarm_display_instances,
    default_face_input_for_swarm, enforce_swarm_badge_mesh_budget, sanitize_finite_f32,
    sanitize_finite_vec3, sanitize_swarm_badge_ascii, sync_swarm_badge_adapters_to_clusters,
    transform_is_finite,
};
pub use systems::{
    advance_clarity_transition, step_hero_rig_and_camera, sync_arena_frame_to_ecs,
    update_budget_telemetry,
};
pub use table_slot_and_orbit_bounds::{
    MAX_CARD_ELEVATION_MM, MAX_ORBIT_PITCH_DDEG, MAX_TABLE_GRID_COLS, MAX_TABLE_GRID_ROWS,
    MIN_CARD_ELEVATION_MM, MIN_ORBIT_PITCH_DDEG, TABLE_3D_BOUNDS_KANI_HARNESS_COUNT,
    Table3dBoundsError, TableOrbitPoseBounded, TableSlotCoord, YAW_FULL_CIRCLE_DDEG,
    clamp_card_elevation_mm_pure, clamp_orbit_pitch_ddeg_pure, clamp_slot_grid_coord_pure,
    validate_slot_grid_coord_pure, wrap_orbit_yaw_ddeg_pure,
};
pub use weather_gem_bridge::{
    TABLETOP_DRY_ROUGHNESS_BASELINE, TABLETOP_INTAGLIO_MAX_TIER_RANK,
    TABLETOP_INTAGLIO_SCORE_MAX_BPS, TABLETOP_MAX_THUNDER_DELAY_MS,
    TABLETOP_REDUCED_MOTION_FLASH_CAP, TABLETOP_WET_ROUGHNESS_FLOOR,
    TabletopAtmosphereFxDescriptor, TabletopAtmosphereFxInput, TabletopWeatherGemOutputs,
    TabletopWeatherGemState, build_tabletop_atmosphere_fx, sync_tabletop_weather_gem_fx,
};
