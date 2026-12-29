#![forbid(unsafe_code)]
#![cfg_attr(target_arch = "wasm32", allow(dead_code, unused_imports))]
//! Live `wgpu 30.0.2` offscreen GPU compute harness, zero-leak staging readback verifier,
//! and canonical optical differential capture suite.

pub mod harness;
pub mod scene10_intaglio;
pub mod scene11_kinetic_ui;
pub mod scene12_hair;
pub mod scene13_wetness;
pub mod scene14_vram_calibration;
pub mod scene15_gpu_compute;
pub mod scene16_dlss5_neural_pt;
pub mod scene5_swarm;
pub mod scene6_hosiery;
pub mod scene7_wesl_hosiery;
pub mod scene8_wesl_abyssal;
pub mod scene9_gemstone;
pub mod shaders;
pub mod target_dim_and_readback_bounds;
mod wesl_common;

pub use ef_diff_render::CanonicalDiffScene;
pub use harness::{
    CANONICAL_CAPTURE_SIZE, ExecutionBackendKind, MAX_OFFSCREEN_DIMENSION, OffscreenCaptureResult,
    OffscreenError, OffscreenSuiteReport, STAGING_ALIGNMENT_BYTES, WebGpuContract,
    allocate_staging_arena, run_gpu_offscreen_showcase, run_offscreen_capture_suite,
    try_run_cpu_fallback_suite, try_run_offscreen_capture_suite, validate_dimensions,
};
pub use scene5_swarm::{
    GPU_ECS_PINGPONG_COMPACT_WGSL, GPU_ECS_SWARM_STEP_WGSL, SWARM_COMPACT_ENTRY_POINT,
    SWARM_ENTITY_COUNT, SWARM_STEP_ENTRY_POINT, SWARM_WORKGROUP_SIZE, SwarmComputeSceneResult,
    SwarmParticleGpu, execute_swarm_cpu_reference,
};
pub use scene6_hosiery::{
    COOP_VEC_HOSIERY_ENTRY_POINT, COOP_VEC_HOSIERY_MLP_WGSL, HOSIERY_OPTICAL_MIN_PSNR_DB,
    HOSIERY_PSR_ENTRY_POINT, HOSIERY_TRANSMISSION_PSR_WGSL, HosieryOpticalSceneResult,
    execute_hosiery_cpu_fallback, render_hosiery_cpu_reference,
};
pub use scene7_wesl_hosiery::{
    HOSIERY_VERTEX_STRIDE_BYTES, SCENE7_NAME, Scene7WeslHosieryReport, execute_scene7_cpu_fallback,
    run_scene7_wesl_hosiery_proof, scene7_feature_flags,
};
pub use scene8_wesl_abyssal::{
    ABYSSAL_VERTEX_STRIDE_BYTES, SCENE8_NAME, Scene8WeslAbyssalReport, execute_scene8_cpu_fallback,
    run_scene8_wesl_abyssal_proof, scene8_live_feature_flags, scene8_reduced_motion_flags,
};
pub use scene9_gemstone::{
    GEMSTONE_VERTEX_STRIDE_BYTES, SCENE9_NAME, Scene9GemstoneDispersionReport,
    execute_scene9_cpu_fallback, run_scene9_gemstone_dispersion_proof,
};
pub use scene10_intaglio::{
    INTAGLIO_TILT_DEG, SCENE10_NAME, Scene10ReverseIntaglioReport, execute_scene10_cpu_fallback,
    run_scene10_reverse_intaglio_proof,
};
pub use scene11_kinetic_ui::{
    KINETIC_UI_VERTEX_STRIDE_BYTES, SCENE11_NAME, Scene11KineticUiReport, WIPE_PROGRESS_EARLY,
    WIPE_PROGRESS_LATE, execute_scene11_cpu_fallback, run_scene11_kinetic_ui_proof,
};
pub use scene12_hair::{
    HAIR_VERTEX_STRIDE_BYTES, HairPermutationMetrics, SCENE12_LDR_MAX_CHANNEL_LIMIT, SCENE12_NAME,
    Scene12HairMarschnerReport, execute_scene12_cpu_fallback, run_scene12_hair_marschner_proof,
};
pub use scene13_wetness::{
    PUDDLE_TIME_T0, PUDDLE_TIME_T1, RIVULET_TIME_T0, RIVULET_TIME_T1,
    SCENE13_LDR_MAX_CHANNEL_LIMIT, SCENE13_NAME, Scene13WeatherWetnessReport,
    WETNESS_GROUND_VERTEX_STRIDE_BYTES, WETNESS_TORSO_VERTEX_STRIDE_BYTES,
    WetnessPermutationMetrics, execute_scene13_cpu_fallback, run_scene13_weather_wetness_proof,
};
pub use scene14_vram_calibration::{
    SCENE14_NAME, Scene14VramCalibrationReport, VRAM_CALIBRATION_SCALE_DIV, VramPresetCalibration,
    execute_scene14_cpu_fallback, run_scene14_vram_calibration_proof,
};
pub use scene15_gpu_compute::{
    ComputeKernelBenchMetrics, SCENE15_MAX_ABS_PARITY_TOL, SCENE15_NAME, Scene15GpuComputeReport,
    execute_scene15_cpu_fallback, run_scene15_gpu_compute_proof,
};
pub use scene16_dlss5_neural_pt::{
    SCENE16_DEFAULT_SIZE, SCENE16_MAX_ABS_PARITY_TOL, SCENE16_NAME, Scene16Dlss5Report,
    SemanticClassMetrics, execute_scene16_cpu_fallback, run_scene16_dlss5_neural_pt_proof,
};
pub use shaders::{
    SHADER_BOSS_SUMMON_VFX_BLOOM, SHADER_CARD_FOIL_TABLETOP, SHADER_ENTRY_POINT,
    SHADER_FISHNET_MOIRE_STRESS, SHADER_HOSIERY_SHEER_GRADIENT, UNIFORM_BUFFER_SIZE_BYTES,
    WORKGROUP_SIZE, all_shader_sources, evaluate_scene_pixel, render_cpu_reference, scene_id,
    scene_uniform_bytes, shader_source_for_scene, workgroup_dispatch_size,
};
pub use target_dim_and_readback_bounds::{
    COPY_BYTES_PER_ROW_ALIGNMENT, DEFAULT_BYTES_PER_PIXEL, DEFAULT_TARGET_DIM, MAX_BYTES_PER_PIXEL,
    MAX_READBACK_BYTES, MAX_TARGET_DIM, MIN_BYTES_PER_PIXEL, MIN_TARGET_DIM,
    OFFSCREEN_BOUNDS_KANI_HARNESS_COUNT, OffscreenReadbackLayout, TargetReadbackBoundError,
    align_row_pitch_256_checked_pure, clamp_bytes_per_pixel_pure, clamp_target_dim_pure,
    compute_clamped_readback_layout_pure, compute_readback_layout_pure,
    validate_bytes_per_pixel_pure, validate_readback_layout_pure, validate_target_dim_pure,
    validate_target_dims_pure,
};

