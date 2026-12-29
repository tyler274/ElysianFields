#![forbid(unsafe_code)]
//! Integration QA tests for `ef-render-pathtrace`.

use ef_render_pathtrace::{
    CapabilityLevel, CompactDualTlasReservoir, DemodulatedGuideSet, DlssBackend, FrameBudgetReport,
    FrameGenSupport, FrameTimingSample, FsrBackend, GraphicsApiKind, HardwareCapabilities,
    NEURAL_PT_BPS_SCALE, NRC_ENTRY_VRAM_BYTES, NeuralPtPolicyError, NeuralRadianceCacheSim,
    NrcVoxelKey, OpenSvgfBackend, PathSample, PathTraceError, RenderTier, Reservoir, RngState,
    RtFeatureFlags, SemanticMaterialGuideClass, SvgfEdgeParams, TargetProfile, TierSelectionPlan,
    UpscalerBackend, VramArenaUsage, XeSsBackend, audit_frame_budget,
    blend_radiance_style_lock_bps_pure, compute_svgf_edge_weight, merge_reservoirs,
    pairwise_mis_weight, select_render_tier, update_reservoir, validate_dual_tlas_reservoir,
};

fn base_caps(api: GraphicsApiKind) -> HardwareCapabilities {
    HardwareCapabilities {
        api,
        vram_mb: 12_288,
        rt_cores_tier: CapabilityLevel::Full,
        tensor_ml_tier: CapabilityLevel::Full,
        omm_ser_support: CapabilityLevel::Full,
        max_ray_depth: u8::MAX,
        supports_frame_gen: FrameGenSupport::HardwareAssisted,
        features: RtFeatureFlags::RAY_QUERY
            .union(RtFeatureFlags::COOPERATIVE_MATRIX)
            .union(RtFeatureFlags::FRAME_GEN),
    }
}

#[test]
fn ray_budget_and_bounce_clamping_across_tiers_and_profiles() {
    let t0 = select_render_tier(&base_caps(GraphicsApiKind::SoftwareHeadless));
    assert_eq!(t0.tier, RenderTier::Tier0Headless);
    assert_eq!(t0.max_bounces, 0);

    let t4 = select_render_tier(&base_caps(GraphicsApiKind::WebGpuCompute));
    assert_eq!(t4.tier, RenderTier::Tier4MobileWebGpu);
    assert_eq!(t4.max_bounces, 1);

    let t3 = select_render_tier(&base_caps(GraphicsApiKind::Dxr12));
    assert_eq!(t3.tier, RenderTier::Tier3NeuralAssisted);
    assert_eq!(t3.max_bounces, 6);

    let t1 = select_render_tier(&HardwareCapabilities {
        tensor_ml_tier: CapabilityLevel::Basic,
        ..base_caps(GraphicsApiKind::VulkanRayQuery)
    });
    assert_eq!(t1.tier, RenderTier::Tier1DesktopPathTrace);
    assert_eq!(t1.max_bounces, 4);

    let t2 = select_render_tier(&HardwareCapabilities {
        rt_cores_tier: CapabilityLevel::Basic,
        ..base_caps(GraphicsApiKind::VulkanRayQuery)
    });
    assert_eq!(t2.tier, RenderTier::Tier2HybridUpscaled);
    assert_eq!(t2.max_bounces, 2);

    // Zero depth stays safe across tiers.
    let t1_zero = select_render_tier(&HardwareCapabilities {
        tensor_ml_tier: CapabilityLevel::Basic,
        max_ray_depth: 0,
        ..base_caps(GraphicsApiKind::VulkanRayQuery)
    });
    assert_eq!(t1_zero.max_bounces, 1);

    // Pass sum overrun caught even if total_ms appears within target.
    let hidden_overrun = FrameTimingSample {
        total_ms: 5.0,
        bvh_build_ms: 2.0,
        pathtrace_ms: 5.0,
        upscale_ms: 2.0,
        ui_ms: 1.0,
    };
    let report = audit_frame_budget(
        TargetProfile::Desktop120Hz,
        &hidden_overrun,
        &VramArenaUsage::default(),
    );
    assert!(!report.frame_within_budget);
    assert!(!report.passed);
    assert_eq!(report.observed_frame_ms, 10.0);
    assert!(report.violations.iter().all(|v| v.is_ascii()));

    // Non-finite and negative timings fail closed.
    for bad_ms in [f32::NAN, f32::INFINITY, -0.5] {
        let bad = FrameTimingSample {
            total_ms: bad_ms,
            bvh_build_ms: 1.0,
            pathtrace_ms: 1.0,
            upscale_ms: 1.0,
            ui_ms: 1.0,
        };
        let r = audit_frame_budget(TargetProfile::Desktop60Hz, &bad, &VramArenaUsage::default());
        assert!(!r.frame_within_budget);
        assert!(!r.passed);
        assert!(r.observed_frame_ms.is_nan());
    }

    // Handheld and WebGPU strictly enforce zero radiance-cache VRAM.
    let nrc_vram = VramArenaUsage {
        radiance_cache_mb: 1,
        ..VramArenaUsage::default()
    };
    let ok_timing = FrameTimingSample {
        total_ms: 4.0,
        bvh_build_ms: 1.0,
        pathtrace_ms: 1.0,
        upscale_ms: 1.0,
        ui_ms: 1.0,
    };
    for profile in [TargetProfile::Handheld60Hz, TargetProfile::MobileWebGpu30Hz] {
        assert_eq!(profile.max_radiance_cache_mb(), 0);
        let r = audit_frame_budget(profile, &ok_timing, &nrc_vram);
        assert!(!r.vram_within_budget);
        assert!(!r.passed);
    }
}

