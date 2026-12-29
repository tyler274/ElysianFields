//! Offline integration tests for `bevy-wesl-gemstone`:
//! - All 6 WESL shader permutations validated through `naga 30.0.2` (WGSL/SPIR-V/MSL)
//! - Uniform ABI layout verification matching `naga` reflection (2480 bytes)
//! - Exact and Schlick Fresnel bounds `[0, 1]` and critical-angle TIR
//! - Cauchy dispersion monotonicity (blue bends more than red) and fire ranking
//! - Beer-Lambert spectral absorption and c-axis pleochroism directionality
//! - WebGL2 LDR hue-preserving tone clamp (`<= 1.0`)
//! - Analytical convex polyhedron + concave cylindrical mandrel intersection and CPU trace
//! - Headless Bevy `App` plugin registration
//! - Pure-ASCII and clean-room IP hygiene audit

use std::collections::BTreeSet;

use bevy::app::App;
use bevy::asset::Assets;
use bevy::shader::Shader;
use bevy_wesl_gemstone::cpu_ref::{
    CpuTraceParams, beer_lambert_transmittance, cauchy_ior, clamp_ldr_hue_preserving,
    critical_angle_rad, effective_absorption_rgb, fresnel_exact_dielectric,
    fresnel_schlick_dielectric, intersect_capped_cylinder, intersect_convex_polyhedron,
    refraction_angular_spread_rad, spectral_absorption_coeff, stratified_wavelengths,
    trace_intaglio_parallax_uv, trace_spectral_gem_rgb, trace_spectral_intaglio_rgb,
};
use bevy_wesl_gemstone::{
    BevyGemstonePlugin, ConcaveMandrelDescriptor, GEMSTONE_UNIFORM_BYTES,
    GemstoneDescriptorRegistered, GemstoneMaterialDescriptor, GemstoneOpticalPreset,
    GemstonePermutation, GemstonePlaneUniforms, GemstoneShaderRegistry, IntaglioShaderMode,
    MAX_GEMSTONE_MANDRELS, MAX_GEMSTONE_PLANES, WESL_GEMSTONE_SPECTRAL_RT, compile_gemstone_wesl,
    validate_all_gemstone_permutations,
};
use ef_shader_lab::{
    CompiledShaderArtifact, ShaderTargetBackend, cross_compile_wgsl, reflect_struct_layout,
};

const SPIRV_MAGIC: u32 = 0x0723_0203;

fn octahedron_planes(half_extent: f32) -> Vec<[f32; 4]> {
    let s = 1.0_f32 / 3.0_f32.sqrt();
    let d = half_extent * s;
    vec![
        [s, s, s, d],
        [-s, s, s, d],
        [s, -s, s, d],
        [-s, -s, s, d],
        [s, s, -s, d],
        [-s, s, -s, d],
        [s, -s, -s, d],
        [-s, -s, -s, d],
    ]
}

