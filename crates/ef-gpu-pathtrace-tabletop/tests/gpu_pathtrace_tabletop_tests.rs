//! Integration tests for live RTX 4090 Scene 9 & Scene 10 compute pipelines
//! and graceful `skipped_no_adapter` CPU fallback behavior.

use ef_gpu_pathtrace_tabletop::{
    GpuInitMode, GpuPathtraceTabletopReport, HOSIERY_II_UNIFORM_BYTES, HosieryOpticsIIUniforms,
    PathtraceBackendKind, PathtraceTabletopError, SCENE9_DEFAULT_SIZE, SCENE9_MIN_PSNR_DB,
    SCENE10_DEFAULT_SIZE, SCENE10_MIN_PSNR_DB, TABLETOP_UNIFORM_BYTES, TabletopPathtraceUniforms,
    init_gpu_context, render_scene9_cpu_reference, render_scene10_cpu_reference,
    run_gpu_pathtrace_tabletop_showcase, run_gpu_pathtrace_tabletop_showcase_json,
    run_gpu_pathtrace_tabletop_showcase_with_mode, run_scene9_tabletop, run_scene10_hosiery_ii,
    validate_capture_dims, workgroup_dispatch_2d,
};
use ef_shader_lab::{
    HOSIERY_FISHNET_OPTICS_II_WGSL, TABLETOP_CARD_PATHTRACE_WGSL, reflect_struct_layout,
};

#[test]
fn uniform_struct_sizes_match_wgsl_reflection_byte_for_byte() {
    let l9 = reflect_struct_layout(
        "tabletop_card_pathtrace.wgsl",
        TABLETOP_CARD_PATHTRACE_WGSL,
        "TabletopPathtraceUniforms",
    )
    .expect("reflect TabletopPathtraceUniforms");
    assert_eq!(l9.byte_size as usize, TABLETOP_UNIFORM_BYTES);
    assert_eq!(
        TabletopPathtraceUniforms::canonical(256, 256)
            .to_le_bytes()
            .len(),
        TABLETOP_UNIFORM_BYTES
    );

    let l10 = reflect_struct_layout(
        "hosiery_fishnet_optics_ii.wgsl",
        HOSIERY_FISHNET_OPTICS_II_WGSL,
        "HosieryOpticsIIUniforms",
    )
    .expect("reflect HosieryOpticsIIUniforms");
    assert_eq!(l10.byte_size as usize, HOSIERY_II_UNIFORM_BYTES);
    assert_eq!(
        HosieryOpticsIIUniforms::canonical(256, 256)
            .to_le_bytes()
            .len(),
        HOSIERY_II_UNIFORM_BYTES
    );
}

#[test]
fn validates_dimensions_and_workgroup_dispatch() {
    assert_eq!(validate_capture_dims(256, 256).expect("valid"), 65_536);
    assert!(matches!(
        validate_capture_dims(0, 64),
        Err(PathtraceTabletopError::InvalidDimensions { .. })
    ));
    assert!(matches!(
        validate_capture_dims(64, 4096),
        Err(PathtraceTabletopError::InvalidDimensions { .. })
    ));
    assert_eq!(workgroup_dispatch_2d(256, 256), (32, 32, 1));
    assert_eq!(workgroup_dispatch_2d(65, 63), (9, 8, 1));
}

#[test]
fn rejects_invalid_or_non_finite_uniforms() {
    let mut u9 = TabletopPathtraceUniforms::canonical(64, 64);
    u9.samples_per_pixel = 0;
    assert!(matches!(
        u9.validate(),
        Err(PathtraceTabletopError::InvalidUniform {
            name: "samples_per_pixel",
            ..
        })
    ));

    let mut u9_nan = TabletopPathtraceUniforms::canonical(64, 64);
    u9_nan.coat_ior = f32::NAN;
    assert!(matches!(
        u9_nan.validate(),
        Err(PathtraceTabletopError::InvalidUniform {
            name: "coat_ior",
            ..
        })
    ));

    let mut u10 = HosieryOpticsIIUniforms::canonical(64, 64);
    u10.denier_min = 90.0;
    u10.denier_max = 20.0;
    assert!(matches!(
        u10.validate(),
        Err(PathtraceTabletopError::InvalidUniform {
            name: "denier_max",
            ..
        })
    ));
}