#[cfg(test)]
mod tests {
    use ef_gpu_arena_verifier::ArenaError;

    use super::*;

    #[test]
    fn live_512_offscreen_suite_executes_all_four_canonical_scenes() {
        let report = run_gpu_offscreen_showcase();
        println!(
            "[ef-gpu-offscreen] backend={} adapter=\"{}\" driver=\"{}\" size={}x{} all_passed={} leaked_bytes={} suite_digest={:#018x}",
            report.backend_kind.label(),
            report.adapter_name,
            report.driver_key,
            report.width,
            report.height,
            report.all_passed,
            report.total_arena_live_bytes_after_free,
            report.suite_digest
        );
        for res in &report.results {
            println!(
                "  scene={:<22} psnr={:6.2} dB (min {:.2}) ssim={:.5} (min {:.2}) max_delta={:3} edge_err={:.5} leaked={} pass={} digest={:#018x}",
                res.scene.display_name(),
                res.psnr_db,
                res.threshold_psnr_db,
                res.ssim,
                res.threshold_ssim,
                res.max_channel_delta,
                res.perceptual_edge_err,
                res.arena_live_bytes_after_free,
                res.golden_passed,
                res.digest
            );
        }

        assert_eq!(report.width, CANONICAL_CAPTURE_SIZE);
        assert_eq!(report.height, CANONICAL_CAPTURE_SIZE);
        assert_eq!(report.results.len(), 4);
        assert_eq!(report.total_scene_count, 6);
        assert_eq!(report.total_arena_live_bytes_after_free, 0);
        assert!(report.all_passed, "expected all 6 scenes to pass");
        for res in &report.results {
            assert_eq!(res.arena_live_bytes_after_free, 0);
            assert!(res.golden_passed);
            assert!(res.psnr_db.is_finite());
            assert!(res.ssim.is_finite());
        }

        let s5 = report
            .swarm_compute_scene
            .as_ref()
            .expect("Scene 5 swarm compute result must be present");
        println!(
            "  scene={:<22} entities={} live={} reclaimed={} clamps={} groups={} stat={}B leaked={} pass={} digest={:#018x}",
            s5.scene_name,
            s5.entity_count,
            s5.compacted_live_count,
            s5.reclaimed_count,
            s5.boundary_clamps,
            s5.next_dispatch_groups_x,
            s5.frame_stat_bytes,
            s5.leaked_bytes,
            s5.passed,
            s5.digest
        );
        assert_eq!(s5.entity_count, SWARM_ENTITY_COUNT);
        assert_eq!(s5.frame_stat_bytes, 48);
        assert_eq!(s5.leaked_bytes, 0);
        assert!(s5.conservation_ok);
        assert!(s5.indirection_verified);
        assert_eq!(s5.non_finite_value_count, 0);
        assert!(s5.passed);
        assert!(s5.compacted_live_count > 0 && s5.reclaimed_count > 0);
        assert_eq!(
            s5.compacted_live_count + s5.reclaimed_count,
            s5.initial_live_count
        );

        let s6 = report
            .hosiery_optical_scene
            .as_ref()
            .expect("Scene 6 hosiery optical result must be present");
        println!(
            "  scene={:<22} psnr={:6.2} dB (min {:.2}) ssim={:.5} nan={} nonzero={} hosiery={} foil={} skip={} leaked={} pass={} digest={:#018x}",
            s6.scene_name,
            s6.psnr_db,
            s6.threshold_psnr_db,
            s6.ssim,
            s6.nan_pixel_count,
            s6.non_zero_pixel_count,
            s6.psr_hosiery_pixels,
            s6.psr_foil_pixels,
            s6.psr_alpha_skip_pixels,
            s6.leaked_bytes,
            s6.passed,
            s6.digest
        );
        assert_eq!(s6.width, CANONICAL_CAPTURE_SIZE);
        assert_eq!(s6.height, CANONICAL_CAPTURE_SIZE);
        assert!(s6.psnr_db >= HOSIERY_OPTICAL_MIN_PSNR_DB);
        assert_eq!(s6.nan_pixel_count, 0);
        assert!(s6.non_zero_pixel_count > (u64::from(s6.width) * u64::from(s6.height)) / 2);
        assert!(s6.psr_hosiery_pixels > 0);
        assert!(s6.psr_foil_pixels > 0);
        assert_eq!(s6.leaked_bytes, 0);
        assert!(s6.passed);
    }

    #[test]
    fn scene5_swarm_cpu_reference_is_deterministic_and_conserves_entities() {
        let r1 = execute_swarm_cpu_reference(SWARM_ENTITY_COUNT).expect("swarm ref 1");
        let r2 = execute_swarm_cpu_reference(SWARM_ENTITY_COUNT).expect("swarm ref 2");
        assert_eq!(r1, r2);
        assert!(r1.passed);
        assert_eq!(r1.entity_count, 1_024);
        assert_eq!(r1.frame_stat_bytes, 48);
        assert_eq!(r1.leaked_bytes, 0);
        assert_eq!(
            r1.compacted_live_count + r1.reclaimed_count,
            r1.initial_live_count
        );
        assert_eq!(r1.staged_deletions, r1.reclaimed_count);
    }

    #[test]
    fn scene6_hosiery_cpu_reference_is_non_trivial_and_zero_leak() {
        let r1 = execute_hosiery_cpu_fallback(64, 64).expect("hosiery fallback 1");
        let r2 = execute_hosiery_cpu_fallback(64, 64).expect("hosiery fallback 2");
        assert_eq!(r1, r2);
        assert!(r1.passed);
        assert!(r1.psnr_db >= HOSIERY_OPTICAL_MIN_PSNR_DB);
        assert_eq!(r1.nan_pixel_count, 0);
        assert_eq!(r1.leaked_bytes, 0);
        assert!(r1.psr_hosiery_pixels > 0);
        assert!(r1.psr_foil_pixels > 0);
        assert!(r1.non_zero_pixel_count > 64 * 64 / 2);
    }

