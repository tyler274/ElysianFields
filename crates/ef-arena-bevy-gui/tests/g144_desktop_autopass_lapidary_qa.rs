//! G144.29 Bevy ECS integration QA tests:
//! 1. Live interactive `AutoPassHudBadgeMarker` inside `TopToolbarMarker` toggles cleanly
//!    between `Auto-Pass: ON` and `Auto-Pass: OFF`, stays synchronized with
//!    `G126LiveSettingsAutopassState`, respects `Full Control` precedence, and stays
//!    `B0004`-safe and pure ASCII.
//! 2. Desktop Story/Lapidary overlay renders the live `RI / Disp / Cut / Relief` optics
//!    readout strip from `ef_lapidary_bevy_ui::LapidaryBenchState` (zero `B0004` warnings,
//!    pure ASCII, updates across mineral and intaglio tier changes).

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::query::With;
use bevy::ui::Node;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaFullSuiteResource, ArenaGuiLaunchConfig, ArenaGuiSessionResource,
    AutoPassHudBadgeMarker, DesktopHubTab, DesktopModeHubResource, G126LiveSettingsAutopassState,
    LapidaryOpticsReadoutStripMarker, LapidaryOpticsReadoutTextMarker, build_headless_arena_app,
    format_lapidary_optics_readout,
};
use ef_arena_gui_state::{
    ArenaScreen, CombatStepMode, GuiTableView, LocalPlayerView, PhaseStop, SeatTurnState,
};
use ef_lapidary_bevy_ui::{ALL_MINERALS, IntaglioTierPreview, LapidaryBenchState};
use ef_stack_trigger_ux::SeatId;

fn minimal_table_view() -> GuiTableView {
    GuiTableView {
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
            available_mana: 4,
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
    }
}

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

fn read_autopass_badge(app: &mut bevy::app::App) -> (ArenaButtonAction, Vec<String>) {
    let mut q = app
        .world_mut()
        .query_filtered::<(Entity, &ArenaButtonAction), (With<AutoPassHudBadgeMarker>, With<Node>)>(
        );
    let rows: Vec<_> = q.iter(app.world()).map(|(e, a)| (e, a.clone())).collect();
    assert_eq!(rows.len(), 1, "expected one AutoPassHudBadgeMarker");
    let texts = collect_subtree_texts_checked(app.world(), rows[0].0);
    (rows[0].1.clone(), texts)
}

#[test]
fn top_toolbar_autopass_toggle_syncs_suite_and_g126_without_b0004() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::LiveTabletop;
        session.gui.table = Some(minimal_table_view());
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let (initial_action, initial_texts) = read_autopass_badge(&mut app);
    assert_eq!(
        initial_action,
        ArenaButtonAction::G73ToggleAutoPass(SeatId(0))
    );
    assert_eq!(initial_texts.len(), 1);
    assert!(initial_texts[0].is_ascii());
    let initial_suite_on = app
        .world()
        .resource::<ArenaFullSuiteResource>()
        .auto_pass_when_no_legal_moves(0);
    let initial_label = if initial_suite_on {
        "Auto-Pass: ON"
    } else {
        "Auto-Pass: OFF"
    };
    assert_eq!(initial_texts[0], initial_label);

    // Click Auto-Pass badge once -> flips both suite and G126LiveSettingsAutopassState.
    let click_1 = app
        .world_mut()
        .spawn((
            ArenaButtonAction::G73ToggleAutoPass(SeatId(0)),
            #[allow(deprecated)]
            bevy::ui::Interaction::Pressed,
        ))
        .id();
    app.update();
    app.world_mut().despawn(click_1);
    app.update();

    let after_first = !initial_suite_on;
    assert_eq!(
        app.world()
            .resource::<ArenaFullSuiteResource>()
            .auto_pass_when_no_legal_moves(0),
        after_first
    );
    assert_eq!(
        app.world()
            .resource::<G126LiveSettingsAutopassState>()
            .flags
            .autopass_enabled,
        after_first
    );
    let (_, texts_first) = read_autopass_badge(&mut app);
    assert_eq!(
        texts_first,
        vec![
            if after_first {
                "Auto-Pass: ON"
            } else {
                "Auto-Pass: OFF"
            }
            .to_owned()
        ]
    );

    // Click a second time -> restores original state cleanly.
    let click_2 = app
        .world_mut()
        .spawn((
            ArenaButtonAction::G73ToggleAutoPass(SeatId(0)),
            #[allow(deprecated)]
            bevy::ui::Interaction::Pressed,
        ))
        .id();
    app.update();
    app.world_mut().despawn(click_2);
    app.update();

    assert_eq!(
        app.world()
            .resource::<G126LiveSettingsAutopassState>()
            .flags
            .autopass_enabled,
        initial_suite_on
    );
    let (_, texts_second) = read_autopass_badge(&mut app);
    assert_eq!(texts_second, initial_texts);
}

#[test]
fn desktop_story_panel_renders_live_lapidary_optics_readout() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    {
        app.world_mut()
            .resource_mut::<DesktopModeHubResource>()
            .active_tab = DesktopHubTab::StoryCampaign;
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .ui_revision += 1;
    }
    app.update();

    let mut strip_q = app
        .world_mut()
        .query_filtered::<Entity, (With<LapidaryOpticsReadoutStripMarker>, With<Node>)>();
    let strips: Vec<Entity> = strip_q.iter(app.world()).collect();
    assert_eq!(
        strips.len(),
        1,
        "expected one LapidaryOpticsReadoutStripMarker"
    );
    let strip_texts = collect_subtree_texts_checked(app.world(), strips[0]);
    assert!(strip_texts.iter().all(|t| t.is_ascii()));
    assert!(
        strip_texts.iter().any(|t| t.contains("RI:")
            && t.contains("Disp:")
            && t.contains("Cut:")
            && t.contains("Relief:")),
        "missing RI/Disp/Cut/Relief readout in {strip_texts:?}"
    );

    // Switch live LapidaryBenchState to Diamond + EssexCrystalMasterwork and confirm update.
    {
        let mut bench = app.world_mut().resource_mut::<LapidaryBenchState>();
        bench.select_mineral(ALL_MINERALS[11]); // Diamond
        bench.select_intaglio_preview(IntaglioTierPreview::EssexCrystalMasterwork);
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .ui_revision += 1;
    }
    let expected = format_lapidary_optics_readout(app.world().resource::<LapidaryBenchState>());
    assert!(expected.is_ascii());
    assert!(expected.contains("RI: 2.418") || expected.contains("RI: 2.417"));
    assert!(expected.contains("Disp: 0.044"));
    assert!(expected.contains("Relief: 1800 um"));
    assert!(expected.contains("ESSEX CRYSTAL MASTERWORK"));

    app.update();
    let mut text_q = app
        .world_mut()
        .query_filtered::<&Text, With<LapidaryOpticsReadoutTextMarker>>();
    let rendered: Vec<String> = text_q.iter(app.world()).map(|t| t.0.clone()).collect();
    assert_eq!(rendered, vec![expected]);
}
