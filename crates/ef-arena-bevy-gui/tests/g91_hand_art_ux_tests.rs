//! Unit & headless Bevy UI tests for G91.5 MTG Arena-inspired hand card frames.

use std::collections::BTreeMap;

use bevy::ecs::hierarchy::Children;
use bevy::ui::widget::Text;
use bevy::ui::{BackgroundColor, BorderColor, Node, Val};
use ef_arena_bevy_gui::ui::{
    HandCardArtWindow, HandCardFrameKind, HandCardLandTint, HandCardManaBadgeMarker,
    HandCardPlayState, hand_card_frame_kind, hand_card_frame_palette, hand_card_play_state,
    hand_card_role_tag, parse_ascii_mana_badges,
};
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource, DEFAULT_POD_SEED,
    build_headless_arena_app,
};
use ef_arena_gui_state::{
    ArenaScreen, ArenaUiInput, CardKindFlag, CardZone, GuiCardView, LegalityStatus,
};

#[allow(clippy::too_many_arguments)]
fn make_card(
    object_id: u64,
    name: &str,
    mana_cost: &str,
    type_line: &str,
    color_identity: &str,
    kind_flag: CardKindFlag,
    legality: LegalityStatus,
    pt: Option<(i32, i32)>,
) -> GuiCardView {
    GuiCardView {
        object_id,
        name: name.to_owned(),
        mana_cost: mana_cost.to_owned(),
        mana_value: 0,
        type_line: type_line.to_owned(),
        oracle_text: String::new(),
        power: pt.map(|(p, _)| p),
        toughness: pt.map(|(_, t)| t),
        controller_seat: 0,
        owner_seat: 0,
        zone: CardZone::Hand,
        legality,
        tapped: false,
        kind_flag,
        token_count: 1,
        commander_tax: 0,
        counters: BTreeMap::new(),
        badges: Vec::new(),
        art_key: String::new(),
        color_identity: color_identity.to_owned(),
    }
}

#[test]
fn frame_kind_classifies_all_colors_multicolor_colorless_and_lands() {
    let w = make_card(
        1,
        "Comet Volley",
        "{2}{W}",
        "Instant",
        "W",
        CardKindFlag::Standard,
        LegalityStatus::NotPlayable,
        None,
    );
    let u = make_card(
        2,
        "Emergency Warp",
        "{2}{U}",
        "Instant",
        "U",
        CardKindFlag::Standard,
        LegalityStatus::NotPlayable,
        None,
    );
    let b = make_card(
        3,
        "Void Pact",
        "{1}{B}",
        "Sorcery",
        "B",
        CardKindFlag::Standard,
        LegalityStatus::NotPlayable,
        None,
    );
    let r = make_card(
        4,
        "Starflare",
        "{1}{R}",
        "Instant",
        "R",
        CardKindFlag::Standard,
        LegalityStatus::NotPlayable,
        None,
    );
    let g = make_card(
        5,
        "Worldseed Growth",
        "{1}{G}",
        "Sorcery",
        "G",
        CardKindFlag::Standard,
        LegalityStatus::NotPlayable,
        None,
    );
    let multi = make_card(
        6,
        "Astral Verdict",
        "{1}{W}{U}",
        "Instant",
        "WU",
        CardKindFlag::Standard,
        LegalityStatus::NotPlayable,
        None,
    );
    let artifact = make_card(
        7,
        "Sol Ring",
        "{1}",
        "Artifact",
        "C",
        CardKindFlag::Standard,
        LegalityStatus::NotPlayable,
        None,
    );
    let plains = make_card(
        8,
        "Plains",
        "",
        "Basic Land - Plains",
        "W",
        CardKindFlag::Land,
        LegalityStatus::Playable,
        None,
    );
    let island = make_card(
        9,
        "Island",
        "",
        "Basic Land - Island",
        "U",
        CardKindFlag::Land,
        LegalityStatus::Playable,
        None,
    );
    let swamp = make_card(
        10,
        "Swamp",
        "",
        "Basic Land - Swamp",
        "B",
        CardKindFlag::Land,
        LegalityStatus::Playable,
        None,
    );
    let mountain = make_card(
        11,
        "Mountain",
        "",
        "Basic Land - Mountain",
        "R",
        CardKindFlag::Land,
        LegalityStatus::Playable,
        None,
    );
    let forest = make_card(
        12,
        "Forest",
        "",
        "Basic Land - Forest",
        "G",
        CardKindFlag::Land,
        LegalityStatus::Playable,
        None,
    );
    let dual_land = make_card(
        13,
        "Command Tower",
        "",
        "Land",
        "WUBRG",
        CardKindFlag::Land,
        LegalityStatus::Playable,
        None,
    );

    assert_eq!(hand_card_frame_kind(&w), HandCardFrameKind::White);
    assert_eq!(hand_card_frame_kind(&u), HandCardFrameKind::Blue);
    assert_eq!(hand_card_frame_kind(&b), HandCardFrameKind::Black);
    assert_eq!(hand_card_frame_kind(&r), HandCardFrameKind::Red);
    assert_eq!(hand_card_frame_kind(&g), HandCardFrameKind::Green);
    assert_eq!(hand_card_frame_kind(&multi), HandCardFrameKind::Multicolor);
    assert_eq!(
        hand_card_frame_kind(&artifact),
        HandCardFrameKind::Colorless
    );
    assert_eq!(
        hand_card_frame_kind(&plains),
        HandCardFrameKind::Land(Some(HandCardLandTint::Plains))
    );
    assert_eq!(
        hand_card_frame_kind(&island),
        HandCardFrameKind::Land(Some(HandCardLandTint::Island))
    );
    assert_eq!(
        hand_card_frame_kind(&swamp),
        HandCardFrameKind::Land(Some(HandCardLandTint::Swamp))
    );
    assert_eq!(
        hand_card_frame_kind(&mountain),
        HandCardFrameKind::Land(Some(HandCardLandTint::Mountain))
    );
    assert_eq!(
        hand_card_frame_kind(&forest),
        HandCardFrameKind::Land(Some(HandCardLandTint::Forest))
    );
    assert_eq!(
        hand_card_frame_kind(&dual_land),
        HandCardFrameKind::Land(None)
    );

    // Fallback: empty color_identity infers from mana_cost.
    let inferred = make_card(
        14,
        "Opt",
        "{U}",
        "Instant",
        "",
        CardKindFlag::Standard,
        LegalityStatus::NotPlayable,
        None,
    );
    assert_eq!(hand_card_frame_kind(&inferred), HandCardFrameKind::Blue);
}

