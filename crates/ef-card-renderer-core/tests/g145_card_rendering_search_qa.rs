#![forbid(unsafe_code)]

use ef_card_renderer_core::{
    BPS_SCALE, CardFrameStyle, CardRarity, CardRenderLod, CardRenderModel, DecklistLegality,
    PlayableAura, RectBps, canonical_card_frame_boxes, compose_card_layout, escape_xml,
    render_card_svg_from_scene, select_oracle_font_tenths_pt_pure,
    validate_frame_boxes_non_overlapping,
};

#[test]
fn svg_escape_xml_strips_controls_and_bidi_while_escaping_xml_chars() {
    let hostile = "A&B<C>D\"E'F\x00\x07\x1b\x7f\u{00AD}\u{061C}\u{180E}\u{200B}\u{202E}\u{2066}\u{FEFF}\n\tOK";
    let escaped = escape_xml(hostile);
    assert_eq!(escaped, "A&amp;B&lt;C&gt;D&quot;E&apos;F\n\tOK");
    assert!(escaped.is_ascii());
    assert!(
        !escaped
            .bytes()
            .any(|b| b == 0x00 || b == 0x07 || b == 0x1b || b == 0x7f)
    );
}

#[test]
fn frame_boxes_are_disjoint_and_oracle_font_step_down_is_bounded() {
    let boxes = canonical_card_frame_boxes();
    assert!(validate_frame_boxes_non_overlapping(&boxes).is_ok());

    let (short_font, short_fits) = select_oracle_font_tenths_pt_pure(40);
    let (long_font, long_fits) = select_oracle_font_tenths_pt_pure(10_000);
    assert!(short_fits);
    assert!(!long_fits);
    assert!(long_font <= short_font);
    assert!(RectBps::new(0, 0, BPS_SCALE, BPS_SCALE).is_valid_within_bounds());
    assert!(!RectBps::new(BPS_SCALE, 0, 10, 10).is_valid_within_bounds());
}

#[test]
fn rendered_card_svg_strips_hostile_title_control_and_bidi_chars() {
    let model = CardRenderModel {
        title: "Sol\u{202E}\x07Ring <Test>".to_owned(),
        mana_cost: "{1}".to_owned(),
        color_identity: vec![],
        frame_style: CardFrameStyle::ArtifactSilver,
        hsr_path_accent: None,
        typeline: "Artifact\u{200B}\x1b".to_owned(),
        rarity: CardRarity::Uncommon,
        set_code: "EFX".to_owned(),
        collector_number: "001".to_owned(),
        oracle_text: "{T}: Add {C}{C}.".to_owned(),
        flavor_text: None,
        power_toughness: None,
        planeswalker: None,
        saga_chapters: vec![],
        keywords: vec![],
        counters: vec![],
        tapped: false,
        summoning_sick: false,
        playable_aura: PlayableAura::None,
        foil_sheen: false,
        token_cluster_count: 0,
        attachment_stack_count: 0,
        art_seed: 7,
        target_tag: None,
        seat_color: None,
        copy_count: 1,
        legality: DecklistLegality::Legal,
    };

    let scene = compose_card_layout(&model, CardRenderLod::FullInspect);
    assert!(scene.all_rects_in_bounds());
    assert!(scene.primary_slot_overlaps().is_empty());

    let svg = render_card_svg_from_scene(&model, &scene);
    assert!(svg.contains("<title>SolRing &lt;Test&gt;</title>"));
    assert!(!svg.contains('\u{202E}'));
    assert!(!svg.contains('\u{200B}'));
    assert!(!svg.contains('\x07'));
    assert!(!svg.contains('\x1b'));
}
