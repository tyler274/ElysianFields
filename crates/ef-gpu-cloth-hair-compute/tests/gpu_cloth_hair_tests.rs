//! Integration tests for `ef-gpu-cloth-hair-compute` (RTX 4090 Scenes 7 and 8).

use ef_gpu_cloth_hair_compute::{
    CLOTH_ENTRY_POINT, CLOTH_GRID_HEIGHT, CLOTH_GRID_WIDTH, CLOTH_SHADER_NAME, GpuClothHairReport,
    HAIR_ENTRY_POINT, HAIR_NODES_PER_STRAND, HAIR_SHADER_NAME, HAIR_STRAND_COUNT,
    LSS_HAIR_STRAND_STEP_WGSL, SCENE7_FRAME_COUNT, SCENE8_FRAME_COUNT, XPBD_CLOTH_SOLVE_WGSL,
    build_canonical_cloth_scene, build_canonical_hair_scene, run_gpu_cloth_hair_showcase,
    run_gpu_cloth_hair_showcase_json, run_scene7_cpu_fallback, run_scene8_cpu_fallback,
    verify_cloth_shader_abi, verify_hair_shader_abi,
};
use ef_shader_lab::{ShaderTargetBackend, cross_compile_wgsl, validate_and_reflect_wgsl};

const SPIRV_MAGIC: u32 = 0x0723_0203;

#[test]
fn both_compute_shaders_validate_and_cross_compile_in_naga() {
    for (name, src, entry, expected_bindings) in [
        (
            CLOTH_SHADER_NAME,
            XPBD_CLOTH_SOLVE_WGSL,
            CLOTH_ENTRY_POINT,
            4,
        ),
        (
            HAIR_SHADER_NAME,
            LSS_HAIR_STRAND_STEP_WGSL,
            HAIR_ENTRY_POINT,
            3,
        ),
    ] {
        assert!(!src.contains("enable "), "{name} must be extension-free");
        let report = validate_and_reflect_wgsl(name, src)
            .unwrap_or_else(|e| panic!("{name} failed naga validation: {e}"));
        assert!(report.validation_ok);
        assert_eq!(report.entry_points, vec![entry.to_owned()]);
        assert_eq!(report.bindings.len(), expected_bindings);

        let spv = cross_compile_wgsl(name, src, ShaderTargetBackend::Spirv)
            .expect("SPIR-V emission must succeed");
        match spv {
            ef_shader_lab::CompiledShaderArtifact::Spirv(words) => {
                assert_eq!(words.first().copied(), Some(SPIRV_MAGIC));
            }
            other => panic!("expected SPIR-V, got {other:?}"),
        }
        let msl = cross_compile_wgsl(name, src, ShaderTargetBackend::Msl)
            .expect("MSL emission must succeed");
        match msl {
            ef_shader_lab::CompiledShaderArtifact::Msl(text) => {
                assert!(text.contains("metal_stdlib"));
                assert!(text.contains(entry));
            }
            other => panic!("expected MSL, got {other:?}"),
        }
    }
    verify_cloth_shader_abi().expect("cloth shader ABI must match host mirrors");
    verify_hair_shader_abi().expect("hair shader ABI must match host mirrors");
}

#[test]
fn canonical_scenes_build_valid_ef_cloth_hair_sim_geometry() {
    let (panel, cloth_cap) = build_canonical_cloth_scene().expect("cloth scene valid");
    assert_eq!(
        panel.vertices.len(),
        (CLOTH_GRID_WIDTH * CLOTH_GRID_HEIGHT) as usize
    );
    assert!(!panel.edges.is_empty());
    assert!(!panel.triangles.is_empty());
    assert!(cloth_cap.validate().is_ok());

    let (strands, scalp_cap) = build_canonical_hair_scene().expect("hair scene valid");
    assert_eq!(strands.len(), HAIR_STRAND_COUNT as usize);
    for s in &strands {
        assert_eq!(s.nodes.len(), HAIR_NODES_PER_STRAND as usize);
        assert_eq!(s.nodes[0].inv_mass, 0.0);
    }
    assert!(scalp_cap.validate().is_ok());
}

