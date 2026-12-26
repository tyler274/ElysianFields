//! Integration validation suite for the two portable G40 cloth & hair compute shaders.
//! Runs strict `naga 30.0.2` validation (`ValidationFlags::all()`, `Capabilities::empty()`),
//! multi-backend cross-compilation (WGSL, SPIR-V 1.0, MSL 2.1), deterministic digest checks,
//! and reflected bind-group/struct ABI verification.

use ef_shader_lab::{
    CLOTH_HAIR_COMPUTE_SHADERS, CompiledShaderArtifact, LSS_HAIR_STRAND_STEP_WGSL,
    ShaderTargetBackend, XPBD_CLOTH_SOLVE_WGSL, cross_compile_wgsl, reflect_struct_layout,
    validate_and_reflect_wgsl, validate_cloth_hair_compute_shaders,
};

const SPIRV_MAGIC: u32 = 0x0723_0203;

fn assert_portable_roundtrip(name: &str, source: &str, expected_entry: &str) {
    assert!(
        !source.contains("enable "),
        "shader {name} must not declare non-portable WGSL enable extensions"
    );
    assert!(
        source.contains("@workgroup_size(64, 1, 1)"),
        "shader {name} must use @workgroup_size(64, 1, 1)"
    );

    let report = validate_and_reflect_wgsl(name, source)
        .unwrap_or_else(|err| panic!("shader {name} failed strict validation: {err}"));
    assert!(report.validation_ok);
    assert_eq!(report.shader_name, name);
    assert_eq!(report.entry_points, vec![expected_entry.to_string()]);
    assert!(report.wgsl_out_bytes > 0);
    assert!(report.spirv_words > 0);
    assert!(report.msl_out_bytes > 0);
    assert_ne!(report.digest, 0);

    let spv = cross_compile_wgsl(name, source, ShaderTargetBackend::Spirv)
        .unwrap_or_else(|err| panic!("SPIR-V emission failed for {name}: {err}"));
    match spv {
        CompiledShaderArtifact::Spirv(words) => {
            assert_eq!(words.len(), report.spirv_words);
            assert_eq!(words.first().copied(), Some(SPIRV_MAGIC));
        }
        other => panic!("expected SPIR-V artifact for {name}, got {other:?}"),
    }

    let msl = cross_compile_wgsl(name, source, ShaderTargetBackend::Msl)
        .unwrap_or_else(|err| panic!("MSL emission failed for {name}: {err}"));
    match msl {
        CompiledShaderArtifact::Msl(text) => {
            assert_eq!(text.len(), report.msl_out_bytes);
            assert!(text.contains("metal_stdlib"));
            assert!(text.contains(expected_entry));
        }
        other => panic!("expected MSL artifact for {name}, got {other:?}"),
    }

    let wgsl = cross_compile_wgsl(name, source, ShaderTargetBackend::Wgsl)
        .unwrap_or_else(|err| panic!("WGSL emission failed for {name}: {err}"));
    match wgsl {
        CompiledShaderArtifact::Wgsl(text) => {
            assert_eq!(text.len(), report.wgsl_out_bytes);
            let reparsed = validate_and_reflect_wgsl(name, &text)
                .unwrap_or_else(|err| panic!("emitted WGSL re-parse failed for {name}: {err}"));
            assert_eq!(reparsed.entry_points, report.entry_points);
            assert_eq!(reparsed.bindings, report.bindings);
        }
        other => panic!("expected WGSL artifact for {name}, got {other:?}"),
    }
}

#[test]
fn xpbd_cloth_solve_validates_and_reflects_abi() {
    let name = "xpbd_cloth_solve.wgsl";
    assert_portable_roundtrip(name, XPBD_CLOTH_SOLVE_WGSL, "cs_xpbd_cloth_solve");

    let report = validate_and_reflect_wgsl(name, XPBD_CLOTH_SOLVE_WGSL).expect("cloth valid");
    assert_eq!(report.bindings.len(), 4);
    assert_eq!(report.bindings[0].resource_kind, "uniform");
    assert_eq!(report.bindings[0].struct_byte_size, Some(64));
    assert_eq!(report.bindings[1].resource_kind, "storage_read");
    assert_eq!(report.bindings[2].resource_kind, "storage_read_write");
    assert_eq!(report.bindings[3].resource_kind, "storage_read");

    let uniforms = reflect_struct_layout(name, XPBD_CLOTH_SOLVE_WGSL, "ClothUniforms")
        .expect("reflect ClothUniforms");
    assert_eq!(uniforms.byte_size, 64);

    let vertex = reflect_struct_layout(name, XPBD_CLOTH_SOLVE_WGSL, "ClothVertexGpu")
        .expect("reflect ClothVertexGpu");
    assert_eq!(vertex.byte_size, 48);

    let capsule = reflect_struct_layout(name, XPBD_CLOTH_SOLVE_WGSL, "ClothCapsuleGpu")
        .expect("reflect ClothCapsuleGpu");
    assert_eq!(capsule.byte_size, 32);
}

#[test]
fn lss_hair_strand_step_validates_and_reflects_abi() {
    let name = "lss_hair_strand_step.wgsl";
    assert_portable_roundtrip(name, LSS_HAIR_STRAND_STEP_WGSL, "cs_lss_hair_strand_step");

    let report = validate_and_reflect_wgsl(name, LSS_HAIR_STRAND_STEP_WGSL).expect("hair valid");
    assert_eq!(report.bindings.len(), 3);
    assert_eq!(report.bindings[0].resource_kind, "uniform");
    assert_eq!(report.bindings[0].struct_byte_size, Some(64));
    assert_eq!(report.bindings[1].resource_kind, "storage_read_write");
    assert_eq!(report.bindings[2].resource_kind, "storage_read");

    let uniforms = reflect_struct_layout(name, LSS_HAIR_STRAND_STEP_WGSL, "HairUniforms")
        .expect("reflect HairUniforms");
    assert_eq!(uniforms.byte_size, 64);

    let node = reflect_struct_layout(name, LSS_HAIR_STRAND_STEP_WGSL, "HairNodeGpu")
        .expect("reflect HairNodeGpu");
    assert_eq!(node.byte_size, 48);

    let capsule = reflect_struct_layout(name, LSS_HAIR_STRAND_STEP_WGSL, "ScalpCapsuleGpu")
        .expect("reflect ScalpCapsuleGpu");
    assert_eq!(capsule.byte_size, 32);
}

#[test]
fn cloth_hair_compute_catalog_registers_both_shaders_with_distinct_digests() {
    assert_eq!(CLOTH_HAIR_COMPUTE_SHADERS.len(), 2);
    let reports = validate_cloth_hair_compute_shaders().expect("catalog validates");
    assert_eq!(reports.len(), 2);
    assert!(reports.iter().all(|r| r.validation_ok));
    assert_ne!(reports[0].digest, reports[1].digest);
}
