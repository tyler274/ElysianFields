#![cfg(feature = "bevy-plugin")]

use bevy::app::App;
use bevy::camera::NormalizedRenderTarget;
use bevy::feathers::theme::UiTheme;
use bevy::picking::backend::HitData;
use bevy::picking::events::{Pointer, PointerClick, PointerOut, PointerOver};
use bevy::picking::pointer::{Location, PointerButton, PointerId};
use bevy::prelude::Vec3;
use bevy::ui::widget::Text;
use ef_stack_trigger_ux::{
    PriorityHoldMode, SeatId, StackHeaderText, StackItemInput, StackItemKind, StackItemRow,
    StackPushItemEvent, StackResolveButton, StackResolveTopEvent, StackSetHoldModeEvent,
    StackTowerRoot, StackTriggerHudBevyPlugin, StackTriggerHudState,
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
fn stack_trigger_hud_plugin_registers_and_syncs_lifo_rows() {
    let mut app = App::new();
    app.add_plugins(StackTriggerHudBevyPlugin);
    app.update();

    assert!(app.world().contains_resource::<UiTheme>());
    assert_eq!(
        app.world_mut()
            .query::<&StackTowerRoot>()
            .iter(app.world())
            .count(),
        1
    );

    let bolt = StackItemInput {
        source_name: "Lightning Bolt".to_owned(),
        ability_key: None,
        controller_seat: SeatId(0),
        kind: StackItemKind::Spell,
        targets: Vec::new(),
        modal_summary: None,
        x_value: None,
        mana_value_paid: Some(1),
        rules_tag: None,
        copied_from: None,
    };
    let counter = StackItemInput {
        source_name: "Counterspell".to_owned(),
        ability_key: None,
        controller_seat: SeatId(1),
        kind: StackItemKind::Spell,
        targets: Vec::new(),
        modal_summary: None,
        x_value: None,
        mana_value_paid: Some(2),
        rules_tag: None,
        copied_from: None,
    };

    app.world_mut()
        .write_message(StackPushItemEvent { input: bolt });
    app.world_mut()
        .write_message(StackPushItemEvent { input: counter });
    app.world_mut().write_message(StackSetHoldModeEvent {
        mode: PriorityHoldMode::FullControlThisPhase,
    });
    app.update();

    let rows: Vec<_> = app
        .world_mut()
        .query::<(bevy::ecs::entity::Entity, &StackItemRow)>()
        .iter(app.world())
        .map(|(e, r)| (e, r.clone()))
        .collect();
    assert_eq!(rows.len(), 2);

    let top_row = rows.iter().find(|(_, r)| r.depth_from_top == 0).unwrap();
    let header_text = app
        .world_mut()
        .query::<(&Text, &StackHeaderText)>()
        .iter(app.world())
        .next()
        .unwrap()
        .0
        .0
        .clone();
    assert!(header_text.contains("Stack (2)"));
    assert!(header_text.contains("FullControlThisPhase"));

    // Hover, exit, and click the top stack row via picking observers.
    let top_row_id = top_row.1.item_id;
    app.world_mut().trigger(PointerOver {
        entity: top_row.0,
        pointer: make_pointer(),
        hit: make_hit(),
    });
    app.update();
    assert_eq!(
        app.world()
            .resource::<StackTriggerHudState>()
            .hovered_item_id,
        Some(top_row_id)
    );

    let rebuilt_top_entity = app
        .world_mut()
        .query::<(bevy::ecs::entity::Entity, &StackItemRow)>()
        .iter(app.world())
        .find(|(_, r)| r.item_id == top_row_id)
        .unwrap()
        .0;
    app.world_mut().trigger(PointerOut {
        entity: rebuilt_top_entity,
        pointer: make_pointer(),
        hit: make_hit(),
    });
    app.world_mut().trigger(PointerClick {
        entity: rebuilt_top_entity,
        pointer: make_pointer(),
        button: PointerButton::Primary,
        hit: make_hit(),
        duration: std::time::Duration::from_millis(20),
        count: 1,
    });
    app.update();
    assert_eq!(
        app.world()
            .resource::<StackTriggerHudState>()
            .hovered_item_id,
        None
    );
    assert_eq!(
        app.world()
            .resource::<StackTriggerHudState>()
            .selected_item_id,
        Some(top_row_id)
    );

    // Click Resolve Top button via picking observer.
    let resolve_entity = app
        .world_mut()
        .query::<(bevy::ecs::entity::Entity, &StackResolveButton)>()
        .iter(app.world())
        .next()
        .unwrap()
        .0;
    app.world_mut().trigger(PointerClick {
        entity: resolve_entity,
        pointer: make_pointer(),
        button: PointerButton::Primary,
        hit: make_hit(),
        duration: std::time::Duration::from_millis(20),
        count: 1,
    });
    app.update();
    assert_eq!(
        app.world()
            .resource::<StackTriggerHudState>()
            .snapshot
            .total_items,
        1
    );

    // Resolve remaining item via message.
    app.world_mut().write_message(StackResolveTopEvent);
    app.update();
    assert_eq!(
        app.world()
            .resource::<StackTriggerHudState>()
            .snapshot
            .total_items,
        0
    );
}

fn collect_sorted_ui_texts(app: &mut App) -> Vec<String> {
    let mut texts: Vec<String> = app
        .world_mut()
        .query::<&Text>()
        .iter(app.world())
        .map(|t| t.0.clone())
        .collect();
    texts.sort();
    texts
}

fn run_stack_hud_snapshot() -> (Vec<String>, String) {
    let mut app = App::new();
    app.add_plugins(StackTriggerHudBevyPlugin);
    app.update();

    app.world_mut().write_message(StackPushItemEvent {
        input: StackItemInput {
            source_name: "Lightning Bolt".to_owned(),
            ability_key: None,
            controller_seat: SeatId(0),
            kind: StackItemKind::Spell,
            targets: Vec::new(),
            modal_summary: None,
            x_value: None,
            mana_value_paid: Some(1),
            rules_tag: None,
            copied_from: None,
        },
    });
    app.world_mut().write_message(StackPushItemEvent {
        input: StackItemInput {
            source_name: "Counterspell".to_owned(),
            ability_key: None,
            controller_seat: SeatId(1),
            kind: StackItemKind::Spell,
            targets: Vec::new(),
            modal_summary: None,
            x_value: None,
            mana_value_paid: Some(2),
            rules_tag: None,
            copied_from: None,
        },
    });
    app.world_mut().write_message(StackSetHoldModeEvent {
        mode: PriorityHoldMode::FullControlThisPhase,
    });
    app.update();

    let texts = collect_sorted_ui_texts(&mut app);
    let digest = app
        .world()
        .resource::<StackTriggerHudState>()
        .controller
        .state_digest();
    (texts, digest)
}

#[test]
fn stack_trigger_hud_ui_texts_are_ascii_safe_and_deterministic() {
    let (texts_a, digest_a) = run_stack_hud_snapshot();
    let (texts_b, digest_b) = run_stack_hud_snapshot();

    assert_eq!(digest_a, digest_b);
    assert_eq!(texts_a, texts_b);
    assert!(!texts_a.is_empty());
    for label in &texts_a {
        assert!(
            label.is_ascii(),
            "non-ASCII Bevy Text label in stack trigger HUD: {label:?}"
        );
    }
    assert!(
        texts_a
            .iter()
            .any(|t| t == "Stack (2) | Mode: FullControlThisPhase | Respond: true")
    );
    assert!(
        texts_a
            .iter()
            .any(|t| t.contains("Counterspell (Spell) [NEXT]"))
    );
}
