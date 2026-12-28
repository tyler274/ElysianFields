#![forbid(unsafe_code)]

use bevy_gemcut_core::format::{MAX_BINARY_TIERS, MAX_XML_DEPTH};
use bevy_gemcut_core::{
    ALLOWED_INDEX_GEARS, CarvingFinish, GemFormatError, GemcadOpticsBoundsError, GemcadOpticsInput,
    IntaglioMode, IntaglioRayConfig, MAX_RELIEF_DEPTH_UM, MAX_RELIEF_DIM, MAX_RI_MILLI,
    MIN_RI_MILLI, MIN_STRUCTURAL_WALL_UM, OPTICS_SCORE_MAX_BPS, ReliefArchetype, ReliefError,
    ReliefHeightfield, evaluate_gemcad_intaglio_optics, expand_symmetry_steps, parse_asc,
    parse_gcs, parse_gem_binary, procedural_silhouette_relief, serialize_asc, serialize_gcs,
    serialize_gem_binary, snell_critical_angle_mdeg_pure, trace_intaglio_ray,
    validate_asc_index_and_symmetry,
};

#[test]
fn asc_parser_valid_roundtrip_and_malformed_fail_closed() {
    let valid_asc = "\
GemCad 5.1
g 96 0
y 8 y
I 1.54
H Synthetic QA Brilliant
a 42.0 0.85 96
n P1
a 90.0 1.0 96
n G1
a 34.0 0.72 96
n C1
a 0.0 0.55 96
n T1
G Cut in clean-room QA
F Synthetic footer
";
    let parsed = parse_asc(valid_asc).expect("valid asc parses");
    assert_eq!(parsed.gear, 96);
    assert_eq!(parsed.symmetry.fold, 8);
    assert!(parsed.symmetry.mirror);
    assert_eq!(parsed.tiers.len(), 4);
    assert_eq!(parsed.title.as_deref(), Some("Synthetic QA Brilliant"));

    let reserialized = serialize_asc(&parsed);
    let reparsed = parse_asc(&reserialized).expect("reserialized asc reparses");
    assert_eq!(parsed, reparsed);

    // Empty and bad headers.
    assert_eq!(parse_asc(""), Err(GemFormatError::EmptyInput));
    assert_eq!(parse_asc("   \n\t "), Err(GemFormatError::EmptyInput));
    assert!(matches!(
        parse_asc("NotGemCad 5.1\n"),
        Err(GemFormatError::InvalidHeader(_))
    ));
    assert!(matches!(
        parse_asc("GemCad\n"),
        Err(GemFormatError::InvalidHeader(_))
    ));

    // Boundary gear, symmetry, RI, angle, index, and non-finite tokens.
    assert!(matches!(
        parse_asc("GemCad 5.1\ng 0\n"),
        Err(GemFormatError::InvalidGear(0))
    ));
    assert!(matches!(
        parse_asc("GemCad 5.1\ng 1025\n"),
        Err(GemFormatError::InvalidGear(1025))
    ));
    assert!(matches!(
        parse_asc("GemCad 5.1\ny 0\n"),
        Err(GemFormatError::InvalidSymmetryFold(0))
    ));
    assert!(matches!(
        parse_asc("GemCad 5.1\ny 129\n"),
        Err(GemFormatError::InvalidSymmetryFold(129))
    ));
    assert!(matches!(
        parse_asc("GemCad 5.1\nI 0.99\n"),
        Err(GemFormatError::InvalidRefractiveIndex { .. })
    ));
    assert!(matches!(
        parse_asc("GemCad 5.1\nI 5.01\n"),
        Err(GemFormatError::InvalidRefractiveIndex { .. })
    ));
    assert!(matches!(
        parse_asc("GemCad 5.1\nI NaN\n"),
        Err(GemFormatError::InvalidNumber { .. })
    ));
    assert!(matches!(
        parse_asc("GemCad 5.1\nI inf\n"),
        Err(GemFormatError::InvalidNumber { .. })
    ));
    assert!(matches!(
        parse_asc("GemCad 5.1\na 91.0 1.0 96\n"),
        Err(GemFormatError::InvalidDirective { .. })
    ));
    assert!(matches!(
        parse_asc("GemCad 5.1\ng 96\na 40.0 1.0 200\n"),
        Err(GemFormatError::InvalidIndex { .. })
    ));
    assert!(matches!(
        parse_asc("GemCad 5.1\nn orphan-name\n"),
        Err(GemFormatError::InvalidDirective { .. })
    ));
    assert!(matches!(
        parse_asc("GemCad 5.1\nz unknown\n"),
        Err(GemFormatError::InvalidDirective { .. })
    ));

    // Binary .gem and .gcs XML roundtrip + hostile bounds.
    let bin = serialize_gem_binary(&parsed);
    assert_eq!(parse_gem_binary(&bin).expect("binary roundtrip"), parsed);
    assert!(matches!(
        parse_gem_binary(&[0u8; 4]),
        Err(GemFormatError::BinaryTooShort { .. })
    ));
    let mut bad_tier_bin = bin.clone();
    // tier_count sits at offset 31 (4+2+4+8+4+1+8).
    bad_tier_bin[31..35].copy_from_slice(&(MAX_BINARY_TIERS + 1).to_le_bytes());
    assert!(matches!(
        parse_gem_binary(&bad_tier_bin),
        Err(GemFormatError::BinaryInvalidCount { .. })
    ));

    let gcs = serialize_gcs(&parsed);
    assert_eq!(parse_gcs(&gcs).expect("gcs roundtrip"), parsed);
    let deep_xml = format!(
        "{}{}",
        "<a>".repeat(MAX_XML_DEPTH + 4),
        "</a>".repeat(MAX_XML_DEPTH + 4)
    );
    assert!(matches!(
        parse_gcs(&deep_xml),
        Err(GemFormatError::XmlMalformed(_))
    ));
}

