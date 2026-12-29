#![forbid(unsafe_code)]
//! Live RTX 4090 (or honest `skipped_no_adapter` CPU fallback) verification
//! test for Scene 16: both clean-room DLSS 5 WGSL compute shaders.

use ef_gpu_offscreen::{
    SCENE16_DEFAULT_SIZE, SCENE16_MAX_ABS_PARITY_TOL, SCENE16_NAME, execute_scene16_cpu_fallback,
    run_scene16_dlss5_neural_pt_proof,
};

#[test]
fn scene16_dlss5_neural_pt_live_gpu_proof_passes_and_zero_leak() {
    let report = run_scene16_dlss5_neural_pt_proof().expect("scene16 dlss5 proof");
    println!(
        "[scene16] backend={} adapter=\"{}\" driver=\"{}\" skipped_no_adapter={} size={}x{} compile={:.2}ms gpu={:.2}ms cpu={:.2}ms nan={} inf={} max_out={:.4} max_err={:.6} psnr={:.2}dB leaked={} pass={} digest={:#018x}",
        report.backend_kind.label(),
        report.adapter_name,
        report.driver_key,
        report.skipped_no_adapter,
        report.width,
        report.height,
        report.compile_ms,
        report.gpu_dispatch_ms,
        report.cpu_ref_ms,
        report.nan_count,
        report.inf_count,
        report.max_output_channel,
        report.max_abs_parity_err,
        report.psnr_db,
        report.leaked_bytes,
        report.passed,
        report.digest
    );
    for c in &report.semantic_classes {
        println!(
            "[scene16-class] id={} label={:<11} pixels={} mean_luma={:.4} max_ch={:.4}",
            c.class_id, c.label, c.pixel_count, c.mean_luma, c.max_channel
        );
    }

    assert_eq!(report.scene_name, SCENE16_NAME);
    assert_eq!(report.width, SCENE16_DEFAULT_SIZE);
    assert_eq!(report.height, SCENE16_DEFAULT_SIZE);
    assert_eq!(report.nan_count, 0);
    assert_eq!(report.inf_count, 0);
    assert_eq!(report.leaked_bytes, 0);
    assert!(report.max_abs_parity_err <= SCENE16_MAX_ABS_PARITY_TOL);
    assert_eq!(report.semantic_classes.len(), 8);
    assert!(report.semantic_classes.iter().all(|c| c.pixel_count > 0));
    assert!(report.passed);
}

#[test]
fn scene16_cpu_fallback_is_deterministic_and_zero_leak() {
    let a = execute_scene16_cpu_fallback(32, 32).expect("fallback a");
    let b = execute_scene16_cpu_fallback(32, 32).expect("fallback b");
    assert_eq!(a.digest, b.digest);
    assert_eq!(a.leaked_bytes, 0);
    assert_eq!(a.nan_count, 0);
    assert_eq!(a.inf_count, 0);
    assert_eq!(a.max_abs_parity_err, 0.0);
    assert!(a.passed);
}
