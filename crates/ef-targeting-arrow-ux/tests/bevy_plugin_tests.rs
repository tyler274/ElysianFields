#![cfg(feature = "bevy-plugin")]

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::camera::NormalizedRenderTarget;
use bevy::ecs::message::Messages;
use bevy::picking::backend::HitData;
use bevy::picking::events::{Pointer, PointerClick, PointerOut, PointerOver};
use bevy::picking::pointer::{Location, PointerButton, PointerId};
use bevy::prelude::Vec3;
use ef_targeting_arrow_ux::{
    ArrowKind, ArrowLinkRequest, Point2i, TargetArrowSelectedEvent, TargetCandidate,
    TargetHighlightState, TargetQuery, TargetableAnchor, TargetingArrowBevyPlugin,
    TargetingArrowClearEvent, TargetingArrowHoverEvent, TargetingArrowSetLinksEvent,
    TargetingArrowState, ZoneKind,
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
            position: bevy::math::Vec2::ZERO,
        },
    )
}

#[test]
fn targeting_arrow_plugin_registers_and_processes_link_and_clear_events() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TargetingArrowBevyPlugin));
    app.update();

    assert!(app.world().contains_resource::<TargetingArrowState>());
    assert!(
        app.world()
            .resource::<TargetingArrowState>()
            .overlay
            .arrows
            .is_empty()
    );

    let req = ArrowLinkRequest {
        source_id: 1,
        source_label: "Lightning Bolt".to_owned(),
        source_anchor: Point2i::new(400, 900),
        target_id: 42,
        target_label: "Grizzly Bears".to_owned(),
        target_anchor: Point2i::new(960, 300),
        kind: ArrowKind::SpellTarget,
        order_index: Some(1),
        highlight: TargetHighlightState::Legal,
        tooltip: "Legal target".to_owned(),
        ward_warning: None,
    };

    app.world_mut().write_message(TargetingArrowSetLinksEvent {
        requests: vec![req],
        evaluations: vec![],
        query: Some(TargetQuery::new(1, 0)),
    });
    app.update();

    let state = app.world().resource::<TargetingArrowState>();
    assert_eq!(state.overlay.arrows.len(), 1);
    assert!(!state.overlay.is_cleared);
    let digest_before_clear = state.overlay.digest_hex.clone();
    assert_eq!(digest_before_clear.len(), 16);

    app.world_mut().write_message(TargetingArrowClearEvent);
    app.update();

    let state = app.world().resource::<TargetingArrowState>();
    assert!(state.overlay.is_cleared);
    assert!(state.overlay.arrows.is_empty());
    assert_eq!(state.overlay.clear_duration_ms, 0);
}

#[test]
fn targeting_arrow_picking_observers_update_hover_and_selection() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TargetingArrowBevyPlugin));

    let mut candidate = TargetCandidate::new(
        42,
        "Ward Sentinel",
        ZoneKind::Battlefield,
        1,
        Point2i::new(960, 300),
    );
    candidate.has_hexproof = true;

    let entity = app
        .world_mut()
        .spawn(TargetableAnchor {
            object_id: 42,
            candidate,
            height_mm: 20,
        })
        .id();

    let req = ArrowLinkRequest {
        source_id: 1,
        source_label: "Removal".to_owned(),
        source_anchor: Point2i::new(400, 900),
        target_id: 42,
        target_label: "Ward Sentinel".to_owned(),
        target_anchor: Point2i::new(960, 300),
        kind: ArrowKind::SpellTarget,
        order_index: None,
        highlight: TargetHighlightState::Illegal,
        tooltip: "Hexproof".to_owned(),
        ward_warning: None,
    };

    app.world_mut().write_message(TargetingArrowSetLinksEvent {
        requests: vec![req],
        evaluations: vec![],
        query: Some(TargetQuery::new(1, 0)),
    });
    app.update();

    app.world_mut().trigger(PointerOver {
        entity,
        pointer: make_pointer(),
        hit: make_hit(),
    });
    app.update();

    let state = app.world().resource::<TargetingArrowState>();
    assert_eq!(state.hovered_object_id, Some(42));
    assert!(state.overlay.arrows[0].is_hovered);

    app.world_mut().trigger(PointerClick {
        entity,
        pointer: make_pointer(),
        button: PointerButton::Primary,
        hit: make_hit(),
        duration: std::time::Duration::from_millis(40),
        count: 1,
    });
    app.update();

    assert_eq!(
        app.world()
            .resource::<TargetingArrowState>()
            .selected_object_id,
        Some(42)
    );

    let hover_count = {
        let reader = app.world().resource::<Messages<TargetingArrowHoverEvent>>();
        let mut cursor = reader.get_cursor();
        cursor.read(reader).count()
    };
    assert_eq!(hover_count, 1);

    let selected_events: Vec<_> = {
        let reader = app.world().resource::<Messages<TargetArrowSelectedEvent>>();
        let mut cursor = reader.get_cursor();
        cursor.read(reader).cloned().collect()
    };
    assert_eq!(selected_events.len(), 1);
    assert_eq!(
        selected_events[0].state,
        Some(TargetHighlightState::Illegal)
    );

    app.world_mut().trigger(PointerOut {
        entity,
        pointer: make_pointer(),
        hit: make_hit(),
    });
    app.update();

    assert_eq!(
        app.world()
            .resource::<TargetingArrowState>()
            .hovered_object_id,
        None
    );
}
