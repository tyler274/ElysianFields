#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::time::Instant;

use bevy::MinimalPlugins;
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy_replicon::prelude::*;
use bevy_replicon::server::ServerPlugin;
use ef_bevy_rules_ecs::{
    BatchedTriggerQueue, CombatRole, EffectiveCharacteristics, LifeTotal,
    MAX_SWARM_DISPLAY_INSTANCES, MtgObjectEntity, MtgRulesEcsPlugin, PrintedCharacteristics,
    PublicTokenSwarmBucketComponent, REPLICATED_TOKEN_BUCKET_BYTES, ReplicatedTokenBucket,
    RulesReplicationProtocolPlugin, StackEntryData, SwarmRulesStats, SwarmVisualBadge,
    TokenEquivalenceKey, TokenMutation, TokenStackCount, TokenSwarmBucketLink, TokenSwarmRegistry,
    TriggerKind, TurnStep, ZoneOrder, apply_token_swarm_pt_sweep, build_headless_rules_app,
    display_instances_for_count, double_token_swarm_buckets, enqueue_batched_trigger_apnap,
    find_player_entity, flush_batched_triggers_as_stack_entries, format_token_badge_ascii,
    run_rules_cycle, spawn_continuous_effect, spawn_match_pod, spawn_token_swarm_bucket,
    split_token_swarm_bucket, sync_rules_to_replication,
};
use ef_layer_dependency_solver::{EffectOperation, Layer as SolverLayer, ObjectFilter};
use ef_mtg_rules::{FormatRules, ObjectId, PlayerId};
use ef_replicon_commander_sync::{
    ClientSeat, SeatVisibilityFilter, ServerWireCapture, SpectatorClient,
};

const SCUTE_SWARM_TEMPLATE: u64 = 0x5C07_E001;
const KRENKO_GOBLIN_TEMPLATE: u64 = 0x60B1_1001;
const IMPACT_TREMORS_TEMPLATE: u64 = 0x1A9A_C701;
const SOUL_WARDEN_TEMPLATE: u64 = 0x5001_0001;

fn p(n: u32) -> PlayerId {
    PlayerId(n)
}

fn o(n: u64) -> ObjectId {
    ObjectId(n)
}

fn seat(idx: u8) -> ClientSeat {
    let raw = serde_json::from_value(serde_json::json!(idx)).unwrap();
    ClientSeat(raw)
}

