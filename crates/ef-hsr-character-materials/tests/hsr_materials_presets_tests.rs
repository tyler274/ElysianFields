use std::fs;
use std::path::Path;

use bevy_wesl_hosiery::{
    HosieryPatternKind, evaluate_abyssal_layer_sample, evaluate_compression_bunching,
    evaluate_opacity, evaluate_skindentation_profile, evaluate_transmittance,
};
use ef_hoyo_model_catalog::{
    CatalogIndexOptions, ClassifiedMaterial, DEFAULT_MIRROR_ROOT, RigPhysicsExtraction,
    SemanticTag, extract_rig_physics, index_mirror, parse_pmx,
};
use ef_hsr_character_materials::{
    BenchmarkCharacterId, all_presets, bind_extraction_auto, bind_extraction_to_preset,
    bind_material_tags, calibration_variants, colored_sheer_25d_tinted_nylon_variant,
    dark_semi_opaque_50d_high_compression_variant, find_preset_by_slug, preset_for,
    white_semi_opaque_45d_variant,
};

#[test]
fn all_fifteen_presets_validate_and_evaluate_cpu_shaders() {
    let presets = all_presets();
    assert_eq!(presets.len(), 15, "expected all 15 benchmark characters");

    for preset in &presets {
        preset
            .validate()
            .unwrap_or_else(|e| panic!("preset {} failed validation: {e}", preset.viewer_slug));

        if let Some(ref h) = preset.primary_hosiery {
            let t = evaluate_transmittance(
                h.extinction_sigma,
                h.rest_thickness_mm,
                h.denier,
                h.stretch_uv[0] * h.stretch_uv[1],
                0.85,
            );
            let op = evaluate_opacity(
                h.extinction_sigma,
                h.rest_thickness_mm,
                h.denier,
                h.stretch_uv[0] * h.stretch_uv[1],
                0.85,
            );
            assert!(t.is_finite() && (0.0..=1.0).contains(&t));
            assert!(op.is_finite() && (0.0..=1.0).contains(&op));
            assert!((t + op - 1.0).abs() < 1.0e-5);
        }

        for zone in &preset.secondary_hosiery_layers {
            let op = evaluate_opacity(
                zone.profile.extinction_sigma,
                zone.profile.rest_thickness_mm,
                zone.profile.denier,
                1.0,
                0.9,
            );
            assert!(op.is_finite() && (0.0..=1.0).contains(&op));
        }

        if let Some(ref skin) = preset.skindentation {
            let skin_rgb = preset
                .primary_hosiery
                .map_or([0.90, 0.72, 0.64], |p| p.skin_color);
            let blood_rgb = preset
                .primary_hosiery
                .map_or([0.95, 0.35, 0.30], |p| p.sss_blood_tint);
            let trough =
                evaluate_skindentation_profile(skin.strap_center_v, skin, skin_rgb, blood_rgb);
            let bulge = evaluate_skindentation_profile(
                skin.strap_center_v + skin.strap_half_width * 1.6,
                skin,
                skin_rgb,
                blood_rgb,
            );
            assert!(
                trough.displacement < 0.0,
                "{} trough displacement should be negative",
                preset.viewer_slug
            );
            assert!(
                bulge.displacement > 0.0,
                "{} bulge displacement should be positive",
                preset.viewer_slug
            );
            assert!(bulge.sss_warmth > trough.sss_warmth);
        }

        if let Some(stretch) = preset.compression_bunching_stretch {
            let bunch = evaluate_compression_bunching(stretch, 1.0);
            assert!(bunch.opacity_boost > 1.0);
            assert!(bunch.wrinkle_slope.is_finite());
        }

        if let Some(ref abyssal) = preset.abyssal_void {
            let near = evaluate_abyssal_layer_sample(
                [0.25, 0.5],
                [0.35, -0.2, 0.85],
                0,
                1.5,
                abyssal,
                false,
            );
            let far = evaluate_abyssal_layer_sample(
                [0.25, 0.5],
                [0.35, -0.2, 0.85],
                abyssal.layer_count - 1,
                1.5,
                abyssal,
                false,
            );
            let far_mag = (far.uv_offset[0].powi(2) + far.uv_offset[1].powi(2)).sqrt();
            let near_mag = (near.uv_offset[0].powi(2) + near.uv_offset[1].powi(2)).sqrt();
            assert!(
                far_mag > near_mag,
                "parallax offset must grow with layer depth"
            );
            assert!(far.nebula_density.is_finite() && far.star_intensity.is_finite());
        }
    }
}

