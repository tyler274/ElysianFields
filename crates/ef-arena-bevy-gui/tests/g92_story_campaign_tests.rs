//! Regression tests for `[G92.3]`: HSR Story Mode Campaign panel polish.
//!
//! Verifies:
//! - Distinct thematic accent border and background tint for all 6 planetary chapter tabs
//!   (`HSS`, `BLB`, `XLF`, `PNC`, `AMP`, `COS`).
//! - Clear `[READY]` vs `[LOCKED]` vs `[CLEARED]` visual contrast and badge transitions.
//! - Connected 3-node progression row (`Briefing`=cyan, `Skirmish`=gold, `Boss`=crimson)
//!   with aligned widths/heights, 2 positive-size connector bridges, and clean spacing
//!   before `Advance Non-Boss Node`.
//! - Pure ASCII text (`0` non-ASCII / tofu glyphs) across all 6 chapters.
//! - Clean 1280x720 and 1920x1080 layout budgets (`0` negative margins / zero-size nodes /
//!   horizontal overflow).

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use bevy::app::App;
use bevy::color::Color;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ui::widget::Text;
use bevy::ui::{BackgroundColor, BorderColor, FlexWrap, Node, Pressed, Val, ZIndex};
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, DesktopHubTab, DesktopModeHubResource,
    build_headless_arena_app,
};
use ef_hsr_story_mode_campaign::{PlanetaryChapterId, StoryNodeKind};

fn test_story_app() -> App {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: 0x0009_2003,
    });
    app.update();
    app.update();
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubOpenTab(DesktopHubTab::StoryCampaign)
    }));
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