#[test]
fn gemcad_optics_bounds_symmetry_and_ascendancy_monotonicity() {
    for gear in ALLOWED_INDEX_GEARS {
        let stride = validate_asc_index_and_symmetry(gear, 8, 1).expect("8 divides 64/96/120");
        assert_eq!(stride, gear / 8);
        let steps = expand_symmetry_steps(gear, 8, 1).expect("expand steps");
        assert_eq!(steps.len(), 8);
        assert!(steps.windows(2).all(|w| w[0] < w[1]));
    }
    assert!(matches!(
        validate_asc_index_and_symmetry(80, 8, 1),
        Err(GemcadOpticsBoundsError::UnsupportedIndexGear { gear: 80 })
    ));
    assert!(matches!(
        validate_asc_index_and_symmetry(96, 5, 1),
        Err(GemcadOpticsBoundsError::InvalidSymmetryFold { fold: 5, gear: 96 })
    ));
    assert!(matches!(
        validate_asc_index_and_symmetry(96, 8, 0),
        Err(GemcadOpticsBoundsError::IndexStepOutOfRange { index: 0, gear: 96 })
    ));

    // Snell critical angle decreases monotonically as refractive index increases.
    let mut prev_crit = snell_critical_angle_mdeg_pure(MIN_RI_MILLI);
    for ri in (MIN_RI_MILLI..=MAX_RI_MILLI).step_by(100) {
        let crit = snell_critical_angle_mdeg_pure(ri);
        assert!(crit <= prev_crit);
        prev_crit = crit;
    }

    // Mode ordering bonus: FrontTable < ReversePavilion < EssexDomeReverse.
    let base = GemcadOpticsInput {
        index_gear: 96,
        symmetry_fold: 8,
        base_index: 1,
        ri_milli: 2_417,
        dispersion_milli: 44,
        host_thickness_um: 3_000,
        relief_depth_um: 1_200,
        mode: IntaglioMode::FrontTableIntaglio,
        iso_bps: 7_500,
        cos_bps: 7_000,
    };
    let front = evaluate_gemcad_intaglio_optics(base).expect("front table");
    let rev = evaluate_gemcad_intaglio_optics(GemcadOpticsInput {
        mode: IntaglioMode::ReversePavilionIntaglio,
        ..base
    })
    .expect("reverse pavilion");
    let essex = evaluate_gemcad_intaglio_optics(GemcadOpticsInput {
        mode: IntaglioMode::EssexDomeReverseIntaglio,
        ..base
    })
    .expect("essex dome");
    assert!(front.optical_ascendancy_bps < rev.optical_ascendancy_bps);
    assert!(rev.optical_ascendancy_bps < essex.optical_ascendancy_bps);
    assert!(essex.optical_ascendancy_bps <= OPTICS_SCORE_MAX_BPS);

    // Structural wall violation and over-max relief depth fail closed.
    assert!(matches!(
        evaluate_gemcad_intaglio_optics(GemcadOpticsInput {
            host_thickness_um: MIN_STRUCTURAL_WALL_UM - 1,
            ..base
        }),
        Err(GemcadOpticsBoundsError::HostThicknessTooThin { .. })
    ));
    assert!(matches!(
        evaluate_gemcad_intaglio_optics(GemcadOpticsInput {
            host_thickness_um: 1_000,
            relief_depth_um: 801,
            ..base
        }),
        Err(GemcadOpticsBoundsError::ReliefDepthOutOfRange {
            depth_um: 801,
            max_allowed_um: 800,
        })
    ));
    assert!(matches!(
        evaluate_gemcad_intaglio_optics(GemcadOpticsInput {
            host_thickness_um: 5_000,
            relief_depth_um: MAX_RELIEF_DEPTH_UM + 1,
            ..base
        }),
        Err(GemcadOpticsBoundsError::ReliefDepthOutOfRange { .. })
    ));
}

