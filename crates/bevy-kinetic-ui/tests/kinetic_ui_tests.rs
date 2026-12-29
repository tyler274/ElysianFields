//! Offline integration tests for `bevy-kinetic-ui`:
//! - All 12 `@if(...)` WESL shader permutations validated through `naga 30.0.2` (WGSL/SPIR-V/MSL)
//! - Exact uniform ABI layout verification (112 B panel, 64 B wipe, 80 B backdrop)
//! - Three clean-room style preset parameter ranges (`PunkCutout`, `PainterlySerif`, `StickerOrbit`)
//! - Analytical spring convergence, `5-8%` underdamped overshoot check for `StickerOrbit`
//! - `REDUCED_MOTION` instant-snap bypass for scalars, vectors, and camera choreography
//! - State-dependent `(FromTab, ToTab)` transition lookup differentiation
//! - `UiSfxEvent` pan/intensity normalization and headless ECS plugin dispatch
//! - Pure-ASCII and clean-room IP hygiene audit across `crates/bevy-kinetic-ui/`

use std::fs;
use std::path::Path;

use bevy::app::App;
use bevy::asset::Assets;
use bevy::ecs::message::Messages;
use bevy::math::Vec3;
use bevy::shader::Shader;
use bevy_kinetic_ui::{
    BevyKineticUiPlugin, CameraChoreographer, HALFTONE_BACKDROP_UNIFORM_BYTES,
    HalftoneBackdropFlags, HalftoneBackdropUniforms, KineticThemePreset, KineticThemeStyle,
    KineticUiRegistry, KineticWipeUniforms, MenuPoseTransitionTable, MenuTabId, MotionMode,
    REDUCED_MOTION_SPEED_SCALE, SKEWED_PANEL_UNIFORM_BYTES, SkewedPanelFlags, SkewedPanelUniforms,
    SpringParams, SpringScalar, SpringVec3, TransitionCurveKind, UiSfxEvent, UiSfxKind,
    WESL_HALFTONE_GHOST_BACKDROP, WESL_KINETIC_WIPE_TRANSITION, WESL_SKEWED_TRAPEZOID_PANEL,
    WIPE_TRANSITION_UNIFORM_BYTES, WipeTransitionFlags, compile_halftone_backdrop_wesl,
    compile_skewed_panel_wesl, compile_wipe_transition_wesl, cubic_bezier_eval,
    damping_ratio_from_overshoot, evaluate_halftone_drift, evaluate_skewed_uv,
    evaluate_wipe_progress, exp_ease_out, overshoot_ratio, settle_time_ms,
    shortest_angle_delta_deg, validate_all_crate_shaders,
};
use ef_shader_lab::{
    CompiledShaderArtifact, ShaderTargetBackend, cross_compile_wgsl, reflect_struct_layout,
};

const SPIRV_MAGIC: u32 = 0x0723_0203;

const FORBIDDEN_CLEAN_ROOM_TERMS: &[&str] = &[
    "persona",
    "metaphor",
    "refantazio",
    "zenless",
    "zzz",
    "honkai",
    "hsr",
    "genshin",
    "hoyoverse",
    "mihoyo",
    "mtg",
    "elysian",
    concat!("nihi", "lux"),
    "kafka",
    "firefly",
    "skirk",
    "stelle",
    "caelus",
    concat!("/ho", "me/"),
    concat!("da", "b-"),
    concat!("p-da", "b-"),
];

fn assert_spirv_and_msl(name: &str, wgsl: &str) {
    let spv = cross_compile_wgsl(name, wgsl, ShaderTargetBackend::Spirv)
        .expect("SPIR-V cross-compile must succeed");
    match spv {
        CompiledShaderArtifact::Spirv(words) => {
            assert_eq!(words.first().copied(), Some(SPIRV_MAGIC), "{name}");
        }
        other => panic!("expected SPIR-V for {name}, got {other:?}"),
    }

    let msl = cross_compile_wgsl(name, wgsl, ShaderTargetBackend::Msl)
        .expect("MSL cross-compile must succeed");
    match msl {
        CompiledShaderArtifact::Msl(src) => {
            assert!(src.contains("metal_stdlib"), "{name}");
        }
        other => panic!("expected MSL for {name}, got {other:?}"),
    }
}

