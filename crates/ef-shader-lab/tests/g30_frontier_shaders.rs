//! Integration validation suite for the three portable G30 frontier WGSL shaders.
//! Runs strict `naga 30.0.2` validation (`ValidationFlags::all()`, `Capabilities::empty()`),
//! multi-backend cross-compilation (WGSL, SPIR-V 1.0, MSL 2.1), deterministic digest checks,
//! and reflected bind-group/struct ABI verification.

use ef_shader_lab::{
    CompiledShaderArtifact, ShaderTargetBackend, cross_compile_wgsl, reflect_struct_layout,
    validate_and_reflect_wgsl,
};

const SPIRV_MAGIC: u32 = 0x0723_0203;

const LSS_HAIR_INTERSECT_WGSL: &str = include_str!("../assets/shaders/lss_hair_intersect.wgsl");
const DVSM_FAST_WEIGHT_EVAL_WGSL: &str =
    include_str!("../assets/shaders/dvsm_fast_weight_eval.wgsl");
const COOP_VEC_HOSIERY_MLP_WGSL: &str = include_str!("../assets/shaders/coop_vec_hosiery_mlp.wgsl");

fn assert_portable_roundtrip(name: &str, source: &str, expected_entry: &str) {
    assert!(
        !source.contains("enable "),
        "shader {name} must not declare non-portable WGSL enable extensions"
    );
    assert!(
        source.contains("@workgroup_size(8, 8, 1)"),
        "shader {name} must use @workgroup_size(8, 8, 1)"
    );

    let report = validate_and_reflect_wgsl(name, source)
        .unwrap_or_else(|err| panic!("shader {name} failed strict naga validation: {err}"));
    assert!(report.validation_ok);
    assert_eq!(report.shader_name, name);
    assert_eq!(report.entry_points, vec![expected_entry.to_string()]);
    assert!(report.wgsl_out_bytes > 0);
    assert!(report.spirv_words > 0);
    assert!(report.msl_out_bytes > 0);
    assert_ne!(report.digest, 0);

    // Deterministic digest check across repeated validation invocations.
    let second = validate_and_reflect_wgsl(name, source)
        .unwrap_or_else(|err| panic!("second validation of {name} failed: {err}"));
    assert_eq!(report, second);
    assert_eq!(report.digest, second.digest);

    // Cross-compile to SPIR-V 1.0 and verify magic header and word count.
    let spv = cross_compile_wgsl(name, source, ShaderTargetBackend::Spirv)
        .unwrap_or_else(|err| panic!("SPIR-V emission failed for {name}: {err}"));
    match spv {
        CompiledShaderArtifact::Spirv(words) => {
            assert_eq!(words.len(), report.spirv_words);
            assert_eq!(words.first().copied(), Some(SPIRV_MAGIC));
        }
        other => panic!("expected SPIR-V artifact for {name}, got {other:?}"),
    }

    // Cross-compile to MSL 2.1 and verify standard header presence.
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

    // Cross-compile to canonical WGSL and verify re-parse + re-reflection equivalence.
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

    println!(
        "SHADER={name} entry={expected_entry} bindings={} wgsl={}B spv={}w msl={}B digest={:#018x}",
        report.bindings.len(),
        report.wgsl_out_bytes,
        report.spirv_words,
        report.msl_out_bytes,
        report.digest
    );
}

#[test]
fn lss_hair_intersect_validates_and_reflects_bindings() {
    let name = "lss_hair_intersect.wgsl";
    assert_portable_roundtrip(name, LSS_HAIR_INTERSECT_WGSL, "cs_lss_intersect");

    let report = validate_and_reflect_wgsl(name, LSS_HAIR_INTERSECT_WGSL).expect("lss valid");
    assert_eq!(report.bindings.len(), 3);

    assert_eq!(report.bindings[0].group, 0);
    assert_eq!(report.bindings[0].binding, 0);
    assert_eq!(report.bindings[0].name, "uniforms");
    assert_eq!(report.bindings[0].resource_kind, "uniform");
    assert_eq!(report.bindings[0].struct_byte_size, Some(64));

    assert_eq!(report.bindings[1].group, 0);
    assert_eq!(report.bindings[1].binding, 1);
    assert_eq!(report.bindings[1].name, "segments");
    assert_eq!(report.bindings[1].resource_kind, "storage_read");

    assert_eq!(report.bindings[2].group, 0);
    assert_eq!(report.bindings[2].binding, 2);
    assert_eq!(report.bindings[2].name, "outputs");
    assert_eq!(report.bindings[2].resource_kind, "storage_read_write");

    let seg_layout = reflect_struct_layout(name, LSS_HAIR_INTERSECT_WGSL, "LssSegmentGpu")
        .expect("reflect LssSegmentGpu");
    assert_eq!(seg_layout.byte_size, 48);
    assert_eq!(seg_layout.members[0].offset, 0);
    assert_eq!(seg_layout.members[4].offset, 16);
    assert_eq!(seg_layout.members[8].offset, 32);

    let out_layout = reflect_struct_layout(name, LSS_HAIR_INTERSECT_WGSL, "LssHitOutput")
        .expect("reflect LssHitOutput");
    assert_eq!(out_layout.byte_size, 48);
}