#[test]
fn all_gemstone_permutations_validate_across_wgsl_spirv_and_msl() {
    let suite =
        validate_all_gemstone_permutations().expect("all gemstone permutations pass naga 30.0.2");
    assert_eq!(suite.total_permutations, 10);
    assert!(suite.all_valid);
    assert_eq!(suite.reports.len(), 10);

    let mut digests = BTreeSet::new();
    for permutation in GemstonePermutation::ALL {
        let compiled = compile_gemstone_wesl(permutation).expect("compile permutation");
        assert_eq!(
            compiled.resolved_modules,
            vec![
                "package::common_math".to_owned(),
                "package::gemstone_spectral_rt".to_owned(),
            ]
        );
        assert!(compiled.report.validation_ok, "{}", permutation.label());
        assert!(compiled.report.wgsl_out_bytes > 0);
        assert!(compiled.report.spirv_words > 0);
        assert!(compiled.report.msl_out_bytes > 0);
        assert!(compiled.report.entry_points.iter().any(|e| e == "vs_main"));
        assert!(compiled.report.entry_points.iter().any(|e| e == "fs_main"));
        assert!(
            digests.insert(compiled.report.digest),
            "permutation {} must emit distinct shader digest",
            permutation.label()
        );
        println!(
            "GEMSTONE_PERM={} bands={} bounces={} entries={:?} wgsl={}B spv={}w msl={}B digest={:#018x}",
            permutation.label(),
            permutation.spectral_bands(),
            permutation.default_max_bounces(),
            compiled.report.entry_points,
            compiled.report.wgsl_out_bytes,
            compiled.report.spirv_words,
            compiled.report.msl_out_bytes,
            compiled.report.digest
        );

        let spv = cross_compile_wgsl(
            &compiled.module_path,
            &compiled.wgsl_source,
            ShaderTargetBackend::Spirv,
        )
        .expect("spirv compile");
        match spv {
            CompiledShaderArtifact::Spirv(words) => {
                assert_eq!(words.first().copied(), Some(SPIRV_MAGIC));
            }
            other => panic!("expected SPIR-V, got {other:?}"),
        }

        let msl = cross_compile_wgsl(
            &compiled.module_path,
            &compiled.wgsl_source,
            ShaderTargetBackend::Msl,
        )
        .expect("msl compile");
        match msl {
            CompiledShaderArtifact::Msl(src) => assert!(src.contains("metal_stdlib")),
            other => panic!("expected MSL, got {other:?}"),
        }

        let wgsl = cross_compile_wgsl(
            &compiled.module_path,
            &compiled.wgsl_source,
            ShaderTargetBackend::Wgsl,
        )
        .expect("wgsl emit");
        match wgsl {
            CompiledShaderArtifact::Wgsl(src) => assert!(!src.is_empty()),
            other => panic!("expected WGSL, got {other:?}"),
        }
    }
}

#[test]
fn uniform_struct_abi_matches_naga_reflection_and_le_bytes() {
    assert_eq!(GemstonePlaneUniforms::byte_size(), GEMSTONE_UNIFORM_BYTES);
    assert_eq!(GEMSTONE_UNIFORM_BYTES, 2480);

    let compiled = compile_gemstone_wesl(GemstonePermutation::DesktopHdr).expect("compile desktop");
    let layout = reflect_struct_layout(
        "gemstone_spectral_rt",
        &compiled.wgsl_source,
        "GemstonePlaneUniforms",
    )
    .expect("reflect GemstonePlaneUniforms");

    assert_eq!(layout.byte_size as usize, GEMSTONE_UNIFORM_BYTES);
    assert_eq!(layout.members.len(), 11);

    let mut u = GemstoneOpticalPreset::Tanzanite.to_uniforms(false);
    let planes = octahedron_planes(1.0);
    u.set_planes(&planes).expect("set planes");
    let mandrel = ConcaveMandrelDescriptor {
        axis: [0.0, 1.0, 0.0],
        radius: 0.35,
        origin: [0.2, 0.0, 0.0],
        half_length: 0.8,
    };
    u.set_mandrels(&[mandrel]).expect("set mandrel");
    u.validate().expect("valid uniforms");

    let bytes = u.to_le_bytes();
    assert_eq!(bytes.len(), GEMSTONE_UNIFORM_BYTES);

    let read_f32 = |offset: usize| -> f32 {
        f32::from_le_bytes(bytes[offset..offset + 4].try_into().expect("4 bytes"))
    };
    let read_u32 = |offset: usize| -> u32 {
        u32::from_le_bytes(bytes[offset..offset + 4].try_into().expect("4 bytes"))
    };

    assert_eq!(layout.members[2].name, "counts_and_bounces");
    let counts_off = layout.members[2].offset as usize;
    assert_eq!(read_u32(counts_off), planes.len() as u32);
    assert_eq!(read_u32(counts_off + 4), 1);
    assert_eq!(read_u32(counts_off + 8), 12);

    assert_eq!(layout.members[3].name, "dispersion_and_clamp");
    let disp_off = layout.members[3].offset as usize;
    assert!((read_f32(disp_off) - u.b0()).abs() < 1.0e-6);
    assert!((read_f32(disp_off + 4) - u.b1()).abs() < 1.0e-6);
    assert!((read_f32(disp_off + 8) - u.ldr_clamp()).abs() < 1.0e-6);

    assert_eq!(layout.members[8].name, "planes");
    let planes_off = layout.members[8].offset as usize;
    assert!((read_f32(planes_off) - u.planes[0][0]).abs() < 1.0e-6);
    assert!((read_f32(planes_off + 12) - u.planes[0][3]).abs() < 1.0e-6);

    assert_eq!(layout.members[9].name, "mandrel_axes");
    assert_eq!(
        (layout.members[10].offset - layout.members[9].offset) as usize,
        MAX_GEMSTONE_MANDRELS * 16
    );
    let m_off = layout.members[9].offset as usize;
    assert!((read_f32(m_off + 12) - 0.35).abs() < 1.0e-6);

    let too_many_planes = vec![[0.0, 1.0, 0.0, 1.0]; MAX_GEMSTONE_PLANES + 1];
    assert!(u.set_planes(&too_many_planes).is_err());
}

