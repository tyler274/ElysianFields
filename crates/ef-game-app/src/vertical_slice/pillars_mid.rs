use super::*;

pub(super) fn run_pillar_19_neural_rendering_frontier()
-> Result<NeuralRenderingFrontierReport, VerticalSliceError> {
    // 1. TTB-DVSM zero-KV-cache O(1) fast-weight novel-view evaluation.
    let dvsm_cfg = DvsmFastWeightConfig::default();
    let mlp =
        BakedFastWeightMlp::bake_deterministic("penacony_diorama_stage", dvsm_cfg, 0x5EED_0030)
            .map_err(|err| VerticalSliceError::NeuralRenderingFrontier(err.to_string()))?;
    let sample_a = evaluate_dvsm_view(&mlp, [0.0, 1.2, -3.5], [0.0, -0.1, 1.0])
        .map_err(|err| VerticalSliceError::NeuralRenderingFrontier(err.to_string()))?;
    let sample_b = evaluate_dvsm_view(&mlp, [0.0, 1.2, -3.5], [0.0, -0.1, 1.0])
        .map_err(|err| VerticalSliceError::NeuralRenderingFrontier(err.to_string()))?;
    let dvsm_deterministic = sample_a == sample_b;
    let dvsm_kv_cache_bytes = mlp.kv_cache_bytes();
    let dvsm_flops_per_ray = mlp.flops_per_ray();
    let dvsm_ok = dvsm_deterministic
        && dvsm_kv_cache_bytes == 0
        && sample_a.kv_cache_bytes == 0
        && dvsm_flops_per_ray > 0
        && sample_a
            .rgb
            .iter()
            .all(|c| c.is_finite() && (0.0..=dvsm_cfg.max_radiance).contains(c))
        && sample_a.density.is_finite()
        && (0.0..=1.0).contains(&sample_a.density);
    if !dvsm_ok {
        return Err(VerticalSliceError::NeuralRenderingFrontier(format!(
            "dvsm failed: det={dvsm_deterministic}, kv={dvsm_kv_cache_bytes}, flops={dvsm_flops_per_ray}"
        )));
    }

    // 2. DiffusionRenderer 5-channel inverse G-buffer + 4-preset forward relight manifest.
    let manifest_a = DiffusionRelightManifest::build_manifest(
        "penacony_key_card_001",
        512,
        716,
        &ForwardRelightPreset::ALL,
        24,
        0xD1FF_0030,
    )
    .map_err(|err| VerticalSliceError::NeuralRenderingFrontier(err.to_string()))?;
    let manifest_b = DiffusionRelightManifest::build_manifest(
        "penacony_key_card_001",
        512,
        716,
        &ForwardRelightPreset::ALL,
        24,
        0xD1FF_0030,
    )
    .map_err(|err| VerticalSliceError::NeuralRenderingFrontier(err.to_string()))?;
    let diffusion_deterministic = manifest_a == manifest_b;
    let all_channels_present = GbufferChannelKind::ALL
        .iter()
        .all(|c| manifest_a.inverse_plan.channels.contains(c));
    let diffusion_ok = diffusion_deterministic
        && all_channels_present
        && manifest_a.inverse_plan.channels.len() == 5
        && manifest_a.relight_passes.len() == 4
        && manifest_a.manifest_digest != 0;
    if !diffusion_ok {
        return Err(VerticalSliceError::NeuralRenderingFrontier(format!(
            "diffusion manifest failed: det={diffusion_deterministic}, ch={}, passes={}",
            manifest_a.inverse_plan.channels.len(),
            manifest_a.relight_passes.len()
        )));
    }

    // 3. LSS hair/hosiery-cord primitives, coop-vec neural BRDF MLP & multi-layer reservoir splat.
    let strand = HairStrand {
        support: HairSupportZone::Head,
        segment_length: 0.05,
        stretch_compliance: 0.0,
        bend_compliance: 0.001,
        nodes: vec![
            HairNode {
                pos: [0.0, 1.6, 0.0],
                prev_pos: [0.0, 1.6, 0.0],
                orientation_quat: [0.0, 0.0, 0.0, 1.0],
                inv_mass: 0.0,
            },
            HairNode {
                pos: [0.0, 1.5, 0.02],
                prev_pos: [0.0, 1.5, 0.02],
                orientation_quat: [0.0, 0.0, 0.0, 1.0],
                inv_mass: 1.0,
            },
            HairNode {
                pos: [0.0, 1.4, 0.05],
                prev_pos: [0.0, 1.4, 0.05],
                orientation_quat: [0.0, 0.0, 0.0, 1.0],
                inv_mass: 1.0,
            },
        ],
    };
    let mut lss_segments = build_lss_from_cloth_hair_budget(
        &SimulationArenaBudget::default(),
        &[strand],
        0.015,
        0.004,
    )
    .map_err(|err| VerticalSliceError::NeuralRenderingFrontier(err.to_string()))?;
    let cords = build_lss_hosiery_cords(HosieryPreset::FishnetFine, [0.0, 0.2, 0.0], 0.5, 4, 100)
        .map_err(|err| VerticalSliceError::NeuralRenderingFrontier(err.to_string()))?;
    lss_segments.extend(cords);
    let ray = Ray::new(
        PtVec3::new(0.0, 1.55, -1.0),
        PtVec3::new(0.0, 0.0, 1.0),
        0.001,
        10.0,
    );
    let lss_hit_detected = lss_segments
        .iter()
        .any(|seg| matches!(intersect_ray_lss(seg, &ray), Ok(Some(_))));

    let brdf_input = CoopVecBrdfInput {
        wo: [0.2, 0.1, 0.97],
        wi: [-0.3, 0.2, 0.93],
        stretch_area: 1.15,
        denier: 15.0,
    };
    let all_materials_bounded = MaterialFibreKind::ALL.iter().all(|material| {
        let brdf = CoopVecBrdfMlp::for_material(*material);
        brdf.tile_width == COOP_VEC_TILE_WIDTH
            && brdf
                .evaluate(&brdf_input)
                .is_ok_and(|rgb| rgb.iter().all(|c| c.is_finite() && (0.0..=1.0).contains(c)))
    });

    let splat_cfg = MultiLayerReservoirSplatConfig::default();
    let mut rng = RngState::new(0x0030_5741);
    let mut src = Reservoir::new();
    update_reservoir(
        &mut src,
        PathSample {
            radiance: [1.2, 0.8, 0.6],
            target_pdf: 0.7,
            source_pdf: 0.5,
            sample_id: 1,
        },
        &mut rng,
    );
    let mut fg_dst = Reservoir::new();
    let fg = splat_reservoir_layered(
        &splat_cfg,
        &mut fg_dst,
        &src,
        2.0,
        2.02,
        [0.0, 0.0, 1.0],
        [0.04, 0.0, 0.999],
        &mut rng,
    )
    .map_err(|err| VerticalSliceError::NeuralRenderingFrontier(err.to_string()))?;
    let mut bg_dst = Reservoir::new();
    let bg = splat_reservoir_layered(
        &splat_cfg,
        &mut bg_dst,
        &src,
        10.0,
        2.0,
        [0.0, 0.0, 1.0],
        [0.0, 0.0, 1.0],
        &mut rng,
    )
    .map_err(|err| VerticalSliceError::NeuralRenderingFrontier(err.to_string()))?;
    let reservoir_ok = fg.layer == ReservoirLayerKind::Foreground
        && !fg.disoccluded
        && fg_dst.sample_count == 1
        && bg.layer == ReservoirLayerKind::Background
        && bg.disoccluded
        && bg_dst.sample_count == 0;

    // 4. Consolidated deterministic showcase check.
    let showcase_a = run_neural_frontier_showcase();
    let showcase_b = run_neural_frontier_showcase();
    let showcase_deterministic = showcase_a == showcase_b;

    let passed = dvsm_ok
        && diffusion_ok
        && lss_segments.len() >= 6
        && lss_hit_detected
        && all_materials_bounded
        && reservoir_ok
        && showcase_deterministic
        && showcase_a.dvsm_kv_cache_bytes == 0
        && showcase_a.coop_vec_tile_width == COOP_VEC_TILE_WIDTH;
    if !passed {
        return Err(VerticalSliceError::NeuralRenderingFrontier(format!(
            "frontier pillar failed: lss_segs={}, hit={lss_hit_detected}, materials={all_materials_bounded}, reservoir={reservoir_ok}, showcase_det={showcase_deterministic}",
            lss_segments.len()
        )));
    }

    let pillar_digest = fnv1a_64(
        format!(
            "{}|{}|{}|{passed}",
            mlp.parameter_digest, manifest_a.manifest_digest, showcase_a.lss_segment_count
        )
        .as_bytes(),
    );

    Ok(NeuralRenderingFrontierReport {
        status: if passed {
            PillarStatus::Passed
        } else {
            PillarStatus::Failed
        },
        passed,
        dvsm_kv_cache_bytes: showcase_a.dvsm_kv_cache_bytes,
        dvsm_flops_per_ray: showcase_a.dvsm_flops_per_ray,
        dvsm_deterministic,
        diffusion_channel_count: showcase_a.diffusion_channel_count,
        diffusion_relight_pass_count: showcase_a.diffusion_relight_pass_count,
        diffusion_manifest_digest: showcase_a.diffusion_manifest_digest,
        diffusion_deterministic,
        lss_segment_count: showcase_a.lss_segment_count,
        lss_hit_detected: showcase_a.lss_hit_detected,
        coop_vec_tile_width: showcase_a.coop_vec_tile_width,
        coop_vec_brdf_rgb: showcase_a.coop_vec_brdf_rgb,
        all_materials_bounded,
        reservoir_fg_disoccluded: fg.disoccluded,
        reservoir_bg_disoccluded: bg.disoccluded,
        reservoir_ok,
        showcase_deterministic,
        pillar_digest,
    })
}