    #[test]
    fn cpu_fallback_suite_is_deterministic_and_bit_exact() {
        let r1 = try_run_cpu_fallback_suite(64, 64).expect("first fallback run");
        let r2 = try_run_cpu_fallback_suite(64, 64).expect("second fallback run");
        assert_eq!(r1.backend_kind, ExecutionBackendKind::HeadlessCiFallback);
        assert_eq!(r1.suite_digest, r2.suite_digest);
        assert_eq!(r1.total_arena_live_bytes_after_free, 0);
        assert!(r1.all_passed);
        for res in &r1.results {
            assert_eq!(res.max_channel_delta, 0);
            assert!(res.psnr_db >= 99.9);
            assert!(res.ssim >= 0.9999);
        }
    }

    #[test]
    fn non_multiple_of_workgroup_dimensions_pass_cleanly() {
        let report = try_run_offscreen_capture_suite(37, 53).expect("odd dimensions");
        assert_eq!(report.width, 37);
        assert_eq!(report.height, 53);
        assert_eq!(report.results.len(), 4);
        assert_eq!(report.total_arena_live_bytes_after_free, 0);
        assert!(report.all_passed);
    }

    #[test]
    fn invalid_dimensions_are_rejected_fail_closed() {
        for (w, h) in [
            (0, 512),
            (512, 0),
            (0, 0),
            (MAX_OFFSCREEN_DIMENSION + 1, 64),
            (64, MAX_OFFSCREEN_DIMENSION + 1),
        ] {
            let err = validate_dimensions(w, h).expect_err("invalid dimensions must fail");
            assert!(matches!(err, OffscreenError::InvalidDimensions { .. }));
            let suite_err = try_run_offscreen_capture_suite(w, h)
                .expect_err("suite must reject invalid dimensions");
            assert!(matches!(
                suite_err,
                OffscreenError::InvalidDimensions { .. }
            ));
            let fail_closed = run_offscreen_capture_suite(w, h);
            assert!(!fail_closed.all_passed);
            assert!(fail_closed.results.is_empty());
        }
    }

    #[test]
    fn staging_arena_detects_unreleased_transient_leak() {
        let mut arena = allocate_staging_arena(512 * 512 * 4).expect("arena creation");
        arena.begin_frame().expect("begin frame");
        let uniform = arena
            .alloc(UNIFORM_BUFFER_SIZE_BYTES, STAGING_ALIGNMENT_BYTES, true)
            .expect("uniform alloc");
        let readback = arena
            .alloc(512 * 512 * 4, STAGING_ALIGNMENT_BYTES, true)
            .expect("readback alloc");

        let leak_err = arena
            .end_frame()
            .expect_err("end_frame must fail with live transient allocations");
        assert!(matches!(
            leak_err,
            ArenaError::TransientLeakDetected {
                live_transient_count: 2,
                ..
            }
        ));

        arena.free(readback).expect("free readback");
        arena.free(uniform).expect("free uniform");
        arena.end_frame().expect("clean end_frame after free");
        assert_eq!(arena.live_bytes(), 0);
    }

    #[test]
    fn staging_arena_alignment_satisfies_uniform_and_copy_rules() {
        let mut arena = allocate_staging_arena(1024).expect("arena creation");
        arena.begin_frame().expect("begin");
        let u = arena
            .alloc(UNIFORM_BUFFER_SIZE_BYTES, STAGING_ALIGNMENT_BYTES, true)
            .expect("uniform");
        let s = arena
            .alloc(1024, STAGING_ALIGNMENT_BYTES, true)
            .expect("staging");
        assert_eq!(u.byte_offset % STAGING_ALIGNMENT_BYTES, 0);
        assert_eq!(s.byte_offset % STAGING_ALIGNMENT_BYTES, 0);
        arena.free(s).expect("free s");
        arena.free(u).expect("free u");
        arena.end_frame().expect("end");
        assert_eq!(arena.live_bytes(), 0);
    }

    #[test]
    fn workgroup_dispatch_rounds_up_properly() {
        assert_eq!(workgroup_dispatch_size(1, 1), (1, 1, 1));
        assert_eq!(workgroup_dispatch_size(8, 8), (1, 1, 1));
        assert_eq!(workgroup_dispatch_size(9, 16), (2, 2, 1));
        assert_eq!(workgroup_dispatch_size(512, 512), (64, 64, 1));
        assert_eq!(workgroup_dispatch_size(37, 53), (5, 7, 1));
    }

    #[test]
    fn uniform_bytes_encode_expected_little_endian_layout() {
        let bytes = scene_uniform_bytes(CanonicalDiffScene::FishnetMoireStress, 512, 256);
        assert_eq!(&bytes[0..4], &512_u32.to_le_bytes());
        assert_eq!(&bytes[4..8], &256_u32.to_le_bytes());
        assert_eq!(&bytes[8..12], &2_u32.to_le_bytes());
        assert_eq!(&bytes[12..16], &0_u32.to_le_bytes());
    }

    #[test]
    fn all_four_shaders_declare_required_wgsl_bindings_and_workgroup_size() {
        let pairs = all_shader_sources();
        assert_eq!(pairs.len(), 4);
        for (idx, (scene, src)) in pairs.iter().enumerate() {
            assert_eq!(scene_id(*scene) as usize, idx);
            assert!(src.contains("@workgroup_size(8, 8, 1)"));
            assert!(src.contains("fn main("));
            assert!(src.contains("@group(0) @binding(0) var<uniform> params"));
            assert!(src.contains("@group(0) @binding(1) var<storage, read_write> out_pixels"));
            assert_eq!(*src, shader_source_for_scene(*scene));
        }
    }

    #[test]
    fn cpu_reference_produces_distinct_non_uniform_images() {
        let mut hashes = Vec::new();
        for scene in CanonicalDiffScene::ALL {
            let frame = render_cpu_reference(scene, 64, 64).expect("cpu ref");
            assert_eq!(frame.pixels.len(), 64 * 64);
            let first = frame.pixels[0];
            assert!(
                frame.pixels.iter().any(|&p| p != first),
                "scene {} should not be flat uniform",
                scene.display_name()
            );
            let h = ef_diff_render::fnv1a_frame_hash(&frame);
            assert!(
                !hashes.contains(&h),
                "scene {} hash collided with another scene",
                scene.display_name()
            );
            hashes.push(h);
        }
    }

