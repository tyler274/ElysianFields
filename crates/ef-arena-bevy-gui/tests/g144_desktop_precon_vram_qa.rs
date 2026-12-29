//! G144.16 Bevy ECS integration QA tests:
//! 1. 1-click "Load Starter Precon" button on Desktop Deckbuilder imports a valid starter
//!    Commander deck immediately and populates live non-zero `Pips:` and `Curve:` banner text
//!    with zero `B0004` warnings and pure ASCII.
//! 2. Settings/Perf HUD renders the canonical 7-tier VRAM badges (`2G..24G`) matching
//!    `ef_live_settings::GpuVramTier::ALL` usable MiB budgets (`1844..22119` MiB).

#![forbid(unsafe_code)]

use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::query::With;
use bevy::ui::Node;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource, DesktopHubTab,
    DesktopModeHubResource, G143AnalyticsHoverState, G143DeckPipsBannerMarker,
    LoadStarterPreconButtonMarker, VramTierBadgeMarker, VramTierBadgeStripMarker,
    build_headless_arena_app, canonical_vram_tier_badges,
};
use ef_arena_gui_state::ArenaScreen;
use ef_live_settings::GpuVramTier;

fn collect_subtree_texts_checked(world: &bevy::ecs::world::World, root: Entity) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(entity) = stack.pop() {
        if let Some(text) = world.get::<Text>(entity) {
            out.push(text.0.clone());
        }
        if let Some(children) = world.get::<Children>(entity) {
            assert!(
                world.get::<Node>(entity).is_some(),
                "parent entity {entity:?} missing Node (B0004 risk)"
            );
            for child in children.iter() {
                stack.push(*child);
            }
        }
    }
    out
}

#[test]
fn load_starter_precon_button_populates_live_pips_and_curve_banner() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::Deckbuilder;
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let mut btn_q = app
        .world_mut()
        .query_filtered::<(Entity, &ArenaButtonAction), (With<LoadStarterPreconButtonMarker>, With<Node>)>();
    let buttons: Vec<_> = btn_q
        .iter(app.world())
        .map(|(e, a)| (e, a.clone()))
        .collect();
    assert_eq!(buttons.len(), 1, "expected one LoadStarterPrecon button");
    assert_eq!(buttons[0].1, ArenaButtonAction::LoadStarterPrecon);
    let btn_texts = collect_subtree_texts_checked(app.world(), buttons[0].0);
    assert_eq!(btn_texts, vec!["Load Starter Precon".to_owned()]);
    assert!(btn_texts[0].is_ascii());

    // Simulate 1-click press.
    let click_ent = app
        .world_mut()
        .spawn((
            ArenaButtonAction::LoadStarterPrecon,
            #[allow(deprecated)]
            bevy::ui::Interaction::Pressed,
        ))
        .id();
    app.update();
    app.world_mut().despawn(click_ent);
    app.update();

    let (total_cards, pips_total, curve_total, pips_summary, curve_summary) = {
        let state = app.world().resource::<G143AnalyticsHoverState>();
        let preview = state
            .deck_analytics
            .as_ref()
            .expect("deck analytics populated after precon load");
        let p = &preview.pips_summary;
        let p_sum = p.total_colored_pips + p.colorless_nonland_cards;
        let c_sum: usize = preview.curve_buckets.iter().map(|b| b.count).sum();
        (
            preview.analytics.total_cards,
            p_sum,
            c_sum,
            state.pips_badge_summary.clone(),
            state.mana_curve_summary.clone(),
        )
    };
    assert!(
        total_cards >= 90,
        "expected starter Commander deck to load >=90 cards, got {total_cards}"
    );
    assert!(
        pips_total > 0 || curve_total > 0,
        "expected non-zero pips ({pips_total}) or curve ({curve_total}) after precon load"
    );
    assert!(
        curve_total > 0,
        "expected non-zero mana curve total after precon load"
    );
    assert!(pips_summary.is_ascii());
    assert!(curve_summary.is_ascii());

    let mut banner_q = app
        .world_mut()
        .query_filtered::<Entity, (With<G143DeckPipsBannerMarker>, With<Node>)>();
    let banners: Vec<Entity> = banner_q.iter(app.world()).collect();
    assert_eq!(banners.len(), 1, "expected one G143DeckPipsBannerMarker");
    let banner_texts = collect_subtree_texts_checked(app.world(), banners[0]);
    assert!(
        banner_texts.iter().all(|t| t.is_ascii()),
        "non-ASCII text in pips/curve banner: {banner_texts:?}"
    );
    assert!(
        banner_texts
            .iter()
            .any(|t| t == &format!("Pips: {pips_summary}")),
        "missing Pips label in {banner_texts:?}"
    );
    assert!(
        banner_texts
            .iter()
            .any(|t| t == &format!("Curve: {curve_summary}")),
        "missing Curve label in {banner_texts:?}"
    );
}

#[test]
fn settings_perf_hud_renders_canonical_seven_vram_tier_badges() {
    let expected: [(&str, u32, u32); 7] = [
        ("2G", 2, 1_844),
        ("4G", 4, 3_687),
        ("6G", 6, 5_530),
        ("8G", 8, 7_373),
        ("12G", 12, 11_060),
        ("16G", 16, 14_746),
        ("24G", 24, 22_119),
    ];

    let badges = canonical_vram_tier_badges();
    assert_eq!(badges.len(), GpuVramTier::ALL.len());
    for ((label, total_gib, usable_mib), (exp_label, exp_gib, exp_usable)) in
        badges.iter().zip(expected.iter())
    {
        assert_eq!(label, exp_label);
        assert_eq!(total_gib, exp_gib);
        assert_eq!(usable_mib, exp_usable);
    }

    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    {
        app.world_mut()
            .resource_mut::<DesktopModeHubResource>()
            .active_tab = DesktopHubTab::PerfHud;
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .ui_revision += 1;
    }
    app.update();

    let mut strip_q = app
        .world_mut()
        .query_filtered::<Entity, (With<VramTierBadgeStripMarker>, With<Node>)>();
    let strips: Vec<Entity> = strip_q.iter(app.world()).collect();
    assert_eq!(strips.len(), 1, "expected one VramTierBadgeStripMarker");
    let strip_texts = collect_subtree_texts_checked(app.world(), strips[0]);
    assert!(
        strip_texts.iter().all(|t| t.is_ascii()),
        "non-ASCII text in VRAM tier strip: {strip_texts:?}"
    );
    assert!(
        strip_texts.iter().all(|t| !t.contains("32G")),
        "unexpected 32G tier in canonical 7-tier VRAM strip: {strip_texts:?}"
    );

    let mut badge_q = app
        .world_mut()
        .query_filtered::<(Entity, &VramTierBadgeMarker), With<Node>>();
    let mut rendered: Vec<(u32, u32, Vec<String>)> = badge_q
        .iter(app.world())
        .map(|(e, m)| {
            (
                m.total_gib,
                m.usable_mib,
                collect_subtree_texts_checked(app.world(), e),
            )
        })
        .collect();
    rendered.sort_by_key(|(gib, _, _)| *gib);
    assert_eq!(rendered.len(), 7);

    for ((gib, usable, texts), (exp_label, exp_gib, exp_usable)) in
        rendered.iter().zip(expected.iter())
    {
        assert_eq!(gib, exp_gib);
        assert_eq!(usable, exp_usable);
        assert_eq!(texts, &vec![format!("{exp_label}: {exp_usable} MiB")]);
    }
}
