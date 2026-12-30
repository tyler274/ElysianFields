use ef_live_settings::{
    ApplyMode, BottleneckKind, CardArtResolution, CardArtStylePreference, DEFAULT_REVERT_TIMEOUT_S,
    DecklistVisibility, DisplayRevertGuard, GameSettingsV1, GraphicsPreset, HairLod,
    HardwarePreset, HardwareProfile, KineticMenuStyle, LIVE_SETTINGS_KANI_HARNESS_COUNT,
    ListeningMode, MAX_ESTIMATED_FPS, MIN_ESTIMATED_FPS, MsaaMode, PresentMode, QualityTier,
    RayTracingTier, RaytracedAcousticsTier, RevertEvent, RevertState, SETTINGS_SCHEMA_VERSION,
    SettingsError, Upscaler, UpscalerMode, VolumetricFogQuality, VramStatus, WeatherWetnessQuality,
    WindowMode, all_setting_keys, estimate_fps, estimate_vram,
    kani_proofs::{
        check_estimated_fps_bounds, check_revert_guard_strict_timeout,
        check_vram_monotonic_scale_and_textures, check_vram_status_exhaustive_and_monotonic,
        check_vram_sum_invariant, quality_tier_from_u8,
    },
    recommend_settings,
};

#[test]
fn preset_vram_strictly_monotonic() {
    let profile = HardwareProfile::from_preset(HardwarePreset::DesktopRtx4090_24Gb);
    let presets = [
        GraphicsPreset::Low,
        GraphicsPreset::Medium,
        GraphicsPreset::High,
        GraphicsPreset::Ultra,
        GraphicsPreset::Cinematic,
    ];
    let mut prev_mb = 0u64;
    for preset in presets {
        let cfg = GameSettingsV1::from_preset(preset);
        let vram = estimate_vram(&profile, &cfg);
        assert_eq!(vram.total_estimated_mb, vram.sum_segments());
        assert!(
            vram.total_estimated_mb > prev_mb,
            "preset {preset:?} ({} MB) must exceed previous ({prev_mb} MB)",
            vram.total_estimated_mb
        );
        prev_mb = vram.total_estimated_mb;
    }
}

#[test]
fn recommendations_match_hardware_tiers_and_print_table() {
    let profiles = [
        (HardwarePreset::DesktopRtx4090_24Gb, 60),
        (HardwarePreset::DesktopRtx4090_24Gb, 120),
        (HardwarePreset::MidRange_8Gb, 60),
        (HardwarePreset::Laptop_6Gb, 60),
        (HardwarePreset::MobileSoc_4Gb, 60),
        (HardwarePreset::IntegratedWebGpu_2Gb, 60),
    ];

    let ref_high = GameSettingsV1::from_preset(GraphicsPreset::High);
    println!(
        "| Profile | Target | Preset | Res | Upscaler | RT | VRAM (MB) | Avail (MB) | Headroom | Status | Est FPS | Bottleneck |"
    );
    println!("| --- | ---: | --- | --- | --- | --- | ---: | ---: | ---: | --- | ---: | --- |");

    for (preset, target_fps) in profiles {
        let profile = HardwareProfile::from_preset(preset);
        let rec = recommend_settings(&profile, target_fps);
        let vram = estimate_vram(&profile, &rec);
        let fps = estimate_fps(&profile, &rec, &ref_high);
        println!(
            "| {} | {} | {:?} | {}x{} | {:?}/{:?} | {:?} | {} | {} | {} | {:?} | {:.1} | {:?} |",
            profile.gpu_name,
            target_fps,
            rec.graphics.preset,
            rec.display.width,
            rec.display.height,
            rec.graphics.upscaler,
            rec.graphics.upscaler_mode,
            rec.graphics.ray_tracing_tier,
            vram.total_estimated_mb,
            vram.available_budget_mb,
            vram.headroom_mb,
            vram.status,
            fps.estimated_fps,
            fps.bottleneck
        );
        assert_eq!(
            vram.status,
            VramStatus::Green,
            "{} recommendation must stay in VramStatus::Green",
            profile.gpu_name
        );
        assert!((MIN_ESTIMATED_FPS..=MAX_ESTIMATED_FPS).contains(&fps.estimated_fps));
    }

    let rtx4090 = HardwareProfile::from_preset(HardwarePreset::DesktopRtx4090_24Gb);
    let rtx_rec_60 = recommend_settings(&rtx4090, 60);
    assert_eq!(
        rtx_rec_60.graphics.ray_tracing_tier,
        RayTracingTier::FullSolariPt
    );
    assert_eq!(rtx_rec_60.graphics.texture_quality, QualityTier::Cinematic);
    assert_eq!(rtx_rec_60.graphics.shadow_quality, QualityTier::Cinematic);
    assert_eq!(rtx_rec_60.graphics.upscaler, Upscaler::Dlss);

    let laptop = HardwareProfile::from_preset(HardwarePreset::Laptop_6Gb);
    let laptop_rec = recommend_settings(&laptop, 60);
    assert_eq!(laptop_rec.graphics.ray_tracing_tier, RayTracingTier::Off);
    let laptop_vram = estimate_vram(&laptop, &laptop_rec);
    assert!(laptop_vram.headroom_mb >= 1024);

    let webgpu = HardwareProfile::from_preset(HardwarePreset::IntegratedWebGpu_2Gb);
    let webgpu_rec = recommend_settings(&webgpu, 60);
    assert_eq!(webgpu_rec.graphics.ray_tracing_tier, RayTracingTier::Off);
    assert_eq!(
        estimate_vram(&webgpu, &webgpu_rec).status,
        VramStatus::Green
    );
    assert!(
        estimate_vram(&rtx4090, &rtx_rec_60).total_estimated_mb
            > estimate_vram(&laptop, &laptop_rec).total_estimated_mb
    );
}

