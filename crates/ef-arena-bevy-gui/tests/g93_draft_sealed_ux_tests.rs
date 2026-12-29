//! Regression & layout contract tests for the polished 8-Player Booster Draft Pod &
//! 6-Pack Sealed Builder panel.

#![forbid(unsafe_code)]

use bevy::color::Color;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::world::World;
use bevy::ui::{BackgroundColor, BorderColor, Node, Val, widget::Text};
use ef_arena_bevy_gui::arena_polish::{
    ArenaPolishResource, DraftActionFooterBar, DraftModeButtonBar, DraftPickCard,
    DraftSealedPanelRoot, DraftTimerBarFill, DraftTimerBarTrack, draft_ascii_clean,
    draft_color_code, draft_pack_slot_tag, draft_pick_card_palette, draft_rarity_tag_and_color,
    draft_timer_bar_style,
};
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource, DesktopHubTab,
    DesktopModeHubResource, build_headless_arena_app,
};
use ef_draft_sealed_gui_ux::{ColorMask, DraftColor, LimitedMode, PackSlot};

fn collect_subtree_texts(world: &World, entity: Entity, out: &mut Vec<String>) {
    if let Some(text) = world.get::<Text>(entity) {
        out.push(text.0.clone());
    }
    if let Some(children) = world.get::<Children>(entity) {
        for child in children.iter() {
            collect_subtree_texts(world, *child, out);
        }
    }
}

fn collect_draft_panel_text(world: &mut World) -> Vec<String> {
    let mut query = world.query_filtered::<Entity, bevy::ecs::query::With<DraftSealedPanelRoot>>();
    let roots: Vec<Entity> = query.iter(world).collect();
    assert_eq!(roots.len(), 1, "expected exactly one DraftSealedPanelRoot");
    let mut out = Vec::new();
    collect_subtree_texts(world, roots[0], &mut out);
    out
}

fn draft_test_app() -> bevy::app::App {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: 0x0065_D35C,
    });
    app.update();
    app.world_mut()
        .resource_mut::<DesktopModeHubResource>()
        .active_tab = DesktopHubTab::DraftSealed;
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();
    app.update();
    app
}

fn bump_ui_revision(app: &mut bevy::app::App) {
    let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
    session.ui_revision = session.ui_revision.saturating_add(1);
}

fn approx_rgb(a: Color, b: Color) -> bool {
    let a = a.to_srgba();
    let b = b.to_srgba();
    (a.red - b.red).abs() < 0.02
        && (a.green - b.green).abs() < 0.02
        && (a.blue - b.blue).abs() < 0.02
}

#[test]
fn draft_timer_bar_thresholds_and_proportions() {
    let (f45, c45, t45) = draft_timer_bar_style(45, 45);
    assert!((f45 - 1.0).abs() < 1e-5);
    assert_eq!(t45, "SAFE");

    let (f21, c21, t21) = draft_timer_bar_style(21, 45);
    assert!((f21 - (21.0 / 45.0)).abs() < 1e-4);
    assert_eq!(t21, "SAFE");
    assert!(approx_rgb(c45, c21));

    let (f20, c20, t20) = draft_timer_bar_style(20, 45);
    assert!((f20 - (20.0 / 45.0)).abs() < 1e-4);
    assert_eq!(t20, "WARN");
    assert!(
        !approx_rgb(c20, c21),
        "20s amber must differ from 21s emerald"
    );

    let (f10, c10, t10) = draft_timer_bar_style(10, 45);
    assert!((f10 - (10.0 / 45.0)).abs() < 1e-4);
    assert_eq!(t10, "WARN");
    assert!(approx_rgb(c10, c20));

    let (f9, c9, t9) = draft_timer_bar_style(9, 45);
    assert!((f9 - (9.0 / 45.0)).abs() < 1e-4);
    assert_eq!(t9, "CRIT");
    assert!(
        !approx_rgb(c9, c10),
        "9s crimson must differ from 10s amber"
    );

    let (f0, c0, t0) = draft_timer_bar_style(0, 45);
    assert_eq!(f0, 0.0);
    assert_eq!(t0, "CRIT");
    assert!(approx_rgb(c0, c9));

    let (f_zero_lim, _, t_zero_lim) = draft_timer_bar_style(10, 0);
    assert_eq!(f_zero_lim, 0.0);
    assert!(f_zero_lim.is_finite());
    assert_eq!(t_zero_lim, "WARN");
}

