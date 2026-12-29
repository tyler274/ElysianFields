//! G145.3 QA parity suite covering `ef-gpu-offscreen` and `ef-shader-lab`:
//! - Full Naga parse, portable validation, and WGSL/SPIR-V/MSL cross-compilation
//!   across every embedded shader catalog, compute shader, DLSS 5 shader, WESL
//!   permutation, and offscreen shader source.
//! - Negative Naga edge checks (empty/invalid syntax, duplicate bindings, and
//!   non-portable hardware extensions).
//! - `FrameStatGpu` / `SwarmFrameStatGpu` 48-byte, 16-byte-aligned ABI layout,
//!   little-endian round-trip, and `FrameStatRing` wrap-around chronological
//!   bulk read-back.
//! - Reflected WGSL struct layout alignment for `HosieryUniformBlock`,
//!   `UnifiedPathReservoir`, `SwarmParticleGpu`, `SwarmStepUniforms`, and
//!   `CompactUniforms`.
//! - CPU/GPU reference parity checks across Scene 5, Scene 15, and Scene 16
//!   (runs live on hardware GPU when available, or deterministic CPU fallback).
//! - Zero-leak `ef-gpu-arena-verifier` accounting including leak and double-free
//!   rejection.

#![forbid(unsafe_code)]

use ef_gpu_arena_verifier::ArenaError;
use ef_gpu_ecs_swarms::{
    FRAME_STAT_FLAG_CAPTURE_READY, FRAME_STAT_FLAG_COMPACTED, FRAME_STAT_GPU_ALIGN,
    FRAME_STAT_GPU_BYTES, FrameStatGpu, FrameStatRing, SWARM_FRAME_STAT_GPU_BYTES,
    SwarmFrameStatGpu, audit_swarm_arena_conservation,
};
use ef_gpu_offscreen::{
    COOP_VEC_HOSIERY_MLP_WGSL, GPU_ECS_PINGPONG_COMPACT_WGSL, GPU_ECS_SWARM_STEP_WGSL,
    HOSIERY_TRANSMISSION_PSR_WGSL, SCENE15_MAX_ABS_PARITY_TOL, SCENE16_MAX_ABS_PARITY_TOL,
    STAGING_ALIGNMENT_BYTES, SWARM_ENTITY_COUNT, UNIFORM_BUFFER_SIZE_BYTES, all_shader_sources,
    allocate_staging_arena, execute_scene15_cpu_fallback, execute_swarm_cpu_reference,
    run_gpu_offscreen_showcase, run_scene15_gpu_compute_proof, run_scene16_dlss5_neural_pt_proof,
};
use ef_shader_lab::{
    CompiledShaderArtifact, PATHTRACE_TABLETOP_SHADERS, ShaderLabError, ShaderTargetBackend,
    UNIFIED_PATH_RESERVOIR_BYTES, cross_compile_wgsl, reflect_struct_layout, validate_all_shaders,
    validate_all_wesl_permutations, validate_and_reflect_wgsl, validate_cloth_hair_compute_shaders,
    validate_dlss5_shaders, verify_hosiery_uniform_layout, verify_unified_path_reservoir_layout,
};

