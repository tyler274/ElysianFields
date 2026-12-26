//! Integration validation suite for the two portable G33 GPU-resident sub-ECS compute shaders.
//! Runs strict `naga 30.0.2` validation (`ValidationFlags::all()`, `Capabilities::empty()`),
//! multi-backend cross-compilation (WGSL, SPIR-V 1.0, MSL 2.1), deterministic digest checks,
//! and reflected bind-group/struct ABI verification.

use ef_shader_lab::{
    CompiledShaderArtifact, ShaderTargetBackend, cross_compile_wgsl, reflect_struct_layout,
    validate_and_reflect_wgsl,
};

const SPIRV_MAGIC: u32 = 0x0723_0203;
const GPU_ECS_SWARM_STEP_WGSL: &str = include_str!("../assets/shaders/gpu_ecs_swarm_step.wgsl");
const GPU_ECS_PINGPONG_COMPACT_WGSL: &str =
    include_str!("../assets/shaders/gpu_ecs_pingpong_compact.wgsl");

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

    let repeat = validate_and_reflect_wgsl(name, source)
        .unwrap_or_else(|err| panic!("repeat validation failed for {name}: {err}"));
    assert_eq!(report, repeat);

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
fn gpu_ecs_swarm_step_validates_and_reflects_abi() {
    let name = "gpu_ecs_swarm_step.wgsl";
    assert_portable_roundtrip(name, GPU_ECS_SWARM_STEP_WGSL, "cs_gpu_ecs_swarm_step");

    let report = validate_and_reflect_wgsl(name, GPU_ECS_SWARM_STEP_WGSL).expect("step valid");
    assert_eq!(report.bindings.len(), 3);

    assert_eq!(report.bindings[0].group, 0);
    assert_eq!(report.bindings[0].binding, 0);
    assert_eq!(report.bindings[0].name, "uniforms");
    assert_eq!(report.bindings[0].resource_kind, "uniform");
    assert_eq!(report.bindings[0].struct_byte_size, Some(64));

    assert_eq!(report.bindings[1].group, 0);
    assert_eq!(report.bindings[1].binding, 1);
    assert_eq!(report.bindings[1].name, "particles");
    assert_eq!(report.bindings[1].resource_kind, "storage_read_write");

    assert_eq!(report.bindings[2].group, 0);
    assert_eq!(report.bindings[2].binding, 2);
    assert_eq!(report.bindings[2].name, "step_counters");
    assert_eq!(report.bindings[2].resource_kind, "storage_read_write");

    let uniforms = reflect_struct_layout(name, GPU_ECS_SWARM_STEP_WGSL, "SwarmStepUniforms")
        .expect("reflect SwarmStepUniforms");
    assert_eq!(uniforms.byte_size, 64);
    assert_eq!(uniforms.members[0].offset, 0);
    assert_eq!(uniforms.members[8].offset, 32);
    assert_eq!(uniforms.members[12].offset, 48);

    let particle = reflect_struct_layout(name, GPU_ECS_SWARM_STEP_WGSL, "SwarmParticleGpu")
        .expect("reflect SwarmParticleGpu");
    assert_eq!(particle.byte_size, 48);
    assert_eq!(particle.members[0].offset, 0);
    assert_eq!(particle.members[1].offset, 16);
    assert_eq!(particle.members[2].offset, 32);
    assert_eq!(particle.members[3].offset, 36);
    assert_eq!(particle.members[4].offset, 40);
    assert_eq!(particle.members[5].offset, 44);
}

#[test]
fn gpu_ecs_pingpong_compact_validates_and_reflects_abi() {
    let name = "gpu_ecs_pingpong_compact.wgsl";
    assert_portable_roundtrip(
        name,
        GPU_ECS_PINGPONG_COMPACT_WGSL,
        "cs_gpu_ecs_pingpong_compact",
    );

    let report =
        validate_and_reflect_wgsl(name, GPU_ECS_PINGPONG_COMPACT_WGSL).expect("compact valid");
    assert_eq!(report.bindings.len(), 6);

    assert_eq!(report.bindings[0].group, 0);
    assert_eq!(report.bindings[0].binding, 0);
    assert_eq!(report.bindings[0].name, "uniforms");
    assert_eq!(report.bindings[0].resource_kind, "uniform");
    assert_eq!(report.bindings[0].struct_byte_size, Some(32));

    assert_eq!(report.bindings[1].group, 0);
    assert_eq!(report.bindings[1].binding, 1);
    assert_eq!(report.bindings[1].name, "read_soa");
    assert_eq!(report.bindings[1].resource_kind, "storage_read");

    assert_eq!(report.bindings[2].group, 0);
    assert_eq!(report.bindings[2].binding, 2);
    assert_eq!(report.bindings[2].name, "write_soa");
    assert_eq!(report.bindings[2].resource_kind, "storage_read_write");

    assert_eq!(report.bindings[3].group, 0);
    assert_eq!(report.bindings[3].binding, 3);
    assert_eq!(report.bindings[3].name, "entity_table_row");
    assert_eq!(report.bindings[3].resource_kind, "storage_read_write");

    assert_eq!(report.bindings[4].group, 0);
    assert_eq!(report.bindings[4].binding, 4);
    assert_eq!(report.bindings[4].name, "entity_alive");
    assert_eq!(report.bindings[4].resource_kind, "storage_read_write");

    assert_eq!(report.bindings[5].group, 0);
    assert_eq!(report.bindings[5].binding, 5);
    assert_eq!(report.bindings[5].name, "compact_args");
    assert_eq!(report.bindings[5].resource_kind, "storage_read_write");

    let uniforms = reflect_struct_layout(name, GPU_ECS_PINGPONG_COMPACT_WGSL, "CompactUniforms")
        .expect("reflect CompactUniforms");
    assert_eq!(uniforms.byte_size, 32);
    assert_eq!(uniforms.members[0].offset, 0);
    assert_eq!(uniforms.members[4].offset, 16);

    let particle = reflect_struct_layout(name, GPU_ECS_PINGPONG_COMPACT_WGSL, "SwarmParticleGpu")
        .expect("reflect SwarmParticleGpu");
    assert_eq!(particle.byte_size, 48);
    assert_eq!(particle.members[2].offset, 32);
    assert_eq!(particle.members[5].offset, 44);
}

#[test]
fn g33_gpu_ecs_shaders_share_particle_abi_and_have_distinct_digests() {
    let r_step = validate_and_reflect_wgsl("gpu_ecs_swarm_step.wgsl", GPU_ECS_SWARM_STEP_WGSL)
        .expect("step valid");
    let r_compact = validate_and_reflect_wgsl(
        "gpu_ecs_pingpong_compact.wgsl",
        GPU_ECS_PINGPONG_COMPACT_WGSL,
    )
    .expect("compact valid");

    assert_ne!(r_step.digest, r_compact.digest);
    assert_ne!(r_step.entry_points, r_compact.entry_points);

    let p_step = reflect_struct_layout(
        "gpu_ecs_swarm_step.wgsl",
        GPU_ECS_SWARM_STEP_WGSL,
        "SwarmParticleGpu",
    )
    .expect("step particle layout");
    let p_compact = reflect_struct_layout(
        "gpu_ecs_pingpong_compact.wgsl",
        GPU_ECS_PINGPONG_COMPACT_WGSL,
        "SwarmParticleGpu",
    )
    .expect("compact particle layout");
    assert_eq!(p_step, p_compact);
}