    #[test]
    fn execution_backend_kind_maps_to_golden_targets_and_labels() {
        assert_eq!(
            ExecutionBackendKind::LiveHardwareGpu.label(),
            "live_hardware_gpu"
        );
        assert_eq!(
            ExecutionBackendKind::LiveSoftwareGpu.label(),
            "live_software_gpu"
        );
        assert_eq!(
            ExecutionBackendKind::HeadlessCiFallback.label(),
            "headless_ci_fallback"
        );
        assert_eq!(
            ExecutionBackendKind::WasmWebGpuContract.label(),
            "wasm_webgpu_contract"
        );
        assert_eq!(
            ExecutionBackendKind::LiveHardwareGpu.golden_backend_target(),
            ef_gpu_golden::GpuBackendTarget::VulkanRayQuery
        );
        assert_eq!(
            ExecutionBackendKind::HeadlessCiFallback.golden_backend_target(),
            ef_gpu_golden::GpuBackendTarget::SoftwareReference
        );
        assert_eq!(
            ExecutionBackendKind::WasmWebGpuContract.golden_backend_target(),
            ef_gpu_golden::GpuBackendTarget::WebGpuCompute
        );
    }

    #[test]
    fn suite_report_and_webgpu_contract_round_trip_json() {
        let report = try_run_cpu_fallback_suite(32, 32).expect("fallback report");
        let json = serde_json::to_string(&report).expect("serialize report");
        let decoded: OffscreenSuiteReport =
            serde_json::from_str(&json).expect("deserialize report");
        assert_eq!(decoded, report);
        assert_eq!(decoded.webgpu_contract, WebGpuContract::canonical());
        assert!(decoded.webgpu_contract.required_features.is_empty());
        assert_eq!(decoded.webgpu_contract.workgroup_size, [8, 8, 1]);
    }

    #[test]
    fn card_foil_and_hosiery_pixels_match_optical_expectations() {
        // Center of CardFoilTabletop is inside the iridescent foil window (non-black, opaque).
        let center_foil =
            evaluate_scene_pixel(CanonicalDiffScene::CardFoilTabletop, 128, 128, 256, 256);
        assert_eq!(center_foil[3], 255);
        assert!(center_foil[0] > 20 || center_foil[1] > 20 || center_foil[2] > 40);

        // Hosiery grazing edge has darker transmittance than limb center.
        let center_leg =
            evaluate_scene_pixel(CanonicalDiffScene::HosierySheerGradient, 128, 128, 256, 256);
        let edge_leg =
            evaluate_scene_pixel(CanonicalDiffScene::HosierySheerGradient, 80, 128, 256, 256);
        let center_lum =
            u16::from(center_leg[0]) + u16::from(center_leg[1]) + u16::from(center_leg[2]);
        let edge_lum = u16::from(edge_leg[0]) + u16::from(edge_leg[1]) + u16::from(edge_leg[2]);
        assert!(
            center_lum > edge_lum,
            "expected hosiery center ({center_lum}) brighter than grazing edge ({edge_lum})"
        );
    }

    #[test]
    fn scene7_wesl_hosiery_live_gpu_proof_passes_optical_and_leak_audits() {
        let report = run_scene7_wesl_hosiery_proof().expect("scene7 WESL hosiery proof");
        println!(
            "[scene7] backend={} adapter=\"{}\" driver=\"{}\" perm={} wgsl={}B spv={}w msl={}B compile={:.2}ms render={:.2}ms non_black={}/{} ({:.2}%) leaked={} pass={} digest={:#018x}",
            report.backend_kind.label(),
            report.adapter_name,
            report.driver_key,
            report.feature_label,
            report.wgsl_bytes,
            report.spirv_words,
            report.msl_bytes,
            report.compile_time_ms,
            report.render_time_ms,
            report.non_black_pixels,
            report.total_pixels,
            report.non_black_pct,
            report.leaked_bytes,
            report.passed,
            report.digest
        );
        println!(
            "[scene7-metrics] q0_15d={:.4} q1_45d_white={:.4} q2_50d_cuff={:.4} q3_25d_mag={:.4} (rg={:+.4} bg={:+.4}) q0_band={:.4} q0_out={:.4} dip={:.3} q0_center={:.4} q0_rim={:.4} contrast={:.3} q2_band={:.4} q2_out={:.4} q2_dip={:.3}",
            report.q0_15d_dark_mean_luma,
            report.q1_45d_white_mean_luma,
            report.q2_50d_cuff_mean_luma,
            report.q3_25d_magenta_mean_luma,
            report.q3_magenta_rg_delta,
            report.q3_magenta_bg_delta,
            report.q0_skindent_band_luma,
            report.q0_outside_band_luma,
            report.q0_skindent_ao_dip_ratio,
            report.q0_center_luma,
            report.q0_rim_luma,
            report.q0_rim_center_contrast_ratio,
            report.q2_skindent_band_luma,
            report.q2_outside_band_luma,
            report.q2_skindent_ao_dip_ratio,
        );
        assert_eq!(report.width, CANONICAL_CAPTURE_SIZE);
        assert_eq!(report.height, CANONICAL_CAPTURE_SIZE);
        assert_eq!(report.leaked_bytes, 0);
        assert!(report.non_black_pixels > 0);
        assert!(report.q1_45d_white_mean_luma > report.q0_15d_dark_mean_luma);
        assert!(report.q0_15d_dark_mean_luma > report.q2_50d_cuff_mean_luma);
        assert!(report.q3_magenta_rg_delta > 0.05);
        assert!(report.q3_magenta_bg_delta > 0.02);
        assert!(report.q0_skindent_band_luma < report.q0_outside_band_luma);
        assert!(report.q0_skindent_ao_dip_ratio > 0.05);
        assert!(report.q0_center_luma > report.q0_rim_luma);
        assert!(report.q0_rim_center_contrast_ratio > 0.05);
        assert!(report.q2_skindent_band_luma < report.q2_outside_band_luma);
        assert!(report.passed);
    }