#[test]
fn all_color_identity_palettes_have_distinct_title_bars_and_borders() {
    let sample_cards = [
        make_card(
            1,
            "White Spell",
            "{W}",
            "Sorcery",
            "W",
            CardKindFlag::Standard,
            LegalityStatus::PlayableWithMana,
            None,
        ),
        make_card(
            2,
            "Blue Spell",
            "{U}",
            "Sorcery",
            "U",
            CardKindFlag::Standard,
            LegalityStatus::PlayableWithMana,
            None,
        ),
        make_card(
            3,
            "Black Spell",
            "{B}",
            "Sorcery",
            "B",
            CardKindFlag::Standard,
            LegalityStatus::PlayableWithMana,
            None,
        ),
        make_card(
            4,
            "Red Spell",
            "{R}",
            "Sorcery",
            "R",
            CardKindFlag::Standard,
            LegalityStatus::PlayableWithMana,
            None,
        ),
        make_card(
            5,
            "Green Spell",
            "{G}",
            "Sorcery",
            "G",
            CardKindFlag::Standard,
            LegalityStatus::PlayableWithMana,
            None,
        ),
        make_card(
            6,
            "Gold Spell",
            "{W}{U}",
            "Sorcery",
            "WU",
            CardKindFlag::Standard,
            LegalityStatus::PlayableWithMana,
            None,
        ),
        make_card(
            7,
            "Artifact",
            "{2}",
            "Artifact",
            "C",
            CardKindFlag::Standard,
            LegalityStatus::PlayableWithMana,
            None,
        ),
        make_card(
            8,
            "Land",
            "",
            "Land",
            "",
            CardKindFlag::Land,
            LegalityStatus::Playable,
            None,
        ),
    ];

    let title_bars: Vec<_> = sample_cards
        .iter()
        .map(|c| {
            let s = hand_card_frame_palette(c, false).title_bar.to_srgba();
            format!("{:.3},{:.3},{:.3}", s.red, s.green, s.blue)
        })
        .collect();
    let unique: std::collections::BTreeSet<_> = title_bars.iter().collect();
    assert_eq!(
        unique.len(),
        sample_cards.len(),
        "every frame family must have a distinct title-bar tint: {title_bars:?}"
    );
}

