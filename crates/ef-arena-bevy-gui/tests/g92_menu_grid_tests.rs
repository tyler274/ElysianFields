//! Integration tests for G92.2: Main Menu `HSR Expansion Packs` 4x2 grid layout,
//! aligned precon button baselines, subtle expansion-set badge tints, and pure ASCII safety.

use std::collections::BTreeSet;

use bevy::app::App;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ui::widget::Text;
use bevy::ui::{
    BackgroundColor, BorderColor, Display, FlexDirection, JustifyContent, Node, Pressed,
    RepeatedGridTrack, Val,
};
use ef_arena_bevy_gui::arena_polish::{
    ExpansionPreconCard, ExpansionPreconGrid, ExpansionSetBadge, expansion_set_badge_tint,
};
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, build_headless_arena_app, build_hsr_pack_catalog,
};

fn test_app() -> App {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: 0x0092_0002,
    });
    app.update();
    app.update();
    app
}

fn click_button(app: &mut App, predicate: impl Fn(&ArenaButtonAction) -> bool) -> bool {
    let entity = {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &ArenaButtonAction)>();
        q.iter(world)
            .find(|(_, action)| predicate(action))
            .map(|(entity, _)| entity)
    };
    let Some(entity) = entity else {
        return false;
    };
    app.world_mut().entity_mut(entity).insert(Pressed);
    app.update();
    app.update();
    true
}

fn collect_subtree_text(world: &bevy::ecs::world::World, root: Entity, out: &mut Vec<String>) {
    if let Some(text) = world.get::<Text>(root) {
        out.push(text.0.clone());
    }
    if let Some(children) = world.get::<Children>(root) {
        for child in children.iter() {
            collect_subtree_text(world, *child, out);
        }
    }
}

#[test]
fn g92_expansion_grid_is_balanced_4x2_with_space_between_cards() {
    let mut app = test_app();
    let world = app.world_mut();

    let mut grid_q = world.query::<(Entity, &ExpansionPreconGrid, &Node)>();
    let grids: Vec<_> = grid_q.iter(world).collect();
    assert_eq!(grids.len(), 1, "expected exactly one ExpansionPreconGrid");
    let (_, _, grid_node) = grids[0];
    assert_eq!(grid_node.display, Display::Grid);
    assert_eq!(grid_node.width, Val::Percent(100.0));
    assert_eq!(
        grid_node.grid_template_columns,
        vec![RepeatedGridTrack::flex(4, 1.0)],
        "precon grid must use a 4-column equal-width grid for a balanced 4x2 layout"
    );

    let mut card_q = world.query::<(Entity, &ExpansionPreconCard, &Node, &Children)>();
    let cards: Vec<_> = card_q.iter(world).collect();
    assert_eq!(cards.len(), 8, "all 8 HSR precons must be rendered");

    for (card_entity, card, node, children) in cards {
        assert_eq!(node.width, Val::Percent(100.0));
        assert_eq!(node.min_width, Val::Px(0.0));
        assert_eq!(node.flex_direction, FlexDirection::Column);
        assert_eq!(
            node.justify_content,
            JustifyContent::SpaceBetween,
            "card {} must pin its button to the bottom baseline via SpaceBetween",
            card.precon_id
        );
        assert_eq!(
            children.len(),
            2,
            "card {} must separate top info block from bottom action button",
            card.precon_id
        );
        let last_child = children.iter().last().expect("button child");
        assert!(
            matches!(
                world.get::<ArenaButtonAction>(*last_child),
                Some(ArenaButtonAction::PolishSelectExpansionPrecon(id)) if id == &card.precon_id
            ),
            "bottom child of card {} must be its select precon button",
            card.precon_id
        );

        let mut texts = Vec::new();
        collect_subtree_text(world, card_entity, &mut texts);
        assert!(
            !texts.is_empty(),
            "card {} must contain visible text",
            card.precon_id
        );
        for t in texts {
            assert!(
                t.is_ascii(),
                "card {} contains non-ASCII text that risks tofu glyphs: {t:?}",
                card.precon_id
            );
        }
    }
}

#[test]
fn g92_expansion_set_badges_have_distinct_subtle_tints_and_pure_ascii() {
    let expected_sets = ["HSS", "BLB", "XLF", "PNC", "AMP", "COS", "EFX"];
    let mut distinct_fg = BTreeSet::new();
    let mut distinct_bg = BTreeSet::new();
    let mut distinct_border = BTreeSet::new();

    for set_code in expected_sets {
        let (fg, bg, border) = expansion_set_badge_tint(set_code);
        distinct_fg.insert(format!("{fg:?}"));
        distinct_bg.insert(format!("{bg:?}"));
        distinct_border.insert(format!("{border:?}"));
    }
    assert_eq!(
        distinct_fg.len(),
        7,
        "each set badge must have a unique foreground tint"
    );
    assert_eq!(
        distinct_bg.len(),
        7,
        "each set badge must have a unique background tint"
    );
    assert_eq!(
        distinct_border.len(),
        7,
        "each set badge must have a unique border tint"
    );

    let mut app = test_app();
    let world = app.world_mut();
    let mut badge_q = world.query::<(Entity, &ExpansionSetBadge, &BackgroundColor, &BorderColor)>();
    let badges: Vec<_> = badge_q.iter(world).collect();
    assert_eq!(
        badges.len(),
        8,
        "each of the 8 precon cards must render its set badge pill"
    );

    for (entity, badge, bg, border) in badges {
        let (_expected_fg, expected_bg, expected_border) =
            expansion_set_badge_tint(&badge.set_code);
        assert_eq!(bg.0, expected_bg);
        assert_eq!(border.top, expected_border);
        let mut texts = Vec::new();
        collect_subtree_text(world, entity, &mut texts);
        assert_eq!(texts, vec![format!("[{}]", badge.set_code)]);
        assert!(texts[0].is_ascii());
    }
}

#[test]
fn g92_filtered_view_keeps_four_column_grid_and_pure_ascii_catalog() {
    let (_packs, precons) = build_hsr_pack_catalog();
    assert_eq!(precons.len(), 8);

    let mut app = test_app();
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PolishSelectPackFilter(Some("EFX".to_owned()))
    }));

    let world = app.world_mut();
    let mut grid_q = world.query::<(&ExpansionPreconGrid, &Node)>();
    let (_, grid_node) = grid_q.single(world).expect("grid exists");
    assert_eq!(grid_node.display, Display::Grid);
    assert_eq!(
        grid_node.grid_template_columns,
        vec![RepeatedGridTrack::flex(4, 1.0)]
    );

    let mut card_q = world.query::<&ExpansionPreconCard>();
    let efx_cards: Vec<_> = card_q.iter(world).collect();
    assert_eq!(efx_cards.len(), 2, "EFX filter must show both EFX precons");
    assert!(efx_cards.iter().all(|c| c.set_code == "EFX"));
}