#[test]
fn cpu_fallback_scene7_and_scene8_pass_all_invariants() {
    let s7 = run_scene7_cpu_fallback(SCENE7_FRAME_COUNT).expect("scene7 cpu fallback");
    assert!(s7.passed, "scene7 cpu failed: {s7:?}");
    assert_eq!(s7.vertex_count, 256);
    assert_eq!(s7.frame_count, SCENE7_FRAME_COUNT);
    assert_eq!(s7.non_finite_count, 0);
    assert_eq!(s7.leaked_bytes, 0);
    assert_eq!(s7.pinned_vertex_drift, 0.0);
    assert!(s7.min_capsule_clearance >= -1.0e-3);

    let s8 = run_scene8_cpu_fallback(SCENE8_FRAME_COUNT).expect("scene8 cpu fallback");
    assert!(s8.passed, "scene8 cpu failed: {s8:?}");
    assert_eq!(s8.strand_count, 32);
    assert_eq!(s8.nodes_per_strand, 8);
    assert_eq!(s8.total_nodes, 256);
    assert_eq!(s8.frame_count, SCENE8_FRAME_COUNT);
    assert_eq!(s8.non_finite_count, 0);
    assert_eq!(s8.leaked_bytes, 0);
    assert_eq!(s8.pinned_root_drift, 0.0);
    assert!(s8.min_scalp_clearance >= -1.0e-3);
    assert!(s8.max_tangent_norm_err <= 1.0e-3);
}

#[test]
fn live_gpu_showcase_runs_scene7_and_scene8_with_zero_nan_and_zero_leaks() {
    let report = run_gpu_cloth_hair_showcase();
    println!(
        "BACKEND={} ADAPTER={} DRIVER={} SKIPPED={} DIGEST={:#018x}",
        report.backend_kind.label(),
        report.adapter_name,
        report.driver_info,
        report.skipped_no_adapter,
        report.report_digest
    );
    println!(
        "SCENE7: verts={} frames={} parity={:.6} max_err={:.6} mean_err={:.6} pin_drift={:.6} clearance={:.6} psnr={:.2} ssim={:.4} nan={} leak={} pass={}",
        report.scene7_cloth.vertex_count,
        report.scene7_cloth.frame_count,
        report.scene7_cloth.max_cpu_parity_err,
        report.scene7_cloth.max_constraint_error,
        report.scene7_cloth.mean_constraint_error,
        report.scene7_cloth.pinned_vertex_drift,
        report.scene7_cloth.min_capsule_clearance,
        report.scene7_cloth.diff_frame_psnr_db,
        report.scene7_cloth.diff_frame_ssim,
        report.scene7_cloth.non_finite_count,
        report.scene7_cloth.leaked_bytes,
        report.scene7_cloth.passed,
    );
    println!(
        "SCENE8: strands={}x{} frames={} parity={:.6} max_len_err={:.6} mean_len_err={:.6} scalp_clr={:.6} tan_err={:.6} root_drift={:.6} psnr={:.2} ssim={:.4} nan={} leak={} pass={}",
        report.scene8_hair.strand_count,
        report.scene8_hair.nodes_per_strand,
        report.scene8_hair.frame_count,
        report.scene8_hair.max_cpu_parity_err,
        report.scene8_hair.max_segment_length_error,
        report.scene8_hair.mean_segment_length_error,
        report.scene8_hair.min_scalp_clearance,
        report.scene8_hair.max_tangent_norm_err,
        report.scene8_hair.pinned_root_drift,
        report.scene8_hair.diff_frame_psnr_db,
        report.scene8_hair.diff_frame_ssim,
        report.scene8_hair.non_finite_count,
        report.scene8_hair.leaked_bytes,
        report.scene8_hair.passed,
    );

    assert!(report.all_passed, "showcase report failed: {report:?}");
    assert_eq!(report.shaders.len(), 2);
    assert_eq!(report.total_non_finite_count, 0);
    assert_eq!(report.total_leaked_bytes, 0);
    assert_ne!(report.report_digest, 0);
    assert!(report.scene7_cloth.passed);
    assert!(report.scene8_hair.passed);
    assert_eq!(report.scene7_cloth.leaked_bytes, 0);
    assert_eq!(report.scene8_hair.leaked_bytes, 0);
    assert_eq!(report.scene7_cloth.non_finite_count, 0);
    assert_eq!(report.scene8_hair.non_finite_count, 0);
}

#[test]
fn showcase_json_roundtrips_cleanly_and_is_deterministic() {
    let json_a = run_gpu_cloth_hair_showcase_json().expect("showcase json A");
    let json_b = run_gpu_cloth_hair_showcase_json().expect("showcase json B");
    let a: GpuClothHairReport = serde_json::from_str(&json_a).expect("parse A");
    let b: GpuClothHairReport = serde_json::from_str(&json_b).expect("parse B");
    assert_eq!(a.report_digest, b.report_digest);
    assert_eq!(a.scene7_cloth.digest, b.scene7_cloth.digest);
    assert_eq!(a.scene8_hair.digest, b.scene8_hair.digest);
    assert!(a.all_passed);
}