#[test]
fn all_twelve_wesl_permutations_validate_across_wgsl_spirv_and_msl() {
    let suite = validate_all_crate_shaders().expect("all 12 WESL permutations must validate");
    assert_eq!(suite.panel_permutations, 4);
    assert_eq!(suite.wipe_permutations, 4);
    assert_eq!(suite.backdrop_permutations, 4);
    assert_eq!(suite.total_permutations, 12);
    assert!(suite.all_valid);
    assert_eq!(suite.reports.len(), 12);

    for report in &suite.reports {
        assert!(report.validation_ok, "{}", report.shader_name);
        assert!(report.wgsl_out_bytes > 0, "{}", report.shader_name);
        assert!(report.spirv_words > 0, "{}", report.shader_name);
        assert!(report.msl_out_bytes > 0, "{}", report.shader_name);
        assert!(report.entry_points.iter().any(|e| e == "vs_main"));
        assert!(report.entry_points.iter().any(|e| e == "fs_main"));
        println!(
            "{} wgsl={}B spv={}w msl={}B digest=0x{:016x}",
            report.shader_name,
            report.wgsl_out_bytes,
            report.spirv_words,
            report.msl_out_bytes,
            report.digest
        );
    }

    for flags in SkewedPanelFlags::all_permutations() {
        let compiled = compile_skewed_panel_wesl(flags).expect("compile skewed panel");
        assert_spirv_and_msl(&compiled.module_path, &compiled.wgsl_source);
    }
    for flags in WipeTransitionFlags::all_permutations() {
        let compiled = compile_wipe_transition_wesl(flags).expect("compile wipe transition");
        assert_spirv_and_msl(&compiled.module_path, &compiled.wgsl_source);
    }
    for flags in HalftoneBackdropFlags::all_permutations() {
        let compiled = compile_halftone_backdrop_wesl(flags).expect("compile halftone backdrop");
        assert_spirv_and_msl(&compiled.module_path, &compiled.wgsl_source);
    }
}

#[test]
fn uniform_struct_layouts_match_naga_reflection_exact_sizes() {
    assert_eq!(SkewedPanelUniforms::byte_size(), SKEWED_PANEL_UNIFORM_BYTES);
    assert_eq!(
        KineticWipeUniforms::byte_size(),
        WIPE_TRANSITION_UNIFORM_BYTES
    );
    assert_eq!(
        HalftoneBackdropUniforms::byte_size(),
        HALFTONE_BACKDROP_UNIFORM_BYTES
    );

    let panel_wgsl = compile_skewed_panel_wesl(SkewedPanelFlags::default())
        .expect("panel compile")
        .wgsl_source;
    let panel_layout =
        reflect_struct_layout("panel", &panel_wgsl, "SkewedPanelUniforms").expect("panel reflect");
    assert_eq!(panel_layout.byte_size as usize, SKEWED_PANEL_UNIFORM_BYTES);

    let wipe_wgsl = compile_wipe_transition_wesl(WipeTransitionFlags::default())
        .expect("wipe compile")
        .wgsl_source;
    let wipe_layout =
        reflect_struct_layout("wipe", &wipe_wgsl, "KineticWipeUniforms").expect("wipe reflect");
    assert_eq!(
        wipe_layout.byte_size as usize,
        WIPE_TRANSITION_UNIFORM_BYTES
    );

    let backdrop_wgsl = compile_halftone_backdrop_wesl(HalftoneBackdropFlags::default())
        .expect("backdrop compile")
        .wgsl_source;
    let backdrop_layout =
        reflect_struct_layout("backdrop", &backdrop_wgsl, "HalftoneBackdropUniforms")
            .expect("backdrop reflect");
    assert_eq!(
        backdrop_layout.byte_size as usize,
        HALFTONE_BACKDROP_UNIFORM_BYTES
    );
}

