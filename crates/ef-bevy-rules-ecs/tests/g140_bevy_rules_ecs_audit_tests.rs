//! Focused audit regression tests for `ef-bevy-rules-ecs` covering fail-closed
//! missing-component handling in `validate_action_system`, SBA/trigger bounds,
//! CR 613 sort key monotonicity, and pure-ASCII source hygiene.
#![forbid(unsafe_code)]

use bevy::prelude::*;
use ef_bevy_rules_ecs::actions::{ActionAuditLog, ActionQueue, RulesAction, StagedAction};
use ef_bevy_rules_ecs::components::{
    ExternalObjectId, InZone, MtgObjectEntity, ObjectIdentity, PlayerSeat, ZoneEntity,
};
use ef_bevy_rules_ecs::layer_order_and_sba_bounds::{
    DEFAULT_TRIGGER_QUEUE_CAP, MAX_SBA_ITERATIONS, MIN_SBA_ITERATIONS, admit_triggers_bounded_pure,
    clamp_sba_iteration_cap_pure, cr613_layer_sort_key_pure, step_sba_iteration_pure,
};
use ef_bevy_rules_ecs::schedule::validate_action_system;
use ef_bevy_rules_ecs::turn::{PriorityState, TurnOrderResource, TurnStep};
use ef_mtg_rules::{PlayerId, TurnOrder, ZoneKind};

#[test]
fn validate_action_fails_closed_when_spell_lacks_printed_characteristics() {
    let p1 = PlayerId(1);
    let mut world = World::new();
    let order = TurnOrder::new(vec![p1, PlayerId(2)]).expect("turn order");
    world.insert_resource(TurnOrderResource::new(order, TurnStep::PrecombatMain));
    let mut prio = PriorityState::new();
    prio.grant_to_active(p1);
    world.insert_resource(prio);
    world.insert_resource(StagedAction::default());
    world.insert_resource(ActionAuditLog::default());

    let pe = world
        .spawn(PlayerSeat {
            player_id: p1,
            seat: 0,
            display_name: "P1".to_owned(),
            land_drops_used: 0,
            land_drops_per_turn: 1,
            empty_library_draw_failed: false,
        })
        .id();
    let hand = world
        .spawn(ZoneEntity {
            kind: ZoneKind::Hand,
            owner: Some(pe),
        })
        .id();
    world.spawn(ZoneEntity {
        kind: ZoneKind::Stack,
        owner: None,
    });
    world.spawn((
        MtgObjectEntity,
        ObjectIdentity(77),
        ExternalObjectId(ef_mtg_rules::ObjectId(77)),
        InZone(hand),
        // Intentionally omit PrintedCharacteristics.
    ));

    let mut queue = ActionQueue::default();
    queue.push(RulesAction::CastSpell {
        player: p1,
        object_id: ef_mtg_rules::ObjectId(77),
        targets: Vec::new(),
        from_command_zone: false,
    });
    world.insert_resource(queue);

    validate_action_system(&mut world);

    let staged = world.resource::<StagedAction>();
    assert!(staged.current.is_none());
    let reason = staged
        .rejected_reason
        .as_deref()
        .expect("expected rejection reason");
    assert!(reason.contains("PrintedCharacteristics"));
    assert!(reason.is_ascii());
}

#[test]
fn sba_caps_trigger_admission_and_cr613_keys_stay_bounded() {
    assert_eq!(clamp_sba_iteration_cap_pure(0), MIN_SBA_ITERATIONS);
    assert_eq!(clamp_sba_iteration_cap_pure(u32::MAX), MAX_SBA_ITERATIONS);
    assert_eq!(
        step_sba_iteration_pure(u32::MAX, u32::MAX),
        (MAX_SBA_ITERATIONS, true)
    );

    let adm = admit_triggers_bounded_pure(250, 20, DEFAULT_TRIGGER_QUEUE_CAP);
    assert_eq!(adm.new_depth, DEFAULT_TRIGGER_QUEUE_CAP);
    assert_eq!(adm.admitted + adm.dropped, 20);

    let k1a = cr613_layer_sort_key_pure(1, b'a').expect("1a");
    let k7e = cr613_layer_sort_key_pure(7, b'e').expect("7e");
    assert!(k1a < k7e);
}

#[test]
fn bevy_rules_ecs_source_tree_is_pure_ascii() {
    let sources = [
        ("actions.rs", include_str!("../src/actions.rs")),
        ("components.rs", include_str!("../src/components.rs")),
        ("error.rs", include_str!("../src/error.rs")),
        ("events.rs", include_str!("../src/events.rs")),
        (
            "layer_order_and_sba_bounds.rs",
            include_str!("../src/layer_order_and_sba_bounds.rs"),
        ),
        ("layers.rs", include_str!("../src/layers.rs")),
        ("lib.rs", include_str!("../src/lib.rs")),
        ("parity.rs", include_str!("../src/parity.rs")),
        ("plugin.rs", include_str!("../src/plugin.rs")),
        ("replication.rs", include_str!("../src/replication.rs")),
        ("schedule.rs", include_str!("../src/schedule.rs")),
        ("subgames.rs", include_str!("../src/subgames.rs")),
        ("swarm.rs", include_str!("../src/swarm.rs")),
        (
            "swarm_3d_bridge.rs",
            include_str!("../src/swarm_3d_bridge.rs"),
        ),
        ("turn.rs", include_str!("../src/turn.rs")),
    ];
    for (name, src) in sources {
        assert!(src.is_ascii(), "non-ASCII byte in src/{name}");
    }
}
