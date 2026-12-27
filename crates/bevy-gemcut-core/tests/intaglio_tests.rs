//! Offline integration tests for `bevy_gemcut_core::intaglio`.

use bevy_gemcut_core::{
    CarvingFinish, IntaglioMode, IntaglioRayConfig, MAX_RELIEF_DIM, ReliefArchetype, ReliefError,
    ReliefHeightfield, procedural_silhouette_relief, trace_intaglio_ray,
};

#[test]
fn relief_heightfield_validates_bounds_and_clamps_values() {
    assert_eq!(
        ReliefHeightfield::flat(0, 8, 1.0),
        Err(ReliefError::ZeroDimension {
            width: 0,
            height: 8
        })
    );
    assert_eq!(
        ReliefHeightfield::flat(MAX_RELIEF_DIM + 1, 8, 1.0),
        Err(ReliefError::DimensionTooLarge {
            width: MAX_RELIEF_DIM + 1,
            height: 8,
            max: MAX_RELIEF_DIM
        })
    );
    assert_eq!(
        ReliefHeightfield::new(2, 2, vec![0.1, 0.2, 0.3], 1.0),
        Err(ReliefError::LengthMismatch {
            width: 2,
            height: 2,
            expected: 4,
            actual: 3
        })
    );

    let hf = ReliefHeightfield::new(2, 2, vec![-0.5, f32::NAN, 0.6, 2.5], 2.0)
        .expect("valid sanitized heightfield");
    assert_eq!(hf.get_depth(0, 0), 0.0);
    assert_eq!(hf.get_depth(1, 0), 0.0);
    assert!((hf.get_depth(0, 1) - 0.6).abs() < 1.0e-6);
    assert_eq!(hf.get_depth(1, 1), 1.0);
    assert!((hf.min_depth() - 0.0).abs() < 1.0e-6);
    assert!((hf.max_depth() - 1.0).abs() < 1.0e-6);

    let mid = hf.sample_depth_bilinear(0.5, 0.5);
    assert!((mid - 0.4).abs() < 1.0e-5);
    assert!(hf.is_carved_at(0.5, 0.5, 0.35));
    assert!(!hf.is_carved_at(0.5, 0.5, 0.45));
}

#[test]
fn procedural_archetypes_have_distinct_relief_and_valid_sobel_normals() {
    let archetypes = [
        ReliefArchetype::CrownedSilhouette,
        ReliefArchetype::StarbornCrest,
        ReliefArchetype::CrescentProfile,
    ];
    let mut fields = Vec::new();
    for arch in archetypes {
        let hf = procedural_silhouette_relief(33, 33, arch).expect("generate archetype");
        assert!(hf.max_depth() > 0.7);
        assert!(hf.min_depth() < 0.05);
        for v in [0.2_f32, 0.35, 0.5, 0.65, 0.8] {
            for u in [0.2_f32, 0.35, 0.5, 0.65, 0.8] {
                let n = hf.sample_normal_bilinear(u, v);
                let len_sq = n[0] * n[0] + n[1] * n[1] + n[2] * n[2];
                assert!(n[0].is_finite() && n[1].is_finite() && n[2].is_finite());
                assert!(n[2] > 0.0);
                assert!((0.999..=1.001).contains(&len_sq));
            }
        }
        fields.push(hf);
    }

    assert_ne!(fields[0].depths(), fields[1].depths());
    assert_ne!(fields[1].depths(), fields[2].depths());
}

