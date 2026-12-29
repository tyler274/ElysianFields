use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::camera::NormalizedRenderTarget;
use bevy::math::Vec3;
use bevy::picking::backend::HitData;
use bevy::picking::events::{Pointer, PointerClick};
use bevy::picking::pointer::{Location, PointerButton, PointerId};
use ef_interactive_tutorial_flow::{
    HintTier, InteractiveTutorialBevyPlugin, InteractiveTutorialState, PlayerStepCommand,
    TutorialChapterId, TutorialSpotlightAnchor, TutorialSpotlightClickedEvent,
    TutorialStartChapterEvent, TutorialSubmitCommandEvent,
};

#[test]
fn tutorial_plugin_drives_spotlight_hints_undo_and_picking() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, InteractiveTutorialBevyPlugin));
    app.update();

    app.world_mut().write_message(TutorialStartChapterEvent {
        chapter: TutorialChapterId::LandsManaCasting,
    });
    app.update();

    let state = app.world().resource::<InteractiveTutorialState>();
    assert!(state.last_error.is_none());
    assert_eq!(
        state.engine.current_chapter(),
        Some(TutorialChapterId::LandsManaCasting)
    );
    let target_widget = state
        .active_spotlight
        .as_ref()
        .unwrap()
        .target_widget_id
        .clone();

    let anchor_entity = app
        .world_mut()
        .spawn(TutorialSpotlightAnchor::new(
            target_widget.clone(),
            Vec3::new(0.0, 0.2, 1.5),
            0.35,
        ))
        .id();

    // Trigger a picking click event on the spotlighted anchor.
    app.world_mut().trigger(PointerClick {
        entity: anchor_entity,
        pointer: Pointer::new(
            PointerId::Mouse,
            Location {
                target: NormalizedRenderTarget::None {
                    width: 1280,
                    height: 720,
                },
                position: bevy::math::Vec2::ZERO,
            },
        ),
        button: PointerButton::Primary,
        hit: HitData::new(anchor_entity, 1.0, Some(Vec3::ZERO), Some(Vec3::Y)),
        duration: std::time::Duration::from_millis(50),
        count: 1,
    });
    let state = app.world().resource::<InteractiveTutorialState>();
    assert_eq!(
        state.last_clicked_widget_id.as_deref(),
        Some(target_widget.as_str())
    );
    let _ = app
        .world()
        .resource::<bevy::ecs::message::Messages<TutorialSpotlightClickedEvent>>();

    // Request escalating hints (Nudge -> Specific -> ShowExactClick).
    app.world_mut().write_message(TutorialSubmitCommandEvent {
        command: PlayerStepCommand::RequestHint,
    });
    app.update();
    assert_eq!(
        app.world().resource::<InteractiveTutorialState>().hint_tier,
        HintTier::Nudge
    );

    app.world_mut().write_message(TutorialSubmitCommandEvent {
        command: PlayerStepCommand::RequestHint,
    });
    app.update();
    assert_eq!(
        app.world().resource::<InteractiveTutorialState>().hint_tier,
        HintTier::Specific
    );

    app.world_mut().write_message(TutorialSubmitCommandEvent {
        command: PlayerStepCommand::RequestHint,
    });
    app.update();
    assert_eq!(
        app.world().resource::<InteractiveTutorialState>().hint_tier,
        HintTier::ShowExactClick
    );
}
