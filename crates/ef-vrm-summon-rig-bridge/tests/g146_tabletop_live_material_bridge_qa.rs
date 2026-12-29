//! G146 integration QA for `ef-vrm-summon-rig-bridge` live material bridge:
//! hosiery/foil conversion, finite clamping, reduced-motion/LDR gating, and
//! deterministic FNV-1a digest sealing.

#![forbid(unsafe_code)]

use ef_vrm_summon_rig_bridge::{
    MAX_ANISO_ROUGHNESS, MAX_DENIER, MAX_IOR, MIN_ANISO_ROUGHNESS, MIN_DENIER, MIN_IOR,
    SUMMON_MAX_DISPERSION, SUMMON_MAX_INTAGLIO_RELIEF_UM, SummonLiveMaterialRequest,
    build_summon_live_material_descriptor, build_summon_live_material_from_foil,
    build_summon_live_material_from_hosiery, default_summon_material_table,
};

#[test]
fn summon_live_material_bridge_clamps_extremes_and_sanitizes_ids() {
    let req = SummonLiveMaterialRequest {
        material_id: "hosiery\u{202E}\x1B_id".to_owned(),
        base_albedo_rgb: [f32::NAN, -0.5, f32::INFINITY],
        emissive_hdr_rgb: [10.0, f32::NAN, 5.0],
        denier: f32::INFINITY,
        sheer_transmission: -2.0,
        wetness: f32::NAN,
        ior: 99.0,
        dispersion: f32::INFINITY,
        roughness_u: 0.0,
        roughness_v: 4.0,
        metallic: 2.0,
        intaglio_relief_um: u32::MAX,
        is_reverse_intaglio: true,
        ldr_safe: true,
        reduced_motion: true,
    };
    let d1 = build_summon_live_material_descriptor(&req);
    let d2 = build_summon_live_material_descriptor(&req);
    assert_eq!(d1, d2);
    assert_eq!(d1.digest_u64, d2.digest_u64);
    assert!(d1.material_id.is_ascii());
    assert!(!d1.material_id.contains('\x1B'));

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
    assert!((MIN_DENIER..=MAX_DENIER).contains(&d1.denier));
    assert_eq!(d1.sheer_transmission, 0.0);
    assert_eq!(d1.effective_sheer_opacity, 1.0);
    assert_eq!(d1.wetness, 0.0);
    assert!((MIN_IOR..=MAX_IOR).contains(&d1.ior));
    assert!((0.0..=SUMMON_MAX_DISPERSION).contains(&d1.dispersion));
    assert!(d1.critical_angle_rad.is_finite() && d1.critical_angle_rad > 0.0);
    assert!((MIN_ANISO_ROUGHNESS..=MAX_ANISO_ROUGHNESS).contains(&d1.roughness_u));
    assert!((MIN_ANISO_ROUGHNESS..=MAX_ANISO_ROUGHNESS).contains(&d1.roughness_v));
    assert_eq!(d1.metallic, 1.0);
    assert_eq!(d1.intaglio_relief_um, SUMMON_MAX_INTAGLIO_RELIEF_UM);
}

#[test]
fn canonical_hosiery_and_foil_entries_convert_deterministically() {
    let table = default_summon_material_table();
    let h_entry = &table.hosiery_entries[1];
    let h_desc = build_summon_live_material_from_hosiery(h_entry, 0.4, false, true)
        .expect("hosiery entry converts");
    let h_desc_repeat = build_summon_live_material_from_hosiery(h_entry, 0.4, false, true)
        .expect("hosiery entry converts deterministically");
    assert_eq!(h_desc, h_desc_repeat);
    assert!((h_desc.sheer_transmission + h_desc.effective_sheer_opacity - 1.0).abs() < 1.0e-5);

    let f_entry = table.card_foil_entries.last().expect("holo foil entry");
    let f_hdr = build_summon_live_material_from_foil(f_entry, 0.6, 1_500, true, false, false)
        .expect("foil hdr converts");
    let f_ldr = build_summon_live_material_from_foil(f_entry, 0.6, 1_500, true, true, true)
        .expect("foil ldr reduced-motion converts");
    assert!(f_ldr.emissive_rgb.iter().all(|c| *c <= 1.0));
    assert!(f_ldr.emissive_rgb[2] < f_hdr.emissive_rgb[2]);
    assert_ne!(f_hdr.digest_u64, f_ldr.digest_u64);
}
