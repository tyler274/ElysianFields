//! Headless Bevy UI regression tests for G94.1:
//! responsive `1280px` / `1318px` live tabletop HUD fit, dynamic hand fanning
//! for 7-10+ cards, top-bar `Concede` non-clipping, and Lobby Rule-0 section labels.

use std::collections::BTreeMap;

use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::query::With;
use bevy::text::{FontSize, TextFont};
use bevy::ui::widget::Text;
use bevy::ui::{JustifyContent, Node, Overflow, Val, ZIndex};
use ef_arena_bevy_gui::ui::{
    BOTTOM_BAR_CHROME_PX, BOTTOM_LEFT_DOCK_MAX_WIDTH_PX, BottomHandRowMarker, BottomHudBarMarker,
    BottomLeftDockMarker, BottomRightDockMarker, HandCardManaBadgeMarker, TOP_BAR_CHROME_PX,
    TopHudBarMarker, TopOpponentsStripMarker, TopToolbarMarker, hand_card_layout,
    hand_row_total_width_px,
};
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource, DEFAULT_POD_SEED,
    build_headless_arena_app,
};
use ef_arena_gui_state::{
    ArenaScreen, ArenaUiInput, CardKindFlag, CardZone, GuiCardView, LegalityStatus,
};

const CHAR_WIDTH_RATIO: f32 = 0.60;
const RIGHT_PHASE_STOP_PILL_CHROME_PX: f32 = 9.0; // 2 * 3.5px pad + 2 * 1.0px border
const RIGHT_PHASE_STOP_GAP_PX: f32 = 2.0;
const RIGHT_PHASE_STOP_FONT_PX: f32 = 8.0;
const RIGHT_PHASE_STOPS_CHARS: usize = 25; // UPK+DRW+M1+CMB+ATK+BLK+DMG+M2+END
const RIGHT_PHASE_STOPS_COUNT: usize = 9;
const RIGHT_DOCK_ESTIMATED_PX: f32 =
    (RIGHT_PHASE_STOPS_CHARS as f32 * RIGHT_PHASE_STOP_FONT_PX * CHAR_WIDTH_RATIO)
        + (RIGHT_PHASE_STOPS_COUNT as f32 * RIGHT_PHASE_STOP_PILL_CHROME_PX)
        + ((RIGHT_PHASE_STOPS_COUNT - 1) as f32 * RIGHT_PHASE_STOP_GAP_PX);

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

fn make_hand(count: usize) -> Vec<GuiCardView> {
    let mut cards = Vec::with_capacity(count);
    for idx in 0..count {
        let id = 100 + idx as u64;
        let card = match idx {
            0 => make_card(
                id,
                "Conductors Honor Guard",
                "{2}{U}",
                "Creature - Soldier",
                "U",
                CardKindFlag::Standard,
                LegalityStatus::Playable,
                Some((2, 5)),
            ),
            1 => make_card(
                id,
                "Starlight Navigator",
                "{3}{W}{U}",
                "Creature - Wizard",
                "WU",
                CardKindFlag::Standard,
                LegalityStatus::NotPlayable,
                Some((3, 4)),
            ),
            2 => make_card(
                id,
                "Comet Volley",
                "{2}{W}",
                "Instant",
                "W",
                CardKindFlag::Standard,
                LegalityStatus::PlayableWithMana,
                None,
            ),
            3 => make_card(
                id,
                "Emergency Warp",
                "{2}{U}",
                "Instant",
                "U",
                CardKindFlag::Standard,
                LegalityStatus::PlayableWithMana,
                None,
            ),
            _ if idx % 2 == 0 => make_card(
                id,
                "Island",
                "",
                "Basic Land - Island",
                "U",
                CardKindFlag::Land,
                LegalityStatus::Playable,
                None,
            ),
            _ => make_card(
                id,
                "Plains",
                "",
                "Basic Land - Plains",
                "W",
                CardKindFlag::Land,
                LegalityStatus::Playable,
                None,
            ),
        };
        cards.push(card);
    }
    cards
}

fn spawn_tabletop_with_hand(hand_len: usize) -> bevy::ecs::world::World {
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
        .expect("live tabletop snapshot");
    table.local_player.hand = make_hand(hand_len);
    for (i, opp) in table.opponents.iter_mut().enumerate() {
        opp.player_name = match i {
            0 => "Dan Heng".to_owned(),
            1 => "March 7th".to_owned(),
            _ => "Welt Yang".to_owned(),
        };
        opp.commander_damage_taken.insert(0, 7);
    }
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.queue_input(ArenaUiInput::ApplyTableSnapshot(Box::new(table)));
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();
    std::mem::take(app.world_mut())
}

