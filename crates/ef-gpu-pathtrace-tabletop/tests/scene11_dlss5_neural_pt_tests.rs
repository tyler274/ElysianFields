//! Live RTX 4090 / `wgpu 30.0.2` integration tests for Scene 11 DLSS 5
//! 3D-guided neural path tracing (Pass 1 radiance + Pass 2 ray reconstruction).

use ef_gpu_pathtrace_tabletop::{
    GpuInitMode, SCENE11_DEFAULT_SIZE, SCENE11_MIN_PSNR_DB, init_gpu_context,
    radiance_uniforms_to_le_bytes, recon_uniforms_to_le_bytes, run_scene11_dlss5_neural_pt,
};
use ef_shader_lab::dlss5_neural_pt::{
    DLSS5_NEURAL_RADIANCE_WGSL, DLSS5_NEURAL_RAY_RECON_WGSL, DLSS5_UNIFORM_BYTES,
    Dlss5NeuralRadianceUniforms, Dlss5RayReconUniforms,
};
use ef_shader_lab::reflect_struct_layout;

#[test]
fn scene11_uniform_layouts_match_ef_shader_lab_reflection() {
    let l1 = reflect_struct_layout(
        "dlss5_3d_guided_neural_radiance.wgsl",
        DLSS5_NEURAL_RADIANCE_WGSL,
        "Dlss5NeuralRadianceUniforms",
    )
    .expect("reflect Dlss5NeuralRadianceUniforms");
    assert_eq!(l1.byte_size as usize, DLSS5_UNIFORM_BYTES);
    assert_eq!(
        radiance_uniforms_to_le_bytes(&Dlss5NeuralRadianceUniforms::default()).len(),
        DLSS5_UNIFORM_BYTES
    );

    let l2 = reflect_struct_layout(
        "dlss5_neural_ray_reconstruction.wgsl",
        DLSS5_NEURAL_RAY_RECON_WGSL,
        "Dlss5RayReconUniforms",
    )
    .expect("reflect Dlss5RayReconUniforms");
    assert_eq!(l2.byte_size as usize, DLSS5_UNIFORM_BYTES);
    assert_eq!(
        recon_uniforms_to_le_bytes(&Dlss5RayReconUniforms::default()).len(),
        DLSS5_UNIFORM_BYTES
    );
}

#[test]
fn scene11_graceful_cpu_fallback_verifies_monotonic_style_lock_and_zero_leaks() {
    let ctx = init_gpu_context(GpuInitMode::ForceCpuFallback);
    let res = run_scene11_dlss5_neural_pt(&ctx, 64, 64, 2_500).expect("scene11 cpu fallback");
    assert!(res.passed);
    assert!(res.adapter.skipped_no_adapter);
    assert!(res.forbid_spatial_radius_halving);
    assert!(res.style_lock_monotonic);
    assert_eq!(res.nan_inf_count_pass1, 0);
    assert_eq!(res.nan_inf_count_pass2, 0);
    assert_eq!(res.leaked_bytes, 0);
    assert!(res.psnr_pass1_db >= SCENE11_MIN_PSNR_DB);
    assert!(res.psnr_pass2_db >= SCENE11_MIN_PSNR_DB);
}

#[test]
fn scene11_live_gpu_dlss5_two_pass_compute_and_metrics() {
    let ctx = init_gpu_context(GpuInitMode::Auto);
    let res = run_scene11_dlss5_neural_pt(&ctx, SCENE11_DEFAULT_SIZE, SCENE11_DEFAULT_SIZE, 2_500)
        .expect("scene11 live run");
    println!(
        "SCENE11_ADAPTER='{}' backend={} api={} driver='{}' skipped_no_adapter={}",
        res.adapter.adapter_name,
        res.adapter.backend_kind.label(),
        res.adapter.api_backend,
        res.adapter.driver_info,
        res.adapter.skipped_no_adapter
    );
    println!(
        "SCENE11={}x{} style_lock_bps={} dispatch_us={} p1_psnr={:.2}dB p1_max_err={:.3e} p2_psnr={:.2}dB p2_max_err={:.3e} nan=({},{}) deltas=({:.5},{:.5},{:.5}) mono={} leak={}",
        res.width,
        res.height,
        res.style_lock_bps,
        res.dispatch_us,
        res.psnr_pass1_db,
        res.max_abs_err_pass1,
        res.psnr_pass2_db,
        res.max_abs_err_pass2,
        res.nan_inf_count_pass1,
        res.nan_inf_count_pass2,
        res.style_lock_delta_0,
        res.style_lock_delta_5000,
        res.style_lock_delta_10000,
        res.style_lock_monotonic,
        res.leaked_bytes
    );
    assert!(res.passed, "scene11 failed: {res:?}");
    assert_eq!(res.nan_inf_count_pass1, 0);
    assert_eq!(res.nan_inf_count_pass2, 0);
    assert_eq!(res.leaked_bytes, 0);
    assert!(res.style_lock_monotonic);
    assert!(res.forbid_spatial_radius_halving);
    assert!(res.psnr_pass1_db >= SCENE11_MIN_PSNR_DB);
    assert!(res.psnr_pass2_db >= SCENE11_MIN_PSNR_DB);
}
