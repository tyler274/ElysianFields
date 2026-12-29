//! Integration QA contracts for `ef-hsr-character-materials`:
//! benchmark preset validation, contrast-layer roughness/metallic bounds,
//! fixed-point reference garment PBR / garter / clear-vinyl invariants,
//! tag-to-material binding, and deterministic JSON serialization.

#![forbid(unsafe_code)]

use bevy::math::Vec3;
use ef_hoyo_model_catalog::SemanticTag;
use ef_hsr_character_materials::{
    BenchmarkCharacterId, DenierFalloffKind, DenierFalloffProfile, GarmentSurfaceDescriptor,
    GarmentSurfaceKind, GarterSkindentationSpec, MAX_BPS, MAX_DENIER, MAX_EDGE_BULGE_UM,
    MAX_IOR_MILLI, MAX_SKINDENTATION_UM, MIN_CLEAR_VINYL_IOR_MILLI, MIN_DENIER, MIN_IOR_MILLI,
    ReferenceGarmentVariant, Rgb8, all_presets, all_reference_garment_presets, bind_material_tags,
    build_garter_strap_rig, build_jiggle_chain, calibration_variants, clamp_bps, clamp_denier,
    clamp_ior_milli, clamp_skindentation_um, default_thigh_capsule, evaluate_denier_opacity_bps,
    find_preset_by_slug, find_reference_garment_by_slug, normalize_surface_descriptor, preset_for,
    reference_garment_preset,
};

#[test]
fn benchmark_presets_and_calibration_variants_validate_and_bound_roughness() {
    let presets = all_presets();
    assert_eq!(presets.len(), BenchmarkCharacterId::ALL.len());

    for id in BenchmarkCharacterId::ALL {
        let preset = preset_for(id);
        preset.validate().expect("benchmark preset must validate");
        assert!(find_preset_by_slug(&preset.viewer_slug).is_some());

        for layer in &preset.contrast_layers {
            assert!(layer.roughness.is_finite() && (0.0..=1.0).contains(&layer.roughness));
            assert!(layer.metallic.is_finite() && (0.0..=1.0).contains(&layer.metallic));
            assert!(layer.sheen_weight.is_finite() && (0.0..=1.0).contains(&layer.sheen_weight));
            for c in layer.base_color_linear {
                assert!(c.is_finite() && (0.0..=1.0).contains(&c));
            }
        }
        if let Some([min_d, max_d]) = preset.denier_range {
            assert!(min_d.is_finite() && max_d.is_finite() && min_d <= max_d && min_d > 0.0);
        }
    }

    assert!(find_preset_by_slug("__nonexistent_character_slug__").is_none());

    let variants = calibration_variants();
    assert!(!variants.is_empty());
    for v in &variants {
        v.profile
            .validate()
            .expect("calibration variant profile must validate");
        let j1 = serde_json::to_string(v).expect("variant serializes");
        let j2 = serde_json::to_string(v).expect("variant repeat serializes");
        assert_eq!(j1, j2);
    }
}

