use std::time::Instant;

use ef_gpu_ecs_swarms::{
    BatchedTriggerQueue, CombatRole, MAX_REPLICATED_TOKEN_BUCKET_BYTES,
    REPLICATED_TOKEN_BUCKET_BYTES, ReplicatedTokenBucket, SwarmError, TOKEN_FLAG_ATTACHMENT_FREE,
    TokenEquivalenceKey, TokenMutation, TokenStatusFlags, TokenSwarmRegistry, TriggerKind,
    format_token_badge, logarithmic_stack_height,
};

const SCUTE_SWARM_TEMPLATE: u64 = 0x5C07_E001;
const KRENKO_GOBLIN_TEMPLATE: u64 = 0x60B1_1001;

#[test]
fn scute_swarm_exponential_doubling_20_landfalls_is_o_buckets_and_sub_5ms() {
    let start = Instant::now();

    let mut reg = TokenSwarmRegistry::new();
    let base_key = TokenEquivalenceKey::new_token(SCUTE_SWARM_TEMPLATE, 0, 0);
    let seed_id = reg
        .spawn_or_coalesce(base_key, 1, 1, 1)
        .expect("seed scute insect");

    let mut triggers = BatchedTriggerQueue::new();
    for _landfall in 0..20_u32 {
        let current = reg.total_token_count();
        let _ = triggers
            .enqueue_batched(
                TriggerKind::Landfall,
                SCUTE_SWARM_TEMPLATE,
                0,
                0,
                current,
                0,
            )
            .expect("batch landfall triggers");
        let _batch = triggers
            .resolve_top_batch()
            .expect("resolve landfall batch");
        let _added = reg
            .double_matching_buckets(SCUTE_SWARM_TEMPLATE, 0)
            .expect("double scute swarm");
    }

    let layers = reg.project_buckets_for_layers();
    let dtos = reg.to_replicated_dtos();
    let wire_bytes_total: usize = dtos
        .iter()
        .map(|dto| {
            let encoded = dto.to_le_bytes();
            assert_eq!(encoded.len(), REPLICATED_TOKEN_BUCKET_BYTES);
            assert!(encoded.len() <= MAX_REPLICATED_TOKEN_BUCKET_BYTES);
            assert_eq!(ReplicatedTokenBucket::from_le_bytes(encoded), *dto);
            encoded.len()
        })
        .sum();
    let visual = reg.visual_summary(8, 256);
    let sba = reg.run_state_based_actions();
    let elapsed = start.elapsed();

    eprintln!(
        "BENCH scute_swarm_20_landfalls: tokens={} buckets={} layer_descs={} wire_bytes={} elapsed_us={}",
        reg.total_token_count(),
        reg.bucket_count(),
        layers.len(),
        wire_bytes_total,
        elapsed.as_micros()
    );

    assert_eq!(seed_id, 1);
    assert_eq!(reg.total_token_count(), 1_048_576);
    assert!(reg.bucket_count() <= 16);
    assert_eq!(reg.bucket_count(), 1);
    assert_eq!(layers.len(), 1);
    assert_eq!(layers[0].count, 1_048_576);
    assert_eq!(sba.buckets_destroyed, 0);
    assert_eq!(sba.surviving_tokens, 1_048_576);
    assert!(wire_bytes_total < 1_024);
    assert_eq!(visual.entries[0].stack_height, 8);
    assert_eq!(visual.entries[0].badge, "\u{00d7}1.0M");
    assert!(
        elapsed.as_millis() < 5,
        "Scute Swarm 20-landfall rules+layer+SBA exceeded 5ms budget: {elapsed:?}"
    );
}

