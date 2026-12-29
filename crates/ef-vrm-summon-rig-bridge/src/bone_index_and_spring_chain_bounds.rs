#![forbid(unsafe_code)]
//! VRM bone index validation (`idx < bone_count <= MAX_RIG_BONES`), spring-chain
//! damping basis-point clamping (`0..=10_000`), and active rig cap clamping.
//!
//! Pure integer arithmetic only: zero floats, zero `HashMap`/`HashSet`, zero `std::time`,
//! zero randomness, and zero unsafe code.

use serde::{Deserialize, Serialize};

use crate::rig::{MAX_SPRING_BONE_CHAIN_NODES, MAX_TOTAL_SPRING_BONE_NODES};

/// Hard ceiling for bone count in a validated VRM summon rig.
pub const MAX_RIG_BONES: u32 = 1_024;

/// Re-exported per-chain spring-bone node limit.
pub const MAX_CHAIN_NODES_BOUND: usize = MAX_SPRING_BONE_CHAIN_NODES;

/// Re-exported per-rig total spring-bone node limit.
pub const MAX_TOTAL_NODES_BOUND: usize = MAX_TOTAL_SPRING_BONE_NODES;

/// Basis-point denominator for spring-chain damping (`10_000` bps = full damping).
pub const SPRING_DAMPING_BPS_SCALE: u16 = 10_000;

/// Minimum allowed concurrent active rig cap.
pub const MIN_ACTIVE_RIG_CAP: u16 = 1;

/// Default concurrent active rig cap.
pub const DEFAULT_ACTIVE_RIG_CAP: u16 = 16;

/// Hard upper bound for concurrent active rig cap.
pub const MAX_ACTIVE_RIG_CAP: u16 = 64;

/// Deterministic error returned when VRM bone or spring-chain limits are violated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VrmRigBoundError {
    /// Declared bone count was zero or exceeded [`MAX_RIG_BONES`].
    InvalidBoneCount { bone_count: u32 },
    /// Bone index fell outside `0..bone_count`.
    BoneIndexOutOfRange { bone_index: u32, bone_count: u32 },
    /// Spring-bone chain node count was zero or exceeded [`MAX_CHAIN_NODES_BOUND`].
    InvalidChainNodeCount { chain_nodes: usize },
    /// Adding this chain would exceed [`MAX_TOTAL_NODES_BOUND`] or overflow `usize`.
    TotalSpringNodesExceeded {
        existing_nodes: usize,
        chain_nodes: usize,
    },
}

/// Bounded reservation result obeying `active_after <= cap` and `granted + rejected == requested`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RigCapReservation {
    pub active_after: u16,
    pub cap: u16,
    pub granted: u16,
    pub rejected: u16,
}

/// Validates that `bone_count` lies inside `1..=MAX_RIG_BONES` and `bone_index < bone_count`.
pub const fn validate_vrm_bone_index_pure(
    bone_index: u32,
    bone_count: u32,
) -> Result<u32, VrmRigBoundError> {
    if bone_count == 0 || bone_count > MAX_RIG_BONES {
        return Err(VrmRigBoundError::InvalidBoneCount { bone_count });
    }
    if bone_index >= bone_count {
        return Err(VrmRigBoundError::BoneIndexOutOfRange {
            bone_index,
            bone_count,
        });
    }
    Ok(bone_index)
}

/// Validates adding a spring-bone chain against both per-chain and per-rig node limits.
pub const fn validate_spring_chain_node_count_pure(
    existing_nodes: usize,
    chain_nodes: usize,
) -> Result<usize, VrmRigBoundError> {
    if chain_nodes == 0 || chain_nodes > MAX_CHAIN_NODES_BOUND {
        return Err(VrmRigBoundError::InvalidChainNodeCount { chain_nodes });
    }
    match existing_nodes.checked_add(chain_nodes) {
        Some(total) if total <= MAX_TOTAL_NODES_BOUND => Ok(total),
        _ => Err(VrmRigBoundError::TotalSpringNodesExceeded {
            existing_nodes,
            chain_nodes,
        }),
    }
}

/// Clamps a spring-chain damping factor strictly into `0..=SPRING_DAMPING_BPS_SCALE`.
#[must_use]
pub const fn clamp_spring_damping_bps_pure(raw_bps: u16) -> u16 {
    if raw_bps > SPRING_DAMPING_BPS_SCALE {
        SPRING_DAMPING_BPS_SCALE
    } else {
        raw_bps
    }
}

