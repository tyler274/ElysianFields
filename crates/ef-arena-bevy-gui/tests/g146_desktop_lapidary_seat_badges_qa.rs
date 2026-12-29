//! G146.14 Bevy ECS integration QA tests:
//!
//! 1. Lapidary Forge quick-preset pills (including Reverse-Intaglio / Essex masterwork)
//!    update live `LapidaryBenchState` and `RI / Disp / Cut / Relief` readout (`B0004`-safe, ASCII).
//! 2. Tabletop opponent seat headers render compact WUBRG identity and command-tax badges
//!    (`[WU] Tax:+2`, `[BRG] Tax:+4`, `[C] Tax:+0`) matching live commander state.
//! 3. Deckbuilder renders the compact legality and foil tier legend strip (`[LEGAL]`,
//!    `[BANNED]`, `[RULE-0]`, `[STARTERS SAFE]`, `Foil: Standard / Prismatic / Flawless`).

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::query::With;
use bevy::ui::Node;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource, DeckbuilderLegendBadgeMarker,
    DeckbuilderLegendStripMarker, DesktopHubTab, DesktopModeHubResource, LAPIDARY_QUICK_PRESETS,
    LapidaryOpticsReadoutTextMarker, LapidaryQuickPresetBarMarker, LapidaryQuickPresetButtonMarker,
    OpponentIdentityTaxBadgeMarker, build_headless_arena_app,
};
use ef_arena_gui_state::{
    ArenaScreen, CardKindFlag, CardZone, CombatStepMode, GuiCardView, GuiTableView, LegalityStatus,
    LocalPlayerView, OpponentPanelView, PhaseStop, SeatTurnState,
};
use ef_lapidary_bevy_ui::LapidaryBenchState;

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

fn click_action(app: &mut bevy::app::App, action: ArenaButtonAction) {
    let click_ent = app
        .world_mut()
        .spawn((
            action,
            #[allow(deprecated)]
            bevy::ui::Interaction::Pressed,
        ))
        .id();
    app.update();
    app.world_mut().despawn(click_ent);
    app.update();
}

fn sample_commander(id: u64, name: &str, color_identity: &str) -> GuiCardView {
    GuiCardView {
        object_id: id,
        name: name.to_owned(),
        mana_cost: "{2}".to_owned(),
        mana_value: 2,
        type_line: "Legendary Creature".to_owned(),
        oracle_text: String::new(),
        power: Some(2),
        toughness: Some(2),
        controller_seat: 1,
        owner_seat: 1,
        zone: CardZone::CommandZone,
        legality: LegalityStatus::NotPlayable,
        tapped: false,
        kind_flag: CardKindFlag::Standard,
        token_count: 1,
        commander_tax: 0,
        counters: BTreeMap::new(),
        badges: Vec::new(),
        art_key: String::new(),
        color_identity: color_identity.to_owned(),
    }
}

#[test]
fn lapidary_quick_presets_update_optics_and_intaglio_readout_live() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.insert_resource(LapidaryBenchState::default());
    {
        app.world_mut()
            .resource_mut::<DesktopModeHubResource>()
            .active_tab = DesktopHubTab::StoryCampaign;
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .ui_revision += 1;
    }
    app.update();

    let bar_texts = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<LapidaryQuickPresetBarMarker>, With<Node>)>();
        let bar = q.single(app.world()).expect("lapidary preset bar");
        collect_subtree_texts_checked(app.world(), bar)
    };
    assert!(bar_texts.iter().all(|t| t.is_ascii()));
    assert!(bar_texts.iter().any(|t| t == "Lapidary Presets:"));

    let btn_count = app
        .world_mut()
        .query_filtered::<&LapidaryQuickPresetButtonMarker, With<Node>>()
        .iter(app.world())
        .count();
    assert_eq!(btn_count, LAPIDARY_QUICK_PRESETS.len());

    // Click Corundum Intaglio (ReverseCharacter, 950 um).
    click_action(&mut app, ArenaButtonAction::ApplyLapidaryQuickPreset(2));
    let corundum_readout = {
        let mut q = app
            .world_mut()
            .query_filtered::<&Text, With<LapidaryOpticsReadoutTextMarker>>();
        q.single(app.world()).expect("optics readout").0.clone()
    };
    assert!(corundum_readout.is_ascii());
    assert!(corundum_readout.contains("Asscher"));
    assert!(corundum_readout.contains("950 um"));

    // Click Diamond Essex (EssexCrystalMasterwork, 1800 um, RI 2.418).
    click_action(&mut app, ArenaButtonAction::ApplyLapidaryQuickPreset(3));
    let diamond_readout = {
        let mut q = app
            .world_mut()
            .query_filtered::<&Text, With<LapidaryOpticsReadoutTextMarker>>();
        q.single(app.world())
            .expect("diamond optics readout")
            .0
            .clone()
    };
    assert!(diamond_readout.is_ascii());
    assert!(diamond_readout.contains("EightPointStar"));
    assert!(diamond_readout.contains("1800 um"));
    assert_ne!(corundum_readout, diamond_readout);
}