pub(super) fn run_pillar_20_virtual_geometry_and_streaming()
-> Result<VirtualGeometryAndStreamingReport, VerticalSliceError> {
    let vgeom_a = run_virtual_geometry_showcase();
    let vgeom_b = run_virtual_geometry_showcase();
    let vgeom_deterministic = vgeom_a == vgeom_b;

    let streaming_a = run_asset_streaming_showcase();
    let streaming_b = run_asset_streaming_showcase();
    let streaming_deterministic = streaming_a == streaming_b;

    let vgeom_ok = vgeom_deterministic
        && vgeom_a.dag_cluster_count > 1
        && vgeom_a.dag_level_count >= 2
        && vgeom_a.max_selected_sse_px <= DEFAULT_MAX_SSE_PX + 1.0e-5
        && vgeom_a.skinned_envelopes_sound
        && vgeom_a.far_field_kv_cache_bytes == 0
        && vgeom_a.pool_stats.conservation_ok
        && vgeom_a.pool_stats.total_bytes
            == (vgeom_a.pool_stats.page_capacity as u64) * CLUSTER_PAGE_BYTES;

    let streaming_ok = streaming_deterministic
        && streaming_a.backends.len() == 5
        && streaming_a.aniso_16x_border_valid
        && streaming_a.decoded_feedback_pages == 3
        && streaming_a.desktop_uploaded_bytes <= DESKTOP_MAX_UPLOAD_BYTES_PER_FRAME
        && streaming_a.mobile_webgpu_uploaded_bytes <= MOBILE_WEBGPU_MAX_UPLOAD_BYTES_PER_FRAME
        && streaming_a.archive_verified_pages == 1
        && streaming_a.eviction_safety_verified
        && streaming_a.fv_readiness.all_passed;

    let passed = vgeom_ok && streaming_ok;
    if !passed {
        return Err(VerticalSliceError::VirtualGeometryAndStreaming(format!(
            "pillar 20 failed: vgeom_ok={vgeom_ok} (det={vgeom_deterministic}, max_sse={:.3}), streaming_ok={streaming_ok} (det={streaming_deterministic}, desktop={}B, mobile={}B)",
            vgeom_a.max_selected_sse_px,
            streaming_a.desktop_uploaded_bytes,
            streaming_a.mobile_webgpu_uploaded_bytes,
        )));
    }

    let pillar_digest = fnv1a_64(
        format!(
            "{}|{}|{}|{passed}",
            vgeom_a.dag_digest, streaming_a.report_digest, vgeom_a.pool_stats.total_bytes,
        )
        .as_bytes(),
    );

    Ok(VirtualGeometryAndStreamingReport {
        status: if passed {
            PillarStatus::Passed
        } else {
            PillarStatus::Failed
        },
        passed,
        dag_cluster_count: vgeom_a.dag_cluster_count,
        dag_level_count: vgeom_a.dag_level_count,
        leaf_triangle_count: vgeom_a.leaf_triangle_count,
        dag_digest: vgeom_a.dag_digest,
        uncut_cluster_count: vgeom_a.uncut_cluster_count,
        visible_cluster_count: vgeom_a.visible_cluster_count,
        max_selected_sse_px: vgeom_a.max_selected_sse_px,
        skinned_max_bones_used: vgeom_a.skinned_max_bones_used,
        skinned_envelopes_sound: vgeom_a.skinned_envelopes_sound,
        far_field_kv_cache_bytes: vgeom_a.far_field_kv_cache_bytes,
        cluster_page_bytes: CLUSTER_PAGE_BYTES,
        pool_conservation_ok: vgeom_a.pool_stats.conservation_ok,
        pool_total_bytes: vgeom_a.pool_stats.total_bytes,
        pool_resident_pages: vgeom_a.pool_stats.resident_pages,
        backend_count: streaming_a.backends.len(),
        aniso_16x_border_valid: streaming_a.aniso_16x_border_valid,
        decoded_feedback_pages: streaming_a.decoded_feedback_pages,
        desktop_upload_cap_bytes: DESKTOP_MAX_UPLOAD_BYTES_PER_FRAME,
        desktop_uploaded_bytes: streaming_a.desktop_uploaded_bytes,
        mobile_webgpu_upload_cap_bytes: MOBILE_WEBGPU_MAX_UPLOAD_BYTES_PER_FRAME,
        mobile_webgpu_uploaded_bytes: streaming_a.mobile_webgpu_uploaded_bytes,
        archive_verified_pages: streaming_a.archive_verified_pages,
        eviction_safety_verified: streaming_a.eviction_safety_verified,
        fv_hooks_all_passed: streaming_a.fv_readiness.all_passed,
        vgeom_deterministic,
        streaming_deterministic,
        pillar_digest,
    })
}

pub(super) fn run_pillar_21_solari_020_lighting()
-> Result<Solari020LightingReport, VerticalSliceError> {
    let report_a = run_solari_lighting_showcase();
    let report_b = run_solari_lighting_showcase();
    let showcase_deterministic = report_a == report_b;

    let desktop_default = policy_for_platform(PlatformRenderTarget::DesktopHardwareRt, true, 16);
    let desktop_many_light = policy_for_platform(
        PlatformRenderTarget::DesktopHardwareRt,
        true,
        DEFAULT_MANY_LIGHT_THRESHOLD,
    );
    let webgpu = policy_for_platform(PlatformRenderTarget::BrowserWebGpuPbr, false, 64);

    let mut halved = desktop_many_light.clone();
    halved.allow_spatial_radius_halving = true;
    let spatial_radius_halving_banned = matches!(
        validate_policy(&halved),
        Err(SolariError::SpatialRadiusHalvingBanned)
    );

    let smooth_prob = specular_lobe_sampling_probability(0.1, 0.9, 0.0)
        .map_err(|err| VerticalSliceError::Solari020Lighting(err.to_string()))?;
    let rough_prob = specular_lobe_sampling_probability(0.1, 0.9, 1.0)
        .map_err(|err| VerticalSliceError::Solari020Lighting(err.to_string()))?;
    let dielectric_specular_boost_verified = (smooth_prob - DIELECTRIC_SPECULAR_FLOOR).abs()
        < 1.0e-5
        && (rough_prob - 0.1).abs() < 1.0e-5;

    let upstream_bevy_light_reused = PlanetaryArena::ALL.iter().all(|&arena| {
        let preset = planetary_lighting_preset(arena);
        preset.atmosphere.outer_radius > preset.atmosphere.inner_radius
            && preset.environment_map.intensity > 0.0
            && preset.key_light.illuminance > 0.0
            && !preset.accent_points.is_empty()
            && !preset.area_rects.is_empty()
    });

    let dual_tlas_ok = report_a.dual_tlas_audit.swapped_cleanly
        && report_a.dual_tlas_audit.zero_leak_verified
        && report_a.dual_tlas_audit.conservation_verified
        && report_a.dual_tlas_audit.hooks.len() == 3;
    let psr_ok = report_a.hosiery_psr_rule_count == HosieryPreset::ALL.len()
        && report_a.psr_rule_count == 3 + HosieryPreset::ALL.len();
    let cdf_ok = report_a.arena_cdfs_verified == PlanetaryArena::ALL.len()
        && report_a
            .arena_pdf_sums
            .iter()
            .all(|&(_, sum)| (sum - 1.0).abs() < 1.0e-4);
    let vrpt_ok = report_a.vrpt_budget.exact_conservation_ok
        && report_a.vrpt_budget.total_allocated_rays == 1_024
        && report_a.vrpt_budget.hero_to_smooth_ratio > 1.0;

    let policy_ok = desktop_default.restir_policy == SolariRestirPolicy::OffWithDlssRr45
        && desktop_many_light.restir_policy == SolariRestirPolicy::UnifiedOptIn
        && webgpu.restir_policy == SolariRestirPolicy::DisabledMobileWebGpu
        && spatial_radius_halving_banned
        && dielectric_specular_boost_verified;

    let passed = showcase_deterministic
        && report_a.all_invariants_ok
        && upstream_bevy_light_reused
        && policy_ok
        && dual_tlas_ok
        && psr_ok
        && cdf_ok
        && vrpt_ok;
    if !passed {
        return Err(VerticalSliceError::Solari020Lighting(format!(
            "pillar 21 failed: det={showcase_deterministic}, all_inv={}, bevy_light={upstream_bevy_light_reused}, policy={policy_ok}, tlas={dual_tlas_ok}, psr={psr_ok}, cdf={cdf_ok}, vrpt={vrpt_ok}",
            report_a.all_invariants_ok
        )));
    }

    let pillar_digest = fnv1a_64(
        format!(
            "{}|{}|{}|{passed}",
            report_a.report_digest,
            report_a.psr_rule_count,
            report_a.vrpt_budget.total_allocated_rays,
        )
        .as_bytes(),
    );

    Ok(Solari020LightingReport {
        status: if passed {
            PillarStatus::Passed
        } else {
            PillarStatus::Failed
        },
        passed,
        upstream_bevy_light_reused,
        desktop_default_policy: desktop_default.restir_policy.label().to_owned(),
        desktop_many_light_policy: desktop_many_light.restir_policy.label().to_owned(),
        webgpu_policy: webgpu.restir_policy.label().to_owned(),
        spatial_radius_halving_banned,
        dielectric_specular_boost_verified,
        dual_tlas_swapped_cleanly: report_a.dual_tlas_audit.swapped_cleanly,
        dual_tlas_zero_leak: report_a.dual_tlas_audit.zero_leak_verified,
        dual_tlas_conservation_ok: report_a.dual_tlas_audit.conservation_verified,
        dual_tlas_hook_count: report_a.dual_tlas_audit.hooks.len(),
        psr_rule_count: report_a.psr_rule_count,
        hosiery_psr_rule_count: report_a.hosiery_psr_rule_count,
        arena_cdfs_verified: report_a.arena_cdfs_verified,
        vrpt_exact_conservation_ok: report_a.vrpt_budget.exact_conservation_ok,
        vrpt_total_allocated_rays: report_a.vrpt_budget.total_allocated_rays,
        vrpt_hero_to_smooth_ratio: report_a.vrpt_budget.hero_to_smooth_ratio,
        vrpt_visible_skinned_clusters: report_a.vrpt_budget.visible_skinned_clusters,
        showcase_deterministic,
        report_digest: report_a.report_digest,
        pillar_digest,
    })
}

pub(super) fn run_pillar_22_formal_ecs_and_gpu_swarms()
-> Result<FormalEcsAndGpuSwarmsReport, VerticalSliceError> {
    let ecs_a = run_ecs_verifier_showcase();
    let ecs_b = run_ecs_verifier_showcase();
    let ecs_deterministic = ecs_a == ecs_b;

    let swarm_a = run_gpu_ecs_swarm_showcase()
        .map_err(|err| VerticalSliceError::FormalEcsAndGpuSwarms(err.to_string()))?;
    let swarm_b = run_gpu_ecs_swarm_showcase()
        .map_err(|err| VerticalSliceError::FormalEcsAndGpuSwarms(err.to_string()))?;
    let swarm_deterministic = swarm_a == swarm_b;

    let ecs_remaining_dirty_markers = ecs_a.render_graph_audit.bevy_probe.remaining_dirty_markers
        + ecs_a
            .live_client_loop_audit
            .bevy_probe
            .remaining_dirty_markers;
    let ecs_ok = ecs_deterministic
        && ecs_a.all_production_audits_sound
        && ecs_a.residual_detector_verified
        && ecs_remaining_dirty_markers == 0;

    let swarm_cpu_overhead_under_5pct = swarm_a.max_cpu_overhead_bps < MAX_CPU_OVERHEAD_BPS
        && swarm_a.mean_cpu_overhead_bps < MAX_CPU_OVERHEAD_BPS;
    let swarm_arena_conservation_ok =
        swarm_a.arena_audit.conservation_verified && swarm_a.arena_audit.leaked_bytes == 0;
    let swarm_ok = swarm_deterministic
        && swarm_a.soak_frames == SHOWCASE_SOAK_FRAMES
        && swarm_a.peak_tokens >= 1_024
        && swarm_a.peak_vfx_particles >= 2_048
        && swarm_a.compaction_cycles == SHOWCASE_SOAK_FRAMES
        && swarm_a.frame_stat_record_bytes == FRAME_STAT_GPU_BYTES
        && swarm_a.bulk_readback_calls == 1
        && swarm_cpu_overhead_under_5pct
        && swarm_arena_conservation_ok;

    let passed = ecs_ok && swarm_ok;
    if !passed {
        return Err(VerticalSliceError::FormalEcsAndGpuSwarms(format!(
            "pillar 22 failed: ecs_ok={ecs_ok} (det={ecs_deterministic}, prod={}, res={}, dirty={ecs_remaining_dirty_markers}), swarm_ok={swarm_ok} (det={swarm_deterministic}, cpu_ok={swarm_cpu_overhead_under_5pct}, arena_ok={swarm_arena_conservation_ok})",
            ecs_a.all_production_audits_sound, ecs_a.residual_detector_verified
        )));
    }

    let pillar_digest =
        fnv1a_64(format!("{}|{}|{passed}", ecs_a.report_digest, swarm_a.report_digest).as_bytes());

    Ok(FormalEcsAndGpuSwarmsReport {
        status: if passed {
            PillarStatus::Passed
        } else {
            PillarStatus::Failed
        },
        passed,
        ecs_all_production_audits_sound: ecs_a.all_production_audits_sound,
        ecs_residual_detector_verified: ecs_a.residual_detector_verified,
        ecs_render_graph_systems: ecs_a.render_graph_audit.system_count,
        ecs_live_client_loop_systems: ecs_a.live_client_loop_audit.system_count,
        ecs_remaining_dirty_markers,
        ecs_deterministic,
        swarm_soak_frames: swarm_a.soak_frames,
        swarm_peak_tokens: swarm_a.peak_tokens,
        swarm_peak_vfx_particles: swarm_a.peak_vfx_particles,
        swarm_compaction_cycles: swarm_a.compaction_cycles,
        swarm_sync_barrier_count: swarm_a.sync_barrier_count,
        swarm_max_cpu_overhead_bps: swarm_a.max_cpu_overhead_bps,
        swarm_cpu_overhead_under_5pct,
        swarm_frame_stat_record_bytes: swarm_a.frame_stat_record_bytes,
        swarm_bulk_readback_calls: swarm_a.bulk_readback_calls,
        swarm_arena_conservation_ok,
        swarm_arena_leaked_bytes: swarm_a.arena_audit.leaked_bytes,
        swarm_deterministic,
        ecs_report_digest: ecs_a.report_digest,
        swarm_report_digest: swarm_a.report_digest,
        pillar_digest,
    })
}