#[test]
fn scute_swarm_1m_doubling_cow_split_bolt_counters_and_wrath_sub_5ms() {
    let mut app = build_headless_rules_app(false);
    let players = [p(1), p(2), p(3), p(4)];
    let _ = spawn_match_pod(
        app.world_mut(),
        &players,
        FormatRules::Commander,
        TurnStep::PrecombatMain,
    )
    .unwrap();
    // Pre-initialize Bevy RulesSchedule graph once (mirrors a live match past turn-0 setup).
    run_rules_cycle(&mut app);

    let start = Instant::now();

    let scute_key = TokenEquivalenceKey::new_token(SCUTE_SWARM_TEMPLATE, p(1).0, p(1).0);
    let (scute_ent, scute_bucket_id) = spawn_token_swarm_bucket(
        app.world_mut(),
        o(1001),
        PrintedCharacteristics::creature("Insect Token", 0, 1, 1),
        p(1),
        scute_key,
        1,
    )
    .unwrap();

    // 20 landfall doublings: 1 -> 1,048,576 tokens in a single coalesced bucket / ECS entity.
    let t_double = Instant::now();
    for _ in 0..20 {
        let _ = double_token_swarm_buckets(app.world_mut(), SCUTE_SWARM_TEMPLATE, p(1).0).unwrap();
    }
    let double_us = t_double.elapsed().as_micros();

    assert_eq!(
        app.world().get::<TokenStackCount>(scute_ent).unwrap().0,
        1_048_576
    );
    assert_eq!(
        app.world()
            .get::<TokenSwarmBucketLink>(scute_ent)
            .unwrap()
            .0,
        scute_bucket_id
    );
    let badge = app.world().get::<SwarmVisualBadge>(scute_ent).unwrap();
    assert_eq!(badge.count, 1_048_576);
    assert_eq!(badge.display_instances, 5);
    assert_eq!(badge.formatted_badge, "x1.0M");
    assert!(badge.formatted_badge.is_ascii());
    assert_eq!(badge.cr_613_stats, (1, 1));

    // CoW split 1: Lightning Bolt deals 3 damage to 100 tokens.
    let bolt_split = split_token_swarm_bucket(
        app.world_mut(),
        scute_bucket_id,
        100,
        TokenMutation::AddDamage(3),
    )
    .unwrap();
    assert_eq!(bolt_split.remainder_bucket_id, Some(scute_bucket_id));
    assert!(!bolt_split.coalesced_into_existing);

    // CoW split 2: -1/-1 counter placed on 200 tokens.
    let counter_split = split_token_swarm_bucket(
        app.world_mut(),
        scute_bucket_id,
        200,
        TokenMutation::AddMinusOneCounters(1),
    )
    .unwrap();
    assert_eq!(counter_split.remainder_bucket_id, Some(scute_bucket_id));
    assert!(!counter_split.coalesced_into_existing);

    // Exactly 3 distinct bucket entities exist for 1,048,576 logical tokens.
    let bucket_entities_before_sba = app
        .world_mut()
        .query_filtered::<Entity, With<TokenSwarmBucketLink>>()
        .iter(app.world())
        .count();
    assert_eq!(bucket_entities_before_sba, 3);
    assert_eq!(
        app.world()
            .resource::<TokenSwarmRegistry>()
            .total_token_count(),
        1_048_576
    );

    // Run full authoritative rules cycle (CR 613 layers + CR 704.5 SBAs):
    // - 100 bolted tokens die to lethal damage (CR 704.5g)
    // - 200 -1/-1 countered tokens die to 0 toughness (CR 704.5f)
    // - 1,048,276 untouched tokens survive!
    let t_cycle1 = Instant::now();
    run_rules_cycle(&mut app);
    let cycle1_us = t_cycle1.elapsed().as_micros();

    let stats_mid = app.world().resource::<SwarmRulesStats>().clone();
    assert_eq!(stats_mid.distinct_buckets, 1);
    assert_eq!(stats_mid.total_tokens, 1_048_276);
    assert_eq!(stats_mid.sba_buckets_destroyed, 2);
    assert_eq!(stats_mid.sba_tokens_destroyed, 300);

    // Apply a CR 613 Layer 7c anthem (+1/+1) and confirm SwarmVisualBadge reflects (2, 2).
    let _ = spawn_continuous_effect(
        app.world_mut(),
        scute_ent,
        "Swarm Anthem +1/+1",
        SolverLayer::Layer7c,
        ObjectFilter::creatures(),
        EffectOperation::ModifyPt {
            power_delta: 1,
            toughness_delta: 1,
        },
        None,
        None,
        None,
    );
    let t_cycle2 = Instant::now();
    run_rules_cycle(&mut app);
    let cycle2_us = t_cycle2.elapsed().as_micros();

    let eff_anthem = app
        .world()
        .get::<EffectiveCharacteristics>(scute_ent)
        .unwrap();
    assert_eq!((eff_anthem.power, eff_anthem.toughness), (2, 2));
    let badge_anthem = app.world().get::<SwarmVisualBadge>(scute_ent).unwrap();
    assert_eq!(badge_anthem.cr_613_stats, (2, 2));
    assert_eq!(badge_anthem.count, 1_048_276);
    assert_eq!(badge_anthem.display_instances, 5);
    assert_eq!(badge_anthem.formatted_badge, "x1.0M");

    // Wrath sweep (-2/-2 to counteract anthem + 1/1 base -> 0/0) destroys all remaining 1,048,276 tokens in O(1)!
    let t_wrath = Instant::now();
    let touched = apply_token_swarm_pt_sweep(app.world_mut(), None, -2, -2);
    assert_eq!(touched, 1);
    run_rules_cycle(&mut app);
    let wrath_us = t_wrath.elapsed().as_micros();

    let elapsed = start.elapsed();
    let stats_end = app.world().resource::<SwarmRulesStats>().clone();
    eprintln!(
        "BENCH g86_scute_1m_cow_wrath: destroyed_buckets={} destroyed_tokens={} surviving_tokens={} double_us={double_us} cycle1_us={cycle1_us} cycle2_us={cycle2_us} wrath_us={wrath_us} total_us={}",
        stats_end.sba_buckets_destroyed,
        stats_end.sba_tokens_destroyed,
        stats_end.total_tokens,
        elapsed.as_micros()
    );

    assert_eq!(stats_end.distinct_buckets, 0);
    assert_eq!(stats_end.total_tokens, 0);
    assert_eq!(stats_end.sba_buckets_destroyed, 3);
    assert_eq!(stats_end.sba_tokens_destroyed, 1_048_576);
    #[cfg(debug_assertions)]
    let budget_ms: u128 = 50;
    #[cfg(not(debug_assertions))]
    let budget_ms: u128 = 5;
    assert!(
        elapsed.as_millis() < budget_ms,
        "Scute Swarm 1M doubling + CoW split + CR 613 + wrath exceeded {budget_ms} ms budget: {elapsed:?}"
    );

    // Verify pure-ASCII SwarmVisualBadge formatting & 1..=5 clamping across key populations.
    assert_eq!(MAX_SWARM_DISPLAY_INSTANCES, 5);
    for (count, expected_badge, expected_inst) in [
        (0_u64, "x0", 1_u8),
        (1, "x1", 1),
        (100, "x100", 5),
        (1_200, "x1.2K", 5),
        (10_000, "x10K", 5),
        (1_000_000, "x1.0M", 5),
        (1_048_576, "x1.0M", 5),
        (1_000_000_000, "x1.0B", 5),
    ] {
        let b = SwarmVisualBadge::new(count, (1, 1));
        assert_eq!(b.formatted_badge, expected_badge);
        assert!(b.formatted_badge.is_ascii());
        assert_eq!(b.display_instances, expected_inst);
        assert!((1..=5).contains(&display_instances_for_count(count)));
        assert_eq!(format_token_badge_ascii(count), expected_badge);
    }
}

