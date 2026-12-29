#![forbid(unsafe_code)]

use bevy_wesl_gemstone::cpu_ref::{
    CpuTraceParams, beer_lambert_transmittance, cauchy_ior, clamp_ldr_hue_preserving,
    critical_angle_rad, fresnel_exact_dielectric, trace_intaglio_parallax_uv,
    trace_spectral_gem_rgb, trace_spectral_intaglio_rgb,
};
use bevy_wesl_gemstone::{
    DEFAULT_ABBE_NUMBER, DEFAULT_DESKTOP_BOUNCES, DEFAULT_DIAMOND_IOR_MILLI,
    DEFAULT_WEBGL2_BOUNCES, GemstoneBoundsError, GemstoneOpticalBounds, GemstoneOpticalPreset,
    GemstonePermutation, IntaglioShaderMode, MAX_ABBE_NUMBER, MAX_GEM_BOUNCES,
    MAX_GEMSTONE_IOR_MILLI, MIN_ABBE_NUMBER, MIN_GEM_BOUNCES, MIN_GEMSTONE_IOR_MILLI,
    clamp_abbe_number_pure, clamp_gem_bounces_pure, clamp_gemstone_ior_milli_pure,
    clamp_gemstone_optical_bounds_pure, default_profile_bounces_pure, dispersion_spread_milli_pure,
    validate_gemstone_optical_bounds_pure,
};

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
fn optical_presets_dispersion_tir_and_fresnel_bounds_hold() {
    assert_eq!(GemstoneOpticalPreset::ALL.len(), 8);

    for preset in GemstoneOpticalPreset::ALL {
        let spec = preset.spec();
        assert!(!spec.key.is_empty());
        assert!(spec.ior_d.is_finite() && spec.ior_d > 1.0);
        assert!(spec.dispersion_fc.is_finite() && spec.dispersion_fc >= 0.0);
        assert!(spec.specific_gravity.is_finite() && spec.specific_gravity > 1.0);

        // Cauchy dispersion monotonicity: blue (486.1 nm) bends more than red (656.3 nm).
        let n_blue = cauchy_ior(486.1, spec.cauchy_b0, spec.cauchy_b1);
        let n_red = cauchy_ior(656.3, spec.cauchy_b0, spec.cauchy_b1);
        assert!(n_blue.is_finite() && n_red.is_finite());
        assert!(n_blue > n_red);

        // Critical angle for TIR stays strictly inside (0, pi/2).
        let crit = critical_angle_rad(spec.ior_d, 1.0);
        assert!(crit.is_finite() && crit > 0.0 && crit < core::f32::consts::FRAC_PI_2);

        // Exact dielectric Fresnel stays in [0, 1] across grazing and normal incidence.
        for cos_i in [0.0_f32, 0.25, 0.5, 0.85, 1.0] {
            let r = fresnel_exact_dielectric(cos_i, 1.0, spec.ior_d);
            assert!(r.is_finite() && (0.0..=1.0).contains(&r));
        }

        // Beer-Lambert transmittance strictly bounded in [0, 1] per RGB channel.
        for alpha in spec.absorption_rgb {
            let t = beer_lambert_transmittance(alpha, 0.5, 1.0);
            assert!(t.is_finite() && (0.0..=1.0).contains(&t));
        }
    }

    // Fire ranking: Moissanite > Diamond > Quartz dispersion.
    let moiss = GemstoneOpticalPreset::Moissanite.spec().dispersion_fc;
    let diamond = GemstoneOpticalPreset::Diamond.spec().dispersion_fc;
    let quartz = GemstoneOpticalPreset::Quartz.spec().dispersion_fc;
    assert!(moiss > diamond && diamond > quartz);
}