#[test]
fn tabletop_opponents_render_wubrg_identity_and_command_tax_badges() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    let table = GuiTableView {
        turn_number: 4,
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
            library_count: 90,
            graveyard_count: 0,
            exile_count: 0,
            hand: Vec::new(),
            battlefield: Vec::new(),
            commanders: Vec::new(),
            graveyard_preview: Vec::new(),
            exile_preview: Vec::new(),
            turn_state: SeatTurnState::ActiveWithPriority,
        },
        opponents: vec![
            OpponentPanelView {
                seat: 1,
                player_name: "March".to_owned(),
                deck_name: "Control".to_owned(),
                life: 38,
                poison: 0,
                commander_tax: 2,
                commander_damage_taken: BTreeMap::new(),
                hand_count: 5,
                library_count: 88,
                graveyard_count: 1,
                exile_count: 0,
                battlefield: Vec::new(),
                commanders: vec![sample_commander(11, "Sunday", "UW")],
                turn_state: SeatTurnState::Idle,
            },
            OpponentPanelView {
                seat: 2,
                player_name: "Dan".to_owned(),
                deck_name: "Jund".to_owned(),
                life: 36,
                poison: 0,
                commander_tax: 4,
                commander_damage_taken: BTreeMap::new(),
                hand_count: 4,
                library_count: 87,
                graveyard_count: 2,
                exile_count: 0,
                battlefield: Vec::new(),
                commanders: vec![sample_commander(12, "Stellaron", "GBR")],
                turn_state: SeatTurnState::Idle,
            },
            OpponentPanelView {
                seat: 3,
                player_name: "Himeko".to_owned(),
                deck_name: "Colorless".to_owned(),
                life: 40,
                poison: 0,
                commander_tax: 0,
                commander_damage_taken: BTreeMap::new(),
                hand_count: 6,
                library_count: 90,
                graveyard_count: 0,
                exile_count: 0,
                battlefield: Vec::new(),
                commanders: Vec::new(),
                turn_state: SeatTurnState::Idle,
            },
        ],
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

    let mut q = app
        .world_mut()
        .query::<(&OpponentIdentityTaxBadgeMarker, &Text)>();
    let mut badges: Vec<(u8, String)> = q
        .iter(app.world())
        .map(|(m, t)| (m.0, t.0.clone()))
        .collect();
    badges.sort_by_key(|(seat, _)| *seat);
    assert_eq!(
        badges,
        vec![
            (1, "[WU] Tax:+2".to_owned()),
            (2, "[BRG] Tax:+4".to_owned()),
            (3, "[C] Tax:+0".to_owned()),
        ]
    );
    assert!(badges.iter().all(|(_, s)| s.is_ascii()));
}

#[test]
fn deckbuilder_renders_legality_and_foil_tier_legend_strip() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::Deckbuilder;
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let strip_texts = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<DeckbuilderLegendStripMarker>, With<Node>)>();
        let strip = q.single(app.world()).expect("deckbuilder legend strip");
        collect_subtree_texts_checked(app.world(), strip)
    };
    assert!(strip_texts.iter().all(|t| t.is_ascii()));
    for expected in [
        "[LEGAL]",
        "[BANNED]",
        "[RULE-0]",
        "[STARTERS SAFE]",
        "Foil: Standard / Prismatic / Flawless",
    ] {
        assert!(
            strip_texts.iter().any(|t| t == expected),
            "missing `{expected}` in {strip_texts:?}"
        );
    }
    let badge_count = app
        .world_mut()
        .query_filtered::<Entity, (With<DeckbuilderLegendBadgeMarker>, With<Node>)>()
        .iter(app.world())
        .count();
    assert_eq!(badge_count, 5);
}