#[test]
fn three_theme_presets_encode_exact_target_parameter_ranges() {
    for style in KineticThemeStyle::ALL {
        let preset = style.preset();
        preset.validate().expect("preset must satisfy bounds");
    }

    let punk = KineticThemePreset::punk_cutout();
    assert!((18.0..=25.0).contains(&punk.diagonal_split_deg));
    assert!((-12.0..=-6.0).contains(&punk.panel_skew_deg));
    assert!((-14.0..=-8.0).contains(&punk.title_tilt_deg));
    assert!((120.0..=180.0).contains(&punk.wipe_duration_ms));
    assert_eq!(punk.confirm_flash_frames, 1);

    let painterly = KineticThemePreset::painterly_serif();
    assert!((25.0..=35.0).contains(&painterly.root_camera_roll_deg));
    assert!((painterly.subject_screen_offset_x - 0.55).abs() < 1.0e-5);
    assert!((painterly.diagonal_split_deg - 28.0).abs() < 1.0e-5);
    assert!((180.0..=240.0).contains(&painterly.brush_sweep_ms));

    let sticker = KineticThemePreset::sticker_orbit();
    assert!((-18.0..=-15.0).contains(&sticker.tab_skew_deg));
    assert!((5.0..=10.0).contains(&sticker.skill_shot_roll_deg));
    assert!((135.0..=150.0).contains(&sticker.equipment_orbit_yaw_deg));
    assert!((260.0..=320.0).contains(&sticker.orbit_duration_ms));
    assert!((0.05..=0.08).contains(&sticker.target_overshoot_ratio));
}

#[test]
fn sticker_orbit_spring_hits_five_to_eight_percent_overshoot_and_converges() {
    let preset = KineticThemePreset::sticker_orbit();
    let params = SpringParams::from_overshoot_and_settle_ms(
        preset.target_overshoot_ratio,
        preset.orbit_duration_ms,
    );

    let theoretical_mp = overshoot_ratio(params.damping_ratio);
    assert!(
        (0.05..=0.08).contains(&theoretical_mp),
        "theoretical overshoot {theoretical_mp} outside 5..8%"
    );
    let roundtrip_zeta = damping_ratio_from_overshoot(theoretical_mp);
    assert!((roundtrip_zeta - params.damping_ratio).abs() < 1.0e-4);

    let est_settle = settle_time_ms(params.omega_n, params.damping_ratio);
    assert!(
        (260.0..=320.0).contains(&est_settle),
        "settle time {est_settle} ms outside 260..320 ms"
    );

    let mut spring = SpringScalar::new(0.0, params);
    let target = preset.equipment_orbit_yaw_deg;
    spring.set_target(target, MotionMode::Standard);

    let mut peak = 0.0_f32;
    let dt = 1.0 / 240.0;
    for _ in 0..240 {
        let v = spring.step(dt, MotionMode::Standard);
        if v > peak {
            peak = v;
        }
    }

    let measured_overshoot = (peak - target) / target;
    assert!(
        (0.05..=0.08).contains(&measured_overshoot),
        "measured overshoot {measured_overshoot} outside 5..8%"
    );
    assert!(spring.is_settled(0.05), "spring must converge after 1s");

    // Verify critically damped and overdamped stability on large frame delta.
    let crit = SpringParams::critically_damped(150.0);
    let mut crit_s = SpringScalar::new(0.0, crit);
    crit_s.set_target(100.0, MotionMode::Standard);
    let after_big_dt = crit_s.step(0.5, MotionMode::Standard);
    assert!(after_big_dt.is_finite() && after_big_dt <= 100.001);

    let over = SpringParams::from_stiffness_damping(120.0, 32.0);
    assert!(over.damping_ratio > 1.0);
    let mut over_s = SpringScalar::new(0.0, over);
    over_s.set_target(100.0, MotionMode::Standard);
    let over_val = over_s.step(0.25, MotionMode::Standard);
    assert!(over_val.is_finite() && (0.0..=100.0).contains(&over_val));
}

