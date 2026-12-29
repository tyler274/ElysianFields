//! G145.13 Bevy ECS integration QA tests:
//!
//! 1. Cosmetics Kinetic Theme quick-swatch buttons (`P5`, `Metaphor`, `ZZZ`) switch the
//!    active stage/foreground theme live and update `#RRGGBB` hex + WCAG `CR ...:1` readout.
//! 2. Audio Mixer Weather Preset selector buttons (`Clear`, `Drizzle`, `Storm`) and Thunder
//!    Distance stepper (`0m`, `343m`, `1029m`, `3430m`) update live `WeatherDirector` state,
//!    `343 m/s` delay, and Woodworth ITD readout across Mixer and Tabletop HUD.
//! 3. Tabletop quick-help tooltip pill toggle opens/closes the phase tip and live hover
//!    card mechanic readout strip without modifying `BottomHudBarMarker` or `BottomRightDockMarker`.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::time::Duration;

use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::{ChildOf, Children};
use bevy::ecs::query::With;
use bevy::time::TimeUpdateStrategy;
use bevy::ui::Node;
use bevy::ui::widget::Text;
use bevy_kinetic_ui::KineticThemeStyle;
use bevy_weather_core::{WeatherDirector, WeatherPreset};
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource,
    CosmeticsThemeSummaryTextMarker, CosmeticsThemeSwatchBarMarker,
    CosmeticsThemeSwatchButtonMarker, DesktopHubTab, DesktopModeHubResource, G144WeatherHudState,
    KineticForegroundState, QUICK_WEATHER_PRESETS, StemMixerThunderItdReadoutMarker,
    StemMixerWeatherControlsMarker, THUNDER_DISTANCE_PRESETS_M, TabletopQuickHelpReadoutMarker,
    TabletopQuickHelpToggleButtonMarker, TabletopQuickHelpTooltipMarker,
    TabletopShortcutStripMarker, ThunderDistanceButtonMarker, WeatherHudReadoutMarker,
    WeatherPresetButtonMarker, build_headless_arena_app, format_cosmetics_kinetic_theme_summary,
    phase_quick_help_tip, thunder_distance_m_to_delay_ms, ui::BottomHudBarMarker,
};
use ef_arena_gui_state::{
    ArenaScreen, ArenaUiInput, CardKindFlag, CardZone, CombatStepMode, GuiCardView, GuiTableView,
    LegalityStatus, LocalPlayerView, PhaseStop, SeatTurnState,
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

fn sample_table_with_card(card: GuiCardView) -> GuiTableView {
    GuiTableView {
        turn_number: 2,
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
            library_count: 91,
            graveyard_count: 0,
            exile_count: 0,
            hand: Vec::new(),
            battlefield: vec![card],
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

#[test]
fn cosmetics_theme_quick_swatches_update_live_theme_hex_and_contrast() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    {
        app.world_mut()
            .resource_mut::<DesktopModeHubResource>()
            .active_tab = DesktopHubTab::CosmeticsPlaymats;
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .ui_revision += 1;
    }
    app.update();

    let bar_texts = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<CosmeticsThemeSwatchBarMarker>, With<Node>)>();
        let bar = q.single(app.world()).expect("theme swatch bar");
        collect_subtree_texts_checked(app.world(), bar)
    };
    assert!(bar_texts.iter().all(|t| t.is_ascii()));

    let mut btn_q = app
        .world_mut()
        .query_filtered::<(&CosmeticsThemeSwatchButtonMarker, &ArenaButtonAction), With<Node>>();
    let buttons: Vec<_> = btn_q
        .iter(app.world())
        .map(|(m, a)| (m.0, a.clone()))
        .collect();
    assert_eq!(buttons.len(), 3);

    for style in [
        KineticThemeStyle::PunkCutout,
        KineticThemeStyle::PainterlySerif,
        KineticThemeStyle::StickerOrbit,
    ] {
        assert!(
            buttons
                .iter()
                .any(|(s, a)| *s == style && *a == ArenaButtonAction::KineticSelectStyle(style))
        );
        click_action(&mut app, ArenaButtonAction::KineticSelectStyle(style));

        let active_style = app.world().resource::<KineticForegroundState>().style;
        assert_eq!(active_style, style);

        let readout = {
            let mut q = app
                .world_mut()
                .query_filtered::<&Text, With<CosmeticsThemeSummaryTextMarker>>();
            q.single(app.world())
                .expect("theme summary readout")
                .0
                .clone()
        };
        assert_eq!(readout, format_cosmetics_kinetic_theme_summary(style));
        assert!(readout.is_ascii());
        assert!(readout.contains("CR "));
        assert!(readout.contains(":1"));
    }
}

