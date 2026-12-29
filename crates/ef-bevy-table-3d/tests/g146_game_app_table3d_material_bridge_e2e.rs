//! G146.69 E2E QA suite for `ef-bevy-table-3d` live material bridge:
//! - Tampered `NaN`/`Inf`/`1e25` atmosphere descriptors stay strictly finite and bounded
//! - All `StellaronGemVariant` and `TabletopMaterialProfileKind` routes emit deterministic digests

#![forbid(unsafe_code)]

use ef_bevy_table_3d::{
    BRIDGE_MAX_DENIER, BRIDGE_MAX_DISPERSION, BRIDGE_MAX_INTAGLIO_RELIEF_UM, BRIDGE_MAX_IOR,
    BRIDGE_MAX_ROUGHNESS, BRIDGE_MIN_DENIER, BRIDGE_MIN_IOR, BRIDGE_MIN_ROUGHNESS,
    BRIDGE_REDUCED_MOTION_FLASH_CAP, StellaronGemVariant, TabletopAtmosphereFxInput,
    TabletopLiveMaterialInput, TabletopMaterialProfileKind, build_tabletop_atmosphere_fx,
    build_tabletop_live_material_descriptor, build_tabletop_live_material_from_atmosphere,
};

#[test]
fn tampered_atmosphere_descriptor_stays_finite_bounded_and_deterministic() {
    let mut atmo = build_tabletop_atmosphere_fx(
        &TabletopAtmosphereFxInput {
            storm_wetness: 0.6,
            thunder_delay_ms: 800.0,
            lightning_flash: 0.9,
            intaglio_optical_score_bps: 7_500,
            intaglio_tier_rank: 2,
            is_reverse_intaglio: true,
            ldr_safe: true,
            reduced_motion: true,
        },
        StellaronGemVariant::Sapphire,
    );
    atmo.arena_flash_emissive_rgb = [f32::NAN, 1.0e25, f32::NEG_INFINITY];
    atmo.card_wet_coat_weight = f32::INFINITY;
    atmo.thunder_camera_shake_amp = f32::NAN;

    for variant in [
        StellaronGemVariant::AmberGold,
        StellaronGemVariant::Cyan,
        StellaronGemVariant::EmeraldGreen,
        StellaronGemVariant::Magenta,
        StellaronGemVariant::Sapphire,
    ] {
        let a = build_tabletop_live_material_from_atmosphere(
            &atmo,
            variant,
            1.0e25,
            f32::NAN,
            1.0e25,
            u32::MAX,
        );
        let b = build_tabletop_live_material_from_atmosphere(
            &atmo,
            variant,
            1.0e25,
            f32::NAN,
            1.0e25,
            u32::MAX,
        );
        assert_eq!(a, b);
        assert!(
            a.base_albedo_rgb
                .iter()
                .all(|c| c.is_finite() && (0.0..=1.0).contains(c))
        );
        assert!(
            a.emissive_rgb
                .iter()
                .all(|c| c.is_finite() && (0.0..=1.0).contains(c))
        );
        assert!((BRIDGE_MIN_DENIER..=BRIDGE_MAX_DENIER).contains(&a.denier));
        assert!((0.0..=1.0).contains(&a.wetness));
        assert!((BRIDGE_MIN_IOR..=BRIDGE_MAX_IOR).contains(&a.ior));
        assert!((0.0..=BRIDGE_MAX_DISPERSION).contains(&a.dispersion));
        assert!(a.critical_angle_rad.is_finite() && a.critical_angle_rad >= 0.0);
        assert!((BRIDGE_MIN_ROUGHNESS..=BRIDGE_MAX_ROUGHNESS).contains(&a.roughness_u));
        assert!((BRIDGE_MIN_ROUGHNESS..=BRIDGE_MAX_ROUGHNESS).contains(&a.roughness_v));
        assert_eq!(a.intaglio_relief_um, BRIDGE_MAX_INTAGLIO_RELIEF_UM);
        assert!(a.effective_flash <= BRIDGE_REDUCED_MOTION_FLASH_CAP);
        assert_eq!(a.ripple_amp, 0.0);
    }

    for kind in [
        TabletopMaterialProfileKind::CardFoil,
        TabletopMaterialProfileKind::HosierySheer,
        TabletopMaterialProfileKind::GemCrystal,
        TabletopMaterialProfileKind::IntaglioRelief,
    ] {
        let desc = build_tabletop_live_material_descriptor(&TabletopLiveMaterialInput {
            profile_kind: kind,
            ..TabletopLiveMaterialInput::default()
        });
        assert_eq!(desc.profile_kind, kind);
        assert_ne!(desc.digest_u64, 0);
    }
}
