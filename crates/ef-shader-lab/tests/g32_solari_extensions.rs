//! Integration validation suite for the three portable G32 Solari complementary extension
//! WGSL compute shaders. Runs strict `naga 30.0.2` validation (`ValidationFlags::all()`,
//! `Capabilities::empty()`), multi-backend cross-compilation (WGSL, SPIR-V 1.0, MSL 2.1),
//! deterministic digest checks, and reflected bind-group/struct ABI verification.

use ef_shader_lab::{
    CompiledShaderArtifact, ShaderTargetBackend, cross_compile_wgsl, reflect_struct_layout,
    validate_and_reflect_wgsl,
};

const SPIRV_MAGIC: u32 = 0x0723_0203;

const ENVMAP_CDF_NEE_WGSL: &str = include_str!("../assets/shaders/envmap_cdf_nee.wgsl");
const HOSIERY_TRANSMISSION_PSR_WGSL: &str =
    include_str!("../assets/shaders/hosiery_transmission_psr.wgsl");
const VRPT_LIGHT_CLUSTER_GUIDE_WGSL: &str =
    include_str!("../assets/shaders/vrpt_light_cluster_guide.wgsl");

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
fn envmap_cdf_nee_validates_and_reflects_abi() {
    let name = "envmap_cdf_nee.wgsl";
    assert_portable_roundtrip(name, ENVMAP_CDF_NEE_WGSL, "cs_envmap_cdf_nee");
    assert!(ENVMAP_CDF_NEE_WGSL.contains("binary_search_marginal"));
    assert!(ENVMAP_CDF_NEE_WGSL.contains("binary_search_conditional"));
    assert!(ENVMAP_CDF_NEE_WGSL.contains("MIN_SOLID_ANGLE_JACOBIAN"));

    let report = validate_and_reflect_wgsl(name, ENVMAP_CDF_NEE_WGSL).expect("envmap cdf valid");
    assert_eq!(report.bindings.len(), 5);

    assert_eq!(report.bindings[0].group, 0);
    assert_eq!(report.bindings[0].binding, 0);
    assert_eq!(report.bindings[0].name, "uniforms");
    assert_eq!(report.bindings[0].resource_kind, "uniform");
    assert_eq!(report.bindings[0].struct_byte_size, Some(64));

    assert_eq!(report.bindings[1].group, 0);
    assert_eq!(report.bindings[1].binding, 1);
    assert_eq!(report.bindings[1].name, "marginal_cdf");
    assert_eq!(report.bindings[1].resource_kind, "storage_read");

    assert_eq!(report.bindings[2].group, 0);
    assert_eq!(report.bindings[2].binding, 2);
    assert_eq!(report.bindings[2].name, "conditional_cdf");
    assert_eq!(report.bindings[2].resource_kind, "storage_read");

    assert_eq!(report.bindings[3].group, 0);
    assert_eq!(report.bindings[3].binding, 3);
    assert_eq!(report.bindings[3].name, "env_radiance");
    assert_eq!(report.bindings[3].resource_kind, "storage_read");

    assert_eq!(report.bindings[4].group, 0);
    assert_eq!(report.bindings[4].binding, 4);
    assert_eq!(report.bindings[4].name, "outputs");
    assert_eq!(report.bindings[4].resource_kind, "storage_read_write");

    let uniform_layout = reflect_struct_layout(name, ENVMAP_CDF_NEE_WGSL, "EnvMapNeeUniforms")
        .expect("reflect EnvMapNeeUniforms");
    assert_eq!(uniform_layout.byte_size, 64);
    assert_eq!(uniform_layout.members[0].offset, 0);
    assert_eq!(uniform_layout.members[8].offset, 32);
    assert_eq!(uniform_layout.members[12].offset, 48);

    let out_layout = reflect_struct_layout(name, ENVMAP_CDF_NEE_WGSL, "EnvMapNeeSample")
        .expect("reflect EnvMapNeeSample");
    assert_eq!(out_layout.byte_size, 32);
    assert_eq!(out_layout.members[3].offset, 12);
    assert_eq!(out_layout.members[4].offset, 16);
}