#[test]
fn cpu_bottleneck_emits_warning_tooltip() {
    let cpu_limited = HardwareProfile {
        gpu_name: "Fast GPU / Slow CPU".to_string(),
        total_vram_mb: 16_384,
        os_reserved_mb: 1_024,
        has_hw_rt: true,
        is_discrete: true,
        cpu_threads: 2,
        measured_baseline_fps: 75.0,
        measured_cpu_ms: 14.0,
        measured_gpu_ms: 5.0,
    };
    let base = GameSettingsV1::from_preset(GraphicsPreset::High);
    let mut heavy_cpu = base.clone();
    heavy_cpu.audio.raytraced_acoustics = RaytracedAcousticsTier::Ultra;
    heavy_cpu.graphics.hair_lod = HairLod::VolumetricStrands;

    let est = estimate_fps(&cpu_limited, &heavy_cpu, &base);
    assert_eq!(est.bottleneck, BottleneckKind::CpuBound);
    let warning = est.warning.expect("CPU-bound profile must emit warning");
    assert!(warning.contains("CPU-bound"));
    assert!(
        est.per_setting_deltas
            .iter()
            .any(|d| d.key == "audio.raytraced_acoustics" && d.tooltip.contains("FPS"))
    );
}

#[test]
fn vram_thrash_flags_red_and_bottleneck() {
    let tiny = HardwareProfile::from_preset(HardwarePreset::IntegratedWebGpu_2Gb);
    let base = GameSettingsV1::from_preset(GraphicsPreset::Low);
    let cinematic = GameSettingsV1::from_preset(GraphicsPreset::Cinematic);

    let vram = estimate_vram(&tiny, &cinematic);
    assert_eq!(vram.status, VramStatus::Red);
    assert!(vram.headroom_mb < 0);

    let est = estimate_fps(&tiny, &cinematic, &base);
    assert_eq!(est.bottleneck, BottleneckKind::VramThrash);
    assert!(est.warning.is_some());
    assert!(est.estimated_fps < 15.0);
}