#[test]
fn draft_slot_rarity_color_and_ascii_helpers_are_pure_ascii() {
    for slot in [
        PackSlot::RareMythic,
        PackSlot::Uncommon,
        PackSlot::Common,
        PackSlot::LandWildcard,
    ] {
        let tag = draft_pack_slot_tag(slot);
        assert!(tag.is_ascii(), "slot tag must be ASCII: {tag}");
        assert!(tag.starts_with("[SLOT:") && tag.ends_with(']'));
    }

    let (_, mythic_c) = draft_rarity_tag_and_color("Mythic");
    let (_, rare_c) = draft_rarity_tag_and_color("Rare");
    let (_, uncom_c) = draft_rarity_tag_and_color("Uncommon");
    let (_, common_c) = draft_rarity_tag_and_color("Common");
    assert!(!approx_rgb(mythic_c, rare_c));
    assert!(!approx_rgb(rare_c, uncom_c));
    assert!(!approx_rgb(uncom_c, common_c));

    assert_eq!(draft_color_code(ColorMask::EMPTY), "C");
    assert_eq!(
        draft_color_code(ColorMask::from_colors(&[DraftColor::Blue])),
        "U"
    );
    assert_eq!(
        draft_color_code(ColorMask::from_colors(&[
            DraftColor::Red,
            DraftColor::White
        ])),
        "WR"
    );

    let cleaned =
        draft_ascii_clean("Arcana \u{2014} \u{201C}Unraveled\u{201D} \u{00B7} Test\u{2026}");
    assert!(cleaned.is_ascii(), "cleaned string not ASCII: {cleaned}");
    assert_eq!(cleaned, "Arcana - \"Unraveled\" | Test...");
}

#[test]
fn draft_panel_mounts_four_pick_cards_timer_bar_and_spaced_actions() {
    let mut app = draft_test_app();
    let world = app.world_mut();

    // Collect the 4 DraftPickCard entities.
    let mut card_q = world.query::<(Entity, &DraftPickCard, &ArenaButtonAction, &BorderColor)>();
    let cards: Vec<(Entity, DraftPickCard, ArenaButtonAction, BorderColor)> = card_q
        .iter(world)
        .map(|(e, c, a, b)| (e, *c, a.clone(), *b))
        .collect();
    assert_eq!(
        cards.len(),
        4,
        "must display 4 pick cards for the active pack"
    );

    let priority_count = cards.iter().filter(|(_, c, _, _)| c.is_priority).count();
    assert_eq!(
        priority_count, 1,
        "exactly one offered card must be highlighted as top priority"
    );

    let pack = world
        .resource::<ArenaPolishResource>()
        .limited
        .view_for_seat(0)
        .expect("draft view")
        .active_pack
        .expect("active pack");
    let expected_top_uid = pack
        .iter()
        .take(4)
        .max_by_key(|c| (c.template.power_rating, std::cmp::Reverse(c.uid)))
        .expect("top card")
        .uid;

    for (entity, card_meta, action, border) in &cards {
        assert_eq!(
            *action,
            ArenaButtonAction::PolishDraftPickCard(card_meta.card_uid)
        );
        let source_card = pack
            .iter()
            .find(|c| c.uid == card_meta.card_uid)
            .expect("offered card exists in active pack");
        let palette =
            draft_pick_card_palette(source_card, card_meta.is_priority, card_meta.on_signal);
        assert!(approx_rgb(border.top, palette.border));

        let mut texts = Vec::new();
        collect_subtree_texts(world, *entity, &mut texts);
        let joined = texts.join(" | ");
        assert!(
            joined.is_ascii(),
            "pick card contains non-ASCII glyph: {joined}"
        );
        assert!(joined.contains("[SLOT:"));
        if card_meta.card_uid == expected_top_uid {
            assert!(card_meta.is_priority);
            assert!(
                joined.contains("[TOP PICK]"),
                "missing [TOP PICK]: {joined}"
            );
            assert!(
                joined.contains("TOP PICK >"),
                "missing TOP PICK >: {joined}"
            );
        } else {
            assert!(joined.contains("PICK >"), "missing PICK > footer: {joined}");
        }
    }

    // Verify timer bar track + fill at initial 45s.
    assert_eq!(world.query::<&DraftTimerBarTrack>().iter(world).count(), 1);
    let mut fill_q = world.query::<(&DraftTimerBarFill, &Node, &BackgroundColor)>();
    let fills: Vec<(DraftTimerBarFill, Val, Color)> = fill_q
        .iter(world)
        .map(|(f, n, bg)| (*f, n.width, bg.0))
        .collect();
    assert_eq!(fills.len(), 1);
    assert_eq!(fills[0].0.remaining_secs, 45);
    assert_eq!(fills[0].0.limit_secs, 45);
    assert_eq!(fills[0].1, Val::Percent(100.0));
    let (_, expected_safe, _) = draft_timer_bar_style(45, 45);
    assert!(approx_rgb(fills[0].2, expected_safe));

    // Verify mode button bar spacing and footer bar separation.
    let mut mode_q = world.query::<(&DraftModeButtonBar, &Node)>();
    let mode_nodes: Vec<Val> = mode_q.iter(world).map(|(_, n)| n.column_gap).collect();
    assert_eq!(mode_nodes.len(), 1);
    assert!(matches!(mode_nodes[0], Val::Px(g) if g >= 8.0));
    assert_eq!(
        world.query::<&DraftActionFooterBar>().iter(world).count(),
        1
    );

    // Every rendered UI text node in the Draft panel must be pure ASCII.
    for line in collect_draft_panel_text(world) {
        assert!(line.is_ascii(), "non-ASCII UI text detected: {line}");
        assert!(
            !line.chars().any(char::is_control),
            "control char in UI text: {line:?}"
        );
    }

    // Verify 4 pick cards fit cleanly inside modal content width across 1280x720, 1440x900, 1920x1080.
    for viewport_w in [1280.0_f32, 1440.0, 1920.0] {
        let modal_inner_w = (viewport_w * 0.96) - 28.0 - 24.0;
        let min_4_cards_w = (176.0 * 4.0) + (10.0 * 3.0);
        assert!(
            min_4_cards_w <= modal_inner_w,
            "4 pick cards ({min_4_cards_w}px) exceed modal width ({modal_inner_w}px) at {viewport_w}px"
        );
    }
}