#[test]
fn hosiery_transmission_psr_validates_and_reflects_abi() {
    let name = "hosiery_transmission_psr.wgsl";
    assert_portable_roundtrip(
        name,
        HOSIERY_TRANSMISSION_PSR_WGSL,
        "cs_hosiery_transmission_psr",
    );
    assert!(HOSIERY_TRANSMISSION_PSR_WGSL.contains("specular_lobe_sampling_probability"));
    assert!(HOSIERY_TRANSMISSION_PSR_WGSL.contains("mix(0.5, energy_prob, r)"));
    assert!(HOSIERY_TRANSMISSION_PSR_WGSL.contains("max(energy_prob, boosted)"));
    assert!(HOSIERY_TRANSMISSION_PSR_WGSL.contains("non_spec_motion_x"));
    assert!(HOSIERY_TRANSMISSION_PSR_WGSL.contains("packed_rmt_mask"));

    let report = validate_and_reflect_wgsl(name, HOSIERY_TRANSMISSION_PSR_WGSL)
        .expect("hosiery transmission psr valid");
    assert_eq!(report.bindings.len(), 3);

    assert_eq!(report.bindings[0].group, 0);
    assert_eq!(report.bindings[0].binding, 0);
    assert_eq!(report.bindings[0].name, "uniforms");
    assert_eq!(report.bindings[0].resource_kind, "uniform");
    assert_eq!(report.bindings[0].struct_byte_size, Some(64));

    assert_eq!(report.bindings[1].group, 0);
    assert_eq!(report.bindings[1].binding, 1);
    assert_eq!(report.bindings[1].name, "surfaces");
    assert_eq!(report.bindings[1].resource_kind, "storage_read");

    assert_eq!(report.bindings[2].group, 0);
    assert_eq!(report.bindings[2].binding, 2);
    assert_eq!(report.bindings[2].name, "guides");
    assert_eq!(report.bindings[2].resource_kind, "storage_read_write");

    let uniform_layout =
        reflect_struct_layout(name, HOSIERY_TRANSMISSION_PSR_WGSL, "PsrPackUniforms")
            .expect("reflect PsrPackUniforms");
    assert_eq!(uniform_layout.byte_size, 64);

    let in_layout = reflect_struct_layout(name, HOSIERY_TRANSMISSION_PSR_WGSL, "PsrSurfaceInput")
        .expect("reflect PsrSurfaceInput");
    assert_eq!(in_layout.byte_size, 64);
    assert_eq!(in_layout.members[8].offset, 32);
    assert_eq!(in_layout.members[14].offset, 56);

    let out_layout = reflect_struct_layout(name, HOSIERY_TRANSMISSION_PSR_WGSL, "PsrGuideOutput")
        .expect("reflect PsrGuideOutput");
    assert_eq!(out_layout.byte_size, 48);
    assert_eq!(out_layout.members[3].offset, 12);
    assert_eq!(out_layout.members[5].offset, 20);
    assert_eq!(out_layout.members[9].offset, 36);
}

