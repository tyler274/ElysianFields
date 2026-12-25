//! Integration tests for headless path-tracing contracts, upscalers, ReSTIR/NRC,
//! BVH ray query, hosiery bounce energy conservation, and frame/VRAM budgets.

use ef_cloth_hair_sim::{HosieryPreset, PatternKind};
use ef_render_pathtrace::{
    BvhTree, CapabilityLevel, DemodulatedGuideSet, DlssBackend, FrameGenSupport, FrameTimingSample,
    FsrBackend, GraphicsApiKind, HardwareCapabilities, NeuralRadianceCacheSim, NrcVoxelKey,
    OpenSvgfBackend, PathSample, PathTraceError, Ray, RenderTier, Reservoir, RngState,
    RtFeatureFlags, SvgfEdgeParams, TargetProfile, Triangle, UpscalerBackend, UpscalerBackendKind,
    UpscalerCapabilitySet, Vec3, VramArenaUsage, XeSsBackend, audit_frame_budget,
    compute_svgf_edge_weight, evaluate_hosiery_ray_bounce, merge_reservoirs, pairwise_mis_weight,
    select_render_tier, update_reservoir,
};

#[test]
fn tier_selection_covers_all_hardware_profiles() {
    let headless = HardwareCapabilities {
        api: GraphicsApiKind::SoftwareHeadless,
        vram_mb: 0,
        rt_cores_tier: CapabilityLevel::None,
        tensor_ml_tier: CapabilityLevel::None,
        omm_ser_support: CapabilityLevel::None,
        max_ray_depth: 0,
        supports_frame_gen: FrameGenSupport::Unavailable,
        features: RtFeatureFlags::empty(),
    };
    let plan_t0 = select_render_tier(&headless);
    assert_eq!(plan_t0.tier, RenderTier::Tier0Headless);
    assert_eq!(plan_t0.recommended_upscaler, UpscalerBackendKind::OpenSvgf);
    assert!(!plan_t0.enable_nrc);
    assert_eq!(plan_t0.max_bounces, 0);

    let dxr_neural = HardwareCapabilities {
        api: GraphicsApiKind::Dxr12,
        vram_mb: 16_384,
        rt_cores_tier: CapabilityLevel::Full,
        tensor_ml_tier: CapabilityLevel::Full,
        omm_ser_support: CapabilityLevel::Full,
        max_ray_depth: 4,
        supports_frame_gen: FrameGenSupport::HardwareAssisted,
        features: RtFeatureFlags::RAY_QUERY
            .union(RtFeatureFlags::RT_PIPELINE)
            .union(RtFeatureFlags::OPACITY_MICROMAPS)
            .union(RtFeatureFlags::SHADER_EXECUTION_REORDERING)
            .union(RtFeatureFlags::COOPERATIVE_MATRIX)
            .union(RtFeatureFlags::FRAME_GEN),
    };
    let plan_t3 = select_render_tier(&dxr_neural);
    assert_eq!(plan_t3.tier, RenderTier::Tier3NeuralAssisted);
    assert_eq!(
        plan_t3.recommended_upscaler,
        UpscalerBackendKind::DlssSrRrFg
    );
    assert!(plan_t3.enable_nrc);
    assert_eq!(plan_t3.max_bounces, 4);

    let vulkan_rt_only = HardwareCapabilities {
        api: GraphicsApiKind::VulkanRayQuery,
        vram_mb: 8192,
        rt_cores_tier: CapabilityLevel::Full,
        tensor_ml_tier: CapabilityLevel::Basic,
        omm_ser_support: CapabilityLevel::None,
        max_ray_depth: 3,
        supports_frame_gen: FrameGenSupport::OpticalFlow,
        features: RtFeatureFlags::RAY_QUERY,
    };
    let plan_t1 = select_render_tier(&vulkan_rt_only);
    assert_eq!(plan_t1.tier, RenderTier::Tier1DesktopPathTrace);
    assert_eq!(plan_t1.recommended_upscaler, UpscalerBackendKind::Fsr34);
    assert!(!plan_t1.enable_nrc);
    assert_eq!(plan_t1.max_bounces, 3);

    let vulkan_xess = HardwareCapabilities {
        api: GraphicsApiKind::VulkanRayQuery,
        vram_mb: 8192,
        rt_cores_tier: CapabilityLevel::Basic,
        tensor_ml_tier: CapabilityLevel::Full,
        omm_ser_support: CapabilityLevel::None,
        max_ray_depth: 2,
        supports_frame_gen: FrameGenSupport::Unavailable,
        features: RtFeatureFlags::RAY_QUERY,
    };
    let plan_t2 = select_render_tier(&vulkan_xess);
    assert_eq!(plan_t2.tier, RenderTier::Tier2HybridUpscaled);
    assert_eq!(plan_t2.recommended_upscaler, UpscalerBackendKind::XeSs2);
    assert!(!plan_t2.enable_nrc);

    let metal_rt = HardwareCapabilities {
        api: GraphicsApiKind::Metal34Rt,
        vram_mb: 12_288,
        rt_cores_tier: CapabilityLevel::Full,
        tensor_ml_tier: CapabilityLevel::Basic,
        omm_ser_support: CapabilityLevel::None,
        max_ray_depth: 3,
        supports_frame_gen: FrameGenSupport::OpticalFlow,
        features: RtFeatureFlags::RAY_QUERY,
    };
    let plan_metal = select_render_tier(&metal_rt);
    assert_eq!(plan_metal.tier, RenderTier::Tier1DesktopPathTrace);
    assert_eq!(plan_metal.recommended_upscaler, UpscalerBackendKind::Fsr34);

    let webgpu = HardwareCapabilities {
        api: GraphicsApiKind::WebGpuCompute,
        vram_mb: 2048,
        rt_cores_tier: CapabilityLevel::None,
        tensor_ml_tier: CapabilityLevel::None,
        omm_ser_support: CapabilityLevel::None,
        max_ray_depth: 2,
        supports_frame_gen: FrameGenSupport::Unavailable,
        features: RtFeatureFlags::empty(),
    };
    let plan_t4 = select_render_tier(&webgpu);
    assert_eq!(plan_t4.tier, RenderTier::Tier4MobileWebGpu);
    assert_eq!(plan_t4.recommended_upscaler, UpscalerBackendKind::OpenSvgf);
    assert_eq!(plan_t4.max_bounces, 1);

    let low_vram_desktop = HardwareCapabilities {
        vram_mb: 2048,
        ..dxr_neural
    };
    let plan_low_vram = select_render_tier(&low_vram_desktop);
    assert_eq!(plan_low_vram.tier, RenderTier::Tier4MobileWebGpu);
    assert!(!plan_low_vram.enable_nrc);
}

