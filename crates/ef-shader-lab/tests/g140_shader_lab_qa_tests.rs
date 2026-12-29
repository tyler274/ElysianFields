//! Integration QA for `ef-shader-lab`: `naga 30.0.2` WGSL/SPIR-V/MSL parity,
//! WESL permutation hygiene and determinism, uniform ABI / 48-byte reservoir
//! layout contracts, and fail-closed validation on invalid shaders.

#![forbid(unsafe_code)]

use ef_shader_lab::{
    CompiledShaderArtifact, DLSS5_UNIFORM_BYTES, Dlss5NeuralRadianceUniforms,
    Dlss5RayReconUniforms, ShaderId, ShaderLabError, ShaderTargetBackend,
    UNIFIED_PATH_RESERVOIR_BYTES, WeslModuleId, cross_compile_wgsl, reflect_struct_layout,
    run_shader_lab_showcase, validate_all_shaders, validate_all_wesl_permutations,
    validate_and_reflect_wgsl, validate_cloth_hair_compute_shaders, validate_dlss5_shaders,
    verify_hosiery_uniform_layout, verify_unified_path_reservoir_layout,
    verify_wesl_syntax_hygiene,
};

const SPIRV_MAGIC: u32 = 0x0723_0203;

#[test]
fn wgsl_catalog_and_dlss5_shaders_achieve_multi_backend_naga_parity() {
    let suite = validate_all_shaders().expect("wgsl catalog validates");
    assert!(suite.all_valid);
    assert_eq!(suite.reports.len(), 9);
    for report in &suite.reports {
        assert!(report.validation_ok, "{}", report.shader_name);
        assert!(report.wgsl_out_bytes > 0);
        assert!(report.spirv_words > 0);
        assert!(report.msl_out_bytes > 0);
        assert_ne!(report.digest, 0);
        assert!(!report.entry_points.is_empty());
    }

    // Showcase is deterministic across repeat invocations.
    let first = run_shader_lab_showcase();
    let second = run_shader_lab_showcase();
    assert!(first.all_valid);
    assert_eq!(first.suite_digest, second.suite_digest);

    // Cloth/hair compute shaders pass portable validation.
    let cloth_hair = validate_cloth_hair_compute_shaders().expect("cloth/hair shaders valid");
    assert!(!cloth_hair.is_empty());
    for report in &cloth_hair {
        assert!(report.validation_ok, "{}", report.shader_name);
        assert!(report.spirv_words > 0);
        assert!(report.msl_out_bytes > 0);
    }

    // Cross-compile representative shaders explicitly to SPIR-V and MSL.
    for id in [ShaderId::CardFoilTabletop, ShaderId::HosieryAnisotropic] {
        match cross_compile_wgsl(id.name(), id.source(), ShaderTargetBackend::Spirv)
            .expect("spirv ok")
        {
            CompiledShaderArtifact::Spirv(words) => {
                assert_eq!(words.first().copied(), Some(SPIRV_MAGIC));
            }
            other => panic!("expected SPIR-V for {}, got {other:?}", id.name()),
        }
        match cross_compile_wgsl(id.name(), id.source(), ShaderTargetBackend::Msl).expect("msl ok")
        {
            CompiledShaderArtifact::Msl(src) => assert!(src.contains("metal_stdlib")),
            other => panic!("expected MSL for {}, got {other:?}", id.name()),
        }
    }

    // Both DLSS 5 neural PT shaders verify across WGSL/SPIR-V/MSL with aligned ABI.
    assert_eq!(
        core::mem::size_of::<Dlss5NeuralRadianceUniforms>(),
        DLSS5_UNIFORM_BYTES
    );
    assert_eq!(
        core::mem::size_of::<Dlss5RayReconUniforms>(),
        DLSS5_UNIFORM_BYTES
    );
    let dlss5 = validate_dlss5_shaders().expect("dlss5 shaders valid");
    assert!(dlss5.wgsl_roundtrip_verified);
    assert!(dlss5.spirv_verified);
    assert!(dlss5.msl_verified);
    assert_eq!(dlss5.radiance_uniform_bytes, DLSS5_UNIFORM_BYTES as u32);
    assert_eq!(dlss5.ray_recon_uniform_bytes, DLSS5_UNIFORM_BYTES as u32);
}

#[test]
fn wesl_modules_and_permutations_are_ascii_clean_and_deterministic() {
    for module in WeslModuleId::ALL {
        let src = module.source();
        assert!(src.is_ascii(), "{}", module.file_path());
        verify_wesl_syntax_hygiene(module.module_path(), src).expect("wesl hygiene ok");
    }

    let first = validate_all_wesl_permutations().expect("wesl suite valid");
    let second = validate_all_wesl_permutations().expect("wesl suite repeat valid");
    assert!(first.all_valid);
    assert_eq!(first.total_modules, 6);
    assert_eq!(first.entry_modules, 4);
    assert_eq!(first.permutations_checked, 32);
    assert_eq!(first.suite_digest, second.suite_digest);
    assert_eq!(first.reports.len(), 32);
    for report in &first.reports {
        assert!(report.wgsl_out_bytes > 0);
        assert!(report.spirv_words > 0);
        assert!(report.msl_out_bytes > 0);
    }
}

#[test]
fn abi_layouts_verify_and_invalid_shaders_fail_closed() {
    // 64-byte enhanced ReSTIR PT unified path reservoir ABI and hosiery uniform block layout.
    assert_eq!(UNIFIED_PATH_RESERVOIR_BYTES, 64);
    verify_unified_path_reservoir_layout().expect("64-byte reservoir layout verified");
    verify_hosiery_uniform_layout().expect("hosiery uniform layout verified");

    // Reflected uniform bindings are positive and 16-byte aligned.
    for id in [
        ShaderId::HosieryAnisotropic,
        ShaderId::HologramAvatar,
        ShaderId::SummonCircle,
        ShaderId::WeaknessBreakFlash,
    ] {
        let report = id.validate().expect("shader valid");
        let size = report.bindings[0]
            .struct_byte_size
            .expect("uniform size reflected");
        assert!(size > 0 && size.is_multiple_of(16));
    }

    // Missing struct fails closed with StructNotFound.
    let missing = reflect_struct_layout(
        ShaderId::CardFoilTabletop.name(),
        ShaderId::CardFoilTabletop.source(),
        "DoesNotExistUniforms",
    );
    assert!(matches!(
        missing,
        Err(ShaderLabError::StructNotFound { .. })
    ));

    // Syntax errors, duplicate bindings, and non-portable extensions fail closed.
    let bad_syntax = "fn broken( -> vec4<f32> { return 1; }";
    assert!(matches!(
        validate_and_reflect_wgsl("bad_syntax.wgsl", bad_syntax),
        Err(ShaderLabError::Parse { .. })
    ));

    let dup_binding = r#"
@group(0) @binding(0) var<uniform> a: f32;
@group(0) @binding(0) var<uniform> b: f32;
@compute @workgroup_size(1)
fn main() {
    let _x = a + b;
}
"#;
    assert!(matches!(
        validate_and_reflect_wgsl("dup.wgsl", dup_binding),
        Err(ShaderLabError::Validation { .. } | ShaderLabError::Parse { .. })
    ));

    let non_portable = r#"
enable wgpu_ray_query;
@compute @workgroup_size(1)
fn main() {
    var rq: ray_query;
}
"#;
    assert!(matches!(
        validate_and_reflect_wgsl("ext.wgsl", non_portable),
        Err(ShaderLabError::Validation { .. } | ShaderLabError::Parse { .. })
    ));
}
