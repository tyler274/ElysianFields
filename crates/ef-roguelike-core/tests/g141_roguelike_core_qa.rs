//! G141.34 QA integration tests for `ef-roguelike-core`.
//!
//! Covers Divergent Equation progression with base and enhanced blessing weights,
//! relic stack and synergy ceilings, DAG cycle/reachability and boss-gate bounds,
//! Threshold Protocol and co-op seating boundaries, map vote tie-breaking, and
//! deterministic run state snapshot round-trips.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_mtg_rules::PlayerId;
use ef_roguelike_core::{
    Blessing, BlessingEnhancement, BlessingTier, BoundedRelicInventory, DagNodeKind, DagNodeSpec,
    DivergentEquation, EquationStatus, EquationTier, ExpeditionMode, HsrPath,
    MAX_RELIC_STACKS_PER_TYPE, MAX_RELIC_SYNERGY_BONUS_BPS, MAX_THRESHOLD_PROTOCOL,
    MAX_TOTAL_RELIC_SLOTS, MapDagBoundsError, MapVoteTally, NodeId, RoguelikeError,
    RoguelikeRunState, ThresholdProtocol, add_blessing_counts, blessing_path_weight,
    check_boss_gate, evaluate_equations, evaluate_equations_from_counts, pooled_path_counts,
    validate_roguelike_map_dag,
};

fn mk_blessing(id: &str, path: HsrPath, enhancement: BlessingEnhancement) -> Blessing {
    Blessing {
        id: id.to_owned(),
        name: id.to_owned(),
        path,
        tier: BlessingTier::OneStar,
        enhancement,
        summary: "qa blessing".to_owned(),
    }
}

fn dual_path_eq(
    id: &str,
    primary: HsrPath,
    p_req: u32,
    secondary: HsrPath,
    s_req: u32,
) -> DivergentEquation {
    DivergentEquation {
        id: id.to_owned(),
        name: id.to_owned(),
        tier: EquationTier::TwoStar,
        primary_path: primary,
        primary_required: p_req,
        secondary_path: secondary,
        secondary_required: s_req,
        effect_summary: "qa equation".to_owned(),
    }
}

#[test]
fn divergent_equation_transitions_dormant_active_expanded_with_weighted_blessings() {
    assert_eq!(blessing_path_weight(BlessingEnhancement::Base), 1);
    assert_eq!(blessing_path_weight(BlessingEnhancement::Enhanced), 2);

    let catalog = vec![
        dual_path_eq("eq_dual", HsrPath::Destruction, 2, HsrPath::Preservation, 2),
        dual_path_eq("eq_mono", HsrPath::Hunt, 2, HsrPath::Hunt, 1),
    ];

    // Dormant when counts are below thresholds.
    let dormant = evaluate_equations(&[], &catalog);
    assert_eq!(
        dormant,
        vec![
            ("eq_dual".to_owned(), EquationStatus::Dormant),
            ("eq_mono".to_owned(), EquationStatus::Dormant),
        ]
    );

    // Exact thresholds via one Enhanced blessing (weight 2) per path -> Active.
    let exact = vec![
        mk_blessing("b_d1", HsrPath::Destruction, BlessingEnhancement::Enhanced),
        mk_blessing("b_p1", HsrPath::Preservation, BlessingEnhancement::Enhanced),
        mk_blessing("b_h1", HsrPath::Hunt, BlessingEnhancement::Enhanced),
        mk_blessing("b_h2", HsrPath::Hunt, BlessingEnhancement::Base),
    ];
    let active = evaluate_equations(&exact, &catalog);
    assert_eq!(
        active,
        vec![
            ("eq_dual".to_owned(), EquationStatus::Active),
            ("eq_mono".to_owned(), EquationStatus::Active),
        ]
    );

    // Only exceeding primary on a dual-path equation stays Active until secondary also exceeds.
    let mut partial_counts = BTreeMap::new();
    add_blessing_counts(&mut partial_counts, &exact);
    add_blessing_counts(
        &mut partial_counts,
        &[mk_blessing(
            "b_d2",
            HsrPath::Destruction,
            BlessingEnhancement::Base,
        )],
    );
    let still_active = evaluate_equations_from_counts(&partial_counts, &catalog);
    assert_eq!(
        still_active[0],
        ("eq_dual".to_owned(), EquationStatus::Active)
    );

    // Exceeding both dual thresholds (+1/+1) and mono threshold (+2) -> Expanded.
    add_blessing_counts(
        &mut partial_counts,
        &[
            mk_blessing("b_p2", HsrPath::Preservation, BlessingEnhancement::Base),
            mk_blessing("b_h3", HsrPath::Hunt, BlessingEnhancement::Enhanced),
        ],
    );
    let expanded = evaluate_equations_from_counts(&partial_counts, &catalog);
    assert_eq!(
        expanded,
        vec![
            ("eq_dual".to_owned(), EquationStatus::Expanded),
            ("eq_mono".to_owned(), EquationStatus::Expanded),
        ]
    );
}