#[test]
fn reference_garment_pbr_denier_garter_vinyl_and_hardware_bounds() {
    assert_eq!(clamp_bps(u16::MAX), MAX_BPS);
    assert_eq!(clamp_denier(0), MIN_DENIER);
    assert_eq!(clamp_denier(u16::MAX), MAX_DENIER);
    assert_eq!(clamp_ior_milli(0), MIN_IOR_MILLI);
    assert_eq!(clamp_ior_milli(u16::MAX), MAX_IOR_MILLI);
    assert_eq!(clamp_skindentation_um(u16::MAX), MAX_SKINDENTATION_UM);

    let all_ref = all_reference_garment_presets();
    assert_eq!(all_ref.len(), ReferenceGarmentVariant::ALL.len());

    for variant in ReferenceGarmentVariant::ALL {
        let preset = reference_garment_preset(variant);
        preset.validate().expect("reference preset must validate");
        assert_eq!(
            find_reference_garment_by_slug(variant.slug()),
            Some(preset.clone())
        );

        let op_facing = evaluate_denier_opacity_bps(&preset.denier_falloff, MAX_BPS);
        let op_mid = evaluate_denier_opacity_bps(&preset.denier_falloff, 5_000);
        let op_grazing = evaluate_denier_opacity_bps(&preset.denier_falloff, 0);
        assert!(op_facing <= op_mid && op_mid <= op_grazing && op_grazing <= MAX_BPS);

        assert!(preset.garter_skindentation.skindentation_um <= MAX_SKINDENTATION_UM);
        assert!(preset.garter_skindentation.edge_bulge_um <= MAX_EDGE_BULGE_UM);

        let j1 = serde_json::to_string(&preset).expect("reference preset serializes");
        let j2 = serde_json::to_string(&preset).expect("reference preset repeat serializes");
        assert_eq!(j1, j2);
        let value: serde_json::Value =
            serde_json::from_str(&j1).expect("reference preset JSON parses cleanly");
        assert_eq!(value["slug"], variant.slug());
    }

    assert!(find_reference_garment_by_slug("unknown_garment_slug").is_none());

    let inverted_denier = DenierFalloffProfile {
        kind: DenierFalloffKind::CharcoalSheerLaceTop,
        facing_denier: 80,
        grazing_denier: 20,
        facing_opacity_bps: 7_000,
        grazing_opacity_bps: 3_000,
        lace_band_opacity_bps: u16::MAX,
        knit_tint: Rgb8::new(20, 20, 24),
        sheer_bleed_tint: Rgb8::new(220, 200, 190),
        roughness_bps: u16::MAX,
    }
    .normalized();
    assert!(inverted_denier.is_valid());
    assert!(inverted_denier.grazing_denier >= inverted_denier.facing_denier);
    assert!(inverted_denier.grazing_opacity_bps >= inverted_denier.facing_opacity_bps);

    let disabled_garter = GarterSkindentationSpec {
        enabled: false,
        garter_tension_bps: 9_000,
        skindentation_um: 3_000,
        edge_bulge_um: 1_500,
        lace_band_height_mm: 500,
        normal_indent_bps: 8_000,
    }
    .normalized();
    assert!(disabled_garter.is_valid());
    assert_eq!(disabled_garter.garter_tension_bps, 0);
    assert_eq!(disabled_garter.skindentation_um, 0);
    assert_eq!(disabled_garter.edge_bulge_um, 0);

    let raw_vinyl = GarmentSurfaceDescriptor {
        kind: GarmentSurfaceKind::ClearVinylStrap,
        zone_label: "qa_vinyl",
        base_color: Rgb8::new(240, 240, 245),
        ior_milli: 1_000,
        roughness_bps: u16::MAX,
        transmission_bps: 100,
        metallic_bps: 9_000,
        sheen_bps: u16::MAX,
        clearcoat_bps: u16::MAX,
    };
    let norm_vinyl = normalize_surface_descriptor(raw_vinyl);
    assert!(norm_vinyl.is_valid());
    assert!(norm_vinyl.ior_milli >= MIN_CLEAR_VINYL_IOR_MILLI);
    assert!(norm_vinyl.transmission_bps >= 5_000);
    assert_eq!(norm_vinyl.metallic_bps, 0);
}

#[test]
fn tag_binding_garter_rig_jiggle_and_preset_determinism() {
    let kafka = preset_for(BenchmarkCharacterId::Kafka);
    let (hosiery, skindent, abyssal, _wet) = bind_material_tags(
        &[
            SemanticTag::HosieryStockings,
            SemanticTag::GarterStrap,
            SemanticTag::AbyssalVoid,
        ],
        Some(&kafka),
    );
    assert!(hosiery.is_some());
    assert!(skindent.is_some());
    assert!(abyssal.is_some());

    let (no_hosiery, no_skindent, no_abyssal, _wet2) = bind_material_tags(&[], None);
    assert!(no_hosiery.is_none());
    assert!(no_skindent.is_none());
    assert!(no_abyssal.is_none());

    let capsule = default_thigh_capsule(1, 0.082, 0.0034, 1.0);
    for preset in all_presets() {
        for garter in &preset.garter_rigs {
            let rig = build_garter_strap_rig(garter, &capsule).expect("garter rig builds");
            assert!(!rig.cached_centerline.is_empty());
            assert!(!rig.control_points.is_empty());
        }
        for jiggle in &preset.jiggle_presets {
            let chain = build_jiggle_chain(jiggle, Vec3::new(0.0, 1.0, 0.0));
            assert!(!chain.nodes.is_empty());
        }
    }

    let snap_a = serde_json::to_string(&all_presets()).expect("all presets serialize");
    let snap_b = serde_json::to_string(&all_presets()).expect("all presets repeat serialize");
    assert_eq!(snap_a, snap_b);
}
