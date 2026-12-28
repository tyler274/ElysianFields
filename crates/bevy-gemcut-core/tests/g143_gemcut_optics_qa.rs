//! G143 QA tests for `bevy-gemcut-core` GemCAD parsing, Cauchy dispersion,
//! Fresnel/TIR optics, and intaglio / reverse-intaglio depth invariants.

#![forbid(unsafe_code)]

use bevy_gemcut_core::format::{GemFormatError, parse_asc, serialize_asc};
use bevy_gemcut_core::geometry::build_gem_mesh;
use bevy_gemcut_core::intaglio::{
    CarvingFinish, IntaglioMode, IntaglioRayConfig, MAX_RELIEF_DIM, ReliefArchetype, ReliefError,
    ReliefHeightfield, procedural_silhouette_relief, trace_intaglio_ray,
};
use bevy_gemcut_core::optics::{
    FRAUNHOFER_C_UM, FRAUNHOFER_D_UM, FRAUNHOFER_F_UM, MineralKind, MineralProfile,
    critical_angle_rad, fresnel_unpolarized, mineral_profiles,
};
use bevy_gemcut_core::presets::PresetCut;

#[test]
fn gemcad_asc_rejects_bad_headers_angles_and_roundtrips_cleanly() {
    assert!(matches!(parse_asc(""), Err(GemFormatError::EmptyInput)));
    assert!(matches!(
        parse_asc("NotGemCad 5.1\n"),
        Err(GemFormatError::InvalidHeader(_))
    ));
    assert!(matches!(
        parse_asc("GemCad 5.1\ng 0\n"),
        Err(GemFormatError::InvalidGear(0))
    ));
    assert!(matches!(
        parse_asc("GemCad 5.1\na 95.0 1.0 0 24\n"),
        Err(GemFormatError::InvalidDirective { .. })
    ));
    assert!(matches!(
        parse_asc("GemCad 5.1\na NaN 1.0 0 24\n"),
        Err(GemFormatError::InvalidNumber { .. })
    ));

    let design = PresetCut::RoundBrilliant
        .to_design()
        .expect("preset design parses cleanly");
    let asc = serialize_asc(&design);
    let reparsed = parse_asc(&asc).expect("preset .asc round-trips cleanly");
    assert_eq!(reparsed.gear, design.gear);
    assert_eq!(reparsed.tiers.len(), design.tiers.len());
    let mesh = build_gem_mesh(&reparsed).expect("reparsed preset builds valid mesh");
    assert!(mesh.metrics.height_mm > 0.0 && mesh.metrics.height_mm.is_finite());
    assert!(!mesh.indices.is_empty());
}

#[test]
fn cauchy_dispersion_fresnel_tir_and_nan_sanitization() {
    for profile in mineral_profiles() {
        let ri_c = profile.ri_at_wavelength(FRAUNHOFER_C_UM);
        let ri_d = profile.ri_at_wavelength(FRAUNHOFER_D_UM);
        let ri_f = profile.ri_at_wavelength(FRAUNHOFER_F_UM);
        assert!(ri_f >= ri_d && ri_d >= ri_c);
        assert!((ri_d - profile.refractive_index).abs() < 1.0e-6);

        // Regression guard: NaN / Inf wavelengths must return finite D-line fallback.
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let safe = profile.ri_at_wavelength(bad);
            assert!(safe.is_finite() && safe >= 1.0);
        }

        let crit = critical_angle_rad(profile.refractive_index, 1.0);
        assert!(crit > 0.0 && crit < std::f64::consts::FRAC_PI_2);
        let below_crit_cos = (crit + 0.05).cos();
        assert_eq!(
            fresnel_unpolarized(below_crit_cos, profile.refractive_index, 1.0),
            1.0
        );
    }

    let mut poisoned = MineralProfile::from_kind(MineralKind::Diamond);
    poisoned.cauchy_b0 = f64::NAN;
    poisoned.cauchy_b1 = f64::INFINITY;
    assert_eq!(poisoned.ri_at_wavelength(FRAUNHOFER_D_UM), 1.0);
}

#[test]
fn intaglio_and_reverse_intaglio_depth_and_parallax_invariants() {
    assert!(matches!(
        ReliefHeightfield::flat(0, 8, 1.0),
        Err(ReliefError::ZeroDimension { .. })
    ));
    assert!(matches!(
        ReliefHeightfield::flat(MAX_RELIEF_DIM + 1, 8, 1.0),
        Err(ReliefError::DimensionTooLarge { .. })
    ));

    let hf = procedural_silhouette_relief(32, 32, ReliefArchetype::CrownedSilhouette)
        .expect("procedural relief succeeds");
    assert!(hf.min_depth() >= 0.0 && hf.max_depth() <= 1.0);
    assert!(hf.max_depth() > 0.5);

    let tilted = [0.35_f32, 0.25_f32, -0.90_f32];
    let front_cfg = IntaglioRayConfig {
        mode: IntaglioMode::FrontTableIntaglio,
        finish: CarvingFinish::FrostedMatte,
        ..IntaglioRayConfig::default()
    };
    let rev_cfg = IntaglioRayConfig {
        mode: IntaglioMode::ReversePavilionIntaglio,
        finish: CarvingFinish::GildedEnamel,
        ..IntaglioRayConfig::default()
    };
    let essex_cfg = IntaglioRayConfig {
        mode: IntaglioMode::EssexDomeReverseIntaglio,
        finish: CarvingFinish::LuminescentInlay,
        ..IntaglioRayConfig::default()
    };

    let s_front = trace_intaglio_ray(&hf, [0.5, 0.5], tilted, &front_cfg);
    let s_rev = trace_intaglio_ray(&hf, [0.5, 0.5], tilted, &rev_cfg);
    let s_essex = trace_intaglio_ray(&hf, [0.5, 0.5], tilted, &essex_cfg);

    let mag = |o: [f32; 2]| (o[0] * o[0] + o[1] * o[1]).sqrt();
    assert!(mag(s_rev.parallax_offset) > mag(s_front.parallax_offset));
    assert!(mag(s_essex.parallax_offset) >= mag(s_rev.parallax_offset) - 1.0e-5);
    for s in [s_front, s_rev, s_essex] {
        assert!(s.carved_depth >= 0.0 && s.carved_depth <= 1.0);
        assert!(s.rgb.iter().all(|c| c.is_finite() && *c >= 0.0));
        assert!(s.hit_normal.iter().all(|c| c.is_finite()));
    }
}
