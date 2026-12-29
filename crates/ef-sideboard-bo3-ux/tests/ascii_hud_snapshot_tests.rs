#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_sideboard_bo3_ux::{
    Bo3SideboardController, CardMeta, CardType, DeckPool, GameOutcomeKind, LegalityConfig,
    PlayDrawChoice, SeatId, showcase_sideboard_bo3_ux, showcase_sideboard_bo3_ux_json,
};

fn assert_ascii_safe(label: &str, text: &str) {
    assert!(
        text.is_ascii(),
        "{label} must be pure ASCII for Bevy default_font (got {text:?})"
    );
}

fn minimal_controller() -> Bo3SideboardController {
    let mut catalog = BTreeMap::new();
    catalog.insert("Plains".to_owned(), CardMeta::basic_land("Plains"));
    catalog.insert(
        "Lightning Bolt".to_owned(),
        CardMeta::spell("Lightning Bolt", "{R}", 1, vec![CardType::Instant], vec![]),
    );
    catalog.insert(
        "Rest in Peace".to_owned(),
        CardMeta::spell(
            "Rest in Peace",
            "{1}{W}",
            2,
            vec![CardType::Enchantment],
            vec![],
        ),
    );

    let mut mainboard = BTreeMap::new();
    mainboard.insert("Plains".to_owned(), 2);
    mainboard.insert("Lightning Bolt".to_owned(), 2);
    let mut sideboard = BTreeMap::new();
    sideboard.insert("Rest in Peace".to_owned(), 2);
    let pool = DeckPool::new(mainboard, sideboard, None);

    let cfg = LegalityConfig {
        min_mainboard_size: 4,
        max_sideboard_size: 15,
        max_copies_per_card: 4,
    };
    Bo3SideboardController::new(pool.clone(), pool, catalog, SeatId::SeatA)
        .with_config(cfg, 120_000)
}

#[test]
fn score_banner_all_phases_are_pure_ascii_and_exact() {
    let mut ctrl = minimal_controller();

    let g1_choice = ctrl.score_banner();
    assert_ascii_safe("PlayDrawChoice banner", &g1_choice);
    assert_eq!(g1_choice, "Bo3 0-0 | Game 1 Play/Draw (SeatA)");

    ctrl.choose_play_or_draw(SeatId::SeatA, PlayDrawChoice::Play)
        .expect("g1 play");
    let g1_ready = ctrl.score_banner();
    assert_ascii_safe("ReadyToPlayGame banner", &g1_ready);
    assert_eq!(g1_ready, "Bo3 0-0 | Game 1 Ready (SeatA on the Play)");

    ctrl.record_game_result(GameOutcomeKind::Draw, 10, "time")
        .expect("draw");
    let draw_sb = ctrl.score_banner();
    assert_ascii_safe("Draw Sideboarding banner", &draw_sb);
    assert_eq!(draw_sb, "Bo3 0-0-1 | Game 2 Sideboarding | 02:00");

    ctrl.submit(SeatId::SeatA).expect("sub a");
    ctrl.submit(SeatId::SeatB).expect("sub b");
    ctrl.choose_play_or_draw(SeatId::SeatA, PlayDrawChoice::Draw)
        .expect("g2 draw");
    ctrl.record_game_result(
        GameOutcomeKind::Win {
            winner: SeatId::SeatA,
        },
        6,
        "beatdown",
    )
    .expect("g2 win");
    ctrl.submit(SeatId::SeatA).expect("sub a2");
    ctrl.submit(SeatId::SeatB).expect("sub b2");
    ctrl.choose_play_or_draw(SeatId::SeatB, PlayDrawChoice::Play)
        .expect("g3 play");
    ctrl.record_game_result(
        GameOutcomeKind::Win {
            winner: SeatId::SeatA,
        },
        8,
        "burn",
    )
    .expect("match win");
    let complete = ctrl.score_banner();
    assert_ascii_safe("MatchComplete banner", &complete);
    assert_eq!(complete, "Bo3 2-0-1 | Match Complete (SeatA Wins)");
}

#[test]
fn sideboard_showcase_snapshot_is_deterministic_and_ascii() {
    let a = showcase_sideboard_bo3_ux();
    let b = showcase_sideboard_bo3_ux();
    assert_eq!(a, b);

    let json = showcase_sideboard_bo3_ux_json();
    assert_ascii_safe("showcase_sideboard_bo3_ux_json", &json);
    assert_ascii_safe("final_banner", &a.final_banner);
    assert_eq!(a.final_banner, "Bo3 0-1 | Game 2 Ready (SeatA on the Play)");
    assert_eq!(a.state_digest.len(), 16);
    assert_eq!(a.showcase_digest.len(), 16);
    assert!(json.contains(&a.showcase_digest));
}

#[cfg(feature = "bevy-plugin")]
#[test]
fn bevy_plugin_hud_texts_are_ascii_and_deterministic() {
    use bevy::app::App;
    use bevy::ui::widget::Text;
    use ef_sideboard_bo3_ux::{
        SideboardBo3BevyPlugin, SideboardBo3HudState, SideboardChoosePlayDrawEvent,
        SideboardInitMatchEvent, SideboardRecordGameResultEvent, SideboardTickTimerEvent,
    };

    let capture = || {
        let mut app = App::new();
        app.add_plugins(SideboardBo3BevyPlugin);
        app.update();

        let mut idle_texts: Vec<String> = app
            .world_mut()
            .query::<&Text>()
            .iter(app.world())
            .map(|t| t.0.clone())
            .collect();
        for text in &idle_texts {
            assert_ascii_safe("idle sideboard Text", text);
        }
        idle_texts.sort();

        let ctrl = minimal_controller();
        let pool = ctrl.seat(SeatId::SeatA).registered.clone();
        let catalog = ctrl.catalog.clone();
        let cfg = ctrl.config;

        app.world_mut().write_message(SideboardInitMatchEvent {
            seat_a_registered: pool.clone(),
            seat_b_registered: pool,
            catalog,
            game1_chooser: SeatId::SeatA,
            config: Some(cfg),
            timer_duration_ms: Some(120_000),
        });
        app.world_mut().write_message(SideboardChoosePlayDrawEvent {
            seat: SeatId::SeatA,
            choice: PlayDrawChoice::Play,
        });
        app.world_mut()
            .write_message(SideboardRecordGameResultEvent {
                outcome: GameOutcomeKind::Win {
                    winner: SeatId::SeatA,
                },
                turns: 5,
                reason: "tempo".to_owned(),
            });
        app.world_mut()
            .write_message(SideboardTickTimerEvent { delta_ms: 15_000 });
        app.update();

        let state = app.world().resource::<SideboardBo3HudState>();
        let score = state.score_label();
        let timer = state.timer_label();
        let banner = state.controller.as_ref().expect("ctrl").score_banner();
        assert_ascii_safe("score_label", &score);
        assert_ascii_safe("timer_label", &timer);
        assert_ascii_safe("controller.score_banner", &banner);

        let mut active_texts: Vec<String> = app
            .world_mut()
            .query::<&Text>()
            .iter(app.world())
            .map(|t| t.0.clone())
            .collect();
        for text in &active_texts {
            assert_ascii_safe("active sideboard Text", text);
        }
        active_texts.sort();
        (idle_texts, score, timer, banner, active_texts)
    };

    let a = capture();
    let b = capture();
    assert_eq!(a, b);
    assert_eq!(a.2, "Timer: 01:45");
    assert_eq!(a.3, "Bo3 1-0 | Game 2 Sideboarding | 01:45");
}