#[test]
fn all_upscaler_backends_and_svgf_edge_weights_behave_deterministically() {
    let steady = DemodulatedGuideSet {
        diffuse_luminance: 1.25,
        specular_luminance: 0.75,
        linear_depth: 2.0,
        motion_vector_len: 0.2,
        hosiery_transmittance: 0.6,
        hosiery_coverage: 0.1,
    };
    let disoccluded = DemodulatedGuideSet {
        motion_vector_len: 4.5,
        hosiery_coverage: 0.85,
        ..steady
    };
    let non_finite = DemodulatedGuideSet {
        diffuse_luminance: f32::NAN,
        specular_luminance: f32::INFINITY,
        linear_depth: -1.0,
        motion_vector_len: f32::NAN,
        hosiery_transmittance: 2.0,
        hosiery_coverage: -0.5,
    };

    let backends: [&dyn UpscalerBackend; 4] =
        [&DlssBackend, &FsrBackend, &XeSsBackend, &OpenSvgfBackend];
    let expected_kinds = [
        UpscalerBackendKind::DlssSrRrFg,
        UpscalerBackendKind::Fsr34,
        UpscalerBackendKind::XeSs2,
        UpscalerBackendKind::OpenSvgf,
    ];

    for (backend, expected_kind) in backends.into_iter().zip(expected_kinds) {
        assert_eq!(backend.kind(), expected_kind);
        assert!(
            backend
                .capabilities()
                .contains(UpscalerCapabilitySet::DEMODULATED_GUIDES)
        );

        let a = backend.reconstruct_frame(&steady);
        let b = backend.reconstruct_frame(&disoccluded);
        assert_eq!(a.backend, expected_kind);
        assert!(!a.disocclusion_triggered);
        assert!(b.disocclusion_triggered);
        assert!(b.history_weight < a.history_weight);
        assert!(a.combined_luminance.is_finite() && a.combined_luminance > 0.0);

        let sanitized = backend.reconstruct_frame(&non_finite);
        assert!(sanitized.diffuse_reconstructed.is_finite());
        assert!(sanitized.specular_reconstructed.is_finite());
        assert!(sanitized.history_weight.is_finite());
        assert_eq!(sanitized.combined_luminance, 0.0);
    }

    assert!(
        DlssBackend
            .capabilities()
            .contains(UpscalerCapabilitySet::RAY_RECONSTRUCTION)
    );
    assert!(
        OpenSvgfBackend
            .capabilities()
            .contains(UpscalerCapabilitySet::TEMPORAL_VARIANCE_GUIDED)
    );

    let params = SvgfEdgeParams::default();
    let self_w = compute_svgf_edge_weight(&params, &steady, &steady);
    assert!((self_w - 1.0).abs() < 1.0e-5);

    let depth_jump = DemodulatedGuideSet {
        linear_depth: 5.0,
        ..steady
    };
    let depth_w = compute_svgf_edge_weight(&params, &steady, &depth_jump);
    assert!((0.0..0.01).contains(&depth_w));

    let cord_edge = DemodulatedGuideSet {
        hosiery_coverage: 0.95,
        ..steady
    };
    let cord_w = compute_svgf_edge_weight(&params, &steady, &cord_edge);
    assert!((0.0..0.02).contains(&cord_w));

    let nan_w = compute_svgf_edge_weight(&params, &steady, &non_finite);
    assert!(nan_w.is_finite() && (0.0..=1.0).contains(&nan_w));
}