#[test]
fn fresnel_bounds_and_critical_angle_tir() {
    for &n1 in &[1.0_f32, 1.544, 2.4175] {
        for &n2 in &[1.0_f32, 1.544, 2.4175] {
            for step in 0..=100 {
                let cos_i = step as f32 / 100.0;
                let r_exact = fresnel_exact_dielectric(cos_i, n1, n2);
                let r_schlick = fresnel_schlick_dielectric(cos_i, n1, n2);
                assert!(
                    (0.0..=1.0).contains(&r_exact),
                    "exact fresnel out of [0,1]: {r_exact}"
                );
                assert!(
                    (0.0..=1.0).contains(&r_schlick),
                    "schlick fresnel out of [0,1]: {r_schlick}"
                );
            }
        }
    }

    // Normal incidence matches exact dielectric formula.
    let f0_diamond = ((1.0_f32 - 2.4175) / (1.0 + 2.4175)).powi(2);
    assert!((fresnel_exact_dielectric(1.0, 1.0, 2.4175) - f0_diamond).abs() < 1.0e-5);
    assert!((fresnel_schlick_dielectric(1.0, 1.0, 2.4175) - f0_diamond).abs() < 1.0e-5);

    // Total internal reflection above critical angle.
    let crit_diamond = GemstoneOpticalPreset::Diamond.critical_angle_rad(589.3, 1.0);
    let crit_quartz = GemstoneOpticalPreset::Quartz.critical_angle_rad(589.3, 1.0);
    assert!(crit_diamond < crit_quartz);
    assert!((crit_diamond.to_degrees() - 24.42).abs() < 0.2);
    assert!((crit_quartz.to_degrees() - 40.37).abs() < 0.2);

    let above_crit_cos = (crit_diamond + 0.05).cos();
    let below_crit_cos = (crit_diamond - 0.05).cos();
    assert_eq!(fresnel_exact_dielectric(above_crit_cos, 2.4175, 1.0), 1.0);
    assert_eq!(fresnel_schlick_dielectric(above_crit_cos, 2.4175, 1.0), 1.0);
    assert!(fresnel_exact_dielectric(below_crit_cos, 2.4175, 1.0) < 1.0);

    // Critical angle monotonic with RI.
    assert!(critical_angle_rad(2.65, 1.0) < critical_angle_rad(2.42, 1.0));
    assert!(critical_angle_rad(2.42, 1.0) < critical_angle_rad(1.77, 1.0));
    assert!(critical_angle_rad(1.77, 1.0) < critical_angle_rad(1.54, 1.0));
}