#[test]
fn display_revert_guard_confirm_and_timeout_and_bad_dt() {
    let prev = GameSettingsV1::from_preset(GraphicsPreset::High);
    let mut cand = prev.clone();
    cand.display.width = 2560;
    cand.display.height = 1440;
    cand.display.window_mode = WindowMode::Fullscreen;

    // Confirm path
    let mut guard = DisplayRevertGuard::new();
    assert!((guard.timeout_seconds() - DEFAULT_REVERT_TIMEOUT_S).abs() < 1.0e-5);
    guard.begin_change(prev.clone(), cand.clone());
    assert!(guard.is_pending());
    assert_eq!(guard.tick(5.0), RevertEvent::Pending { remaining_s: 10.0 });
    assert_eq!(guard.confirm(), Some(cand.clone()));
    assert_eq!(
        guard.state(),
        &RevertState::Confirmed {
            active: cand.clone()
        }
    );
    guard.acknowledge();
    assert_eq!(guard.state(), &RevertState::Idle);

    // Timeout revert + bad dt rejection + chained edit preserves original previous
    let mut cand2 = cand.clone();
    cand2.display.width = 3840;
    cand2.display.height = 2160;
    guard.begin_change(prev.clone(), cand);
    guard.begin_change(GameSettingsV1::from_preset(GraphicsPreset::Low), cand2);
    assert_eq!(guard.tick(-1.0), RevertEvent::InvalidDeltaTime);
    assert_eq!(guard.tick(f32::NAN), RevertEvent::InvalidDeltaTime);
    assert_eq!(guard.tick(f32::INFINITY), RevertEvent::InvalidDeltaTime);
    assert_eq!(guard.remaining_seconds(), Some(15.0));

    assert_eq!(guard.tick(10.0), RevertEvent::Pending { remaining_s: 5.0 });
    assert_eq!(
        guard.tick(5.0),
        RevertEvent::Reverted {
            restored: prev.clone()
        }
    );
    assert_eq!(guard.state(), &RevertState::Reverted { restored: prev });
}

#[test]
fn checksummed_json_roundtrip_and_tamper_rejection() {
    let mut cfg = GameSettingsV1::from_preset(GraphicsPreset::Ultra);
    cfg.display.width = 3440;
    cfg.display.height = 1440;
    cfg.display.target_fps = 120;
    cfg.audio.master_db = -2.5;
    cfg.ux.deaf_hoh_audio_visualizer = true;
    cfg.ux.font_scale = 1.25;

    let saved = cfg.save_to_string().expect("valid settings serialize");
    let loaded = GameSettingsV1::load_from_string(&saved).expect("roundtrip succeeds");
    assert_eq!(loaded, cfg);

    // Tamper payload character -> checksum mismatch
    let tampered = saved.replace("3440", "3441");
    let err = GameSettingsV1::load_from_string(&tampered).expect_err("tamper must fail");
    assert!(matches!(err, SettingsError::ChecksumMismatch { .. }));

    // Unsupported schema version
    let bad_schema = saved.replace(
        &format!("\"schema_version\": {SETTINGS_SCHEMA_VERSION}"),
        "\"schema_version\": 99",
    );
    let err = GameSettingsV1::load_from_string(&bad_schema).expect_err("bad schema must fail");
    assert!(matches!(
        err,
        SettingsError::UnsupportedSchemaVersion { found: 99, .. }
    ));

    // Malformed envelope JSON
    let err = GameSettingsV1::load_from_string("{not json").expect_err("malformed must fail");
    assert!(matches!(err, SettingsError::MalformedEnvelope(_)));
}