#[test]
fn restir_resampling_and_pairwise_mis_are_deterministic_and_unbiased() {
    let candidates = [
        PathSample {
            radiance: [1.0, 0.5, 0.25],
            target_pdf: 0.5,
            source_pdf: 0.25,
            sample_id: 1,
        },
        PathSample {
            radiance: [4.0, 2.0, 1.0],
            target_pdf: 2.0,
            source_pdf: 0.25,
            sample_id: 2,
        },
        PathSample {
            radiance: [0.5, 1.5, 0.5],
            target_pdf: 0.8,
            source_pdf: 0.25,
            sample_id: 3,
        },
        PathSample {
            radiance: [2.0, 0.2, 3.0],
            target_pdf: 1.2,
            source_pdf: 0.25,
            sample_id: 4,
        },
    ];

    // Feed all 4 fixed candidates with source_pdf = 1.0:
    // E[f(Y) * W] = (1 / M) * sum(f_i / source_pdf_i) = 1.875.
    let fixed_candidates = candidates.map(|c| PathSample {
        source_pdf: 1.0,
        ..c
    });
    let expected_fixed_mean: f32 =
        fixed_candidates.iter().map(|c| c.radiance[0]).sum::<f32>() / fixed_candidates.len() as f32;
    // Draw M i.i.d. random candidates with source_pdf = 0.25:
    // E[f(Y) * W] = sum(radiance_i) = 7.5.
    let expected_integral_r: f32 = candidates.iter().map(|c| c.radiance[0]).sum();

    let trials = 4000usize;
    let mut sum_fixed_r = 0.0_f64;
    let mut sum_mc_r = 0.0_f64;
    let mut rng_a = RngState::new(0x5eed_cafe_1234);
    let mut rng_b = RngState::new(0x5eed_cafe_1234);
    let mut rng_mc = RngState::new(0x1234_5678_9abc_def0);

    for _ in 0..trials {
        let mut res_a = Reservoir::new();
        let mut res_b = Reservoir::new();
        for c in fixed_candidates {
            let _ = update_reservoir(&mut res_a, c, &mut rng_a);
            let _ = update_reservoir(&mut res_b, c, &mut rng_b);
        }
        assert_eq!(res_a, res_b);
        assert_eq!(res_a.sample_count, fixed_candidates.len() as u64);
        assert!(res_a.final_weight.is_finite() && res_a.final_weight >= 0.0);
        sum_fixed_r += res_a.estimate_radiance()[0] as f64;

        let mut res_mc = Reservoir::new();
        for _ in 0..4 {
            let idx = (rng_mc.next_u64() as usize) % candidates.len();
            let _ = update_reservoir(&mut res_mc, candidates[idx], &mut rng_mc);
        }
        sum_mc_r += res_mc.estimate_radiance()[0] as f64;
    }

    let mean_fixed_r = (sum_fixed_r / trials as f64) as f32;
    assert!(
        (mean_fixed_r - expected_fixed_mean).abs() < 0.05,
        "expected fixed-set unbiased mean near {expected_fixed_mean}, got {mean_fixed_r}"
    );
    let mean_mc_r = (sum_mc_r / trials as f64) as f32;
    assert!(
        (mean_mc_r - expected_integral_r).abs() < 0.25,
        "expected Monte Carlo unbiased integral near {expected_integral_r}, got {mean_mc_r}"
    );

    let mut dst = Reservoir::new();
    let mut src = Reservoir::new();
    let mut merge_rng = RngState::new(77);
    let _ = update_reservoir(&mut dst, candidates[0], &mut merge_rng);
    let _ = update_reservoir(&mut src, candidates[1], &mut merge_rng);
    let _ = update_reservoir(&mut src, candidates[2], &mut merge_rng);
    let _ = merge_reservoirs(&mut dst, &src, 1.15, &mut merge_rng);
    assert_eq!(dst.sample_count, 3);
    assert!(dst.selected.is_some());
    assert!(dst.final_weight.is_finite() && dst.final_weight > 0.0);

    let w_c = pairwise_mis_weight(1.5, 0.5, 2, 2);
    let w_n = pairwise_mis_weight(0.5, 1.5, 2, 2);
    assert!((0.0..=1.0).contains(&w_c));
    assert!(((w_c + w_n) - 1.0).abs() < 1.0e-5);
    assert_eq!(pairwise_mis_weight(0.0, 0.0, 0, 0), 0.0);
}