#[test]
fn dvsm_fast_weight_eval_validates_with_zero_kv_cache() {
    let name = "dvsm_fast_weight_eval.wgsl";
    assert_portable_roundtrip(name, DVSM_FAST_WEIGHT_EVAL_WGSL, "cs_dvsm_eval");

    let report = validate_and_reflect_wgsl(name, DVSM_FAST_WEIGHT_EVAL_WGSL).expect("dvsm valid");
    assert_eq!(report.bindings.len(), 3);

    // Zero KV-cache buffer: only uniforms, read-only baked fast weights, and radiance output.
    for b in &report.bindings {
        let lower = b.name.to_ascii_lowercase();
        assert!(
            !lower.contains("kv") && !lower.contains("cache") && !lower.contains("history"),
            "DVSM shader must not bind any KV-cache/history buffer, found '{}'",
            b.name
        );
    }

    assert_eq!(report.bindings[0].group, 0);
    assert_eq!(report.bindings[0].binding, 0);
    assert_eq!(report.bindings[0].name, "uniforms");
    assert_eq!(report.bindings[0].resource_kind, "uniform");
    assert_eq!(report.bindings[0].struct_byte_size, Some(80));

    assert_eq!(report.bindings[1].group, 0);
    assert_eq!(report.bindings[1].binding, 1);
    assert_eq!(report.bindings[1].name, "fast_weights");
    assert_eq!(report.bindings[1].resource_kind, "storage_read");

    assert_eq!(report.bindings[2].group, 0);
    assert_eq!(report.bindings[2].binding, 2);
    assert_eq!(report.bindings[2].name, "outputs");
    assert_eq!(report.bindings[2].resource_kind, "storage_read_write");

    let out_layout = reflect_struct_layout(name, DVSM_FAST_WEIGHT_EVAL_WGSL, "DvsmRadianceSample")
        .expect("reflect DvsmRadianceSample");
    assert_eq!(out_layout.byte_size, 16);
}

#[test]
fn coop_vec_hosiery_mlp_validates_and_reflects_bindings() {
    let name = "coop_vec_hosiery_mlp.wgsl";
    assert_portable_roundtrip(name, COOP_VEC_HOSIERY_MLP_WGSL, "cs_coop_vec_hosiery");

    let report =
        validate_and_reflect_wgsl(name, COOP_VEC_HOSIERY_MLP_WGSL).expect("coop_vec valid");
    assert_eq!(report.bindings.len(), 4);

    assert_eq!(report.bindings[0].group, 0);
    assert_eq!(report.bindings[0].binding, 0);
    assert_eq!(report.bindings[0].name, "uniforms");
    assert_eq!(report.bindings[0].resource_kind, "uniform");
    assert_eq!(report.bindings[0].struct_byte_size, Some(64));

    assert_eq!(report.bindings[1].group, 0);
    assert_eq!(report.bindings[1].binding, 1);
    assert_eq!(report.bindings[1].name, "queries");
    assert_eq!(report.bindings[1].resource_kind, "storage_read");

    assert_eq!(report.bindings[2].group, 0);
    assert_eq!(report.bindings[2].binding, 2);
    assert_eq!(report.bindings[2].name, "weights");
    assert_eq!(report.bindings[2].resource_kind, "storage_read");

    assert_eq!(report.bindings[3].group, 0);
    assert_eq!(report.bindings[3].binding, 3);
    assert_eq!(report.bindings[3].name, "outputs");
    assert_eq!(report.bindings[3].resource_kind, "storage_read_write");

    let query_layout = reflect_struct_layout(name, COOP_VEC_HOSIERY_MLP_WGSL, "CoopVecQuery")
        .expect("reflect CoopVecQuery");
    assert_eq!(query_layout.byte_size, 32);

    let out_layout = reflect_struct_layout(name, COOP_VEC_HOSIERY_MLP_WGSL, "CoopVecBrdfOutput")
        .expect("reflect CoopVecBrdfOutput");
    assert_eq!(out_layout.byte_size, 16);
}

#[test]
fn g30_frontier_shaders_have_distinct_digests_and_entry_points() {
    let r_lss = validate_and_reflect_wgsl("lss_hair_intersect.wgsl", LSS_HAIR_INTERSECT_WGSL)
        .expect("lss valid");
    let r_dvsm =
        validate_and_reflect_wgsl("dvsm_fast_weight_eval.wgsl", DVSM_FAST_WEIGHT_EVAL_WGSL)
            .expect("dvsm valid");
    let r_coop = validate_and_reflect_wgsl("coop_vec_hosiery_mlp.wgsl", COOP_VEC_HOSIERY_MLP_WGSL)
        .expect("coop valid");

    assert_ne!(r_lss.digest, r_dvsm.digest);
    assert_ne!(r_lss.digest, r_coop.digest);
    assert_ne!(r_dvsm.digest, r_coop.digest);

    assert_ne!(r_lss.entry_points, r_dvsm.entry_points);
    assert_ne!(r_lss.entry_points, r_coop.entry_points);
    assert_ne!(r_dvsm.entry_points, r_coop.entry_points);
}
