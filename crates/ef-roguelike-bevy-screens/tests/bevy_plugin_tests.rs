#![cfg(feature = "bevy-plugin")]

use bevy::app::App;
use bevy::feathers::theme::UiTheme;
use bevy::state::state::State;
use bevy::ui::{BackgroundColor, widget::Text};
use ef_commander_live_session::DeckId;
use ef_divergent_roguelike_session::{DivergentRunSession, RunConfig};
use ef_pvpve_raccoon_mode::{
    BetrayalGuard, DEFAULT_BETRAY_HP_THRESHOLD_PCT, RaccoonRaidSession, SeatId, SeatSetup,
    TrashPandaAgenda,
};
use ef_roguelike_bevy_screens::{
    ActiveScreen, RoguelikeHeaderText, RoguelikeRaidHudPanel, RoguelikeScreenActionEvent,
    RoguelikeScreenState, RoguelikeScreensBevyPlugin, RoguelikeScreensResource,
    RoguelikeScreensState, RoguelikeStatusText, RoguelikeUiRoot, ScreensAction,
};

fn build_screens_state() -> RoguelikeScreensState {
    let run = DivergentRunSession::new(RunConfig::solo(0xCAFE_0001, DeckId::BelobogCitadel))
        .expect("valid solo run");
    let setups = vec![
        SeatSetup {
            seat: SeatId(0),
            name: "Stelle".to_owned(),
            max_hp: 40,
            starting_fragments: 10,
            agenda: TrashPandaAgenda::BetrayWhenBossBelowHpPct {
                hp_pct_threshold: DEFAULT_BETRAY_HP_THRESHOLD_PCT,
            },
        },
        SeatSetup {
            seat: SeatId(1),
            name: "March 7th".to_owned(),
            max_hp: 40,
            starting_fragments: 10,
            agenda: TrashPandaAgenda::SurviveAsLoyalTrailblazer,
        },
    ];
    let raid = RaccoonRaidSession::new(
        "bevy-plugin-raid",
        setups,
        "Lordly Trashcan Prime",
        100,
        0,
        BetrayalGuard::default(),
    )
    .expect("valid raid");
    RoguelikeScreensState::new(run, Some(raid))
}

#[test]
fn plugin_registers_and_ticks_cleanly_without_attached_session() {
    let mut app = App::new();
    app.add_plugins(RoguelikeScreensBevyPlugin);
    for _ in 0..5 {
        app.update();
    }

    assert!(app.world().contains_resource::<UiTheme>());
    assert_eq!(
        *app.world().resource::<State<RoguelikeScreenState>>().get(),
        RoguelikeScreenState::StarMap
    );

    let world = app.world_mut();
    let mut root_q = world.query::<(&RoguelikeUiRoot, &BackgroundColor)>();
    assert_eq!(root_q.iter(world).count(), 1);
}

#[test]
fn plugin_transitions_screens_and_updates_feathers_ui_panels() {
    let mut app = App::new();
    app.add_plugins(RoguelikeScreensBevyPlugin);
    app.insert_resource(RoguelikeScreensResource::new(build_screens_state()));
    app.update();

    for (screen, expected_state) in [
        (
            ActiveScreen::BlessingDraft,
            RoguelikeScreenState::BlessingDraft,
        ),
        (ActiveScreen::ShopRespite, RoguelikeScreenState::ShopRespite),
        (ActiveScreen::Occurrence, RoguelikeScreenState::Occurrence),
        (
            ActiveScreen::RaccoonRaidHud,
            RoguelikeScreenState::RaccoonRaidHud,
        ),
    ] {
        app.world_mut()
            .write_message(RoguelikeScreenActionEvent(ScreensAction::SwitchScreen {
                screen,
            }));
        app.update();
        app.update();
        assert_eq!(
            *app.world().resource::<State<RoguelikeScreenState>>().get(),
            expected_state
        );
    }

    let world = app.world_mut();
    let mut header_q = world.query::<(&RoguelikeHeaderText, &Text)>();
    assert!(
        header_q
            .single(world)
            .expect("header text")
            .1
            .0
            .contains("RaccoonRaidHud")
    );
    let mut status_q = world.query::<(&RoguelikeStatusText, &Text)>();
    assert!(
        status_q
            .single(world)
            .expect("status text")
            .1
            .0
            .contains("Digest:")
    );
    let mut raid_q = world.query::<(&RoguelikeRaidHudPanel, &Text)>();
    assert!(
        raid_q
            .single(world)
            .expect("raid panel")
            .1
            .0
            .contains("Lordly Trashcan Prime")
    );
}
