//! Regression QA suite for `ef-hsr-character-materials` covering abyssal,
//! skindentation, hosiery, garter-strap, and reference garment PBR bounds,
//! non-finite rejections, IP-isolated preset determinism, and tag-binding fallbacks.

#![forbid(unsafe_code)]

use bevy_wesl_hosiery::{AbyssalVoidParams, HosieryOpticalProfile, SkindentationParams};
use ef_hoyo_model_catalog::{ClassifiedMaterial, RigPhysicsExtraction, SemanticTag};
use ef_hsr_character_materials::{
    BenchmarkCharacterId, GarmentSurfaceDescriptor, GarmentSurfaceKind, GarterAccentKind,
    GarterRigPreset, HsrMaterialError, MAX_BPS, MAX_DENIER, MAX_PLEAT_COUNT, MAX_SKINDENTATION_UM,
    MIN_DENIER, ReferenceGarmentVariant, ReferencePbrError, Rgb8, all_presets,
    all_reference_garment_presets, bind_extraction_auto, bind_extraction_to_preset,
    bind_material_tags, build_garter_strap_rig, calibration_variants, default_thigh_capsule,
    preset_for, reference_garment_preset,
};

fn sample_extraction() -> RigPhysicsExtraction {
    RigPhysicsExtraction {
        materials: vec![
            ClassifiedMaterial {
                index: 0,
                name: "mat_hosiery".to_owned(),
                name_en: "Sheer Hosiery".to_owned(),
                tags: vec![SemanticTag::HosieryStockings, SemanticTag::GarterStrap],
            },
            ClassifiedMaterial {
                index: 1,
                name: "mat_abyss".to_owned(),
                name_en: "Abyssal Rift".to_owned(),
                tags: vec![SemanticTag::AbyssalVoid],
            },
            ClassifiedMaterial {
                index: 2,
                name: "mat_lace".to_owned(),
                name_en: "Lace Cuff".to_owned(),
                tags: vec![SemanticTag::LaceTrim],
            },
        ],
        bones: Vec::new(),
        rigid_bodies: Vec::new(),
        spring_chains: Vec::new(),
        collider_proxies: Vec::new(),
        garter_straps: Vec::new(),
        jiggle_groups: Vec::new(),
        skindentation_zones: Vec::new(),
        abyssal_void_materials: vec![1],
        face_stencil_materials: Vec::new(),
        eye_highlight_materials: Vec::new(),
    }
}

#[test]
fn abyssal_skindentation_and_hosiery_validation_rejects_bad_params() {
    let mut bad_abyss = preset_for(BenchmarkCharacterId::Skirk);
    bad_abyss.abyssal_void = Some(AbyssalVoidParams {
        parallax_depth: f32::NAN,
        ..AbyssalVoidParams::default()
    });
    assert!(matches!(
        bad_abyss.validate(),
        Err(HsrMaterialError::MaterialParam { .. })
    ));

    let mut bad_skindent = preset_for(BenchmarkCharacterId::Kafka);
    bad_skindent.skindentation = Some(SkindentationParams {
        contact_pressure: 1.5,
        ..SkindentationParams::default()
    });
    assert!(matches!(
        bad_skindent.validate(),
        Err(HsrMaterialError::MaterialParam { .. })
    ));

    let mut bad_hosiery = preset_for(BenchmarkCharacterId::Kafka);
    bad_hosiery.primary_hosiery = Some(HosieryOpticalProfile {
        denier: f32::INFINITY,
        ..HosieryOpticalProfile::sheer_15d()
    });
    assert!(matches!(
        bad_hosiery.validate(),
        Err(HsrMaterialError::MaterialParam { .. })
    ));

    let mut bad_mass = preset_for(BenchmarkCharacterId::Kafka);
    bad_mass.jiggle_presets[0].node_mass_kg = 0.0;
    assert!(matches!(
        bad_mass.validate(),
        Err(HsrMaterialError::InvalidPresetParam { .. })
    ));

    let variants = calibration_variants();
    assert_eq!(variants.len(), 3);
    for variant in &variants {
        variant.validate().expect("calibration variant validates");
    }

    let mut bad_variant = variants[0].clone();
    bad_variant.skindentation = Some(SkindentationParams {
        displace_scale_m: f32::NAN,
        ..SkindentationParams::default()
    });
    assert!(matches!(
        bad_variant.validate(),
        Err(HsrMaterialError::MaterialParam { .. })
    ));
}

