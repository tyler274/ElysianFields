//! Unit & headless Bevy UI tests for G93.4 London Mulligan MTG Arena frames
//! and hand-card title non-clipping geometry.

use std::collections::BTreeMap;

use bevy::color::Color;
use bevy::ecs::hierarchy::Children;
use bevy::ui::widget::Text;
use bevy::ui::{BackgroundColor, BorderColor, Node, Val};
use ef_arena_bevy_gui::ui::{
    HandCardArtWindow, HandCardFrameKind, HandCardManaBadgeMarker, MulliganCardSelectionState,
    hand_card_frame_kind, hand_card_frame_palette, mulligan_card_frame_palette,
    mulligan_card_selection_state, parse_ascii_mana_badges,
};
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource, DEFAULT_POD_SEED,
    build_headless_arena_app,
};
use ef_arena_gui_state::{
    ArenaScreen, ArenaUiInput, CardKindFlag, CardZone, GuiCardView, LegalityStatus, MulliganView,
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

fn srgb_dist(a: Color, b: Color) -> f32 {
    let a = a.to_srgba();
    let b = b.to_srgba();
    (a.red - b.red).abs() + (a.green - b.green).abs() + (a.blue - b.blue).abs()
}

fn collect_subtree_texts(
    world: &bevy::ecs::world::World,
    root: bevy::ecs::entity::Entity,
) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(cur) = stack.pop() {
        if let Some(txt) = world.get::<Text>(cur) {
            out.push(txt.0.clone());
        }
        if let Some(children) = world.get::<Children>(cur) {
            for ch in children.iter() {
                stack.push(*ch);
            }
        }
    }
    out
}

#[test]
fn mulligan_selection_state_and_palette_distinguish_keep_coach_and_bottom() {
    assert_eq!(
        mulligan_card_selection_state(false, false),
        MulliganCardSelectionState::Keep
    );
    assert_eq!(
        mulligan_card_selection_state(false, true),
        MulliganCardSelectionState::CoachBottom
    );
    assert_eq!(
        mulligan_card_selection_state(true, false),
        MulliganCardSelectionState::SelectedBottom
    );
    assert_eq!(
        mulligan_card_selection_state(true, true),
        MulliganCardSelectionState::SelectedBottom
    );

    let blue_creature = make_card(
        1,
        "Conductors Honor Guard",
        "{2}{U}",
        "Creature - Soldier",
        "U",
        CardKindFlag::Standard,
        LegalityStatus::NotPlayable,
        Some((2, 5)),
    );
    assert_eq!(
        hand_card_frame_kind(&blue_creature),
        HandCardFrameKind::Blue
    );

    let mut preview = blue_creature.clone();
    preview.legality = LegalityStatus::Playable;
    let base_playable = hand_card_frame_palette(&preview, false);

    let keep = mulligan_card_frame_palette(&blue_creature, MulliganCardSelectionState::Keep);
    let coach =
        mulligan_card_frame_palette(&blue_creature, MulliganCardSelectionState::CoachBottom);
    let bottom =
        mulligan_card_frame_palette(&blue_creature, MulliganCardSelectionState::SelectedBottom);

    // KEEP uses vivid color-identity pinline border rather than dimmed gray.
    assert!(srgb_dist(keep.outer_border, base_playable.pinline) < 1e-4);
    assert_eq!(keep.outer_border_px, 2.5);
    assert_eq!(coach.outer_border_px, 3.0);
    assert_eq!(bottom.outer_border_px, 3.5);
    assert!(srgb_dist(keep.outer_border, bottom.outer_border) > 0.5);
    assert!(srgb_dist(keep.outer_border, coach.outer_border) > 0.4);
    assert!(srgb_dist(coach.outer_border, bottom.outer_border) > 0.4);
    // Selected bottom cards dim their body/art slightly so KEEP cards pop.
    assert!(
        bottom.frame_body.to_srgba().blue < keep.frame_body.to_srgba().blue,
        "selected bottom card should dim relative to KEEP card"
    );

    // Color-identity borders differ cleanly across W/U/B/R/G/Colorless/Land.
    let white = make_card(
        2,
        "Comet Volley",
        "{2}{W}",
        "Instant",
        "W",
        CardKindFlag::Standard,
        LegalityStatus::NotPlayable,
        None,
    );
    let colorless = make_card(
        3,
        "Pom-Pom Ticket Punch",
        "{1}",
        "Artifact",
        "",
        CardKindFlag::Standard,
        LegalityStatus::NotPlayable,
        None,
    );
    let w_pal = mulligan_card_frame_palette(&white, MulliganCardSelectionState::Keep);
    let c_pal = mulligan_card_frame_palette(&colorless, MulliganCardSelectionState::Keep);
    assert!(srgb_dist(w_pal.outer_border, keep.outer_border) > 0.25);
    assert!(srgb_dist(c_pal.outer_border, keep.outer_border) > 0.15);
}

