#![forbid(unsafe_code)]

//! G143 QA verifying WGSL/naga shader suite validation, multi-backend parity,
//! WESL syntax hygiene, invalid WGSL fail-closed errors, and showcase determinism.

use ef_shader_lab::{
    ShaderId, ShaderLabError, ShaderTargetBackend, WeslModuleId, cross_compile_wgsl,
    run_shader_lab_showcase, validate_all_shaders, validate_all_wesl_permutations,
    validate_and_reflect_wgsl, validate_dlss5_shaders, verify_wesl_syntax_hygiene,
};

#[test]
fn shader_suite_dlss5_and_wesl_hygiene_validate_deterministically() {
    let suite_a = validate_all_shaders().expect("all registered shaders must validate");
    let suite_b = run_shader_lab_showcase();
    assert!(suite_a.all_valid);
    assert_eq!(suite_a.total_shaders, ShaderId::ALL.len());
    assert!(suite_a.hosiery_layout_matches_bridge);
    assert_eq!(suite_a.hosiery_uniform_bytes, Some(48));
    assert_eq!(suite_a.suite_digest, suite_b.suite_digest);
    assert_eq!(suite_a.reports, suite_b.reports);

    for id in WeslModuleId::ALL {
        verify_wesl_syntax_hygiene(id.module_path(), id.source())
            .unwrap_or_else(|err| panic!("WESL hygiene failed for {}: {err}", id.module_path()));
    }
    let wesl_suite = validate_all_wesl_permutations().expect("WESL permutations must validate");
    assert!(wesl_suite.all_valid);
    assert_ne!(wesl_suite.suite_digest, 0);

    let dlss5 = validate_dlss5_shaders().expect("DLSS 5 shaders must validate");
    assert!(dlss5.radiance_report.validation_ok);
    assert!(dlss5.ray_recon_report.validation_ok);
    assert!(dlss5.spirv_verified);
    assert!(dlss5.msl_verified);
    assert!(dlss5.wgsl_roundtrip_verified);
    assert_eq!(dlss5.radiance_uniform_bytes % 16, 0);
    assert_eq!(dlss5.ray_recon_uniform_bytes % 16, 0);
}

#[test]
fn invalid_wgsl_and_disallowed_syntax_fail_closed_with_ascii_errors() {
    let bad_parse = validate_and_reflect_wgsl("bad_parse.wgsl", "fn broken( { return; }");
    assert!(matches!(bad_parse, Err(ShaderLabError::Parse { .. })));
    let msg = bad_parse.unwrap_err().to_string();
    assert!(!msg.is_empty());
    assert!(msg.contains("bad_parse.wgsl"));

    let bad_valid = validate_and_reflect_wgsl(
        "bad_valid.wgsl",
        "@compute @workgroup_size(1) fn main() { let x: u32 = 1.0; }",
    );
    assert!(matches!(
        bad_valid,
        Err(ShaderLabError::Parse { .. } | ShaderLabError::Validation { .. })
    ));

    let bad_spv = cross_compile_wgsl("bad.wgsl", "struct S { a: ", ShaderTargetBackend::Spirv);
    assert!(bad_spv.is_err());

    let bad_wesl = verify_wesl_syntax_hygiene(
        "bad_import_order",
        "fn helper() -> f32 { return 1.0; }\nimport package::common_math::pi;\n",
    );
    assert!(bad_wesl.is_err());
    assert!(bad_wesl.unwrap_err().to_string().is_ascii());
}