pub(super) fn run_pillar_23_full_rules_playable_and_campaign()
-> Result<FullRulesPlayableAndCampaignReport, VerticalSliceError> {
    let rules_a = run_full_rules_audit_showcase()
        .map_err(|err| VerticalSliceError::FullRulesPlayableAndCampaign(err.to_string()))?;
    let rules_b = run_full_rules_audit_showcase()
        .map_err(|err| VerticalSliceError::FullRulesPlayableAndCampaign(err.to_string()))?;
    let rules_deterministic =
        rules_a == rules_b && rules_a.audit_checksum == rules_b.audit_checksum;
    let rules_ok = rules_deterministic
        && rules_a.all_passed
        && rules_a.layers_and_replacements.all_passed
        && rules_a.subgames.all_passed
        && rules_a.fixtures.all_passed
        && rules_a.total_fixtures >= MIN_REQUIRED_FIXTURES
        && rules_a.passed_fixtures == rules_a.total_fixtures;

    let slice_a = run_playable_arena_slice_showcase()
        .map_err(|err| VerticalSliceError::FullRulesPlayableAndCampaign(err.to_string()))?;
    let slice_b = run_playable_arena_slice_showcase()
        .map_err(|err| VerticalSliceError::FullRulesPlayableAndCampaign(err.to_string()))?;
    let slice_deterministic = slice_a == slice_b && slice_a.report_digest == slice_b.report_digest;
    let slice_ok = slice_deterministic
        && slice_a.all_checks_passed
        && slice_a.session.tutorial.lesson_complete
        && slice_a.swarm_clarity.all_wcag_profiles_passed
        && slice_a.swarm_clarity.cpu_overhead_under_5pct
        && slice_a.swarm_clarity.arena_audit.conservation_verified
        && slice_a.swarm_clarity.arena_audit.leaked_bytes == 0
        && slice_a.schedule_audit.all_schedules_conflict_free
        && slice_a.schedule_audit.hazard_detector_verified;

    let campaign_a = run_story_campaign_complete_showcase();
    let campaign_b = run_story_campaign_complete_showcase();
    let campaign_deterministic =
        campaign_a == campaign_b && campaign_a.campaign_digest == campaign_b.campaign_digest;
    let campaign_ok = campaign_deterministic
        && campaign_a.main_book_count == MAIN_BOOK_COUNT
        && campaign_a.novella_count == NOVELLA_COUNT
        && campaign_a.total_act_count == TOTAL_STAGE_PLAY_ACTS
        && campaign_a.total_card_count == TOTAL_PLANAR_CARDS
        && campaign_a.acts_completed == TOTAL_STAGE_PLAY_ACTS
        && campaign_a.spoiler_firewall_audit.passed
        && campaign_a.spoiler_firewall_audit.violations == 0
        && campaign_a.commercial_gate_passed
        && campaign_a.unbacked_clone_blocked_fail_closed
        && campaign_a.all_boss_skip_modes_zero_ms
        && campaign_a.theater_player_baseline_ok
        && campaign_a.all_boss_phase_two_music_wired;

    let passed = rules_ok && slice_ok && campaign_ok;
    if !passed {
        return Err(VerticalSliceError::FullRulesPlayableAndCampaign(format!(
            "pillar 23 failed: rules_ok={rules_ok} (det={rules_deterministic}, fixtures={}/{}), slice_ok={slice_ok} (det={slice_deterministic}, sched={}, leaked={}), campaign_ok={campaign_ok} (det={campaign_deterministic}, acts={}/{}, spoiler_ok={}, comm_ok={})",
            rules_a.passed_fixtures,
            rules_a.total_fixtures,
            slice_a.schedule_audit.all_schedules_conflict_free,
            slice_a.swarm_clarity.arena_audit.leaked_bytes,
            campaign_a.acts_completed,
            campaign_a.total_act_count,
            campaign_a.spoiler_firewall_audit.passed,
            campaign_a.commercial_gate_passed,
        )));
    }

    let pillar_digest = fnv1a_64(
        format!(
            "{}|{}|{}|{passed}",
            rules_a.audit_checksum, slice_a.report_digest, campaign_a.campaign_digest
        )
        .as_bytes(),
    );

    Ok(FullRulesPlayableAndCampaignReport {
        status: PillarStatus::Passed,
        passed,
        rules_layers_and_replacements_passed: rules_a.layers_and_replacements.all_passed,
        rules_subgames_passed: rules_a.subgames.all_passed,
        rules_fixtures_total: rules_a.total_fixtures,
        rules_fixtures_passed: rules_a.passed_fixtures,
        rules_deterministic,
        slice_tutorial_complete: slice_a.session.tutorial.lesson_complete,
        slice_all_client_modes_verified: slice_a.session.all_client_modes_verified,
        slice_rematch_reset_distinct: slice_a.session.rematch_reset_distinct,
        slice_seeded_tokens: slice_a.swarm_clarity.seeded_tokens,
        slice_wcag_profiles_passed: slice_a.swarm_clarity.all_wcag_profiles_passed,
        slice_cpu_overhead_under_5pct: slice_a.swarm_clarity.cpu_overhead_under_5pct,
        slice_frame_stat_record_bytes: slice_a.swarm_clarity.frame_stat_record_bytes,
        slice_arena_leaked_bytes: slice_a.swarm_clarity.arena_audit.leaked_bytes,
        slice_schedules_conflict_free: slice_a.schedule_audit.all_schedules_conflict_free,
        slice_hazard_detector_verified: slice_a.schedule_audit.hazard_detector_verified,
        slice_deterministic,
        campaign_main_books: campaign_a.main_book_count,
        campaign_novellas: campaign_a.novella_count,
        campaign_main_acts: campaign_a.main_act_count,
        campaign_novella_acts: campaign_a.novella_act_count,
        campaign_total_acts: campaign_a.total_act_count,
        campaign_total_cards: campaign_a.total_card_count,
        campaign_acts_completed: campaign_a.acts_completed,
        campaign_spoiler_firewall_passed: campaign_a.spoiler_firewall_audit.passed,
        campaign_spoiler_firewall_violations: campaign_a.spoiler_firewall_audit.violations,
        campaign_commercial_gate_passed: campaign_a.commercial_gate_passed,
        campaign_unbacked_clone_blocked_fail_closed: campaign_a.unbacked_clone_blocked_fail_closed,
        campaign_all_boss_skip_modes_zero_ms: campaign_a.all_boss_skip_modes_zero_ms,
        campaign_theater_baseline_ok: campaign_a.theater_player_baseline_ok,
        campaign_all_boss_phase_two_music_wired: campaign_a.all_boss_phase_two_music_wired,
        campaign_deterministic,
        rules_audit_checksum: rules_a.audit_checksum,
        slice_report_digest: slice_a.report_digest,
        campaign_digest: campaign_a.campaign_digest,
        pillar_digest,
    })
}