#[test]
fn all_embedded_wgsl_and_wesl_shaders_validate_under_naga() {
    let catalog = validate_all_shaders().expect("core 9-shader catalog validates");
    assert!(catalog.all_valid);
    assert_eq!(catalog.total_shaders, 9);
    assert!(catalog.hosiery_layout_matches_bridge);
    assert_eq!(catalog.hosiery_uniform_bytes, Some(48));

    let cloth_hair =
        validate_cloth_hair_compute_shaders().expect("cloth and hair compute shaders validate");
    assert_eq!(cloth_hair.len(), 2);
    assert!(cloth_hair.iter().all(|r| r.validation_ok));

    for (name, source) in PATHTRACE_TABLETOP_SHADERS {
        let rep = validate_and_reflect_wgsl(name, source).expect("pathtrace shader validates");
        assert!(rep.validation_ok, "{name}");
        assert!(rep.wgsl_out_bytes > 0 && rep.spirv_words > 0 && rep.msl_out_bytes > 0);
    }

    let dlss5 = validate_dlss5_shaders().expect("dlss5 neural pt shaders validate");
    assert!(dlss5.spirv_verified);
    assert!(dlss5.msl_verified);
    assert!(dlss5.wgsl_roundtrip_verified);
    assert_eq!(dlss5.radiance_uniform_bytes, 64);
    assert_eq!(dlss5.ray_recon_uniform_bytes, 64);

    let wesl = validate_all_wesl_permutations().expect("all 32 wesl permutations validate");
    assert!(wesl.all_valid);
    assert_eq!(wesl.total_modules, 6);
    assert_eq!(wesl.entry_modules, 4);
    assert_eq!(wesl.permutations_checked, 32);

    for (scene, src) in all_shader_sources() {
        let label = format!("offscreen_{}.wgsl", scene.display_name());
        let rep = validate_and_reflect_wgsl(&label, src).expect("offscreen shader validates");
        assert!(rep.validation_ok);
        let spv = cross_compile_wgsl(&label, src, ShaderTargetBackend::Spirv)
            .expect("offscreen spirv cross-compile");
        match spv {
            CompiledShaderArtifact::Spirv(words) => {
                assert_eq!(words.first().copied(), Some(0x0723_0203));
            }
            other => panic!("expected spirv artifact for {label}, got {other:?}"),
        }
    }

    for (label, src) in [
        ("gpu_ecs_swarm_step.wgsl", GPU_ECS_SWARM_STEP_WGSL),
        (
            "gpu_ecs_pingpong_compact.wgsl",
            GPU_ECS_PINGPONG_COMPACT_WGSL,
        ),
        ("coop_vec_hosiery_mlp.wgsl", COOP_VEC_HOSIERY_MLP_WGSL),
        (
            "hosiery_transmission_psr.wgsl",
            HOSIERY_TRANSMISSION_PSR_WGSL,
        ),
    ] {
        let rep = validate_and_reflect_wgsl(label, src).expect("scene5/6 shader validates");
        assert!(rep.validation_ok);
        assert!(!rep.entry_points.is_empty());
        assert!(!rep.bindings.is_empty());
    }
}

#[test]
fn naga_negative_edge_cases_fail_closed() {
    let syntax_err = validate_and_reflect_wgsl("bad_syntax.wgsl", "fn oops( -> f32 { return 0; }")
        .expect_err("malformed wgsl must fail parse");
    assert!(matches!(syntax_err, ShaderLabError::Parse { .. }));

    let dup_binding_src = r#"
@group(0) @binding(0) var<uniform> a: vec4<f32>;
@group(0) @binding(0) var<uniform> b: vec4<f32>;
@compute @workgroup_size(1)
fn main() {
    let _v = a + b;
}
"#;
    let dup_err = validate_and_reflect_wgsl("dup.wgsl", dup_binding_src)
        .expect_err("duplicate bindings must fail validation");
    assert!(matches!(
        dup_err,
        ShaderLabError::Validation { .. } | ShaderLabError::Parse { .. }
    ));

    let ext_src = r#"
enable wgpu_ray_query;
@compute @workgroup_size(1)
fn main() {
    var rq: ray_query;
}
"#;
    let ext_err = validate_and_reflect_wgsl("ext.wgsl", ext_src)
        .expect_err("non-portable hardware extension must be rejected");
    assert!(matches!(
        ext_err,
        ShaderLabError::Validation { .. } | ShaderLabError::Parse { .. }
    ));
}

