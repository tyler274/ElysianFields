#![forbid(unsafe_code)]
//! G143.53 QA suite for `ef-roguelike-core`: deterministic 3-plane DAG reachability,
//! equation/curio/boon/protocol bounds, relic synergy caps, HP conservation, and
//! fail-closed snapshot validation.

use ef_mtg_rules::PlayerId;
use ef_roguelike_core::{
    Blessing, BlessingEnhancement, BlessingTier, BoundedRelicInventory, Curio, CurioKind,
    DagNodeKind, DagNodeSpec, DayNightPhase, DivergentEquation, EquationStatus, EquationTier,
    ExpeditionMode, GoldenBloodBoon, HsrPath, MAX_DAG_NODES, MAX_RELIC_STACKS_PER_TYPE,
    MAX_RELIC_SYNERGY_BONUS_BPS, MAX_THRESHOLD_PROTOCOL, MAX_TOTAL_RELIC_SLOTS, MapDagBoundsError,
    NodeId, PLANE_COUNT, PlaneIndex, PlaneMap, RoguelikeError, RoguelikeRunState, RunHpState,
    RunRng, ThresholdProtocol, blessing_path_weight, evaluate_equations,
    validate_roguelike_map_dag,
};

#[test]
fn plane_map_dag_determinism_reachability_and_transition_guards() {
    for seed in [1u64, 42, 0xCAFE_BABE] {
        let mut rng_a = RunRng::new(seed);
        let mut rng_b = RunRng::new(seed);
        let map_a = PlaneMap::generate(seed, &mut rng_a);
        let map_b = PlaneMap::generate(seed, &mut rng_b);
        assert_eq!(map_a, map_b, "map generation must be deterministic");
        for p in 1..=PLANE_COUNT {
            let idx = PlaneIndex::new(p).expect("valid plane index");
            assert!(
                map_a.plane_reaches_boss(idx),
                "plane {p} must reach boss for seed {seed}"
            );
        }
    }
    assert!(matches!(
        PlaneIndex::new(0),
        Err(RoguelikeError::InvalidPlaneIndex(0))
    ));
    assert!(matches!(
        PlaneIndex::new(PLANE_COUNT + 1),
        Err(RoguelikeError::InvalidPlaneIndex(4))
    ));

    // Validate DAG rejection paths.
    assert_eq!(
        validate_roguelike_map_dag(&[], 0, 0),
        Err(MapDagBoundsError::EmptyDag)
    );
    let oversized: Vec<DagNodeSpec> = (0..=MAX_DAG_NODES)
        .map(|i| DagNodeSpec {
            node_id: i as u16,
            kind: DagNodeKind::Combat,
            next_ids: Vec::new(),
        })
        .collect();
    assert_eq!(
        validate_roguelike_map_dag(&oversized, 0, 1),
        Err(MapDagBoundsError::TooManyNodes {
            count: MAX_DAG_NODES + 1,
            max: MAX_DAG_NODES,
        })
    );
    let dup = vec![
        DagNodeSpec {
            node_id: 1,
            kind: DagNodeKind::Start,
            next_ids: vec![],
        },
        DagNodeSpec {
            node_id: 1,
            kind: DagNodeKind::Boss,
            next_ids: vec![],
        },
    ];
    assert_eq!(
        validate_roguelike_map_dag(&dup, 1, 1),
        Err(MapDagBoundsError::DuplicateNodeId { node_id: 1 })
    );
    let disconnected_cycle = vec![
        DagNodeSpec {
            node_id: 0,
            kind: DagNodeKind::Start,
            next_ids: vec![1],
        },
        DagNodeSpec {
            node_id: 1,
            kind: DagNodeKind::Boss,
            next_ids: vec![],
        },
        DagNodeSpec {
            node_id: 10,
            kind: DagNodeKind::Combat,
            next_ids: vec![11],
        },
        DagNodeSpec {
            node_id: 11,
            kind: DagNodeKind::Combat,
            next_ids: vec![10],
        },
    ];
    assert!(matches!(
        validate_roguelike_map_dag(&disconnected_cycle, 0, 1),
        Err(MapDagBoundsError::CycleDetected { .. })
    ));
    let unreachable_boss = vec![
        DagNodeSpec {
            node_id: 0,
            kind: DagNodeKind::Start,
            next_ids: vec![1],
        },
        DagNodeSpec {
            node_id: 1,
            kind: DagNodeKind::Combat,
            next_ids: vec![],
        },
        DagNodeSpec {
            node_id: 2,
            kind: DagNodeKind::Boss,
            next_ids: vec![],
        },
    ];
    assert_eq!(
        validate_roguelike_map_dag(&unreachable_boss, 0, 2),
        Err(MapDagBoundsError::UnreachableBoss {
            start_node_id: 0,
            boss_node_id: 2,
        })
    );
}

