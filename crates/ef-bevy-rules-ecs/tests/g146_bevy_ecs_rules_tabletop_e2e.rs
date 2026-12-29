//! G146 E2E QA for `ef-bevy-rules-ecs` exercising 4p Commander turn/stack/SBA
//! flow, 1,024-token swarm scaling, Tier-2/Tier-3 replication privacy isolation,
//! and deterministic twin-run parity snapshots inside a headless Bevy App.

#![forbid(unsafe_code)]

use bevy_replicon::prelude::Replicated;
use ef_bevy_rules_ecs::{
    PrintedCharacteristics, PrivateHandComponent, PublicTokenSwarmBucketComponent, RulesAction,
    ServerLibraryDeckComponent, SwarmRulesStats, TokenEquivalenceKey, TokenStackCount, TriggerKind,
    TurnStep, build_headless_rules_app, enqueue_batched_trigger_apnap, find_player_entity,
    flush_batched_triggers_as_stack_entries, run_rules_cycle, snapshot_from_ecs_world,
    spawn_card_in_zone, spawn_match_pod, spawn_token_swarm_bucket, sync_rules_to_replication,
};
use ef_mtg_rules::{FormatRules, ObjectId, PlayerId, ZoneKind};
use ef_replicon_commander_sync::SeatVisibilityFilter;

fn run_pod_scenario() -> (u64, ef_bevy_rules_ecs::RulesParitySnapshot, usize) {
    let mut app = build_headless_rules_app(true);
    let players = [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let _ = spawn_match_pod(
        app.world_mut(),
        &players,
        FormatRules::Commander,
        TurnStep::PrecombatMain,
    )
    .expect("spawn 4p commander pod");

    // Seed private hand and library cards across all 4 seats.
    for (idx, &pid) in players.iter().enumerate() {
        let base_id = (idx as u64 + 1) * 100;
        let _ = spawn_card_in_zone(
            app.world_mut(),
            ObjectId(base_id + 1),
            PrintedCharacteristics::creature(format!("HandCard{idx}"), 2, 2, 2),
            pid,
            ZoneKind::Hand,
            0,
        )
        .expect("spawn hand card");
        let _ = spawn_card_in_zone(
            app.world_mut(),
            ObjectId(base_id + 2),
            PrintedCharacteristics::creature(format!("LibCard{idx}"), 3, 3, 3),
            pid,
            ZoneKind::Library,
            0,
        )
        .expect("spawn library card");
    }

    // Spawn 1,024 tokens in a single coalesced bucket on seat 0.
    let key = TokenEquivalenceKey::new_token(0x1024_0001, 1, 1);
    let (tok_ent, _bucket_id) = spawn_token_swarm_bucket(
        app.world_mut(),
        ObjectId(9001),
        PrintedCharacteristics::creature("Soldier Token", 0, 1, 1),
        PlayerId(1),
        key,
        1_024,
    )
    .expect("spawn 1024 tokens");
    assert_eq!(
        app.world()
            .get::<TokenStackCount>(tok_ent)
            .expect("stack count")
            .0,
        1_024
    );

    // Enqueue APNAP triggers and flush to stack.
    let _ = enqueue_batched_trigger_apnap(
        app.world_mut(),
        TriggerKind::Etb,
        0xE7B0_0001,
        PlayerId(1),
        4,
        1,
    )
    .expect("apnap p1");
    let _ = enqueue_batched_trigger_apnap(
        app.world_mut(),
        TriggerKind::Etb,
        0xE7B0_0002,
        PlayerId(3),
        4,
        2,
    )
    .expect("apnap p3");
    let flushed = flush_batched_triggers_as_stack_entries(app.world_mut());
    assert_eq!(flushed, 2);

    // Pass priority once and run authoritative CR 613 + CR 704.5 cycle.
    app.world_mut()
        .resource_mut::<ef_bevy_rules_ecs::ActionQueue>()
        .push(RulesAction::PassPriority {
            player: PlayerId(1),
        });
    run_rules_cycle(&mut app);

    // Project into Tier-1/2/3 replication proxies and verify strict isolation.
    sync_rules_to_replication(app.world_mut());
    let mut hand_masks = Vec::new();
    {
        let world = app.world_mut();
        let mut q = world.query::<(&PrivateHandComponent, &SeatVisibilityFilter)>();
        for (hand, filter) in q.iter(world) {
            let expected_seat = (hand.owner.0 - 1) as u8;
            let expected_mask = 1_u8 << expected_seat;
            assert_eq!(filter.raw_mask(), expected_mask);
            hand_masks.push((hand.owner.0, filter.raw_mask()));
        }
    }
    assert_eq!(hand_masks.len(), 4);

    let leaked_libs = app
        .world_mut()
        .query_filtered::<&ServerLibraryDeckComponent, bevy::ecs::query::With<Replicated>>()
        .iter(app.world())
        .count();
    assert_eq!(leaked_libs, 0);

    let bucket_proxies = app
        .world_mut()
        .query::<&PublicTokenSwarmBucketComponent>()
        .iter(app.world())
        .count();
    assert_eq!(bucket_proxies, 1);

    assert!(find_player_entity(app.world_mut(), PlayerId(1)).is_some());
    let stats = app.world().resource::<SwarmRulesStats>().clone();
    let snap = snapshot_from_ecs_world(app.world_mut());
    assert_eq!(stats.total_tokens, 1_024);
    (stats.total_tokens, snap, bucket_proxies)
}

#[test]
fn headless_4p_commander_1024_token_flow_is_deterministic_and_isolated() {
    let run_a = run_pod_scenario();
    let run_b = run_pod_scenario();
    assert_eq!(run_a, run_b);
    assert_eq!(run_a.0, 1_024);
    assert_eq!(run_a.2, 1);
}
