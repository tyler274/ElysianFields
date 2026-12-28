#![cfg(feature = "bevy-plugin")]

use std::collections::BTreeMap;

use bevy::app::App;
use bevy::camera::NormalizedRenderTarget;
use bevy::feathers::theme::UiTheme;
use bevy::picking::backend::HitData;
use bevy::picking::events::{Pointer, PointerClick};
use bevy::picking::pointer::{Location, PointerButton, PointerId};
use bevy::prelude::Vec3;
use bevy::ui::widget::Text;
use ef_sideboard_bo3_ux::{
    Bo3Phase, CardMeta, CardType, DeckPool, GameOutcomeKind, LegalityConfig, PlayDrawChoice,
    SeatId, SideboardBo3BevyPlugin, SideboardBo3HudState, SideboardCardButton,
    SideboardChoosePlayDrawEvent, SideboardHudRoot, SideboardInitMatchEvent,
    SideboardRecordGameResultEvent, SideboardSubmitEvent, SideboardSwapPairEvent,
    SideboardTickTimerEvent, SideboardTimerText, SideboardUndoButton,
};

fn make_hit() -> HitData {
    HitData::new(
        bevy::ecs::entity::Entity::PLACEHOLDER,
        1.0,
        Some(Vec3::ZERO),
        Some(Vec3::Y),
    )
}

fn make_pointer() -> Pointer {
    Pointer::new(
        PointerId::Mouse,
        Location {
            target: NormalizedRenderTarget::None {
                width: 1280,
                height: 720,
            },
            position: bevy::math::Vec2::ZERO,
        },
    )
}

#[test]
fn sideboard_bo3_plugin_runs_swap_undo_timer_and_submit_flow() {
    let mut app = App::new();
    app.add_plugins(SideboardBo3BevyPlugin);
    app.update();

    assert!(app.world().contains_resource::<UiTheme>());
    assert_eq!(
        app.world_mut()
            .query::<&SideboardHudRoot>()
            .iter(app.world())
            .count(),
        1
    );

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

    app.world_mut().write_message(SideboardInitMatchEvent {
        seat_a_registered: pool.clone(),
        seat_b_registered: pool,
        catalog,
        game1_chooser: SeatId::SeatA,
        config: Some(cfg),
        timer_duration_ms: Some(120_000),
    });
    app.update();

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
            reason: "aggro win".to_owned(),
        });
    app.update();

    assert_eq!(
        app.world_mut()
            .query::<&SideboardCardButton>()
            .iter(app.world())
            .count(),
        3
    );

    // Swap pair + tick 15s timer.
    app.world_mut().write_message(SideboardSwapPairEvent {
        seat: SeatId::SeatA,
        out_card: "Lightning Bolt".to_owned(),
        in_card: "Rest in Peace".to_owned(),
        count: 1,
    });
    app.world_mut()
        .write_message(SideboardTickTimerEvent { delta_ms: 15_000 });
    app.update();

    let timer_label = app
        .world_mut()
        .query::<(&Text, &SideboardTimerText)>()
        .iter(app.world())
        .next()
        .unwrap()
        .0
        .0
        .clone();
    assert_eq!(timer_label, "Timer: 01:45");

    // Click Undo button via picking observer.
    let undo_entity = app
        .world_mut()
        .query::<(bevy::ecs::entity::Entity, &SideboardUndoButton)>()
        .iter(app.world())
        .next()
        .unwrap()
        .0;
    app.world_mut().trigger(PointerClick {
        entity: undo_entity,
        pointer: make_pointer(),
        button: PointerButton::Primary,
        hit: make_hit(),
        duration: std::time::Duration::from_millis(20),
        count: 1,
    });
    app.update();
    assert_eq!(
        app.world()
            .resource::<SideboardBo3HudState>()
            .controller
            .as_ref()
            .unwrap()
            .seat(SeatId::SeatA)
            .current
            .mainboard
            .get("Lightning Bolt")
            .copied(),
        Some(2)
    );

    // Submit both seats to advance to Game 2 PlayDrawChoice (loser SeatB chooses).
    app.world_mut().write_message(SideboardSubmitEvent {
        seat: SeatId::SeatA,
    });
    app.world_mut().write_message(SideboardSubmitEvent {
        seat: SeatId::SeatB,
    });
    app.update();
    assert!(matches!(
        app.world()
            .resource::<SideboardBo3HudState>()
            .controller
            .as_ref()
            .unwrap()
            .phase,
        Bo3Phase::PlayDrawChoice {
            upcoming_game: 2,
            chooser: SeatId::SeatB
        }
    ));
}