    #[test]
    fn scene8_wesl_abyssal_live_gpu_proof_passes_parallax_hdr_and_leak_audits() {
        let report = run_scene8_wesl_abyssal_proof().expect("scene8 WESL abyssal proof");
        println!(
            "[scene8] backend={} adapter=\"{}\" driver=\"{}\" live={} rm={} wgsl={}B/{}B spv={}w msl={}B compile={:.2}ms render={:.2}ms leaked={} pass={} digest={:#018x}",
            report.backend_kind.label(),
            report.adapter_name,
            report.driver_key,
            report.live_feature_label,
            report.reduced_motion_feature_label,
            report.live_wgsl_bytes,
            report.reduced_motion_wgsl_bytes,
            report.spirv_words,
            report.msl_bytes,
            report.compile_time_ms,
            report.render_time_ms,
            report.leaked_bytes,
            report.passed,
            report.digest
        );
        println!(
            "[scene8-metrics] nb0={} nb28={} nb_rm={} nan={} inf={} parallax_diff={:.5} max_diff={:.4} shifted={} max_hdr0={:.4} max_hdr28={:.4} mean_luma0={:.4} mean_rgb0=({:.4},{:.4},{:.4}) rift_n={} rift_luma={:.4} rift_max_bc={:.4} rm_diff={:.5}",
            report.non_black_pixels_yaw0,
            report.non_black_pixels_yaw28,
            report.reduced_motion_non_black_pixels,
            report.nan_pixel_count,
            report.inf_pixel_count,
            report.mean_abs_parallax_diff,
            report.max_abs_parallax_diff,
            report.shifted_pixel_count,
            report.max_hdr_channel_yaw0,
            report.max_hdr_channel_yaw28,
            report.mean_hdr_luma_yaw0,
            report.mean_rgb_yaw0[0],
            report.mean_rgb_yaw0[1],
            report.mean_rgb_yaw0[2],
            report.rift_border_pixel_count,
            report.rift_border_mean_luma,
            report.rift_border_max_blue_cyan,
            report.reduced_motion_mean_diff,
        );
        assert_eq!(report.width, CANONICAL_CAPTURE_SIZE);
        assert_eq!(report.height, CANONICAL_CAPTURE_SIZE);
        assert_eq!(report.leaked_bytes, 0);
        assert_eq!(report.nan_pixel_count, 0);
        assert_eq!(report.inf_pixel_count, 0);
        assert!(report.mean_abs_parallax_diff > 0.005);
        assert!(report.shifted_pixel_count > 0);
        assert!(report.max_hdr_channel_yaw0 > 1.0);
        assert!(report.rift_border_pixel_count > 0);
        assert!(report.reduced_motion_non_black_pixels > 0);
        assert!(report.reduced_motion_mean_diff > 0.0);
        assert!(report.passed);
    }

    #[test]
    fn scene7_and_scene8_cpu_fallbacks_are_deterministic_and_zero_leak() {
        let s7a = execute_scene7_cpu_fallback(128, 128).expect("scene7 cpu 1");
        let s7b = execute_scene7_cpu_fallback(128, 128).expect("scene7 cpu 2");
        assert_eq!(s7a.digest, s7b.digest);
        assert_eq!(s7a.leaked_bytes, 0);
        assert!(s7a.passed);

        let s8a = execute_scene8_cpu_fallback(128, 128).expect("scene8 cpu 1");
        let s8b = execute_scene8_cpu_fallback(128, 128).expect("scene8 cpu 2");
        assert_eq!(s8a.digest, s8b.digest);
        assert_eq!(s8a.leaked_bytes, 0);
        assert!(s8a.passed);
    }

    #[test]
    fn scene9_gemstone_dispersion_live_gpu_proof_passes_and_zero_leak() {
        let report = run_scene9_gemstone_dispersion_proof().expect("scene9 gemstone proof");
        println!(
            "[scene9] backend={} adapter=\"{}\" driver=\"{}\" perm={} planes={} wgsl={}B spv={}w msl={}B compile={:.2}ms render={:.2}ms leaked={} pass={} digest={:#018x}",
            report.backend_kind.label(),
            report.adapter_name,
            report.driver_key,
            report.permutation_label,
            report.plane_count,
            report.wgsl_bytes,
            report.spirv_words,
            report.msl_bytes,
            report.compile_time_ms,
            report.render_time_ms,
            report.leaked_bytes,
            report.passed,
            report.digest
        );
        println!(
            "[scene9-metrics] d_nb={} q_nb={} nan={} inf={} d_luma={:.4} q_luma={:.4} d_peak={:.4} q_peak={:.4} d_chroma={:.5} q_chroma={:.5} d_var={:.6} q_var={:.6} d_maxc={:.4} q_maxc={:.4} mean_diff={:.5} max_diff={:.4} shifted={} ({:.2}%)",
            report.diamond_non_black_pixels,
            report.quartz_non_black_pixels,
            report.nan_pixel_count,
            report.inf_pixel_count,
            report.diamond_mean_luma,
            report.quartz_mean_luma,
            report.diamond_peak_hdr,
            report.quartz_peak_hdr,
            report.diamond_mean_chroma,
            report.quartz_mean_chroma,
            report.diamond_chroma_variance,
            report.quartz_chroma_variance,
            report.diamond_max_chroma,
            report.quartz_max_chroma,
            report.mean_abs_diff,
            report.max_abs_diff,
            report.shifted_pixel_count,
            report.shifted_pct,
        );
        assert_eq!(report.width, CANONICAL_CAPTURE_SIZE);
        assert_eq!(report.height, CANONICAL_CAPTURE_SIZE);
        assert_eq!(report.leaked_bytes, 0);
        assert_eq!(report.nan_pixel_count, 0);
        assert_eq!(report.inf_pixel_count, 0);
        assert!(report.diamond_non_black_pixels > 0);
        assert!(report.quartz_non_black_pixels > 0);
        assert!(report.mean_abs_diff > 0.005);
        assert!(report.shifted_pixel_count > 0);
        assert!(report.passed);
    }

    #[test]
    fn scene10_reverse_intaglio_live_gpu_proof_passes_and_zero_leak() {
        let report = run_scene10_reverse_intaglio_proof().expect("scene10 intaglio proof");
        println!(
            "[scene10] backend={} adapter=\"{}\" driver=\"{}\" perm={} tilt={}deg planes={} wgsl={}B spv={}w msl={}B compile={:.2}ms render={:.2}ms leaked={} pass={} digest={:#018x}",
            report.backend_kind.label(),
            report.adapter_name,
            report.driver_key,
            report.permutation_label,
            report.tilt_deg,
            report.plane_count,
            report.wgsl_bytes,
            report.spirv_words,
            report.msl_bytes,
            report.compile_time_ms,
            report.render_time_ms,
            report.leaked_bytes,
            report.passed,
            report.digest
        );
        println!(
            "[scene10-metrics] nb0={} nb12={} nan={} inf={} luma0={:.4} luma12={:.4} peak={:.4} parallax_diff={:.5} max_diff={:.4} shifted={} ({:.2}%) center_diff={:.5}",
            report.non_black_pixels_tilt0,
            report.non_black_pixels_tilt12,
            report.nan_pixel_count,
            report.inf_pixel_count,
            report.mean_luma_tilt0,
            report.mean_luma_tilt12,
            report.peak_hdr,
            report.mean_abs_parallax_diff,
            report.max_abs_parallax_diff,
            report.shifted_pixel_count,
            report.shifted_pct,
            report.center_table_parallax_diff,
        );
        assert_eq!(report.width, CANONICAL_CAPTURE_SIZE);
        assert_eq!(report.height, CANONICAL_CAPTURE_SIZE);
        assert_eq!(report.leaked_bytes, 0);
        assert_eq!(report.nan_pixel_count, 0);
        assert_eq!(report.inf_pixel_count, 0);
        assert!(report.non_black_pixels_tilt0 > 0);
        assert!(report.non_black_pixels_tilt12 > 0);
        assert!(report.mean_abs_parallax_diff > 0.005);
        assert!(report.center_table_parallax_diff > 0.005);
        assert!(report.shifted_pixel_count > 0);
        assert!(report.passed);
    }

