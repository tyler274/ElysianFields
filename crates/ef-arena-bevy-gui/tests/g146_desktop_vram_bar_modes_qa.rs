//! Desktop Bevy GUI QA tests for:
//!
//! 1. Live zero-restart VRAM budget bar and tier badge in the Settings/Perf panel backed directly
//!    by `ef_live_settings::estimate_vram` (zero duplicated math).
//! 2. Compact single-line Main Menu `Play Modes` summary badge line (`1v1 | 4p Commander | Draft |
//!    Story | Roguelike | Stage3D`, pure ASCII).
//! 3. Compact Tabletop `Auto-Pass [A]` hotkey hint badge inside the phase/controls strip.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::query::With;
use bevy::ui::Node;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::{
    ArenaGuiLaunchConfig, ArenaGuiSessionResource, DesktopHubTab, DesktopModeHubResource,
    MAIN_MENU_PLAY_MODES_SUMMARY, MainMenuPlayModesSummaryMarker, SettingsVramBudgetBarMarker,
    SettingsVramBudgetFillMarker, SettingsVramBudgetTextMarker, TABLETOP_AUTO_PASS_HINT,
    TabletopAutoPassHintBadgeMarker, build_headless_arena_app,
    compute_settings_vram_budget_summary,
};
use ef_arena_gui_state::{
    ArenaScreen, CombatStepMode, GuiTableView, LocalPlayerView, PhaseStop, SeatTurnState,
};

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
fn settings_perf_panel_renders_live_vram_budget_bar_and_tier_badge() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    let expected = {
        let hub = app.world().resource::<DesktopModeHubResource>();
        compute_settings_vram_budget_summary(hub)
    };
    assert!(expected.available_budget_mb > 0);
    assert!(expected.usage_pct <= 100);
    assert!(expected.label.is_ascii());
    assert!(expected.label.contains("VRAM Budget:"));
    assert!(expected.label.contains("Zero-Restart"));

    {
        let mut hub = app.world_mut().resource_mut::<DesktopModeHubResource>();
        hub.active_tab = DesktopHubTab::PerfHud;
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let bar = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<SettingsVramBudgetBarMarker>, With<Node>)>();
        q.single(app.world()).expect("VRAM budget bar")
    };
    let bar_texts = collect_subtree_texts_checked(app.world(), bar);
    assert_eq!(bar_texts, vec![expected.label]);

    let readout = {
        let mut q = app
            .world_mut()
            .query_filtered::<&Text, With<SettingsVramBudgetTextMarker>>();
        q.single(app.world())
            .expect("VRAM budget readout text")
            .0
            .clone()
    };
    assert!(readout.is_ascii());
    assert!(readout.contains(&format!("({}%)", expected.usage_pct)));

    assert_eq!(
        app.world_mut()
            .query_filtered::<Entity, (With<SettingsVramBudgetFillMarker>, With<Node>)>()
            .iter(app.world())
            .count(),
        1
    );
}

#[test]
fn main_menu_renders_single_line_play_modes_summary_badge() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.update();

    let strip = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<MainMenuPlayModesSummaryMarker>, With<Node>)>();
        q.single(app.world()).expect("Play Modes summary strip")
    };
    let texts = collect_subtree_texts_checked(app.world(), strip);
    assert_eq!(texts, vec![MAIN_MENU_PLAY_MODES_SUMMARY.to_owned()]);
    assert!(texts[0].is_ascii());
    for mode in [
        "1v1",
        "4p Commander",
        "Draft",
        "Story",
        "Roguelike",
        "Stage3D",
    ] {
        assert!(texts[0].contains(mode), "missing mode {mode}");
    }
}

#[test]
fn tabletop_controls_strip_renders_autopass_hotkey_hint_badge() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    let table = GuiTableView {
        turn_number: 1,
        active_seat: 0,
        priority_seat: 0,
        current_phase: PhaseStop::Main1,
        combat_mode: CombatStepMode::None,
        local_player: LocalPlayerView {
            seat: 0,
            player_name: "Stelle".to_owned(),
            deck_name: "Astral Express".to_owned(),
            life: 40,
            poison: 0,
            commander_tax: 0,
            commander_damage_taken: BTreeMap::new(),
            mana_pool_summary: String::new(),
            available_mana: 1,
            land_drops_remaining: 1,
            library_count: 92,
            graveyard_count: 0,
            exile_count: 0,
            hand: Vec::new(),
            battlefield: Vec::new(),
            commanders: Vec::new(),
            graveyard_preview: Vec::new(),
            exile_preview: Vec::new(),
            turn_state: SeatTurnState::ActiveWithPriority,
        },
        opponents: Vec::new(),
        stack: Vec::new(),
        token_clusters: Vec::new(),
        legal_attacker_ids: Vec::new(),
        legal_blocker_ids: Vec::new(),
        legal_target_ids: Vec::new(),
        auto_tap_preview_ids: Vec::new(),
        action_log_entries: Vec::new(),
        winner_seat: None,
    };

    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::LiveTabletop;
        session.gui.table = Some(table);
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let badge = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<TabletopAutoPassHintBadgeMarker>, With<Node>)>();
        q.single(app.world()).expect("Auto-Pass [A] hint badge")
    };
    let texts = collect_subtree_texts_checked(app.world(), badge);
    assert_eq!(texts, vec![TABLETOP_AUTO_PASS_HINT.to_owned()]);
    assert!(texts[0].is_ascii());
    assert!(texts[0].contains("Auto-Pass [A]"));
}
