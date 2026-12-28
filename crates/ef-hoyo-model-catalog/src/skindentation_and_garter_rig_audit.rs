#![forbid(unsafe_code)]
//! Pure-integer garter-belt anchor tension, skindentation depth bounds,
//! strictly dissipative jiggle spring energy bounds, and `Commercial`
//! replacement-prompt parity auditing for HoYoverse PMX character rigs.
//!
//! Zero-Bevy, zero-float, `wasm32`-clean, pure ASCII. Reuses
//! `ef_core::digest::fnv1a_64` and `crate::pmx_commercial_and_rig_flags::PmxDistributionProfile`.

use std::collections::{BTreeMap, BTreeSet};

use ef_core::digest::fnv1a_64;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::pmx_commercial_and_rig_flags::PmxDistributionProfile;

/// Inclusive maximum garter strap tension in basis points (`10_000` = 100%).
pub const MAX_GARTER_TENSION_BPS: u32 = 10_000;

/// Inclusive maximum skindentation depth in micrometers (`4.5 mm`).
pub const MAX_SKINDENTATION_UM: u32 = 4_500;

/// Inclusive maximum spring stiffness in basis points.
pub const MAX_SPRING_STIFFNESS_BPS: u32 = 10_000;

/// Inclusive minimum spring damping in basis points (guarantees energy dissipation).
pub const MIN_SPRING_DAMPING_BPS: u32 = 100;

/// Inclusive maximum spring damping in basis points (`10_000` = critical/full stop).
pub const MAX_SPRING_DAMPING_BPS: u32 = 10_000;

/// Inclusive maximum spring energy budget in basis points.
pub const MAX_SPRING_ENERGY_BPS: u32 = 10_000;

/// Minimum clean-room replacement prompt length required under `Commercial`.
pub const MIN_COMMERCIAL_PROMPT_LEN: usize = 12;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const SKINDENTATION_GARTER_KANI_HARNESS_COUNT: usize = 2;

/// Garter-belt anchor descriptor using pure-integer units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GarterAnchorSpec {
    pub anchor_id: u32,
    pub tension_bps: u32,
    pub skindentation_um: u32,
    pub strap_width_um: u32,
}

/// Damped secondary jiggle-spring descriptor using pure-integer BPS units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct JiggleSpringSpec {
    pub bone_id: u32,
    pub stiffness_bps: u32,
    pub damping_bps: u32,
    pub max_energy_bps: u32,
}

/// Commercial clean-room replacement-prompt parity descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommercialReplacementSpec {
    pub profile: PmxDistributionProfile,
    pub has_replacement_prompt: bool,
    pub replacement_prompt_len: usize,
    pub uses_original_ip_mesh: bool,
}

/// Pure scalar check for garter anchor tension, skindentation, and strap width.
#[must_use]
pub const fn is_valid_garter_anchor_pure(
    tension_bps: u32,
    skindentation_um: u32,
    strap_width_um: u32,
) -> bool {
    tension_bps <= MAX_GARTER_TENSION_BPS
        && skindentation_um <= MAX_SKINDENTATION_UM
        && strap_width_um > 0
}

/// Pure scalar check for dissipative jiggle spring parameters.
#[must_use]
pub const fn is_valid_jiggle_spring_pure(
    stiffness_bps: u32,
    damping_bps: u32,
    max_energy_bps: u32,
) -> bool {
    stiffness_bps <= MAX_SPRING_STIFFNESS_BPS
        && damping_bps >= MIN_SPRING_DAMPING_BPS
        && damping_bps <= MAX_SPRING_DAMPING_BPS
        && max_energy_bps <= MAX_SPRING_ENERGY_BPS
}

/// Advances damped spring energy by one discrete tick using pure integer math.
///
/// Guaranteed monotonically non-increasing: `step <= current_energy_bps`.
#[must_use]
pub const fn step_damped_spring_energy_bps(current_energy_bps: u32, damping_bps: u32) -> u32 {
    let clamped_damp = if damping_bps > MAX_SPRING_DAMPING_BPS {
        MAX_SPRING_DAMPING_BPS
    } else {
        damping_bps
    };
    let retain_bps = MAX_SPRING_DAMPING_BPS - clamped_damp;
    let wide = (current_energy_bps as u64) * (retain_bps as u64) / (MAX_SPRING_DAMPING_BPS as u64);
    wide as u32
}