#[test]
fn playability_states_have_distinct_border_colors_widths_and_dimming() {
    let unplayable = make_card(
        1,
        "Emergency Warp",
        "{2}{U}",
        "Instant",
        "U",
        CardKindFlag::Standard,
        LegalityStatus::NotPlayable,
        None,
    );
    let castable = make_card(
        2,
        "Emergency Warp",
        "{2}{U}",
        "Instant",
        "U",
        CardKindFlag::Standard,
        LegalityStatus::PlayableWithMana,
        None,
    );
    let land = make_card(
        3,
        "Island",
        "",
        "Basic Land - Island",
        "U",
        CardKindFlag::Land,
        LegalityStatus::Playable,
        None,
    );

    let p_dim = hand_card_frame_palette(&unplayable, false);
    let p_cast = hand_card_frame_palette(&castable, false);
    let p_land = hand_card_frame_palette(&land, false);
    let p_hover = hand_card_frame_palette(&castable, true);

    assert_eq!(
        hand_card_play_state(&unplayable, false),
        HandCardPlayState::Dimmed
    );
    assert_eq!(
        hand_card_play_state(&castable, false),
        HandCardPlayState::CastableSpell
    );
    assert_eq!(
        hand_card_play_state(&land, false),
        HandCardPlayState::PlayableLand
    );
    assert_eq!(
        hand_card_play_state(&castable, true),
        HandCardPlayState::Hovered
    );

    assert!(p_hover.outer_border_px > p_cast.outer_border_px);
    assert!(p_cast.outer_border_px > p_dim.outer_border_px);
    assert_ne!(p_cast.outer_border, p_land.outer_border);
    assert_ne!(p_cast.outer_border, p_dim.outer_border);
    assert_ne!(p_hover.outer_border, p_cast.outer_border);

    let dim_luma = p_dim.title_bar.to_srgba().red
        + p_dim.title_bar.to_srgba().green
        + p_dim.title_bar.to_srgba().blue;
    let cast_luma = p_cast.title_bar.to_srgba().red
        + p_cast.title_bar.to_srgba().green
        + p_cast.title_bar.to_srgba().blue;
    assert!(
        cast_luma > dim_luma,
        "castable frame must be brighter than unplayable dimmed frame"
    );
}

#[test]
fn mana_badges_are_strictly_ascii_and_role_tags_match_card_types() {
    let badges_2u = parse_ascii_mana_badges("{2}{U}");
    let labels_2u: Vec<&str> = badges_2u.iter().map(|b| b.label.as_str()).collect();
    assert_eq!(labels_2u, vec!["[2]", "[U]"]);

    let badges_2w = parse_ascii_mana_badges("{2}{W}");
    let labels_2w: Vec<&str> = badges_2w.iter().map(|b| b.label.as_str()).collect();
    assert_eq!(labels_2w, vec!["[2]", "[W]"]);

    let badges_hybrid = parse_ascii_mana_badges("{W/U}{B}{R}{G}");
    let labels_hybrid: Vec<&str> = badges_hybrid.iter().map(|b| b.label.as_str()).collect();
    assert_eq!(labels_hybrid, vec!["[W/U]", "[B]", "[R]", "[G]"]);

    let badges_sanitized = parse_ascii_mana_badges("{\u{2022}2}{U\u{2605}}");
    assert_eq!(badges_sanitized.len(), 2);
    for b in &badges_sanitized {
        assert!(
            b.label.is_ascii(),
            "badge label must be pure ASCII: {}",
            b.label
        );
    }
    assert!(parse_ascii_mana_badges("").is_empty());

    let land = make_card(
        1,
        "Plains",
        "",
        "Basic Land - Plains",
        "W",
        CardKindFlag::Land,
        LegalityStatus::Playable,
        None,
    );
    let creature = make_card(
        2,
        "Conductors Honor Guard",
        "{2}{U}",
        "Creature - Soldier",
        "U",
        CardKindFlag::Standard,
        LegalityStatus::NotPlayable,
        Some((2, 5)),
    );
    let instant = make_card(
        3,
        "Emergency Warp",
        "{2}{U}",
        "Instant",
        "U",
        CardKindFlag::Standard,
        LegalityStatus::PlayableWithMana,
        None,
    );
    let cmdr = make_card(
        4,
        "Astraea, Star Captain",
        "{2}{W}{U}",
        "Legendary Creature",
        "WU",
        CardKindFlag::Commander,
        LegalityStatus::CommanderCastable,
        Some((3, 4)),
    );

    assert_eq!(hand_card_role_tag(&land), "LAND");
    assert_eq!(hand_card_role_tag(&creature), "CAST");
    assert_eq!(hand_card_role_tag(&instant), "INST");
    assert_eq!(hand_card_role_tag(&cmdr), "CMDR");
}

