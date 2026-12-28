# Rig Animation Skeleton Joint & Spring Clamp Bounds

`ef-rig-anim::skeleton_joint_and_spring_clamp_bounds` provides pure-integer, zero-Bevy, `wasm32`-clean joint angle clamping (milliradians), bone-chain depth caps, and overflow-free damped spring stepping.

## Guarantees

- **Milliradian Joint Clamps**: `JointAngleLimits::new` validates bounds within `[-3_142, 3_142]` milliradians (`-pi..=+pi` rad) and rejects inverted ranges. `clamp_joint_angle_mrad_pure` normalizes and clamps safely without panicking.
- **Bone-Chain Depth Cap**: `validate_bone_chain_depth_pure` caps bone-chain depth at `MAX_BONE_CHAIN_DEPTH` (`19`, matching the 19-bone humanoid rig).
- **Overflow-Free Integer Spring Step**: `step_spring_joint_pure` computes damped spring integration in `i64`, clamps velocity to `[-1_500, 1_500]` milliradians/step, clamps angle to joint limits, and zeroes outward velocity at hard stops.

## Formal Proof Harnesses

- `kani_joint_clamp_and_chain_depth_bounds`: proves normalized joint clamping and exact bone-chain depth validation.
- `kani_spring_step_overflow_free_and_bounded`: proves zero overflow/panic and angle/velocity ceilings across arbitrary inputs.