#[test]
fn graceful_cpu_fallback_reports_skipped_no_adapter_and_zero_leaks() {
    let report =
        run_gpu_pathtrace_tabletop_showcase_with_mode(GpuInitMode::ForceCpuFallback, 64, 64);
    assert!(
        report.all_passed,
        "report failed: {:?}",
        report.error_message
    );
    assert!(report.adapter.skipped_no_adapter);
    assert_eq!(
        report.adapter.backend_kind,
        PathtraceBackendKind::SkippedNoAdapterCpuFallback
    );
    assert_eq!(report.total_nan_pixels, 0);
    assert_eq!(report.total_leaked_bytes, 0);

    let s9 = report.scene9_tabletop.as_ref().expect("scene9 present");
    assert!(s9.passed && s9.skipped_no_adapter && s9.nan_pixel_count == 0 && s9.leaked_bytes == 0);
    assert!(s9.psnr_db >= SCENE9_MIN_PSNR_DB);
    assert!(s9.foil_card_pixel_count > 0);
    assert!(s9.solari_foil_psr_routed);

    let s10 = report.scene10_hosiery_ii.as_ref().expect("scene10 present");
    assert!(
        s10.passed && s10.skipped_no_adapter && s10.nan_pixel_count == 0 && s10.leaked_bytes == 0
    );
    assert!(s10.psnr_db >= SCENE10_MIN_PSNR_DB);
    assert!(s10.spec_active_pixel_count > 0);
    assert!(s10.spec_masked_out_pixel_count > 0);
    assert!(s10.sheer_edge_luminance > s10.opaque_edge_luminance);
    assert!(s10.solari_hosiery_psr_routed);
}

#[test]
fn cpu_reference_renders_are_deterministic_and_finite() {
    let u9 = TabletopPathtraceUniforms::canonical(64, 64);
    let (f9_a, h9_a) = render_scene9_cpu_reference(&u9).expect("scene9 cpu a");
    let (f9_b, h9_b) = render_scene9_cpu_reference(&u9).expect("scene9 cpu b");
    assert_eq!(f9_a.pixels, f9_b.pixels);
    assert_eq!(h9_a, h9_b);
    assert!(h9_a.iter().all(|px| px.iter().all(|c| c.is_finite())));

    let u10 = HosieryOpticsIIUniforms::canonical(64, 64);
    let (f10_a, h10_a) = render_scene10_cpu_reference(&u10).expect("scene10 cpu a");
    let (f10_b, h10_b) = render_scene10_cpu_reference(&u10).expect("scene10 cpu b");
    assert_eq!(f10_a.pixels, f10_b.pixels);
    assert_eq!(h10_a, h10_b);
    assert!(h10_a.iter().all(|px| px.iter().all(|c| c.is_finite())));
}

