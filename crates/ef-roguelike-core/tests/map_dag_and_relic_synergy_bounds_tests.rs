#![forbid(unsafe_code)]
//! Integration tests for roguelike DAG reachability/acyclicity, boss-gate key
//! enforcement, relic stack/synergy caps, and HP conservation.

use ef_roguelike_core::{
    BoundedRelicInventory, DagNodeKind, DagNodeSpec, MAP_DAG_KANI_HARNESS_COUNT,
    MAX_RELIC_STACKS_PER_TYPE, MAX_RELIC_SYNERGY_BONUS_BPS, MapDagBoundsError, RunHpState,
    check_boss_gate, validate_roguelike_map_dag,
};

#[test]
fn dag_validation_confirms_boss_reachability_and_rejects_cycles_and_unreachable_boss() {
    assert_eq!(MAP_DAG_KANI_HARNESS_COUNT, 2);

    let dag = vec![
        DagNodeSpec {
            node_id: 0,
            kind: DagNodeKind::Start,
            next_ids: vec![1, 2],
        },
        DagNodeSpec {
            node_id: 1,
            kind: DagNodeKind::Combat,
            next_ids: vec![3],
        },
        DagNodeSpec {
            node_id: 2,
            kind: DagNodeKind::Event,
            next_ids: vec![3],
        },
        DagNodeSpec {
            node_id: 3,
            kind: DagNodeKind::Boss,
            next_ids: vec![],
        },
    ];
    let report = validate_roguelike_map_dag(&dag, 0, 3).expect("valid DAG passes");
    assert!(report.acyclic);
    assert!(report.boss_reachable);
    assert_eq!(report.reachable_node_ids, vec![0, 1, 2, 3]);

    let mut cyclic = dag.clone();
    cyclic[3].next_ids.push(1);
    assert_eq!(
        validate_roguelike_map_dag(&cyclic, 0, 3),
        Err(MapDagBoundsError::CycleDetected { node_id: 1 })
    );

    let mut island = dag;
    island[1].next_ids.clear();
    island[2].next_ids.clear();
    assert_eq!(
        validate_roguelike_map_dag(&island, 0, 3),
        Err(MapDagBoundsError::UnreachableBoss {
            start_node_id: 0,
            boss_node_id: 3,
        })
    );

    assert_eq!(
        check_boss_gate(3, 2),
        Err(MapDagBoundsError::BossGateLocked {
            required_keys: 3,
            held_keys: 2,
        })
    );
    assert_eq!(check_boss_gate(3, 3), Ok(()));
}

#[test]
fn relic_stack_caps_synergy_ceiling_and_hp_conservation_hold() {
    let mut relics = BoundedRelicInventory::new();
    assert_eq!(relics.add_relic_stack(10, 3), Ok(3));
    assert_eq!(relics.add_relic_stack(10, 2), Ok(5));
    assert_eq!(
        relics.add_relic_stack(10, 1),
        Err(MapDagBoundsError::RelicStackCapExceeded {
            relic_id: 10,
            next: 6,
            max: MAX_RELIC_STACKS_PER_TYPE,
        })
    );
    assert_eq!(
        relics.compute_synergy_bonus_bps(2_000),
        MAX_RELIC_SYNERGY_BONUS_BPS
    );

    let mut hp = RunHpState::new(40).expect("valid max_hp");
    assert_eq!(hp.apply_damage(15), 25);
    assert_eq!(hp.apply_heal(100), 40);
    assert!(hp.is_alive());
    assert_eq!(hp.apply_damage(u32::MAX), 0);
    assert!(!hp.is_alive());
    assert_eq!(RunHpState::new(0), Err(MapDagBoundsError::InvalidMaxHp));
}