#[test]
fn krenko_partial_combat_split_and_sweep_preserves_exact_counts_and_determinism() {
    let start = Instant::now();
    let mut reg = TokenSwarmRegistry::new();
    let goblin_key = TokenEquivalenceKey::new_token(KRENKO_GOBLIN_TEMPLATE, 0, 0);
    let root_id = reg
        .spawn_or_coalesce(goblin_key, 10_000, 1, 1)
        .expect("spawn 10k goblins");

    // Attack with 300 of 10,000 Goblins (tap = true).
    let atk = reg
        .split_bucket(root_id, 300, TokenMutation::DeclareAttack { tap: true })
        .expect("split attackers");
    assert_eq!(atk.remainder_bucket_id, Some(root_id));
    assert!(!atk.coalesced_into_existing);
    assert_eq!(reg.get(root_id).expect("remainder").count, 9_700);
    assert_eq!(reg.get(atk.target_bucket_id).expect("atk").count, 300);

    // Block with 50 untapped Goblins.
    let blk = reg
        .split_bucket(root_id, 50, TokenMutation::DeclareBlock)
        .expect("split blockers");
    assert_eq!(reg.get(root_id).expect("idle").count, 9_650);
    assert_eq!(reg.get(blk.target_bucket_id).expect("blk").count, 50);

    // Mark 1 damage on 25 of the 300 attacking Goblins.
    let dmg = reg
        .split_bucket(atk.target_bucket_id, 25, TokenMutation::AddDamage(1))
        .expect("split damaged attackers");
    assert_eq!(
        reg.get(atk.target_bucket_id).expect("undamaged atk").count,
        275
    );
    assert_eq!(
        reg.get(dmg.target_bucket_id).expect("damaged atk").count,
        25
    );
    assert_eq!(reg.bucket_count(), 4);
    assert_eq!(reg.total_token_count(), 10_000);

    // Verify deterministic (timestamp, object_identity) ordering.
    let ordered = reg.buckets_in_timestamp_order();
    for pair in ordered.windows(2) {
        assert!(
            (pair[0].timestamp, pair[0].object_identity)
                < (pair[1].timestamp, pair[1].object_identity)
        );
    }

    // Cast -1/-1 sweep across all Goblins -> O(buckets) SBA destroys all 4 buckets / 10,000 tokens.
    let touched = reg.apply_global_pt_sweep(None, -1, -1);
    assert_eq!(touched, 4);
    let sba = reg.run_state_based_actions();
    let elapsed = start.elapsed();

    eprintln!(
        "BENCH krenko_split_sweep: touched={touched} destroyed={} surviving={} elapsed_us={}",
        sba.tokens_destroyed,
        sba.surviving_tokens,
        elapsed.as_micros()
    );

    assert_eq!(sba.buckets_destroyed, 4);
    assert_eq!(sba.tokens_destroyed, 10_000);
    assert_eq!(sba.surviving_buckets, 0);
    assert_eq!(sba.surviving_tokens, 0);
    assert_eq!(reg.bucket_count(), 0);
    assert_eq!(reg.total_token_count(), 0);
}

#[test]
fn split_on_divergence_re_coalesces_siblings_and_isolates_attached_tokens() {
    let mut reg = TokenSwarmRegistry::new();
    let key = TokenEquivalenceKey::new_token(KRENKO_GOBLIN_TEMPLATE, 0, 0);
    let root = reg.spawn_or_coalesce(key, 100, 1, 1).expect("spawn 100");

    // Split 10 attacking, 5 enchanted (attachment_free = false), 3 targeted.
    let atk = reg
        .split_bucket(root, 10, TokenMutation::DeclareAttack { tap: false })
        .expect("atk");
    let attached = reg
        .split_bucket(
            root,
            5,
            TokenMutation::Batch(vec![
                TokenMutation::Attach,
                TokenMutation::AddPlusOneCounters(1),
            ]),
        )
        .expect("attached");
    let targeted = reg
        .split_bucket(root, 3, TokenMutation::SetTargeted(true))
        .expect("targeted");

    assert_eq!(reg.bucket_count(), 4);
    assert!(
        !reg.get(attached.target_bucket_id)
            .expect("att")
            .key
            .can_coalesce()
    );
    assert!(
        !reg.get(targeted.target_bucket_id)
            .expect("tgt")
            .key
            .can_coalesce()
    );
    assert_eq!(
        reg.get(atk.target_bucket_id).expect("atk").key.combat_role,
        CombatRole::Attacking
    );

    // Clearing combat/damage/targeted merges atk (10) and targeted (3) back into root (82) -> 95,
    // while attached (5) stays strictly isolated!
    let merges = reg.clear_combat_and_damage().expect("clear and coalesce");
    assert_eq!(merges, 2);
    assert_eq!(reg.bucket_count(), 2);
    assert_eq!(reg.get(root).expect("root merged").count, 95);
    assert_eq!(
        reg.get(attached.target_bucket_id)
            .expect("attached isolated")
            .count,
        5
    );

    // Even if we detach without removing the +1/+1 counter, counters_hash keeps them separate.
    let detached = reg
        .split_bucket(attached.target_bucket_id, 5, TokenMutation::DetachAll)
        .expect("detach");
    assert!(!detached.coalesced_into_existing);
    assert_eq!(reg.bucket_count(), 2);

    // Adding a -1/-1 counter cancels the +1/+1 counter (CR 704.5q) and auto-re-coalesces all 100!
    let canceled = reg
        .split_bucket(
            detached.target_bucket_id,
            5,
            TokenMutation::AddMinusOneCounters(1),
        )
        .expect("cancel counters");
    assert!(canceled.coalesced_into_existing);
    assert_eq!(canceled.target_bucket_id, root);
    assert_eq!(reg.bucket_count(), 1);
    assert_eq!(reg.get(root).expect("all merged").count, 100);
}

