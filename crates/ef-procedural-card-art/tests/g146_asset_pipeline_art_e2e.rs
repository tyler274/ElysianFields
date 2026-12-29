#![forbid(unsafe_code)]
//! G146.15 end-to-end offline QA tests for `ef-procedural-card-art`:
//! - XML escaping strips C0, DEL, C1 controls, and invisible/bidi format characters
//! - Card SVG titles and attributes remain clean, bounded, and deterministic
//! - Procedural SVG and RGBA8 outputs clamp oversized dimensions deterministically

use ef_procedural_card_art::{
    CardRarity, art_spec_for_card, escape_xml, generate_card_art_svg,
    render_rarity_card_frame_rgba8, render_rarity_card_frame_svg,
};

#[test]
fn xml_escape_and_svg_title_strip_del_c1_and_invisible_bidi_chars() {
    let hostile =
        "Astral\x00\x07\x7f\u{0085}\u{00AD}\u{200B}\u{202E}\u{2066}\u{FEFF} <Blade&\"Shield'>";
    let escaped = escape_xml(hostile);
    assert_eq!(escaped, "Astral &lt;Blade&amp;&quot;Shield&apos;&gt;");
    assert!(escaped.is_ascii());

    let spec = art_spec_for_card(hostile, "Artifact", "C", None);
    let svg_a = generate_card_art_svg(&spec);
    let svg_b = generate_card_art_svg(&spec);
    assert_eq!(svg_a, svg_b);
    assert!(svg_a.contains("<title>Astral &lt;Blade&amp;&quot;Shield&apos;&gt;</title>"));
    assert!(!svg_a.contains('\u{007f}'));
    assert!(!svg_a.contains('\u{0085}'));
    assert!(!svg_a.contains('\u{200b}'));
    assert!(!svg_a.contains('\u{202e}'));
    assert!(!svg_a.contains('\u{feff}'));
}

#[test]
fn procedural_frame_dimensions_clamp_and_hash_deterministically() {
    let seed = 0x51a7_c0de_1234_5678;
    let buf_max = render_rarity_card_frame_rgba8(CardRarity::Mythic, u32::MAX, u32::MAX, seed);
    let buf_cap = render_rarity_card_frame_rgba8(CardRarity::Mythic, 1_024, 1_024, seed);
    assert_eq!((buf_max.width, buf_max.height), (1_024, 1_024));
    assert_eq!(buf_max.digest_fnv1a(), buf_cap.digest_fnv1a());

    let svg = render_rarity_card_frame_svg(CardRarity::Rare, u32::MAX, 0, seed);
    assert!(svg.is_ascii());
    assert!(svg.contains("viewBox=\"0 0 4096 "));
}