#[test]
fn audio_mixer_weather_presets_and_thunder_distance_stepper_sync_readouts() {
    assert_eq!(thunder_distance_m_to_delay_ms(0), 0);
    assert_eq!(thunder_distance_m_to_delay_ms(343), 1_000);
    assert_eq!(thunder_distance_m_to_delay_ms(1_029), 3_000);
    assert_eq!(thunder_distance_m_to_delay_ms(3_430), 10_000);
    assert_eq!(thunder_distance_m_to_delay_ms(999_999), 10_000);

    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
    {
        app.world_mut()
            .resource_mut::<DesktopModeHubResource>()
            .active_tab = DesktopHubTab::AudioStemMixer;
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .ui_revision += 1;
    }
    app.update();

    let ctrl_texts = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<StemMixerWeatherControlsMarker>, With<Node>)>();
        let row = q.single(app.world()).expect("weather controls row");
        collect_subtree_texts_checked(app.world(), row)
    };
    assert!(ctrl_texts.iter().all(|t| t.is_ascii()));

    let wx_count = app
        .world_mut()
        .query_filtered::<&WeatherPresetButtonMarker, With<Node>>()
        .iter(app.world())
        .count();
    let dist_count = app
        .world_mut()
        .query_filtered::<&ThunderDistanceButtonMarker, With<Node>>()
        .iter(app.world())
        .count();
    assert_eq!(wx_count, QUICK_WEATHER_PRESETS.len());
    assert_eq!(dist_count, THUNDER_DISTANCE_PRESETS_M.len());

    for preset in QUICK_WEATHER_PRESETS {
        click_action(&mut app, ArenaButtonAction::SetWeatherPreset(preset));
        let active_hud = app.world().resource::<G144WeatherHudState>().active_preset;
        assert_eq!(active_hud, preset);
        if let Some(director) = app.world().get_resource::<WeatherDirector>() {
            assert_eq!(director.active_preset, preset);
        }
    }

    for dist_m in THUNDER_DISTANCE_PRESETS_M {
        click_action(
            &mut app,
            ArenaButtonAction::SetThunderDistanceMeters(dist_m),
        );
        let expected_ms = thunder_distance_m_to_delay_ms(dist_m);
        let hud = app.world().resource::<G144WeatherHudState>();
        assert_eq!(hud.preview_thunder_distance_m, Some(dist_m));
        assert_eq!(hud.thunder_delay_ms, expected_ms);

        let readout = {
            let mut q = app
                .world_mut()
                .query_filtered::<&Text, With<StemMixerThunderItdReadoutMarker>>();
            q.single(app.world())
                .expect("mixer thunder readout")
                .0
                .clone()
        };
        assert!(readout.is_ascii());
        assert!(readout.contains(&format!("Dist: {dist_m} m")));
        assert!(readout.contains(&format!("Delay: {expected_ms} ms @ 343 m/s")));
    }

    // Confirm Tabletop top-bar weather HUD mirrors the selected Storm + 3430m delay.
    {
        let mut hub = app.world_mut().resource_mut::<DesktopModeHubResource>();
        hub.active_tab = DesktopHubTab::None;
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::LiveTabletop;
        session.gui.table = Some(sample_table_with_card(GuiCardView {
            object_id: 1,
            name: "Plains".to_owned(),
            mana_cost: String::new(),
            mana_value: 0,
            type_line: "Basic Land -- Plains".to_owned(),
            oracle_text: String::new(),
            power: None,
            toughness: None,
            controller_seat: 0,
            owner_seat: 0,
            zone: CardZone::Battlefield,
            legality: LegalityStatus::NotPlayable,
            tapped: false,
            kind_flag: CardKindFlag::Standard,
            token_count: 1,
            commander_tax: 0,
            counters: BTreeMap::new(),
            badges: Vec::new(),
            art_key: String::new(),
            color_identity: "W".to_owned(),
        }));
        session.ui_revision += 1;
    }
    app.update();

    let wx_readout = {
        let mut q = app
            .world_mut()
            .query_filtered::<&Text, With<WeatherHudReadoutMarker>>();
        q.single(app.world())
            .expect("tabletop weather readout")
            .0
            .clone()
    };
    assert!(wx_readout.contains(WeatherPreset::Thunderstorm.name()));
    assert!(wx_readout.contains("Thunder: 10000ms"));
}