#[test]
fn nrc_cache_enforces_capacity_lru_eviction_and_firefly_clamping() {
    let mut cache = NeuralRadianceCacheSim::new(3);
    let k0 = NrcVoxelKey {
        x: 0,
        y: 0,
        z: 0,
        lod: 0,
    };
    let k1 = NrcVoxelKey {
        x: 1,
        y: 0,
        z: 0,
        lod: 0,
    };
    let k2 = NrcVoxelKey {
        x: 2,
        y: 0,
        z: 0,
        lod: 0,
    };
    let k3 = NrcVoxelKey {
        x: 3,
        y: 0,
        z: 0,
        lod: 0,
    };

    cache.update(k0, [1.0, 1.0, 1.0]).expect("valid k0");
    cache.update(k1, [2.0, 2.0, 2.0]).expect("valid k1");
    cache.update(k2, [3.0, 3.0, 3.0]).expect("valid k2");
    assert_eq!(cache.len(), 3);
    let full_vram = cache.estimated_vram_bytes();
    assert!(full_vram > 0);

    // Touch k0 so k1 becomes the least recently used entry.
    assert!(cache.query(k0).is_some());
    // Trigger firefly clamping with an extreme radiance spike.
    cache.update(k3, [500.0, 500.0, 500.0]).expect("valid k3");

    assert_eq!(cache.len(), 3);
    assert_eq!(cache.eviction_count(), 1);
    assert_eq!(cache.estimated_vram_bytes(), full_vram);
    assert!(cache.peek(k1).is_none());
    assert!(cache.peek(k0).is_some());
    let clamped = cache.peek(k3).expect("k3 present");
    assert!(clamped[0] <= 32.1);

    let err = cache
        .update(k0, [f32::NAN, 1.0, 1.0])
        .expect_err("NaN radiance must fail");
    assert!(matches!(err, PathTraceError::InvalidInput(_)));

    let mut zero_cap = NeuralRadianceCacheSim::new(0);
    zero_cap
        .update(k0, [1.0, 1.0, 1.0])
        .expect("zero capacity drops safely");
    assert_eq!(zero_cap.len(), 0);
    assert_eq!(zero_cap.eviction_count(), 1);
}

