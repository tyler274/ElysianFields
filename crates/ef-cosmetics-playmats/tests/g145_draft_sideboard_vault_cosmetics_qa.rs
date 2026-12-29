//! G145.18 QA suite for `ef-cosmetics-playmats`:
//! - `escape_xml` stripping of XML-invalid control and invisible/BiDi chars
//! - Pure-ASCII playmat/sleeve metadata and valid `#RRGGBB` palette hex tokens
//! - Commercial compliance gating and board-pet cooldown determinism

#![forbid(unsafe_code)]

use ef_cosmetics_playmats::{
    BoardPetStateMachine, CosmeticsCatalog, default_board_pets, default_playmats, default_sleeves,
    escape_xml,
};

fn is_hex6(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

fn srgb_to_linear(v: u8) -> f64 {
    let s = f64::from(v) / 255.0;
    if s <= 0.040_45 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

fn contrast_hex(fg: &str, bg: &str) -> f64 {
    let parse = |h: &str| {
        let r = u8::from_str_radix(&h[1..3], 16).expect("r");
        let g = u8::from_str_radix(&h[3..5], 16).expect("g");
        let b = u8::from_str_radix(&h[5..7], 16).expect("b");
        0.2126 * srgb_to_linear(r) + 0.7152 * srgb_to_linear(g) + 0.0722 * srgb_to_linear(b)
    };
    let l1 = parse(fg);
    let l2 = parse(bg);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

#[test]
fn escape_xml_strips_controls_and_invisible_bidi_chars() {
    let raw = "A\u{0000}\u{0008}\u{007f}\u{0085}\u{00ad}\u{061c}\u{180e}\u{200b}\u{202e}\u{2066}\u{feff}<>&\"'";
    let escaped = escape_xml(raw);
    assert_eq!(escaped, "A&lt;&gt;&amp;&quot;&apos;");
    assert!(escaped.is_ascii());
}

#[test]
fn playmat_and_sleeve_palettes_are_ascii_valid_hex_and_high_contrast() {
    let catalog = CosmeticsCatalog::canonical();
    assert!(catalog.validate_unique_prefixes().is_ok());
    assert!(!catalog.playmats.is_empty());
    assert!(!catalog.sleeves.is_empty());

    for mat in default_playmats() {
        assert!(mat.id.is_ascii());
        assert!(mat.name.is_ascii());
        assert!(mat.world_label.is_ascii());
        let p = &mat.palette;
        for hex in [
            &p.surface_hex,
            &p.border_hex,
            &p.grid_hex,
            &p.accent_primary_hex,
            &p.accent_secondary_hex,
            &p.text_hex,
            &p.ambient_glow_hex,
            &p.zone_highlight_hex,
        ] {
            assert!(is_hex6(hex), "{}: invalid hex {hex}", mat.id);
        }
        let cr = contrast_hex(&p.text_hex, &p.surface_hex);
        assert!(cr >= 4.5, "{} text/surface contrast {cr:.2} < 4.5", mat.id);
    }

    for sleeve in default_sleeves() {
        assert!(sleeve.id.is_ascii());
        assert!(sleeve.name.is_ascii());
        assert!(is_hex6(&sleeve.primary_hex));
        assert!(is_hex6(&sleeve.secondary_hex));
        assert!(is_hex6(&sleeve.accent_hex));
    }

    let pet = default_board_pets().into_iter().next().expect("pet");
    let trigger = pet.fidget_triggers.first().expect("trigger").id.clone();
    let mut sm = BoardPetStateMachine::new(&pet.id);
    let out = sm
        .trigger_fidget(&pet, &trigger, 1_000, true)
        .expect("first fidget");
    assert!(out.motion_suppressed);
    assert!(sm.trigger_fidget(&pet, &trigger, 1_001, true).is_err());
    assert!(sm.tick(500).is_err());
}