fn collect_subtree_texts(world: &bevy::ecs::world::World, root: Entity) -> Vec<String> {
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

fn estimate_label_width(world: &bevy::ecs::world::World, entity: Entity) -> f32 {
    let (Some(txt), Some(font)) = (world.get::<Text>(entity), world.get::<TextFont>(entity)) else {
        return 0.0;
    };
    let FontSize::Px(px) = font.font_size else {
        return 0.0;
    };
    txt.0.len() as f32 * px * CHAR_WIDTH_RATIO
}

fn px_val(val: Val) -> f32 {
    match val {
        Val::Px(v) => v,
        _ => 0.0,
    }
}

fn estimate_pill_width(world: &bevy::ecs::world::World, entity: Entity) -> f32 {
    let node = world.get::<Node>(entity).expect("pill Node");
    let pad_x = px_val(node.padding.left) + px_val(node.padding.right);
    let border_x = px_val(node.border.left) + px_val(node.border.right);
    let label_w = world
        .get::<Children>(entity)
        .into_iter()
        .flat_map(|c| c.iter())
        .map(|&ch| estimate_label_width(world, ch))
        .sum::<f32>();
    pad_x + border_x + label_w
}

#[test]
fn bottom_bar_budget_fits_1280px_and_1318px_for_7_through_12_cards() {
    for hand_len in 0..=12 {
        let layout = hand_card_layout(hand_len);
        let row_w = hand_row_total_width_px(hand_len);
        let total_w =
            BOTTOM_BAR_CHROME_PX + BOTTOM_LEFT_DOCK_MAX_WIDTH_PX + row_w + RIGHT_DOCK_ESTIMATED_PX;
        assert!(
            total_w <= 1280.0,
            "hand_len={hand_len}: bottom bar {total_w:.1}px exceeds 1280px (row={row_w:.1}px, right={RIGHT_DOCK_ESTIMATED_PX:.1}px)"
        );
        assert!(total_w <= 1318.0);

        if hand_len <= 6 {
            assert_eq!(layout.card_width_px, 122.0);
            assert!(layout.card_gap_px >= 0.0);
        } else {
            assert!(
                layout.card_gap_px < 0.0,
                "hand_len={hand_len} must use negative MTG Arena overlap fanning"
            );
            // Check visible non-overlapped slice keeps both "Honor Guard" and horizontal [3][W][U] crisp.
            let visible_w = layout.card_width_px + layout.card_gap_px;
            let chrome_px = 15.0; // outer border/pad + header border/pad
            let inner_w = visible_w - chrome_px;
            let honor_guard_w =
                "Honor Guard".len() as f32 * layout.title_font_px * CHAR_WIDTH_RATIO;
            let mana_3_pips_w =
                3.0 * (3.0 * layout.mana_font_px * CHAR_WIDTH_RATIO + 2.0 + 2.0) + 2.0;
            assert!(
                honor_guard_w <= inner_w,
                "hand_len={hand_len}: 'Honor Guard' ({honor_guard_w:.1}px) clipped inside visible inner width {inner_w:.1}px"
            );
            assert!(
                mana_3_pips_w <= inner_w,
                "hand_len={hand_len}: [3][W][U] ({mana_3_pips_w:.1}px) clipped inside visible inner width {inner_w:.1}px"
            );
        }
    }
}

#[test]
fn live_bottom_bar_8_and_10_cards_fan_cleanly_within_1280px_and_pure_ascii() {
    for hand_len in [8_usize, 10_usize] {
        let mut world = spawn_tabletop_with_hand(hand_len);
        let expected_layout = hand_card_layout(hand_len);

        let (bottom_entity, bottom_node) = world
            .query_filtered::<(Entity, &Node), With<BottomHudBarMarker>>()
            .single(&world)
            .expect("BottomHudBarMarker");
        assert_eq!(bottom_node.overflow.x, Overflow::clip().x);

        let bottom_texts = collect_subtree_texts(&world, bottom_entity);
        for t in &bottom_texts {
            assert!(t.is_ascii(), "non-ASCII text in bottom HUD bar: {t:?}");
        }

        let left_node = world
            .query_filtered::<&Node, With<BottomLeftDockMarker>>()
            .single(&world)
            .expect("BottomLeftDockMarker");
        let left_w = px_val(left_node.max_width);
        assert!(
            (225.0..=245.0).contains(&left_w),
            "left dock max_width {left_w}px should stay slim (~225-245px)"
        );

        let (hand_row_entity, hand_row_node) = world
            .query_filtered::<(Entity, &Node), With<BottomHandRowMarker>>()
            .single(&world)
            .expect("BottomHandRowMarker");
        assert_eq!(hand_row_node.flex_basis, Val::Px(0.0));
        assert_eq!(hand_row_node.min_width, Val::Px(0.0));
        assert_eq!(hand_row_node.flex_shrink, 1.0);
        assert_eq!(hand_row_node.flex_grow, 1.0);

        let hand_children: Vec<Entity> = world
            .get::<Children>(hand_row_entity)
            .expect("hand row children")
            .iter()
            .copied()
            .collect();
        assert_eq!(hand_children.len(), hand_len);

        let mut total_hand_w = 0.0_f32;
        for (idx, &card_entity) in hand_children.iter().enumerate() {
            let card_node = world.get::<Node>(card_entity).expect("card Node");
            let z = world.get::<ZIndex>(card_entity).expect("card ZIndex").0;
            assert_eq!(card_node.min_width, Val::Px(0.0));
            assert_eq!(card_node.flex_shrink, 1.0);
            assert_eq!(card_node.width, Val::Px(expected_layout.card_width_px));
            let ml = px_val(card_node.margin.left);
            if idx == 0 {
                assert_eq!(ml, 0.0);
            } else {
                assert_eq!(ml, expected_layout.card_gap_px);
            }
            assert_eq!(z, idx as i32);
            total_hand_w += px_val(card_node.width) + ml;
        }

        // Verify mana-badge strips left-align when fanning so overlapping cards never obscure pips.
        let mana_badges: Vec<Entity> = world
            .query_filtered::<Entity, With<HandCardManaBadgeMarker>>()
            .iter(&world)
            .collect();
        assert!(!mana_badges.is_empty());
        for badge_entity in mana_badges {
            let strip_entity = world
                .get::<bevy::ecs::hierarchy::ChildOf>(badge_entity)
                .expect("badge ChildOf strip")
                .parent();
            let strip_holder = world
                .get::<bevy::ecs::hierarchy::ChildOf>(strip_entity)
                .expect("strip ChildOf holder")
                .parent();
            let holder_node = world.get::<Node>(strip_holder).expect("strip holder Node");
            assert_eq!(holder_node.justify_content, JustifyContent::FlexStart);
        }

        // Measure right dock directly from the spawned UPK..END row and PrimaryAction button.
        let right_entity = world
            .query_filtered::<Entity, With<BottomRightDockMarker>>()
            .single(&world)
            .expect("BottomRightDockMarker");
        let right_children: Vec<Entity> = world
            .get::<Children>(right_entity)
            .expect("right dock children")
            .iter()
            .copied()
            .collect();
        assert_eq!(right_children.len(), 2);
        let stops_row = right_children[0];
        let stops_node = world.get::<Node>(stops_row).expect("stops row Node");
        let stop_pills: Vec<Entity> = world
            .get::<Children>(stops_row)
            .expect("stop pills")
            .iter()
            .copied()
            .collect();
        assert_eq!(stop_pills.len(), 9);
        let stops_w = stop_pills
            .iter()
            .map(|&p| estimate_pill_width(&world, p))
            .sum::<f32>()
            + (stop_pills.len() - 1) as f32 * px_val(stops_node.column_gap);

        let primary_btn = right_children[1];
        let primary_node = world.get::<Node>(primary_btn).expect("primary button Node");
        let primary_w =
            estimate_pill_width(&world, primary_btn).max(px_val(primary_node.min_width));
        let right_w = stops_w.max(primary_w);

        let total_w = BOTTOM_BAR_CHROME_PX + left_w + total_hand_w + right_w;
        assert!(
            total_w <= 1280.0,
            "live {hand_len}-card bottom bar ({total_w:.1}px = {BOTTOM_BAR_CHROME_PX}+{left_w:.1}+{total_hand_w:.1}+{right_w:.1}) exceeds 1280px"
        );
        assert!(total_w <= 1318.0);
    }
}

#[test]
fn live_top_bar_fits_1280px_with_concede_visible_and_pure_ascii() {
    let mut world = spawn_tabletop_with_hand(8);

    let (top_entity, top_node) = world
        .query_filtered::<(Entity, &Node), With<TopHudBarMarker>>()
        .single(&world)
        .expect("TopHudBarMarker");
    assert_eq!(top_node.overflow.x, Overflow::clip().x);

    let top_texts = collect_subtree_texts(&world, top_entity);
    for t in &top_texts {
        assert!(t.is_ascii(), "non-ASCII text in top HUD bar: {t:?}");
    }
    assert!(top_texts.iter().any(|t| t == "Concede"));
    assert!(top_texts.iter().any(|t| t.contains("Cmd:7")));

    let (opps_entity, opps_node) = world
        .query_filtered::<(Entity, &Node), With<TopOpponentsStripMarker>>()
        .single(&world)
        .expect("TopOpponentsStripMarker");
    assert_eq!(opps_node.flex_shrink, 1.0);
    assert_eq!(opps_node.min_width, Val::Px(0.0));

    let med_entities: Vec<Entity> = world
        .get::<Children>(opps_entity)
        .expect("opponent medallions")
        .iter()
        .copied()
        .collect();
    assert_eq!(med_entities.len(), 3);
    let mut opps_w = (med_entities.len() - 1) as f32 * px_val(opps_node.column_gap);
    for &med in &med_entities {
        let med_node = world.get::<Node>(med).expect("medallion Node");
        let med_ch: Vec<Entity> = world
            .get::<Children>(med)
            .expect("medallion children")
            .iter()
            .copied()
            .collect();
        let orb_w = px_val(world.get::<Node>(med_ch[0]).expect("orb Node").width);
        let info_w = world
            .get::<Children>(med_ch[1])
            .expect("info labels")
            .iter()
            .map(|&l| estimate_label_width(&world, l))
            .fold(0.0_f32, f32::max);
        opps_w += px_val(med_node.padding.left)
            + px_val(med_node.padding.right)
            + px_val(med_node.border.left)
            + px_val(med_node.border.right)
            + px_val(med_node.column_gap)
            + orb_w
            + info_w;
    }

    let (toolbar_entity, toolbar_node) = world
        .query_filtered::<(Entity, &Node), With<TopToolbarMarker>>()
        .single(&world)
        .expect("TopToolbarMarker");
    assert_eq!(toolbar_node.flex_shrink, 1.0);
    assert_eq!(toolbar_node.min_width, Val::Px(0.0));

    let toolbar_children: Vec<Entity> = world
        .get::<Children>(toolbar_entity)
        .expect("toolbar children")
        .iter()
        .copied()
        .collect();
    let mut saw_concede_action = false;
    let mut toolbar_w = (toolbar_children.len() - 1) as f32 * px_val(toolbar_node.column_gap);
    for &ch in &toolbar_children {
        if world.get::<ArenaButtonAction>(ch) == Some(&ArenaButtonAction::Concede) {
            saw_concede_action = true;
        }
        if world.get::<ArenaButtonAction>(ch).is_some() {
            toolbar_w += estimate_pill_width(&world, ch);
        } else {
            toolbar_w += estimate_label_width(&world, ch);
        }
    }
    assert!(saw_concede_action, "expected Concede button in top toolbar");

    let total_top_w = TOP_BAR_CHROME_PX + opps_w + toolbar_w;
    assert!(
        total_top_w <= 1280.0,
        "live top bar ({total_top_w:.1}px = {TOP_BAR_CHROME_PX}+{opps_w:.1}+{toolbar_w:.1}) exceeds 1280px"
    );
    assert!(total_top_w <= 1318.0);
}

#[test]
fn lobby_rule0_panel_renders_compact_ascii_section_labels() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: DEFAULT_POD_SEED,
    });
    app.update();
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::MultiplayerLobby;
        session.gui.lobby.host_seat = 0;
        session.gui.lobby.local_seat = 0;
        session.rule0_panel_open = true;
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let texts: Vec<String> = app
        .world_mut()
        .query::<&Text>()
        .iter(app.world())
        .map(|t| t.0.clone())
        .collect();
    for expected in [
        "Format Preset",
        "Rules",
        "Deck / Life / MV",
        "Card Overrides",
    ] {
        assert!(expected.is_ascii());
        assert!(
            texts.iter().any(|t| t == expected),
            "expected Rule-0 section label {expected:?} in lobby UI"
        );
    }
}
