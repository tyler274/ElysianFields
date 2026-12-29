#![forbid(unsafe_code)]
//! Integration QA tests for VRM summon rig bone maps, spring-chain node limits,
//! summon scale clamping, velocity damping, and active rig cap conservation.

use ef_vrm_summon_rig_bridge::{
    DEFAULT_ACTIVE_RIG_CAP, MAX_ACTIVE_RIG_CAP, MAX_CHAIN_NODES_BOUND, MAX_RIG_BONES,
    MAX_SUMMON_SCALE, MAX_TOTAL_NODES_BOUND, MIN_ACTIVE_RIG_CAP, MIN_SUMMON_SCALE,
    SPRING_DAMPING_BPS_SCALE, StageSlot, VrmRigBoundError, apply_spring_damping_velocity_pure,
    build_default_summon_binding, clamp_active_rig_cap_pure, clamp_spring_damping_bps_pure,
    clamp_summon_scale, release_active_rigs_bounded_pure, reserve_active_rigs_bounded_pure,
    run_vrm_summon_rig_showcase, validate_binding, validate_spring_chain_node_count_pure,
    validate_vrm_bone_index_pure,
};

#[test]
fn bone_map_indices_and_spring_chain_limits_fail_closed() {
    assert_eq!(validate_vrm_bone_index_pure(0, MAX_RIG_BONES), Ok(0));
    assert_eq!(
        validate_vrm_bone_index_pure(MAX_RIG_BONES - 1, MAX_RIG_BONES),
        Ok(MAX_RIG_BONES - 1)
    );
    assert_eq!(
        validate_vrm_bone_index_pure(MAX_RIG_BONES, MAX_RIG_BONES),
        Err(VrmRigBoundError::BoneIndexOutOfRange {
            bone_index: MAX_RIG_BONES,
            bone_count: MAX_RIG_BONES,
        })
    );
    assert_eq!(
        validate_vrm_bone_index_pure(0, 0),
        Err(VrmRigBoundError::InvalidBoneCount { bone_count: 0 })
    );
    assert_eq!(
        validate_vrm_bone_index_pure(0, MAX_RIG_BONES + 1),
        Err(VrmRigBoundError::InvalidBoneCount {
            bone_count: MAX_RIG_BONES + 1,
        })
    );

    assert_eq!(
        validate_spring_chain_node_count_pure(
            MAX_TOTAL_NODES_BOUND - MAX_CHAIN_NODES_BOUND,
            MAX_CHAIN_NODES_BOUND,
        ),
        Ok(MAX_TOTAL_NODES_BOUND)
    );
    assert_eq!(
        validate_spring_chain_node_count_pure(0, 0),
        Err(VrmRigBoundError::InvalidChainNodeCount { chain_nodes: 0 })
    );
    assert_eq!(
        validate_spring_chain_node_count_pure(0, MAX_CHAIN_NODES_BOUND + 1),
        Err(VrmRigBoundError::InvalidChainNodeCount {
            chain_nodes: MAX_CHAIN_NODES_BOUND + 1,
        })
    );
    assert_eq!(
        validate_spring_chain_node_count_pure(MAX_TOTAL_NODES_BOUND, 1),
        Err(VrmRigBoundError::TotalSpringNodesExceeded {
            existing_nodes: MAX_TOTAL_NODES_BOUND,
            chain_nodes: 1,
        })
    );
    assert_eq!(
        validate_spring_chain_node_count_pure(usize::MAX, 1),
        Err(VrmRigBoundError::TotalSpringNodesExceeded {
            existing_nodes: usize::MAX,
            chain_nodes: 1,
        })
    );
}

#[test]
fn summon_scale_clamping_default_binding_and_showcase_determinism() {
    let (low, low_clamped) = clamp_summon_scale(-10.0).expect("finite low scale clamps");
    assert_eq!(low, MIN_SUMMON_SCALE);
    assert!(low_clamped);

    let (high, high_clamped) = clamp_summon_scale(100.0).expect("finite high scale clamps");
    assert_eq!(high, MAX_SUMMON_SCALE);
    assert!(high_clamped);

    let mid_req = (MIN_SUMMON_SCALE + MAX_SUMMON_SCALE) * 0.5;
    let (mid, mid_clamped) = clamp_summon_scale(mid_req).expect("mid scale valid");
    assert_eq!(mid, mid_req);
    assert!(!mid_clamped);

    assert!(clamp_summon_scale(f32::NAN).is_err());
    assert!(clamp_summon_scale(f32::INFINITY).is_err());

    let binding =
        build_default_summon_binding("qa_actor_01", "QA Actor", 42, StageSlot::Center, 1.0)
            .expect("default summon binding succeeds");
    assert!(validate_binding(&binding).is_ok());

    let r1 = run_vrm_summon_rig_showcase();
    let r2 = run_vrm_summon_rig_showcase();
    assert_eq!(r1, r2);
}

#[test]
fn spring_damping_velocity_and_active_rig_cap_conservation() {
    assert_eq!(
        clamp_spring_damping_bps_pure(u16::MAX),
        SPRING_DAMPING_BPS_SCALE
    );
    let mut prev_pos = apply_spring_damping_velocity_pure(10_000, 0);
    let mut prev_neg = apply_spring_damping_velocity_pure(-10_000, 0);
    assert_eq!(prev_pos, 10_000);
    assert_eq!(prev_neg, -10_000);
    for damp in (500..=SPRING_DAMPING_BPS_SCALE).step_by(500) {
        let cur_pos = apply_spring_damping_velocity_pure(10_000, damp);
        let cur_neg = apply_spring_damping_velocity_pure(-10_000, damp);
        assert!(cur_pos.unsigned_abs() <= prev_pos.unsigned_abs());
        assert!(cur_neg.unsigned_abs() <= prev_neg.unsigned_abs());
        prev_pos = cur_pos;
        prev_neg = cur_neg;
    }
    assert_eq!(prev_pos, 0);
    assert_eq!(prev_neg, 0);
    assert_eq!(
        apply_spring_damping_velocity_pure(i32::MIN, SPRING_DAMPING_BPS_SCALE),
        0
    );
    assert_eq!(apply_spring_damping_velocity_pure(i32::MAX, 0), i32::MAX);

    for (req_cap, expected_cap) in [
        (0, MIN_ACTIVE_RIG_CAP),
        (DEFAULT_ACTIVE_RIG_CAP, DEFAULT_ACTIVE_RIG_CAP),
        (MAX_ACTIVE_RIG_CAP, MAX_ACTIVE_RIG_CAP),
        (u16::MAX, MAX_ACTIVE_RIG_CAP),
    ] {
        assert_eq!(clamp_active_rig_cap_pure(req_cap), expected_cap);
        let res = reserve_active_rigs_bounded_pure(expected_cap.saturating_sub(2), req_cap, 5);
        assert_eq!(res.cap, expected_cap);
        assert!(res.active_after <= res.cap);
        assert_eq!(res.granted + res.rejected, 5);
        assert_eq!(
            release_active_rigs_bounded_pure(res.active_after, u16::MAX),
            0
        );
    }
}
