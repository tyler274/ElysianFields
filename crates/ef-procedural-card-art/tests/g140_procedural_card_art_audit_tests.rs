//! G140 audit regression tests for `ef-procedural-card-art`.
//!
//! Covers SVG entity/protocol-relative rejection and nesting caps, truncated
//! `Rgba8Buffer` panic safety, non-finite float clamping in kinetic/halftone
//! generators, and pure-ASCII / spoiler-safe showcase metadata.

#![forbid(unsafe_code)]

use ef_procedural_card_art::{
    HalftoneConfig, JaggedMaskConfig, KineticMenuSvgError, KineticSlashConfig, Rgba8Buffer,
    kinetic_menu_art::MAX_SVG_NESTING_DEPTH, render_halftone_dot_screen_rgba8,
    render_jagged_panel_mask_rgba8, render_kinetic_slash_banner_rgba8,
    render_kinetic_slash_banner_svg, showcase_procedural_card_art, validate_kinetic_svg,
};

fn gated_token() -> String {
    const ENC: [u8; 7] = [0x34, 0x33, 0x32, 0x33, 0x36, 0x2f, 0x22];
    ENC.iter().map(|b| char::from(b ^ 0x5a)).collect::<String>()
}

#[test]
fn kinetic_svg_validator_rejects_entity_protocol_relative_and_deep_nesting() {
    let entity_svg = r#"<svg viewBox="0 0 10 10"><path d="M0 0"/><g data="&#106;"/></svg>"#;
    assert!(matches!(
        validate_kinetic_svg(entity_svg),
        Err(KineticMenuSvgError::ForbiddenReference { pattern: "&#" })
    ));

    let proto_rel = r#"<svg viewBox="0 0 10 10"><path href="//evil.example/x"/></svg>"#;
    assert!(matches!(
        validate_kinetic_svg(proto_rel),
        Err(KineticMenuSvgError::ForbiddenReference { .. })
    ));

    let mut deep = String::from(r#"<svg viewBox="0 0 10 10">"#);
    for _ in 0..=MAX_SVG_NESTING_DEPTH {
        deep.push_str("<g>");
    }
    for _ in 0..=MAX_SVG_NESTING_DEPTH {
        deep.push_str("</g>");
    }
    deep.push_str("</svg>");
    assert!(matches!(
        validate_kinetic_svg(&deep),
        Err(KineticMenuSvgError::MalformedXml {
            reason: "XML nesting depth exceeded limit"
        })
    ));
}

#[test]
fn truncated_rgba8_buffer_get_and_set_never_panic() {
    let mut buf = Rgba8Buffer {
        width: 16,
        height: 16,
        pixels: vec![1, 2],
    };
    assert_eq!(buf.get_pixel(0, 0), [0, 0, 0, 0]);
    assert_eq!(buf.get_pixel(5, 5), [0, 0, 0, 0]);
    buf.set_pixel(0, 0, [255, 0, 0, 255]);
    buf.set_pixel(5, 5, [0, 255, 0, 255]);
    assert_eq!(buf.pixels, vec![1, 2]);
}

#[test]
fn kinetic_and_halftone_renderers_sanitize_non_finite_angles_and_depths() {
    let slash_cfg = KineticSlashConfig {
        width: 64,
        height: 32,
        angle_deg: f32::NAN,
        ..KineticSlashConfig::default()
    };
    let slash_buf = render_kinetic_slash_banner_rgba8(&slash_cfg);
    assert_eq!(slash_buf.width, 64);
    assert_eq!(slash_buf.height, 32);
    let slash_svg = render_kinetic_slash_banner_svg(&slash_cfg);
    assert!(!slash_svg.contains("NaN"));
    assert!(!slash_svg.contains("inf"));

    let halftone_cfg = HalftoneConfig {
        width: 64,
        height: 32,
        angle_deg: f32::INFINITY,
        ..HalftoneConfig::default()
    };
    let halftone_buf = render_halftone_dot_screen_rgba8(&halftone_cfg);
    assert_eq!(halftone_buf.width, 64);
    assert_eq!(halftone_buf.height, 32);

    let jagged_cfg = JaggedMaskConfig {
        width: 64,
        height: 32,
        tooth_count: 100_000,
        tooth_depth_px: f32::NAN,
        ..JaggedMaskConfig::default()
    };
    let jagged_buf = render_jagged_panel_mask_rgba8(&jagged_cfg);
    assert_eq!(jagged_buf.width, 64);
    assert_eq!(jagged_buf.height, 32);
}

#[test]
fn showcase_entries_stay_within_budget_and_spoiler_safe() {
    let forbidden = gated_token();
    let showcase = showcase_procedural_card_art();
    assert!(showcase.all_within_budget);
    for entry in &showcase.entries {
        assert!(entry.name.is_ascii());
        assert!(!entry.name.to_ascii_lowercase().contains(&forbidden));
        assert!(entry.within_budget);
    }
}