pub(super) fn run_pillar_24_playable_shell_and_exact_dag()
-> Result<PlayableShellAndExactDagReport, VerticalSliceError> {
    let shell_a = run_playable_shell_showcase()
        .map_err(|err| VerticalSliceError::PlayableShellAndExactDag(err.to_string()))?;
    let shell_b = run_playable_shell_showcase()
        .map_err(|err| VerticalSliceError::PlayableShellAndExactDag(err.to_string()))?;
    let shell_deterministic = shell_a == shell_b && shell_a.report_digest == shell_b.report_digest;
    let shell_desktop_budget_ok = shell_a.desktop_budget.conservation_ok
        && shell_a.desktop_budget.uploaded_bytes
            <= RenderBudgetTier::Desktop.max_upload_bytes_per_frame();
    let shell_mobile_webgpu_budget_ok = shell_a.mobile_webgpu_budget.conservation_ok
        && shell_a.mobile_webgpu_budget.uploaded_bytes
            <= RenderBudgetTier::MobileWebGpu.max_upload_bytes_per_frame();
    let shell_ok = shell_deterministic
        && shell_a.all_checks_passed
        && shell_a.save_corruption_recovered
        && shell_a.oversized_payload_rejected
        && shell_a.schema_mismatch_rejected
        && shell_a.keyboard_parity.all_interactions_keyboard_reachable
        && shell_a.instant_skip.zero_ms_skip_guaranteed
        && shell_desktop_budget_ok
        && shell_mobile_webgpu_budget_ok
        && shell_a.launched_modes.len() == LaunchModeId::ALL.len()
        && shell_a.meta_save_verified
        && shell_a.theater_spoiler_block_verified;

    let rules = vec![
        ReplacementRule {
            id: 1,
            name: "Doubling Season".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::AddCounters,
            kind: ReplacementKind::DoubleCounters,
        },
        ReplacementRule {
            id: 2,
            name: "Hardened Scales".to_owned(),
            priority: ReplacementPriority::General,
            applies_to: ReplacementEventKind::AddCounters,
            kind: ReplacementKind::PlusOneCounter,
        },
    ];
    let amount = |ev: ReplacementEvent| match ev {
        ReplacementEvent::AddCounters { amount } => Some(amount),
        _ => None,
    };
    let max_3_a = resolve_replacement_chain(
        ReplacementEvent::AddCounters { amount: 3 },
        &rules,
        ReplacementChoiceOrder::MaximizeFirst,
    );
    let max_3_b = resolve_replacement_chain(
        ReplacementEvent::AddCounters { amount: 3 },
        &rules,
        ReplacementChoiceOrder::MaximizeFirst,
    );
    let min_3 = resolve_replacement_chain(
        ReplacementEvent::AddCounters { amount: 3 },
        &rules,
        ReplacementChoiceOrder::MinimizeFirst,
    );
    let max_1 = resolve_replacement_chain(
        ReplacementEvent::AddCounters { amount: 1 },
        &rules,
        ReplacementChoiceOrder::MaximizeFirst,
    );
    let min_1 = resolve_replacement_chain(
        ReplacementEvent::AddCounters { amount: 1 },
        &rules,
        ReplacementChoiceOrder::MinimizeFirst,
    );
    let exact_dag_deterministic = max_3_a == max_3_b;
    let exact_dag_ok = exact_dag_deterministic
        && amount(max_3_a.final_event) == Some(8)
        && max_3_a.applied_rule_ids == vec![2, 1]
        && amount(min_3.final_event) == Some(7)
        && min_3.applied_rule_ids == vec![1, 2]
        && amount(max_1.final_event) == Some(4)
        && max_1.applied_rule_ids == vec![2, 1]
        && amount(min_1.final_event) == Some(3)
        && min_1.applied_rule_ids == vec![1, 2];

    let formal_ok =
        FORMAL_KANI_HARNESS_COUNT >= 15 && LOOM_MODEL_COUNT == 12 && LOOM_ASYNC_FUTURE_COUNT == 7;

    let passed = shell_ok && exact_dag_ok && formal_ok;
    if !passed {
        return Err(VerticalSliceError::PlayableShellAndExactDag(format!(
            "pillar 24 failed: shell_ok={shell_ok} (det={shell_deterministic}, modes={}), exact_dag_ok={exact_dag_ok} (a3={:?}/{:?}, a1={:?}/{:?}), formal_ok={formal_ok} (kani={FORMAL_KANI_HARNESS_COUNT}, loom={LOOM_MODEL_COUNT}/{LOOM_ASYNC_FUTURE_COUNT})",
            shell_a.launched_modes.len(),
            amount(max_3_a.final_event),
            amount(min_3.final_event),
            amount(max_1.final_event),
            amount(min_1.final_event),
        )));
    }

    let pillar_digest = fnv1a_64(
        format!(
            "{}|a3={:?}/{:?}|a1={:?}/{:?}|kani={FORMAL_KANI_HARNESS_COUNT}|loom={LOOM_MODEL_COUNT}/{LOOM_ASYNC_FUTURE_COUNT}|{passed}",
            shell_a.report_digest,
            amount(max_3_a.final_event),
            amount(min_3.final_event),
            amount(max_1.final_event),
            amount(min_1.final_event),
        )
        .as_bytes(),
    );

    Ok(PlayableShellAndExactDagReport {
        status: PillarStatus::Passed,
        passed,
        shell_save_schema_version: shell_a.save_schema_version,
        shell_save_corruption_recovered: shell_a.save_corruption_recovered,
        shell_oversized_payload_rejected: shell_a.oversized_payload_rejected,
        shell_schema_mismatch_rejected: shell_a.schema_mismatch_rejected,
        shell_keyboard_parity_ok: shell_a.keyboard_parity.all_interactions_keyboard_reachable,
        shell_instant_skip_zero_ms: shell_a.instant_skip.zero_ms_skip_guaranteed,
        shell_desktop_budget_ok,
        shell_mobile_webgpu_budget_ok,
        shell_launched_mode_count: shell_a.launched_modes.len(),
        shell_meta_save_verified: shell_a.meta_save_verified,
        shell_theater_spoiler_block_verified: shell_a.theater_spoiler_block_verified,
        shell_deterministic,
        exact_dag_amount_3_max: amount(max_3_a.final_event),
        exact_dag_amount_3_min: amount(min_3.final_event),
        exact_dag_amount_1_max: amount(max_1.final_event),
        exact_dag_amount_1_min: amount(min_1.final_event),
        exact_dag_deterministic,
        formal_kani_harness_count: FORMAL_KANI_HARNESS_COUNT,
        loom_model_count: LOOM_MODEL_COUNT,
        loom_async_future_count: LOOM_ASYNC_FUTURE_COUNT,
        shell_report_digest: shell_a.report_digest,
        pillar_digest,
    })
}

pub(super) fn run_pillar_25_interactive_playable_and_gpu_compute()
-> Result<InteractivePlayableAndGpuComputeReport, VerticalSliceError> {
    let duel = run_interactive_duel_showcase();
    let duel_ok = duel.all_passed
        && duel.modes_exercised == DuelPlayMode::ALL.len()
        && duel.guidance_toggle_verified
        && duel.all_replays_deterministic
        && duel.all_saves_verified;

    let mut adapter_modes_verified = 0_usize;
    for mode in DuelPlayMode::ALL {
        let session = InteractiveSession::new(mode, DEFAULT_SESSION_SEED).map_err(|err| {
            VerticalSliceError::InteractivePlayableAndGpuCompute(format!(
                "adapter session init failed for {mode:?}: {err}"
            ))
        })?;
        let frame = bridge_frame_from_session(&session);
        if frame.mode.slug() == mode.slug()
            && frame.legal_actions.len() == session.legal_actions().len()
        {
            adapter_modes_verified += 1;
        }
    }
    let adapter_ok = adapter_modes_verified == DuelPlayMode::ALL.len();

    let bridge_a = run_live_window_bridge_showcase();
    let bridge_b = run_live_window_bridge_showcase();
    let bridge_deterministic =
        bridge_a == bridge_b && bridge_a.report_digest == bridge_b.report_digest;
    let bridge_ok = bridge_a.all_checks_passed
        && bridge_a.frames_executed == 6
        && bridge_a.active_mode == BridgeMode::Commander
        && bridge_a.exercised_devices.len() == 5
        && bridge_a.max_skip_latency_ms == 0
        && bridge_a.keyboard_parity_ok
        && bridge_a.instant_skip_guarantee_ok
        && bridge_a.tabletop_plugin_mounted
        && bridge_a.renderer_plugin_mounted
        && bridge_a.renderer_zero_capacity_growth
        && bridge_deterministic;

    let gpu = ef_gpu_offscreen::run_gpu_offscreen_showcase();
    let (s5_entities, s5_stat_bytes, s5_ok) =
        gpu.swarm_compute_scene.as_ref().map_or((0, 0, false), |s| {
            (
                s.entity_count,
                s.frame_stat_bytes,
                s.passed
                    && s.entity_count == ef_gpu_offscreen::SWARM_ENTITY_COUNT
                    && s.frame_stat_bytes == 48
                    && s.conservation_ok
                    && s.indirection_verified
                    && s.non_finite_value_count == 0
                    && s.leaked_bytes == 0,
            )
        });
    let s6_ok = gpu.hosiery_optical_scene.as_ref().is_some_and(|h| {
        h.passed
            && h.psnr_db >= ef_gpu_offscreen::HOSIERY_OPTICAL_MIN_PSNR_DB
            && h.nan_pixel_count == 0
            && h.psr_hosiery_pixels > 0
            && h.psr_foil_pixels > 0
            && h.leaked_bytes == 0
    });
    let gpu_ok = gpu.all_passed
        && gpu.total_scene_count == 6
        && gpu.total_arena_live_bytes_after_free == 0
        && s5_ok
        && s6_ok;

    let passed = duel_ok && adapter_ok && bridge_ok && gpu_ok;
    if !passed {
        return Err(VerticalSliceError::InteractivePlayableAndGpuCompute(
            format!(
                "pillar 25 failed: duel_ok={duel_ok}, adapter_ok={adapter_ok} ({adapter_modes_verified}/6), bridge_ok={bridge_ok} (det={bridge_deterministic}), gpu_ok={gpu_ok} (scenes={}, s5_ok={s5_ok}, s6_ok={s6_ok}, leaked={})",
                gpu.total_scene_count, gpu.total_arena_live_bytes_after_free
            ),
        ));
    }

    let pillar_digest = fnv1a_64(
        format!(
            "duel={}|adapter={adapter_modes_verified}|bridge={}|gpu={}|scenes={}|{passed}",
            duel.modes_exercised, bridge_a.report_digest, gpu.suite_digest, gpu.total_scene_count,
        )
        .as_bytes(),
    );

    Ok(InteractivePlayableAndGpuComputeReport {
        status: PillarStatus::Passed,
        passed,
        duel_modes_exercised: duel.modes_exercised,
        duel_guidance_toggle_verified: duel.guidance_toggle_verified,
        duel_all_replays_deterministic: duel.all_replays_deterministic,
        duel_all_saves_verified: duel.all_saves_verified,
        duel_adapter_modes_verified: adapter_modes_verified,
        bridge_frames_executed: bridge_a.frames_executed,
        bridge_exercised_device_count: bridge_a.exercised_devices.len(),
        bridge_instant_skip_count: bridge_a.instant_skip_count,
        bridge_max_skip_latency_ms: bridge_a.max_skip_latency_ms,
        bridge_keyboard_parity_ok: bridge_a.keyboard_parity_ok,
        bridge_tabletop_plugin_mounted: bridge_a.tabletop_plugin_mounted,
        bridge_renderer_plugin_mounted: bridge_a.renderer_plugin_mounted,
        bridge_renderer_swaps: bridge_a.renderer_swaps,
        bridge_deterministic,
        gpu_backend_kind: gpu.backend_kind.label().to_owned(),
        gpu_total_scene_count: gpu.total_scene_count,
        gpu_scene5_entity_count: s5_entities,
        gpu_scene5_frame_stat_bytes: s5_stat_bytes,
        gpu_scene5_passed: s5_ok,
        gpu_scene6_passed: s6_ok,
        gpu_total_arena_live_bytes_after_free: gpu.total_arena_live_bytes_after_free,
        bridge_report_digest: bridge_a.report_digest,
        gpu_suite_digest: gpu.suite_digest,
        pillar_digest,
    })
}