/// Returns `true` iff commercial clean-room replacement requirements are satisfied.
#[must_use]
pub const fn is_commercial_replacement_parity_ok(spec: &CommercialReplacementSpec) -> bool {
    match spec.profile {
        PmxDistributionProfile::NonCommercial => true,
        PmxDistributionProfile::Commercial => {
            spec.has_replacement_prompt
                && spec.replacement_prompt_len >= MIN_COMMERCIAL_PROMPT_LEN
                && !spec.uses_original_ip_mesh
        }
    }
}

/// Typed violation emitted by `audit_skindentation_and_garter_rig`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum GarterRigViolation {
    /// Duplicate garter anchor ID in rig specification.
    #[error("duplicate garter anchor_id {anchor_id}")]
    DuplicateAnchorId { anchor_id: u32 },
    /// Garter anchor exceeded tension (`0..=10_000` bps), skindentation (`0..=4_500` um), or width (`> 0`).
    #[error(
        "invalid garter anchor {anchor_id}: tension_bps={tension_bps} skindentation_um={skindentation_um} strap_width_um={strap_width_um}"
    )]
    InvalidGarterAnchor {
        anchor_id: u32,
        tension_bps: u32,
        skindentation_um: u32,
        strap_width_um: u32,
    },
    /// Duplicate jiggle bone ID in rig specification.
    #[error("duplicate jiggle bone_id {bone_id}")]
    DuplicateSpringBoneId { bone_id: u32 },
    /// Spring failed stiffness, damping dissipation (`100..=10_000` bps), or energy bounds.
    #[error(
        "invalid jiggle spring bone {bone_id}: stiffness_bps={stiffness_bps} damping_bps={damping_bps} max_energy_bps={max_energy_bps}"
    )]
    InvalidJiggleSpring {
        bone_id: u32,
        stiffness_bps: u32,
        damping_bps: u32,
        max_energy_bps: u32,
    },
    /// Commercial distribution lacked a valid clean-room replacement prompt or retained original IP mesh.
    #[error("commercial replacement prompt parity check failed")]
    CommercialReplacementParityFailed,
}

/// Consolidated deterministic audit report for garter anchors, springs, and licensing parity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GarterRigAuditReport {
    pub anchor_count: usize,
    pub spring_count: usize,
    pub max_observed_tension_bps: u32,
    pub max_observed_skindentation_um: u32,
    pub min_observed_damping_bps: u32,
    pub commercial_parity_ok: bool,
    pub is_clean: bool,
    pub violations: Vec<GarterRigViolation>,
    pub audit_digest_hex: String,
}