#[test]
fn pure_integer_dispersion_and_bounce_bounds_fail_closed() {
    assert_eq!(clamp_gemstone_ior_milli_pure(0), MIN_GEMSTONE_IOR_MILLI);
    assert_eq!(
        clamp_gemstone_ior_milli_pure(u32::MAX),
        MAX_GEMSTONE_IOR_MILLI
    );
    assert_eq!(clamp_abbe_number_pure(0), MIN_ABBE_NUMBER);
    assert_eq!(clamp_abbe_number_pure(u32::MAX), MAX_ABBE_NUMBER);
    assert_eq!(clamp_gem_bounces_pure(0), MIN_GEM_BOUNCES);
    assert_eq!(clamp_gem_bounces_pure(u32::MAX), MAX_GEM_BOUNCES);

    assert_eq!(default_profile_bounces_pure(false), DEFAULT_DESKTOP_BOUNCES);
    assert_eq!(default_profile_bounces_pure(true), DEFAULT_WEBGL2_BOUNCES);

    let spread_diamond =
        dispersion_spread_milli_pure(DEFAULT_DIAMOND_IOR_MILLI, DEFAULT_ABBE_NUMBER);
    assert!(spread_diamond > 0 && spread_diamond <= 200);

    let clamped = clamp_gemstone_optical_bounds_pure(GemstoneOpticalBounds {
        ior_milli: 0,
        abbe_number: u32::MAX,
        max_bounces: 999,
    });
    assert!(validate_gemstone_optical_bounds_pure(clamped).is_ok());

    assert!(matches!(
        validate_gemstone_optical_bounds_pure(GemstoneOpticalBounds {
            ior_milli: MIN_GEMSTONE_IOR_MILLI - 1,
            abbe_number: DEFAULT_ABBE_NUMBER,
            max_bounces: DEFAULT_DESKTOP_BOUNCES,
        }),
        Err(GemstoneBoundsError::IorOutOfBounds { .. })
    ));
}

#[test]
fn intaglio_parallax_spectral_trace_and_ldr_clamp_stay_finite_and_bounded() {
    // Intaglio modes match permutation flags cleanly.
    let intaglio_perms = [
        (
            GemstonePermutation::IntaglioFront,
            IntaglioShaderMode::Front,
        ),
        (
            GemstonePermutation::ReverseIntaglioHdr,
            IntaglioShaderMode::Reverse,
        ),
        (
            GemstonePermutation::ReverseIntaglioWebgl2,
            IntaglioShaderMode::Reverse,
        ),
        (
            GemstonePermutation::EssexCrystalFull,
            IntaglioShaderMode::EssexCrystal,
        ),
    ];
    for (perm, expected_mode) in intaglio_perms {
        assert_eq!(perm.feature_flags().intaglio_mode, expected_mode);
    }

    // Parallax UV stays finite and responds to viewing tilt.
    let (depth_c, uv_center) =
        trace_intaglio_parallax_uv([0.5, 0.5], [0.0, 0.0, -1.0], true, false, false);
    let (depth_t, uv_tilted) =
        trace_intaglio_parallax_uv([0.5, 0.5], [0.4, 0.0, -0.9165], true, false, false);
    assert!(depth_c.is_finite() && depth_t.is_finite());
    assert!(uv_center.iter().all(|v| v.is_finite()));
    assert!(uv_tilted.iter().all(|v| v.is_finite()));
    assert!((uv_tilted[0] - uv_center[0]).abs() > 1.0e-4);

    // CPU spectral trace on an octahedron returns finite non-negative radiance.
    let planes = octahedron_planes(0.5);
    let spec = GemstoneOpticalPreset::Diamond.spec();
    let params = CpuTraceParams {
        entry_pos: [0.0, 0.0, 0.5],
        view_dir: [0.0, 0.0, -1.0],
        entry_normal: [0.0, 0.0, 1.0],
        planes: &planes,
        mandrels: &[],
        b0: spec.cauchy_b0,
        b1: spec.cauchy_b1,
        ambient_ior: 1.0,
        absorption_rgb: spec.absorption_rgb,
        pleochroic_rgb: spec.pleochroic_rgb,
        pleochroic_strength: spec.pleochroic_strength,
        c_axis: spec.c_axis,
        path_scale: 1.0,
        sun_dir: [0.35, 0.65, 0.67],
        sun_intensity: 2.0,
        roughness: 0.08,
        max_bounces: 6,
        band_count: 6,
        use_schlick: false,
        enable_pleochroism: false,
        ldr_clamp: None,
    };
    let gem_rgb = trace_spectral_gem_rgb(&params);
    assert!(gem_rgb.iter().all(|c| c.is_finite() && *c >= 0.0));

    let (intaglio_rgb, intaglio_uv) = trace_spectral_intaglio_rgb(&params, [0.5, 0.5], true, false);
    assert!(intaglio_rgb.iter().all(|c| c.is_finite() && *c >= 0.0));
    assert!(intaglio_uv.iter().all(|v| v.is_finite()));

    // WebGL2 LDR hue-preserving clamp strictly caps channels <= 1.0.
    let ldr = clamp_ldr_hue_preserving([4.0, 2.0, 1.0], 1.0);
    assert!(ldr.iter().all(|c| c.is_finite() && (0.0..=1.0).contains(c)));
    assert!((ldr[0] - 1.0).abs() < 1.0e-5);
    assert!((ldr[1] - 0.5).abs() < 1.0e-5);
    assert!((ldr[2] - 0.25).abs() < 1.0e-5);
}