/// Applies integer spring damping to signed velocity in mm/s without overflow,
/// guaranteeing `next.unsigned_abs() <= velocity_mm_s.unsigned_abs()`.
#[must_use]
pub const fn apply_spring_damping_velocity_pure(velocity_mm_s: i32, damping_bps: u16) -> i32 {
    let eff_damping = clamp_spring_damping_bps_pure(damping_bps) as i64;
    let keep_bps = (SPRING_DAMPING_BPS_SCALE as i64) - eff_damping;
    let scaled = ((velocity_mm_s as i64) * keep_bps) / (SPRING_DAMPING_BPS_SCALE as i64);
    scaled as i32
}

/// Clamps an active rig capacity into `[MIN_ACTIVE_RIG_CAP, MAX_ACTIVE_RIG_CAP]`.
#[must_use]
pub const fn clamp_active_rig_cap_pure(requested_cap: u16) -> u16 {
    if requested_cap < MIN_ACTIVE_RIG_CAP {
        MIN_ACTIVE_RIG_CAP
    } else if requested_cap > MAX_ACTIVE_RIG_CAP {
        MAX_ACTIVE_RIG_CAP
    } else {
        requested_cap
    }
}

/// Reserves active VRM rig slots against a clamped cap, guaranteeing
/// `active_after <= cap` and `granted + rejected == add_rigs`.
#[must_use]
pub const fn reserve_active_rigs_bounded_pure(
    active: u16,
    requested_cap: u16,
    add_rigs: u16,
) -> RigCapReservation {
    let eff_cap = clamp_active_rig_cap_pure(requested_cap);
    let eff_active = if active > eff_cap { eff_cap } else { active };
    let headroom = eff_cap - eff_active;
    let granted = if add_rigs <= headroom {
        add_rigs
    } else {
        headroom
    };
    let rejected = add_rigs - granted;
    RigCapReservation {
        active_after: eff_active + granted,
        cap: eff_cap,
        granted,
        rejected,
    }
}

/// Releases active rig slots safely without underflow.
#[must_use]
pub const fn release_active_rigs_bounded_pure(active: u16, release: u16) -> u16 {
    active.saturating_sub(release)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_vrm_bone_index_and_rig_cap_bounds() {
        let bone_index: u32 = kani::any();
        let bone_count: u32 = kani::any();

        match validate_vrm_bone_index_pure(bone_index, bone_count) {
            Ok(idx) => {
                assert!(bone_count >= 1 && bone_count <= MAX_RIG_BONES);
                assert!(idx == bone_index && idx < bone_count);
            }
            Err(VrmRigBoundError::InvalidBoneCount { bone_count: bad }) => {
                assert!(bad == bone_count && (bone_count == 0 || bone_count > MAX_RIG_BONES));
            }
            Err(VrmRigBoundError::BoneIndexOutOfRange {
                bone_index: idx,
                bone_count: cnt,
            }) => {
                assert!(idx == bone_index && cnt == bone_count);
                assert!(bone_count >= 1 && bone_count <= MAX_RIG_BONES);
                assert!(bone_index >= bone_count);
            }
            Err(_) => {
                assert!(false);
            }
        }

        let active: u16 = kani::any();
        let cap: u16 = kani::any();
        let add: u16 = kani::any();
        let res = reserve_active_rigs_bounded_pure(active, cap, add);
        assert!(res.cap >= MIN_ACTIVE_RIG_CAP && res.cap <= MAX_ACTIVE_RIG_CAP);
        assert!(res.active_after <= res.cap);
        assert!(res.granted + res.rejected == add);
    }

    #[kani::proof]
    fn kani_spring_damping_bps_and_velocity_decay_bounded() {
        let raw_bps: u16 = kani::any();
        let velocity: i32 = kani::any();

        let eff_bps = clamp_spring_damping_bps_pure(raw_bps);
        assert!(eff_bps <= SPRING_DAMPING_BPS_SCALE);

        let next_vel = apply_spring_damping_velocity_pure(velocity, raw_bps);
        assert!(next_vel.unsigned_abs() <= velocity.unsigned_abs());
        if eff_bps == SPRING_DAMPING_BPS_SCALE {
            assert!(next_vel == 0);
        }
        if eff_bps == 0 {
            assert!(next_vel == velocity);
        }
    }
}