#[test]
fn bvh_intersects_closest_triangle_and_misses_cleanly() {
    let empty = BvhTree::build(Vec::new());
    assert!(empty.is_empty());
    let ray = Ray::new(
        Vec3::new(0.0, 0.0, -5.0),
        Vec3::new(0.0, 0.0, 1.0),
        0.001,
        100.0,
    );
    assert!(empty.intersect_ray(&ray).is_none());

    let near = Triangle::new(
        Vec3::new(-1.0, -1.0, 2.0),
        Vec3::new(1.0, -1.0, 2.0),
        Vec3::new(0.0, 1.0, 2.0),
        10,
    );
    let far = Triangle::new(
        Vec3::new(-2.0, -2.0, 6.0),
        Vec3::new(2.0, -2.0, 6.0),
        Vec3::new(0.0, 2.0, 6.0),
        20,
    );
    let mut tris = vec![far, near];
    // Add off-axis triangles to force internal BVH splits.
    for i in 0..8 {
        let x = 10.0 + i as f32 * 3.0;
        tris.push(Triangle::new(
            Vec3::new(x, -1.0, 4.0),
            Vec3::new(x + 1.0, -1.0, 4.0),
            Vec3::new(x + 0.5, 1.0, 4.0),
            100 + i,
        ));
    }

    let bvh = BvhTree::build(tris);
    assert_eq!(bvh.triangle_count(), 10);
    assert!(bvh.node_count() > 1);
    assert!(bvh.root_bounds().is_some());

    let hit = bvh.intersect_ray(&ray).expect("should hit near triangle");
    assert_eq!(hit.material_id, 10);
    assert!((hit.t - 7.0).abs() < 1.0e-4);
    assert!((hit.point.z - 2.0).abs() < 1.0e-4);

    let miss_ray = Ray::new(
        Vec3::new(-5.0, 5.0, -5.0),
        Vec3::new(0.0, 0.0, 1.0),
        0.001,
        100.0,
    );
    assert!(bvh.intersect_ray(&miss_ray).is_none());

    let invalid_ray = Ray::new(Vec3::new(0.0, 0.0, 0.0), Vec3::ZERO, 0.0, 10.0);
    assert!(bvh.intersect_ray(&invalid_ray).is_none());
}

#[test]
fn hosiery_ray_bounce_conserves_energy_across_presets_and_hex_pattern() {
    let stretches = [(1.0, 1.0), (1.25, 1.15), (1.6, 1.4)];
    let cosines = [0.05, 0.25, 0.6, 1.0];
    let uvs = [[0.0, 0.0], [1.5, 1.5], [3.2, 1.1]];

    let mut configs = HosieryPreset::ALL
        .into_iter()
        .map(HosieryPreset::optical_params)
        .collect::<Vec<_>>();
    let mut hex = HosieryPreset::FishnetFine.optical_params();
    hex.pattern = PatternKind::FishnetHex;
    configs.push(hex);

    for params in &configs {
        for (su, sv) in stretches {
            for cos_theta in cosines {
                for uv in uvs {
                    let bounce = evaluate_hosiery_ray_bounce(params, su, sv, cos_theta, uv)
                        .expect("valid hosiery bounce");
                    assert!(bounce.transmittance.is_finite() && bounce.transmittance >= 0.0);
                    assert!(bounce.reflectance.is_finite() && bounce.reflectance >= 0.0);
                    assert!(bounce.absorbed.is_finite() && bounce.absorbed >= 0.0);
                    assert!(
                        (0.0..=1.0).contains(&bounce.fishnet_coverage),
                        "coverage out of bounds: {}",
                        bounce.fishnet_coverage
                    );
                    assert!(
                        bounce.reflectance + bounce.transmittance <= 1.0 + 1.0e-5,
                        "energy violation: T={} R={}",
                        bounce.transmittance,
                        bounce.reflectance
                    );
                    assert!(
                        (bounce.energy_sum - 1.0).abs() < 1.0e-4,
                        "energy sum drift: {}",
                        bounce.energy_sum
                    );
                }
            }
        }
    }

    let invalid_stretch = evaluate_hosiery_ray_bounce(&configs[0], 0.0, 1.0, 0.5, [0.0, 0.0])
        .expect_err("zero stretch");
    assert!(matches!(invalid_stretch, PathTraceError::InvalidInput(_)));
    let invalid_cos =
        evaluate_hosiery_ray_bounce(&configs[0], 1.0, 1.0, 1.2, [0.0, 0.0]).expect_err("bad cos");
    assert!(matches!(invalid_cos, PathTraceError::InvalidInput(_)));
}

