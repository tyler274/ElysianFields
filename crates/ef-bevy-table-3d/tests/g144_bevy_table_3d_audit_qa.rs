//! G144 audit QA tests for `ef-bevy-table-3d` covering targeting-arc and
//! lunge non-finite guards, weather-gem reduced-motion flash ceilings, and
//! orbit/slot integer bounds.

#![forbid(unsafe_code)]

use ef_bevy_table_3d::{
    CombatLungeKind, CombatLungeState, GEM_STELLARON_LDR_MAX_BASE_EMISSIVE, StellaronGemVariant,
    TABLETOP_REDUCED_MOTION_FLASH_CAP, TableOrbitPoseBounded, TabletopAtmosphereFxInput,
    build_tabletop_atmosphere_fx, clamp_emissive_preserving_hue,
    fx_math::{
        TargetingArcStyle, advance_bounded_angle, compute_targeting_arc_controls,
        sample_commander_halo, sample_holo_crystal, sample_targeting_arc, shockwave_ring_alpha,
        shockwave_ring_radius,
    },
    validate_slot_grid_coord_pure,
};

#[test]
fn fx_math_lunge_arcs_and_reduced_motion_stay_strictly_finite() {
    let mut lunge = CombatLungeState::new(
        CombatLungeKind::Attack,
        [f32::NAN, 0.0, f32::INFINITY],
        [f32::NEG_INFINITY, 1.0, 2.0],
    );
    assert!(lunge.tick_with_reduced_motion(f32::NAN, true));
    assert!(lunge.is_finished());
    assert!(!lunge.tick_with_reduced_motion(1.0, true));
    assert!(lunge.impact_point().iter().all(|v| v.is_finite()));
    assert!(lunge.sample_offset().iter().all(|v| v.is_finite()));
    assert!(lunge.sample_pitch_radians().is_finite());
    assert!(lunge.sample_recoil_scale().is_finite());

    let pts = sample_targeting_arc(
        TargetingArcStyle::Spell,
        [f32::NAN, 0.0, 0.0],
        [0.0, f32::INFINITY, 0.0],
        16,
    );
    assert!(!pts.is_empty());
    assert!(pts.iter().all(|p| p.iter().all(|v| v.is_finite())));
    let (c0, c1) = compute_targeting_arc_controls([0.0, 0.0, 0.0], [0.0, 0.0, 0.0], f32::NAN);
    assert!(c0.iter().all(|v| v.is_finite()) && c1.iter().all(|v| v.is_finite()));

    assert_eq!(
        advance_bounded_angle(f32::NAN, f32::INFINITY, f32::NAN, false),
        0.0
    );
    assert_eq!(advance_bounded_angle(1.5, 2.0, 0.5, true), 0.0);

    let halo = sample_commander_halo(f32::NAN, f32::INFINITY, false, true);
    assert_eq!(halo.yaw_radians, 0.0);
    assert_eq!(halo.scale_xz, 1.0);
    let crystal = sample_holo_crystal(f32::NAN, f32::INFINITY, f32::NAN, 1.0, false, true);
    assert_eq!(crystal.yaw_radians, 0.0);
    assert_eq!(crystal.pitch_radians, 0.0);
    assert!(shockwave_ring_radius(f32::NAN, f32::INFINITY, f32::NAN, 0.0).is_finite());
    assert_eq!(shockwave_ring_alpha(f32::NAN, 0.0), 0.0);
}

#[test]
fn weather_gem_emissive_clamping_and_orbit_grid_bounds_hold() {
    let clamped = clamp_emissive_preserving_hue([f32::NAN, f32::INFINITY, -2.0], true);
    assert!(clamped.iter().all(|&c| {
        c.is_finite() && (0.0..=GEM_STELLARON_LDR_MAX_BASE_EMISSIVE + 1.0e-5).contains(&c)
    }));

    let fx = build_tabletop_atmosphere_fx(
        &TabletopAtmosphereFxInput {
            storm_wetness: 1.0,
            thunder_delay_ms: 0.0,
            lightning_flash: 1.0,
            intaglio_optical_score_bps: u16::MAX,
            intaglio_tier_rank: u8::MAX,
            is_reverse_intaglio: true,
            ldr_safe: true,
            reduced_motion: true,
        },
        StellaronGemVariant::Magenta,
    );
    assert_eq!(fx.arena_puddle_ripple_amp, 0.0);
    assert_eq!(fx.thunder_camera_shake_amp, 0.0);
    let hdr_peak = StellaronGemVariant::Magenta
        .emissive_rgb_hdr()
        .into_iter()
        .fold(0.0_f32, f32::max);
    let flash_peak = fx
        .arena_flash_emissive_rgb
        .into_iter()
        .fold(0.0_f32, f32::max);
    assert!(flash_peak <= hdr_peak * TABLETOP_REDUCED_MOTION_FLASH_CAP + 1.0e-5);
    assert!(flash_peak <= GEM_STELLARON_LDR_MAX_BASE_EMISSIVE + 1.0e-5);

    let pose = TableOrbitPoseBounded::from_raw_clamped(i32::MIN, -3_601, u32::MAX);
    assert!(pose.is_within_bounds());
    assert!(validate_slot_grid_coord_pure(0, 0, 0, 4).is_err());
    assert_eq!(validate_slot_grid_coord_pure(2, 3, 4, 4), Ok(11));
}

#[cfg(feature = "3d-pbr")]
#[test]
fn burst_ring_queue_sanitizes_non_finite_spawn_center() {
    use ef_bevy_table_3d::{CardBurstKind, Table3dBurstRingQueue};

    let mut queue = Table3dBurstRingQueue::default();
    queue.spawn_burst(
        [f32::NAN, f32::INFINITY, f32::NEG_INFINITY],
        CardBurstKind::Impact,
    );
    assert_eq!(queue.rings.len(), 1);
    assert!(queue.rings[0].center.iter().all(|v| v.is_finite()));
}
