#![cfg(feature = "bevy-plugin")]

use std::time::Duration;

use bevy::MinimalPlugins;
use bevy::animation::AnimationPlayer;
use bevy::app::{App, FixedUpdate};
use bevy::time::{Fixed, Time};
use bevy::transform::components::Transform;
use bevy::ui::{Display, Node};
use ef_turn_phase_cinema_ux::{
    BannerKind, CinemaAdvancePhaseEvent, CinemaBannerUiNode, CinemaCardFlipAnimation,
    CinemaEnqueueBannerEvent, CinemaReducedMotionEvent, CinemaSpawnFlightEvent, FlightKind,
    PhaseRailStep, TurnPhaseCinemaBevyPlugin, TurnPhaseCinemaResource,
};

#[test]
fn turn_phase_cinema_plugin_drives_ui_banner_and_phase_rail() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TurnPhaseCinemaBevyPlugin));
    app.update();

    app.world_mut().write_message(CinemaEnqueueBannerEvent {
        kind: BannerKind::YourTurn { turn_number: 3 },
    });
    app.world_mut().write_message(CinemaAdvancePhaseEvent {
        next_step: PhaseRailStep::DeclareAttackers,
        priority_seat: Some(1),
    });
    app.update();

    {
        let cinema = app.world().resource::<TurnPhaseCinemaResource>();
        assert_eq!(
            cinema.state.phase_rail.active_step,
            PhaseRailStep::DeclareAttackers
        );
        assert_eq!(cinema.state.phase_rail.priority_seat, 1);
    }

    let mut q = app.world_mut().query::<(&CinemaBannerUiNode, &Node)>();
    let (banner_ui, node) = q.single(app.world()).expect("banner UI node spawned");
    assert_eq!(banner_ui.headline, "YOUR TURN - TURN 3");
    assert!(banner_ui.headline.is_ascii());
    assert!(banner_ui.subtitle.is_ascii());
    assert_eq!(node.display, Display::Flex);

    app.world_mut()
        .resource_mut::<Time<Fixed>>()
        .advance_by(Duration::from_millis(200));
    app.world_mut().run_schedule(FixedUpdate);
    app.update();

    assert!(
        app.world()
            .resource::<TurnPhaseCinemaResource>()
            .fixed_ticks
            >= 1
    );

    app.world_mut()
        .write_message(CinemaReducedMotionEvent { enabled: true });
    app.update();
    assert!(
        app.world()
            .resource::<TurnPhaseCinemaResource>()
            .state
            .reduced_motion
    );
}

#[test]
fn turn_phase_cinema_plugin_eases_card_flip_and_spawns_flight() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TurnPhaseCinemaBevyPlugin));

    let flip_entity = app
        .world_mut()
        .spawn((
            CinemaCardFlipAnimation::new(true, 400),
            AnimationPlayer::default(),
            Transform::default(),
        ))
        .id();

    app.world_mut().write_message(CinemaSpawnFlightEvent {
        card_id: "card-1".to_owned(),
        card_name: "Starlight Rail".to_owned(),
        owner_seat: 0,
        kind: FlightKind::LibraryToHand,
        duration_ms: Some(300),
    });
    app.update();

    let start_angle = app
        .world()
        .get::<CinemaCardFlipAnimation>(flip_entity)
        .unwrap()
        .angle_rad;
    assert!((start_angle - std::f32::consts::PI).abs() < 1e-4);

    app.world_mut()
        .resource_mut::<Time<Fixed>>()
        .advance_by(Duration::from_millis(200));
    app.world_mut().run_schedule(FixedUpdate);
    app.update();

    let flip = app
        .world()
        .get::<CinemaCardFlipAnimation>(flip_entity)
        .unwrap();
    assert!(flip.animation_player_attached);
    assert!(flip.angle_rad < start_angle);
}