#[test]
fn divergent_equations_curios_boons_and_threshold_protocol_bounds() {
    assert_eq!(blessing_path_weight(BlessingEnhancement::Base), 1);
    assert_eq!(blessing_path_weight(BlessingEnhancement::Enhanced), 2);

    let catalog = vec![
        DivergentEquation {
            id: "dual_eq".to_owned(),
            name: "Starlight Forge".to_owned(),
            tier: EquationTier::TwoStar,
            primary_path: HsrPath::Destruction,
            primary_required: 2,
            secondary_path: HsrPath::Preservation,
            secondary_required: 1,
            effect_summary: "Shields amplify follow-ups.".to_owned(),
        },
        DivergentEquation {
            id: "mono_eq".to_owned(),
            name: "Pure Destruction".to_owned(),
            tier: EquationTier::Boundary,
            primary_path: HsrPath::Destruction,
            primary_required: 2,
            secondary_path: HsrPath::Destruction,
            secondary_required: 1,
            effect_summary: "Heavy burst scaling.".to_owned(),
        },
    ];

    let base = vec![
        Blessing {
            id: "b1".to_owned(),
            name: "Spark".to_owned(),
            path: HsrPath::Destruction,
            tier: BlessingTier::OneStar,
            enhancement: BlessingEnhancement::Enhanced,
            summary: "Burst".to_owned(),
        },
        Blessing {
            id: "b2".to_owned(),
            name: "Bulwark".to_owned(),
            path: HsrPath::Preservation,
            tier: BlessingTier::OneStar,
            enhancement: BlessingEnhancement::Base,
            summary: "Shield".to_owned(),
        },
    ];
    let statuses = evaluate_equations(&base, &catalog);
    assert_eq!(statuses[0], ("dual_eq".to_owned(), EquationStatus::Active));
    assert_eq!(statuses[1], ("mono_eq".to_owned(), EquationStatus::Dormant));

    let curio_w = Curio {
        id: "cw".to_owned(),
        name: "Compass".to_owned(),
        kind: CurioKind::Weighted {
            target_path: HsrPath::Hunt,
        },
        summary: "Bias Hunt.".to_owned(),
    };
    let curio_n = Curio {
        id: "cn".to_owned(),
        name: "Cracked Seal".to_owned(),
        kind: CurioKind::Negative,
        summary: "Hazard.".to_owned(),
    };
    assert_eq!(curio_w.weighted_path(), Some(HsrPath::Hunt));
    assert!(!curio_w.is_negative());
    assert!(curio_n.is_negative());
    assert_eq!(curio_n.weighted_path(), None);

    let mut boon = GoldenBloodBoon {
        id: "gbb".to_owned(),
        name: "Dawn Ember".to_owned(),
        day_bonus: "Day bonus".to_owned(),
        night_bonus: "Night bonus".to_owned(),
        active_phase: DayNightPhase::Day,
    };
    assert_eq!(boon.active_bonus(), "Day bonus");
    assert_eq!(boon.advance_cycle(), DayNightPhase::Night);
    assert_eq!(boon.active_bonus(), "Night bonus");

    for lvl in 0..=MAX_THRESHOLD_PROTOCOL {
        let proto = ThresholdProtocol::new(lvl).expect("valid threshold protocol");
        let mods = proto.modifiers();
        assert_eq!(mods.enemy_hp_bps, 10_000 + u32::from(lvl) * 1_500);
        assert!(mods.starting_gold_delta <= 0);
    }
    assert!(matches!(
        ThresholdProtocol::new(MAX_THRESHOLD_PROTOCOL + 1),
        Err(RoguelikeError::InvalidThresholdProtocol(9))
    ));
}

#[test]
fn relic_inventory_caps_hp_conservation_and_snapshot_validation() {
    let mut inv = BoundedRelicInventory::new();
    for slot in 0..MAX_TOTAL_RELIC_SLOTS {
        assert_eq!(
            inv.add_relic_stack(slot as u16, 1),
            Ok(1),
            "slot {slot} must fit within cap"
        );
    }
    assert_eq!(
        inv.add_relic_stack(999, 1),
        Err(MapDagBoundsError::RelicSlotCapExceeded {
            max: MAX_TOTAL_RELIC_SLOTS,
        })
    );
    assert_eq!(
        inv.add_relic_stack(0, MAX_RELIC_STACKS_PER_TYPE),
        Err(MapDagBoundsError::RelicStackCapExceeded {
            relic_id: 0,
            next: u16::from(MAX_RELIC_STACKS_PER_TYPE) + 1,
            max: MAX_RELIC_STACKS_PER_TYPE,
        })
    );
    assert_eq!(
        inv.compute_synergy_bonus_bps(1_000),
        MAX_RELIC_SYNERGY_BONUS_BPS
    );

    assert_eq!(RunHpState::new(0), Err(MapDagBoundsError::InvalidMaxHp));
    let mut hp = RunHpState::new(100).expect("valid max hp");
    assert_eq!(hp.apply_damage(u32::MAX), 0);
    assert!(!hp.is_alive());
    assert_eq!(hp.apply_heal(u32::MAX), 100);
    assert!(hp.is_alive());

    // Snapshot roundtrip & fail-closed guards.
    let mut run = RoguelikeRunState::new(
        777,
        ExpeditionMode::solo(PlayerId(0)),
        ThresholdProtocol::new(3).expect("valid proto"),
        120,
        Vec::new(),
    )
    .expect("valid run");
    let json = run.to_snapshot_json().expect("serialize");
    let restored = RoguelikeRunState::from_snapshot_json(&json).expect("deserialize");
    assert_eq!(restored.current_node, run.current_node);

    // Illegal jump rejected without moving current_node.
    let illegal = NodeId(999);
    assert!(matches!(
        run.move_to_node(illegal),
        Err(RoguelikeError::UnknownNode(NodeId(999)))
    ));

    // Mutated snapshot with current > max HP must fail closed.
    let mut bad_hp = run.clone();
    bad_hp.squad_hp.current = bad_hp.squad_hp.max + 1;
    let bad_json = bad_hp.to_snapshot_json().expect("serialize bad");
    assert!(RoguelikeRunState::from_snapshot_json(&bad_json).is_err());

    // Wrong plane count fails closed.
    let mut bad_planes = run;
    bad_planes.map.planes.pop();
    let bad_planes_json = bad_planes.to_snapshot_json().expect("serialize bad planes");
    assert!(RoguelikeRunState::from_snapshot_json(&bad_planes_json).is_err());
}