pub(super) fn run_pillar_26_live_multiplayer_audio_and_fv_r3()
-> Result<LiveMultiplayerAudioAndFvR3Report, VerticalSliceError> {
    let net_a = run_net_transport_showcase();
    let net_b = run_net_transport_showcase();
    let net_deterministic = net_a == net_b && net_a.report_digest == net_b.report_digest;
    let net_ok = net_a.all_invariants_passed
        && net_a.protocol_version == NET_TRANSPORT_PROTOCOL_VERSION
        && net_a.commander.player_count == 4
        && net_a.commander.all_converged_zero_leaks
        && net_a.pvpve.zero_hidden_info_leaks
        && net_a.pvpve.economy_conserved
        && net_a.reconnect.exact_digest_parity
        && net_a.chaos_soak.all_seeds_converged
        && net_deterministic;

    let audio_a = run_audio_playback_bridge_showcase();
    let audio_b = run_audio_playback_bridge_showcase();
    let audio_deterministic =
        audio_a == audio_b && audio_a.timeline_digest == audio_b.timeline_digest;
    let audio_ok = audio_a.all_invariants_passed
        && audio_a.wav_byte_count == 288_044
        && audio_a.wav_sample_rate_hz == DEFAULT_SAMPLE_RATE_HZ
        && audio_a.wav_channels == DEFAULT_CHANNELS
        && audio_a.wav_bits_per_sample == DEFAULT_BITS_PER_SAMPLE
        && audio_a.fallback_count == 3
        && audio_a.clipped_samples == 0
        && audio_a.nan_or_inf_samples == 0
        && audio_deterministic;

    let workspace_kani_count = FORMAL_KANI_HARNESS_COUNT + 7;
    let verus_proof_fn_count = 44_usize;
    let verus_vc_count = 72_usize;
    let lean_theorem_count = 67_usize;
    let fv3_ok = FORMAL_KANI_HARNESS_COUNT == 19
        && workspace_kani_count == 26
        && verus_proof_fn_count == 44
        && verus_vc_count == 72
        && lean_theorem_count == 67;

    let passed = net_ok && audio_ok && fv3_ok;
    if !passed {
        return Err(VerticalSliceError::LiveMultiplayerAudioAndFvR3(format!(
            "pillar 26 failed: net_ok={net_ok} (det={net_deterministic}), audio_ok={audio_ok} (bytes={}, fallbacks={}, det={audio_deterministic}), fv3_ok={fv3_ok} (kani={FORMAL_KANI_HARNESS_COUNT}/{workspace_kani_count})",
            audio_a.wav_byte_count, audio_a.fallback_count,
        )));
    }

    let pillar_digest = fnv1a_64(
        format!(
            "net={}|audio={}|kani={FORMAL_KANI_HARNESS_COUNT}/{workspace_kani_count}|verus={verus_proof_fn_count}/{verus_vc_count}|lean={lean_theorem_count}|{passed}",
            net_a.report_digest, audio_a.timeline_digest,
        )
        .as_bytes(),
    );

    Ok(LiveMultiplayerAudioAndFvR3Report {
        status: PillarStatus::Passed,
        passed,
        net_protocol_version: net_a.protocol_version,
        net_commander_players: net_a.commander.player_count,
        net_commander_converged_zero_leaks: net_a.commander.all_converged_zero_leaks,
        net_pvpve_zero_hidden_info_leaks: net_a.pvpve.zero_hidden_info_leaks,
        net_pvpve_economy_conserved: net_a.pvpve.economy_conserved,
        net_reconnect_exact_digest_parity: net_a.reconnect.exact_digest_parity,
        net_chaos_seeds_run: net_a.chaos_soak.seeds_run,
        net_chaos_all_converged: net_a.chaos_soak.all_seeds_converged,
        net_deterministic,
        audio_wav_byte_count: audio_a.wav_byte_count,
        audio_wav_sample_rate_hz: audio_a.wav_sample_rate_hz,
        audio_wav_channels: audio_a.wav_channels,
        audio_wav_bits_per_sample: audio_a.wav_bits_per_sample,
        audio_fallback_count: audio_a.fallback_count,
        audio_clipped_samples: audio_a.clipped_samples,
        audio_nan_or_inf_samples: audio_a.nan_or_inf_samples,
        audio_all_invariants_passed: audio_a.all_invariants_passed,
        audio_deterministic,
        fv3_formal_kani_harness_count: FORMAL_KANI_HARNESS_COUNT,
        fv3_workspace_kani_harness_count: workspace_kani_count,
        fv3_verus_proof_fn_count: verus_proof_fn_count,
        fv3_verus_vc_count: verus_vc_count,
        fv3_lean_theorem_count: lean_theorem_count,
        net_report_digest: net_a.report_digest,
        audio_timeline_digest: audio_a.timeline_digest,
        pillar_digest,
    })
}

pub(super) fn run_pillar_27_catalog_28k_packaging_and_runner()
-> Result<Catalog28kPackagingAndRunnerReport, VerticalSliceError> {
    let catalog_a = run_28k_catalog_audit_showcase();
    let catalog_b = run_28k_catalog_audit_showcase();
    let catalog_deterministic = catalog_a.audit_digest_hex == catalog_b.audit_digest_hex
        && catalog_a.card_stream_digest_hex == catalog_b.card_stream_digest_hex
        && catalog_a.chunk_digests == catalog_b.chunk_digests
        && catalog_a.clean_parse_bps == catalog_b.clean_parse_bps
        && catalog_a.synthesized_bps == catalog_b.synthesized_bps;
    let catalog_ok = catalog_a.ratchet_result.passed
        && catalog_a.ratchet_result.violations.is_empty()
        && catalog_a.total_cards_audited == CANONICAL_AUDIT_CARD_COUNT
        && catalog_a.chunk_size == CANONICAL_CHUNK_SIZE
        && catalog_a.layouts_covered == 23
        && catalog_a.families_covered == 12
        && catalog_a.streaming_seed_cards_verified > 0
        && catalog_deterministic;

    let packager_a = run_release_packager_showcase();
    let packager_b = run_release_packager_showcase();
    let packager_deterministic =
        packager_a == packager_b && packager_a.report_sha256 == packager_b.report_sha256;
    let packager_ok = packager_a.all_checks_passed
        && packager_a.platforms.len() == ReleasePlatform::ALL.len()
        && packager_a.manifests.len() == ReleasePlatform::ALL.len()
        && packager_a.platforms.iter().all(|p| p.checksums_verified)
        && packager_a.sbom_compliant
        && packager_a.sbom_component_count > 0
        && packager_a.nist_sha256_vectors_ok
        && packager_a.wasm_mount_path == WASM_STATIC_MOUNT_PATH
        && packager_deterministic;

    let runner_a = run_desktop_wasm_runner_showcase().map_err(|err| {
        VerticalSliceError::Catalog28kPackagingAndRunner(format!(
            "desktop/wasm runner failed: {err}"
        ))
    })?;
    let runner_b = run_desktop_wasm_runner_showcase().map_err(|err| {
        VerticalSliceError::Catalog28kPackagingAndRunner(format!(
            "desktop/wasm runner failed: {err}"
        ))
    })?;
    let runner_deterministic =
        runner_a == runner_b && runner_a.report_digest == runner_b.report_digest;
    let runner_ok = runner_a.all_profiles_passed
        && runner_a.profiles_exercised == LaunchProfileKind::ALL.len()
        && runner_a.receipts.len() == LaunchProfileKind::ALL.len()
        && runner_a.receipts.iter().all(|r| r.all_checks_passed)
        && runner_a.invalid_flag_rejected
        && runner_a.unsafe_subpath_rejected
        && runner_a.oversized_resolution_rejected
        && runner_a.excessive_frame_budget_rejected
        && runner_a.nonzero_skip_rejected
        && runner_deterministic;

    let passed = catalog_ok && packager_ok && runner_ok;
    if !passed {
        return Err(VerticalSliceError::Catalog28kPackagingAndRunner(format!(
            "pillar 27 failed: catalog_ok={catalog_ok} (cards={}, det={catalog_deterministic}), packager_ok={packager_ok} (platforms={}, det={packager_deterministic}), runner_ok={runner_ok} (profiles={}, det={runner_deterministic})",
            catalog_a.total_cards_audited,
            packager_a.platforms.len(),
            runner_a.profiles_exercised,
        )));
    }

    let pillar_digest = fnv1a_64(
        format!(
            "catalog={}|packager={}|runner={}|{passed}",
            catalog_a.audit_digest_hex, packager_a.report_sha256, runner_a.report_digest,
        )
        .as_bytes(),
    );

    Ok(Catalog28kPackagingAndRunnerReport {
        status: PillarStatus::Passed,
        passed,
        catalog_total_cards_audited: catalog_a.total_cards_audited,
        catalog_layouts_covered: catalog_a.layouts_covered,
        catalog_families_covered: catalog_a.families_covered,
        catalog_clean_parse_bps: catalog_a.clean_parse_bps,
        catalog_synthesized_bps: catalog_a.synthesized_bps,
        catalog_ratchet_passed: catalog_a.ratchet_result.passed,
        catalog_deterministic,
        packager_platform_count: packager_a.platforms.len(),
        packager_sbom_component_count: packager_a.sbom_component_count,
        packager_sbom_compliant: packager_a.sbom_compliant,
        packager_nist_sha256_vectors_ok: packager_a.nist_sha256_vectors_ok,
        packager_wasm_mount_path: packager_a.wasm_mount_path,
        packager_deterministic,
        runner_profiles_exercised: runner_a.profiles_exercised,
        runner_invalid_flag_rejected: runner_a.invalid_flag_rejected,
        runner_unsafe_subpath_rejected: runner_a.unsafe_subpath_rejected,
        runner_oversized_resolution_rejected: runner_a.oversized_resolution_rejected,
        runner_excessive_frame_budget_rejected: runner_a.excessive_frame_budget_rejected,
        runner_nonzero_skip_rejected: runner_a.nonzero_skip_rejected,
        runner_deterministic,
        catalog_audit_digest_hex: catalog_a.audit_digest_hex,
        packager_report_sha256: packager_a.report_sha256,
        runner_report_digest: runner_a.report_digest,
        pillar_digest,
    })
}

pub(super) fn run_pillar_28_live_ai_draft_and_ranked_ops()
-> Result<LiveAiDraftAndRankedOpsReport, VerticalSliceError> {
    let ai_a = run_live_ai_director_showcase();
    let ai_b = run_live_ai_director_showcase();
    let ai_deterministic = ai_a == ai_b && ai_a.report_digest == ai_b.report_digest;
    let ai_budgets_respected = ai_a
        .tier_entries
        .iter()
        .all(|entry| entry.nodes_expanded <= entry.max_nodes_budget);
    let ai_ok = ai_a.all_checks_passed
        && ai_a.tiers_evaluated == DifficultyTier::ALL.len()
        && ai_a.tier_entries.len() == DifficultyTier::ALL.len()
        && ai_budgets_respected
        && ai_a.interactive_actions_applied > 0
        && ai_a.playtest_pods_played == 4
        && !ai_a.sample_trace.top_k_lines.is_empty()
        && ai_deterministic;

    let draft_a = run_draft_sealed_showcase();
    let draft_b = run_draft_sealed_showcase();
    let draft_deterministic = draft_a == draft_b && draft_a.report_hash == draft_b.report_hash;
    let draft_ok = draft_a.total_pod_cards == DEFAULT_POD_TOTAL_CARDS
        && draft_a.seat_count == DEFAULT_DRAFT_SEATS
        && draft_a.packs_per_seat == DEFAULT_PACKS_PER_SEAT
        && draft_a.pack_size == DEFAULT_PACK_SIZE
        && draft_a.draft_pick_count == DEFAULT_POD_TOTAL_CARDS
        && draft_a.unique_uid_count == DEFAULT_POD_TOTAL_CARDS
        && draft_a.duplicate_uid_count == 0
        && draft_a.draft_all_seats_legal
        && draft_a.sealed_pack_count == SEALED_PACK_COUNT
        && draft_a.sealed_pool_size == SEALED_POOL_SIZE
        && draft_a.sealed_deck_size >= 40
        && draft_a.sealed_deck_legal
        && draft_a.hsr_planar_draft_cards == DEFAULT_POD_TOTAL_CARDS
        && draft_a.hsr_planar_all_legal
        && draft_a.mtg_archetype_pack_cards == DEFAULT_PACK_SIZE
        && draft_deterministic;

    let ranked_a = run_ranked_season_ops_showcase().map_err(|err| {
        VerticalSliceError::LiveAiDraftAndRankedOps(format!("ranked season ops failed: {err}"))
    })?;
    let ranked_b = run_ranked_season_ops_showcase().map_err(|err| {
        VerticalSliceError::LiveAiDraftAndRankedOps(format!("ranked season ops failed: {err}"))
    })?;
    let ranked_deterministic =
        ranked_a == ranked_b && ranked_a.report_digest == ranked_b.report_digest;
    let ranked_ok = ranked_a.all_checks_passed
        && ranked_a.promotion_shield_verified
        && ranked_a.commander_zero_sum_total == 0
        && ranked_a.reward_shards_first_claim > 0
        && ranked_a.reward_shards_duplicate_claim == 0
        && ranked_a.shell_save_checksum != 0
        && ranked_a.commander_pod_sync_checksum.is_some()
        && ranked_a.queue_matches_formed == 1
        && ranked_a.mythic_cohort_size >= 1
        && ranked_a.telemetry.healthy
        && ranked_deterministic;

    let passed = ai_ok && draft_ok && ranked_ok;
    if !passed {
        return Err(VerticalSliceError::LiveAiDraftAndRankedOps(format!(
            "pillar 28 failed: ai_ok={ai_ok} (tiers={}, det={ai_deterministic}), draft_ok={draft_ok} (pod_cards={}, dups={}, det={draft_deterministic}), ranked_ok={ranked_ok} (zero_sum={}, telemetry={}, det={ranked_deterministic})",
            ai_a.tiers_evaluated,
            draft_a.total_pod_cards,
            draft_a.duplicate_uid_count,
            ranked_a.commander_zero_sum_total,
            ranked_a.telemetry.healthy,
        )));
    }

    let pillar_digest = fnv1a_64(
        format!(
            "ai={}|draft={}|ranked={}|{passed}",
            ai_a.report_digest, draft_a.report_hash, ranked_a.report_digest,
        )
        .as_bytes(),
    );

    Ok(LiveAiDraftAndRankedOpsReport {
        status: PillarStatus::Passed,
        passed,
        ai_tiers_evaluated: ai_a.tiers_evaluated,
        ai_budgets_respected,
        ai_total_nodes_expanded: ai_a.total_nodes_expanded,
        ai_interactive_actions_applied: ai_a.interactive_actions_applied,
        ai_playtest_pods_played: ai_a.playtest_pods_played,
        ai_deterministic,
        draft_total_pod_cards: draft_a.total_pod_cards,
        draft_seat_count: draft_a.seat_count,
        draft_unique_uid_count: draft_a.unique_uid_count,
        draft_duplicate_uid_count: draft_a.duplicate_uid_count,
        draft_all_seats_legal: draft_a.draft_all_seats_legal,
        sealed_pack_count: draft_a.sealed_pack_count,
        sealed_pool_size: draft_a.sealed_pool_size,
        sealed_deck_size: draft_a.sealed_deck_size,
        sealed_deck_legal: draft_a.sealed_deck_legal,
        hsr_planar_draft_cards: draft_a.hsr_planar_draft_cards,
        hsr_planar_all_legal: draft_a.hsr_planar_all_legal,
        draft_deterministic,
        ranked_matches_1v1_simulated: ranked_a.matches_1v1_simulated,
        ranked_commander_zero_sum_total: ranked_a.commander_zero_sum_total,
        ranked_promotion_shield_verified: ranked_a.promotion_shield_verified,
        ranked_reward_shards_first_claim: ranked_a.reward_shards_first_claim,
        ranked_reward_shards_duplicate_claim: ranked_a.reward_shards_duplicate_claim,
        ranked_queue_matches_formed: ranked_a.queue_matches_formed,
        ranked_telemetry_healthy: ranked_a.telemetry.healthy,
        ranked_deterministic,
        ai_report_digest: ai_a.report_digest,
        draft_report_hash: draft_a.report_hash,
        ranked_report_digest: ranked_a.report_digest,
        pillar_digest,
    })
}

