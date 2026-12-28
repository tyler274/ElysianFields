#![cfg(feature = "bevy-plugin")]

use bevy::app::App;
use bevy::camera::NormalizedRenderTarget;
use bevy::feathers::theme::UiTheme;
use bevy::picking::backend::HitData;
use bevy::picking::events::{Pointer, PointerClick, PointerOver};
use bevy::picking::pointer::{Location, PointerButton, PointerId};
use bevy::prelude::Vec3;
use ef_commander_politics_hud::{
    CommanderPoliticsHudBevyPlugin, CommanderPoliticsHudState, DealKind, PoliticsAcceptDealEvent,
    PoliticsAdvanceTurnButton, PoliticsDamageCell, PoliticsDealRow, PoliticsHudRoot,
    PoliticsProposeDealEvent, PoliticsRecordCombatDamageEvent, PoliticsRecordCommanderDamageEvent,
    PoliticsSeatPanel, PoliticsSetMonarchEvent,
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
fn commander_politics_hud_plugin_tracks_deals_partners_and_archenemy() {
    let mut app = App::new();
    app.add_plugins(CommanderPoliticsHudBevyPlugin);
    app.update();

    assert!(app.world().contains_resource::<UiTheme>());
    assert_eq!(
        app.world_mut()
            .query::<&PoliticsHudRoot>()
            .iter(app.world())
            .count(),
        1
    );
    assert_eq!(
        app.world_mut()
            .query::<&PoliticsSeatPanel>()
            .iter(app.world())
            .count(),
        4
    );

    // Propose and accept truce between Seat 0 and Seat 1.
    app.world_mut().write_message(PoliticsProposeDealEvent {
        proposer_seat: 0,
        counterparty_seat: 1,
        kind: DealKind::NonAggressionTruce { turns: 2 },
    });
    app.world_mut()
        .write_message(PoliticsSetMonarchEvent { seat: 2 });
    app.update();

    let deal_id = app
        .world()
        .resource::<CommanderPoliticsHudState>()
        .snapshot
        .deals[0]
        .id;
    app.world_mut().write_message(PoliticsAcceptDealEvent {
        deal_id,
        actor_seat: 1,
    });
    // Record partner damage on SEPARATE slots 0 and 1 (CR 903.10a).
    app.world_mut()
        .write_message(PoliticsRecordCombatDamageEvent {
            attacker_seat: 2,
            defender_seat: 0,
            amount: 14,
            commander_slot: Some(0),
        });
    app.world_mut()
        .write_message(PoliticsRecordCommanderDamageEvent {
            attacker_seat: 2,
            commander_slot: 1,
            defender_seat: 0,
            amount: 10,
        });
    app.update();

    let cells: Vec<_> = app
        .world_mut()
        .query::<&PoliticsDamageCell>()
        .iter(app.world())
        .copied()
        .collect();
    assert_eq!(cells.len(), 2);
    assert!(
        cells
            .iter()
            .any(|c| c.commander_slot == 0 && c.damage == 14)
    );
    assert!(
        cells
            .iter()
            .any(|c| c.commander_slot == 1 && c.damage == 10)
    );
    assert_eq!(
        app.world_mut()
            .query::<&PoliticsDealRow>()
            .iter(app.world())
            .count(),
        1
    );

    // Hover and click seat panel for Seat 2.
    let seat_2_entity = app
        .world_mut()
        .query::<(bevy::ecs::entity::Entity, &PoliticsSeatPanel)>()
        .iter(app.world())
        .find(|(_, p)| p.seat == 2)
        .unwrap()
        .0;
    app.world_mut().trigger(PointerOver {
        entity: seat_2_entity,
        pointer: make_pointer(),
        hit: make_hit(),
    });
    app.world_mut().trigger(PointerClick {
        entity: seat_2_entity,
        pointer: make_pointer(),
        button: PointerButton::Primary,
        hit: make_hit(),
        duration: std::time::Duration::from_millis(20),
        count: 1,
    });
    app.update();
    assert_eq!(
        app.world()
            .resource::<CommanderPoliticsHudState>()
            .selected_seat,
        Some(2)
    );

    // Advance turn via picking button observer.
    let adv_entity = app
        .world_mut()
        .query::<(bevy::ecs::entity::Entity, &PoliticsAdvanceTurnButton)>()
        .iter(app.world())
        .next()
        .unwrap()
        .0;
    app.world_mut().trigger(PointerClick {
        entity: adv_entity,
        pointer: make_pointer(),
        button: PointerButton::Primary,
        hit: make_hit(),
        duration: std::time::Duration::from_millis(20),
        count: 1,
    });
    app.update();
    assert_eq!(
        app.world()
            .resource::<CommanderPoliticsHudState>()
            .snapshot
            .turn,
        2
    );
}

fn collect_sorted_ui_texts(app: &mut App) -> Vec<String> {
    let mut texts: Vec<String> = app
        .world_mut()
        .query::<&bevy::ui::widget::Text>()
        .iter(app.world())
        .map(|t| t.0.clone())
        .collect();
    texts.sort();
    texts
}

fn run_politics_hud_scenario() -> (Vec<String>, u64) {
    let mut app = App::new();
    app.add_plugins(CommanderPoliticsHudBevyPlugin);
    app.update();

    app.world_mut().write_message(PoliticsProposeDealEvent {
        proposer_seat: 0,
        counterparty_seat: 1,
        kind: DealKind::NonAggressionTruce { turns: 2 },
    });
    app.world_mut()
        .write_message(PoliticsSetMonarchEvent { seat: 2 });
    app.update();

    let deal_id = app
        .world()
        .resource::<CommanderPoliticsHudState>()
        .snapshot
        .deals[0]
        .id;
    app.world_mut().write_message(PoliticsAcceptDealEvent {
        deal_id,
        actor_seat: 1,
    });
    app.world_mut()
        .write_message(PoliticsRecordCombatDamageEvent {
            attacker_seat: 2,
            defender_seat: 0,
            amount: 14,
            commander_slot: Some(0),
        });
    app.world_mut()
        .write_message(PoliticsRecordCommanderDamageEvent {
            attacker_seat: 2,
            commander_slot: 1,
            defender_seat: 0,
            amount: 10,
        });
    app.update();

    let texts = collect_sorted_ui_texts(&mut app);
    let digest = app
        .world()
        .resource::<CommanderPoliticsHudState>()
        .snapshot
        .digest;
    (texts, digest)
}

#[test]
fn commander_politics_hud_ui_texts_are_ascii_safe_and_deterministic() {
    let (texts_a, digest_a) = run_politics_hud_scenario();
    let (texts_b, digest_b) = run_politics_hud_scenario();

    assert_eq!(digest_a, digest_b);
    assert_eq!(texts_a, texts_b);
    assert!(!texts_a.is_empty());
    for label in &texts_a {
        assert!(
            label.is_ascii(),
            "non-ASCII Bevy Text label in politics HUD: {label:?}"
        );
    }
    assert!(
        texts_a
            .iter()
            .any(|t| t.contains("Cmdr S2[slot 0] -> S0: 14"))
    );
    assert!(
        texts_a
            .iter()
            .any(|t| t.contains("Cmdr S2[slot 1] -> S0: 10"))
    );
    assert!(texts_a.iter().any(|t| t.contains("S0<->S1")));
}
