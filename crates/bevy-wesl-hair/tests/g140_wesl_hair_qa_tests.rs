#![forbid(unsafe_code)]
//! Integration QA tests for `bevy-wesl-hair` strand shading, dual-lobe
//! Marschner/Kajiya-Kay CPU parity, WESL permutations, and pure-integer bounds.

use bevy_wesl_hair::{
    HAIR_BOUNDS_KANI_HARNESS_COUNT, HAIR_PERMUTATION_COUNT, HAIR_PRESET_COUNT, HAIR_UNIFORM_BYTES,
    HairMaterialUniforms, HairPermutation, HairPreset, HairShadeFrame,
    HairStrandAndRoughnessParams, MAX_CUTICLE_SHIFT_DECIDEG, MAX_HAIR_STRANDS, MAX_ROUGHNESS_BPS,
    MIN_CUTICLE_SHIFT_DECIDEG, MIN_HAIR_STRANDS, MIN_ROUGHNESS_BPS,
    allocate_hair_strands_bounded_pure, apply_hair_tone_clamp, clamp_hair_params_pure,
    compile_hair_wesl, evaluate_angel_ring, evaluate_marschner_lobes,
    validate_all_hair_permutations, validate_hair_params,
};

#[test]
fn wesl_hair_presets_and_marschner_lobes_stay_finite_and_physical() {
    assert_eq!(HAIR_PRESET_COUNT, HairPreset::ALL.len());
    assert_eq!(HairMaterialUniforms::byte_size(), HAIR_UNIFORM_BYTES);

    let frame = HairShadeFrame {
        tangent: [0.0, 1.0, 0.0],
        normal: [0.0, 0.0, 1.0],
        light_dir: [0.25, 0.65, 0.72],
        view_dir: [0.0, 0.25, 0.96],
    };

    for preset in HairPreset::ALL {
        let cfg = preset.config();
        assert!(
            cfg.validate().is_ok(),
            "preset {preset:?} failed optical validation"
        );
        let sample = evaluate_marschner_lobes(&frame, &cfg, 0.0);
        assert!(sample.lobe_r.is_finite() && sample.lobe_r >= 0.0);
        assert!(sample.lobe_tt.is_finite() && sample.lobe_tt >= 0.0);
        assert!(sample.lobe_trt.is_finite() && sample.lobe_trt >= 0.0);

        let ring = evaluate_angel_ring(&frame, 0.5, &cfg, 0.0, true);
        assert!(ring.is_finite() && ring >= 0.0);
        assert_eq!(evaluate_angel_ring(&frame, 0.5, &cfg, 0.0, false), 0.0);
    }

    let hdr = [5.0_f32, 2.5, 1.25];
    let clamped = apply_hair_tone_clamp(hdr, 0.96, true);
    let peak = clamped[0].max(clamped[1]).max(clamped[2]);
    assert!(clamped.iter().all(|c| c.is_finite() && *c >= 0.0));
    assert!(peak <= 1.0 && peak > 0.0);
    assert_eq!(apply_hair_tone_clamp(hdr, 0.96, false), hdr);
}

#[test]
fn wesl_strand_permutations_compile_deterministically() {
    assert_eq!(HAIR_PERMUTATION_COUNT, HairPermutation::ALL.len());
    let suite = validate_all_hair_permutations().expect("all 8 permutations must validate");
    assert_eq!(suite.total_permutations, 8);
    assert!(suite.all_valid);

    for perm in [
        HairPermutation::AngelRingFull,
        HairPermutation::Webgl2StrandLdr,
    ] {
        let a = compile_hair_wesl(perm).expect("first compile");
        let b = compile_hair_wesl(perm).expect("second compile");
        assert_eq!(a.report.digest, b.report.digest);
        assert_eq!(a.wgsl_source, b.wgsl_source);
        assert!(a.report.validation_ok);
    }
}

#[test]
fn hair_strand_roughness_and_cuticle_shift_bounds_hold() {
    assert_eq!(HAIR_BOUNDS_KANI_HARNESS_COUNT, 2);

    let cases = [
        (0_u32, 100_u32, 1_000_u32),
        (500, 1_000, 1_000),
        (16_000, 10_000, 20_000),
        (u32::MAX, 500, 0),
        (200_000, 100_000, u32::MAX),
    ];
    for (prior, requested, cap) in cases {
        let alloc = allocate_hair_strands_bounded_pure(prior, requested, cap);
        assert!(alloc.invariants_hold());
        assert_eq!(alloc.admitted + alloc.culled, requested);
        assert_eq!(alloc.prior_active + alloc.admitted, alloc.new_active);
        assert!(alloc.new_active <= alloc.max_strands);
        assert!(alloc.max_strands >= MIN_HAIR_STRANDS && alloc.max_strands <= MAX_HAIR_STRANDS);
    }

    let clamped = clamp_hair_params_pure(0, 0, u32::MAX, i32::MIN);
    assert!(clamped.invariants_hold());
    assert_eq!(clamped.strand_count, MIN_HAIR_STRANDS);
    assert_eq!(clamped.longitudinal_roughness_bps, MIN_ROUGHNESS_BPS);
    assert_eq!(clamped.azimuthal_roughness_bps, MAX_ROUGHNESS_BPS);
    assert_eq!(clamped.cuticle_shift_decideg, MIN_CUTICLE_SHIFT_DECIDEG);
    assert_eq!(
        clamp_hair_params_pure(
            clamped.strand_count,
            clamped.longitudinal_roughness_bps,
            clamped.azimuthal_roughness_bps,
            clamped.cuticle_shift_decideg,
        ),
        clamped
    );

    let defaults = HairStrandAndRoughnessParams::default();
    assert_eq!(
        defaults.shifted_lobe_angle_decideg(i32::MAX),
        MAX_CUTICLE_SHIFT_DECIDEG
    );
    assert_eq!(
        defaults.shifted_lobe_angle_decideg(i32::MIN),
        MIN_CUTICLE_SHIFT_DECIDEG
    );
    assert!(validate_hair_params(16_384, 2_400, 3_200, -30).is_ok());
    assert!(validate_hair_params(0, 2_400, 3_200, -30).is_err());
    assert!(validate_hair_params(16_384, 99, 3_200, -30).is_err());
    assert!(validate_hair_params(16_384, 2_400, 10_001, -30).is_err());
    assert!(validate_hair_params(16_384, 2_400, 3_200, 101).is_err());
}