fn rgb_key(color: Color) -> (u8, u8, u8) {
    let c = color.to_srgba();
    (
        (c.red.clamp(0.0, 1.0) * 255.0).round() as u8,
        (c.green.clamp(0.0, 1.0) * 255.0).round() as u8,
        (c.blue.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

fn luma(color: Color) -> f32 {
    let c = color.to_srgba();
    0.2126 * c.red + 0.7152 * c.green + 0.0722 * c.blue
}

fn px_or_zero(val: Val) -> f32 {
    match val {
        Val::Px(v) => v,
        _ => 0.0,
    }
}

#[test]
fn six_planetary_chapter_tabs_have_distinct_borders_and_tints() {
    let mut app = test_story_app();
    let world = app.world_mut();
    let mut q = world.query::<(&ArenaButtonAction, &BorderColor, &BackgroundColor)>();

    let mut borders = BTreeSet::new();
    let mut tints = BTreeSet::new();
    let mut chapter_borders = [Color::BLACK; 6];
    let mut found = 0usize;

    for (action, border, bg) in q.iter(world) {
        if let ArenaButtonAction::HubStorySelectChapter(ch) = action {
            let idx = usize::from(*ch) - 1;
            assert!(idx < 6, "unexpected chapter number {ch}");
            borders.insert(rgb_key(border.top));
            tints.insert(rgb_key(bg.0));
            chapter_borders[idx] = border.top;
            found += 1;
        }
    }

    assert_eq!(found, 6, "all 6 planetary chapter tabs must render");
    assert_eq!(
        borders.len(),
        6,
        "all 6 planetary tabs must have distinct accent borders"
    );
    assert_eq!(
        tints.len(),
        6,
        "all 6 planetary tabs must have distinct background tints"
    );

    // Ch.1 HSS [READY] must be clearly brighter than Ch.2 BLB [LOCKED].
    assert!(
        luma(chapter_borders[0]) > luma(chapter_borders[1]),
        "READY border luminance ({:.3}) should exceed LOCKED border luminance ({:.3})",
        luma(chapter_borders[0]),
        luma(chapter_borders[1])
    );

    // Verify expected hue signatures for each planet.
    let hss = chapter_borders[0].to_srgba();
    let blb = chapter_borders[1].to_srgba();
    let xlf = chapter_borders[2].to_srgba();
    let pnc = chapter_borders[3].to_srgba();
    let amp = chapter_borders[4].to_srgba();
    let cos = chapter_borders[5].to_srgba();

    assert!(
        hss.green > hss.red && hss.blue > hss.red,
        "HSS must be cyan"
    );
    assert!(
        blb.blue > blb.green && blb.green > blb.red,
        "BLB must be ice-blue"
    );
    assert!(
        xlf.green > xlf.red && xlf.green > xlf.blue,
        "XLF must be jade-tinted"
    );
    assert!(
        pnc.red > pnc.blue && pnc.green > pnc.blue,
        "PNC must be champagne-gold"
    );
    assert!(
        amp.red > amp.green && amp.green > amp.blue,
        "AMP must be amber-coral"
    );
    assert!(
        cos.blue > cos.green && cos.red > cos.green,
        "COS must be astral-violet"
    );
}

#[test]
fn node_progression_row_has_role_accents_aligned_sizes_and_connectors() {
    let mut app = test_story_app();
    let ch1_nodes: Vec<(String, StoryNodeKind)> = {
        let hub = app.world().resource::<DesktopModeHubResource>();
        let ch1 = hub
            .story
            .chapters()
            .iter()
            .find(|c| c.chapter_id == PlanetaryChapterId::HertaSpaceStation)
            .expect("Ch.1 HSS present");
        ch1.nodes
            .iter()
            .map(|n| (n.node_id.clone(), n.kind))
            .collect()
    };
    assert_eq!(ch1_nodes.len(), 3);

    let world = app.world_mut();
    let mut node_q = world.query::<(&ArenaButtonAction, &Node, &BorderColor)>();
    let mut heights = Vec::new();
    let mut widths = Vec::new();
    let mut role_borders = [Color::BLACK; 3];

    for (action, node, border) in node_q.iter(world) {
        if let ArenaButtonAction::HubStoryStartNode(id) = action
            && let Some((idx, _)) = ch1_nodes.iter().enumerate().find(|(_, (nid, _))| nid == id)
        {
            heights.push(px_or_zero(node.height));
            widths.push(px_or_zero(node.min_width));
            assert_eq!(node.flex_grow, 1.0, "node cards must share equal flex_grow");
            assert_eq!(
                node.flex_basis,
                Val::Px(0.0),
                "node cards must share flex_basis"
            );
            role_borders[idx] = border.top;
        }
    }

    assert_eq!(
        heights.len(),
        3,
        "all 3 node progression buttons must render"
    );
    assert!(
        heights.iter().all(|h| *h == heights[0] && *h >= 58.0),
        "all 3 node cards must share identical aligned height: {heights:?}"
    );
    assert!(
        widths.iter().all(|w| *w == widths[0] && *w >= 200.0),
        "all 3 node cards must share identical min_width: {widths:?}"
    );

    // Role accents: Briefing=cyan, Skirmish=gold, Boss=crimson.
    let briefing = role_borders[0].to_srgba();
    let skirmish = role_borders[1].to_srgba();
    let boss = role_borders[2].to_srgba();
    assert!(
        briefing.blue > briefing.red && briefing.green > briefing.red,
        "Briefing border must be cyan: {briefing:?}"
    );
    assert!(
        skirmish.red > skirmish.blue && skirmish.green > skirmish.blue,
        "Skirmish border must be gold: {skirmish:?}"
    );
    assert!(
        boss.red > boss.green && boss.red > boss.blue,
        "Boss border must be crimson: {boss:?}"
    );

    // Verify 2 connector arrowheads ('>') sit in the progression row.
    let mut text_q = world.query::<&Text>();
    let arrow_count = text_q.iter(world).filter(|t| t.0 == ">").count();
    assert_eq!(
        arrow_count, 2,
        "expected 2 connector bridges between 3 nodes"
    );
}

fn collect_subtree_text(world: &mut bevy::ecs::world::World, root: Entity) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(entity) = stack.pop() {
        if let Some(text) = world.get::<Text>(entity) {
            out.push(text.0.clone());
        }
        if let Some(children) = world.get::<Children>(entity) {
            for child in children.iter() {
                stack.push(*child);
            }
        }
    }
    out
}

fn find_hub_overlay_root(world: &mut bevy::ecs::world::World) -> Entity {
    let mut q = world.query::<(Entity, &ZIndex)>();
    q.iter(world)
        .find(|(_, z)| z.0 == 100)
        .map(|(e, _)| e)
        .expect("Desktop Mode Hub overlay (ZIndex(100)) must be spawned")
}

#[test]
fn story_campaign_panel_text_is_pure_ascii_and_fits_1280x720_and_1920x1080() {
    let mut app = test_story_app();

    for ch in 1..=6u8 {
        assert!(click_button(&mut app, |a| {
            *a == ArenaButtonAction::HubStorySelectChapter(ch)
        }));

        let world = app.world_mut();
        let overlay_root = find_hub_overlay_root(world);
        let overlay_texts = collect_subtree_text(world, overlay_root);
        assert!(
            !overlay_texts.is_empty(),
            "Story Campaign overlay must render text on chapter {ch}"
        );
        for text in &overlay_texts {
            assert!(
                text.is_ascii(),
                "non-ASCII glyph found in Story Campaign overlay on chapter {ch}: {:?}",
                text
            );
        }

        // Verify the connected row fits horizontally inside both 1280x720 and 1920x1080
        // usable hub panel widths (1162px and 1776px respectively).
        let mut node_q = world.query::<(&ArenaButtonAction, &Node)>();
        let mut min_tab_sum = 0.0f32;
        let mut min_node_sum = 0.0f32;
        for (action, node) in node_q.iter(world) {
            match action {
                ArenaButtonAction::HubStorySelectChapter(_) => {
                    min_tab_sum += px_or_zero(node.min_width);
                }
                ArenaButtonAction::HubStoryStartNode(_) => {
                    min_node_sum += px_or_zero(node.min_width);
                }
                _ => {}
            }
        }
        // Account for 5 * 8px gaps in the tab row and 2 * 34px connectors in the node row.
        let required_tabs_w = min_tab_sum + 40.0;
        let required_nodes_w = min_node_sum + 68.0;
        for (vp_w, vp_h) in [(1280.0f32, 720.0f32), (1920.0f32, 1080.0f32)] {
            let panel_inner_w = (vp_w - 36.0) * 0.96 - 32.0;
            let panel_max_h = (vp_h - 36.0) * 0.92;
            assert!(
                required_tabs_w <= panel_inner_w,
                "chapter tabs ({required_tabs_w}px) overflow panel width ({panel_inner_w}px) at {vp_w}x{vp_h}"
            );
            assert!(
                required_nodes_w <= panel_inner_w,
                "node row ({required_nodes_w}px) overflows panel width ({panel_inner_w}px) at {vp_w}x{vp_h}"
            );
            assert!(
                panel_max_h >= 460.0,
                "panel max height ({panel_max_h}px) too tight for story panel at {vp_w}x{vp_h}"
            );
        }

        // Verify no wrapping on the 3-node progression row container.
        let mut row_q = world.query::<&Node>();
        let has_nowrap_row = row_q
            .iter(world)
            .any(|n| n.flex_wrap == FlexWrap::NoWrap && n.width == Val::Percent(100.0));
        assert!(
            has_nowrap_row,
            "node progression row must use FlexWrap::NoWrap"
        );
    }
}

#[test]
fn advance_non_boss_button_has_top_spacing_and_clears_ch1_unlocking_ch2() {
    let mut app = test_story_app();
    let ch1_nodes: Vec<(String, StoryNodeKind)> = {
        let hub = app.world().resource::<DesktopModeHubResource>();
        hub.story
            .chapters()
            .iter()
            .find(|c| c.chapter_id == PlanetaryChapterId::HertaSpaceStation)
            .expect("Ch.1 HSS present")
            .nodes
            .iter()
            .map(|n| (n.node_id.clone(), n.kind))
            .collect()
    };

    // Confirm Advance Non-Boss Node exists and has visual separation from the node row.
    {
        let world = app.world_mut();
        let mut q = world.query::<(&bevy::ecs::hierarchy::ChildOf, &ArenaButtonAction)>();
        let advance_parent = q
            .iter(world)
            .find(|(_, a)| **a == ArenaButtonAction::HubStoryCompleteNode)
            .map(|(child_of, _)| child_of.parent())
            .expect("Advance Non-Boss Node button must exist");
        let footer_node = world
            .get::<Node>(advance_parent)
            .expect("Advance Non-Boss footer node");
        assert!(
            px_or_zero(footer_node.margin.top) >= 10.0,
            "Advance Non-Boss footer must have >=10px top margin, got {:?}",
            footer_node.margin.top
        );
        assert!(
            px_or_zero(footer_node.border.top) >= 1.0,
            "Advance Non-Boss footer must have top divider border"
        );
    }

    // Complete Ch.1 Briefing -> Skirmish -> Boss to verify READY/CLEARED transition renders.
    for (node_id, kind) in &ch1_nodes {
        assert!(click_button(&mut app, |a| {
            matches!(a, ArenaButtonAction::HubStoryStartNode(id) if id == node_id)
        }));
        if *kind != StoryNodeKind::BossEncounter {
            assert!(click_button(&mut app, |a| {
                *a == ArenaButtonAction::HubStoryCompleteNode
            }));
        }
    }

    // Check active boss box inside the Story Campaign overlay renders cleanly with pure ASCII.
    let overlay_root = find_hub_overlay_root(app.world_mut());
    let overlay_texts = collect_subtree_text(app.world_mut(), overlay_root);
    assert!(overlay_texts.iter().any(|t| t.contains("ACTIVE BOSS:")));
    assert!(
        overlay_texts.iter().all(|t| t.is_ascii()),
        "Story Campaign overlay must be pure ASCII during active boss encounter"
    );

    // Strike boss until defeated, resolve the duel victory so Ch.1 clears and Ch.2 unlocks,
    // then verify [CLEARED], [READY], and [LOCKED] badges and contrast.
    for _ in 0..20 {
        let defeated = app
            .world()
            .resource::<DesktopModeHubResource>()
            .story
            .active_encounter_view()
            .is_some_and(|e| e.current_hp == 0);
        if defeated {
            break;
        }
        assert!(click_button(&mut app, |a| {
            *a == ArenaButtonAction::HubStoryDealBossDamage(25)
        }));
    }
    app.world_mut()
        .resource_mut::<DesktopModeHubResource>()
        .story
        .resolve_boss_duel(ef_hsr_story_mode_campaign::DuelOutcome::Victory)
        .expect("resolve defeated Ch.1 boss victory");
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::HubStorySelectChapter(2)
    }));
    let overlay_root = find_hub_overlay_root(app.world_mut());
    let after_texts = collect_subtree_text(app.world_mut(), overlay_root);
    assert_eq!(
        after_texts.iter().filter(|t| *t == "[CLEARED]").count(),
        1,
        "expected exactly 1 [CLEARED] badge after defeating Ch.1 boss"
    );
    assert_eq!(
        after_texts.iter().filter(|t| *t == "[READY]").count(),
        1,
        "expected exactly 1 [READY] badge for newly unlocked Ch.2"
    );
    assert_eq!(
        after_texts.iter().filter(|t| *t == "[LOCKED]").count(),
        4,
        "expected 4 [LOCKED] badges for Ch.3..Ch.6"
    );
    assert!(
        after_texts.iter().all(|t| t.is_ascii()),
        "Story Campaign overlay must stay pure ASCII after clearing Ch.1"
    );
}