#[test]
fn framestat_and_shader_uniform_abi_layouts_are_16_byte_aligned() {
    assert_eq!(FRAME_STAT_GPU_BYTES, 48);
    assert_eq!(FRAME_STAT_GPU_ALIGN, 16);
    assert_eq!(SWARM_FRAME_STAT_GPU_BYTES, 48);
    assert_eq!(core::mem::size_of::<FrameStatGpu>(), 48);
    assert_eq!(core::mem::size_of::<SwarmFrameStatGpu>(), 48);
    assert_eq!(core::mem::align_of::<SwarmFrameStatGpu>(), 16);
    assert_eq!(48 % 16, 0);

    let sample = FrameStatGpu {
        frame_index: 42,
        token_live: 896,
        vfx_live: 128,
        foil_live: 64,
        strand_live: 32,
        spawned_count: 1_024,
        reclaimed_count: 128,
        dispatched_groups: 14,
        skipped_dispatches: 2,
        cpu_overhead_bps: 175,
        sync_epoch: 7,
        flags: FRAME_STAT_FLAG_COMPACTED,
    };
    let encoded = sample.to_le_bytes();
    assert_eq!(encoded.len(), FRAME_STAT_GPU_BYTES);
    let decoded = FrameStatGpu::from_le_bytes(encoded);
    assert_eq!(decoded, sample);
    assert_eq!(decoded.total_live(), 1_120);

    let swarm_stat = SwarmFrameStatGpu::from(sample);
    assert_eq!(swarm_stat.to_le_bytes(), encoded);
    assert_eq!(SwarmFrameStatGpu::from_le_bytes(encoded), swarm_stat);

    // Verify chronological wrap-around bulk read-back across 5 pushes into a 3-slot ring.
    let mut ring = FrameStatRing::new(3).expect("ring creation");
    for idx in 0..5_u32 {
        let mut s = sample;
        s.frame_index = idx;
        ring.push(s);
    }
    assert_eq!(ring.len(), 3);
    assert_eq!(ring.total_written(), 5);
    assert_eq!(ring.byte_len(), 3 * FRAME_STAT_GPU_BYTES);
    let readback = ring.bulk_readback_at_capture();
    assert_eq!(ring.bulk_readback_calls(), 1);
    let frame_indices: Vec<u32> = readback.iter().map(|r| r.frame_index).collect();
    assert_eq!(frame_indices, vec![2, 3, 4]);
    assert!(
        readback
            .iter()
            .all(|r| (r.flags & FRAME_STAT_FLAG_CAPTURE_READY) != 0)
    );

    // Verify Naga-reflected uniform/storage struct spans and 16-byte alignment.
    assert_eq!(verify_hosiery_uniform_layout().expect("hosiery abi"), 48);
    assert_eq!(
        verify_unified_path_reservoir_layout().expect("reservoir abi"),
        UNIFIED_PATH_RESERVOIR_BYTES
    );

    let step_u = reflect_struct_layout(
        "gpu_ecs_swarm_step.wgsl",
        GPU_ECS_SWARM_STEP_WGSL,
        "SwarmStepUniforms",
    )
    .expect("reflect SwarmStepUniforms");
    assert_eq!(step_u.byte_size, 64);
    assert_eq!(step_u.byte_size % 16, 0);

    let particle = reflect_struct_layout(
        "gpu_ecs_swarm_step.wgsl",
        GPU_ECS_SWARM_STEP_WGSL,
        "SwarmParticleGpu",
    )
    .expect("reflect SwarmParticleGpu");
    assert_eq!(particle.byte_size, 48);
    assert_eq!(particle.byte_size % 16, 0);

    let compact_u = reflect_struct_layout(
        "gpu_ecs_pingpong_compact.wgsl",
        GPU_ECS_PINGPONG_COMPACT_WGSL,
        "CompactUniforms",
    )
    .expect("reflect CompactUniforms");
    assert_eq!(compact_u.byte_size, 32);
    assert_eq!(compact_u.byte_size % 16, 0);
}