#[test]
fn reverse_intaglio_exhibits_tilt_parallax_and_essex_magnification() {
    let hf = procedural_silhouette_relief(49, 49, ReliefArchetype::StarbornCrest)
        .expect("starborn crest relief");

    let tilted_dir = [0.35_f32, 0.15_f32, -0.92_f32];
    let front = trace_intaglio_ray(
        &hf,
        [0.5, 0.5],
        tilted_dir,
        &IntaglioRayConfig {
            mode: IntaglioMode::FrontTableIntaglio,
            finish: CarvingFinish::FrostedMatte,
            ..IntaglioRayConfig::default()
        },
    );
    let reverse = trace_intaglio_ray(
        &hf,
        [0.5, 0.5],
        tilted_dir,
        &IntaglioRayConfig {
            mode: IntaglioMode::ReversePavilionIntaglio,
            finish: CarvingFinish::FrostedMatte,
            ..IntaglioRayConfig::default()
        },
    );
    let essex = trace_intaglio_ray(
        &hf,
        [0.5, 0.5],
        tilted_dir,
        &IntaglioRayConfig {
            mode: IntaglioMode::EssexDomeReverseIntaglio,
            finish: CarvingFinish::GildedEnamel,
            dome_curvature: 0.6,
            ..IntaglioRayConfig::default()
        },
    );

    assert!(reverse.parallax_offset[0] > front.parallax_offset[0]);
    assert!(reverse.parallax_offset[0] > 0.02);
    assert!(essex.parallax_offset[0] >= reverse.parallax_offset[0]);
    assert!(reverse.hit_relief);
    assert!(essex.hit_relief);

    // Higher IOR compresses Snell-refracted parallax shift.
    let reverse_diamond = trace_intaglio_ray(
        &hf,
        [0.5, 0.5],
        tilted_dir,
        &IntaglioRayConfig {
            mode: IntaglioMode::ReversePavilionIntaglio,
            ior: 2.417,
            ..IntaglioRayConfig::default()
        },
    );
    assert!(reverse_diamond.parallax_offset[0] < reverse.parallax_offset[0]);
}

#[test]
fn finishes_and_tir_framing_produce_finite_distinct_radiance() {
    let hf = procedural_silhouette_relief(49, 49, ReliefArchetype::CrownedSilhouette)
        .expect("crowned silhouette relief");
    let finishes = [
        CarvingFinish::Polished,
        CarvingFinish::FrostedMatte,
        CarvingFinish::GildedEnamel,
        CarvingFinish::LuminescentInlay,
    ];
    let mut samples = Vec::new();
    for finish in finishes {
        let s = trace_intaglio_ray(
            &hf,
            [0.5, 0.5],
            [0.0, 0.0, -1.0],
            &IntaglioRayConfig {
                mode: IntaglioMode::ReversePavilionIntaglio,
                finish,
                inlay_color: [0.95, 0.78, 0.25],
                ..IntaglioRayConfig::default()
            },
        );
        assert!(s.hit_relief);
        assert!(s.rgb.iter().all(|c| c.is_finite() && *c >= 0.0));
        samples.push(s.rgb);
    }

    // Luminescent inlay should glow brighter than plain polished clear dielectric.
    let lum_sum: f32 = samples[3].iter().sum();
    let pol_sum: f32 = samples[0].iter().sum();
    assert!(lum_sum > pol_sum);

    // Outer border sample triggers pavilion TIR framing.
    let edge = trace_intaglio_ray(
        &hf,
        [0.05, 0.5],
        [0.0, 0.0, -1.0],
        &IntaglioRayConfig::default(),
    );
    assert!(edge.tir_framed);
    assert!(edge.rgb.iter().all(|c| c.is_finite() && *c >= 0.0));
}

#[test]
fn intaglio_sources_are_pure_ascii_and_clean_room() {
    let forbidden = [
        ["ho", "yo"].concat(),
        ["hon", "kai"].concat(),
        ["gen", "shin"].concat(),
        ["nihi", "lux"].concat(),
        ["/ho", "me/"].concat(),
        ["DA", "B-"].concat(),
        ["P-DA", "B-"].concat(),
        ["co-authored-", "by:"].concat(),
    ];
    let files = [
        ("src/intaglio.rs", include_str!("../src/intaglio.rs")),
        (
            "src/formal_proofs.rs",
            include_str!("../src/formal_proofs.rs"),
        ),
        ("tests/intaglio_tests.rs", include_str!("intaglio_tests.rs")),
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