#[test]
fn live_showcase_runs_scenes_9_and_10_at_256x256_and_prints_metrics() {
    let report = run_gpu_pathtrace_tabletop_showcase();
    assert!(
        report.all_passed,
        "showcase failed: {:?}",
        report.error_message
    );
    assert_eq!(report.total_nan_pixels, 0);
    assert_eq!(report.total_leaked_bytes, 0);
    assert_ne!(report.report_digest, 0);

    let s9 = report.scene9_tabletop.as_ref().expect("scene9 present");
    let s10 = report.scene10_hosiery_ii.as_ref().expect("scene10 present");
    assert_eq!(s9.width, SCENE9_DEFAULT_SIZE);
    assert_eq!(s9.height, SCENE9_DEFAULT_SIZE);
    assert_eq!(s10.width, SCENE10_DEFAULT_SIZE);
    assert_eq!(s10.height, SCENE10_DEFAULT_SIZE);
    assert!(s9.psnr_db >= SCENE9_MIN_PSNR_DB);
    assert!(s10.psnr_db >= SCENE10_MIN_PSNR_DB);
    assert!(s9.ssim >= 0.98);
    assert!(s10.ssim >= 0.98);
    assert_eq!(s9.nan_pixel_count, 0);
    assert_eq!(s10.nan_pixel_count, 0);
    assert_eq!(s9.leaked_bytes, 0);
    assert_eq!(s10.leaked_bytes, 0);

    println!(
        "ADAPTER='{}' backend={} api={} driver='{}' skipped_no_adapter={}",
        report.adapter.adapter_name,
        report.adapter.backend_kind.label(),
        report.adapter.api_backend,
        report.adapter.driver_info,
        report.adapter.skipped_no_adapter
    );
    println!(
        "SCENE9={}x{} spp={} bounces={} psnr={:.2}dB ssim={:.5} max_delta={} foil_px={} mean_lum={:.4} nan={} leak={} digest={:#018x}",
        s9.width,
        s9.height,
        s9.samples_per_pixel,
        s9.max_bounces,
        s9.psnr_db,
        s9.ssim,
        s9.max_channel_delta,
        s9.foil_card_pixel_count,
        s9.mean_hdr_luminance,
        s9.nan_pixel_count,
        s9.leaked_bytes,
        s9.digest
    );
    println!(
        "SCENE10={}x{} denier={:.0}..{:.0} psnr={:.2}dB ssim={:.5} max_delta={} spec_on={} spec_off={} sheer_lum={:.4} opaque_lum={:.4} nan={} leak={} digest={:#018x}",
        s10.width,
        s10.height,
        s10.denier_min,
        s10.denier_max,
        s10.psnr_db,
        s10.ssim,
        s10.max_channel_delta,
        s10.spec_active_pixel_count,
        s10.spec_masked_out_pixel_count,
        s10.sheer_edge_luminance,
        s10.opaque_edge_luminance,
        s10.nan_pixel_count,
        s10.leaked_bytes,
        s10.digest
    );
}

#[test]
fn scene9_and_scene10_direct_calls_match_report_digests() {
    let ctx = init_gpu_context(GpuInitMode::Auto);
    let u9 = TabletopPathtraceUniforms::canonical(256, 256);
    let u10 = HosieryOpticsIIUniforms::canonical(256, 256);

    let (r9_a, f9_a) = run_scene9_tabletop(&ctx, &u9).expect("scene9 a");
    let (r9_b, f9_b) = run_scene9_tabletop(&ctx, &u9).expect("scene9 b");
    assert_eq!(r9_a.digest, r9_b.digest);
    assert_eq!(f9_a.pixels, f9_b.pixels);

    let (r10_a, f10_a) = run_scene10_hosiery_ii(&ctx, &u10).expect("scene10 a");
    let (r10_b, f10_b) = run_scene10_hosiery_ii(&ctx, &u10).expect("scene10 b");
    assert_eq!(r10_a.digest, r10_b.digest);
    assert_eq!(f10_a.pixels, f10_b.pixels);
}

#[test]
fn showcase_json_roundtrips_cleanly() {
    let json = run_gpu_pathtrace_tabletop_showcase_json().expect("showcase json");
    let decoded: GpuPathtraceTabletopReport =
        serde_json::from_str(&json).expect("deserialize report");
    assert!(decoded.all_passed);
    assert_eq!(decoded.total_nan_pixels, 0);
    assert_eq!(decoded.total_leaked_bytes, 0);
    assert!(decoded.scene9_tabletop.is_some());
    assert!(decoded.scene10_hosiery_ii.is_some());
}