#[test]
fn frame_and_vram_budget_audits_pass_and_fail_cleanly() {
    let ok_timing = FrameTimingSample {
        total_ms: 14.2,
        bvh_build_ms: 0.8,
        pathtrace_ms: 8.6,
        upscale_ms: 2.4,
        ui_ms: 1.5,
    };
    let ok_vram = VramArenaUsage {
        geometry_mb: 192,
        radiance_cache_mb: 48,
        upscaler_mb: 128,
        textures_mb: 448,
    };
    let pass_report = audit_frame_budget(TargetProfile::Desktop60Hz, &ok_timing, &ok_vram);
    assert!(pass_report.passed);
    assert!(pass_report.frame_within_budget);
    assert!(pass_report.vram_within_budget);
    assert!(pass_report.violations.is_empty());
    assert!((pass_report.frame_headroom_ms - 2.4).abs() < 1.0e-4);

    let slow_timing = FrameTimingSample {
        total_ms: 11.0,
        bvh_build_ms: 1.0,
        pathtrace_ms: 6.0,
        upscale_ms: 2.5,
        ui_ms: 1.5,
    };
    let fail_120 = audit_frame_budget(TargetProfile::Desktop120Hz, &slow_timing, &ok_vram);
    assert!(!fail_120.passed);
    assert!(!fail_120.frame_within_budget);
    assert!(fail_120.vram_within_budget);
    assert!(!fail_120.violations.is_empty());

    let web_vram_over = VramArenaUsage {
        geometry_mb: 40,
        radiance_cache_mb: 8,
        upscaler_mb: 32,
        textures_mb: 128,
    };
    let web_timing = FrameTimingSample {
        total_ms: 22.0,
        bvh_build_ms: 1.0,
        pathtrace_ms: 14.0,
        upscale_ms: 3.0,
        ui_ms: 2.5,
    };
    let fail_web = audit_frame_budget(TargetProfile::MobileWebGpu30Hz, &web_timing, &web_vram_over);
    assert!(!fail_web.passed);
    assert!(fail_web.frame_within_budget);
    assert!(!fail_web.vram_within_budget);
    assert!(fail_web.violations.len() >= 3);

    let bad_timing = FrameTimingSample {
        total_ms: f32::NAN,
        ..ok_timing
    };
    let fail_nan = audit_frame_budget(
        TargetProfile::Handheld60Hz,
        &bad_timing,
        &VramArenaUsage::default(),
    );
    assert!(!fail_nan.passed);
    assert!(!fail_nan.frame_within_budget);
}

#[test]
fn core_contracts_roundtrip_via_serde_json() {
    let caps = HardwareCapabilities {
        api: GraphicsApiKind::Dxr12,
        vram_mb: 12_288,
        rt_cores_tier: CapabilityLevel::Full,
        tensor_ml_tier: CapabilityLevel::Full,
        omm_ser_support: CapabilityLevel::Full,
        max_ray_depth: 4,
        supports_frame_gen: FrameGenSupport::HardwareAssisted,
        features: RtFeatureFlags::COOPERATIVE_MATRIX.union(RtFeatureFlags::FRAME_GEN),
    };
    let plan = select_render_tier(&caps);
    let plan_json = serde_json::to_string(&plan).expect("serialize plan");
    let plan_rt: ef_render_pathtrace::TierSelectionPlan =
        serde_json::from_str(&plan_json).expect("deserialize plan");
    assert_eq!(plan, plan_rt);

    let guide = DemodulatedGuideSet {
        diffuse_luminance: 0.9,
        specular_luminance: 0.3,
        linear_depth: 1.7,
        motion_vector_len: 0.4,
        hosiery_transmittance: 0.55,
        hosiery_coverage: 0.25,
    };
    let upscaled = DlssBackend.reconstruct_frame(&guide);
    let up_json = serde_json::to_string(&upscaled).expect("serialize upscale");
    let up_rt: ef_render_pathtrace::UpscaleResult =
        serde_json::from_str(&up_json).expect("deserialize upscale");
    assert_eq!(upscaled, up_rt);

    let timing = FrameTimingSample {
        total_ms: 12.0,
        bvh_build_ms: 0.6,
        pathtrace_ms: 7.4,
        upscale_ms: 2.0,
        ui_ms: 1.2,
    };
    let vram = VramArenaUsage {
        geometry_mb: 128,
        radiance_cache_mb: 32,
        upscaler_mb: 96,
        textures_mb: 384,
    };
    let report = audit_frame_budget(TargetProfile::Desktop60Hz, &timing, &vram);
    let rep_json = serde_json::to_string(&report).expect("serialize report");
    let rep_rt: ef_render_pathtrace::FrameBudgetReport =
        serde_json::from_str(&rep_json).expect("deserialize report");
    assert_eq!(report, rep_rt);
}