/// Pure scalar oracle simulating `n` individual Goblin ETB triggers in strict APNAP LIFO order.
fn run_scalar_krenko_oracle(
    n: u64,
    active_player: PlayerId,
    soul_warden_owner: PlayerId,
    players: &[PlayerId],
) -> (BTreeMap<PlayerId, i32>, Vec<(PlayerId, TriggerKind)>) {
    let mut lives: BTreeMap<PlayerId, i32> = players.iter().map(|&pid| (pid, 40)).collect();
    // Build scalar stack: active player triggers placed FIRST (bottom), non-active LAST (top).
    let mut stack: Vec<(PlayerId, TriggerKind)> = Vec::new();
    for _ in 0..n {
        stack.push((active_player, TriggerKind::Etb)); // Impact Tremors
    }
    for _ in 0..n {
        stack.push((soul_warden_owner, TriggerKind::Custom(1))); // Soul Warden
    }

    let mut order = Vec::new();
    while let Some((ctrl, kind)) = stack.pop() {
        order.push((ctrl, kind));
        match kind {
            TriggerKind::Etb => {
                // Impact Tremors: deals 1 damage to each opponent.
                for (&pid, life) in &mut lives {
                    if pid != ctrl {
                        *life -= 1;
                    }
                }
            }
            TriggerKind::Custom(1) => {
                // Soul Warden: controller gains 1 life.
                if let Some(life) = lives.get_mut(&ctrl) {
                    *life += 1;
                }
            }
            _ => {}
        }
    }
    (lives, order)
}

