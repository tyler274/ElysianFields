//! G141 integration QA tests for `ef-procedural-card-art` covering SVG/XML
//! escaping, hostile kinetic SVG rejection, RGBA8 buffer bounds clamping,
//! oversized card-name SVG observation, and deterministic digests.

#![forbid(unsafe_code)]

use ef_procedural_card_art::{
    ART_VIEWBOX_HEIGHT, ART_VIEWBOX_WIDTH, CardFaceRasterInput, KineticMenuSvgError,
    MAX_KINETIC_SVG_BYTES, MAX_SVG_BYTES, Rgba8Buffer, art_spec_for_card, escape_xml, fnv1a_64,
    generate_card_art_svg, render_card_face_rgba8, showcase_procedural_card_art,
    validate_kinetic_svg,
};

#[test]
fn svg_xml_escaping_blocks_tag_breakout_and_oversized_title_behavior_documented() {
    let hostile_name = r#"</title><script>alert('x')</script> & "quoted""#;
    let spec = art_spec_for_card(hostile_name, "Instant", "UR", None);
    let svg = generate_card_art_svg(&spec);
    assert!(svg.contains(&format!(
        "viewBox=\"0 0 {ART_VIEWBOX_WIDTH} {ART_VIEWBOX_HEIGHT}\""
    )));
    assert!(svg.contains(&escape_xml(hostile_name)));
    assert!(!svg.contains("<script>"));
    assert!(!svg.contains("</script>"));

    // Oversized caller-supplied card names are truncated on UTF-8 char boundaries
    // so SVG output stays strictly within MAX_SVG_BYTES.
    let long_name = "A".repeat(MAX_SVG_BYTES + 64);
    let long_spec = art_spec_for_card(&long_name, "Land", "C", None);
    let long_svg = generate_card_art_svg(&long_spec);
    assert!(long_svg.len() <= MAX_SVG_BYTES);
}

#[test]
fn kinetic_svg_validator_rejects_disallowed_tags_uris_and_oversize() {
    let foreign =
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><foreignObject/></svg>"#;
    assert!(matches!(
        validate_kinetic_svg(foreign),
        Err(KineticMenuSvgError::DisallowedElement { tag }) if tag.eq_ignore_ascii_case("foreignobject")
    ));

    let js_uri = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect onload="javascript:x()"/></svg>"#;
    assert!(validate_kinetic_svg(js_uri).is_err());

    let http_ref = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><image href="http://example.invalid/a.png"/></svg>"#;
    assert!(validate_kinetic_svg(http_ref).is_err());

    let pad = " ".repeat(MAX_KINETIC_SVG_BYTES);
    let huge =
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16">{pad}</svg>"#);
    assert!(matches!(
        validate_kinetic_svg(&huge),
        Err(KineticMenuSvgError::SizeOutOfBounds { .. })
    ));

    let non_ascii = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 16 16\"><title>\u{2014}</title></svg>";
    assert!(validate_kinetic_svg(non_ascii).is_err());
}

#[test]
fn rgba8_buffer_bounds_clamping_and_deterministic_showcase_digest() {
    let mut buf = Rgba8Buffer::new(4, 4, [10, 20, 30, 255]);
    assert_eq!(buf.get_pixel(u32::MAX, 0), [0, 0, 0, 0]);
    assert_eq!(buf.get_pixel(4, 0), [0, 0, 0, 0]);
    assert_eq!(buf.get_pixel(0, 4), [0, 0, 0, 0]);

    // Out-of-bounds writes are ignored safely.
    buf.set_pixel(99, 99, [255, 0, 0, 255]);
    assert_eq!(buf.get_pixel(0, 0), [10, 20, 30, 255]);
    assert_eq!(buf.mean_rgb_region(3, 3, 1, 1), (0.0, 0.0, 0.0));
    assert_eq!(
        buf.mean_rgb_region(0, 0, u32::MAX, u32::MAX),
        (10.0, 20.0, 30.0)
    );

    let input_a = CardFaceRasterInput::new("Lantern of Glass", "Artifact", "C");
    let mut input_b = input_a.clone();
    input_b.is_commander = true;
    assert_ne!(input_a.cache_digest(), input_b.cache_digest());
    assert!(!input_a.is_foil_surface());
    assert!(input_b.is_foil_surface());

    let face_a = render_card_face_rgba8(&input_a);
    let face_b = render_card_face_rgba8(&input_a);
    assert_eq!(face_a.digest_fnv1a(), face_b.digest_fnv1a());
    assert_eq!(face_a.digest_fnv1a(), fnv1a_64(&face_a.pixels));

    let sc1 = showcase_procedural_card_art();
    let sc2 = showcase_procedural_card_art();
    assert_eq!(sc1, sc2);
    assert!(sc1.all_within_budget);
    assert_eq!(sc1.combined_digest_fnv1a, sc2.combined_digest_fnv1a);
}
