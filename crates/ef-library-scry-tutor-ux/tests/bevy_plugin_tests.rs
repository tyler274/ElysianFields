#![cfg(feature = "bevy-plugin")]

use bevy::app::App;
use bevy::camera::NormalizedRenderTarget;
use bevy::feathers::theme::UiTheme;
use bevy::picking::backend::HitData;
use bevy::picking::events::{Pointer, PointerClick, PointerOver};
use bevy::picking::pointer::{Location, PointerButton, PointerId};
use bevy::prelude::Vec3;
use bevy::ui::widget::Text;
use ef_library_scry_tutor_ux::{
    LibraryCard, LibraryCardSlotNode, LibraryCommitButton, LibraryModalRoot, LibraryOpenScryEvent,
    LibraryOpenTutorEvent, LibraryScryTutorBevyPlugin, LibraryScryTutorHudState,
    LibrarySetViewerSeatEvent, TutorDestination, TutorPredicate,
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
fn library_scry_tutor_plugin_redacts_opponents_and_commits_cleanly() {
    let mut app = App::new();
    app.add_plugins(LibraryScryTutorBevyPlugin);
    app.update();

    assert!(app.world().contains_resource::<UiTheme>());
    assert_eq!(
        app.world_mut()
            .query::<&LibraryModalRoot>()
            .iter(app.world())
            .count(),
        1
    );

    let cards = vec![
        LibraryCard::basic_land("c1", "Secret Island", "Island"),
        LibraryCard::basic_land("c2", "Secret Plains", "Plains"),
    ];
    app.world_mut().write_message(LibraryOpenScryEvent {
        owner_seat: 0,
        source_effect: "Opt Scry 2".to_owned(),
        top_cards: cards.clone(),
    });
    app.update();

    // Owner (seat 0) sees visible cards and can pick them.
    let owner_slots: Vec<_> = app
        .world_mut()
        .query::<(bevy::ecs::entity::Entity, &LibraryCardSlotNode)>()
        .iter(app.world())
        .map(|(e, s)| (e, s.clone()))
        .collect();
    assert_eq!(owner_slots.len(), 2);
    assert!(owner_slots.iter().all(|(_, s)| !s.is_redacted));

    app.world_mut().trigger(PointerOver {
        entity: owner_slots[0].0,
        pointer: make_pointer(),
        hit: make_hit(),
    });
    app.update();
    assert_eq!(
        app.world()
            .resource::<LibraryScryTutorHudState>()
            .hovered_card_id,
        owner_slots[0].1.card_id
    );

    // Opponent (seat 1) sees strictly redacted opaque card backs with no card_id leak.
    app.world_mut()
        .write_message(LibrarySetViewerSeatEvent { viewer_seat: 1 });
    app.update();
    let opp_slots: Vec<_> = app
        .world_mut()
        .query::<(bevy::ecs::entity::Entity, &LibraryCardSlotNode, &Text)>()
        .iter(app.world())
        .map(|(e, s, t)| (e, s.clone(), t.0.clone()))
        .collect();
    assert_eq!(opp_slots.len(), 2);
    assert!(
        opp_slots
            .iter()
            .all(|(_, s, t)| { s.is_redacted && s.card_id.is_none() && !t.contains("Secret") })
    );

    // Commit via picking button observer.
    let commit_entity = app
        .world_mut()
        .query::<(bevy::ecs::entity::Entity, &LibraryCommitButton)>()
        .iter(app.world())
        .next()
        .unwrap()
        .0;
    app.world_mut().trigger(PointerClick {
        entity: commit_entity,
        pointer: make_pointer(),
        button: PointerButton::Primary,
        hit: make_hit(),
        duration: std::time::Duration::from_millis(20),
        count: 1,
    });
    app.update();
    assert!(
        !app.world()
            .resource::<LibraryScryTutorHudState>()
            .controller
            .is_open()
    );

    // Tutor FailToFind flow via events works without panics.
    app.world_mut()
        .write_message(LibrarySetViewerSeatEvent { viewer_seat: 0 });
    app.world_mut().write_message(LibraryOpenTutorEvent {
        owner_seat: 0,
        source_effect: "Evolving Wilds".to_owned(),
        library_cards: cards,
        predicate: TutorPredicate::BasicLand,
        destination: TutorDestination::BattlefieldTapped,
        reveal_to_opponents: true,
    });
    app.update();
    assert_eq!(
        app.world_mut()
            .query::<&LibraryCardSlotNode>()
            .iter(app.world())
            .count(),
        2
    );
}

#[test]
fn bevy_hud_header_and_slot_labels_are_ascii_only_and_deterministic() {
    let build_labels = || {
        let mut app = App::new();
        app.add_plugins(LibraryScryTutorBevyPlugin);
        app.update();

        let idle_header = app
            .world()
            .resource::<LibraryScryTutorHudState>()
            .header_label();
        assert!(idle_header.is_ascii());

        let cards = vec![
            LibraryCard::basic_land("c1", "Secret Island", "Island"),
            LibraryCard::spell(
                "c2",
                "Silvermane Recruit",
                2,
                "{1}{W}",
                vec![ef_library_scry_tutor_ux::CardType::Creature],
                vec![ef_library_scry_tutor_ux::CardColor::White],
            )
            .with_subtypes(vec!["Human", "Soldier"]),
        ];
        app.world_mut().write_message(LibraryOpenScryEvent {
            owner_seat: 0,
            source_effect: "Opt Scry 2".to_owned(),
            top_cards: cards,
        });
        app.update();

        let mut owner_texts: Vec<String> = app
            .world_mut()
            .query::<&Text>()
            .iter(app.world())
            .map(|t| t.0.clone())
            .collect();
        owner_texts.sort();
        for text in &owner_texts {
            assert!(text.is_ascii(), "owner HUD text must be ASCII-only: {text}");
        }

        app.world_mut()
            .write_message(LibrarySetViewerSeatEvent { viewer_seat: 1 });
        app.update();
        let mut opp_texts: Vec<String> = app
            .world_mut()
            .query::<&Text>()
            .iter(app.world())
            .map(|t| t.0.clone())
            .collect();
        opp_texts.sort();
        for text in &opp_texts {
            assert!(
                text.is_ascii(),
                "opponent HUD text must be ASCII-only: {text}"
            );
        }

        (idle_header, owner_texts, opp_texts)
    };

    assert_eq!(build_labels(), build_labels());
}