#[test]
fn krenko_10k_goblins_impact_tremors_soul_warden_apnap_matches_scalar_oracle() {
    let players = [p(1), p(2), p(3), p(4)];

    // 1. Differential verification against scalar oracle for every N = 1..=16 (0 divergence).
    for n in 1..=16_u64 {
        let mut app = build_headless_rules_app(false);
        let _ = spawn_match_pod(
            app.world_mut(),
            &players,
            FormatRules::Commander,
            TurnStep::PrecombatMain,
        )
        .unwrap();

        let (oracle_lives, oracle_order) = run_scalar_krenko_oracle(n, p(1), p(3), &players);

        let _ = enqueue_batched_trigger_apnap(
            app.world_mut(),
            TriggerKind::Etb,
            IMPACT_TREMORS_TEMPLATE,
            p(1),
            n,
            1,
        )
        .unwrap();
        let _ = enqueue_batched_trigger_apnap(
            app.world_mut(),
            TriggerKind::Custom(1),
            SOUL_WARDEN_TEMPLATE,
            p(3),
            n,
            2,
        )
        .unwrap();

        // Check batched queue has strictly 2 APNAP entries regardless of N.
        assert_eq!(
            app.world().resource::<BatchedTriggerQueue>().batch_count(),
            2
        );
        assert_eq!(
            app.world()
                .resource::<BatchedTriggerQueue>()
                .total_pending_triggers(),
            2 * n
        );

        // Verify peel_one() matches scalar LIFO resolution order step-for-step!
        let mut batched_order = Vec::new();
        while let Some(single) = app
            .world_mut()
            .resource_mut::<BatchedTriggerQueue>()
            .peel_one()
        {
            let ctrl = PlayerId(single.controller);
            batched_order.push((ctrl, single.kind));
            match single.kind {
                TriggerKind::Etb => {
                    for &pid in &players {
                        if pid != ctrl {
                            let pe = find_player_entity(app.world_mut(), pid).unwrap();
                            app.world_mut().get_mut::<LifeTotal>(pe).unwrap().0 -= 1;
                        }
                    }
                }
                TriggerKind::Custom(1) => {
                    let pe = find_player_entity(app.world_mut(), ctrl).unwrap();
                    app.world_mut().get_mut::<LifeTotal>(pe).unwrap().0 += 1;
                }
                _ => unreachable!(),
            }
        }
        assert_eq!(batched_order, oracle_order, "APNAP order mismatch at N={n}");

        for &pid in &players {
            let pe = find_player_entity(app.world_mut(), pid).unwrap();
            let ecs_life = app.world().get::<LifeTotal>(pe).unwrap().0;
            assert_eq!(
                ecs_life, oracle_lives[&pid],
                "life mismatch for {pid} at N={n}"
            );
        }
    }

    // 2. 10,000 Krenko Goblins + Impact Tremors (P1 active) + Soul Warden (P3 non-active).
    let mut app = build_headless_rules_app(false);
    let _ = spawn_match_pod(
        app.world_mut(),
        &players,
        FormatRules::Commander,
        TurnStep::PrecombatMain,
    )
    .unwrap();
    let start = Instant::now();

    let goblin_key = TokenEquivalenceKey::new_token(KRENKO_GOBLIN_TEMPLATE, p(1).0, p(1).0);
    let (goblin_ent, _goblin_id) = spawn_token_swarm_bucket(
        app.world_mut(),
        o(2001),
        PrintedCharacteristics::creature("Goblin Token", 0, 1, 1),
        p(1),
        goblin_key,
        10_000,
    )
    .unwrap();

    let badge = app.world().get::<SwarmVisualBadge>(goblin_ent).unwrap();
    assert_eq!(badge.formatted_badge, "x10K");
    assert_eq!(badge.display_instances, 5);

    let _ = enqueue_batched_trigger_apnap(
        app.world_mut(),
        TriggerKind::Etb,
        IMPACT_TREMORS_TEMPLATE,
        p(1),
        10_000,
        1,
    )
    .unwrap();
    let _ = enqueue_batched_trigger_apnap(
        app.world_mut(),
        TriggerKind::Custom(1),
        SOUL_WARDEN_TEMPLATE,
        p(3),
        10_000,
        2,
    )
    .unwrap();

    // Flush batched triggers to ECS stack -> strictly 2 stack entities carrying TokenStackCount(10_000).
    let flushed = flush_batched_triggers_as_stack_entries(app.world_mut());
    assert_eq!(flushed, 2);

    let mut stack_items: Vec<(u32, PlayerId, u64)> = app
        .world_mut()
        .query_filtered::<(&ZoneOrder, &StackEntryData, &TokenStackCount), With<MtgObjectEntity>>()
        .iter(app.world())
        .map(|(ord, entry, count)| (ord.0, entry.controller_id, count.0))
        .collect();
    stack_items.sort_by_key(|(ord, _, _)| *ord);
    // P1 (active, Impact Tremors) on bottom (index 0); P3 (non-active, Soul Warden) on top (index 1).
    assert_eq!(stack_items.len(), 2);
    assert_eq!(stack_items[0].1, p(1));
    assert_eq!(stack_items[0].2, 10_000);
    assert_eq!(stack_items[1].1, p(3));
    assert_eq!(stack_items[1].2, 10_000);

    // Resolve top-of-stack LIFO in O(1) per batch.
    while let Some((_, ctrl, count)) = stack_items.pop() {
        let count_i32 = i32::try_from(count).unwrap();
        if ctrl == p(3) {
            let pe = find_player_entity(app.world_mut(), p(3)).unwrap();
            app.world_mut().get_mut::<LifeTotal>(pe).unwrap().0 += count_i32;
        } else {
            for &pid in &players {
                if pid != ctrl {
                    let pe = find_player_entity(app.world_mut(), pid).unwrap();
                    app.world_mut().get_mut::<LifeTotal>(pe).unwrap().0 -= count_i32;
                }
            }
        }
    }
    let elapsed = start.elapsed();

    let (expected_lives, _) = run_scalar_krenko_oracle(10_000, p(1), p(3), &players);
    for &pid in &players {
        let pe = find_player_entity(app.world_mut(), pid).unwrap();
        assert_eq!(
            app.world().get::<LifeTotal>(pe).unwrap().0,
            expected_lives[&pid]
        );
    }

    eprintln!(
        "BENCH g86_krenko_10k_apnap: stack_batches={flushed} p1={} p2={} p3={} p4={} elapsed_us={}",
        expected_lives[&p(1)],
        expected_lives[&p(2)],
        expected_lives[&p(3)],
        expected_lives[&p(4)],
        elapsed.as_micros()
    );
    assert_eq!(expected_lives[&p(1)], 40);
    assert_eq!(expected_lives[&p(2)], -9_960);
    assert_eq!(expected_lives[&p(3)], 40);
    assert_eq!(expected_lives[&p(4)], -9_960);
    assert_eq!(
        app.world()
            .resource::<SwarmRulesStats>()
            .batched_triggers_flushed,
        20_000
    );
    assert!(elapsed.as_millis() < 5);
}