#[test]
fn reduced_motion_snaps_scalars_vec3_and_camera_instantly() {
    let params = SpringParams::from_overshoot_and_settle_ms(0.065, 290.0);
    let mut scalar = SpringScalar::new(0.0, params);
    scalar.set_target(142.5, MotionMode::ReducedMotion);
    assert_eq!(scalar.value, 142.5);
    assert_eq!(scalar.velocity, 0.0);

    let mut vec_spring = SpringVec3::new(Vec3::ZERO, params);
    vec_spring.set_target(Vec3::new(3.0, -2.0, 5.0), MotionMode::Standard);
    let _ = vec_spring.step(0.016, MotionMode::Standard);
    let val = vec_spring.step(0.016, MotionMode::ReducedMotion);
    assert_eq!(val, Vec3::new(3.0, -2.0, 5.0));
    assert_eq!(vec_spring.velocity, Vec3::ZERO);

    let mut choreographer =
        CameraChoreographer::new(KineticThemePreset::punk_cutout(), MotionMode::ReducedMotion);
    let sfx = choreographer
        .request_transition(MenuTabId::Equipment)
        .expect("should emit sfx event");
    assert!(sfx.is_valid());
    let shot = choreographer.current_shot();
    let expected = choreographer.pose_table.landing_shot(MenuTabId::Equipment);
    assert!((shot.orbit_yaw_deg - expected.orbit_yaw_deg).abs() < 1.0e-4);
    assert!(!choreographer.is_flash_inverted());
    assert_eq!(choreographer.wipe_progress, 1.0);
    assert!(choreographer.is_idle());
}

#[test]
fn transition_lookup_depends_on_origin_and_destination_tabs() {
    let preset = KineticThemePreset::sticker_orbit();
    let table = MenuPoseTransitionTable::for_preset(&preset);

    let root_to_equip = table.lookup(MenuTabId::Root, MenuTabId::Equipment);
    let stats_to_equip = table.lookup(MenuTabId::Stats, MenuTabId::Equipment);
    let skills_to_equip = table.lookup(MenuTabId::Skills, MenuTabId::Equipment);

    assert_eq!(root_to_equip.curve, TransitionCurveKind::UnderdampedSpring);
    assert!(matches!(
        stats_to_equip.curve,
        TransitionCurveKind::CubicBezier { .. }
    ));
    assert_ne!(root_to_equip.wipe_angle_deg, stats_to_equip.wipe_angle_deg);
    assert_ne!(root_to_equip.sfx_pan, skills_to_equip.sfx_pan);
    assert_ne!(stats_to_equip.duration_ms, skills_to_equip.duration_ms);
    assert_ne!(stats_to_equip.sfx_intensity, skills_to_equip.sfx_intensity);

    let back_to_root = table.lookup(MenuTabId::Equipment, MenuTabId::Root);
    assert_eq!(back_to_root.sfx_kind, UiSfxKind::BackCancel);
}

#[test]
fn easing_curves_angle_wrap_and_cpu_shader_helpers_behave_cleanly() {
    assert_eq!(exp_ease_out(0.0, 5.0), 0.0);
    assert_eq!(exp_ease_out(1.0, 5.0), 1.0);
    assert!(exp_ease_out(0.25, 5.0) > 0.5);

    assert_eq!(cubic_bezier_eval(0.0, 0.16, 1.0, 0.3, 1.06), 0.0);
    assert_eq!(cubic_bezier_eval(1.0, 0.16, 1.0, 0.3, 1.06), 1.0);
    assert!(cubic_bezier_eval(0.5, 0.16, 1.0, 0.3, 1.06) > 0.8);

    assert!((shortest_angle_delta_deg(170.0, -170.0) - 20.0).abs() < 1.0e-4);
    assert!((shortest_angle_delta_deg(-170.0, 170.0) + 20.0).abs() < 1.0e-4);

    let skewed = evaluate_skewed_uv([0.5, 1.0], -0.25, 0.0);
    assert!((skewed[0] - 0.375).abs() < 1.0e-5);

    let std_drift = evaluate_halftone_drift(2.0, 0.5, MotionMode::Standard);
    let red_drift = evaluate_halftone_drift(2.0, 0.5, MotionMode::ReducedMotion);
    assert!((red_drift - std_drift * REDUCED_MOTION_SPEED_SCALE).abs() < 1.0e-5);

    assert_eq!(evaluate_wipe_progress(0.0, MotionMode::ReducedMotion), 0.0);
    assert_eq!(evaluate_wipe_progress(1.0, MotionMode::ReducedMotion), 1.0);
    assert!((evaluate_wipe_progress(0.5, MotionMode::ReducedMotion) - 0.5).abs() < 1.0e-5);
}