#[test]
fn relic_inventory_enforces_stack_slot_and_synergy_ceilings() {
    let mut inv = BoundedRelicInventory::new();

    // Up to MAX_RELIC_STACKS_PER_TYPE succeeds; one more fails closed.
    assert_eq!(
        inv.add_relic_stack(10, MAX_RELIC_STACKS_PER_TYPE),
        Ok(MAX_RELIC_STACKS_PER_TYPE)
    );
    assert_eq!(
        inv.add_relic_stack(10, 1),
        Err(MapDagBoundsError::RelicStackCapExceeded {
            relic_id: 10,
            next: u16::from(MAX_RELIC_STACKS_PER_TYPE) + 1,
            max: MAX_RELIC_STACKS_PER_TYPE,
        })
    );
    assert_eq!(inv.total_stacks(), u32::from(MAX_RELIC_STACKS_PER_TYPE));

    // Fill remaining distinct slots up to MAX_TOTAL_RELIC_SLOTS.
    for slot in 1..MAX_TOTAL_RELIC_SLOTS {
        let id = u16::try_from(100 + slot).expect("slot fits in u16");
        assert_eq!(inv.add_relic_stack(id, 1), Ok(1));
    }
    assert_eq!(inv.stacks.len(), MAX_TOTAL_RELIC_SLOTS);
    assert_eq!(
        inv.add_relic_stack(999, 1),
        Err(MapDagBoundsError::RelicSlotCapExceeded {
            max: MAX_TOTAL_RELIC_SLOTS,
        })
    );

    // Synergy bonus is strictly clamped at MAX_RELIC_SYNERGY_BONUS_BPS even for huge rates.
    assert_eq!(
        inv.compute_synergy_bonus_bps(u16::MAX),
        MAX_RELIC_SYNERGY_BONUS_BPS
    );
    assert_eq!(inv.compute_synergy_bonus_bps(0), 0);
}

#[test]
fn map_dag_rejects_empty_cycles_and_unreachable_boss_and_checks_boss_gate() {
    assert_eq!(
        validate_roguelike_map_dag(&[], 0, 1),
        Err(MapDagBoundsError::EmptyDag)
    );

    let cyclic = vec![
        DagNodeSpec {
            node_id: 1,
            kind: DagNodeKind::Start,
            next_ids: vec![2],
        },
        DagNodeSpec {
            node_id: 2,
            kind: DagNodeKind::Combat,
            next_ids: vec![1, 3],
        },
        DagNodeSpec {
            node_id: 3,
            kind: DagNodeKind::Boss,
            next_ids: vec![],
        },
    ];
    assert_eq!(
        validate_roguelike_map_dag(&cyclic, 1, 3),
        Err(MapDagBoundsError::CycleDetected { node_id: 1 })
    );

    let disconnected = vec![
        DagNodeSpec {
            node_id: 1,
            kind: DagNodeKind::Start,
            next_ids: vec![2],
        },
        DagNodeSpec {
            node_id: 2,
            kind: DagNodeKind::Rest,
            next_ids: vec![],
        },
        DagNodeSpec {
            node_id: 3,
            kind: DagNodeKind::Boss,
            next_ids: vec![],
        },
    ];
    assert_eq!(
        validate_roguelike_map_dag(&disconnected, 1, 3),
        Err(MapDagBoundsError::UnreachableBoss {
            start_node_id: 1,
            boss_node_id: 3,
        })
    );

    let valid = vec![
        DagNodeSpec {
            node_id: 1,
            kind: DagNodeKind::Start,
            next_ids: vec![2],
        },
        DagNodeSpec {
            node_id: 2,
            kind: DagNodeKind::Elite,
            next_ids: vec![3],
        },
        DagNodeSpec {
            node_id: 3,
            kind: DagNodeKind::Boss,
            next_ids: vec![],
        },
    ];
    let report = validate_roguelike_map_dag(&valid, 1, 3).expect("valid DAG");
    assert!(report.acyclic);
    assert!(report.boss_reachable);
    assert_eq!(report.node_count, 3);
    assert_eq!(report.reachable_node_ids, vec![1, 2, 3]);

    assert_eq!(check_boss_gate(2, 2), Ok(()));
    assert_eq!(check_boss_gate(2, 3), Ok(()));
    assert_eq!(
        check_boss_gate(2, 1),
        Err(MapDagBoundsError::BossGateLocked {
            required_keys: 2,
            held_keys: 1,
        })
    );
}

