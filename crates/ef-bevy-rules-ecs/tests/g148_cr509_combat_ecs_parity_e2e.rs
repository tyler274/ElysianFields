#![forbid(unsafe_code)]
//! E2E parity tests proving Bevy ECS rules match `ef-mtg-rules` across multi-blocker
//! combat keywords, commander damage, lifelink, and full CR 500-514 turn stepping.

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use ef_bevy_rules_ecs::components::{
    CommanderDamageLedger, DamageMarked, ExternalObjectId, LifeTotal, PlayerSeat, PoisonCounters,
};
use ef_bevy_rules_ecs::parity::{
    apply_combat_events_to_ecs_world, diff_combat_parity, diff_parity_snapshots,
    project_oracle_combat_parity, snapshot_from_ecs_world, snapshot_from_mtg_rules,
};
use ef_bevy_rules_ecs::turn::{PriorityState, TurnOrderResource, TurnStep, advance_ecs_turn_steps};
use ef_mtg_rules::combat::{
    CombatCreature, CombatDefenderTarget, CommanderStatus, ExtendedCombatKeywords,
    ExtendedCombatProfile, KeywordAbility, OrderedMultiBlockAssignment, SummoningSickness,
    resolve_multi_blocker_combat_cr509_510,
};
use ef_mtg_rules::commander::CommanderTracker;
use ef_mtg_rules::ids::{ObjectId, PlayerId};
use ef_mtg_rules::state::{FormatRules, GameState, PlayerState, TapState};
use ef_mtg_rules::turn::TurnOrder;

fn make_profile(
    id: u64,
    controller: PlayerId,
    power: i32,
    toughness: i32,
    keywords: &[KeywordAbility],
    extra: ExtendedCombatKeywords,
    commander_status: CommanderStatus,
) -> (ObjectId, ExtendedCombatProfile) {
    let oid = ObjectId(id);
    (
        oid,
        ExtendedCombatProfile::new(
            CombatCreature {
                object_id: oid,
                controller,
                power,
                toughness,
                marked_damage: 0,
                tapped_state: TapState::Untapped,
                summoning_sickness: SummoningSickness::Ready,
                commander_status,
                keywords: keywords.iter().copied().collect::<BTreeSet<_>>(),
            },
            extra,
        ),
    )
}