#[test]
fn denier_opacity_ordering_matches_calibration() {
    let opacity_of = |id: BenchmarkCharacterId| {
        let p = preset_for(id);
        let h = p.primary_hosiery.expect("hosiery profile expected");
        evaluate_opacity(h.extinction_sigma, h.rest_thickness_mm, h.denier, 1.0, 0.85)
    };

    let bronya = opacity_of(BenchmarkCharacterId::Bronya);
    let firefly = opacity_of(BenchmarkCharacterId::Firefly);
    let kafka = opacity_of(BenchmarkCharacterId::Kafka);
    let herta = opacity_of(BenchmarkCharacterId::Herta);

    assert!(
        bronya > firefly && firefly > kafka && kafka > herta,
        "expected Bronya ({bronya}) > Firefly ({firefly}) > Kafka ({kafka}) > Herta ({herta})"
    );
}

#[test]
fn escoffier_sandrone_remielle_garter_and_skirk_abyssal_checks() {
    for id in [
        BenchmarkCharacterId::Escoffier,
        BenchmarkCharacterId::Sandrone,
        BenchmarkCharacterId::Remielle,
    ] {
        let preset = preset_for(id);
        assert!(
            !preset.garter_rigs.is_empty(),
            "{} must have garter strap rigs",
            preset.display_name
        );
        let skin = preset.skindentation.expect("skindentation params required");
        assert!(skin.contact_pressure > 0.6);
        assert!((skin.bulge_ratio - 1.0).abs() < 1.0e-4);

        let empty_ext = empty_extraction();
        let bundle = bind_extraction_to_preset(&empty_ext, &preset).expect("bind should succeed");
        assert_eq!(bundle.garter_strap_rigs.len(), preset.garter_rigs.len());
        for rig in &bundle.garter_strap_rigs {
            assert!(!rig.cached_centerline.is_empty());
            assert!(!rig.anchor_cloth_vertices.is_empty());
        }
    }

    let skirk = preset_for(BenchmarkCharacterId::Skirk);
    let abyssal = skirk.abyssal_void.expect("Skirk requires abyssal_void");
    assert!(abyssal.layer_count >= 5);
    assert!(abyssal.cyan_star_hdr[2] > 1.0);
    assert!(abyssal.violet_nebula_hdr[2] > 0.8);
}

#[test]
fn remielle_cosplay_calibration_invariants() {
    let remielle = find_preset_by_slug("Remielle Dan").expect("alias lookup must resolve");
    assert_eq!(remielle.id, BenchmarkCharacterId::Remielle);

    let h = remielle.primary_hosiery.expect("sheer knit required");
    assert!((15.0..=20.0).contains(&h.denier));
    assert!(h.anisotropy >= 0.8);
    assert!(
        h.iridescence_tint[2] > h.iridescence_tint[0],
        "cool-silver sheen tint"
    );

    let bunch_stretch = remielle
        .compression_bunching_stretch
        .expect("inner-knee compression bunching required");
    let bunch = evaluate_compression_bunching(bunch_stretch, 0.7);
    assert!(bunch.opacity_boost > 1.15);

    assert!(
        remielle
            .secondary_hosiery_layers
            .iter()
            .any(|z| z.profile.pattern_kind == HosieryPatternKind::ScallopedLace)
    );
    assert!(
        remielle
            .secondary_hosiery_layers
            .iter()
            .any(|z| z.zone_name.contains("sheer_tulle_sleeve"))
    );
    assert!(
        remielle
            .contrast_layers
            .iter()
            .any(|c| c.label.contains("matte_black_velvet"))
    );
}