#[test]
fn vrpt_light_cluster_guide_validates_and_reflects_abi() {
    let name = "vrpt_light_cluster_guide.wgsl";
    assert_portable_roundtrip(
        name,
        VRPT_LIGHT_CLUSTER_GUIDE_WGSL,
        "cs_vrpt_light_cluster_guide",
    );
    assert!(VRPT_LIGHT_CLUSTER_GUIDE_WGSL.contains("reserve_extra_rays"));
    assert!(VRPT_LIGHT_CLUSTER_GUIDE_WGSL.contains("cluster_weight_for_tile"));
    assert!(VRPT_LIGHT_CLUSTER_GUIDE_WGSL.contains("clamp(1u + granted_extra, 1u, safe_max_rpp)"));

    let report = validate_and_reflect_wgsl(name, VRPT_LIGHT_CLUSTER_GUIDE_WGSL)
        .expect("vrpt light cluster guide valid");
    assert_eq!(report.bindings.len(), 5);

    assert_eq!(report.bindings[0].group, 0);
    assert_eq!(report.bindings[0].binding, 0);
    assert_eq!(report.bindings[0].name, "uniforms");
    assert_eq!(report.bindings[0].resource_kind, "uniform");
    assert_eq!(report.bindings[0].struct_byte_size, Some(64));

    assert_eq!(report.bindings[1].group, 0);
    assert_eq!(report.bindings[1].binding, 1);
    assert_eq!(report.bindings[1].name, "tile_metrics");
    assert_eq!(report.bindings[1].resource_kind, "storage_read");

    assert_eq!(report.bindings[2].group, 0);
    assert_eq!(report.bindings[2].binding, 2);
    assert_eq!(report.bindings[2].name, "light_clusters");
    assert_eq!(report.bindings[2].resource_kind, "storage_read");

    assert_eq!(report.bindings[3].group, 0);
    assert_eq!(report.bindings[3].binding, 3);
    assert_eq!(report.bindings[3].name, "outputs");
    assert_eq!(report.bindings[3].resource_kind, "storage_read_write");

    assert_eq!(report.bindings[4].group, 0);
    assert_eq!(report.bindings[4].binding, 4);
    assert_eq!(report.bindings[4].name, "budget_counter");
    assert_eq!(report.bindings[4].resource_kind, "storage_read_write");

    let uniform_layout =
        reflect_struct_layout(name, VRPT_LIGHT_CLUSTER_GUIDE_WGSL, "VrptGuideUniforms")
            .expect("reflect VrptGuideUniforms");
    assert_eq!(uniform_layout.byte_size, 64);

    let metric_layout =
        reflect_struct_layout(name, VRPT_LIGHT_CLUSTER_GUIDE_WGSL, "VrptTileMetric")
            .expect("reflect VrptTileMetric");
    assert_eq!(metric_layout.byte_size, 32);

    let cluster_layout =
        reflect_struct_layout(name, VRPT_LIGHT_CLUSTER_GUIDE_WGSL, "LightClusterGuide")
            .expect("reflect LightClusterGuide");
    assert_eq!(cluster_layout.byte_size, 32);

    let out_layout =
        reflect_struct_layout(name, VRPT_LIGHT_CLUSTER_GUIDE_WGSL, "VrptTileAllocation")
            .expect("reflect VrptTileAllocation");
    assert_eq!(out_layout.byte_size, 32);
    assert_eq!(out_layout.members[0].offset, 0);
    assert_eq!(out_layout.members[2].offset, 8);
    assert_eq!(out_layout.members[6].offset, 24);
}

#[test]
fn g32_solari_extension_shaders_have_distinct_digests_and_entry_points() {
    let r_env = validate_and_reflect_wgsl("envmap_cdf_nee.wgsl", ENVMAP_CDF_NEE_WGSL)
        .expect("envmap cdf valid");
    let r_psr = validate_and_reflect_wgsl(
        "hosiery_transmission_psr.wgsl",
        HOSIERY_TRANSMISSION_PSR_WGSL,
    )
    .expect("hosiery psr valid");
    let r_vrpt = validate_and_reflect_wgsl(
        "vrpt_light_cluster_guide.wgsl",
        VRPT_LIGHT_CLUSTER_GUIDE_WGSL,
    )
    .expect("vrpt guide valid");

    assert_ne!(r_env.digest, r_psr.digest);
    assert_ne!(r_env.digest, r_vrpt.digest);
    assert_ne!(r_psr.digest, r_vrpt.digest);

    assert_ne!(r_env.entry_points, r_psr.entry_points);
    assert_ne!(r_env.entry_points, r_vrpt.entry_points);
    assert_ne!(r_psr.entry_points, r_vrpt.entry_points);
}
