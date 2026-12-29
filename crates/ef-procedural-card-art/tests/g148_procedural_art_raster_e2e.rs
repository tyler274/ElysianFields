#![forbid(unsafe_code)]
//! E2E tests for procedural card art raster/bevel determinism and `NaN`/zero-size guards.

use ef_procedural_card_art::{
    CardFaceRasterInput, CardLayoutMotif, CardRarity, HalftoneConfig, MAX_SVG_BYTES, Rgb8,
    art_spec_for_card, fnv1a_64, generate_card_art_svg, render_card_face_with_layout_rgba8,
    render_halftone_dot_screen_rgba8, render_rarity_card_frame_rgba8,
};

#[test]
fn rarity_card_frame_handles_zero_size_and_is_bit_identical() {
    // Zero dimensions clamp safely to >= 16x16 without panic.
    let tiny = render_rarity_card_frame_rgba8(CardRarity::Mythic, 0, 0, 42);
    assert_eq!(tiny.width, 16);
    assert_eq!(tiny.height, 16);
    assert_eq!(tiny.pixels.len(), (16 * 16 * 4) as usize);

    // Determinism across repeated renders and distinct rarities.
    let r_a = render_rarity_card_frame_rgba8(CardRarity::Rare, 64, 96, 1337);
    let r_b = render_rarity_card_frame_rgba8(CardRarity::Rare, 64, 96, 1337);
    let c_a = render_rarity_card_frame_rgba8(CardRarity::Common, 64, 96, 1337);
    assert_eq!(r_a.pixels, r_b.pixels);
    assert_ne!(fnv1a_64(&r_a.pixels), fnv1a_64(&c_a.pixels));
}

#[test]
fn halftone_dot_screen_sanitizes_non_finite_angles_and_zero_dimensions() {
    for angle in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0] {
        let cfg = HalftoneConfig {
            width: 0,
            height: 0,
            cell_size: 0,
            angle_deg: angle,
            ink: Rgb8::new(12, 16, 28),
            paper: Rgb8::new(240, 236, 224),
            ..HalftoneConfig::default()
        };
        let buf = render_halftone_dot_screen_rgba8(&cfg);
        assert_eq!(buf.width, 16);
        assert_eq!(buf.height, 16);
        assert_eq!(buf.pixels.len(), (16 * 16 * 4) as usize);
        if angle.is_nan() {
            let zero_buf = render_halftone_dot_screen_rgba8(&HalftoneConfig {
                angle_deg: 0.0,
                ..cfg
            });
            assert_eq!(buf.pixels, zero_buf.pixels);
        }
    }

    // SVG output stays deterministic and within byte budget.
    let spec = art_spec_for_card("Command Tower", "Land", "WUBRG", None);
    let svg_a = generate_card_art_svg(&spec);
    let svg_b = generate_card_art_svg(&spec);
    assert_eq!(svg_a, svg_b);
    assert!(svg_a.len() <= MAX_SVG_BYTES);
    assert!(svg_a.is_ascii());
}

#[test]
fn card_face_mana_cost_parser_never_recurses_or_panics_on_any_token() {
    let cases = [
        "{T}",
        "{Q}",
        "{S}",
        "{E}",
        "{UNKNOWN}",
        "{W/P}",
        "{B/G}",
        "{2/W}",
        "{99}",
        "{T}{Q}{S}{E}{UNKNOWN}",
        "{W/P}{B/G}{2/W}{99}{X}{C}",
        "{{W}}",
        "{W{U}",
        "{unclosed",
        "}{}",
        "{/}",
        "{///}",
        "{99/99}",
        "",
        "   ",
        "Tap",
        "UNKNOWN",
        "z",
        "2WU",
    ];

    let base = CardFaceRasterInput {
        name: "Astral Test".to_owned(),
        typeline: "Creature - Pilot".to_owned(),
        color_identity: "WU".to_owned(),
        mana_cost: String::new(),
        hsr_path: Some("Erudition".to_owned()),
        power_toughness: Some((2, 2)),
        is_foil: false,
        is_commander: false,
        is_legendary: false,
    };

    for cost in cases {
        let mut input = base.clone();
        input.mana_cost = cost.to_owned();
        let buf_a = render_card_face_with_layout_rgba8(&input, CardLayoutMotif::Standard);
        let buf_b = render_card_face_with_layout_rgba8(&input, CardLayoutMotif::Standard);
        assert_eq!(buf_a.width, 160, "cost={cost}");
        assert_eq!(buf_a.height, 224, "cost={cost}");
        assert_eq!(
            fnv1a_64(&buf_a.pixels),
            fnv1a_64(&buf_b.pixels),
            "non-deterministic render for cost={cost}"
        );
    }

    // Nested {{W}} and {2/W} produce valid distinct renders from {UNKNOWN} (which falls back to color_identity WU).
    let mut nested = base.clone();
    nested.mana_cost = "{{W}}".to_owned();
    let mut plain_w = base.clone();
    plain_w.mana_cost = "{W}".to_owned();
    let mut twobrid = base.clone();
    twobrid.mana_cost = "{2/W}".to_owned();
    let mut unknown = base;
    unknown.mana_cost = "{UNKNOWN}".to_owned();

    let nested_px = render_card_face_with_layout_rgba8(&nested, CardLayoutMotif::Standard).pixels;
    let plain_w_px = render_card_face_with_layout_rgba8(&plain_w, CardLayoutMotif::Standard).pixels;
    let twobrid_px = render_card_face_with_layout_rgba8(&twobrid, CardLayoutMotif::Standard).pixels;
    let unknown_px = render_card_face_with_layout_rgba8(&unknown, CardLayoutMotif::Standard).pixels;

    assert_eq!(nested_px, plain_w_px);
    assert_eq!(twobrid_px, plain_w_px);
    assert_ne!(plain_w_px, unknown_px);
}