#[test]
fn protocol_and_coop_party_boundary_validation_and_vote_tiebreak() {
    let max_proto = ThresholdProtocol::new(MAX_THRESHOLD_PROTOCOL).expect("max valid protocol");
    assert_eq!(max_proto.level(), MAX_THRESHOLD_PROTOCOL);
    assert_eq!(
        ThresholdProtocol::new(MAX_THRESHOLD_PROTOCOL + 1),
        Err(RoguelikeError::InvalidThresholdProtocol(
            MAX_THRESHOLD_PROTOCOL + 1
        ))
    );

    // Co-op requires 2..=4 unique seats including the leader.
    assert_eq!(
        ExpeditionMode::co_op(vec![PlayerId(1)], PlayerId(1)),
        Err(RoguelikeError::InvalidCoOpSeats(1))
    );
    assert_eq!(
        ExpeditionMode::co_op(
            vec![
                PlayerId(1),
                PlayerId(2),
                PlayerId(3),
                PlayerId(4),
                PlayerId(5)
            ],
            PlayerId(1),
        ),
        Err(RoguelikeError::InvalidCoOpSeats(5))
    );
    assert_eq!(
        ExpeditionMode::co_op(vec![PlayerId(1), PlayerId(1)], PlayerId(1)),
        Err(RoguelikeError::DuplicateSeat(PlayerId(1)))
    );
    assert_eq!(
        ExpeditionMode::co_op(vec![PlayerId(1), PlayerId(2)], PlayerId(9)),
        Err(RoguelikeError::LeaderNotSeated(PlayerId(9)))
    );

    let mode =
        ExpeditionMode::co_op(vec![PlayerId(1), PlayerId(2)], PlayerId(2)).expect("valid 2p coop");
    let mut votes = MapVoteTally::new();
    let n_a = NodeId(10);
    let n_b = NodeId(11);
    assert_eq!(
        votes.cast_vote_for_mode(&mode, PlayerId(99), n_a),
        Err(RoguelikeError::PlayerNotInExpedition(PlayerId(99)))
    );
    votes
        .cast_vote_for_mode(&mode, PlayerId(1), n_a)
        .expect("p1 vote");
    votes
        .cast_vote_for_mode(&mode, PlayerId(2), n_b)
        .expect("p2 vote");
    // Tie resolves to leader's vote (PlayerId(2) -> n_b).
    assert_eq!(votes.resolve_in_mode(&mode), Some(n_b));

    // Co-op pooled blessing counts aggregate across seats.
    let mut per_player = BTreeMap::new();
    per_player.insert(
        PlayerId(1),
        vec![mk_blessing(
            "p1_b",
            HsrPath::Harmony,
            BlessingEnhancement::Base,
        )],
    );
    per_player.insert(
        PlayerId(2),
        vec![mk_blessing(
            "p2_b",
            HsrPath::Harmony,
            BlessingEnhancement::Enhanced,
        )],
    );
    let pooled = pooled_path_counts(&per_player);
    assert_eq!(pooled.get(&HsrPath::Harmony), Some(&3));
}

#[test]
fn run_state_is_deterministic_and_snapshot_round_trips_losslessly() {
    let eqs = vec![dual_path_eq(
        "eq_det",
        HsrPath::Nihility,
        2,
        HsrPath::Elation,
        1,
    )];
    let mode_a = ExpeditionMode::solo(PlayerId(1));
    let mode_b = ExpeditionMode::solo(PlayerId(1));
    let proto = ThresholdProtocol::new(3).expect("protocol 3");

    let mut run_a =
        RoguelikeRunState::new(0xC0DE_5EED_0001, mode_a, proto, 100, eqs.clone()).expect("run a");
    let mut run_b =
        RoguelikeRunState::new(0xC0DE_5EED_0001, mode_b, proto, 100, eqs.clone()).expect("run b");
    assert_eq!(run_a.map, run_b.map);
    assert_eq!(
        run_a.to_snapshot_json().expect("json a"),
        run_b.to_snapshot_json().expect("json b")
    );

    run_a
        .add_blessing(
            PlayerId(1),
            mk_blessing("n1", HsrPath::Nihility, BlessingEnhancement::Enhanced),
        )
        .expect("add blessing");
    run_a
        .add_blessing(
            PlayerId(1),
            mk_blessing("e1", HsrPath::Elation, BlessingEnhancement::Base),
        )
        .expect("add blessing");
    assert_eq!(
        run_a.evaluate_equations(),
        vec![("eq_det".to_owned(), EquationStatus::Active)]
    );

    let json = run_a.to_snapshot_json().expect("serialize run_a");
    let restored = RoguelikeRunState::from_snapshot_json(&json).expect("restore run_a");
    assert_eq!(restored, run_a);

    // Malformed JSON or impossible HP state fails closed.
    assert!(RoguelikeRunState::from_snapshot_json("{bad json").is_err());
    run_b.squad_hp.current = run_b.squad_hp.max + 1;
    let bad_json = run_b.to_snapshot_json().expect("serialize tampered state");
    assert!(RoguelikeRunState::from_snapshot_json(&bad_json).is_err());
}
