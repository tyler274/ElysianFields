#![forbid(unsafe_code)]
//! Audit QA tests for `ef-roguelike-core` full-range HP conservation, DAG
//! acyclicity/reachability validation, relic caps, and snapshot integrity.

use ef_mtg_rules::PlayerId;
use ef_roguelike_core::{
    BoundedRelicInventory, DagNodeKind, DagNodeSpec, ExpeditionMode, MAX_DAG_NODES,
    MAX_RELIC_STACKS_PER_TYPE, MAX_RELIC_SYNERGY_BONUS_BPS, MAX_TOTAL_RELIC_SLOTS,
    MapDagBoundsError, RoguelikeError, RoguelikeRunState, RunHpState, RunRng, ThresholdProtocol,
    apply_hp_delta_pure, can_add_relic_stack_pure, can_enter_boss_gate_pure, check_boss_gate,
    validate_roguelike_map_dag,
};

#[test]
fn hp_conservation_exact_across_full_u32_range_and_relic_caps() {
    assert_eq!(RunHpState::new(0), Err(MapDagBoundsError::InvalidMaxHp));

    // Existing contract clamps each apply_damage/apply_heal step to i32::MAX.
    let mut hp = RunHpState::new(u32::MAX).expect("valid max hp");
    assert_eq!(hp.apply_damage(u32::MAX), u32::MAX - (i32::MAX as u32));
    assert_eq!(hp.apply_damage(u32::MAX), 1);
    assert_eq!(hp.apply_damage(1), 0);
    assert!(!hp.is_alive());
    assert_eq!(hp.apply_heal(u32::MAX), i32::MAX as u32);
    assert_eq!(hp.apply_heal(u32::MAX), (i32::MAX as u32) * 2);
    assert_eq!(hp.apply_heal(1), u32::MAX);
    assert!(hp.is_alive());

    // Direct out-of-range struct input still clamps unconditionally to 0..=max_hp.
    let mut corrupted = RunHpState {
        current_hp: 999,
        max_hp: 100,
    };
    assert_eq!(corrupted.apply_damage(10), 90);
    assert_eq!(apply_hp_delta_pure(999, 100, 0), 100);
    assert_eq!(apply_hp_delta_pure(5, 100, i32::MIN), 0);
    assert_eq!(apply_hp_delta_pure(5, 100, i32::MAX), 100);

    // Boss gate fails closed until held_keys >= required_keys.
    assert!(!can_enter_boss_gate_pure(3, 2));
    assert!(can_enter_boss_gate_pure(3, 3));
    assert_eq!(
        check_boss_gate(3, 2),
        Err(MapDagBoundsError::BossGateLocked {
            required_keys: 3,
            held_keys: 2,
        })
    );

    // Relic inventory enforces stack cap, slot cap, and synergy ceiling.
    assert!(!can_add_relic_stack_pure(
        MAX_RELIC_STACKS_PER_TYPE,
        1,
        MAX_RELIC_STACKS_PER_TYPE
    ));
    let mut inv = BoundedRelicInventory::new();
    for id in 0..MAX_TOTAL_RELIC_SLOTS {
        assert_eq!(
            inv.add_relic_stack(id as u16, MAX_RELIC_STACKS_PER_TYPE)
                .expect("slot"),
            MAX_RELIC_STACKS_PER_TYPE
        );
    }
    assert_eq!(
        inv.add_relic_stack(999, 1),
        Err(MapDagBoundsError::RelicSlotCapExceeded {
            max: MAX_TOTAL_RELIC_SLOTS,
        })
    );
    assert!(matches!(
        inv.add_relic_stack(0, 1),
        Err(MapDagBoundsError::RelicStackCapExceeded { .. })
    ));
    assert_eq!(
        inv.compute_synergy_bonus_bps(1_000),
        MAX_RELIC_SYNERGY_BONUS_BPS
    );
}

#[test]
fn dag_validation_rejects_cycles_overflow_and_snapshot_corruption() {
    assert_eq!(
        validate_roguelike_map_dag(&[], 0, 0),
        Err(MapDagBoundsError::EmptyDag)
    );

    let oversized: Vec<DagNodeSpec> = (0..=MAX_DAG_NODES)
        .map(|i| DagNodeSpec {
            node_id: i as u16,
            kind: DagNodeKind::Combat,
            next_ids: vec![],
        })
        .collect();
    assert!(matches!(
        validate_roguelike_map_dag(&oversized, 0, MAX_DAG_NODES as u16),
        Err(MapDagBoundsError::TooManyNodes { .. })
    ));

    // Disconnected cycle must still be caught by acyclicity check.
    let disconnected_cycle = vec![
        DagNodeSpec {
            node_id: 1,
            kind: DagNodeKind::Start,
            next_ids: vec![2],
        },
        DagNodeSpec {
            node_id: 2,
            kind: DagNodeKind::Boss,
            next_ids: vec![],
        },
        DagNodeSpec {
            node_id: 10,
            kind: DagNodeKind::Event,
            next_ids: vec![11],
        },
        DagNodeSpec {
            node_id: 11,
            kind: DagNodeKind::Event,
            next_ids: vec![10],
        },
    ];
    assert!(matches!(
        validate_roguelike_map_dag(&disconnected_cycle, 1, 2),
        Err(MapDagBoundsError::CycleDetected { .. })
    ));

    // Unreachable boss fails closed.
    let unreachable = vec![
        DagNodeSpec {
            node_id: 1,
            kind: DagNodeKind::Start,
            next_ids: vec![],
        },
        DagNodeSpec {
            node_id: 2,
            kind: DagNodeKind::Boss,
            next_ids: vec![],
        },
    ];
    assert_eq!(
        validate_roguelike_map_dag(&unreachable, 1, 2),
        Err(MapDagBoundsError::UnreachableBoss {
            start_node_id: 1,
            boss_node_id: 2,
        })
    );

    // Determinism of RunRng and RoguelikeRunState snapshot round-trip.
    let mut rng_a = RunRng::new(0x5eed_cafe);
    let mut rng_b = RunRng::new(0x5eed_cafe);
    assert_eq!(rng_a.next_u64(), rng_b.next_u64());
    assert_eq!(rng_a.gen_range(17), rng_b.gen_range(17));

    let run = RoguelikeRunState::new(
        777,
        ExpeditionMode::solo(PlayerId(1)),
        ThresholdProtocol::new(3).expect("valid protocol"),
        100,
        vec![],
    )
    .expect("run");
    let json = run.to_snapshot_json().expect("serialize");
    let restored = RoguelikeRunState::from_snapshot_json(&json).expect("round-trip");
    assert_eq!(restored, run);

    // Corrupted HP > max must be rejected on reload.
    let bad_json = json.replace("\"current\":100,\"max\":100", "\"current\":101,\"max\":100");
    assert!(matches!(
        RoguelikeRunState::from_snapshot_json(&bad_json),
        Err(RoguelikeError::Serialization(_))
    ));
}