#[test]
fn denoiser_svgf_and_restir_config_invariants() {
    let adversarial = DemodulatedGuideSet {
        diffuse_luminance: f32::NAN,
        specular_luminance: -5.0,
        linear_depth: f32::INFINITY,
        motion_vector_len: 3.5,
        hosiery_transmittance: 2.0,
        hosiery_coverage: 0.5,
    };
    let backends: [&dyn UpscalerBackend; 4] =
        [&DlssBackend, &FsrBackend, &XeSsBackend, &OpenSvgfBackend];
    for backend in backends {
        let res = backend.reconstruct_frame(&adversarial);
        assert_eq!(res.backend, backend.kind());
        assert!(res.diffuse_reconstructed.is_finite() && res.diffuse_reconstructed >= 0.0);
        assert!(res.specular_reconstructed.is_finite() && res.specular_reconstructed >= 0.0);
        assert!(res.combined_luminance.is_finite() && res.combined_luminance >= 0.0);
        assert!((0.0..=1.0).contains(&res.history_weight));
        assert!(res.disocclusion_triggered);
    }

    // Identical guide samples yield weight 1.0; degenerate sigmas stay bounded in 0.0..=1.0.
    let clean = DemodulatedGuideSet {
        diffuse_luminance: 1.2,
        specular_luminance: 0.4,
        linear_depth: 2.5,
        motion_vector_len: 0.2,
        hosiery_transmittance: 0.1,
        hosiery_coverage: 0.2,
    };
    assert!(
        (compute_svgf_edge_weight(&SvgfEdgeParams::default(), &clean, &clean) - 1.0).abs() < 1e-6
    );
    let deg_params = SvgfEdgeParams {
        sigma_depth: 0.0,
        sigma_luminance: -1.0,
        sigma_hosiery_coverage: f32::NAN,
        sigma_motion: 0.0,
    };
    let w = compute_svgf_edge_weight(&deg_params, &clean, &adversarial);
    assert!(w.is_finite() && (0.0..=1.0).contains(&w));

    // ReSTIR reservoir & MIS sanitize NaN/Inf/zero/negative PDFs and Jacobians.
    let mut rng = RngState::new(0x5EED_0001);
    let mut res = Reservoir::new();
    let bad_sample = PathSample {
        radiance: [f32::NAN, 1.0, 1.0],
        target_pdf: f32::INFINITY,
        source_pdf: 0.0,
        sample_id: 9,
    };
    assert!(!update_reservoir(&mut res, bad_sample, &mut rng));
    assert!(res.final_weight.is_finite() && res.final_weight >= 0.0);
    assert!(!merge_reservoirs(
        &mut res,
        &Reservoir::new(),
        f32::NAN,
        &mut rng
    ));
    assert_eq!(pairwise_mis_weight(0.0, 0.0, 0, 0), 0.0);
    assert_eq!(pairwise_mis_weight(f32::NAN, 1.0, 4, 4), 0.0);
    let mis = pairwise_mis_weight(2.0, 1.0, 3, 2);
    assert!(mis.is_finite() && (0.0..=1.0).contains(&mis));

    // Dual-TLAS reservoir rejects non-zero reserved_flags; zero-weight entry passes.
    let mut dual = CompactDualTlasReservoir {
        sample_id: 7,
        tlas_pair_epoch: 1,
        m_count: 0,
        weight_sum_micro: 0,
        target_pdf_micro: 0,
        mis_weight_bps: 5_000,
        semantic_class_id: SemanticMaterialGuideClass::Default.id(),
        spatial_radius_halved: 0,
        reserved_flags: 0,
        jacobian_micro: 0,
    };
    assert!(validate_dual_tlas_reservoir(&dual).is_ok());
    dual.reserved_flags = 0x10;
    assert_eq!(
        validate_dual_tlas_reservoir(&dual),
        Err(NeuralPtPolicyError::NonZeroReservedFlags { flags: 0x10 })
    );

    // Style-lock blend clamps > 10_000 bps and stays bounded at u64::MAX without overflow.
    assert_eq!(
        blend_radiance_style_lock_bps_pure(u64::MAX, u64::MAX, NEURAL_PT_BPS_SCALE + 500),
        u64::MAX
    );
    let mid = blend_radiance_style_lock_bps_pure(1_000, u64::MAX, 5_000);
    assert!((1_000..=u64::MAX).contains(&mid));
}

