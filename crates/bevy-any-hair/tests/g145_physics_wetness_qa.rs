#![forbid(unsafe_code)]

use bevy_any_hair::{
    COSERAT_TICK_HZ, CosseratStrandBudgetConfig, MAX_COMPLIANCE_BPS, MAX_PARTICLES_PER_GROOM,
    clamp_compliance_bps, effective_stiffness_bps, enforce_radial_clearance_um, substep_dt_us,
};

#[test]
fn cosserat_budget_and_clearance_enforce_stability_bounds() {
    let cfg = CosseratStrandBudgetConfig::default();
    assert_eq!(cfg.tick_hz, COSERAT_TICK_HZ);
    assert!(cfg.validate().is_ok());

    let c = clamp_compliance_bps(u16::MAX);
    assert_eq!(c, MAX_COMPLIANCE_BPS);
    assert_eq!(c + effective_stiffness_bps(u16::MAX), MAX_COMPLIANCE_BPS);
    assert!(substep_dt_us(0) > 0);
    assert!(substep_dt_us(u16::MAX) > 0);

    let proj = enforce_radial_clearance_um(0, u32::MAX, 0);
    assert!(proj.projected_dist_um >= proj.required_dist_um);
    assert!(proj.signed_clearance_um >= proj.clamped_min_clearance_um);
    assert!(cfg.budget_for_distance(1_000).total_particles() <= MAX_PARTICLES_PER_GROOM);
}