    #[test]
    fn scene11_kinetic_ui_live_gpu_proof_passes_and_zero_leak() {
        let report = run_scene11_kinetic_ui_proof().expect("scene11 kinetic ui proof");
        println!(
            "[scene11] backend={} adapter=\"{}\" driver=\"{}\" wgsl=({}B,{}B,{}B) compile={:.2}ms render={:.2}ms leaked={} pass={} digest={:#018x}",
            report.backend_kind.label(),
            report.adapter_name,
            report.driver_key,
            report.panel_wgsl_bytes,
            report.wipe_wgsl_bytes,
            report.backdrop_wgsl_bytes,
            report.compile_time_ms,
            report.render_time_ms,
            report.leaked_bytes,
            report.passed,
            report.digest
        );
        println!(
            "[scene11-metrics] panel_opaque={} panel_transp={} panel_luma={:.4} wipe01={} ({:.2}%) wipe06={} ({:.2}%) wipe_delta={:.5} wipe_shifted={} ({:.2}%) bd_nonempty={} bd_luma={:.4} bd_std={:.4}",
            report.panel_opaque_pixels,
            report.panel_transparent_pixels,
            report.panel_mean_luma,
            report.wipe_t01_covered_pixels,
            report.wipe_t01_pct,
            report.wipe_t06_covered_pixels,
            report.wipe_t06_pct,
            report.wipe_mean_abs_delta,
            report.wipe_shifted_pixels,
            report.wipe_shifted_pct,
            report.backdrop_non_empty_pixels,
            report.backdrop_mean_luma,
            report.backdrop_luma_stddev,
        );
        assert_eq!(report.width, CANONICAL_CAPTURE_SIZE);
        assert_eq!(report.height, CANONICAL_CAPTURE_SIZE);
        assert_eq!(report.leaked_bytes, 0);
        assert!(report.panel_opaque_pixels > 0);
        assert!(report.panel_transparent_pixels > 0);
        assert!(report.wipe_t06_covered_pixels > report.wipe_t01_covered_pixels);
        assert!(report.wipe_mean_abs_delta > 0.05);
        assert!(report.backdrop_non_empty_pixels > 0);
        assert!(report.backdrop_luma_stddev > 0.005);
        assert!(report.passed);
    }

    #[test]
    fn scene9_10_11_cpu_fallbacks_are_deterministic_and_zero_leak() {
        let s9a = execute_scene9_cpu_fallback(64, 64).expect("scene9 cpu 1");
        let s9b = execute_scene9_cpu_fallback(64, 64).expect("scene9 cpu 2");
        assert_eq!(s9a.digest, s9b.digest);
        assert_eq!(s9a.leaked_bytes, 0);
        assert!(s9a.passed);

        let s10a = execute_scene10_cpu_fallback(64, 64).expect("scene10 cpu 1");
        let s10b = execute_scene10_cpu_fallback(64, 64).expect("scene10 cpu 2");
        assert_eq!(s10a.digest, s10b.digest);
        assert_eq!(s10a.leaked_bytes, 0);
        assert!(s10a.passed);

        let s11a = execute_scene11_cpu_fallback(64, 64).expect("scene11 cpu 1");
        let s11b = execute_scene11_cpu_fallback(64, 64).expect("scene11 cpu 2");
        assert_eq!(s11a.digest, s11b.digest);
        assert_eq!(s11a.leaked_bytes, 0);
        assert!(s11a.passed);
    }

    #[test]
    fn scene12_hair_marschner_live_gpu_proof_passes_and_zero_leak() {
        let report = run_scene12_hair_marschner_proof().expect("scene12 hair marschner proof");
        println!(
            "[scene12] backend={} adapter=\"{}\" driver=\"{}\" preset={} verts={} indices={} compile={:.2}ms render={:.2}ms leaked={} pass={} digest={:#018x}",
            report.backend_kind.label(),
            report.adapter_name,
            report.driver_key,
            report.preset_key,
            report.vertex_count,
            report.index_count,
            report.compile_time_ms,
            report.render_time_ms,
            report.leaked_bytes,
            report.passed,
            report.digest
        );
        for perm in &report.permutations {
            println!(
                "[scene12-perm] perm={} wgsl={}B spv={}w msl={}B",
                perm.permutation_label, perm.wgsl_bytes, perm.spirv_words, perm.msl_bytes
            );
        }
        println!(
            "[scene12-metrics] ar_nb={} dc_nb={} ldr_nb={} nan={} inf={} crown_n={} crown_ar={:.4} crown_dc={:.4} crown_lift={:+.4} peak_ar={:.4} peak_dc={:.4} diff={:.5} max_diff={:.4} shifted={} ({:.2}%) ldr_max={:.4} ldr_luma={:.4} ldr_sat255={}",
            report.angel_ring_non_black_pixels,
            report.desktop_cards_non_black_pixels,
            report.webgl2_ldr_non_black_pixels,
            report.nan_pixel_count,
            report.inf_pixel_count,
            report.upper_crown_pixel_count,
            report.upper_crown_luma_angel_ring,
            report.upper_crown_luma_desktop_cards,
            report.upper_crown_luma_lift,
            report.angel_ring_peak_hdr,
            report.desktop_cards_peak_hdr,
            report.hdr_mean_abs_diff,
            report.hdr_max_abs_diff,
            report.hdr_shifted_pixel_count,
            report.hdr_shifted_pct,
            report.webgl2_ldr_max_channel,
            report.webgl2_ldr_mean_luma,
            report.webgl2_ldr_saturated_255_pixels,
        );
        assert_eq!(report.width, CANONICAL_CAPTURE_SIZE);
        assert_eq!(report.height, CANONICAL_CAPTURE_SIZE);
        assert_eq!(report.permutations.len(), 3);
        assert_eq!(report.leaked_bytes, 0);
        assert_eq!(report.nan_pixel_count, 0);
        assert_eq!(report.inf_pixel_count, 0);
        assert!(report.upper_crown_luma_angel_ring > report.upper_crown_luma_desktop_cards);
        assert!(report.upper_crown_luma_lift > 0.02);
        assert!(report.hdr_shifted_pct > 2.0);
        assert!(report.webgl2_ldr_max_channel <= SCENE12_LDR_MAX_CHANNEL_LIMIT);
        assert!(report.webgl2_ldr_saturated_255_pixels == 0);
        assert!(report.passed);
    }

