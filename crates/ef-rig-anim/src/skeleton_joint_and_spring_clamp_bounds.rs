//! Pure-integer skeleton joint angle clamps (milliradians), bone-chain depth
//! caps (matching the 19-bone humanoid rig), and overflow-free integer spring
//! damping/stiffness step guards.
//!
//! Zero-Bevy (`default = []`), `#![forbid(unsafe_code)]`, pure integer, zero
//! floats, zero `HashMap`/`HashSet`/`std::time`/`rand`, `wasm32`-clean, and
//! pure ASCII. Zero duplicated hash helpers.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Lower global joint angle ceiling in milliradians (`-pi` rad).
pub const MIN_JOINT_MRAD: i32 = -3_142;

/// Upper global joint angle ceiling in milliradians (`+pi` rad).
pub const MAX_JOINT_MRAD: i32 = 3_142;

/// Maximum humanoid bone-chain depth (matches the 19-bone VRM/glTF skeleton).
pub const MAX_BONE_CHAIN_DEPTH: u8 = 19;

/// Basis-point unity ceiling (`10_000` == `100.00%`).
pub const RIG_BPS_SCALE: u16 = 10_000;

/// Maximum per-step angular velocity magnitude in milliradians.
pub const MAX_SPRING_VELOCITY_MRAD_PER_STEP: i32 = 1_500;

/// Validation failures returned by skeleton joint and spring clamp guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum RigAnimBoundsError {
    #[error("joint limits inverted: min_mrad {min_mrad} > max_mrad {max_mrad}")]
    InvertedJointLimits { min_mrad: i32, max_mrad: i32 },
    #[error("joint limit {value_mrad} outside [{MIN_JOINT_MRAD}, {MAX_JOINT_MRAD}]")]
    JointLimitOutOfRange { value_mrad: i32 },
    #[error("bone chain depth {depth} exceeds cap {MAX_BONE_CHAIN_DEPTH}")]
    BoneChainTooDeep { depth: u8 },
}

/// Inclusive angular range limits for a single skeleton joint in milliradians.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct JointAngleLimits {
    pub min_mrad: i32,
    pub max_mrad: i32,
}

impl JointAngleLimits {
    /// Constructs validated joint limits within `[-3_142, 3_142]` milliradians.
    ///
    /// # Errors
    ///
    /// Fails closed if either limit is out of global bounds or `min_mrad > max_mrad`.
    pub const fn new(min_mrad: i32, max_mrad: i32) -> Result<Self, RigAnimBoundsError> {
        if min_mrad < MIN_JOINT_MRAD || min_mrad > MAX_JOINT_MRAD {
            return Err(RigAnimBoundsError::JointLimitOutOfRange {
                value_mrad: min_mrad,
            });
        }
        if max_mrad < MIN_JOINT_MRAD || max_mrad > MAX_JOINT_MRAD {
            return Err(RigAnimBoundsError::JointLimitOutOfRange {
                value_mrad: max_mrad,
            });
        }
        if min_mrad > max_mrad {
            return Err(RigAnimBoundsError::InvertedJointLimits { min_mrad, max_mrad });
        }
        Ok(Self { min_mrad, max_mrad })
    }

    /// Returns a fail-safe normalized pair strictly within global bounds with `lo <= hi`.
    #[must_use]
    pub const fn normalized(self) -> (i32, i32) {
        let a = clamp_global_mrad_pure(self.min_mrad);
        let b = clamp_global_mrad_pure(self.max_mrad);
        if a <= b { (a, b) } else { (b, a) }
    }
}

/// Clamps any raw milliradian angle into `[-3_142, 3_142]`.
#[must_use]
pub const fn clamp_global_mrad_pure(angle_mrad: i32) -> i32 {
    if angle_mrad < MIN_JOINT_MRAD {
        MIN_JOINT_MRAD
    } else if angle_mrad > MAX_JOINT_MRAD {
        MAX_JOINT_MRAD
    } else {
        angle_mrad
    }
}

/// Clamps `angle_mrad` safely into `limits.normalized()` within global bounds.
#[must_use]
pub const fn clamp_joint_angle_mrad_pure(angle_mrad: i32, limits: JointAngleLimits) -> i32 {
    let (lo, hi) = limits.normalized();
    if angle_mrad < lo {
        lo
    } else if angle_mrad > hi {
        hi
    } else {
        angle_mrad
    }
}