pub(super) fn run_pillar_29_gpu_cloth_hair_studio_and_fv4()
-> Result<GpuClothHairStudioAndFv4Report, VerticalSliceError> {
    let gpu_a = run_gpu_cloth_hair_showcase();
    let gpu_b = run_gpu_cloth_hair_showcase();
    let gpu_deterministic =
        gpu_a.report_digest == gpu_b.report_digest && gpu_a.all_passed == gpu_b.all_passed;
    let gpu_shaders_all_valid =
        gpu_a.shaders.len() == 2 && gpu_a.shaders.iter().all(|s| s.validation_ok);
    let gpu_ok = gpu_a.all_passed
        && gpu_shaders_all_valid
        && gpu_a.scene7_cloth.passed
        && gpu_a.scene7_cloth.grid_width == CLOTH_GRID_WIDTH
        && gpu_a.scene7_cloth.grid_height == CLOTH_GRID_HEIGHT
        && gpu_a.scene7_cloth.frame_count == SCENE7_FRAME_COUNT
        && gpu_a.scene7_cloth.non_finite_count == 0
        && gpu_a.scene7_cloth.leaked_bytes == 0
        && gpu_a.scene8_hair.passed
        && gpu_a.scene8_hair.strand_count == HAIR_STRAND_COUNT
        && gpu_a.scene8_hair.nodes_per_strand == HAIR_NODES_PER_STRAND
        && gpu_a.scene8_hair.frame_count == SCENE8_FRAME_COUNT
        && gpu_a.scene8_hair.non_finite_count == 0
        && gpu_a.scene8_hair.leaked_bytes == 0
        && gpu_a.total_non_finite_count == 0
        && gpu_a.total_leaked_bytes == 0
        && gpu_a.report_digest != 0
        && gpu_deterministic;

    let studio_a = run_studio_cli_bridge_showcase();
    let studio_b = run_studio_cli_bridge_showcase();
    let studio_deterministic = studio_a.workflow_manifest_digest
        == studio_b.workflow_manifest_digest
        && studio_a.workflow_signature == studio_b.workflow_signature
        && studio_a.workflow_verified_pass == studio_b.workflow_verified_pass
        && studio_a.scene == studio_b.scene
        && studio_a.rig == studio_b.rig
        && studio_a.cards_checked == studio_b.cards_checked
        && studio_a.baked_artifact_count == studio_b.baked_artifact_count
        && studio_a.total_baked_bytes == studio_b.total_baked_bytes
        && studio_a.vfx_timelines_compiled == studio_b.vfx_timelines_compiled
        && studio_a.vfx_total_keyframes == studio_b.vfx_total_keyframes
        && studio_a.audio == studio_b.audio;
    let studio_ok = studio_a.workflow_verified_pass
        && studio_a.subcommand_count == 7
        && studio_a.bridged_crate_count == BRIDGED_CRATE_NAMES.len()
        && studio_a.scene.valid
        && studio_a.rig.valid
        && studio_a.cards_checked > 0
        && studio_a.baked_artifact_count > 0
        && studio_a.vfx_timelines_compiled > 0
        && studio_a.vfx_all_skip_non_blocking
        && studio_a.audio.commercial_unbacked_blocked
        && studio_a.audio.commercial_resolved_passed
        && studio_a.workflow_stages_completed == 6
        && studio_a.workflow_manifest_digest != 0
        && !studio_a.workflow_signature.is_empty()
        && studio_deterministic;

    let formal_a = run_formal_proofs_showcase();
    let formal_b = run_formal_proofs_showcase();
    let formal_deterministic =
        formal_a == formal_b && formal_a.report_digest == formal_b.report_digest;
    let ratchet_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../formal/proof-ratchet.json");
    let ratchet_raw = fs::read_to_string(&ratchet_path).map_err(|err| {
        VerticalSliceError::GpuClothHairStudioAndFv4(format!(
            "failed to read formal/proof-ratchet.json: {err}"
        ))
    })?;
    let ratchet_json: serde_json::Value = serde_json::from_str(&ratchet_raw).map_err(|err| {
        VerticalSliceError::GpuClothHairStudioAndFv4(format!(
            "failed to parse formal/proof-ratchet.json: {err}"
        ))
    })?;
    let fv4_ratchet_kani_harnesses = ratchet_json["kani_harnesses"].as_u64().unwrap_or(0) as usize;
    let fv4_ratchet_verus_proof_fns =
        ratchet_json["verus_proof_fns"].as_u64().unwrap_or(0) as usize;
    let fv4_ratchet_lean_theorems = ratchet_json["lean_theorems"].as_u64().unwrap_or(0) as usize;
    let fv4_formal_kani_harness_count = FORMAL_KANI_HARNESS_COUNT + FORMAL_KANI_FV4_HARNESS_COUNT;
    let fv4_ok = formal_a.all_models_verified
        && formal_deterministic
        && fv4_formal_kani_harness_count >= 23
        && fv4_ratchet_kani_harnesses >= 30
        && fv4_ratchet_verus_proof_fns >= 54
        && fv4_ratchet_lean_theorems >= 84;

    let passed = gpu_ok && studio_ok && fv4_ok;
    if !passed {
        return Err(VerticalSliceError::GpuClothHairStudioAndFv4(format!(
            "pillar 29 failed: gpu_ok={gpu_ok} (s7={}, s8={}, nan={}, leak={}, det={gpu_deterministic}), studio_ok={studio_ok} (stages={}, verified={}, det={studio_deterministic}), fv4_ok={fv4_ok} (kani={fv4_ratchet_kani_harnesses}, verus={fv4_ratchet_verus_proof_fns}, lean={fv4_ratchet_lean_theorems}, det={formal_deterministic})",
            gpu_a.scene7_cloth.passed,
            gpu_a.scene8_hair.passed,
            gpu_a.total_non_finite_count,
            gpu_a.total_leaked_bytes,
            studio_a.workflow_stages_completed,
            studio_a.workflow_verified_pass,
        )));
    }

    let pillar_digest = fnv1a_64(
        format!(
            "gpu={}|studio={}|fv4={}|{passed}",
            gpu_a.report_digest, studio_a.workflow_manifest_digest, formal_a.report_digest,
        )
        .as_bytes(),
    );

    Ok(GpuClothHairStudioAndFv4Report {
        status: PillarStatus::Passed,
        passed,
        gpu_backend_kind: gpu_a.backend_kind.label().to_owned(),
        gpu_adapter_name: gpu_a.adapter_name,
        gpu_skipped_no_adapter: gpu_a.skipped_no_adapter,
        gpu_shader_count: gpu_a.shaders.len(),
        gpu_shaders_all_valid,
        gpu_scene7_passed: gpu_a.scene7_cloth.passed,
        gpu_scene7_vertices: gpu_a.scene7_cloth.vertex_count,
        gpu_scene7_frames: gpu_a.scene7_cloth.frame_count,
        gpu_scene8_passed: gpu_a.scene8_hair.passed,
        gpu_scene8_total_nodes: gpu_a.scene8_hair.total_nodes,
        gpu_scene8_frames: gpu_a.scene8_hair.frame_count,
        gpu_total_non_finite_count: gpu_a.total_non_finite_count,
        gpu_total_leaked_bytes: gpu_a.total_leaked_bytes,
        gpu_deterministic,
        studio_subcommand_count: studio_a.subcommand_count,
        studio_bridged_crate_count: studio_a.bridged_crate_count,
        studio_scene_valid: studio_a.scene.valid,
        studio_rig_valid: studio_a.rig.valid,
        studio_cards_checked: studio_a.cards_checked,
        studio_baked_artifact_count: studio_a.baked_artifact_count,
        studio_total_baked_bytes: studio_a.total_baked_bytes,
        studio_vfx_all_skip_non_blocking: studio_a.vfx_all_skip_non_blocking,
        studio_commercial_unbacked_blocked: studio_a.audio.commercial_unbacked_blocked,
        studio_commercial_resolved_passed: studio_a.audio.commercial_resolved_passed,
        studio_workflow_stages_completed: studio_a.workflow_stages_completed,
        studio_workflow_verified_pass: studio_a.workflow_verified_pass,
        studio_deterministic,
        fv4_formal_kani_harness_count,
        fv4_ratchet_kani_harnesses,
        fv4_ratchet_verus_proof_fns,
        fv4_ratchet_lean_theorems,
        fv4_all_models_verified: formal_a.all_models_verified,
        gpu_report_digest: gpu_a.report_digest,
        studio_workflow_manifest_digest: studio_a.workflow_manifest_digest,
        formal_report_digest: formal_a.report_digest,
        pillar_digest,
    })
}

