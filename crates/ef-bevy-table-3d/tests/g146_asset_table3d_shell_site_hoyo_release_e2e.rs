#![forbid(unsafe_code)]

use ef_bevy_table_3d::{
    BRIDGE_MAX_DENIER, BRIDGE_MAX_DISPERSION, BRIDGE_MAX_HDR_EMISSIVE, BRIDGE_MAX_IOR,
    BRIDGE_MAX_ROUGHNESS, BRIDGE_MIN_DENIER, BRIDGE_MIN_IOR, BRIDGE_MIN_ROUGHNESS,
    TableOrbitPoseBounded, TabletopLiveMaterialInput, TabletopMaterialProfileKind,
    build_tabletop_live_material_descriptor, clamp_emissive_preserving_hue,
    clamp_slot_grid_coord_pure, sanitize_finite_f32, sanitize_finite_vec3,
    validate_slot_grid_coord_pure,
};

#[test]
fn live_material_descriptor_clamps_extreme_non_finite_values_and_seals_digest() {
    for bad in [
        f32::NAN,
        f32::INFINITY,
        -f32::INFINITY,
        1.0e25_f32,
        f32::MAX,
        f32::MIN,
    ] {
        let input = TabletopLiveMaterialInput {
            profile_kind: TabletopMaterialProfileKind::HosierySheer,
            base_albedo_rgb: [bad, -bad, bad],
            emissive_hdr_rgb: [bad, bad * 0.5, 0.0],
            denier: bad,
            sheer_transmission: bad,
            wetness: bad,
            ior: bad,
            dispersion: bad,
            roughness_u: bad,
            roughness_v: -bad,
            metallic: bad,
            intaglio_relief_um: u32::MAX,
            is_reverse_intaglio: true,
            lightning_flash: bad,
            ldr_safe: true,
            reduced_motion: true,
        };
        let d1 = build_tabletop_live_material_descriptor(&input);
        let d2 = build_tabletop_live_material_descriptor(&input);
        assert_eq!(d1.digest_u64, d2.digest_u64);
        assert!(
            d1.base_albedo_rgb
                .iter()
                .all(|c| c.is_finite() && (0.0..=1.0).contains(c))
        );
        assert!(
            d1.emissive_rgb
                .iter()
                .all(|c| c.is_finite() && (0.0..=1.0).contains(c))
        );
        assert!((BRIDGE_MIN_DENIER..=BRIDGE_MAX_DENIER).contains(&d1.denier));
        assert!((BRIDGE_MIN_IOR..=BRIDGE_MAX_IOR).contains(&d1.ior));
        assert!((0.0..=BRIDGE_MAX_DISPERSION).contains(&d1.dispersion));
        assert!((BRIDGE_MIN_ROUGHNESS..=BRIDGE_MAX_ROUGHNESS).contains(&d1.roughness_u));
        assert!((BRIDGE_MIN_ROUGHNESS..=BRIDGE_MAX_ROUGHNESS).contains(&d1.roughness_v));
        assert!(d1.critical_angle_rad.is_finite());
        assert_eq!(d1.ripple_amp, 0.0);
        assert!(d1.effective_flash <= 0.35);

        let em = clamp_emissive_preserving_hue([bad, bad, bad], false);
        assert!(
            em.iter()
                .all(|c| c.is_finite() && (0.0..=BRIDGE_MAX_HDR_EMISSIVE).contains(c))
        );
        assert!(sanitize_finite_f32(bad, 0.0).is_finite());
        assert!(
            sanitize_finite_vec3([bad, -bad, bad])
                .iter()
                .all(|c| c.is_finite())
        );
    }
}

#[test]
fn slot_grid_and_orbit_pose_bounds_hold_at_extremes() {
    assert_eq!(clamp_slot_grid_coord_pure(u16::MAX, u16::MAX, 0, 4), None);
    let clamped = clamp_slot_grid_coord_pure(u16::MAX, u16::MAX, 4, 8).expect("valid slot");
    assert_eq!(clamped.row, 3);
    assert_eq!(clamped.col, 7);
    assert!(validate_slot_grid_coord_pure(4, 0, 4, 8).is_err());

    let pose = TableOrbitPoseBounded::from_raw_clamped(i32::MAX, i32::MIN, u32::MAX);
    assert!(pose.is_within_bounds());
}