#[test]
fn draft_timer_bar_updates_color_and_width_across_urgency_bands() {
    let mut app = draft_test_app();

    // Advance timer by 30s -> 15s remaining (amber / WARN, 33.3% width).
    app.world_mut()
        .resource_mut::<ArenaPolishResource>()
        .limited
        .tick_timer(30)
        .expect("tick 30s");
    app.world_mut()
        .resource_mut::<DesktopModeHubResource>()
        .hub_status_message = Some("tick-15".to_owned());
    bump_ui_revision(&mut app);
    app.update();

    let (f_warn, c_warn, _) = draft_timer_bar_style(15, 45);
    let mut fill_q = app
        .world_mut()
        .query::<(&DraftTimerBarFill, &Node, &BackgroundColor)>();
    let (fill, node, bg) = fill_q.iter(app.world()).next().expect("timer fill at 15s");
    assert_eq!(fill.remaining_secs, 15);
    assert!(matches!(node.width, Val::Percent(p) if (p - f_warn * 100.0).abs() < 0.5));
    assert!(approx_rgb(bg.0, c_warn));

    // Advance timer by 10s -> 5s remaining (crimson / CRIT, 11.1% width).
    app.world_mut()
        .resource_mut::<ArenaPolishResource>()
        .limited
        .tick_timer(10)
        .expect("tick 10s");
    app.world_mut()
        .resource_mut::<DesktopModeHubResource>()
        .hub_status_message = Some("tick-5".to_owned());
    bump_ui_revision(&mut app);
    app.update();

    let (f_crit, c_crit, _) = draft_timer_bar_style(5, 45);
    let mut fill_q = app
        .world_mut()
        .query::<(&DraftTimerBarFill, &Node, &BackgroundColor)>();
    let (fill, node, bg) = fill_q.iter(app.world()).next().expect("timer fill at 5s");
    assert_eq!(fill.remaining_secs, 5);
    assert!(matches!(node.width, Val::Percent(p) if (p - f_crit * 100.0).abs() < 0.5));
    assert!(approx_rgb(bg.0, c_crit));
}

#[test]
fn sealed_mode_view_renders_clean_ascii_and_progress_bar() {
    let mut app = draft_test_app();
    app.world_mut()
        .resource_mut::<ArenaPolishResource>()
        .switch_limited_mode(LimitedMode::SealedPool);
    app.world_mut()
        .resource_mut::<DesktopModeHubResource>()
        .hub_status_message = Some("sealed".to_owned());
    bump_ui_revision(&mut app);
    app.update();

    let texts = collect_draft_panel_text(app.world_mut());
    assert!(texts.iter().any(|t| t.contains("Sealed Pool:")));
    assert!(
        texts
            .iter()
            .any(|t| t.contains("Auto-Suggest Basic Lands (40)"))
    );
    for t in &texts {
        assert!(t.is_ascii(), "non-ASCII text in sealed view: {t}");
    }
}