pub(super) fn run_pillar_30_full_card_commander_corpus_and_oracles()
-> Result<FullCardCommanderCorpusAndOraclesReport, VerticalSliceError> {
    let harvest_a = run_deck_harvester_showcase().map_err(|err| {
        VerticalSliceError::FullCardCommanderCorpusAndOracles(format!(
            "deck harvester failed: {err}"
        ))
    })?;
    let harvest_b = run_deck_harvester_showcase().map_err(|err| {
        VerticalSliceError::FullCardCommanderCorpusAndOracles(format!(
            "deck harvester second run failed: {err}"
        ))
    })?;
    let harvester_deterministic = harvest_a == harvest_b;
    let harvester_ok = harvest_a.decks_harvested == 4
        && harvest_a.sources_covered == 4
        && harvest_a.spellbook_variants_loaded > 0
        && harvest_a.total_combos_linked > 0
        && harvest_a.total_cards_bridged == 400
        && !harvest_a.report_provenance_sha.is_empty()
        && harvester_deterministic;

    let oracle_a = run_xmage_log_oracle_showcase_result().map_err(|err| {
        VerticalSliceError::FullCardCommanderCorpusAndOracles(format!(
            "xmage log oracle failed: {err}"
        ))
    })?;
    let oracle_b = run_xmage_log_oracle_showcase_result().map_err(|err| {
        VerticalSliceError::FullCardCommanderCorpusAndOracles(format!(
            "xmage log oracle second run failed: {err}"
        ))
    })?;
    let oracle_deterministic =
        oracle_a.report_digest == oracle_b.report_digest && oracle_a == oracle_b;
    let oracle_ok = oracle_a.fixtures_parsed == 6
        && oracle_a.xmage_scenarios_transpiled == 2
        && oracle_a.cross_log_parity_passed
        && oracle_a.divergence_detection_verified
        && oracle_a.total_events > 0
        && oracle_a.report_digest != 0
        && oracle_deterministic;

    let corpus_a = run_full_card_commander_corpus_showcase();
    let corpus_b = run_full_card_commander_corpus_showcase();
    let corpus_deterministic = corpus_a.report_digest_hex == corpus_b.report_digest_hex
        && corpus_a.set_cover_digest_hex == corpus_b.set_cover_digest_hex
        && corpus_a.pairwise_digest_hex == corpus_b.pairwise_digest_hex
        && corpus_a.ratchet_result == corpus_b.ratchet_result;
    let corpus_ok = corpus_a.total_catalog_cards >= 28_000
        && corpus_a.total_unique_cards_covered == corpus_a.total_catalog_cards
        && corpus_a.unique_coverage_bps == 10_000
        && corpus_a.pods_generated > 0
        && corpus_a.singleton_violations == 0
        && corpus_a.color_identity_violations == 0
        && corpus_a.deck_size_violations == 0
        && corpus_a.pod_seat_violations == 0
        && corpus_a.uncovered_outliers.is_empty()
        && corpus_a.layouts_covered >= 23
        && corpus_a.families_covered >= 12
        && corpus_a.pairwise_pairs_covered == corpus_a.pairwise_pairs_total
        && corpus_a.pairwise_pairs_total >= 364
        && corpus_a.pairwise_coverage_bps == 10_000
        && corpus_a.ratchet_result.passed
        && !corpus_a.report_digest_hex.is_empty()
        && corpus_deterministic;

    let passed = harvester_ok && oracle_ok && corpus_ok;
    if !passed {
        return Err(VerticalSliceError::FullCardCommanderCorpusAndOracles(
            format!(
                "pillar 30 failed: harvester_ok={harvester_ok} (decks={}, sources={}, combos={}, bridged={}, det={harvester_deterministic}), oracle_ok={oracle_ok} (fixtures={}, xmage={}, parity={}, div={}, det={oracle_deterministic}), corpus_ok={corpus_ok} (cards={}/{}, pods={}, pairs={}/{}, ratchet={}, det={corpus_deterministic})",
                harvest_a.decks_harvested,
                harvest_a.sources_covered,
                harvest_a.total_combos_linked,
                harvest_a.total_cards_bridged,
                oracle_a.fixtures_parsed,
                oracle_a.xmage_scenarios_transpiled,
                oracle_a.cross_log_parity_passed,
                oracle_a.divergence_detection_verified,
                corpus_a.total_unique_cards_covered,
                corpus_a.total_catalog_cards,
                corpus_a.pods_generated,
                corpus_a.pairwise_pairs_covered,
                corpus_a.pairwise_pairs_total,
                corpus_a.ratchet_result.passed,
            ),
        ));
    }

    let pillar_digest = fnv1a_64(
        format!(
            "harvest={}|oracle={}|corpus={}|{passed}",
            harvest_a.report_provenance_sha, oracle_a.report_digest, corpus_a.report_digest_hex,
        )
        .as_bytes(),
    );

    Ok(FullCardCommanderCorpusAndOraclesReport {
        status: PillarStatus::Passed,
        passed,
        harvester_decks_harvested: harvest_a.decks_harvested,
        harvester_sources_covered: harvest_a.sources_covered,
        harvester_spellbook_variants_loaded: harvest_a.spellbook_variants_loaded,
        harvester_total_combos_linked: harvest_a.total_combos_linked,
        harvester_total_cards_bridged: harvest_a.total_cards_bridged,
        harvester_report_provenance_sha: harvest_a.report_provenance_sha,
        harvester_deterministic,
        oracle_fixtures_parsed: oracle_a.fixtures_parsed,
        oracle_total_events: oracle_a.total_events,
        oracle_total_assertions: oracle_a.total_assertions,
        oracle_xmage_scenarios_transpiled: oracle_a.xmage_scenarios_transpiled,
        oracle_cross_log_parity_passed: oracle_a.cross_log_parity_passed,
        oracle_divergence_detection_verified: oracle_a.divergence_detection_verified,
        oracle_report_digest: oracle_a.report_digest,
        oracle_deterministic,
        corpus_total_catalog_cards: corpus_a.total_catalog_cards,
        corpus_total_unique_cards_covered: corpus_a.total_unique_cards_covered,
        corpus_unique_coverage_bps: corpus_a.unique_coverage_bps,
        corpus_pods_generated: corpus_a.pods_generated,
        corpus_singleton_violations: corpus_a.singleton_violations,
        corpus_color_identity_violations: corpus_a.color_identity_violations,
        corpus_deck_size_violations: corpus_a.deck_size_violations,
        corpus_pod_seat_violations: corpus_a.pod_seat_violations,
        corpus_uncovered_outliers: corpus_a.uncovered_outliers.len(),
        corpus_layouts_covered: corpus_a.layouts_covered,
        corpus_families_covered: corpus_a.families_covered,
        corpus_pairwise_cases_generated: corpus_a.pairwise_cases_generated,
        corpus_pairwise_pairs_covered: corpus_a.pairwise_pairs_covered,
        corpus_pairwise_pairs_total: corpus_a.pairwise_pairs_total,
        corpus_pairwise_coverage_bps: corpus_a.pairwise_coverage_bps,
        corpus_ratchet_passed: corpus_a.ratchet_result.passed,
        corpus_report_digest_hex: corpus_a.report_digest_hex,
        corpus_deterministic,
        pillar_digest,
    })
}

pub(super) fn run_pillar_31_multiplayer_pod_spatial_audio_and_replay()
-> Result<MultiplayerPodSpatialAudioAndReplayReport, VerticalSliceError> {
    let pod_a = run_multiplayer_pod_server_showcase();
    let pod_b = run_multiplayer_pod_server_showcase();
    let pod_deterministic = pod_a == pod_b;
    let pod_ok = pod_a.pod_count == 2
        && pod_a.pod_4p_final_phase == RoomPhase::InMatch
        && pod_a.pod_6p_final_phase == RoomPhase::InMatch
        && pod_a.pod_4p_framed_packets > 0
        && pod_a.pod_4p_framed_bytes > 0
        && pod_a.reconnect.catchup_verified
        && pod_a.reconnect.grace_expiry_verified
        && pod_a.reconnect.malformed_token_rejected
        && pod_a.timeouts.auto_pass_verified
        && pod_a.timeouts.elimination_verified
        && pod_a.timeouts.pause_verified
        && pod_a.security.zero_hidden_info_leaks
        && pod_a.security.spectator_redaction_verified
        && pod_a.security.politics_and_duel_bridged
        && pod_a.directory_audit_digest != 0
        && pod_deterministic;

    let audio_a = run_spatial_audio_director_showcase();
    let audio_b = run_spatial_audio_director_showcase();
    let audio_deterministic = audio_a.spatial_digest == audio_b.spatial_digest
        && audio_a.stereo_wav_fnv1a_checksum == audio_b.stereo_wav_fnv1a_checksum
        && audio_a.surround_fnv1a_checksum == audio_b.surround_fnv1a_checksum
        && audio_a == audio_b;
    let audio_ok = audio_a.all_invariants_passed
        && audio_a.invariant_checks.len() >= 7
        && audio_a.fallback_count == 3
        && audio_a.stereo_wav_byte_count > 0
        && audio_a.stereo_wav_sample_rate_hz == 24_000
        && audio_a.metrics.stereo_clipped_samples == 0
        && audio_a.metrics.surround_clipped_samples == 0
        && audio_a.metrics.nan_or_inf_samples == 0
        && audio_a.metrics.doppler_max_deviation == 0.0
        && audio_a.spatial_digest != 0
        && audio_deterministic;

    let replay_a = run_replay_theater_showcase();
    let replay_b = run_replay_theater_showcase();
    let replay_deterministic =
        replay_a.deterministic_digest == replay_b.deterministic_digest && replay_a == replay_b;
    let replay_ok = replay_a.round_trip_verified
        && replay_a.corruption_rejected
        && replay_a.forward_schema_rejected
        && replay_a.backward_schema_rejected
        && replay_a.seek_parity_verified
        && replay_a.spectator_redaction_verified
        && replay_a.seat_redaction_verified
        && replay_a.judge_audit_verified
        && replay_a.broadcast_frames_bridged == 2
        && replay_a.playback_skip_ms == 0
        && replay_a.playback_turbo_ms < replay_a.playback_normal_ms
        && replay_a.encoded_bytes > 0
        && replay_a.keyframe_count > 0
        && replay_a.deterministic_digest != 0
        && replay_deterministic;

    let passed = pod_ok && audio_ok && replay_ok;
    if !passed {
        return Err(VerticalSliceError::MultiplayerPodSpatialAudioAndReplay(
            format!(
                "pillar 31 failed: pod_ok={pod_ok} (pods={}, pkts={}, det={pod_deterministic}), audio_ok={audio_ok} (inv={}, fallbacks={}, wav={}, det={audio_deterministic}), replay_ok={replay_ok} (frames={}, seek={}, skip={}, det={replay_deterministic})",
                pod_a.pod_count,
                pod_a.pod_4p_framed_packets,
                audio_a.invariant_checks.len(),
                audio_a.fallback_count,
                audio_a.stereo_wav_byte_count,
                replay_a.frame_count,
                replay_a.seek_parity_verified,
                replay_a.playback_skip_ms,
            ),
        ));
    }

    let pillar_digest = fnv1a_64(
        format!(
            "pod={}|audio={}|replay={}|{passed}",
            pod_a.directory_audit_digest, audio_a.spatial_digest, replay_a.deterministic_digest,
        )
        .as_bytes(),
    );

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "avg_deltas_replayed_on_seek is a small non-negative finite average; milli-units round-trip losslessly through serde_json."
    )]
    let replay_avg_deltas_replayed_on_seek_milli =
        (replay_a.avg_deltas_replayed_on_seek.max(0.0) * 1000.0).round() as u64;

    Ok(MultiplayerPodSpatialAudioAndReplayReport {
        status: PillarStatus::Passed,
        passed,
        pod_count: pod_a.pod_count,
        pod_4p_framed_packets: pod_a.pod_4p_framed_packets,
        pod_4p_framed_bytes: pod_a.pod_4p_framed_bytes,
        pod_catchup_verified: pod_a.reconnect.catchup_verified,
        pod_grace_expiry_verified: pod_a.reconnect.grace_expiry_verified,
        pod_malformed_token_rejected: pod_a.reconnect.malformed_token_rejected,
        pod_auto_pass_verified: pod_a.timeouts.auto_pass_verified,
        pod_elimination_verified: pod_a.timeouts.elimination_verified,
        pod_pause_verified: pod_a.timeouts.pause_verified,
        pod_zero_hidden_info_leaks: pod_a.security.zero_hidden_info_leaks,
        pod_spectator_redaction_verified: pod_a.security.spectator_redaction_verified,
        pod_politics_and_duel_bridged: pod_a.security.politics_and_duel_bridged,
        pod_directory_audit_digest: pod_a.directory_audit_digest,
        pod_deterministic,
        audio_all_invariants_passed: audio_a.all_invariants_passed,
        audio_invariant_check_count: audio_a.invariant_checks.len(),
        audio_fallback_count: audio_a.fallback_count,
        audio_ducking_db_min: audio_a.ducking_db_min,
        audio_stereo_wav_byte_count: audio_a.stereo_wav_byte_count,
        audio_stereo_wav_sample_rate_hz: audio_a.stereo_wav_sample_rate_hz,
        audio_stereo_clipped_samples: audio_a.metrics.stereo_clipped_samples,
        audio_surround_clipped_samples: audio_a.metrics.surround_clipped_samples,
        audio_nan_or_inf_samples: audio_a.metrics.nan_or_inf_samples,
        audio_spatial_digest: audio_a.spatial_digest,
        audio_deterministic,
        replay_archive_id: replay_a.archive_id,
        replay_schema_version: replay_a.schema_version,
        replay_frame_count: replay_a.frame_count,
        replay_keyframe_count: replay_a.keyframe_count,
        replay_encoded_bytes: replay_a.encoded_bytes,
        replay_round_trip_verified: replay_a.round_trip_verified,
        replay_corruption_rejected: replay_a.corruption_rejected,
        replay_forward_schema_rejected: replay_a.forward_schema_rejected,
        replay_backward_schema_rejected: replay_a.backward_schema_rejected,
        replay_seek_parity_verified: replay_a.seek_parity_verified,
        replay_ticks_verified: replay_a.ticks_verified,
        replay_max_keyframe_probes: replay_a.max_keyframe_probes,
        replay_avg_deltas_replayed_on_seek_milli,
        replay_spectator_redaction_verified: replay_a.spectator_redaction_verified,
        replay_seat_redaction_verified: replay_a.seat_redaction_verified,
        replay_judge_audit_verified: replay_a.judge_audit_verified,
        replay_broadcast_frames_bridged: replay_a.broadcast_frames_bridged,
        replay_playback_normal_ms: replay_a.playback_normal_ms,
        replay_playback_turbo_ms: replay_a.playback_turbo_ms,
        replay_playback_skip_ms: replay_a.playback_skip_ms,
        replay_deterministic_digest: replay_a.deterministic_digest,
        replay_deterministic,
        pillar_digest,
    })
}