    #[test]
    fn scene12_hair_cpu_fallback_is_deterministic_and_zero_leak() {
        let s12a = execute_scene12_cpu_fallback(64, 64).expect("scene12 cpu 1");
        let s12b = execute_scene12_cpu_fallback(64, 64).expect("scene12 cpu 2");
        assert_eq!(s12a.digest, s12b.digest);
        assert_eq!(s12a.leaked_bytes, 0);
        assert_eq!(s12a.nan_pixel_count, 0);
        assert_eq!(s12a.inf_pixel_count, 0);
        assert!(s12a.upper_crown_luma_lift > 0.02);
        assert!(s12a.webgl2_ldr_max_channel <= SCENE12_LDR_MAX_CHANNEL_LIMIT);
        assert!(s12a.passed);
    }

    #[test]
    fn scene13_weather_wetness_live_gpu_proof_passes_and_zero_leak() {
        let report = run_scene13_weather_wetness_proof().expect("scene13 wetness proof");
        println!(
            "[scene13] backend={} adapter=\"{}\" driver=\"{}\" torso={}v/{}i ground={}v/{}i compile={:.2}ms render={:.2}ms leaked={} pass={} digest={:#018x}",
            report.backend_kind.label(),
            report.adapter_name,
            report.driver_key,
            report.torso_vertex_count,
            report.torso_index_count,
            report.ground_vertex_count,
            report.ground_index_count,
            report.compile_time_ms,
            report.render_time_ms,
            report.leaked_bytes,
            report.passed,
            report.digest
        );
        for perm in &report.permutations {
            println!(
                "[scene13-perm] perm={} module={} wgsl={}B spv={}w msl={}B",
                perm.permutation_label,
                perm.module_path,
                perm.wgsl_bytes,
                perm.spirv_words,
                perm.msl_bytes
            );
        }
        println!(
            "[scene13-skin] nb={} nan={} inf={} chest_dry_peak={:.4} chest_wet_peak={:.4} chest_dry_std={:.4} chest_wet_std={:.4} face_dry_peak={:.4} face_wet_peak={:.4} face_wet_std={:.4} chest_face_ratio={:.3}",
            report.skin_wet_non_black_pixels,
            report.nan_pixel_count,
            report.inf_pixel_count,
            report.chest_dry_peak_hdr,
            report.chest_wet_peak_hdr,
            report.chest_dry_luma_std,
            report.chest_wet_luma_std,
            report.face_dry_peak_hdr,
            report.face_wet_peak_hdr,
            report.face_wet_luma_std,
            report.chest_to_face_wet_peak_ratio,
        );
        println!(
            "[scene13-riv] n={} shifted={} ({:.2}%) mean_diff={:.5}",
            report.rivulet_zone_pixel_count,
            report.rivulet_shifted_pixel_count,
            report.rivulet_shifted_pct,
            report.rivulet_mean_abs_diff,
        );
        println!(
            "[scene13-cloth] nb={} dry_luma={:.4} wet_luma={:.4} ratio={:.4} core_dry={:.4} core_wet={:.4} core_ratio={:.4} dry_sat={:.4} wet_sat={:.4} dry_contrast={:.4} wet_contrast={:.4}",
            report.cloth_non_black_pixels,
            report.cloth_dry_mean_luma,
            report.cloth_wet_mean_luma,
            report.cloth_luma_ratio,
            report.cloth_core_dry_mean_luma,
            report.cloth_core_wet_mean_luma,
            report.cloth_core_luma_ratio,
            report.cloth_dry_mean_sat,
            report.cloth_wet_mean_sat,
            report.cloth_dry_contrast,
            report.cloth_wet_contrast,
        );
        println!(
            "[scene13-puddle] nb={} shifted={} ({:.2}%) mean_diff={:.5} max_diff={:.4}",
            report.puddle_non_black_pixels,
            report.puddle_shifted_pixel_count,
            report.puddle_shifted_pct,
            report.puddle_mean_abs_diff,
            report.puddle_max_abs_diff,
        );
        println!(
            "[scene13-ldr] nb={} max={:.4} luma={:.4} sat255={} hot_key={:.2}",
            report.hybrid_ldr_non_black_pixels,
            report.hybrid_ldr_max_channel,
            report.hybrid_ldr_mean_luma,
            report.hybrid_ldr_saturated_255_pixels,
            report.hybrid_ldr_hot_light_intensity,
        );
        assert_eq!(report.width, CANONICAL_CAPTURE_SIZE);
        assert_eq!(report.height, CANONICAL_CAPTURE_SIZE);
        assert_eq!(report.permutations.len(), 4);
        assert_eq!(report.leaked_bytes, 0);
        assert_eq!(report.nan_pixel_count, 0);
        assert_eq!(report.inf_pixel_count, 0);
        assert!(report.chest_wet_peak_hdr > report.chest_dry_peak_hdr * 1.25);
        assert!(report.chest_wet_luma_std > report.chest_dry_luma_std * 1.15);
        assert!(report.chest_to_face_wet_peak_ratio > 1.15);
        assert!(report.rivulet_shifted_pct > 2.0);
        assert!(report.cloth_wet_mean_luma < report.cloth_dry_mean_luma);
        assert!(report.cloth_core_luma_ratio < 0.82);
        assert!(report.cloth_wet_mean_sat > report.cloth_dry_mean_sat);
        assert!(report.cloth_wet_contrast > report.cloth_dry_contrast);
        assert!(report.puddle_shifted_pct > 2.0);
        assert!(report.hybrid_ldr_max_channel <= SCENE13_LDR_MAX_CHANNEL_LIMIT);
        assert_eq!(report.hybrid_ldr_saturated_255_pixels, 0);
        assert!(report.passed);
    }