#[test]
fn ui_sfx_events_clamp_bounds_and_headless_plugin_ticks() {
    let clamped = UiSfxEvent::new(UiSfxKind::ConfirmSlash, 2.5, -0.4);
    assert_eq!(clamped.pan, 1.0);
    assert_eq!(clamped.intensity, 0.0);
    assert!(clamped.is_valid());

    let nan_safe = UiSfxEvent::new(UiSfxKind::HoverTick, f32::NAN, f32::INFINITY);
    assert_eq!(nan_safe.pan, 0.0);
    assert_eq!(nan_safe.intensity, 0.0);
    assert!(nan_safe.is_valid());

    let mut app = App::new();
    app.add_plugins(BevyKineticUiPlugin {
        style: KineticThemeStyle::PunkCutout,
        motion_mode: MotionMode::Standard,
    });

    {
        let registry = app.world().resource::<KineticUiRegistry>();
        assert_eq!(registry.shader_count, 3);
        assert_eq!(registry.material_preset_count, 3);
        assert_eq!(registry.suite_report.total_permutations, 12);
        let shaders = app.world().resource::<Assets<Shader>>();
        assert_eq!(shaders.len(), 3);
    }

    {
        let mut choreo = app.world_mut().resource_mut::<CameraChoreographer>();
        let _ = choreo.request_transition(MenuTabId::Stats);
        assert!(choreo.is_flash_inverted());
    }

    app.update();

    let messages = app.world().resource::<Messages<UiSfxEvent>>();
    let mut reader = messages.get_cursor();
    let emitted: Vec<UiSfxEvent> = reader.read(messages).copied().collect();
    assert!(emitted.iter().any(|e| e.kind == UiSfxKind::ConfirmSlash));
    assert!(emitted.iter().any(|e| e.kind == UiSfxKind::FlashInvert));
    for ev in &emitted {
        assert!(ev.is_valid());
    }

    let choreo = app.world().resource::<CameraChoreographer>();
    assert!(!choreo.is_flash_inverted());
}

fn collect_text_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let entries = fs::read_dir(dir).expect("read crate directory");
    for entry in entries {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            collect_text_files(&path, out);
        } else if matches!(
            path.extension().and_then(|s| s.to_str()),
            Some("rs" | "wesl" | "toml" | "md")
        ) {
            out.push(path);
        }
    }
}

#[test]
fn crate_is_pure_ascii_and_clean_room_compliant() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    collect_text_files(manifest_dir, &mut files);
    assert!(!files.is_empty());

    // Sanity check embedded shader constants too.
    for (name, src) in [
        ("skewed_panel", WESL_SKEWED_TRAPEZOID_PANEL),
        ("wipe", WESL_KINETIC_WIPE_TRANSITION),
        ("backdrop", WESL_HALFTONE_GHOST_BACKDROP),
    ] {
        assert!(src.is_ascii(), "non-ASCII byte in embedded shader {name}");
    }

    let self_path = manifest_dir.join("tests/kinetic_ui_tests.rs");
    for path in files {
        let content = fs::read_to_string(&path).expect("utf-8 readable");
        assert!(
            content.is_ascii(),
            "non-ASCII character found in {}",
            path.display()
        );
        if path == self_path {
            continue;
        }
        let lower = content.to_ascii_lowercase();
        for forbidden in FORBIDDEN_CLEAN_ROOM_TERMS {
            assert!(
                !lower.contains(forbidden),
                "forbidden clean-room term '{forbidden}' found in {}",
                path.display()
            );
        }
    }
}