#[test]
fn reference_garment_pbr_validation_and_commercial_ip_isolation() {
    for preset in all_presets() {
        assert!(preset.display_name.is_ascii());
        assert!(preset.viewer_slug.is_ascii());
        let json_a = serde_json::to_string(&preset).expect("preset serializes");
        let json_b = serde_json::to_string(&preset).expect("preset repeats");
        assert_eq!(json_a, json_b);
    }

    for preset in all_reference_garment_presets() {
        preset.validate().expect("reference preset validates");
        assert!(preset.slug.is_ascii());
        assert!(preset.display_name.is_ascii());
    }

    let mut bad_denier = reference_garment_preset(ReferenceGarmentVariant::RemielleBlackLaceTop);
    bad_denier.denier_falloff.facing_denier = MIN_DENIER - 1;
    assert!(matches!(
        bad_denier.validate(),
        Err(ReferencePbrError::InvalidDenierProfile(_))
    ));
    bad_denier.denier_falloff.facing_denier = 20;
    bad_denier.denier_falloff.grazing_denier = MAX_DENIER + 1;
    assert!(matches!(
        bad_denier.validate(),
        Err(ReferencePbrError::InvalidDenierProfile(_))
    ));

    let mut bad_garter = reference_garment_preset(ReferenceGarmentVariant::RemielleBlackLaceTop);
    bad_garter.garter_skindentation.skindentation_um = MAX_SKINDENTATION_UM + 1;
    assert!(matches!(
        bad_garter.validate(),
        Err(ReferencePbrError::InvalidGarterSpec(_))
    ));
    bad_garter.garter_skindentation.skindentation_um = 100;
    bad_garter.garter_skindentation.enabled = false;
    assert!(matches!(
        bad_garter.validate(),
        Err(ReferencePbrError::InvalidGarterSpec(_))
    ));

    let mut bad_vinyl = reference_garment_preset(ReferenceGarmentVariant::RezeClearVinylChoker);
    bad_vinyl.surface_layers.push(GarmentSurfaceDescriptor {
        kind: GarmentSurfaceKind::ClearVinylStrap,
        zone_label: "invalid_metallic_vinyl",
        base_color: Rgb8::new(220, 220, 230),
        ior_milli: 1_520,
        roughness_bps: 1_000,
        transmission_bps: 8_000,
        metallic_bps: 500,
        sheen_bps: 0,
        clearcoat_bps: 5_000,
    });
    assert!(matches!(
        bad_vinyl.validate(),
        Err(ReferencePbrError::InvalidSurface { .. })
    ));

    let mut bad_skirt = reference_garment_preset(ReferenceGarmentVariant::RemielleWhiteLavender);
    bad_skirt.pleated_skirt_overlay.pleat_count = MAX_PLEAT_COUNT + 1;
    assert!(matches!(
        bad_skirt.validate(),
        Err(ReferencePbrError::InvalidSkirtOverlay(_))
    ));

    let mut bad_hw = reference_garment_preset(ReferenceGarmentVariant::KafkaVelvetCoatTail);
    bad_hw.hardware_accents[0].metallic_bps = MAX_BPS + 1;
    assert!(matches!(
        bad_hw.validate(),
        Err(ReferencePbrError::InvalidHardware { .. })
    ));
}

#[test]
fn binding_auto_fallback_and_garter_diagonal_wrap_invariants() {
    let extraction = sample_extraction();
    let kafka = preset_for(BenchmarkCharacterId::Kafka);

    let bound_known =
        bind_extraction_to_preset(&extraction, &kafka).expect("known preset binds cleanly");
    assert_eq!(bound_known.preset_id, Some(BenchmarkCharacterId::Kafka));
    assert_eq!(bound_known.material_slots.len(), 3);
    assert!(bound_known.material_slots[0].hosiery_profile.is_some());
    assert!(bound_known.material_slots[0].skindentation.is_some());
    assert!(bound_known.material_slots[1].abyssal_void.is_some());
    assert!(bound_known.material_slots[2].hosiery_profile.is_some());
    assert_eq!(bound_known.abyssal_material_indices, vec![1]);

    let bound_unknown =
        bind_extraction_auto("unregistered_character_xyz", &extraction).expect("fallback binds");
    assert_eq!(bound_unknown.preset_id, None);
    assert!(bound_unknown.garter_strap_rigs.is_empty());
    assert!(bound_unknown.jiggle_chains.is_empty());
    assert_eq!(bound_unknown.material_slots.len(), 3);
    assert!(bound_unknown.material_slots[0].hosiery_profile.is_some());
    assert!(bound_unknown.material_slots[1].abyssal_void.is_some());

    let (hosiery, skindent, abyssal, _wet) = bind_material_tags(&[SemanticTag::SkirtCloth], None);
    assert!(hosiery.is_none() && skindent.is_none() && abyssal.is_none());

    let capsule = default_thigh_capsule(7, 0.082, 0.0036, 1.0);
    let diagonal = GarterRigPreset {
        label: "diagonal_qa_strap".to_owned(),
        axial_t: 0.35,
        half_width_m: 0.011,
        clasp_tension_n: 8.5,
        diagonal_pitch_amplitude: 0.5,
        thigh_radius_m: 0.082,
        skin_compliance_m: 0.0036,
        bulge_ratio: 1.0,
        clasp_anchor_count: 4,
        taut_bridge_concave_gap_m: 0.012,
        accent: GarterAccentKind::PlainClasp,
    };
    let rig = build_garter_strap_rig(&diagonal, &capsule).expect("diagonal strap builds");
    assert!(!rig.control_points.is_empty());
    for cp in &rig.control_points {
        assert!(cp.axial_t.is_finite() && (0.02..=0.98).contains(&cp.axial_t));
        assert!(cp.radial_offset.is_finite() && cp.radial_offset >= 0.0);
    }
    assert!(rig.cached_centerline.iter().all(|s| {
        s.position.is_finite()
            && s.tangent.is_finite()
            && s.normal.is_finite()
            && s.binormal.is_finite()
            && s.arc_length.is_finite()
    }));
}