#[test]
fn batched_trigger_queue_apnap_collapse_and_peel_one() {
    let mut queue = BatchedTriggerQueue::new();

    let p0_a = queue
        .enqueue_batched(TriggerKind::Landfall, SCUTE_SWARM_TEMPLATE, 0, 0, 1_000, 1)
        .expect("p0 batch 1");
    let _p1 = queue
        .enqueue_batched(TriggerKind::Dies, KRENKO_GOBLIN_TEMPLATE, 1, 1, 500, 2)
        .expect("p1 batch");
    let _p2 = queue
        .enqueue_batched(TriggerKind::Etb, 0xBEEF, 2, 2, 250, 3)
        .expect("p2 batch");
    // Collapses directly into p0's existing Landfall batch.
    let p0_b = queue
        .enqueue_batched(TriggerKind::Landfall, SCUTE_SWARM_TEMPLATE, 0, 0, 500, 1)
        .expect("p0 batch 2");

    assert_eq!(p0_a, p0_b);
    assert_eq!(queue.batch_count(), 3);
    assert_eq!(queue.total_pending_triggers(), 2_250);

    // APNAP LIFO: apnap_rank 2 sits on top of the stack and resolves first.
    let peeled = queue.peel_one().expect("peel single trigger");
    assert_eq!(peeled.apnap_rank, 2);
    assert_eq!(peeled.kind, TriggerKind::Etb);
    assert_eq!(peeled.remaining_in_batch, 249);
    assert_eq!(queue.batch_count(), 3);
    assert_eq!(queue.total_pending_triggers(), 2_249);

    let top_rest = queue.resolve_top_batch().expect("resolve remaining p2");
    assert_eq!(top_rest.apnap_rank, 2);
    assert_eq!(top_rest.trigger_count, 249);

    let mid = queue.resolve_top_batch().expect("resolve p1");
    assert_eq!(mid.apnap_rank, 1);
    assert_eq!(mid.trigger_count, 500);

    let bot = queue.resolve_top_batch().expect("resolve p0");
    assert_eq!(bot.apnap_rank, 0);
    assert_eq!(bot.trigger_count, 1_500);
    assert!(queue.is_empty());
}

#[test]
fn replicated_dto_size_is_o1_under_96_bytes_for_any_population() {
    for count in [1_u64, 10, 1_200, 1_000_000, 1_048_576, u64::MAX] {
        let dto = ReplicatedTokenBucket {
            bucket_id: 42,
            template_id: SCUTE_SWARM_TEMPLATE,
            controller: 0,
            owner: 0,
            count,
            counters_hash: 0xDEAD_BEEF,
            damage_marked: 1,
            power_effective: 1,
            toughness_effective: 1,
            flags: TokenStatusFlags::from_bits(TOKEN_FLAG_ATTACHMENT_FREE).bits(),
            combat_role: CombatRole::Attacking.as_u8(),
            reserved: 0,
            timestamp: 99,
        };
        let wire = dto.to_le_bytes();
        assert_eq!(wire.len(), 64);
        assert!(wire.len() <= MAX_REPLICATED_TOKEN_BUCKET_BYTES);
        assert_eq!(dto.wire_byte_len(), 64);
        assert_eq!(ReplicatedTokenBucket::from_le_bytes(wire), dto);
    }
}

#[test]
fn rule0_cap_and_invalid_splits_fail_closed_and_log_badges_format_cleanly() {
    let mut capped = TokenSwarmRegistry::with_max_tokens_per_bucket(1_000);
    let key = TokenEquivalenceKey::new_token(SCUTE_SWARM_TEMPLATE, 0, 0);
    let id = capped.spawn_or_coalesce(key, 600, 1, 1).expect("spawn 600");
    assert!(matches!(
        capped.double_matching_buckets(SCUTE_SWARM_TEMPLATE, 0),
        Err(SwarmError::BucketCapExceeded {
            bucket_id: 1,
            attempted: 1_200,
            cap: 1_000,
        })
    ));
    assert!(matches!(
        capped.split_bucket(id, 0, TokenMutation::SetTapped(true)),
        Err(SwarmError::InvalidSplitCount { .. })
    ));
    assert!(matches!(
        capped.split_bucket(id, 601, TokenMutation::SetTapped(true)),
        Err(SwarmError::InvalidSplitCount { .. })
    ));
    assert!(matches!(
        capped.split_bucket(999, 1, TokenMutation::SetTapped(true)),
        Err(SwarmError::BucketNotFound { bucket_id: 999 })
    ));

    // Logarithmic stack height: min(max_height, 1 + floor(log2(count)))
    assert_eq!(logarithmic_stack_height(0, 8), 0);
    assert_eq!(logarithmic_stack_height(1, 8), 1);
    assert_eq!(logarithmic_stack_height(2, 8), 2);
    assert_eq!(logarithmic_stack_height(4, 8), 3);
    assert_eq!(logarithmic_stack_height(128, 8), 8);
    assert_eq!(logarithmic_stack_height(1_048_576, 8), 8);

    // Human-readable integer-only badge formatting
    assert_eq!(format_token_badge(12), "\u{00d7}12");
    assert_eq!(format_token_badge(1_200), "\u{00d7}1.2K");
    assert_eq!(format_token_badge(1_000_000), "\u{00d7}1.0M");
    assert_eq!(format_token_badge(1_048_576), "\u{00d7}1.0M");
}
