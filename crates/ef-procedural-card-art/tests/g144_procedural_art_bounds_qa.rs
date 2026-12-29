#![forbid(unsafe_code)]

//! G144 QA suite verifying dimension bounds, non-finite SVG/border guards,
//! XML 1.0 control-char stripping, and deterministic output in
//! `ef-procedural-card-art`.

use ef_procedural_card_art::{
    ArtSubjectKind, CardRarity, HalftoneConfig, JaggedMaskConfig, KeywordBadgeKind, ManaGlyphKind,
    art_spec_for_card, escape_xml, generate_card_art_svg, render_halftone_dot_screen_svg,
    render_hsr_path_emblem_rgba8, render_iridescent_foil_micromask_rgba8,
    render_jagged_panel_mask_rgba8, render_jagged_panel_mask_svg, render_keyword_badge_rgba8,
    render_keyword_badge_svg, render_lightning_sprite_sheet_rgba8, render_mana_glyph_rgba8,
    render_mana_glyph_svg, render_rarity_card_frame_rgba8, render_rarity_card_frame_svg,
    render_wet_cobblestone_puddle_rgba8,
};

#[test]
fn extreme_dimensions_clamp_safely_for_all_raster_and_svg_renderers() {
    let seed = 0x1234_5678_9abc_def0;

    let frame = render_rarity_card_frame_rgba8(CardRarity::Rare, u32::MAX, u32::MAX, seed);
    assert_eq!((frame.width, frame.height), (1_024, 1_024));

    let frame_svg = render_rarity_card_frame_svg(CardRarity::Mythic, u32::MAX, u32::MAX, seed);
    assert!(frame_svg.contains("viewBox=\"0 0 4096 4096\""));

    let foil = render_iridescent_foil_micromask_rgba8(CardRarity::IntaglioPeak, u32::MAX, 0, seed);
    assert_eq!((foil.width, foil.height), (1_024, 8));

    let mana_svg = render_mana_glyph_svg(ManaGlyphKind::Blue, u32::MAX);
    assert!(mana_svg.contains("width=\"4096\""));

    let mana_buf = render_mana_glyph_rgba8(ManaGlyphKind::White, u32::MAX);
    assert_eq!((mana_buf.width, mana_buf.height), (1_024, 1_024));

    let kw_svg = render_keyword_badge_svg(KeywordBadgeKind::Flying, u32::MAX, u32::MAX);
    assert!(kw_svg.contains("width=\"4096\" height=\"4096\""));

    let kw_buf = render_keyword_badge_rgba8(KeywordBadgeKind::Ward, u32::MAX, u32::MAX);
    assert_eq!((kw_buf.width, kw_buf.height), (1_024, 1_024));

    let ht_svg = render_halftone_dot_screen_svg(&HalftoneConfig {
        width: u32::MAX,
        height: u32::MAX,
        cell_size: 16,
        ..HalftoneConfig::default()
    });
    assert!(ht_svg.contains("viewBox=\"0 0 4096 4096\""));

    let cobble = render_wet_cobblestone_puddle_rgba8(u32::MAX, seed);
    assert_eq!((cobble.width, cobble.height), (1_024, 1_024));

    let bolt = render_lightning_sprite_sheet_rgba8(u32::MAX, seed);
    assert_eq!((bolt.width, bolt.height), (1_024, 1_024));

    let emblem_a = render_hsr_path_emblem_rgba8(ArtSubjectKind::Hunt, u32::MAX);
    let emblem_b = render_hsr_path_emblem_rgba8(ArtSubjectKind::Hunt, 1_024);
    assert_eq!((emblem_a.width, emblem_a.height), (1_024, 1_024));
    assert_eq!(emblem_a.digest_fnv1a(), emblem_b.digest_fnv1a());
}

#[test]
fn non_finite_jagged_mask_and_xml_control_chars_are_sanitized() {
    let cfg = JaggedMaskConfig {
        width: u32::MAX,
        height: u32::MAX,
        tooth_count: u32::MAX,
        tooth_depth_px: f32::NAN,
        border_px: f32::NAN,
        seed: 0x0f0f_a5a5,
    };
    let mask_buf = render_jagged_panel_mask_rgba8(&cfg);
    assert_eq!((mask_buf.width, mask_buf.height), (1_024, 1_024));

    let mask_svg = render_jagged_panel_mask_svg(&cfg);
    assert!(mask_svg.contains("viewBox=\"0 0 1024 1024\""));
    assert!(!mask_svg.contains("NaN"));
    assert!(!mask_svg.contains("inf"));

    let raw = "Sol\0 \x07Ring \x0b<A&B>\x1f";
    assert_eq!(escape_xml(raw), "Sol Ring &lt;A&amp;B&gt;");

    let spec = art_spec_for_card(raw, "Artifact", "C", None);
    let svg = generate_card_art_svg(&spec);
    assert!(svg.contains("<title>Sol Ring &lt;A&amp;B&gt;</title>"));
    assert!(!svg.contains('\0'));
    assert!(!svg.contains('\x07'));
    assert!(!svg.contains('\x1f'));
}
