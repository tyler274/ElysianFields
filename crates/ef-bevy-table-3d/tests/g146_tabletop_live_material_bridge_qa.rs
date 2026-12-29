//! G146 integration QA for `ef-bevy-table-3d` live material descriptor bridge:
//! finite clamping, RGB conservation, LDR & reduced-motion gates, and digests.

#![forbid(unsafe_code)]

use ef_bevy_table_3d::{
    BRIDGE_MAX_DENIER, BRIDGE_MAX_DISPERSION, BRIDGE_MAX_HDR_EMISSIVE,
    BRIDGE_MAX_INTAGLIO_RELIEF_UM, BRIDGE_MAX_IOR, BRIDGE_MAX_ROUGHNESS, BRIDGE_MIN_DENIER,
    BRIDGE_MIN_IOR, BRIDGE_MIN_ROUGHNESS, BRIDGE_REDUCED_MOTION_FLASH_CAP, StellaronGemVariant,
    TabletopAtmosphereFxInput, TabletopLiveMaterialInput, TabletopMaterialProfileKind,
    build_tabletop_atmosphere_fx, build_tabletop_live_material_descriptor,
    build_tabletop_live_material_from_atmosphere,
};

#[test]
fn live_material_bridge_clamps_nan_inf_negative_and_extremes() {
    let poisoned = TabletopLiveMaterialInput {
        profile_kind: TabletopMaterialProfileKind::HosierySheer,
        base_albedo_rgb: [f32::NAN, -2.5, f32::INFINITY],
        emissive_hdr_rgb: [f32::NEG_INFINITY, 99.0, f32::NAN],
        denier: f32::INFINITY,
        sheer_transmission: f32::NAN,
        wetness: 3.0,
        ior: f32::NEG_INFINITY,
        dispersion: f32::INFINITY,
        roughness_u: -1.0,
        roughness_v: 5.0,
        metallic: f32::NAN,
        intaglio_relief_um: u32::MAX,
        is_reverse_intaglio: true,
        lightning_flash: 1.0,
        ldr_safe: true,
        reduced_motion: true,
    };
    let d1 = build_tabletop_live_material_descriptor(&poisoned);
    let d2 = build_tabletop_live_material_descriptor(&poisoned);
    assert_eq!(d1, d2);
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
    assert!((0.0..=1.0).contains(&d1.sheer_transmission));
    assert_eq!(d1.wetness, 1.0);
    assert!((BRIDGE_MIN_IOR..=BRIDGE_MAX_IOR).contains(&d1.ior));
    assert!((0.0..=BRIDGE_MAX_DISPERSION).contains(&d1.dispersion));
    assert!(d1.critical_angle_rad.is_finite() && d1.critical_angle_rad > 0.0);
    assert!((BRIDGE_MIN_ROUGHNESS..=BRIDGE_MAX_ROUGHNESS).contains(&d1.roughness_u));
    assert!((BRIDGE_MIN_ROUGHNESS..=BRIDGE_MAX_ROUGHNESS).contains(&d1.roughness_v));
    assert_eq!(d1.metallic, 0.0);
    assert_eq!(d1.intaglio_relief_um, BRIDGE_MAX_INTAGLIO_RELIEF_UM);
    assert_eq!(d1.normalized_relief_depth, 1.0);
    assert!(d1.effective_flash <= BRIDGE_REDUCED_MOTION_FLASH_CAP);
    assert_eq!(d1.ripple_amp, 0.0);
    const {
        assert!(BRIDGE_MAX_HDR_EMISSIVE >= 1.0);
    }
}

#[test]
fn atmosphere_to_live_material_bridge_is_deterministic_across_variants() {
    let atmo = build_tabletop_atmosphere_fx(
        &TabletopAtmosphereFxInput {
            storm_wetness: 0.72,
            thunder_delay_ms: 1_200.0,
            lightning_flash: 0.85,
            intaglio_optical_score_bps: 8_500,
            intaglio_tier_rank: 3,
            is_reverse_intaglio: true,
            ldr_safe: false,
            reduced_motion: false,
        },
        StellaronGemVariant::Sapphire,
    );
    let a = build_tabletop_live_material_from_atmosphere(
        &atmo,
        StellaronGemVariant::Sapphire,
        15.0,
        2.417,
        0.044,
        1_800,
    );
    let b = build_tabletop_live_material_from_atmosphere(
        &atmo,
        StellaronGemVariant::Sapphire,
        15.0,
        2.417,
        0.044,
        1_800,
    );
    assert_eq!(a, b);
    assert_eq!(a.profile_kind, TabletopMaterialProfileKind::IntaglioRelief);
    assert!(a.is_reverse_intaglio);
    assert_eq!(a.intaglio_relief_um, 1_800);
    assert!(a.ripple_amp > 0.0);

    let crystal = build_tabletop_live_material_from_atmosphere(
        &atmo,
        StellaronGemVariant::Cyan,
        15.0,
        2.417,
        0.044,
        0,
    );
    assert_eq!(
        crystal.profile_kind,
        TabletopMaterialProfileKind::GemCrystal
    );
    assert_ne!(crystal.digest_u64, a.digest_u64);
}
