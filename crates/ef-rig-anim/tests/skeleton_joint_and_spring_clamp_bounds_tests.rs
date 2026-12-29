use ef_rig_anim::{
    JointAngleLimits, MAX_BONE_CHAIN_DEPTH, MAX_JOINT_MRAD, MAX_SPRING_VELOCITY_MRAD_PER_STEP,
    MIN_JOINT_MRAD, RIG_BPS_SCALE, RigAnimBoundsError, SpringJointState,
    clamp_joint_angle_mrad_pure, clamp_spring_bps_pure, step_spring_joint_pure,
    validate_bone_chain_depth_pure,
};

#[test]
fn joint_limits_and_bone_chain_depth_validate_fail_closed() {
    assert_eq!(
        JointAngleLimits::new(500, -500),
        Err(RigAnimBoundsError::InvertedJointLimits {
            min_mrad: 500,
            max_mrad: -500,
        })
    );
    assert_eq!(
        JointAngleLimits::new(MIN_JOINT_MRAD - 1, 0),
        Err(RigAnimBoundsError::JointLimitOutOfRange {
            value_mrad: MIN_JOINT_MRAD - 1,
        })
    );
    assert_eq!(
        validate_bone_chain_depth_pure(MAX_BONE_CHAIN_DEPTH + 1),
        Err(RigAnimBoundsError::BoneChainTooDeep {
            depth: MAX_BONE_CHAIN_DEPTH + 1,
        })
    );
    assert_eq!(
        validate_bone_chain_depth_pure(MAX_BONE_CHAIN_DEPTH),
        Ok(MAX_BONE_CHAIN_DEPTH)
    );

    let knee = JointAngleLimits::new(0, 2_400).expect("valid knee limits");
    assert_eq!(clamp_joint_angle_mrad_pure(-300, knee), 0);
    assert_eq!(clamp_joint_angle_mrad_pure(1_200, knee), 1_200);
    assert_eq!(clamp_joint_angle_mrad_pure(5_000, knee), 2_400);
    assert_eq!(clamp_spring_bps_pure(u16::MAX), RIG_BPS_SCALE);
}

#[test]
fn integer_spring_step_converges_and_zeroes_outward_stop_velocity() {
    let limits = JointAngleLimits::new(-1_000, 1_000).expect("valid limits");
    let mut state = SpringJointState {
        angle_mrad: 0,
        velocity_mrad: 0,
    };
    for _ in 0..40 {
        state = step_spring_joint_pure(state, 800, limits, 3_000, 4_500);
        assert!((limits.min_mrad..=limits.max_mrad).contains(&state.angle_mrad));
        assert!(
            (-MAX_SPRING_VELOCITY_MRAD_PER_STEP..=MAX_SPRING_VELOCITY_MRAD_PER_STEP)
                .contains(&state.velocity_mrad)
        );
    }
    assert!((state.angle_mrad - 800).abs() <= 20);

    // Extreme values stay strictly bounded and zero outward velocity at upper stop.
    let slammed = step_spring_joint_pure(
        SpringJointState {
            angle_mrad: MAX_JOINT_MRAD,
            velocity_mrad: i32::MAX,
        },
        MAX_JOINT_MRAD,
        limits,
        u16::MAX,
        0,
    );
    assert_eq!(slammed.angle_mrad, 1_000);
    assert_eq!(slammed.velocity_mrad, 0);
}