#[test]
fn ecs_multi_blocker_double_strike_trample_deathtouch_lifelink_commander_parity() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut players = BTreeMap::new();
    let _ = players.insert(p1, PlayerState::new(p1, 40));
    let _ = players.insert(p2, PlayerState::new(p2, 40));
    let mut tracker = CommanderTracker::new();

    // 4/4 Double Strike + Trample + Deathtouch + Lifelink commander vs two blockers (3/5 + 2/6).
    let (cmd_id, cmd) = make_profile(
        1,
        p1,
        4,
        4,
        &[
            KeywordAbility::Trample,
            KeywordAbility::Deathtouch,
            KeywordAbility::Lifelink,
        ],
        ExtendedCombatKeywords::DOUBLE_STRIKE,
        CommanderStatus::Commander,
    );
    let (b1_id, b1) = make_profile(
        2,
        p2,
        1,
        5,
        &[],
        ExtendedCombatKeywords::NONE,
        CommanderStatus::Standard,
    );
    let (b2_id, b2) = make_profile(
        3,
        p2,
        1,
        6,
        &[],
        ExtendedCombatKeywords::NONE,
        CommanderStatus::Standard,
    );

    let mut profiles = BTreeMap::new();
    let _ = profiles.insert(cmd_id, cmd);
    let _ = profiles.insert(b1_id, b1);
    let _ = profiles.insert(b2_id, b2);

    // Spawn matching entities in a headless Bevy ECS World.
    let mut world = World::new();
    let _ = world.spawn((
        PlayerSeat {
            seat: 0,
            player_id: p1,
            display_name: "P1".to_owned(),
            land_drops_per_turn: 1,
            land_drops_used: 0,
            empty_library_draw_failed: false,
        },
        LifeTotal(40),
        PoisonCounters(0),
        CommanderDamageLedger::default(),
    ));
    let _ = world.spawn((
        PlayerSeat {
            seat: 1,
            player_id: p2,
            display_name: "P2".to_owned(),
            land_drops_per_turn: 1,
            land_drops_used: 0,
            empty_library_draw_failed: false,
        },
        LifeTotal(40),
        PoisonCounters(0),
        CommanderDamageLedger::default(),
    ));
    let _ = world.spawn((ExternalObjectId(cmd_id), DamageMarked(0)));
    let _ = world.spawn((ExternalObjectId(b1_id), DamageMarked(0)));
    let _ = world.spawn((ExternalObjectId(b2_id), DamageMarked(0)));

    let outcome = resolve_multi_blocker_combat_cr509_510(
        &[OrderedMultiBlockAssignment {
            attacker: cmd_id,
            target: CombatDefenderTarget::Player(p2),
            ordered_blockers: vec![b1_id, b2_id],
        }],
        &mut profiles,
        &mut players,
        &mut tracker,
    )
    .expect("valid multi-block");

    let ecs_proj = apply_combat_events_to_ecs_world(
        &mut world,
        &outcome.summary.events,
        outcome.first_strike_step_ran,
        outcome.regular_step_ran,
        &outcome.summary.creatures_to_destroy,
    );
    let oracle_marked: BTreeMap<ObjectId, u32> = profiles
        .iter()
        .map(|(&oid, prof)| (oid, prof.creature.marked_damage))
        .collect();
    let oracle_proj = project_oracle_combat_parity(&outcome, &players, oracle_marked, &tracker);

    assert!(
        diff_combat_parity(&ecs_proj, &oracle_proj).is_empty(),
        "combat parity diverged: {:?}",
        diff_combat_parity(&ecs_proj, &oracle_proj)
    );
    // First strike: 1 to b1, 1 to b2, 2 tramples to p2 (both blockers die to deathtouch).
    // Regular strike: 4 more commander damage tramples to p2 -> 6 commander dmg total, p1 gained 8 life!
    assert_eq!(ecs_proj.players_life[&p2], 34);
    assert_eq!(ecs_proj.players_life[&p1], 48);
    assert_eq!(ecs_proj.commander_damage[&(p2, cmd_id)], 6);
    assert_eq!(ecs_proj.creatures_to_destroy, vec![b1_id, b2_id]);
}

#[test]
fn ecs_turn_stepper_matches_mtg_rules_across_full_pod_cycle() {
    let seats = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mut oracle = GameState::new_game(FormatRules::Commander, seats.clone()).expect("game init");
    let mut world = World::new();
    for (idx, &pid) in seats.iter().enumerate() {
        let _ = world.spawn((
            PlayerSeat {
                seat: u8::try_from(idx).unwrap_or(u8::MAX),
                player_id: pid,
                display_name: format!("P{}", idx + 1),
                land_drops_per_turn: 1,
                land_drops_used: 0,
                empty_library_draw_failed: false,
            },
            LifeTotal(40),
            PoisonCounters(0),
        ));
    }
    let start_step = TurnStep::from_rules_phase(oracle.phase);
    world.insert_resource(TurnOrderResource::new(
        TurnOrder::new(seats).expect("turn order"),
        start_step,
    ));
    let mut prio = PriorityState::new();
    if let Some(holder) = oracle.priority.holder() {
        prio.grant_to_active(holder);
    }
    world.insert_resource(prio);

    // Step through 48 CR 500-514 steps (4 full turns across all 4 Commander seats).
    let mut ecs_turns_started = 0u32;
    for step_idx in 0..48 {
        let (next_phase, new_turn) = oracle.phase.next_step();
        oracle.phase = next_phase;
        if new_turn {
            let _ = oracle.turn_order.advance_turn();
        }
        oracle
            .priority
            .grant_to_active(oracle.turn_order.active_player());

        world.resource_scope(|world, mut turn: Mut<'_, TurnOrderResource>| {
            let mut prio = world.resource_mut::<PriorityState>();
            ecs_turns_started =
                ecs_turns_started.saturating_add(advance_ecs_turn_steps(&mut turn, &mut prio, 1));
        });

        let ecs_snap = snapshot_from_ecs_world(&mut world);
        let oracle_snap = snapshot_from_mtg_rules(&oracle);
        let diffs = diff_parity_snapshots(&ecs_snap, &oracle_snap);
        assert!(diffs.is_empty(), "step {step_idx} diverged: {diffs:?}");
    }
    assert_eq!(ecs_turns_started, 4);
}
