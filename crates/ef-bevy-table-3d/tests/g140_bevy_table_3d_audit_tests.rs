//! Focused audit regression tests for `ef-bevy-table-3d`.
//!
//! Covers non-finite guards in `ease_out_cubic`, `lerp_3d`, `distance_3d`,
//! `compute_spell_stack_poses`, and `GemCrystalMeshBuffers::validate`, plus
//! bounded `VfxTriggerQueue` eviction and `enforce_global_token_fan_mesh_budget`.

#![forbid(unsafe_code)]

use ef_arena_table_ux::{CameraFocusTarget, TableViewportMode};
use ef_bevy_table_3d::{
    GemCrystalMeshBuffers, GemcutBridgeError, MAX_TOKEN_FAN_TOTAL_MESHES_AT_1M, SpellStackItemSpec,
    TabletopSyncEvent, VfxTriggerQueue, compute_spell_stack_poses, distance_3d, ease_out_cubic,
    enforce_global_token_fan_mesh_budget, enforce_swarm_badge_mesh_budget, lerp_3d,
};
use ef_mtg_rules::{ObjectId, PlayerId};

#[test]
fn camera_easing_and_vector_math_sanitize_non_finite_inputs() {
    assert_eq!(ease_out_cubic(f32::NAN), 0.0);
    assert_eq!(ease_out_cubic(f32::INFINITY), 0.0);
    assert_eq!(ease_out_cubic(f32::NEG_INFINITY), 0.0);

    let l = lerp_3d([0.0, 1.0, 2.0], [10.0, 20.0, 30.0], f32::NAN);
    assert!(l.iter().all(|c| c.is_finite()));
    assert_eq!(l, [0.0, 1.0, 2.0]);

    let l_inf = lerp_3d([f32::INFINITY, 0.0, 0.0], [1.0, f32::NAN, 0.0], 0.5);
    assert!(l_inf.iter().all(|c| c.is_finite()));

    assert_eq!(distance_3d([0.0, 0.0, 0.0], [f32::MAX, f32::MAX, 0.0]), 0.0);
    assert_eq!(distance_3d([f32::NAN, 0.0, 0.0], [1.0, 0.0, 0.0]), 0.0);
}

#[test]
fn spell_stack_poses_sanitize_non_finite_anchor_and_cap_visible_slots() {
    let items: Vec<SpellStackItemSpec> = (1..=16_u64)
        .map(|id| {
            SpellStackItemSpec::new(ObjectId(id), format!("Spell {id}"), "Instant", "U", "", 0)
        })
        .collect();
    let poses = compute_spell_stack_poses(&items, [f32::NAN, f32::INFINITY, f32::NEG_INFINITY]);
    assert_eq!(poses.len(), 12);
    for pose in &poses {
        assert!(pose.position.iter().all(|c| c.is_finite()));
        assert!(pose.beam_height.is_finite() && pose.beam_height >= 0.25);
    }
}

#[test]
fn gem_buffer_validate_rejects_invalid_scale() {
    let mut buffers = GemCrystalMeshBuffers {
        positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        normals: vec![[0.0, 0.0, 1.0]; 3],
        indices: vec![0, 1, 2],
        face_count: 1,
        is_watertight: false,
        is_bounded: true,
        source_cut_id: "test".to_owned(),
        scale: f32::NAN,
    };
    assert!(matches!(
        buffers.validate(),
        Err(GemcutBridgeError::InvalidScale(_))
    ));
    buffers.scale = 0.0;
    assert!(matches!(
        buffers.validate(),
        Err(GemcutBridgeError::InvalidScale(_))
    ));
    buffers.scale = 1.0;
    assert!(buffers.validate().is_ok());
}

#[test]
fn mesh_budgets_and_vfx_queue_stay_bounded() {
    let counts = vec![10_000_u64; 30];
    let alloc = enforce_global_token_fan_mesh_budget(&counts, MAX_TOKEN_FAN_TOTAL_MESHES_AT_1M);
    assert!(alloc.iter().copied().sum::<usize>() <= MAX_TOKEN_FAN_TOTAL_MESHES_AT_1M);

    let pairs: Vec<(u64, usize)> = (0..30).map(|i| (10_000 + i, 5)).collect();
    let badge_alloc = enforce_swarm_badge_mesh_budget(&pairs, MAX_TOKEN_FAN_TOTAL_MESHES_AT_1M);
    assert!(badge_alloc.iter().copied().sum::<usize>() <= MAX_TOKEN_FAN_TOTAL_MESHES_AT_1M);

    let mut queue = VfxTriggerQueue {
        events: Vec::new(),
        max_retained: 3,
    };
    for seat in 0..8_u32 {
        queue.push(TabletopSyncEvent::CameraTargetChanged {
            viewport_mode: TableViewportMode::CommanderAdaptiveSeats,
            focus_target: CameraFocusTarget::ActiveSeat(PlayerId(seat)),
        });
    }
    assert_eq!(queue.len(), 3);
}
