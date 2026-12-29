#![forbid(unsafe_code)]

use ef_procedural_card_art::{
    ART_VIEWBOX_HEIGHT, ART_VIEWBOX_WIDTH, ArtSubjectKind, CARD_FACE_HEIGHT, CARD_FACE_WIDTH,
    CardArtSpec, CardFaceRasterInput, KINETIC_MENU_ASSET_COUNT, KineticMenuSvgError,
    MAX_KINETIC_SVG_BYTES, MAX_SVG_BYTES, PlanetaryBackdrop, Rgb8, art_spec_for_card, escape_xml,
    format_ascii_count_badge, generate_card_art_svg, is_svg_byte_size_allowed_pure,
    kinetic_menu_asset_manifest, render_card_face_rgba8, render_card_foil_mr_rgba8,
    sanitize_ascii_badge_label, validate_kinetic_svg,
};

#[test]
fn procedural_svg_determinism_dimension_size_caps_and_xml_escaping() {
    let expected_vb = format!("viewBox=\"0 0 {ART_VIEWBOX_WIDTH} {ART_VIEWBOX_HEIGHT}\"");

    let mut seen_digests = Vec::new();
    for (idx, path) in ArtSubjectKind::HSR_PATHS.iter().copied().enumerate() {
        let backdrop = PlanetaryBackdrop::ALL[idx % PlanetaryBackdrop::ALL.len()];
        let name = format!("Path Sentinel {idx}");
        let spec_a = CardArtSpec::from_parts(
            &name,
            "Creature - Astral",
            "WU",
            Some(path.key()),
            path,
            backdrop,
            0x1234_5678 + u64::try_from(idx).unwrap_or(0),
        );
        let spec_b = CardArtSpec::from_parts(
            &name,
            "Creature - Astral",
            "WU",
            Some(path.key()),
            path,
            backdrop,
            0x1234_5678 + u64::try_from(idx).unwrap_or(0),
        );
        assert_eq!(spec_a, spec_b);
        assert_ne!(spec_a.digest_fnv1a, 0);
        assert!(!seen_digests.contains(&spec_a.digest_fnv1a));
        seen_digests.push(spec_a.digest_fnv1a);

        let svg_a = generate_card_art_svg(&spec_a);
        let svg_b = generate_card_art_svg(&spec_b);
        assert_eq!(svg_a, svg_b);
        assert!(svg_a.is_ascii());
        assert!(svg_a.contains(&expected_vb));
        assert!(svg_a.len() <= MAX_SVG_BYTES);
    }

    assert_eq!(
        escape_xml("A & B <C> \"D\" 'E'"),
        "A &amp; B &lt;C&gt; &quot;D&quot; &apos;E&apos;"
    );
    let special_spec = art_spec_for_card("Spark & <Blade>", "Instant", "R", Some("destruction"));
    let special_svg = generate_card_art_svg(&special_spec);
    assert!(special_svg.is_ascii());
    assert!(special_svg.contains("Spark &amp; &lt;Blade&gt;"));
    assert!(special_svg.len() <= MAX_SVG_BYTES);
}

#[test]
fn color_rgb8_clamping_mixing_and_in_memory_raster_bounds() {
    let base = Rgb8::new(100, 150, 200);
    let low = base.shift(i16::MIN, i16::MIN, i16::MIN);
    assert_eq!((low.r, low.g, low.b), (0, 0, 0));
    let high = base.shift(i16::MAX, i16::MAX, i16::MAX);
    assert_eq!((high.r, high.g, high.b), (255, 255, 255));
    let white_hi = Rgb8::new(255, 255, 255).shift(i16::MAX, i16::MAX, i16::MAX);
    assert_eq!((white_hi.r, white_hi.g, white_hi.b), (255, 255, 255));
    let black_lo = Rgb8::new(0, 0, 0).shift(i16::MIN, i16::MIN, i16::MIN);
    assert_eq!((black_lo.r, black_lo.g, black_lo.b), (0, 0, 0));

    let black = Rgb8::new(0, 0, 0);
    let white = Rgb8::new(255, 255, 255);
    assert_eq!(black.mix(white, 0, 10), black);
    assert_eq!(black.mix(white, 10, 10), white);
    let hex = base.hex();
    assert!(hex.is_ascii());
    assert_eq!(hex.len(), 7);
    assert!(hex.starts_with('#'));

    let input = CardFaceRasterInput::new("Helmsman of Dawn", "Creature - Pilot", "WU");
    let face_a = render_card_face_rgba8(&input);
    let face_b = render_card_face_rgba8(&input);
    assert_eq!(face_a.width, CARD_FACE_WIDTH);
    assert_eq!(face_a.height, CARD_FACE_HEIGHT);
    assert_eq!(
        face_a.pixels.len(),
        (CARD_FACE_WIDTH * CARD_FACE_HEIGHT * 4) as usize
    );
    assert_eq!(face_a.digest_fnv1a(), face_b.digest_fnv1a());
    assert_ne!(face_a.digest_fnv1a(), 0);

    let foil = render_card_foil_mr_rgba8(&input);
    assert_eq!(foil.width, CARD_FACE_WIDTH);
    assert_eq!(foil.height, CARD_FACE_HEIGHT);
    assert_eq!(
        foil.pixels.len(),
        (CARD_FACE_WIDTH * CARD_FACE_HEIGHT * 4) as usize
    );

    let badge = format_ascii_count_badge(1_250);
    assert!(badge.is_ascii());
    let sanitized = sanitize_ascii_badge_label("Token \u{2014} x5");
    assert!(sanitized.is_ascii());
}

#[test]
fn kinetic_svg_bounds_and_hygiene_gates_fail_closed() {
    assert!(!is_svg_byte_size_allowed_pure(0, MAX_KINETIC_SVG_BYTES));
    assert!(is_svg_byte_size_allowed_pure(128, MAX_KINETIC_SVG_BYTES));
    assert!(is_svg_byte_size_allowed_pure(
        MAX_KINETIC_SVG_BYTES,
        MAX_KINETIC_SVG_BYTES
    ));
    assert!(!is_svg_byte_size_allowed_pure(
        MAX_KINETIC_SVG_BYTES + 1,
        MAX_KINETIC_SVG_BYTES
    ));

    let clean_svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64"/></svg>"#;
    let audit = validate_kinetic_svg(clean_svg).expect("clean svg passes");
    assert_eq!(audit.byte_len, clean_svg.len());

    let bad_script =
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><script/></svg>"#;
    assert!(matches!(
        validate_kinetic_svg(bad_script),
        Err(KineticMenuSvgError::DisallowedElement { tag }) if tag == "script"
    ));

    let bad_ref = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><path xlink:href="https://example.invalid"/></svg>"#;
    assert!(matches!(
        validate_kinetic_svg(bad_ref),
        Err(KineticMenuSvgError::ForbiddenReference { .. })
    ));

    let missing_vb =
        r#"<svg xmlns="http://www.w3.org/2000/svg"><rect width="10" height="10"/></svg>"#;
    assert_eq!(
        validate_kinetic_svg(missing_vb),
        Err(KineticMenuSvgError::MissingViewBox)
    );

    let manifest = kinetic_menu_asset_manifest();
    assert_eq!(manifest.len(), KINETIC_MENU_ASSET_COUNT);
    for spec in &manifest {
        assert!(spec.filename.is_ascii());
    }
}
