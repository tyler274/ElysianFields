#![forbid(unsafe_code)]

//! Targeted regression tests for the G140 ef-card-renderer-core audit.

use ef_card_renderer_core::{
    CardFrameStyle, CardRarity, CardRenderLod, CardRenderModel, DecklistLegality, ManaColor,
    PlayableAura, PowerToughnessState, StatTint, build_tooltip_card_snapshot, compose_card_layout,
    render_card_svg_from_scene, showcase_card_renderer_core,
};

#[test]
fn effective_toughness_handles_extreme_marked_damage_without_wrapping() {
    let lethal = PowerToughnessState {
        base_power: 4,
        base_toughness: 4,
        current_power: 4,
        current_toughness: 4,
        damage_marked: u32::MAX,
    };
    assert!(lethal.effective_toughness() < 0);
    assert_eq!(lethal.toughness_tint(), StatTint::Lethal);

    let max_tough = PowerToughnessState {
        base_power: 1,
        base_toughness: i32::MAX,
        current_power: 1,
        current_toughness: i32::MAX,
        damage_marked: u32::MAX,
    };
    assert_eq!(max_tough.effective_toughness(), i32::MIN);
    assert_eq!(max_tough.toughness_tint(), StatTint::Lethal);

    let boundary = PowerToughnessState {
        base_power: 1,
        base_toughness: 10,
        current_power: 1,
        current_toughness: 10,
        damage_marked: (i32::MAX as u32) + 1,
    };
    assert!(boundary.effective_toughness() < 0);
    assert_eq!(boundary.toughness_tint(), StatTint::Lethal);
}

#[test]
fn showcase_and_svg_rendering_preserve_escapes_and_invariants() {
    let showcase = showcase_card_renderer_core();
    assert_eq!(showcase.lod_count, CardRenderLod::ALL.len());
    assert!(showcase.total_svg_bytes > 0);
    assert_ne!(showcase.combined_digest_fnv1a, 0);

    let model = CardRenderModel {
        title: "Test <script> & \"quotes\"".to_owned(),
        mana_cost: "{1}{W}{U}".to_owned(),
        color_identity: vec![ManaColor::White, ManaColor::Blue],
        frame_style: CardFrameStyle::MulticolorGold,
        hsr_path_accent: None,
        typeline: "Legendary Creature - Wizard".to_owned(),
        rarity: CardRarity::Rare,
        set_code: "EFX".to_owned(),
        collector_number: "100".to_owned(),
        oracle_text: "Flying. Draw a card.".to_owned(),
        flavor_text: None,
        power_toughness: Some(PowerToughnessState::base(2, 3)),
        planeswalker: None,
        saga_chapters: Vec::new(),
        keywords: vec!["Flying".to_owned()],
        counters: Vec::new(),
        tapped: false,
        summoning_sick: false,
        playable_aura: PlayableAura::None,
        foil_sheen: false,
        token_cluster_count: 1,
        attachment_stack_count: 0,
        art_seed: 7,
        target_tag: None,
        seat_color: None,
        copy_count: 1,
        legality: DecklistLegality::Legal,
    };
    let scene = compose_card_layout(&model, CardRenderLod::FullInspect);
    let svg = render_card_svg_from_scene(&model, &scene);
    assert!(!svg.contains("<script>"));
    assert!(svg.contains("&lt;script&gt;"));

    let snap = build_tooltip_card_snapshot(&model);
    assert!(snap.is_pure_ascii());
}
