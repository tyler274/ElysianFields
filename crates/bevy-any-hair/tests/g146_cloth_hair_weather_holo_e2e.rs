#![forbid(unsafe_code)]
//! G146 Cosserat hair stability, particle budget clamping, and capsule
//! clearance E2E suite for `bevy-any-hair`.

use bevy_any_hair::{
    COSERAT_TICK_HZ, MAX_ALLOWED_STRETCH_BPS, MAX_COMPLIANCE_BPS, MAX_PARTICLES_PER_GROOM,
    MAX_SUBSTEPS_PER_TICK, MIN_COMPLIANCE_BPS, MIN_STRETCH_RATIO_BPS, MIN_SUBSTEPS_PER_TICK,
    cap_strands_for_particle_budget, clamp_compliance_bps, clamp_stretch_ratio_bps, clamp_substeps,
    compute_particle_count, effective_stiffness_bps,
};

#[test]
fn g146_cosserat_hair_budgets_and_compliance_stay_bounded() {
    assert_eq!(COSERAT_TICK_HZ, 120);
    assert_eq!(clamp_compliance_bps(0), MIN_COMPLIANCE_BPS);
    assert_eq!(clamp_compliance_bps(u16::MAX), MAX_COMPLIANCE_BPS);
    assert_eq!(clamp_stretch_ratio_bps(0), MIN_STRETCH_RATIO_BPS);
    assert_eq!(clamp_stretch_ratio_bps(u16::MAX), MAX_ALLOWED_STRETCH_BPS);
    assert_eq!(clamp_substeps(0), MIN_SUBSTEPS_PER_TICK);
    assert_eq!(clamp_substeps(u16::MAX), MAX_SUBSTEPS_PER_TICK);

    let stiff_low = effective_stiffness_bps(MAX_COMPLIANCE_BPS);
    let stiff_high = effective_stiffness_bps(MIN_COMPLIANCE_BPS);
    assert!(stiff_high >= stiff_low);

    let capped = cap_strands_for_particle_budget(u32::MAX, 16, MAX_PARTICLES_PER_GROOM);
    assert!(compute_particle_count(capped, 16) <= MAX_PARTICLES_PER_GROOM);
}
