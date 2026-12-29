#![forbid(unsafe_code)]

use bevy_wesl_hair::{
    HairMaterialExtension, HairMaterialUniforms, HairOpticalConfig, HairPreset, HairShadeFrame,
    MAX_CUTICLE_SHIFT_DECIDEG, MAX_HAIR_STRANDS, MAX_ROUGHNESS_BPS, MIN_CUTICLE_SHIFT_DECIDEG,
    MIN_HAIR_STRANDS, MIN_ROUGHNESS_BPS, allocate_hair_strands_bounded_pure, apply_hair_tone_clamp,
    clamp_hair_params_pure, evaluate_angel_ring, evaluate_marschner_lobes, kajiya_kay_lobe,
    longitudinal_gaussian, shift_tangent,
};

#[test]
fn hair_cpu_evaluators_remain_finite_under_extreme_inputs() {
    let extremes = [
        0.0_f32,
        1.0e25_f32,
        -1.0e25_f32,
        f32::MAX,
        f32::MIN,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
    ];

    let base_cfg = HairOpticalConfig::default();
    for &v in &extremes {
        let shifted = shift_tangent([v, 0.0, 0.0], [0.0, v, 0.0], v);
        assert!(shifted.iter().all(|c| c.is_finite()));

        let kk = kajiya_kay_lobe([v, 1.0, 0.0], [0.0, v, 1.0], v);
        assert!(kk.is_finite() && (0.0..=1.0).contains(&kk));

        let g = longitudinal_gaussian(v, -v, v);
        assert!(g.is_finite() && g >= 0.0);

        let extreme_cfg = HairOpticalConfig {
            cuticle_tilt_rad: v,
            r_scale: v,
            r_exponent: v,
            r_shift: v,
            trt_scale: v,
            trt_exponent: v,
            trt_shift: v,
            tt_scale: v,
            tt_exponent: v,
            angel_ring_intensity: v,
            angel_ring_shift: v,
            angel_ring_exponent: v,
            angel_ring_wrap: v,
            ..base_cfg
        };
        let frame = HairShadeFrame {
            tangent: [v, 1.0, 0.0],
            normal: [0.0, v, 1.0],
            light_dir: [1.0, v, 0.0],
            view_dir: [0.0, 0.0, v],
        };
        let lobes = evaluate_marschner_lobes(&frame, &extreme_cfg, v);
        assert!(
            lobes.lobe_r.is_finite() && lobes.lobe_tt.is_finite() && lobes.lobe_trt.is_finite()
        );

        let ring = evaluate_angel_ring(&frame, v, &extreme_cfg, v, true);
        assert!(ring.is_finite() && ring >= 0.0);

        let ldr = apply_hair_tone_clamp([v, v * 0.5, -v], v, true);
        assert!(
            ldr.iter()
                .all(|&c| c.is_finite() && (0.0..=1.0).contains(&c))
        );
    }
}

#[test]
fn hair_presets_uniform_abi_and_integer_bounds_hold() {
    assert_eq!(HairMaterialUniforms::byte_size(), 224);
    for preset in HairPreset::ALL {
        let cfg = preset.config();
        let ext = HairMaterialExtension::try_new(&cfg).expect("preset must validate");
        assert_eq!(ext.uniforms, preset.to_uniforms());
    }

    let clamped = clamp_hair_params_pure(u32::MAX, u32::MAX, 0, i32::MIN);
    assert_eq!(clamped.strand_count, MAX_HAIR_STRANDS);
    assert_eq!(clamped.longitudinal_roughness_bps, MAX_ROUGHNESS_BPS);
    assert_eq!(clamped.azimuthal_roughness_bps, MIN_ROUGHNESS_BPS);
    assert_eq!(clamped.cuticle_shift_decideg, MIN_CUTICLE_SHIFT_DECIDEG);
    assert!(clamped.invariants_hold());

    let clamped_hi = clamp_hair_params_pure(0, 0, u32::MAX, i32::MAX);
    assert_eq!(clamped_hi.strand_count, MIN_HAIR_STRANDS);
    assert_eq!(clamped_hi.cuticle_shift_decideg, MAX_CUTICLE_SHIFT_DECIDEG);
    assert!(clamped_hi.invariants_hold());

    let alloc = allocate_hair_strands_bounded_pure(u32::MAX, u32::MAX, 0);
    assert!(alloc.invariants_hold());
    assert_eq!(alloc.admitted, 0);
}