#[test]
fn cpu_gpu_parity_and_arena_zero_leak_contracts_hold() {
    let suite = run_gpu_offscreen_showcase();
    assert!(suite.all_passed);
    assert_eq!(suite.total_arena_live_bytes_after_free, 0);
    assert_eq!(suite.results.len(), 4);
    for res in &suite.results {
        assert!(res.golden_passed);
        assert_eq!(res.arena_live_bytes_after_free, 0);
        assert!(res.psnr_db.is_finite());
        assert!(res.ssim.is_finite());
    }

    let s5_gpu = suite
        .swarm_compute_scene
        .as_ref()
        .expect("scene 5 swarm result present");
    let s5_cpu = execute_swarm_cpu_reference(SWARM_ENTITY_COUNT).expect("scene 5 cpu ref");
    assert_eq!(s5_gpu.entity_count, s5_cpu.entity_count);
    assert_eq!(s5_gpu.initial_live_count, s5_cpu.initial_live_count);
    assert_eq!(s5_gpu.compacted_live_count, s5_cpu.compacted_live_count);
    assert_eq!(s5_gpu.reclaimed_count, s5_cpu.reclaimed_count);
    assert_eq!(s5_gpu.staged_deletions, s5_cpu.staged_deletions);
    assert_eq!(s5_gpu.boundary_clamps, s5_cpu.boundary_clamps);
    assert_eq!(s5_gpu.next_dispatch_groups_x, s5_cpu.next_dispatch_groups_x);
    assert_eq!(s5_gpu.next_draw_instances, s5_cpu.next_draw_instances);
    assert_eq!(s5_gpu.frame_stat_bytes, FRAME_STAT_GPU_BYTES);
    assert_eq!(s5_gpu.non_finite_value_count, 0);
    assert_eq!(s5_gpu.leaked_bytes, 0);

    let s15_gpu = run_scene15_gpu_compute_proof().expect("scene 15 proof");
    let s15_cpu = execute_scene15_cpu_fallback().expect("scene 15 cpu fallback");
    assert!(s15_gpu.passed);
    assert_eq!(s15_gpu.leaked_bytes, 0);
    assert_eq!(s15_gpu.rain_counters[..3], s15_cpu.rain_counters[..3]);
    assert!(s15_gpu.rain_counters[3] > 0);
    if s15_gpu.backend_kind == s15_cpu.backend_kind {
        assert_eq!(s15_gpu.rain_counters[3], s15_cpu.rain_counters[3]);
    }
    assert_eq!(s15_gpu.acoustic_total_hits, s15_cpu.acoustic_total_hits);
    assert_eq!(s15_gpu.wetness_counters, s15_cpu.wetness_counters);
    assert_eq!(s15_gpu.token_counters, s15_cpu.token_counters);
    for kernel in &s15_gpu.kernels {
        assert!(kernel.passed, "{}", kernel.kernel_name);
        assert!(kernel.counters_exact_match, "{}", kernel.kernel_name);
        assert_eq!(kernel.nan_count, 0, "{}", kernel.kernel_name);
        assert_eq!(kernel.inf_count, 0, "{}", kernel.kernel_name);
        assert_eq!(kernel.leaked_bytes, 0, "{}", kernel.kernel_name);
        assert!(
            kernel.max_abs_parity_err <= SCENE15_MAX_ABS_PARITY_TOL,
            "{}: {}",
            kernel.kernel_name,
            kernel.max_abs_parity_err
        );
    }

    let s16 = run_scene16_dlss5_neural_pt_proof().expect("scene 16 proof");
    assert!(s16.passed);
    assert_eq!(s16.nan_count, 0);
    assert_eq!(s16.inf_count, 0);
    assert_eq!(s16.leaked_bytes, 0);
    assert_eq!(s16.semantic_classes.len(), 8);
    assert!(s16.max_abs_parity_err <= SCENE16_MAX_ABS_PARITY_TOL);

    let audit = audit_swarm_arena_conservation(49_152, 8_192, 64, 16)
        .expect("swarm arena conservation audit");
    assert!(audit.conservation_verified);
    assert_eq!(audit.end_live_bytes, 0);
    assert_eq!(audit.leaked_bytes, 0);
    assert_eq!(audit.total_allocs, audit.total_frees);

    // Deliberate transient leak and double-free must both fail closed.
    let mut arena = allocate_staging_arena(4_096).expect("staging arena");
    arena.begin_frame().expect("begin frame");
    let handle = arena
        .alloc(UNIFORM_BUFFER_SIZE_BYTES, STAGING_ALIGNMENT_BYTES, true)
        .expect("alloc uniform");
    assert!(matches!(
        arena.end_frame(),
        Err(ArenaError::TransientLeakDetected {
            live_transient_count: 1,
            ..
        })
    ));
    arena.free(handle).expect("first free");
    assert!(arena.free(handle).is_err());
    arena.end_frame().expect("clean end frame");
    assert_eq!(arena.live_bytes(), 0);
}
