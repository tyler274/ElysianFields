#![forbid(unsafe_code)]

//! Integration QA covering dynamic rain wetness physics, film-thickness and
//! contact-angle bounds, monotonic roughness modulation, 10-permutation WESL
//! validation, and lightning bolt flash / WebGL2 LDR clamping.

use std::collections::BTreeSet;

use bevy_wesl_wetness::{
    DEFAULT_DRY_ROUGHNESS_BPS, DEFAULT_WET_ROUGHNESS_BPS, MAX_CONTACT_ANGLE_DDEG,
    MAX_FILM_THICKNESS_UM, MAX_WETNESS_BPS, MIN_CONTACT_ANGLE_DDEG, MIN_FILM_THICKNESS_UM,
    MIN_WETNESS_BPS, PUDDLE_UNIFORM_BYTES, WEATHER_FX_UNIFORM_BYTES, WETNESS_UNIFORM_BYTES,
    WetnessBoundsError, WetnessFilmBounds, WetnessPermutation, WetnessPreset, WetnessShaderKind,
    apply_ldr_hue_preserving_clamp, clamp_contact_angle_ddeg_pure, clamp_film_thickness_um_pure,
    evaluate_clearcoat_energy, evaluate_face_wetness_mask, evaluate_neckline_drip_transfer,
    evaluate_porous_wet_fabric, evaluate_puddle_ripple, evaluate_rivulet_sample,
    evaluate_weather_fx_sample, is_wetness_roughness_monotonic_pure, modulate_roughness_bps_pure,
    project_gravity_tangent, validate_all_wetness_permutations, validate_contact_angle_ddeg,
    validate_film_thickness_um,
};

#[test]
fn wetness_film_angle_bounds_and_roughness_modulation_are_monotonic() {
    assert_eq!(clamp_film_thickness_um_pure(0), MIN_FILM_THICKNESS_UM);
    assert_eq!(
        clamp_film_thickness_um_pure(u16::MAX),
        MAX_FILM_THICKNESS_UM
    );
    assert_eq!(clamp_contact_angle_ddeg_pure(0), MIN_CONTACT_ANGLE_DDEG);
    assert_eq!(
        clamp_contact_angle_ddeg_pure(u16::MAX),
        MAX_CONTACT_ANGLE_DDEG
    );

    assert_eq!(
        validate_film_thickness_um(MAX_FILM_THICKNESS_UM + 1),
        Err(WetnessBoundsError::FilmThicknessOutOfBounds {
            thickness_um: MAX_FILM_THICKNESS_UM + 1,
            min: MIN_FILM_THICKNESS_UM,
            max: MAX_FILM_THICKNESS_UM,
        })
    );
    assert_eq!(
        validate_contact_angle_ddeg(MAX_CONTACT_ANGLE_DDEG + 1),
        Err(WetnessBoundsError::ContactAngleOutOfBounds {
            angle_ddeg: MAX_CONTACT_ANGLE_DDEG + 1,
            min: MIN_CONTACT_ANGLE_DDEG,
            max: MAX_CONTACT_ANGLE_DDEG,
        })
    );

    let levels = [MIN_WETNESS_BPS, 2_500, 5_000, 7_500, MAX_WETNESS_BPS];
    let mut prev_rough = u16::MAX;
    for w in levels {
        let r =
            modulate_roughness_bps_pure(DEFAULT_DRY_ROUGHNESS_BPS, DEFAULT_WET_ROUGHNESS_BPS, w);
        assert!(r <= prev_rough, "roughness increased at wetness {w}");
        prev_rough = r;
    }
    assert!(is_wetness_roughness_monotonic_pure(
        DEFAULT_DRY_ROUGHNESS_BPS,
        DEFAULT_WET_ROUGHNESS_BPS,
        0,
        MAX_WETNESS_BPS
    ));

    for kind in [
        WetnessShaderKind::CharacterWetness,
        WetnessShaderKind::WetGroundPuddles,
        WetnessShaderKind::RainStreaksLightning,
    ] {
        assert!(WetnessFilmBounds::for_shader_kind(kind).is_valid());
    }
}

#[test]
fn all_ten_wesl_permutations_and_uniform_sizes_validate_distinctly() {
    assert_eq!(WETNESS_UNIFORM_BYTES, 256);
    assert_eq!(PUDDLE_UNIFORM_BYTES, 160);
    assert_eq!(WEATHER_FX_UNIFORM_BYTES, 128);

    let suite = validate_all_wetness_permutations().expect("all 10 permutations must validate");
    assert_eq!(suite.total_permutations, 10);
    assert!(suite.all_valid);

    let mut digests = BTreeSet::new();
    for report in &suite.reports {
        assert!(report.validation_ok);
        assert!(report.wgsl_out_bytes > 0);
        assert!(report.spirv_words > 0);
        assert!(report.msl_out_bytes > 0);
        assert!(digests.insert(report.digest));
    }
    assert_eq!(digests.len(), WetnessPermutation::ALL.len());
}