#[test]
fn zero_restart_across_every_field() {
    let a = GameSettingsV1::from_preset(GraphicsPreset::Low);
    let mut b = GameSettingsV1::from_preset(GraphicsPreset::Cinematic);
    b.display.width = 3840;
    b.display.height = 2160;
    b.display.present_mode = PresentMode::Mailbox;
    b.display.window_mode = WindowMode::Fullscreen;
    b.display.render_scale = 1.5;
    b.display.target_fps = 144;
    b.graphics.upscaler = Upscaler::Dlss;
    b.graphics.upscaler_mode = UpscalerMode::Performance;
    b.audio.listening_mode = ListeningMode::SpeakersStereo;
    b.audio.master_db = -3.0;
    b.audio.music_db = -12.0;
    b.audio.sfx_db = -1.5;
    b.audio.voice_db = 1.0;
    b.audio.weather_db = -18.0;
    b.ux.kinetic_menu_style = KineticMenuStyle::StickerOrbit;
    b.ux.reduced_motion = true;
    b.ux.deaf_hoh_audio_visualizer = true;
    b.ux.auto_pass_no_legal_moves = false;
    b.ux.decklist_visibility_default = DecklistVisibility::Open;
    b.ux.font_scale = 1.5;
    b.card_art.art_style = CardArtStylePreference::HsrGenerated;
    b.card_art.preferred_resolution = CardArtResolution::Large;
    b.card_art.prefer_alternate_printings = true;
    b.card_art.cache_max_mib = 1024;
    b.card_art.auto_fallback_procedural = false;

    let plans = a.requires_restart(&b);
    let expected_keys = all_setting_keys();
    assert_eq!(plans.len(), expected_keys.len());
    for key in expected_keys {
        let plan = plans
            .iter()
            .find(|p| p.key == *key)
            .unwrap_or_else(|| panic!("missing change plan for {key}"));
        assert!(
            !plan.requires_app_restart,
            "setting {key} must never require app restart"
        );
        assert!(matches!(
            plan.apply_mode,
            ApplyMode::HotApply | ApplyMode::SoftReconfigurePipeline
        ));
    }
    assert!(plans.iter().filter(|p| p.needs_display_confirm).count() == 4);
}

#[test]
fn pure_rust_tests_cover_all_five_kani_helpers() {
    assert_eq!(LIVE_SETTINGS_KANI_HARNESS_COUNT, 5);

    // 1. Exact VRAM sum with zero overflow
    for raw in 0u8..5 {
        let mut cfg = GameSettingsV1::from_preset(GraphicsPreset::High);
        cfg.graphics.texture_quality = quality_tier_from_u8(raw);
        cfg.graphics.shadow_quality = quality_tier_from_u8(raw.wrapping_add(2));
        cfg.graphics.msaa = MsaaMode::Sample4;
        cfg.graphics.volumetric_fog = VolumetricFogQuality::FullRes;
        cfg.graphics.weather_wetness_quality = WeatherWetnessQuality::RivuletsFull;
        assert!(check_vram_sum_invariant(&cfg, 8192, true));
        assert!(check_vram_sum_invariant(&cfg, 2048, false));
    }

    // 2. Monotonicity across render_scale and texture_quality
    let scales = [0.5f32, 0.75, 1.0, 1.25, 1.5, 2.0];
    let tiers = [
        QualityTier::Low,
        QualityTier::Medium,
        QualityTier::High,
        QualityTier::Ultra,
        QualityTier::Cinematic,
    ];
    for i in 0..scales.len() {
        for j in i..scales.len() {
            for a in 0..tiers.len() {
                for b in a..tiers.len() {
                    assert!(check_vram_monotonic_scale_and_textures(
                        scales[i], scales[j], tiers[a], tiers[b]
                    ));
                }
            }
        }
    }

    // 3. Exhaustive & monotonic VramStatus classification
    for is_discrete in [true, false] {
        for avail in [1024u64, 2048, 4096, 8192, 24_576] {
            let mut prev = 0u64;
            while prev <= avail + 2048 {
                let next = prev + 512;
                assert!(check_vram_status_exhaustive_and_monotonic(
                    prev,
                    next,
                    avail,
                    is_discrete
                ));
                prev = next;
            }
        }
    }

    // 4. Strict revert timer behavior
    assert!(check_revert_guard_strict_timeout(15.0, 5.0, 10.0));
    assert!(check_revert_guard_strict_timeout(15.0, 5.0, 5.0));
    assert!(check_revert_guard_strict_timeout(15.0, -2.0, 20.0));
    assert!(check_revert_guard_strict_timeout(15.0, f32::NAN, 1.0));
    assert!(check_revert_guard_strict_timeout(0.0, 15.0, 0.0));

    // 5. FPS bounds under extreme and non-finite inputs
    assert!(check_estimated_fps_bounds(0.0, 0.0, 1.0));
    assert!(check_estimated_fps_bounds(0.01, 0.01, 1.0));
    assert!(check_estimated_fps_bounds(5000.0, 5000.0, 10.0));
    assert!(check_estimated_fps_bounds(
        f32::NAN,
        f32::INFINITY,
        f32::NAN
    ));
    assert!(check_estimated_fps_bounds(-5.0, 16.6, -2.0));
}