#[test]
fn tabletop_quick_help_tooltip_toggle_shows_phase_tip_and_hover_mechanics() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    let card = GuiCardView {
        object_id: 42,
        name: "Express Vanguard".to_owned(),
        mana_cost: "{1}{W}{U}".to_owned(),
        mana_value: 3,
        type_line: "Creature -- Human Soldier".to_owned(),
        oracle_text: "Flying, Vigilance".to_owned(),
        power: Some(3),
        toughness: Some(3),
        controller_seat: 0,
        owner_seat: 0,
        zone: CardZone::Battlefield,
        legality: LegalityStatus::NotPlayable,
        tapped: false,
        kind_flag: CardKindFlag::Standard,
        token_count: 1,
        commander_tax: 0,
        counters: BTreeMap::new(),
        badges: Vec::new(),
        art_key: String::new(),
        color_identity: "WU".to_owned(),
    };
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::LiveTabletop;
        session.gui.table = Some(sample_table_with_card(card));
        let _ = session.gui.apply(ArenaUiInput::HoverCard(Some(42)));
        session.ui_revision += 1;
    }
    app.update();

    // Closed by default.
    assert_eq!(
        app.world_mut()
            .query_filtered::<Entity, With<TabletopQuickHelpTooltipMarker>>()
            .iter(app.world())
            .count(),
        0
    );
    assert_eq!(
        app.world_mut()
            .query_filtered::<Entity, (With<TabletopQuickHelpToggleButtonMarker>, With<Node>)>()
            .iter(app.world())
            .count(),
        1
    );

    click_action(&mut app, ArenaButtonAction::ToggleTabletopQuickHelp);
    assert!(
        app.world()
            .resource::<DesktopModeHubResource>()
            .tabletop_quick_help_open
    );

    let (hud_parent, strip_parent, tip_entity, tip_parent) = {
        let world = app.world_mut();
        let hud_p = world
            .query_filtered::<&ChildOf, With<BottomHudBarMarker>>()
            .single(world)
            .expect("BottomHudBarMarker")
            .parent();
        let strip_p = world
            .query_filtered::<&ChildOf, With<TabletopShortcutStripMarker>>()
            .single(world)
            .expect("TabletopShortcutStripMarker")
            .parent();
        let (tip_e, tip_p) = world
            .query_filtered::<(Entity, &ChildOf), (With<TabletopQuickHelpTooltipMarker>, With<Node>)>()
            .single(world)
            .expect("TabletopQuickHelpTooltipMarker");
        (hud_p, strip_p, tip_e, tip_p.parent())
    };
    assert_eq!(tip_parent, hud_parent);
    assert_eq!(strip_parent, hud_parent);
    let tip_texts = collect_subtree_texts_checked(app.world(), tip_entity);
    assert!(tip_texts.iter().all(|t| t.is_ascii()));

    let readout = {
        let mut q = app
            .world_mut()
            .query_filtered::<&Text, With<TabletopQuickHelpReadoutMarker>>();
        q.single(app.world()).expect("quick help readout").0.clone()
    };
    assert!(readout.contains(phase_quick_help_tip(PhaseStop::Main1)));
    assert!(readout.contains("Card Hover: Mana "));
    assert!(readout.contains("Type: Creature -- Human Soldier"));
    assert!(readout.contains("Keywords: "));

    // Clicking again hides the strip cleanly.
    click_action(&mut app, ArenaButtonAction::ToggleTabletopQuickHelp);
    assert_eq!(
        app.world_mut()
            .query_filtered::<Entity, With<TabletopQuickHelpTooltipMarker>>()
            .iter(app.world())
            .count(),
        0
    );
}