#[test]
fn rain_rivulets_puddles_porous_cloth_and_lightning_ldr_clamp_behave_consistently() {
    let wet_cfg = WetnessPreset::AnimeFacePreservedWetSkin
        .character_config()
        .expect("wet skin preset");
    let dry_cfg = WetnessPreset::DrySkin
        .character_config()
        .expect("dry skin preset");

    // Dry vs wet clearcoat energy and face mask suppression.
    assert_eq!(
        evaluate_clearcoat_energy(0.85, 1.0, dry_cfg.global_wetness, 0.0, &dry_cfg),
        0.0
    );
    let wet_neck = evaluate_clearcoat_energy(0.85, 1.0, wet_cfg.global_wetness, 0.5, &wet_cfg);
    assert!(wet_neck > 0.5);
    assert!(
        evaluate_face_wetness_mask(wet_cfg.global_wetness, 1.0, wet_cfg.face_suppression)
            < evaluate_face_wetness_mask(wet_cfg.global_wetness, 0.0, wet_cfg.face_suppression)
                * 0.2
    );

    // Gravity tangent orthogonality + rivulet animation + neckline handoff.
    let normal = [0.0, 0.5_f32, 0.866_f32];
    let g_tan = project_gravity_tangent(normal, [0.0, -1.0, 0.0]);
    assert!((normal[0] * g_tan[0] + normal[1] * g_tan[1] + normal[2] * g_tan[2]).abs() < 1.0e-4);
    let mut animated = false;
    for i in 0..24 {
        let uv = [0.15 + (i as f32) * 0.03, 0.25 + (i as f32) * 0.02];
        let s0 = evaluate_rivulet_sample(uv, normal, [1.0, 0.0, 0.0], 0.0, 0.9, &wet_cfg);
        let s1 = evaluate_rivulet_sample(uv, normal, [1.0, 0.0, 0.0], 0.5, 0.9, &wet_cfg);
        if (s0.droplet - s1.droplet).abs() > 0.01 || (s0.wake - s1.wake).abs() > 0.01 {
            animated = true;
            break;
        }
    }
    assert!(animated);
    assert!(
        evaluate_neckline_drip_transfer(wet_cfg.neckline_v + 0.02, 0.9, &wet_cfg)
            > evaluate_neckline_drip_transfer(wet_cfg.neckline_v - 0.12, 0.9, &wet_cfg) * 4.0
    );

    // Lagarde porous cloth darkening + saturation boost.
    let lace_cfg = WetnessPreset::CrimsonLaceWet
        .character_config()
        .expect("lace preset");
    let dry_fab = evaluate_porous_wet_fabric(lace_cfg.base_albedo, 0.0, 0.0, 0.3, &lace_cfg);
    let wet_fab = evaluate_porous_wet_fabric(lace_cfg.base_albedo, 0.85, 0.4, 0.3, &lace_cfg);
    assert!(wet_fab.luminance_ratio < dry_fab.luminance_ratio * 0.65);
    assert!(wet_fab.chroma_ratio > 1.25);

    // Puddle Voronoi ripple animation + lightning HDR & hue-preserving LDR clamp.
    let puddle_cfg = WetnessPreset::WetCobblestonePuddle
        .puddle_config()
        .expect("puddle preset");
    let p0 = evaluate_puddle_ripple([0.33, 0.47], 0.15, 0.0, true, &puddle_cfg);
    let p1 = evaluate_puddle_ripple([0.33, 0.47], 0.15, 0.45, true, &puddle_cfg);
    assert_ne!(p0.ripple_normal, p1.ripple_normal);

    let bolt_cfg = WetnessPreset::LightningCore
        .weather_fx_config()
        .expect("lightning preset");
    let bolt_px = evaluate_weather_fx_sample([0.5, 0.50], 1.2, 0.25, true, &bolt_cfg);
    assert!(bolt_px[2] > 1.0);
    let clamped = apply_ldr_hue_preserving_clamp([bolt_px[0], bolt_px[1], bolt_px[2]], 0.96, true);
    let peak = clamped[0].max(clamped[1]).max(clamped[2]);
    assert!(peak > 0.0 && peak <= 1.0);
}