/// Audits garter-belt anchors, dissipative jiggle springs, and commercial
/// replacement-prompt parity, emitting an order-independent FNV-1a 64-bit digest.
#[must_use]
pub fn audit_skindentation_and_garter_rig(
    anchors: &[GarterAnchorSpec],
    springs: &[JiggleSpringSpec],
    commercial: &CommercialReplacementSpec,
) -> GarterRigAuditReport {
    let mut violations = Vec::new();
    let mut seen_anchors = BTreeSet::new();
    let mut canonical_anchors: BTreeMap<u32, GarterAnchorSpec> = BTreeMap::new();
    let mut max_observed_tension_bps = 0u32;
    let mut max_observed_skindentation_um = 0u32;

    for &anchor in anchors {
        if !seen_anchors.insert(anchor.anchor_id) {
            violations.push(GarterRigViolation::DuplicateAnchorId {
                anchor_id: anchor.anchor_id,
            });
        }
        if anchor.tension_bps > max_observed_tension_bps {
            max_observed_tension_bps = anchor.tension_bps;
        }
        if anchor.skindentation_um > max_observed_skindentation_um {
            max_observed_skindentation_um = anchor.skindentation_um;
        }
        if !is_valid_garter_anchor_pure(
            anchor.tension_bps,
            anchor.skindentation_um,
            anchor.strap_width_um,
        ) {
            violations.push(GarterRigViolation::InvalidGarterAnchor {
                anchor_id: anchor.anchor_id,
                tension_bps: anchor.tension_bps,
                skindentation_um: anchor.skindentation_um,
                strap_width_um: anchor.strap_width_um,
            });
        }
        let _ = canonical_anchors.insert(anchor.anchor_id, anchor);
    }

    let mut seen_bones = BTreeSet::new();
    let mut canonical_springs: BTreeMap<u32, JiggleSpringSpec> = BTreeMap::new();
    let mut min_observed_damping_bps = if springs.is_empty() {
        MAX_SPRING_DAMPING_BPS
    } else {
        u32::MAX
    };

    for &spring in springs {
        if !seen_bones.insert(spring.bone_id) {
            violations.push(GarterRigViolation::DuplicateSpringBoneId {
                bone_id: spring.bone_id,
            });
        }
        if spring.damping_bps < min_observed_damping_bps {
            min_observed_damping_bps = spring.damping_bps;
        }
        if !is_valid_jiggle_spring_pure(
            spring.stiffness_bps,
            spring.damping_bps,
            spring.max_energy_bps,
        ) {
            violations.push(GarterRigViolation::InvalidJiggleSpring {
                bone_id: spring.bone_id,
                stiffness_bps: spring.stiffness_bps,
                damping_bps: spring.damping_bps,
                max_energy_bps: spring.max_energy_bps,
            });
        }
        let _ = canonical_springs.insert(spring.bone_id, spring);
    }

    let commercial_parity_ok = is_commercial_replacement_parity_ok(commercial);
    if !commercial_parity_ok {
        violations.push(GarterRigViolation::CommercialReplacementParityFailed);
    }

    let mut payload =
        Vec::with_capacity(48 + canonical_anchors.len() * 16 + canonical_springs.len() * 16);
    payload.extend_from_slice(b"ef-hoyo-model-catalog::garter-rig-audit::v1");
    payload.push(match commercial.profile {
        PmxDistributionProfile::NonCommercial => 0,
        PmxDistributionProfile::Commercial => 1,
    });
    payload.push(u8::from(commercial.has_replacement_prompt));
    payload.push(u8::from(commercial.uses_original_ip_mesh));
    payload.extend_from_slice(&(commercial.replacement_prompt_len as u64).to_le_bytes());

    for a in canonical_anchors.values() {
        payload.extend_from_slice(&a.anchor_id.to_le_bytes());
        payload.extend_from_slice(&a.tension_bps.to_le_bytes());
        payload.extend_from_slice(&a.skindentation_um.to_le_bytes());
        payload.extend_from_slice(&a.strap_width_um.to_le_bytes());
    }
    payload.push(0xff);
    for s in canonical_springs.values() {
        payload.extend_from_slice(&s.bone_id.to_le_bytes());
        payload.extend_from_slice(&s.stiffness_bps.to_le_bytes());
        payload.extend_from_slice(&s.damping_bps.to_le_bytes());
        payload.extend_from_slice(&s.max_energy_bps.to_le_bytes());
    }
    let digest = fnv1a_64(&payload);

    GarterRigAuditReport {
        anchor_count: anchors.len(),
        spring_count: springs.len(),
        max_observed_tension_bps,
        max_observed_skindentation_um,
        min_observed_damping_bps,
        commercial_parity_ok,
        is_clean: violations.is_empty(),
        violations,
        audit_digest_hex: format!("{digest:016x}"),
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn proof_garter_tension_and_skindentation_bounds_exact() {
        let tension_bps: u32 = kani::any();
        let skindentation_um: u32 = kani::any();
        let strap_width_um: u32 = kani::any();
        let expected = tension_bps <= MAX_GARTER_TENSION_BPS
            && skindentation_um <= MAX_SKINDENTATION_UM
            && strap_width_um > 0;
        assert!(
            is_valid_garter_anchor_pure(tension_bps, skindentation_um, strap_width_um) == expected
        );
    }

    #[kani::proof]
    fn proof_damped_spring_energy_never_increases() {
        let energy_bps: u32 = kani::any();
        let damping_bps: u32 = kani::any();
        let next = step_damped_spring_energy_bps(energy_bps, damping_bps);
        assert!(next <= energy_bps);
        if energy_bps <= MAX_SPRING_ENERGY_BPS {
            assert!(next <= MAX_SPRING_ENERGY_BPS);
        }
    }
}
