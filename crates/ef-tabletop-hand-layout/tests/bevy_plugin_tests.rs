#![cfg(feature = "bevy-plugin")]

use std::time::Duration;

use avian3d::prelude::{Collider, RigidBody};
use bevy::MinimalPlugins;
use bevy::app::{App, FixedUpdate};
use bevy::camera::NormalizedRenderTarget;
use bevy::math::Vec2;
use bevy::picking::backend::HitData;
use bevy::picking::events::{Pointer, PointerDragDrop, PointerDragStart, PointerOut, PointerOver};
use bevy::picking::pointer::{Location, PointerButton, PointerId};
use bevy::prelude::Vec3;
use bevy::time::{Fixed, Time};
use bevy::transform::components::Transform;
use ef_tabletop_hand_layout::{
    HandCardInput, HandCardSpringLift, HandLayoutSyncEvent, TabletopHandLayoutBevyPlugin,
    TabletopHandLayoutResource, TimingWindow, TurnContext, spawn_hand_card_slab,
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
                width: 1920,
                height: 1080,
            },
            position: Vec2::ZERO,
        },
    )
}

#[test]
fn hand_layout_plugin_spawns_avian_slab_and_steps_spring_lift_on_hover_drag() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TabletopHandLayoutBevyPlugin));

    let land = HandCardInput::land("land-1", "Astral Plains");
    let card_entity = spawn_hand_card_slab(&mut app.world_mut().commands(), land.clone());
    app.world_mut().flush();

    assert!(app.world().get::<RigidBody>(card_entity).is_some());
    assert!(app.world().get::<Collider>(card_entity).is_some());

    app.world_mut().write_message(HandLayoutSyncEvent {
        hand: vec![land],
        command_zone_card: None,
        turn_context: TurnContext {
            timing_window: TimingWindow::SorceryMainEmptyStack,
            land_drops_remaining: 1,
            available_life: 40,
            mana_sources: Vec::new(),
        },
    });
    app.update();

    app.world_mut().trigger(PointerOver {
        entity: card_entity,
        pointer: make_pointer(),
        hit: make_hit(),
    });
    app.update();

    {
        let res = app.world().resource::<TabletopHandLayoutResource>();
        assert_eq!(res.last_hovered_card_id.as_deref(), Some("land-1"));
        let spring = app.world().get::<HandCardSpringLift>(card_entity).unwrap();
        assert!(spring.hovered);
        assert!(spring.target_lift_y > 0.04);
    }

    app.world_mut()
        .resource_mut::<Time<Fixed>>()
        .advance_by(Duration::from_millis(100));
    app.world_mut().run_schedule(FixedUpdate);
    app.update();

    let y_after_hover = app
        .world()
        .get::<Transform>(card_entity)
        .unwrap()
        .translation
        .y;
    assert!(y_after_hover > 0.0);

    app.world_mut().trigger(PointerDragStart {
        entity: card_entity,
        pointer: make_pointer(),
        button: PointerButton::Primary,
        hit: make_hit(),
    });
    app.update();

    assert!(
        app.world()
            .get::<HandCardSpringLift>(card_entity)
            .unwrap()
            .dragged
    );

    app.world_mut().trigger(PointerDragDrop {
        entity: card_entity,
        pointer: make_pointer(),
        button: PointerButton::Primary,
        dropped: card_entity,
        hit: make_hit(),
    });
    app.update();

    assert!(
        !app.world()
            .get::<HandCardSpringLift>(card_entity)
            .unwrap()
            .dragged
    );

    app.world_mut().trigger(PointerOut {
        entity: card_entity,
        pointer: make_pointer(),
        hit: make_hit(),
    });
    app.update();

    assert!(
        !app.world()
            .get::<HandCardSpringLift>(card_entity)
            .unwrap()
            .hovered
    );
}
