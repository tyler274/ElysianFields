//! G145 E2E QA suite for `bevy-gemcut-core` verifying GemCAD `.asc`/`.gcs`/`.gem`
//! byte/tier/index caps, control/bidi rejection, and intaglio relief conservation.

#![forbid(unsafe_code)]

use bevy_gemcut_core::format::{
    GemFormatError, MAX_ASC_INPUT_BYTES, MAX_BINARY_INDICES, MAX_BINARY_TIERS, MAX_GCS_INPUT_BYTES,
    parse_asc, parse_gcs, parse_gem_binary, serialize_gem_binary,
};
use bevy_gemcut_core::geometry::build_gem_mesh;
use bevy_gemcut_core::intaglio::{
    CarvingFinish, IntaglioMode, IntaglioRayConfig, ReliefArchetype, procedural_silhouette_relief,
    trace_intaglio_ray,
};
use bevy_gemcut_core::optics::{MineralKind, MineralProfile, RaytraceConfig, trace_gem_optics};
use bevy_gemcut_core::presets::PresetCut;

#[test]
fn asc_gcs_and_gem_parsers_enforce_caps_and_reject_control_bidi() {
    let oversized_asc =
        "GemCad 5.1\n".to_owned() + &"H pad\n".repeat((MAX_ASC_INPUT_BYTES / 6) + 2);
    assert!(matches!(
        parse_asc(&oversized_asc),
        Err(GemFormatError::InvalidHeader(_))
    ));

    let oversized_gcs = "<GemDesign>".to_owned() + &"x".repeat(MAX_GCS_INPUT_BYTES + 1);
    assert!(matches!(
        parse_gcs(&oversized_gcs),
        Err(GemFormatError::XmlMalformed(_))
    ));

    for bad in ["\u{202E}", "\u{200B}", "\u{00AD}", "\u{FEFF}", "\x1B"] {
        let asc = format!("GemCad 5.1\ng 96 0\ny 8 y\nI 2.417\nH title{bad}spoof\n");
        assert!(matches!(
            parse_asc(&asc),
            Err(GemFormatError::InvalidDirective { .. })
        ));

        let gcs = format!(
            "<?xml version=\"1.0\"?><GemDesign version=\"1.0\"><Meta ri=\"1.54\" gear=\"96\" title=\"bad{bad}title\"/></GemDesign>"
        );
        assert!(matches!(
            parse_gcs(&gcs),
            Err(GemFormatError::XmlMalformed(_))
        ));

        let mut design = PresetCut::RoundBrilliant.to_design().expect("preset");
        design.title = Some(format!("spoof{bad}gem"));
        let bin = serialize_gem_binary(&design);
        assert!(matches!(
            parse_gem_binary(&bin),
            Err(GemFormatError::BinaryInvalidUtf8 { field: "title" })
        ));
    }

    let mut too_many_tiers = "GemCad 5.1\ng 96 0\ny 8 y\nI 1.54\n".to_owned();
    for _ in 0..=MAX_BINARY_TIERS {
        too_many_tiers.push_str("a 40 1.0 0\n");
    }
    assert!(matches!(
        parse_asc(&too_many_tiers),
        Err(GemFormatError::InvalidDirective { .. })
    ));

    let mut too_many_indices = "GemCad 5.1\ng 96 0\ny 8 y\nI 1.54\na 40 1.0".to_owned();
    for _ in 0..=MAX_BINARY_INDICES {
        too_many_indices.push_str(" 0");
    }
    too_many_indices.push('\n');
    assert!(matches!(
        parse_asc(&too_many_indices),
        Err(GemFormatError::InvalidDirective { .. })
    ));
}

#[test]
fn intaglio_modes_and_mineral_optics_stay_finite_and_conserved() {
    let relief = procedural_silhouette_relief(32, 32, ReliefArchetype::StarbornCrest)
        .expect("procedural relief");
    for mode in [
        IntaglioMode::FrontTableIntaglio,
        IntaglioMode::ReversePavilionIntaglio,
        IntaglioMode::EssexDomeReverseIntaglio,
    ] {
        for finish in [
            CarvingFinish::Polished,
            CarvingFinish::FrostedMatte,
            CarvingFinish::GildedEnamel,
            CarvingFinish::LuminescentInlay,
        ] {
            let cfg = IntaglioRayConfig {
                mode,
                finish,
                ior: 2.417,
                thickness: 0.45,
                relief_depth: 0.22,
                ..IntaglioRayConfig::default()
            };
            let sample = trace_intaglio_ray(&relief, [0.5, 0.5], [0.2, -0.1, -0.95], &cfg);
            assert!(sample.carved_depth.is_finite() && (0.0..=1.0).contains(&sample.carved_depth));
            assert!(
                sample
                    .hit_uv
                    .iter()
                    .all(|c| c.is_finite() && (0.0..=1.0).contains(c))
            );
            assert!(sample.hit_normal.iter().all(|c| c.is_finite()));
            assert!(sample.rgb.iter().all(|c| c.is_finite() && *c >= 0.0));
        }
    }

    let design = PresetCut::RoundBrilliant
        .to_design()
        .expect("round brilliant");
    let mesh = build_gem_mesh(&design).expect("mesh");
    let diamond = MineralProfile::from_kind(MineralKind::Diamond);
    let metrics = trace_gem_optics(
        &mesh,
        &diamond,
        &RaytraceConfig {
            grid_res: 8,
            max_bounces: 8,
            spectral_samples: 3,
            tilt_angles_deg: vec![0.0, 12.0],
        },
    );
    assert!(metrics.rays_traced > 0);
    for v in [
        metrics.iso_brightness,
        metrics.cos_brightness,
        metrics.fire,
        metrics.scintillation,
        metrics.windowing,
    ] {
        assert!(v.is_finite() && (0.0..=1.0).contains(&v));
    }
}
