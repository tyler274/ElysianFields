//! Integration validation suite for the portable G31 meshlet culling & two-pass Hi-Z shader.
//! Runs strict `naga 30.0.2` validation (`ValidationFlags::all()`, `Capabilities::empty()`),
//! multi-backend cross-compilation (WGSL, SPIR-V 1.0, MSL 2.1), deterministic digest checks,
//! and reflected bind-group/struct ABI verification.

use ef_shader_lab::{
    CompiledShaderArtifact, ShaderTargetBackend, cross_compile_wgsl, reflect_struct_layout,
    validate_and_reflect_wgsl,
};

const SPIRV_MAGIC: u32 = 0x0723_0203;
const MESHLET_CULL_HIZ_WGSL: &str = include_str!("../assets/shaders/meshlet_cull_hiz.wgsl");

#[test]
fn meshlet_cull_hiz_validates_cross_compiles_and_reflects_abi() {
    let name = "meshlet_cull_hiz.wgsl";
    let expected_entry = "cs_meshlet_cull_hiz";

    assert!(
        !MESHLET_CULL_HIZ_WGSL.contains("enable "),
        "shader {name} must not declare non-portable WGSL enable extensions"
    );
    assert!(
        MESHLET_CULL_HIZ_WGSL.contains("@workgroup_size(64, 1, 1)"),
        "shader {name} must use @workgroup_size(64, 1, 1)"
    );

    let report = validate_and_reflect_wgsl(name, MESHLET_CULL_HIZ_WGSL)
        .unwrap_or_else(|err| panic!("shader {name} failed strict validation: {err}"));
    assert!(report.validation_ok);
    assert_eq!(report.shader_name, name);
    assert_eq!(report.entry_points, vec![expected_entry.to_string()]);
    assert!(report.wgsl_out_bytes > 0);
    assert!(report.spirv_words > 0);
    assert!(report.msl_out_bytes > 0);
    assert_ne!(report.digest, 0);

    let repeat = validate_and_reflect_wgsl(name, MESHLET_CULL_HIZ_WGSL)
        .unwrap_or_else(|err| panic!("repeat validation failed: {err}"));
    assert_eq!(report, repeat);

    // SPIR-V 1.0 emission and magic check.
    let spv = cross_compile_wgsl(name, MESHLET_CULL_HIZ_WGSL, ShaderTargetBackend::Spirv)
        .unwrap_or_else(|err| panic!("SPIR-V emission failed: {err}"));
    match spv {
        CompiledShaderArtifact::Spirv(words) => {
            assert_eq!(words.len(), report.spirv_words);
            assert_eq!(words.first().copied(), Some(SPIRV_MAGIC));
        }
        other => panic!("expected SPIR-V artifact, got {other:?}"),
    }

    // MSL 2.1 emission check.
    let msl = cross_compile_wgsl(name, MESHLET_CULL_HIZ_WGSL, ShaderTargetBackend::Msl)
        .unwrap_or_else(|err| panic!("MSL emission failed: {err}"));
    match msl {
        CompiledShaderArtifact::Msl(text) => {
            assert_eq!(text.len(), report.msl_out_bytes);
            assert!(text.contains("metal_stdlib"));
            assert!(text.contains(expected_entry));
        }
        other => panic!("expected MSL artifact, got {other:?}"),
    }

    // Canonical WGSL round-trip re-parse and reflection equivalence.
    let wgsl = cross_compile_wgsl(name, MESHLET_CULL_HIZ_WGSL, ShaderTargetBackend::Wgsl)
        .unwrap_or_else(|err| panic!("WGSL emission failed: {err}"));
    match wgsl {
        CompiledShaderArtifact::Wgsl(text) => {
            assert_eq!(text.len(), report.wgsl_out_bytes);
            let reparsed = validate_and_reflect_wgsl(name, &text)
                .unwrap_or_else(|err| panic!("emitted WGSL re-parse failed: {err}"));
            assert_eq!(reparsed.entry_points, report.entry_points);
            assert_eq!(reparsed.bindings, report.bindings);
        }
        other => panic!("expected WGSL artifact, got {other:?}"),
    }

    // Bind-group layout ABI verification.
    assert_eq!(report.bindings.len(), 6);
    assert_eq!(report.bindings[0].group, 0);
    assert_eq!(report.bindings[0].binding, 0);
    assert_eq!(report.bindings[0].name, "uniforms");
    assert_eq!(report.bindings[0].resource_kind, "uniform");
    assert_eq!(report.bindings[0].struct_byte_size, Some(208));

    assert_eq!(report.bindings[1].group, 0);
    assert_eq!(report.bindings[1].binding, 1);
    assert_eq!(report.bindings[1].name, "clusters");
    assert_eq!(report.bindings[1].resource_kind, "storage_read");

    assert_eq!(report.bindings[2].group, 0);
    assert_eq!(report.bindings[2].binding, 2);
    assert_eq!(report.bindings[2].name, "hiz_pyramid");
    assert_eq!(report.bindings[2].resource_kind, "storage_read");

    assert_eq!(report.bindings[3].group, 0);
    assert_eq!(report.bindings[3].binding, 3);
    assert_eq!(report.bindings[3].name, "visible_clusters");
    assert_eq!(report.bindings[3].resource_kind, "storage_read_write");

    assert_eq!(report.bindings[4].group, 0);
    assert_eq!(report.bindings[4].binding, 4);
    assert_eq!(report.bindings[4].name, "indirect_args");
    assert_eq!(report.bindings[4].resource_kind, "storage_read_write");

    assert_eq!(report.bindings[5].group, 0);
    assert_eq!(report.bindings[5].binding, 5);
    assert_eq!(report.bindings[5].name, "occluded_flags");
    assert_eq!(report.bindings[5].resource_kind, "storage_read_write");

    // Struct layout ABI checks.
    let uniform_layout = reflect_struct_layout(name, MESHLET_CULL_HIZ_WGSL, "MeshletCullUniforms")
        .expect("reflect MeshletCullUniforms");
    assert_eq!(uniform_layout.byte_size, 208);
    assert_eq!(uniform_layout.members[0].offset, 0);
    assert_eq!(uniform_layout.members[1].offset, 96);
    assert_eq!(uniform_layout.members[6].offset, 176);

    let cluster_layout = reflect_struct_layout(name, MESHLET_CULL_HIZ_WGSL, "MeshletClusterGpu")
        .expect("reflect MeshletClusterGpu");
    assert_eq!(cluster_layout.byte_size, 48);
    assert_eq!(cluster_layout.members[0].offset, 0);
    assert_eq!(cluster_layout.members[4].offset, 16);
    assert_eq!(cluster_layout.members[8].offset, 32);

    println!(
        "SHADER={name} entry={expected_entry} bindings={} wgsl={}B spv={}w msl={}B digest={:#018x}",
        report.bindings.len(),
        report.wgsl_out_bytes,
        report.spirv_words,
        report.msl_out_bytes,
        report.digest
    );
}