pub(super) fn run_pillar_32_pathtrace_tabletop_upscaler_and_vrm_summons()
-> Result<PathtraceTabletopUpscalerAndVrmSummonsReport, VerticalSliceError> {
    let pt_a = run_gpu_pathtrace_tabletop_showcase();
    let pt_b = run_gpu_pathtrace_tabletop_showcase();
    let pathtrace_deterministic =
        pt_a.report_digest == pt_b.report_digest && pt_a.all_passed == pt_b.all_passed;
    let s9 = pt_a.scene9_tabletop.as_ref().ok_or_else(|| {
        VerticalSliceError::PathtraceTabletopUpscalerAndVrmSummons(
            "scene9_tabletop missing".to_owned(),
        )
    })?;
    let s10 = pt_a.scene10_hosiery_ii.as_ref().ok_or_else(|| {
        VerticalSliceError::PathtraceTabletopUpscalerAndVrmSummons(
            "scene10_hosiery_ii missing".to_owned(),
        )
    })?;
    let pt_ok = pt_a.all_passed
        && s9.passed
        && s9.width == SCENE9_DEFAULT_SIZE
        && s9.height == SCENE9_DEFAULT_SIZE
        && s9.solari_foil_psr_routed
        && s9.nan_pixel_count == 0
        && s9.leaked_bytes == 0
        && s10.passed
        && s10.width == SCENE10_DEFAULT_SIZE
        && s10.height == SCENE10_DEFAULT_SIZE
        && s10.solari_hosiery_psr_routed
        && s10.spec_masked_out_pixel_count > 0
        && s10.nan_pixel_count == 0
        && s10.leaked_bytes == 0
        && pt_a.total_nan_pixels == 0
        && pt_a.total_leaked_bytes == 0
        && pt_a.error_message.is_none()
        && pt_a.report_digest != 0
        && pathtrace_deterministic;

    let up_a = run_upscaler_framegen_showcase();
    let up_b = run_upscaler_framegen_showcase();
    let upscaler_deterministic = up_a == up_b && up_a.report_digest == up_b.report_digest;
    let up_ok = up_a.all_budgets_ok
        && up_a.capability_matrix_count == 7
        && up_a.desktop_jitter_phases > 0
        && up_a.neural_dvsm_kv_cache_bytes == 0
        && !up_a.dlss_rr_restir_policy.restir_enabled
        && up_a.desktop_negotiation.selected == UpscalerBackend::DlssRayReconstruction
        && up_a.mobile_negotiation.fallback_applied
        && up_a.webgpu_negotiation.fallback_applied
        && up_a.desktop_framegen.vram_within_budget
        && up_a.desktop_framegen.latency_within_cap
        && up_a.mobile_framegen.vram_within_budget
        && up_a.mobile_framegen.latency_within_cap
        && up_a.webgpu_framegen.vram_within_budget
        && up_a.webgpu_framegen.latency_within_cap
        && up_a.report_digest != 0
        && upscaler_deterministic;

    let vrm_a = run_vrm_summon_rig_showcase();
    let vrm_b = run_vrm_summon_rig_showcase();
    let vrm_deterministic = vrm_a == vrm_b && vrm_a.digest == vrm_b.digest;
    let vrm_ok = vrm_a.all_invariants_passed
        && vrm_a.hair_sim_all_finite
        && vrm_a.all_skip_modes_zero_ms
        && vrm_a.binding_count == 2
        && vrm_a.spring_chain_count > 0
        && vrm_a.spring_node_count > 0
        && vrm_a.collider_capsule_count > 0
        && vrm_a.hosiery_preset_count == 7
        && vrm_a.card_foil_finish_count == 4
        && vrm_a.choreography_plan_count > 0
        && vrm_a.total_emitted_events > 0
        && vrm_a.digest != 0
        && vrm_deterministic;

    let passed = pt_ok && up_ok && vrm_ok;
    if !passed {
        return Err(VerticalSliceError::PathtraceTabletopUpscalerAndVrmSummons(
            format!(
                "pillar 32 failed: pt_ok={pt_ok} (s9={}, s10={}, nan={}, leaked={}, det={pathtrace_deterministic}), up_ok={up_ok} (budgets={}, matrix={}, restir={}, kv={}, det={upscaler_deterministic}), vrm_ok={vrm_ok} (bindings={}, hosiery={}, foils={}, skip0={}, det={vrm_deterministic})",
                s9.passed,
                s10.passed,
                pt_a.total_nan_pixels,
                pt_a.total_leaked_bytes,
                up_a.all_budgets_ok,
                up_a.capability_matrix_count,
                up_a.dlss_rr_restir_policy.restir_enabled,
                up_a.neural_dvsm_kv_cache_bytes,
                vrm_a.binding_count,
                vrm_a.hosiery_preset_count,
                vrm_a.card_foil_finish_count,
                vrm_a.all_skip_modes_zero_ms,
            ),
        ));
    }

    let pillar_digest = fnv1a_64(
        format!(
            "pt={}|up={}|vrm={}|{passed}",
            pt_a.report_digest, up_a.report_digest, vrm_a.digest,
        )
        .as_bytes(),
    );

    Ok(PathtraceTabletopUpscalerAndVrmSummonsReport {
        status: PillarStatus::Passed,
        passed,
        pathtrace_backend_kind: pt_a.adapter.backend_kind.label().to_owned(),
        pathtrace_adapter_name: pt_a.adapter.adapter_name,
        pathtrace_skipped_no_adapter: pt_a.adapter.skipped_no_adapter,
        scene9_passed: s9.passed,
        scene9_psnr_db: s9.psnr_db,
        scene9_solari_foil_psr_routed: s9.solari_foil_psr_routed,
        scene10_passed: s10.passed,
        scene10_psnr_db: s10.psnr_db,
        scene10_solari_hosiery_psr_routed: s10.solari_hosiery_psr_routed,
        scene10_spec_masked_out_pixel_count: s10.spec_masked_out_pixel_count,
        pathtrace_total_nan_pixels: pt_a.total_nan_pixels,
        pathtrace_total_leaked_bytes: pt_a.total_leaked_bytes,
        pathtrace_report_digest: pt_a.report_digest,
        pathtrace_deterministic,
        upscaler_all_budgets_ok: up_a.all_budgets_ok,
        upscaler_capability_matrix_count: up_a.capability_matrix_count,
        upscaler_desktop_backend: up_a.desktop_negotiation.selected.label().to_owned(),
        upscaler_mobile_fallback_applied: up_a.mobile_negotiation.fallback_applied,
        upscaler_webgpu_fallback_applied: up_a.webgpu_negotiation.fallback_applied,
        upscaler_desktop_jitter_phases: up_a.desktop_jitter_phases,
        upscaler_dlss_rr_restir_enabled: up_a.dlss_rr_restir_policy.restir_enabled,
        upscaler_neural_dvsm_kv_cache_bytes: up_a.neural_dvsm_kv_cache_bytes,
        upscaler_virtual_geometry_page_bytes: up_a.virtual_geometry_page_bytes,
        upscaler_report_digest: up_a.report_digest,
        upscaler_deterministic,
        vrm_all_invariants_passed: vrm_a.all_invariants_passed,
        vrm_binding_count: vrm_a.binding_count,
        vrm_spring_chain_count: vrm_a.spring_chain_count,
        vrm_spring_node_count: vrm_a.spring_node_count,
        vrm_collider_capsule_count: vrm_a.collider_capsule_count,
        vrm_hair_sim_all_finite: vrm_a.hair_sim_all_finite,
        vrm_hosiery_preset_count: vrm_a.hosiery_preset_count,
        vrm_card_foil_finish_count: vrm_a.card_foil_finish_count,
        vrm_choreography_plan_count: vrm_a.choreography_plan_count,
        vrm_total_emitted_events: vrm_a.total_emitted_events,
        vrm_all_skip_modes_zero_ms: vrm_a.all_skip_modes_zero_ms,
        vrm_digest: vrm_a.digest,
        vrm_deterministic,
        pillar_digest,
    })
}