#[test]
fn cauchy_dispersion_monotonic_and_diamond_fire_exceeds_quartz() {
    let incidence_rad = 45.0_f32.to_radians();
    for preset in GemstoneOpticalPreset::ALL {
        let s = preset.spec();
        let n_blue = cauchy_ior(430.0, s.cauchy_b0, s.cauchy_b1);
        let n_green = cauchy_ior(550.0, s.cauchy_b0, s.cauchy_b1);
        let n_red = cauchy_ior(680.0, s.cauchy_b0, s.cauchy_b1);
        assert!(
            n_blue > n_green && n_green > n_red,
            "{}: expected n_blue > n_green > n_red ({n_blue}, {n_green}, {n_red})",
            s.key
        );

        let theta_blue = (incidence_rad.sin() / n_blue).asin();
        let theta_red = (incidence_rad.sin() / n_red).asin();
        assert!(
            theta_blue < theta_red,
            "blue must bend closer to normal than red for {}",
            s.key
        );
    }

    let spread = |preset: GemstoneOpticalPreset| {
        let s = preset.spec();
        refraction_angular_spread_rad(incidence_rad, s.cauchy_b0, s.cauchy_b1, 1.0)
    };
    let fire_moissanite = spread(GemstoneOpticalPreset::Moissanite);
    let fire_diamond = spread(GemstoneOpticalPreset::Diamond);
    let fire_zircon = spread(GemstoneOpticalPreset::Zircon);
    let fire_tanzanite = spread(GemstoneOpticalPreset::Tanzanite);
    let fire_quartz = spread(GemstoneOpticalPreset::Quartz);

    assert!(fire_diamond > fire_quartz);
    assert!(fire_moissanite > fire_diamond);
    assert!(fire_zircon > fire_quartz);
    assert!(fire_tanzanite > fire_quartz);

    assert_eq!(stratified_wavelengths(6).len(), 6);
    assert_eq!(stratified_wavelengths(3).len(), 3);
}

#[test]
fn beer_lambert_absorption_and_pleochroism_directionality() {
    let t0 = beer_lambert_transmittance(1.5, 0.0, 1.0);
    let t1 = beer_lambert_transmittance(1.5, 0.5, 1.0);
    let t2 = beer_lambert_transmittance(1.5, 1.5, 1.0);
    assert_eq!(t0, 1.0);
    assert!(t0 > t1 && t1 > t2 && t2 > 0.0);

    // Ruby transmits red more strongly than green or blue.
    let ruby = GemstoneOpticalPreset::Ruby.spec();
    let ruby_r = beer_lambert_transmittance(
        spectral_absorption_coeff(660.0, ruby.absorption_rgb),
        1.0,
        1.0,
    );
    let ruby_g = beer_lambert_transmittance(
        spectral_absorption_coeff(550.0, ruby.absorption_rgb),
        1.0,
        1.0,
    );
    let ruby_b = beer_lambert_transmittance(
        spectral_absorption_coeff(440.0, ruby.absorption_rgb),
        1.0,
        1.0,
    );
    assert!(ruby_r > ruby_g && ruby_r > ruby_b);

    // Sapphire transmits blue more strongly than red.
    let sapph = GemstoneOpticalPreset::Sapphire.spec();
    let sapph_r = beer_lambert_transmittance(
        spectral_absorption_coeff(660.0, sapph.absorption_rgb),
        1.0,
        1.0,
    );
    let sapph_b = beer_lambert_transmittance(
        spectral_absorption_coeff(440.0, sapph.absorption_rgb),
        1.0,
        1.0,
    );
    assert!(sapph_b > sapph_r);

    // Tanzanite pleochroism shifts absorption sharply along vs perpendicular to c-axis.
    let tanz = GemstoneOpticalPreset::Tanzanite.spec();
    let perp_dir = [-tanz.c_axis[1], tanz.c_axis[0], 0.0];
    let abs_perp = effective_absorption_rgb(
        perp_dir,
        tanz.c_axis,
        tanz.absorption_rgb,
        tanz.pleochroic_rgb,
        tanz.pleochroic_strength,
    );
    let abs_par = effective_absorption_rgb(
        tanz.c_axis,
        tanz.c_axis,
        tanz.absorption_rgb,
        tanz.pleochroic_rgb,
        tanz.pleochroic_strength,
    );
    assert!((abs_par[0] - abs_perp[0]).abs() > 0.5);
    assert!((abs_par[1] - abs_perp[1]).abs() > 0.4);
}

