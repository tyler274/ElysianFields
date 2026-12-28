#![forbid(unsafe_code)]

use ef_gpu_holo_summon_render::{
    GpuInitMode, HoloSummonRenderError, HoloSummonUniforms, MAX_HOLO_DIMENSION,
    render_scene11_cpu_reference, run_gpu_holo_summon_showcase_with_mode, validate_capture_dims,
    workgroup_dispatch_2d,
};

#[test]
fn uniforms_reject_all_non_finite_float_parameters() {
    let base = HoloSummonUniforms::canonical(32, 32);
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let cases: [(&str, HoloSummonUniforms); 12] = [
            (
                "holo_intensity",
                HoloSummonUniforms {
                    holo_intensity: bad,
                    ..base
                },
            ),
            (
                "scanline_freq",
                HoloSummonUniforms {
                    scanline_freq: bad,
                    ..base
                },
            ),
            (
                "scanline_strength",
                HoloSummonUniforms {
                    scanline_strength: bad,
                    ..base
                },
            ),
            (
                "phase_time",
                HoloSummonUniforms {
                    phase_time: bad,
                    ..base
                },
            ),
            (
                "denier_sheer",
                HoloSummonUniforms {
                    denier_sheer: bad,
                    ..base
                },
            ),
            (
                "anisotropic_ratio",
                HoloSummonUniforms {
                    anisotropic_ratio: bad,
                    ..base
                },
            ),
            (
                "alpha_cutoff",
                HoloSummonUniforms {
                    alpha_cutoff: bad,
                    ..base
                },
            ),
            (
                "moire_filter",
                HoloSummonUniforms {
                    moire_filter: bad,
                    ..base
                },
            ),
            (
                "foil_intensity",
                HoloSummonUniforms {
                    foil_intensity: bad,
                    ..base
                },
            ),
            (
                "coat_roughness",
                HoloSummonUniforms {
                    coat_roughness: bad,
                    ..base
                },
            ),
            (
                "hue_shift",
                HoloSummonUniforms {
                    hue_shift: bad,
                    ..base
                },
            ),
            (
                "exposure",
                HoloSummonUniforms {
                    exposure: bad,
                    ..base
                },
            ),
        ];

        for (expected_name, u) in cases {
            match u.validate() {
                Err(HoloSummonRenderError::InvalidUniform { name, .. }) => {
                    assert_eq!(name, expected_name);
                }
                other => panic!("expected InvalidUniform({expected_name}), got {other:?}"),
            }
        }
    }
}

#[test]
fn extreme_valid_uniform_clamps_stay_finite_on_cpu_reference() {
    let u = HoloSummonUniforms {
        march_steps: 4,
        holo_intensity: f32::MAX,
        scanline_freq: -100.0,
        scanline_strength: 10.0,
        phase_time: 1000.0,
        denier_sheer: 5.0,
        anisotropic_ratio: 5.0,
        alpha_cutoff: 0.05,
        moire_filter: 5.0,
        foil_intensity: f32::MAX,
        coat_roughness: 0.0,
        hue_shift: -100.0,
        exposure: f32::MAX,
        ..HoloSummonUniforms::canonical(16, 16)
    };
    let (frame, hdr) = render_scene11_cpu_reference(&u).expect("extreme finite uniforms");
    assert_eq!(frame.pixels.len(), 16 * 16);
    assert_eq!(hdr.len(), 16 * 16);
    assert!(hdr.iter().all(|px| px.iter().all(|c| c.is_finite())));
    assert!(
        hdr.iter()
            .all(|px| px[0] <= 64.0 && px[1] <= 64.0 && px[2] <= 64.0)
    );
}

#[test]
fn showcase_and_dim_guards_fail_closed_on_invalid_dimensions() {
    assert!(validate_capture_dims(0, 1).is_err());
    assert!(validate_capture_dims(1, 0).is_err());
    assert!(validate_capture_dims(MAX_HOLO_DIMENSION + 1, 16).is_err());
    assert!(validate_capture_dims(16, MAX_HOLO_DIMENSION + 1).is_err());
    assert_eq!(workgroup_dispatch_2d(0, 0), (0, 0, 1));
    assert_eq!(workgroup_dispatch_2d(1, 1), (1, 1, 1));

    let report = run_gpu_holo_summon_showcase_with_mode(GpuInitMode::ForceCpuFallback, 0, 32);
    assert!(!report.all_passed);
    assert!(report.scene11_holo_summon.is_none());
    let msg = report.error_message.expect("error message expected");
    assert!(msg.is_ascii());
    assert!(msg.contains("invalid capture dimensions"));
}