#[test]
fn intaglio_heightfield_and_raytracer_sanitize_non_finite_inputs() {
    assert!(matches!(
        ReliefHeightfield::flat(0, 8, 1.0),
        Err(ReliefError::ZeroDimension { .. })
    ));
    assert!(matches!(
        ReliefHeightfield::flat(MAX_RELIEF_DIM + 1, 8, 1.0),
        Err(ReliefError::DimensionTooLarge { .. })
    ));
    assert!(matches!(
        ReliefHeightfield::new(2, 2, vec![0.0; 3], 1.0),
        Err(ReliefError::LengthMismatch { .. })
    ));

    // Non-finite depths and max_depth_mm sanitize cleanly.
    let sanitized = ReliefHeightfield::new(
        2,
        2,
        vec![f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 2.5],
        f32::NAN,
    )
    .expect("sanitized heightfield");
    assert_eq!(sanitized.depths(), &[0.0, 0.0, 0.0, 1.0]);
    assert_eq!(sanitized.max_depth_mm(), 0.0);

    let relief = procedural_silhouette_relief(32, 32, ReliefArchetype::StarbornCrest)
        .expect("procedural crest");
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
                ior: f32::NAN,
                ambient_ior: f32::INFINITY,
                thickness: -1.0,
                relief_depth: f32::NAN,
                march_steps: 999,
                dome_curvature: f32::INFINITY,
                base_tint: [f32::NAN, 1.0, 1.0],
                inlay_color: [f32::INFINITY, 0.5, 0.5],
                tir_framing_strength: 10.0,
                light_dir: [f32::NAN, 0.0, 0.0],
            };
            let s = trace_intaglio_ray(&relief, [f32::NAN, 1.5], [0.0, 0.0, f32::NAN], &cfg);
            assert!(
                s.hit_uv
                    .iter()
                    .all(|v| v.is_finite() && (0.0..=1.0).contains(v))
            );
            assert!(s.hit_normal.iter().all(|v| v.is_finite()));
            assert!(s.rgb.iter().all(|v| v.is_finite() && *v >= 0.0));
        }
    }
}