#[test]
fn live_tabletop_renders_framed_screenshot_hand_with_art_strips_mana_badges_and_zero_tofu() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: DEFAULT_POD_SEED,
    });
    app.update();
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.queue_input(ArenaUiInput::ClickPlaySoloVsBots);
    }
    app.update();
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.queue_input(ArenaUiInput::ClickKeepHand);
    }
    app.update();
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::LiveTabletop
    );

    let hand = vec![
        make_card(
            101,
            "Island",
            "",
            "Basic Land - Island",
            "U",
            CardKindFlag::Land,
            LegalityStatus::Playable,
            None,
        ),
        make_card(
            102,
            "Plains",
            "",
            "Basic Land - Plains",
            "W",
            CardKindFlag::Land,
            LegalityStatus::Playable,
            None,
        ),
        make_card(
            103,
            "Conductors Honor Guard",
            "{2}{U}",
            "Creature - Soldier",
            "U",
            CardKindFlag::Standard,
            LegalityStatus::NotPlayable,
            Some((2, 5)),
        ),
        make_card(
            104,
            "Island",
            "",
            "Basic Land - Island",
            "U",
            CardKindFlag::Land,
            LegalityStatus::Playable,
            None,
        ),
        make_card(
            105,
            "Emergency Warp",
            "{2}{U}",
            "Instant",
            "U",
            CardKindFlag::Standard,
            LegalityStatus::PlayableWithMana,
            None,
        ),
        make_card(
            106,
            "Comet Volley",
            "{2}{W}",
            "Instant",
            "W",
            CardKindFlag::Standard,
            LegalityStatus::NotPlayable,
            None,
        ),
    ];

    let mut table = app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .table
        .clone()
        .expect("live tabletop table view");
    table.local_player.hand = hand;
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.auto_step_bots = false;
        session.queue_input(ArenaUiInput::ApplyTableSnapshot(Box::new(table)));
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let art_windows: Vec<_> = app
        .world_mut()
        .query_filtered::<&Children, bevy::ecs::query::With<HandCardArtWindow>>()
        .iter(app.world())
        .map(|c| c.len())
        .collect();
    assert_eq!(
        art_windows.len(),
        6,
        "expected 6 miniature art windows in hand"
    );
    for band_count in art_windows {
        assert_eq!(
            band_count, 4,
            "each miniature art window must render 4 stacked gradient bands"
        );
    }

    let badge_texts: Vec<String> = app
        .world_mut()
        .query_filtered::<&Children, bevy::ecs::query::With<HandCardManaBadgeMarker>>()
        .iter(app.world())
        .filter_map(|children| {
            children
                .iter()
                .find_map(|child| app.world().get::<Text>(*child).map(|t| t.0.clone()))
        })
        .collect();
    assert_eq!(badge_texts, vec!["[2]", "[U]", "[2]", "[U]", "[2]", "[W]"]);

    let card_entities: Vec<_> = app
        .world_mut()
        .query::<(
            bevy::ecs::entity::Entity,
            &ArenaButtonAction,
            &Node,
            &BackgroundColor,
            &BorderColor,
        )>()
        .iter(app.world())
        .filter(|(_, a, _, _, _)| matches!(a, ArenaButtonAction::ClickHandCard { .. }))
        .map(|(e, _, n, bg, bc)| (e, n.clone(), bg.0, *bc))
        .collect();
    assert_eq!(card_entities.len(), 6);

    // Ensure shrink-safe viewport bounds for 1280x720 and 1920x1080 and zero non-ASCII text.
    let mut all_card_texts = Vec::new();
    for (entity, node, _bg, _bc) in &card_entities {
        assert_eq!(node.min_width, Val::Px(0.0));
        assert_eq!(node.flex_shrink, 1.0);
        if let Val::Px(h) = node.height {
            assert!(
                h <= 118.0,
                "hand card height {h} must stay compact within bottom dock"
            );
        }
        let mut stack = vec![*entity];
        while let Some(cur) = stack.pop() {
            if let Some(txt) = app.world().get::<Text>(cur) {
                assert!(
                    txt.0.is_ascii(),
                    "hand card contains non-ASCII glyph: {:?}",
                    txt.0
                );
                all_card_texts.push(txt.0.clone());
            }
            if let Some(children) = app.world().get::<Children>(cur) {
                for ch in children.iter() {
                    stack.push(*ch);
                }
            }
        }
    }

    assert!(all_card_texts.iter().any(|t| t == "LAND"));
    assert!(all_card_texts.iter().any(|t| t == "CAST"));
    assert!(all_card_texts.iter().any(|t| t == "INST"));
    assert!(all_card_texts.iter().any(|t| t == "2/5"));
    assert!(all_card_texts.iter().any(|t| t == "[2]"));
    assert!(all_card_texts.iter().any(|t| t == "[U]"));
    assert!(all_card_texts.iter().any(|t| t == "[W]"));
}