#[test]
fn semantic_tag_binding_maps_all_material_families() {
    let kafka = preset_for(BenchmarkCharacterId::Kafka);
    let skirk = preset_for(BenchmarkCharacterId::Skirk);

    let (h, s, a, _) = bind_material_tags(&[SemanticTag::HosieryStockings], Some(&kafka));
    assert!(h.is_some());
    assert!(s.is_none());
    assert!(a.is_none());

    let (_, s_garter, _, _) = bind_material_tags(&[SemanticTag::GarterStrap], Some(&kafka));
    assert!(s_garter.is_some());

    let (_, _, a_void, _) = bind_material_tags(&[SemanticTag::AbyssalVoid], Some(&skirk));
    assert!(a_void.is_some());

    let extraction = RigPhysicsExtraction {
        materials: vec![
            ClassifiedMaterial {
                index: 0,
                name: "abyss_arm".to_owned(),
                name_en: "Abyss Arm".to_owned(),
                tags: vec![SemanticTag::AbyssalVoid],
            },
            ClassifiedMaterial {
                index: 1,
                name: "silk_stocking".to_owned(),
                name_en: "Silk Stocking".to_owned(),
                tags: vec![SemanticTag::HosieryStockings, SemanticTag::GarterStrap],
            },
        ],
        bones: Vec::new(),
        rigid_bodies: Vec::new(),
        spring_chains: Vec::new(),
        collider_proxies: Vec::new(),
        garter_straps: Vec::new(),
        jiggle_groups: Vec::new(),
        skindentation_zones: Vec::new(),
        abyssal_void_materials: vec![0],
        face_stencil_materials: Vec::new(),
        eye_highlight_materials: Vec::new(),
    };
    let bound = bind_extraction_auto("Skirk", &extraction).expect("auto bind should work");
    assert_eq!(bound.preset_id, Some(BenchmarkCharacterId::Skirk));
    assert!(bound.material_slots[0].abyssal_void.is_some());
    assert!(bound.material_slots[1].skindentation.is_some());
}

#[test]
fn live_offline_mirror_binding_opportunistic() {
    let mirror = Path::new(DEFAULT_MIRROR_ROOT);
    if !mirror.exists() {
        eprintln!(
            "skipping live offline mirror test: {} not found",
            mirror.display()
        );
        return;
    }

    let index = index_mirror(
        mirror,
        CatalogIndexOptions {
            compute_hashes: false,
            include_skins: false,
        },
    )
    .expect("offline mirror index should succeed");

    for slug in ["kafka", "escoffier", "sandrone", "skirk", "yixuan"] {
        let Some(entry) = index.find_by_slug(slug) else {
            eprintln!("skipping {slug}: not present in local mirror index");
            continue;
        };
        let Some(ref pmx_path) = entry.pmx.path else {
            eprintln!("skipping {slug}: missing PMX path");
            continue;
        };
        if !entry.pmx.exists {
            eprintln!("skipping {slug}: PMX file absent at {pmx_path}");
            continue;
        }
        let bytes = fs::read(pmx_path).expect("PMX read should succeed");
        let model = parse_pmx(&bytes).expect("PMX parse should succeed");
        let extraction = extract_rig_physics(&model);
        let bound = bind_extraction_auto(&entry.name, &extraction).expect("binding should succeed");
        assert!(
            bound.preset_id.is_some(),
            "expected preset match for {slug}"
        );
        assert!(
            !bound.material_slots.is_empty(),
            "expected bound slots for {slug}"
        );
    }
}

