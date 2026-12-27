#![forbid(unsafe_code)]
//! Integration tests compiling both clean-room DLSS 5 3D-guided neural path
//! tracing WGSL compute shaders via `naga 30.0.2` to WGSL, SPIR-V, and MSL.

use ef_shader_lab::{
    CompiledShaderArtifact, DLSS5_NEURAL_RADIANCE_WGSL, DLSS5_NEURAL_RAY_RECON_WGSL,
    DLSS5_SHADER_KANI_HARNESS_COUNT, DLSS5_UNIFORM_BYTES, Dlss5NeuralRadianceUniforms,
    Dlss5RayReconUniforms, Dlss5ShaderError, SEMANTIC_CLASS_FOIL, ShaderTargetBackend,
    clamp_energy_bps, cross_compile_wgsl, is_valid_semantic_class, style_lock_blend_bps_valid,
    validate_dlss5_radiance_uniforms, validate_dlss5_ray_recon_uniforms, validate_dlss5_shaders,
    verify_uniform_16_byte_alignment,
};

const SPIRV_MAGIC: u32 = 0x0723_0203;

#[test]
fn both_dlss5_shaders_compile_cleanly_to_wgsl_spirv_and_msl_with_aligned_uniforms() {
    assert_eq!(DLSS5_SHADER_KANI_HARNESS_COUNT, 2);
    assert_eq!(
        core::mem::size_of::<Dlss5NeuralRadianceUniforms>(),
        DLSS5_UNIFORM_BYTES
    );
    assert_eq!(
        core::mem::size_of::<Dlss5RayReconUniforms>(),
        DLSS5_UNIFORM_BYTES
    );

    let suite = validate_dlss5_shaders().expect("both DLSS 5 shaders must validate");
    assert!(suite.spirv_verified);
    assert!(suite.msl_verified);
    assert!(suite.wgsl_roundtrip_verified);
    assert_eq!(suite.radiance_uniform_bytes, DLSS5_UNIFORM_BYTES as u32);
    assert_eq!(suite.ray_recon_uniform_bytes, DLSS5_UNIFORM_BYTES as u32);
    assert!(
        suite
            .radiance_report
            .entry_points
            .contains(&"cs_dlss5_neural_radiance".to_owned())
    );
    assert!(
        suite
            .ray_recon_report
            .entry_points
            .contains(&"cs_dlss5_neural_ray_recon".to_owned())
    );

    for (name, src) in [
        (
            "dlss5_3d_guided_neural_radiance",
            DLSS5_NEURAL_RADIANCE_WGSL,
        ),
        (
            "dlss5_neural_ray_reconstruction",
            DLSS5_NEURAL_RAY_RECON_WGSL,
        ),
    ] {
        assert!(!src.contains("enable "));
        match cross_compile_wgsl(name, src, ShaderTargetBackend::Spirv).expect("SPIR-V") {
            CompiledShaderArtifact::Spirv(words) => {
                assert_eq!(words.first().copied(), Some(SPIRV_MAGIC));
            }
            other => panic!("expected SPIR-V, got {other:?}"),
        }
        match cross_compile_wgsl(name, src, ShaderTargetBackend::Msl).expect("MSL") {
            CompiledShaderArtifact::Msl(msl) => {
                assert!(msl.contains("metal_stdlib"));
            }
            other => panic!("expected MSL, got {other:?}"),
        }
    }

    println!(
        "DLSS5_RAD wgsl={}B spv={}w msl={}B digest={:#018x}",
        suite.radiance_report.wgsl_out_bytes,
        suite.radiance_report.spirv_words,
        suite.radiance_report.msl_out_bytes,
        suite.radiance_report.digest
    );
    println!(
        "DLSS5_RECON wgsl={}B spv={}w msl={}B digest={:#018x}",
        suite.ray_recon_report.wgsl_out_bytes,
        suite.ray_recon_report.spirv_words,
        suite.ray_recon_report.msl_out_bytes,
        suite.ray_recon_report.digest
    );
}

#[test]
fn dlss5_uniform_validators_enforce_bounds_alignment_and_forbid_radius_halving() {
    assert!(verify_uniform_16_byte_alignment(64));
    assert!(!verify_uniform_16_byte_alignment(60));
    assert!(is_valid_semantic_class(SEMANTIC_CLASS_FOIL));
    assert!(!is_valid_semantic_class(8));
    assert!(style_lock_blend_bps_valid(10_000));
    assert!(!style_lock_blend_bps_valid(10_001));
    assert_eq!(clamp_energy_bps(99_999), 10_000);

    let ok_rad = Dlss5NeuralRadianceUniforms::default();
    assert!(validate_dlss5_radiance_uniforms(&ok_rad).is_ok());

    let bad_lock = Dlss5NeuralRadianceUniforms {
        style_lock_bps: 10_001,
        ..ok_rad
    };
    assert!(validate_dlss5_radiance_uniforms(&bad_lock).is_err());

    let bad_nan = Dlss5NeuralRadianceUniforms {
        max_radiance_clamp: f32::NAN,
        ..ok_rad
    };
    assert!(validate_dlss5_radiance_uniforms(&bad_nan).is_err());

    let bad_tiles = Dlss5NeuralRadianceUniforms {
        num_fast_weight_tiles: 3,
        ..ok_rad
    };
    assert!(validate_dlss5_radiance_uniforms(&bad_tiles).is_err());

    let bad_dim = Dlss5NeuralRadianceUniforms {
        width: 32_768,
        ..ok_rad
    };
    assert!(validate_dlss5_radiance_uniforms(&bad_dim).is_err());

    let bad_pad = Dlss5NeuralRadianceUniforms {
        class_boost_pad: [1.0, f32::INFINITY, 1.0, 0.0],
        ..ok_rad
    };
    assert!(validate_dlss5_radiance_uniforms(&bad_pad).is_err());

    let ok_recon = Dlss5RayReconUniforms::default();
    assert!(validate_dlss5_ray_recon_uniforms(&ok_recon).is_ok());

    let bad_jitter = Dlss5RayReconUniforms {
        jitter_and_pad: [f32::NAN, 0.0, 0.0, 0.0],
        ..ok_recon
    };
    assert!(validate_dlss5_ray_recon_uniforms(&bad_jitter).is_err());

    let bad_halving = Dlss5RayReconUniforms {
        forbid_spatial_radius_halving: 0,
        ..ok_recon
    };
    assert!(matches!(
        validate_dlss5_ray_recon_uniforms(&bad_halving),
        Err(Dlss5ShaderError::SpatialRadiusHalvingForbidden)
    ));
}