#[test]
fn bevy_replicon_token_swarm_wire_budget_o1_64_bytes_1_to_1e9() {
    let counts = [
        1_u64,
        10,
        100,
        1_000,
        10_000,
        100_000,
        1_000_000,
        1_048_576,
        1_000_000_000,
    ];

    let mut measured_client_wire_bytes = Vec::new();
    let mut measured_spectator_wire_bytes = Vec::new();

    for &count in &counts {
        let mut server = App::new();
        server.add_plugins((
            MinimalPlugins,
            StatesPlugin,
            RepliconPlugins.set(ServerPlugin::new(PostUpdate)),
            MtgRulesEcsPlugin {
                smart_auto_pass_enabled: false,
            },
            RulesReplicationProtocolPlugin,
        ));
        server.add_visibility_filter::<SeatVisibilityFilter>();
        server.finish();

        server
            .world_mut()
            .resource_mut::<NextState<ServerState>>()
            .set_if_different(ServerState::Running);

        let c0 = server
            .world_mut()
            .spawn((
                ConnectedClient { max_size: 1200 },
                AuthorizedClient,
                seat(0),
            ))
            .id();
        let spectator = server
            .world_mut()
            .spawn((
                ConnectedClient { max_size: 1200 },
                AuthorizedClient,
                SpectatorClient,
            ))
            .id();

        let _ = spawn_match_pod(
            server.world_mut(),
            &[p(1), p(2), p(3), p(4)],
            FormatRules::Commander,
            TurnStep::PrecombatMain,
        )
        .unwrap();

        let key = TokenEquivalenceKey::new_token(SCUTE_SWARM_TEMPLATE, p(1).0, p(1).0);
        let _ = spawn_token_swarm_bucket(
            server.world_mut(),
            o(3001),
            PrintedCharacteristics::creature("Insect Token", 0, 1, 1),
            p(1),
            key,
            count,
        )
        .unwrap();

        // Confirm fixed 64 B DTO roundtrip & PublicTokenSwarmBucketComponent wire size.
        let dto = server
            .world()
            .resource::<TokenSwarmRegistry>()
            .to_replicated_dtos()[0];
        let comp = PublicTokenSwarmBucketComponent::from_dto(dto);
        assert_eq!(comp.wire_byte_len(), REPLICATED_TOKEN_BUCKET_BYTES);
        assert_eq!(comp.wire_byte_len(), 64);
        assert_eq!(comp.to_dto(), dto);
        assert_eq!(comp.to_dto().count, count);

        sync_rules_to_replication(server.world_mut());
        assert_eq!(
            server
                .world()
                .resource::<SwarmRulesStats>()
                .replicated_wire_bytes,
            64
        );

        let mut wire = ServerWireCapture::new();
        server.update();
        let _ = wire.drain_server_messages(&mut server);
        server.update();
        let _ = wire.drain_server_messages(&mut server);

        let c0_len = wire.bytes_for(c0).len();
        let spec_len = wire.bytes_for(spectator).len();
        assert!(
            c0_len > 0,
            "server must emit bytes to client for count={count}"
        );
        assert!(
            spec_len > 0,
            "server must emit bytes to spectator for count={count}"
        );

        // Confirm the exact 64-byte payload appears intact on the wire for both client & spectator.
        let payload = dto.to_le_bytes();
        assert!(
            wire.bytes_for(c0)
                .windows(payload.len())
                .any(|w| w == payload),
            "missing 64 B bucket payload on client wire for count={count}"
        );
        assert!(
            wire.bytes_for(spectator)
                .windows(payload.len())
                .any(|w| w == payload),
            "missing 64 B bucket payload on spectator wire for count={count}"
        );

        measured_client_wire_bytes.push((count, c0_len));
        measured_spectator_wire_bytes.push((count, spec_len));
    }

    // Wire size must be strictly constant (0-byte growth!) from count=1 through count=1,000,000,000.
    let baseline_client = measured_client_wire_bytes[0].1;
    let baseline_spec = measured_spectator_wire_bytes[0].1;
    for &(count, bytes) in &measured_client_wire_bytes {
        assert_eq!(
            bytes, baseline_client,
            "client wire bytes grew at count={count}: {bytes} vs {baseline_client}"
        );
    }
    for &(count, bytes) in &measured_spectator_wire_bytes {
        assert_eq!(
            bytes, baseline_spec,
            "spectator wire bytes grew at count={count}: {bytes} vs {baseline_spec}"
        );
    }

    // Also measure incremental delta of adding 1 extra bucket (pure per-bucket wire cost).
    let mut base_server = App::new();
    base_server.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        RepliconPlugins.set(ServerPlugin::new(PostUpdate)),
        MtgRulesEcsPlugin {
            smart_auto_pass_enabled: false,
        },
        RulesReplicationProtocolPlugin,
    ));
    base_server.add_visibility_filter::<SeatVisibilityFilter>();
    base_server.finish();
    base_server
        .world_mut()
        .resource_mut::<NextState<ServerState>>()
        .set_if_different(ServerState::Running);
    let c0_base = base_server
        .world_mut()
        .spawn((
            ConnectedClient { max_size: 1200 },
            AuthorizedClient,
            seat(0),
        ))
        .id();
    let _ = spawn_match_pod(
        base_server.world_mut(),
        &[p(1), p(2), p(3), p(4)],
        FormatRules::Commander,
        TurnStep::PrecombatMain,
    )
    .unwrap();
    sync_rules_to_replication(base_server.world_mut());
    let mut base_wire = ServerWireCapture::new();
    base_server.update();
    let _ = base_wire.drain_server_messages(&mut base_server);
    base_server.update();
    let _ = base_wire.drain_server_messages(&mut base_server);
    let base_bytes = base_wire.bytes_for(c0_base).len();
    let bucket_wire_delta = baseline_client.saturating_sub(base_bytes);

    eprintln!(
        "BENCH g86_replicon_wire: dto_bytes=64 total_client_bytes={baseline_client} baseline_no_bucket={base_bytes} per_bucket_wire_delta={bucket_wire_delta}"
    );
    // Sanity check ReplicatedTokenBucket standalone 64 B cap across 1..=10^9.
    for &count in &counts {
        let dto = ReplicatedTokenBucket {
            bucket_id: 7,
            template_id: SCUTE_SWARM_TEMPLATE,
            controller: 1,
            owner: 1,
            count,
            counters_hash: 0,
            damage_marked: 0,
            power_effective: 1,
            toughness_effective: 1,
            flags: 0,
            combat_role: CombatRole::Idle.as_u8(),
            reserved: 0,
            timestamp: 1,
        };
        assert!(dto.wire_byte_len() <= 64);
    }
}