#[test]
fn multi_photo_variants_and_kafka_taut_bridge_physics() {
    let variants = calibration_variants();
    assert_eq!(variants.len(), 3);
    for variant in &variants {
        variant
            .validate()
            .expect("calibration variant must validate");
    }

    // 1. White semi-opaque 45D inverse contrast (Remielle white outfit).
    let white = white_semi_opaque_45d_variant();
    let wp = white.profile;
    let t_center = evaluate_transmittance(
        wp.extinction_sigma,
        wp.rest_thickness_mm,
        wp.denier,
        1.25,
        0.95,
    );
    let t_rim = evaluate_transmittance(
        wp.extinction_sigma,
        wp.rest_thickness_mm,
        wp.denier,
        1.0,
        0.22,
    );
    let blend = |t: f32| {
        [
            wp.fabric_color[0] * (1.0 - t) + wp.skin_color[0] * t,
            wp.fabric_color[1] * (1.0 - t) + wp.skin_color[1] * t,
            wp.fabric_color[2] * (1.0 - t) + wp.skin_color[2] * t,
        ]
    };
    let center_rgb = blend(t_center);
    let rim_rgb = blend(t_rim);
    assert!(
        rim_rgb[2] > center_rgb[2],
        "white 45D grazing rim blue channel ({}) should brighten toward cool chalky white over center ({})",
        rim_rgb[2],
        center_rgb[2]
    );
    assert!(
        (center_rgb[0] - center_rgb[2]) > (rim_rgb[0] - rim_rgb[2]),
        "white 45D center zone should warm subtly with skin bleed relative to cool grazing rim"
    );

    // 2. Dark semi-opaque 50D high-compression cuff benchmark (T ~ 0.08-0.15 at center thigh).
    let dark = dark_semi_opaque_50d_high_compression_variant();
    let dp = dark.profile;
    let dark_center_t = evaluate_transmittance(
        dp.extinction_sigma,
        dp.rest_thickness_mm,
        dp.denier,
        1.0,
        0.95,
    );
    let dark_calf_t = evaluate_transmittance(
        dp.extinction_sigma,
        dp.rest_thickness_mm,
        dp.denier,
        1.0,
        0.25,
    );
    assert!(
        (0.08..=0.15).contains(&dark_center_t),
        "expected 50D center-thigh transmittance in [0.08, 0.15], got {dark_center_t}"
    );
    assert!(
        dark_calf_t < 0.01,
        "expected deep matte calf opacity, got T={dark_calf_t}"
    );
    let dark_skin = dark
        .skindentation
        .expect("high-compression cuff skindentation required");
    assert!(dark_skin.contact_pressure >= 0.8);

    // 3. Colored sheer 25D tinted nylon + satin ribbon variant.
    let tinted = colored_sheer_25d_tinted_nylon_variant();
    let tp = tinted.profile;
    let tint_center_op = evaluate_opacity(
        tp.extinction_sigma,
        tp.rest_thickness_mm,
        tp.denier,
        1.0,
        0.95,
    );
    let tint_grazing_op = evaluate_opacity(
        tp.extinction_sigma,
        tp.rest_thickness_mm,
        tp.denier,
        1.0,
        0.25,
    );
    assert!(
        tint_grazing_op > tint_center_op + 0.25,
        "magenta/rose saturation deepens sharply at grazing angles"
    );
    assert!(
        tinted
            .contrast_layers
            .iter()
            .any(|c| c.label.contains("satin_ribbon") && c.roughness < 0.28)
    );

    // 4. Kafka multi-layer material stack & taut-bridge garter physics.
    let kafka = preset_for(BenchmarkCharacterId::Kafka);
    assert!(
        kafka
            .contrast_layers
            .iter()
            .any(|c| c.label.contains("faux_leather_shorts"))
    );
    assert!(
        kafka
            .contrast_layers
            .iter()
            .any(|c| c.label.contains("crimson_pvc_straps") && c.roughness <= 0.16)
    );
    assert!(
        kafka
            .contrast_layers
            .iter()
            .any(|c| c.label.contains("rose_gold_studs") && c.metallic >= 0.90)
    );

    let bound =
        bind_extraction_to_preset(&empty_extraction(), &kafka).expect("kafka bind should succeed");
    let rig = &bound.garter_strap_rigs[0];
    let max_offset = rig
        .control_points
        .iter()
        .map(|cp| cp.radial_offset)
        .fold(0.0_f32, f32::max);
    let min_offset = rig
        .control_points
        .iter()
        .map(|cp| cp.radial_offset)
        .fold(f32::INFINITY, f32::min);
    assert!(
        max_offset > 0.008,
        "expected taut-bridge liftoff across concave hip crease"
    );
    assert!(
        min_offset.abs() < 1.0e-5,
        "expected flush skindentation pressure on convex thigh flanks"
    );
}

#[test]
fn spec_doc_is_pure_ascii_and_spoiler_clean() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root");
    let spec_path = repo_root.join("docs/game/HOYOVERSE_PMX_RIGGING_HOSIERY_ABYSSAL_SPEC.md");
    let spec = fs::read_to_string(&spec_path).expect("spec doc must exist");
    assert!(spec.is_ascii(), "spec doc must be pure ASCII");
    let needle = format!("{}{}", "nihi", "lux");
    assert!(
        !spec.to_ascii_lowercase().contains(&needle),
        "spoiler leak detected in spec doc"
    );

    for rel in [
        "Cargo.toml",
        "src/lib.rs",
        "src/presets.rs",
        "src/binding.rs",
        "tests/hsr_materials_presets_tests.rs",
    ] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(rel);
        let content = fs::read_to_string(&path).expect("crate file must exist");
        assert!(
            !content.to_ascii_lowercase().contains(&needle),
            "spoiler leak detected in {rel}"
        );
    }
}

fn empty_extraction() -> RigPhysicsExtraction {
    RigPhysicsExtraction {
        materials: Vec::new(),
        bones: Vec::new(),
        rigid_bodies: Vec::new(),
        spring_chains: Vec::new(),
        collider_proxies: Vec::new(),
        garter_straps: Vec::new(),
        jiggle_groups: Vec::new(),
        skindentation_zones: Vec::new(),
        abyssal_void_materials: Vec::new(),
        face_stencil_materials: Vec::new(),
        eye_highlight_materials: Vec::new(),
    }
}