#[test]
fn deterministic_resampling_nrc_lru_and_json_roundtrip() {
    let run = |seed: u64| {
        let mut rng = RngState::new(seed);
        let mut r1 = Reservoir::new();
        let mut r2 = Reservoir::new();
        for i in 0_u64..8 {
            let s = PathSample {
                radiance: [0.5 + i as f32 * 0.2, 0.4, 0.8],
                target_pdf: 1.0 + i as f32 * 0.1,
                source_pdf: 0.5,
                sample_id: i,
            };
            if i < 4 {
                let _ = update_reservoir(&mut r1, s, &mut rng);
            } else {
                let _ = update_reservoir(&mut r2, s, &mut rng);
            }
        }
        let _ = merge_reservoirs(&mut r1, &r2, 1.0, &mut rng);
        r1
    };
    let a = run(0xABCD_1234);
    let b = run(0xABCD_1234);
    assert_eq!(a, b);
    assert_eq!(a.estimate_radiance(), b.estimate_radiance());

    // NRC validation, capacity=0, firefly clamping, and query-vs-peek LRU order.
    let mut zero_cap = NeuralRadianceCacheSim::new(0);
    let k0 = NrcVoxelKey {
        x: 0,
        y: 0,
        z: 0,
        lod: 0,
    };
    zero_cap.update(k0, [1.0, 1.0, 1.0]).expect("zero cap ok");
    assert_eq!(zero_cap.len(), 0);
    assert_eq!(zero_cap.eviction_count(), 1);

    let mut nrc = NeuralRadianceCacheSim::new(2);
    assert_eq!(
        nrc.update(k0, [f32::NAN, 0.0, 0.0]),
        Err(PathTraceError::InvalidInput(
            "NRC radiance update must be finite and non-negative"
        ))
    );
    let k1 = NrcVoxelKey { x: 1, ..k0 };
    let k2 = NrcVoxelKey { x: 2, ..k0 };
    nrc.update(k0, [100.0, 100.0, 100.0]).expect("k0");
    let clamped = nrc.peek(k0).expect("k0 present");
    let lum = 0.2126 * clamped[0] + 0.7152 * clamped[1] + 0.0722 * clamped[2];
    assert!(lum <= 32.001);

    nrc.update(k1, [1.0, 2.0, 3.0]).expect("k1");
    assert_eq!(nrc.estimated_vram_bytes(), 2 * NRC_ENTRY_VRAM_BYTES);
    // Query refreshes k0 so k1 becomes the LRU victim.
    assert!(nrc.query(k0).is_some());
    nrc.update(k2, [4.0, 5.0, 6.0]).expect("k2");
    assert!(nrc.peek(k0).is_some());
    assert!(nrc.peek(k1).is_none());
    assert!(nrc.peek(k2).is_some());
    assert_eq!(nrc.eviction_count(), 1);

    // Deterministic pure-ASCII JSON round-trips.
    let plan = select_render_tier(&base_caps(GraphicsApiKind::Dxr12));
    let plan_json_a = serde_json::to_string(&plan).expect("plan json a");
    let plan_json_b = serde_json::to_string(&plan).expect("plan json b");
    assert!(plan_json_a.is_ascii());
    assert_eq!(plan_json_a, plan_json_b);
    let plan_rt: TierSelectionPlan = serde_json::from_str(&plan_json_a).expect("plan roundtrip");
    assert_eq!(plan_rt, plan);

    let budget_report = audit_frame_budget(
        TargetProfile::Desktop60Hz,
        &FrameTimingSample {
            total_ms: 8.0,
            bvh_build_ms: 1.0,
            pathtrace_ms: 4.0,
            upscale_ms: 2.0,
            ui_ms: 1.0,
        },
        &VramArenaUsage {
            geometry_mb: 64,
            radiance_cache_mb: 16,
            upscaler_mb: 32,
            textures_mb: 128,
        },
    );
    let budget_json = serde_json::to_string(&budget_report).expect("budget json");
    assert!(budget_json.is_ascii());
    let budget_rt: FrameBudgetReport =
        serde_json::from_str(&budget_json).expect("budget roundtrip");
    assert_eq!(budget_rt, budget_report);
}