#[test]
fn webgl2_ldr_clamp_preserves_hue_and_unit_bound() {
    let hdr_samples = [
        [2.4, 0.8, 0.2],
        [0.4, 3.2, 1.6],
        [0.3, 0.9, 4.5],
        [0.6, 0.4, 0.2],
    ];
    let limit = 0.96_f32;
    for rgb in hdr_samples {
        let clamped = clamp_ldr_hue_preserving(rgb, limit);
        let peak = clamped[0].max(clamped[1]).max(clamped[2]);
        assert!(peak <= limit + 1.0e-6 && peak <= 1.0);
        // Normalize both vectors and verify hue direction is identical.
        let norm = |v: [f32; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        let dot = rgb[0] * clamped[0] + rgb[1] * clamped[1] + rgb[2] * clamped[2];
        let cos_angle = dot / (norm(rgb) * norm(clamped)).max(1.0e-6);
        assert!(
            (cos_angle - 1.0).abs() < 1.0e-5,
            "hue angle drifted for {rgb:?} -> {clamped:?}"
        );
    }

    // Values already under limit pass through unchanged.
    assert_eq!(
        clamp_ldr_hue_preserving([0.3, 0.5, 0.7], 0.96),
        [0.3, 0.5, 0.7]
    );
}

#[test]
fn polyhedron_mandrel_intersection_and_cpu_spectral_trace() {
    let planes = octahedron_planes(1.0);
    let hit = intersect_convex_polyhedron([0.0, 2.5, 0.0], [0.0, -1.0, 0.0], &planes)
        .expect("ray intersects octahedron");
    assert!(hit.t_exit > hit.t_enter && hit.t_enter > 0.0);

    let miss = intersect_convex_polyhedron([3.0, 2.5, 0.0], [0.0, -1.0, 0.0], &planes);
    assert!(miss.is_none());

    let mandrel = ConcaveMandrelDescriptor {
        axis: [0.0, 1.0, 0.0],
        radius: 0.3,
        origin: [0.0, 0.0, 0.0],
        half_length: 1.0,
    };
    let cyl_hit = intersect_capped_cylinder([1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], &mandrel)
        .expect("ray intersects mandrel cylinder");
    assert!((cyl_hit.0 - 0.7).abs() < 1.0e-5);
    assert!((cyl_hit.1[0] - 1.0).abs() < 1.0e-5);

    let diamond = GemstoneOpticalPreset::Diamond.spec();
    let entry_n = [0.0, 0.57735, 0.81650];
    let mandrels = [mandrel];
    let desktop_params = CpuTraceParams {
        entry_pos: [0.0, 0.3, 0.35],
        view_dir: [0.0, -0.5, -0.866025],
        entry_normal: entry_n,
        planes: &planes,
        mandrels: &mandrels,
        b0: diamond.cauchy_b0,
        b1: diamond.cauchy_b1,
        ambient_ior: 1.0,
        absorption_rgb: diamond.absorption_rgb,
        pleochroic_rgb: diamond.pleochroic_rgb,
        pleochroic_strength: diamond.pleochroic_strength,
        c_axis: diamond.c_axis,
        path_scale: 1.0,
        sun_dir: [0.35, 0.85, 0.39],
        sun_intensity: 3.6,
        roughness: 0.12,
        max_bounces: 12,
        band_count: 6,
        use_schlick: false,
        enable_pleochroism: false,
        ldr_clamp: None,
    };
    let hdr_rgb = trace_spectral_gem_rgb(&desktop_params);
    assert!(hdr_rgb.iter().all(|c| c.is_finite() && *c >= 0.0));
    assert!(hdr_rgb[0] + hdr_rgb[1] + hdr_rgb[2] > 0.01);

    let webgl_params = CpuTraceParams {
        band_count: 3,
        max_bounces: 6,
        use_schlick: true,
        ldr_clamp: Some(0.96),
        ..desktop_params
    };
    let ldr_rgb = trace_spectral_gem_rgb(&webgl_params);
    assert!(
        ldr_rgb
            .iter()
            .all(|c| c.is_finite() && (0.0..=0.96001).contains(c))
    );
}

#[test]
fn headless_bevy_app_registers_gemstone_plugin_and_presets() {
    let mut app = App::new();
    app.add_plugins(BevyGemstonePlugin::default());
    app.update();

    let registry = app
        .world()
        .get_resource::<GemstoneShaderRegistry>()
        .expect("registry resource registered");
    assert!(registry.suite_report.all_valid);
    assert_eq!(registry.suite_report.total_permutations, 10);
    assert_eq!(registry.shader_count, 2);
    assert_eq!(registry.descriptors.len(), 8);

    let shaders = app.world().resource::<Assets<Shader>>();
    assert_eq!(shaders.len(), 2);

    let desc = GemstoneMaterialDescriptor::from_preset(
        GemstoneOpticalPreset::Moissanite,
        GemstonePermutation::Webgl2Full,
    );
    assert_eq!(desc.uniforms.max_bounces(), 6);
    assert!(desc.uniforms.ldr_clamp() <= 1.0);

    app.world_mut().write_message(GemstoneDescriptorRegistered {
        key: desc.key,
        permutation_label: desc.permutation.label().to_owned(),
    });
    app.update();
}

#[test]
fn intaglio_parallax_dispersion_and_webgl2_clamp() {
    assert_eq!(
        IntaglioShaderMode::None.feature_tuple(),
        (false, false, false)
    );
    assert_eq!(
        IntaglioShaderMode::Front.feature_tuple(),
        (true, false, false)
    );
    assert_eq!(
        IntaglioShaderMode::Reverse.feature_tuple(),
        (true, true, false)
    );
    assert_eq!(
        IntaglioShaderMode::EssexCrystal.feature_tuple(),
        (true, true, true)
    );

    // Tilt direction parity: positive X refracted direction shifts parallax UV positively.
    let (_d_front, uv_front) =
        trace_intaglio_parallax_uv([0.5, 0.5], [0.32, -0.94, 0.12], false, false, false);
    let (_d_rev, uv_rev) =
        trace_intaglio_parallax_uv([0.5, 0.5], [0.32, -0.94, 0.12], true, false, false);
    let (_d_essex, uv_essex) =
        trace_intaglio_parallax_uv([0.5, 0.5], [0.32, -0.94, 0.12], true, true, false);
    assert!(uv_rev[0] > uv_front[0]);
    assert!(uv_rev[0] > 0.55);
    assert!(uv_essex[0] >= uv_rev[0]);

    let planes = octahedron_planes(1.0);
    let tanz = GemstoneOpticalPreset::Tanzanite.spec();
    let params = CpuTraceParams {
        entry_pos: [0.0, 0.3, 0.35],
        view_dir: [0.35, -0.88, -0.32],
        entry_normal: [0.0, 1.0, 0.0],
        planes: &planes,
        mandrels: &[],
        b0: tanz.cauchy_b0,
        b1: tanz.cauchy_b1,
        ambient_ior: 1.0,
        absorption_rgb: tanz.absorption_rgb,
        pleochroic_rgb: tanz.pleochroic_rgb,
        pleochroic_strength: tanz.pleochroic_strength,
        c_axis: tanz.c_axis,
        path_scale: 1.0,
        sun_dir: [0.35, 0.85, 0.39],
        sun_intensity: 3.6,
        roughness: 0.12,
        max_bounces: 12,
        band_count: 6,
        use_schlick: false,
        enable_pleochroism: true,
        ldr_clamp: None,
    };

    let (hdr_rgb, hdr_parallax) = trace_spectral_intaglio_rgb(&params, [0.5, 0.5], true, true);
    assert!(hdr_rgb.iter().all(|c| c.is_finite() && *c >= 0.0));
    assert!(hdr_parallax[0] > 0.05);

    // Dispersion tint check: ruby vs sapphire produce distinct RGB ratios.
    let ruby = GemstoneOpticalPreset::Ruby.spec();
    let (ruby_rgb, _) = trace_spectral_intaglio_rgb(
        &CpuTraceParams {
            b0: ruby.cauchy_b0,
            b1: ruby.cauchy_b1,
            absorption_rgb: ruby.absorption_rgb,
            enable_pleochroism: false,
            ..params
        },
        [0.5, 0.5],
        true,
        false,
    );
    assert!(ruby_rgb[0] > ruby_rgb[2]);

    // WebGL2 LDR clamp check (<= 1.0).
    let webgl_params = CpuTraceParams {
        band_count: 3,
        max_bounces: 6,
        use_schlick: true,
        ldr_clamp: Some(0.96),
        ..params
    };
    let (ldr_rgb, _) = trace_spectral_intaglio_rgb(&webgl_params, [0.5, 0.5], true, false);
    assert!(
        ldr_rgb
            .iter()
            .all(|c| c.is_finite() && (0.0..=0.96001).contains(c))
    );
}

#[test]
fn crate_sources_and_docs_are_pure_ascii_and_clean_room() {
    let forbidden = [
        ["ho", "yo"].concat(),
        ["mi", "ho", "yo"].concat(),
        ["hon", "kai"].concat(),
        ["gen", "shin"].concat(),
        ["zen", "less"].concat(),
        ["nihi", "lux"].concat(),
        ["/ho", "me/"].concat(),
        ["DA", "B-"].concat(),
        ["P-DA", "B-"].concat(),
        ["ste", "lle"].concat(),
        ["cae", "lus"].concat(),
        ["kaf", "ka"].concat(),
        ["sk", "irk"].concat(),
        ["co-authored-", "by:"].concat(),
    ];

    let files: [(&str, &str); 8] = [
        (
            "shaders/gemstone_spectral_rt.wesl",
            WESL_GEMSTONE_SPECTRAL_RT,
        ),
        ("src/lib.rs", include_str!("../src/lib.rs")),
        ("src/uniforms.rs", include_str!("../src/uniforms.rs")),
        ("src/presets.rs", include_str!("../src/presets.rs")),
        ("src/plugin.rs", include_str!("../src/plugin.rs")),
        ("src/cpu_ref.rs", include_str!("../src/cpu_ref.rs")),
        (
            "tests/gemstone_wesl_tests.rs",
            include_str!("gemstone_wesl_tests.rs"),
        ),
        (
            "docs/game/WESL_SPECTRAL_GEMSTONE_RENDERING.md",
            include_str!("../../../docs/game/WESL_SPECTRAL_GEMSTONE_RENDERING.md"),
        ),
    ];

    for (name, content) in files {
        assert!(content.is_ascii(), "{name} must be pure ASCII");
        let lower = content.to_ascii_lowercase();
        for token in &forbidden {
            let needle = token.to_ascii_lowercase();
            assert!(
                !lower.contains(&needle),
                "clean-room violation '{needle}' found in {name}"
            );
        }
    }
}