/// Validates bone-chain depth strictly within `0..=19`.
///
/// # Errors
///
/// Returns [`RigAnimBoundsError::BoneChainTooDeep`] when `depth > MAX_BONE_CHAIN_DEPTH`.
pub const fn validate_bone_chain_depth_pure(depth: u8) -> Result<u8, RigAnimBoundsError> {
    if depth > MAX_BONE_CHAIN_DEPTH {
        return Err(RigAnimBoundsError::BoneChainTooDeep { depth });
    }
    Ok(depth)
}

/// Clamps raw spring stiffness or damping strictly into `0..=10_000` bps.
#[must_use]
pub const fn clamp_spring_bps_pure(raw_bps: u16) -> u16 {
    if raw_bps > RIG_BPS_SCALE {
        RIG_BPS_SCALE
    } else {
        raw_bps
    }
}

/// Discrete integer state for a single damped-spring secondary-motion joint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SpringJointState {
    pub angle_mrad: i32,
    pub velocity_mrad: i32,
}

/// Advances a damped-spring joint by one fixed tick using pure overflow-free `i64`
/// arithmetic. Enforces global/joint angle limits, velocity ceiling, and zeroes
/// outward velocity at hard stops to prevent numerical oscillation or explosion.
#[must_use]
pub const fn step_spring_joint_pure(
    state: SpringJointState,
    target_mrad: i32,
    limits: JointAngleLimits,
    stiffness_bps: u16,
    damping_bps: u16,
) -> SpringJointState {
    let (lo, hi) = limits.normalized();
    let cur_angle = clamp_joint_angle_mrad_pure(state.angle_mrad, limits);
    let tgt_angle = clamp_joint_angle_mrad_pure(target_mrad, limits);
    let stiff = clamp_spring_bps_pure(stiffness_bps) as i64;
    let damp = clamp_spring_bps_pure(damping_bps) as i64;
    let scale = RIG_BPS_SCALE as i64;

    let max_v = MAX_SPRING_VELOCITY_MRAD_PER_STEP as i64;
    let raw_vel = state.velocity_mrad as i64;
    let cur_vel = if raw_vel < -max_v {
        -max_v
    } else if raw_vel > max_v {
        max_v
    } else {
        raw_vel
    };

    let displacement = (tgt_angle as i64) - (cur_angle as i64);
    let accel = (displacement * stiff) / scale;
    let damped = (cur_vel * (scale - damp)) / scale;
    let sum_vel = damped + accel;
    let clamped_vel = if sum_vel < -max_v {
        -max_v
    } else if sum_vel > max_v {
        max_v
    } else {
        sum_vel
    };

    let raw_next = (cur_angle as i64) + clamped_vel;
    let next_angle = if raw_next < (lo as i64) {
        lo
    } else if raw_next > (hi as i64) {
        hi
    } else {
        raw_next as i32
    };

    // Zero outward velocity when pressing against a hard joint limit.
    let next_vel = if (next_angle == lo && clamped_vel < 0) || (next_angle == hi && clamped_vel > 0)
    {
        0
    } else {
        clamped_vel as i32
    };

    SpringJointState {
        angle_mrad: next_angle,
        velocity_mrad: next_vel,
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_joint_clamp_and_chain_depth_bounds() {
        let angle: i32 = kani::any();
        let limits = JointAngleLimits {
            min_mrad: kani::any(),
            max_mrad: kani::any(),
        };
        let (lo, hi) = limits.normalized();
        let clamped = clamp_joint_angle_mrad_pure(angle, limits);
        assert!(lo >= MIN_JOINT_MRAD && hi <= MAX_JOINT_MRAD && lo <= hi);
        assert!(clamped >= lo && clamped <= hi);

        let depth: u8 = kani::any();
        assert_eq!(
            validate_bone_chain_depth_pure(depth).is_ok(),
            depth <= MAX_BONE_CHAIN_DEPTH
        );
    }

    #[kani::proof]
    fn kani_spring_step_overflow_free_and_bounded() {
        let state = SpringJointState {
            angle_mrad: kani::any(),
            velocity_mrad: kani::any(),
        };
        let target: i32 = kani::any();
        let limits = JointAngleLimits {
            min_mrad: kani::any(),
            max_mrad: kani::any(),
        };
        let stiffness: u16 = kani::any();
        let damping: u16 = kani::any();

        let next = step_spring_joint_pure(state, target, limits, stiffness, damping);
        let (lo, hi) = limits.normalized();
        assert!(next.angle_mrad >= lo && next.angle_mrad <= hi);
        assert!(
            next.velocity_mrad >= -MAX_SPRING_VELOCITY_MRAD_PER_STEP
                && next.velocity_mrad <= MAX_SPRING_VELOCITY_MRAD_PER_STEP
        );
    }
}
