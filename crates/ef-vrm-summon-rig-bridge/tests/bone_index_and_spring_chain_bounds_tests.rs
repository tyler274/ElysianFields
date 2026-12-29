use ef_vrm_summon_rig_bridge::{
    MAX_ACTIVE_RIG_CAP, MAX_CHAIN_NODES_BOUND, MAX_RIG_BONES, MAX_SPRING_BONE_CHAIN_NODES,
    MAX_TOTAL_NODES_BOUND, MAX_TOTAL_SPRING_BONE_NODES, MIN_ACTIVE_RIG_CAP,
    SPRING_DAMPING_BPS_SCALE, VrmRigBoundError, apply_spring_damping_velocity_pure,
    clamp_active_rig_cap_pure, clamp_spring_damping_bps_pure, release_active_rigs_bounded_pure,
    reserve_active_rigs_bounded_pure, validate_spring_chain_node_count_pure,
    validate_vrm_bone_index_pure,
};

#[test]
fn vrm_bone_index_and_spring_chain_node_limits() {
    const { assert!(MAX_CHAIN_NODES_BOUND == MAX_SPRING_BONE_CHAIN_NODES) };
    const { assert!(MAX_TOTAL_NODES_BOUND == MAX_TOTAL_SPRING_BONE_NODES) };

    assert_eq!(validate_vrm_bone_index_pure(0, 64), Ok(0));
    assert_eq!(validate_vrm_bone_index_pure(63, 64), Ok(63));
    assert_eq!(
        validate_vrm_bone_index_pure(64, 64),
        Err(VrmRigBoundError::BoneIndexOutOfRange {
            bone_index: 64,
            bone_count: 64,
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

    assert_eq!(validate_spring_chain_node_count_pure(80, 16), Ok(96));
    assert_eq!(
        validate_spring_chain_node_count_pure(81, 16),
        Err(VrmRigBoundError::TotalSpringNodesExceeded {
            existing_nodes: 81,
            chain_nodes: 16,
        })
    );
    assert_eq!(
        validate_spring_chain_node_count_pure(0, 0),
        Err(VrmRigBoundError::InvalidChainNodeCount { chain_nodes: 0 })
    );
}

#[test]
fn spring_damping_bps_and_velocity_decay_stay_bounded() {
    assert_eq!(
        clamp_spring_damping_bps_pure(20_000),
        SPRING_DAMPING_BPS_SCALE
    );
    assert_eq!(apply_spring_damping_velocity_pure(1_000, 0), 1_000);
    assert_eq!(apply_spring_damping_velocity_pure(1_000, 2_500), 750);
    assert_eq!(apply_spring_damping_velocity_pure(-1_000, 2_500), -750);
    assert_eq!(
        apply_spring_damping_velocity_pure(i32::MIN, SPRING_DAMPING_BPS_SCALE),
        0
    );
    assert_eq!(apply_spring_damping_velocity_pure(i32::MIN, 0), i32::MIN);
}

#[test]
fn active_rig_cap_reservation_and_release_conserve_counts() {
    assert_eq!(clamp_active_rig_cap_pure(0), MIN_ACTIVE_RIG_CAP);
    assert_eq!(clamp_active_rig_cap_pure(999), MAX_ACTIVE_RIG_CAP);

    let out = reserve_active_rigs_bounded_pure(14, 16, 5);
    assert_eq!(out.cap, 16);
    assert_eq!(out.active_after, 16);
    assert_eq!(out.granted, 2);
    assert_eq!(out.rejected, 3);
    assert_eq!(out.granted + out.rejected, 5);

    assert_eq!(release_active_rigs_bounded_pure(out.active_after, 50), 0);
}