    #[test]
    fn scene13_weather_wetness_cpu_fallback_is_deterministic_and_zero_leak() {
        let a = execute_scene13_cpu_fallback(64, 64).expect("scene13 cpu 1");
        let b = execute_scene13_cpu_fallback(64, 64).expect("scene13 cpu 2");
        assert_eq!(a.digest, b.digest);
        assert_eq!(a.leaked_bytes, 0);
        assert_eq!(a.nan_pixel_count, 0);
        assert_eq!(a.inf_pixel_count, 0);
        assert!(a.chest_wet_peak_hdr > a.chest_dry_peak_hdr * 1.25);
        assert!(a.chest_to_face_wet_peak_ratio > 1.15);
        assert!(a.rivulet_shifted_pct > 2.0);
        assert!(a.cloth_wet_mean_luma < a.cloth_dry_mean_luma);
        assert!(a.cloth_core_luma_ratio < 0.82);
        assert!(a.cloth_wet_mean_sat > a.cloth_dry_mean_sat);
        assert!(a.cloth_wet_contrast > a.cloth_dry_contrast);
        assert!(a.puddle_shifted_pct > 2.0);
        assert!(a.hybrid_ldr_max_channel <= SCENE13_LDR_MAX_CHANNEL_LIMIT);
        assert_eq!(a.hybrid_ldr_saturated_255_pixels, 0);
        assert!(a.passed);
    }

    #[test]
    fn scene14_vram_calibration_live_gpu_proof_passes_and_zero_leak() {
        let report = run_scene14_vram_calibration_proof().expect("scene14 vram calibration");
        println!(
            "[scene14] backend={} adapter=\"{}\" driver=\"{}\" profile=\"{}\" scale=1/{} transitions={} restarts={} peak={}B total={:.2}ms leaked={} pass={} digest={:#018x}",
            report.backend_kind.label(),
            report.adapter_name,
            report.driver_key,
            report.profile_name,
            report.scale_divisor,
            report.total_transitions_checked,
            report.total_restart_required,
            report.peak_allocated_gpu_bytes,
            report.total_time_ms,
            report.leaked_bytes,
            report.passed,
            report.digest
        );
        for p in &report.presets {
            println!(
                "[scene14-preset] preset={} est={}MiB scaled_est={}B alloc={}B ratio={:.4} status={:?} swap={:.2}ms restarts={} leaked={}",
                p.preset_label,
                p.estimated_total_mb,
                p.scaled_estimated_bytes,
                p.allocated_gpu_bytes,
                p.calibration_ratio,
                p.vram_status,
                p.hotswap_ms,
                p.restart_required_count,
                p.leaked_bytes
            );
        }
        assert_eq!(report.presets.len(), 5);
        assert!(report.strictly_monotonic);
        assert_eq!(report.total_restart_required, 0);
        assert_eq!(report.leaked_bytes, 0);
        assert!(report.passed);
    }

    #[test]
    fn scene14_vram_calibration_cpu_fallback_is_deterministic_and_zero_leak() {
        let a = execute_scene14_cpu_fallback().expect("scene14 cpu 1");
        let b = execute_scene14_cpu_fallback().expect("scene14 cpu 2");
        assert_eq!(a.digest, b.digest);
        assert!(a.strictly_monotonic);
        assert_eq!(a.total_restart_required, 0);
        assert_eq!(a.leaked_bytes, 0);
        assert!(a.passed);
    }

    #[test]
    fn scene15_gpu_compute_live_gpu_proof_passes_and_zero_leak() {
        let report = run_scene15_gpu_compute_proof().expect("scene15 gpu compute");
        println!(
            "[scene15] backend={} adapter=\"{}\" driver=\"{}\" leaked={} pass={} digest={:#018x}",
            report.backend_kind.label(),
            report.adapter_name,
            report.driver_key,
            report.leaked_bytes,
            report.passed,
            report.digest
        );
        for k in &report.kernels {
            println!(
                "[scene15-kernel] name={} entry={} elems={} groups={} wgsl={}B spv={}w msl={}B compile={:.2}ms gpu={:.2}ms cpu={:.2}ms nan={} inf={} max_err={:.6} ctr_ok={} leaked={} pass={} digest={:#018x}",
                k.kernel_name,
                k.entry_point,
                k.element_count,
                k.dispatch_groups_x,
                k.wgsl_bytes,
                k.spirv_words,
                k.msl_bytes,
                k.compile_ms,
                k.gpu_dispatch_ms,
                k.cpu_ref_ms,
                k.nan_count,
                k.inf_count,
                k.max_abs_parity_err,
                k.counters_exact_match,
                k.leaked_bytes,
                k.passed,
                k.digest
            );
        }
        println!(
            "[scene15-counters] rain={:?} acoustic_hits={} wetness={:?} tokens={:?}",
            report.rain_counters,
            report.acoustic_total_hits,
            report.wetness_counters,
            report.token_counters
        );
        assert_eq!(report.kernels.len(), 4);
        assert_eq!(report.leaked_bytes, 0);
        for k in &report.kernels {
            assert_eq!(k.nan_count, 0);
            assert_eq!(k.inf_count, 0);
            assert!(k.counters_exact_match);
            assert!(k.max_abs_parity_err <= SCENE15_MAX_ABS_PARITY_TOL);
            assert_eq!(k.leaked_bytes, 0);
            assert!(k.passed);
        }
        assert!(report.passed);
    }

    #[test]
    fn scene15_gpu_compute_cpu_fallback_is_deterministic_and_zero_leak() {
        let a = execute_scene15_cpu_fallback().expect("scene15 cpu 1");
        let b = execute_scene15_cpu_fallback().expect("scene15 cpu 2");
        assert_eq!(a.digest, b.digest);
        assert_eq!(a.leaked_bytes, 0);
        assert!(a.passed);
    }

    #[test]
    fn wesl_f16_roundtrip_handles_normal_zero_and_special_values() {
        for v in [0.0_f32, 0.25, 0.5, 1.0, 1.45, 2.75, 4.5, -0.75] {
            let bits = wesl_common::f32_to_f16(v);
            let decoded = wesl_common::f16_to_f32(bits);
            assert!(
                (decoded - v).abs() < 0.01,
                "f16 roundtrip mismatch for {v}: got {decoded}"
            );
        }
        assert!(wesl_common::f16_to_f32(0x7c00).is_infinite());
        assert!(wesl_common::f16_to_f32(0x7e00).is_nan());
    }
}