#[test]
fn mulligan_modal_renders_arena_frames_mana_badges_ascii_and_viewport_safe_sizes() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: DEFAULT_POD_SEED,
    });
    app.update();

    let opening_hand = vec![
        make_card(
            201,
            "Island",
            "",
            "Land",
            "U",
            CardKindFlag::Land,
            LegalityStatus::NotPlayable,
            None,
        ),
        make_card(
            202,
            "Island",
            "",
            "Land",
            "U",
            CardKindFlag::Land,
            LegalityStatus::NotPlayable,
            None,
        ),
        make_card(
            203,
            "Plains",
            "",
            "Land",
            "W",
            CardKindFlag::Land,
            LegalityStatus::NotPlayable,
            None,
        ),
        make_card(
            204,
            "Conductors Honor Guard",
            "{2}{U}",
            "Creature",
            "U",
            CardKindFlag::Standard,
            LegalityStatus::NotPlayable,
            Some((2, 5)),
        ),
        make_card(
            205,
            "Pom-Pom Ticket Punch",
            "{1}",
            "Artifact",
            "",
            CardKindFlag::Standard,
            LegalityStatus::NotPlayable,
            None,
        ),
        make_card(
            206,
            "Island",
            "",
            "Land",
            "U",
            CardKindFlag::Land,
            LegalityStatus::NotPlayable,
            None,
        ),
        make_card(
            207,
            "Emergency Warp",
            "{2}{U}",
            "Instant",
            "U",
            CardKindFlag::Standard,
            LegalityStatus::NotPlayable,
            None,
        ),
    ];

    let mull = MulliganView {
        hand: opening_hand,
        mulligan_count: 2,
        free_first_mulligan_available: false,
        bottom_required: 1,
        selected_bottom_ids: vec![205],
    };

    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.auto_step_bots = false;
        session.gui.screen = ArenaScreen::MulliganModal;
        session.gui.mulligan = mull;
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let art_windows: Vec<usize> = app
        .world_mut()
        .query_filtered::<&Children, bevy::ecs::query::With<HandCardArtWindow>>()
        .iter(app.world())
        .map(|c| c.len())
        .collect();
    assert_eq!(
        art_windows.len(),
        7,
        "expected 7 MTG Arena art windows in London Mulligan modal"
    );
    for band_count in art_windows {
        assert_eq!(
            band_count, 4,
            "each mulligan card art window must render 4 stacked gradient bands"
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
    assert_eq!(badge_texts, vec!["[2]", "[U]", "[1]", "[2]", "[U]"]);

    let card_nodes: Vec<_> = app
        .world_mut()
        .query::<(
            bevy::ecs::entity::Entity,
            &ArenaButtonAction,
            &Node,
            &BackgroundColor,
            &BorderColor,
        )>()
        .iter(app.world())
        .filter_map(|(entity, action, node, bg, bc)| match action {
            ArenaButtonAction::ToggleMulliganBottom(id) => {
                Some((entity, *id, node.clone(), bg.0, *bc))
            }
            _ => None,
        })
        .collect();
    assert_eq!(card_nodes.len(), 7);

    let mut total_card_width = 0.0_f32;
    let mut saw_keep_badge = false;
    let mut saw_bottom_badge = false;
    let mut saw_pt = false;
    let mut keep_border = None;
    let mut bottom_border = None;

    for (entity, id, node, _bg, bc) in &card_nodes {
        assert_eq!(node.min_width, Val::Px(0.0));
        assert_eq!(node.flex_shrink, 1.0);
        if let Val::Px(w) = node.width {
            total_card_width += w;
        }
        if let Val::Px(h) = node.height {
            assert!(h <= 220.0, "mulligan card height {h} must fit 1280x720");
        }
        let texts = collect_subtree_texts(app.world(), *entity);
        for t in &texts {
            assert!(t.is_ascii(), "non-ASCII glyph in mulligan card: {t:?}");
        }
        if *id == 204 {
            assert!(texts.iter().any(|t| t == "Conductors Honor Guard"));
            assert!(texts.iter().any(|t| t == "Creature"));
            assert!(texts.iter().any(|t| t == "CAST"));
            assert!(texts.iter().any(|t| t == "2/5"));
            saw_pt = true;
            keep_border = Some((bc.top, node.border.top));
        }
        if *id == 205 {
            assert!(texts.iter().any(|t| t == "BOTTOM"));
            saw_bottom_badge = true;
            bottom_border = Some((bc.top, node.border.top));
        } else if texts.iter().any(|t| t == "KEEP") {
            saw_keep_badge = true;
        }
    }

    assert!(saw_keep_badge, "expected KEEP badge on non-bottomed cards");
    assert!(saw_bottom_badge, "expected BOTTOM badge on card 205");
    assert!(saw_pt, "expected 2/5 P/T badge on Conductors Honor Guard");

    let (keep_color, keep_thick) = keep_border.expect("keep card border");
    let (bottom_color, bottom_thick) = bottom_border.expect("bottom card border");
    assert!(
        srgb_dist(keep_color, bottom_color) > 0.5,
        "KEEP and BOTTOM borders must contrast clearly"
    );
    assert_eq!(keep_thick, Val::Px(2.5));
    assert_eq!(bottom_thick, Val::Px(3.5));

    // 7 cards + 6 gaps (8px) + modal padding/border (44px) must fit in one row at 1280x720.
    let row_total_px = total_card_width + 6.0 * 8.0 + 44.0;
    assert!(
        row_total_px <= 1280.0,
        "7 mulligan cards ({row_total_px}px) must fit within 1280px viewport width"
    );
}

#[test]
fn hand_card_geometry_prevents_conductors_honor_guard_title_clipping() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: DEFAULT_POD_SEED,
    });
    app.update();
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.auto_step_bots = false;
        session.queue_input(ArenaUiInput::ClickPlaySoloVsBots);
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.queue_input(ArenaUiInput::ClickKeepHand);
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let mut table = app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .table
        .clone()
        .expect("live tabletop view");
    let guard = make_card(
        103,
        "Conductors Honor Guard",
        "{2}{U}",
        "Creature - Soldier",
        "U",
        CardKindFlag::Standard,
        LegalityStatus::NotPlayable,
        Some((2, 5)),
    );
    let badges = parse_ascii_mana_badges(&guard.mana_cost);
    assert_eq!(badges.len(), 2);

    table.local_player.hand = vec![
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
        guard,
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
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.queue_input(ArenaUiInput::ApplyTableSnapshot(Box::new(table)));
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let guard_card = app
        .world_mut()
        .query::<(bevy::ecs::entity::Entity, &ArenaButtonAction, &Node)>()
        .iter(app.world())
        .find_map(|(entity, action, node)| match action {
            ArenaButtonAction::ClickHandCard { card_id: 103, .. } => Some((entity, node.clone())),
            _ => None,
        })
        .expect("Conductors Honor Guard hand card node");

    let (guard_entity, guard_node) = guard_card;
    let Val::Px(card_w) = guard_node.width else {
        panic!("expected fixed preferred pixel width on hand card");
    };
    assert!(
        (116.0..=128.0).contains(&card_w),
        "hand card width {card_w} should be widened to 116-128px to prevent title clipping"
    );
    assert_eq!(guard_node.min_width, Val::Px(0.0));
    assert_eq!(guard_node.flex_shrink, 1.0);
    if let Val::Px(h) = guard_node.height {
        assert!(h <= 118.0);
    }

    // Locate the full title text node and verify FiraMono width fits inside the title box beside `[2][U]`.
    let title_font_px = app
        .world()
        .get::<Children>(guard_entity)
        .into_iter()
        .flat_map(|c| c.iter())
        .flat_map(|child| {
            let mut found = Vec::new();
            let mut stack = vec![*child];
            while let Some(cur) = stack.pop() {
                if let (Some(txt), Some(font)) = (
                    app.world().get::<Text>(cur),
                    app.world().get::<bevy::text::TextFont>(cur),
                ) && txt.0 == "Conductors Honor Guard"
                    && let bevy::text::FontSize::Px(px) = font.font_size
                {
                    found.push(px);
                }
                if let Some(ch) = app.world().get::<Children>(cur) {
                    stack.extend(ch.iter().copied());
                }
            }
            found
        })
        .next()
        .expect("Conductors Honor Guard title Text node");

    // Verify the parent hand-row wrapper pins flex_basis: 0px, min_width: 0px, flex_shrink: 1.0
    // so 8 cards in hand never push M2/END/Pass Priority off-screen at 1280px or 1318px.
    let hand_row_entity = app
        .world()
        .get::<bevy::ecs::hierarchy::ChildOf>(guard_entity)
        .expect("hand card ChildOf hand row")
        .parent();
    let hand_row_node = app
        .world()
        .get::<Node>(hand_row_entity)
        .expect("hand row Node");
    assert_eq!(hand_row_node.flex_basis, Val::Px(0.0));
    assert_eq!(hand_row_node.min_width, Val::Px(0.0));
    assert_eq!(hand_row_node.flex_shrink, 1.0);
    assert_eq!(hand_row_node.flex_grow, 1.0);

    // Budget check: because mana badges sit on a slim horizontal sub-row under the title,
    // the card title owns the full inner header width (`card_w - 15px`) at 6-card AND 8-card widths
    // across 1280px, 1318px, 1440px, and 1920px viewports.
    let longest_word_px = "Honor Guard".len() as f32 * title_font_px * 0.60;
    let mana_strip_3_pips_px = 3.0 * (3.0 * 6.5 * 0.60 + 2.0 + 2.0) + 2.0; // ~49.1px for [3][W][U]
    let chrome_px = 5.0 + 4.0 + 2.0 + 4.0; // outer border/pad + hdr border/pad = 15px
    for (viewport_w, hand_count) in [
        (1280.0_f32, 6.0_f32),
        (1280.0, 8.0),
        (1318.0, 8.0),
        (1440.0, 8.0),
        (1920.0, 8.0),
    ] {
        let avail_hand_w = viewport_w - 272.0 - 270.0 - 44.0;
        let effective_w = ((avail_hand_w - (hand_count - 1.0) * 3.0) / hand_count).min(card_w);
        let name_box_w = effective_w - chrome_px;
        assert!(
            longest_word_px <= name_box_w,
            "at {viewport_w}px with {hand_count} cards, effective width {effective_w:.1}px leaves {name_box_w:.1}px < {longest_word_px:.1}px for 'Honor Guard'"
        );
        assert!(
            mana_strip_3_pips_px <= name_box_w,
            "at {viewport_w}px with {hand_count} cards, horizontal [3][W][U] strip ({mana_strip_3_pips_px:.1}px) must fit inside {name_box_w:.1}px without vertical wrapping"
        );
    }
}
