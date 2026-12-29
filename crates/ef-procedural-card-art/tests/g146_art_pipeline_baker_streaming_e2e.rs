//! G146.44 E2E QA suite for `ef-procedural-card-art`:
//! - XML escaping strips C0/DEL/C1/invisible/bidi chars cleanly via `ef-core` SSOT
//! - Finite deterministic SVG layout and RGBA8 dimension clamping

#![forbid(unsafe_code)]

use ef_procedural_card_art::{
    CardRarity, MAX_SVG_BYTES, art_spec_for_card, escape_xml, generate_card_art_svg,
    render_rarity_card_frame_rgba8,
};

#[test]
fn svg_and_rgba8_outputs_stay_xml_safe_bounded_and_deterministic() {
    let hostile = "Void\x00\u{0085}\u{200b}\u{202e}\u{feff} <A&B'\"C>";
    let esc = escape_xml(hostile);
    assert_eq!(esc, "Void &lt;A&amp;B&apos;&quot;C&gt;");
    assert!(esc.is_ascii());

    let spec = art_spec_for_card(hostile, "Creature", "UB", None);
    let svg1 = generate_card_art_svg(&spec);
    let svg2 = generate_card_art_svg(&spec);
    assert_eq!(svg1, svg2);
    assert!(svg1.len() <= MAX_SVG_BYTES);
    assert!(svg1.is_ascii());

    let buf_huge = render_rarity_card_frame_rgba8(CardRarity::Rare, u32::MAX, 0, 42);
    assert!(buf_huge.width <= 1_024 && buf_huge.height >= 1);
}
