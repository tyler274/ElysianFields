#![forbid(unsafe_code)]
//! Live `wgpu 30.0.2` offscreen GPU compute harness, zero-leak staging readback verifier,
//! and canonical optical differential capture suite.

pub mod harness;
pub mod scene5_swarm;
pub mod scene6_hosiery;
pub mod shaders;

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
pub use shaders::{
    SHADER_BOSS_SUMMON_VFX_BLOOM, SHADER_CARD_FOIL_TABLETOP, SHADER_ENTRY_POINT,
    SHADER_FISHNET_MOIRE_STRESS, SHADER_HOSIERY_SHEER_GRADIENT, UNIFORM_BUFFER_SIZE_BYTES,
    WORKGROUP_SIZE, all_shader_sources, evaluate_scene_pixel, render_cpu_reference, scene_id,
    scene_uniform_bytes, shader_source_for_scene, workgroup_dispatch_size,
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
}
