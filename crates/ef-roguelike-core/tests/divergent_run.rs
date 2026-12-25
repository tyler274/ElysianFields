//! Integration tests for the headless 3-plane Divergent Universe roguelike engine.

use std::collections::BTreeMap;

use ef_mtg_rules::PlayerId;
use ef_roguelike_core::{
    Blessing, BlessingEnhancement, BlessingTier, Curio, CurioKind, DayNightPhase,
    DivergentEquation, DomainKind, EquationStatus, EquationTier, ExpeditionMode, GoldenBloodBoon,
    HsrPath, MapVoteTally, NodeId, PLANE_COUNT, PlaneIndex, PlaneMap, RoguelikeError,
    RoguelikeRunState, RunRng, SquadHp, ThresholdProtocol, VisitState, evaluate_equations,
    evaluate_equations_from_counts, pooled_path_counts, select_next_node,
};

fn blessing(id: &str, path: HsrPath, enhancement: BlessingEnhancement) -> Blessing {
    Blessing {
        id: id.to_owned(),
        name: id.to_owned(),
        path,
        tier: BlessingTier::OneStar,
        enhancement,
        summary: "Test blessing effect".to_owned(),
    }
}

fn sample_equations() -> Vec<DivergentEquation> {
    vec![
        DivergentEquation {
            id: "eq-molten-knight".to_owned(),
            name: "Molten Knight".to_owned(),
            tier: EquationTier::TwoStar,
            primary_path: HsrPath::Destruction,
            primary_required: 2,
            secondary_path: HsrPath::Preservation,
            secondary_required: 1,
            effect_summary: "Shield break triggers blast follow-up damage.".to_owned(),
        },
        DivergentEquation {
            id: "eq-boundary-echo".to_owned(),
            name: "Boundary Echo".to_owned(),
            tier: EquationTier::Boundary,
            primary_path: HsrPath::Erudition,
            primary_required: 3,
            secondary_path: HsrPath::Hunt,
            secondary_required: 2,
            effect_summary: "Critical ultimates advance the next action.".to_owned(),
        },
    ]
}

#[test]
fn deterministic_three_plane_dag_and_traversal_validation() {
    let seed = 0x5EED_C0DE_1234_5678;
    let mut rng_a = RunRng::new(seed);
    let mut rng_b = RunRng::new(seed);
    let mut rng_c = RunRng::new(seed + 1);

    let map_a = PlaneMap::generate(seed, &mut rng_a);
    let map_b = PlaneMap::generate(seed, &mut rng_b);
    let map_c = PlaneMap::generate(seed + 1, &mut rng_c);

    assert_eq!(map_a, map_b);
    assert_eq!(rng_a, rng_b);
    assert_ne!(map_a.planes, map_c.planes);
    assert_eq!(map_a.planes.len(), usize::from(PLANE_COUNT));

    // Validate plane bounds helper.
    assert!(PlaneIndex::new(0).is_err());
    assert!(PlaneIndex::new(4).is_err());

    // Every plane must have exactly one Boss node reachable from row 0.
    for plane_num in 1..=PLANE_COUNT {
        let plane = PlaneIndex::new(plane_num).expect("valid plane");
        let bosses = map_a
            .plane_nodes(plane)
            .iter()
            .filter(|node| node.kind == DomainKind::Boss)
            .count();
        assert_eq!(bosses, 1, "plane {plane_num} must end in one Boss node");
        assert!(
            map_a.plane_reaches_boss(plane),
            "plane {plane_num} row 0 must reach Boss"
        );
    }

    // Shuffle determinism check.
    let mut deck_a = [1, 2, 3, 4, 5, 6, 7, 8];
    let mut deck_b = deck_a;
    rng_a.shuffle(&mut deck_a);
    rng_b.shuffle(&mut deck_b);
    assert_eq!(deck_a, deck_b);

    // Traverse strictly forward from plane 1 entry to plane 3 boss.
    let mut map = map_a;
    let mut current = map.planes[0][0].id;
    let boss_p3 = map
        .boss_node(PlaneIndex::new(3).expect("plane 3"))
        .expect("plane 3 boss")
        .id;

    // Attempting to jump directly from entry to final boss must fail.
    let jump_err = select_next_node(&mut map, current, boss_p3)
        .expect_err("skipping across the DAG must fail");
    assert_eq!(
        jump_err,
        RoguelikeError::IllegalNodeTransition {
            from: current,
            to: boss_p3
        }
    );

    // Unknown node must return UnknownNode.
    let missing = NodeId(99_999);
    assert_eq!(
        select_next_node(&mut map, current, missing).expect_err("missing node"),
        RoguelikeError::UnknownNode(missing)
    );

    // Walk legal edges all the way to the plane-3 boss.
    let mut steps = 0;
    while current != boss_p3 {
        let next_id = map.node(current).expect("current node").next[0];
        let arrived = select_next_node(&mut map, current, next_id).expect("legal step");
        assert_eq!(arrived.visited, VisitState::Current);
        assert_eq!(
            map.node(current).expect("previous node").visited,
            VisitState::Cleared
        );
        current = next_id;
        steps += 1;
        assert!(steps < 64, "DAG traversal must terminate cleanly");
    }
    assert_eq!(current, boss_p3);
}

#[test]
fn dual_path_equation_transitions_dormant_active_expanded() {
    let catalog = sample_equations();

    // Insufficient blessings -> Dormant.
    let start_blessings = vec![
        blessing("d1", HsrPath::Destruction, BlessingEnhancement::Base),
        blessing("p1", HsrPath::Preservation, BlessingEnhancement::Base),
    ];
    let statuses = evaluate_equations(&start_blessings, &catalog);
    assert_eq!(
        statuses[0],
        ("eq-molten-knight".to_owned(), EquationStatus::Dormant)
    );
    assert_eq!(
        statuses[1],
        ("eq-boundary-echo".to_owned(), EquationStatus::Dormant)
    );

    // Exact minimum (2 Destruction, 1 Preservation) -> Active.
    let mut active_blessings = start_blessings.clone();
    active_blessings.push(blessing(
        "d2",
        HsrPath::Destruction,
        BlessingEnhancement::Base,
    ));
    let statuses = evaluate_equations(&active_blessings, &catalog);
    assert_eq!(
        statuses[0],
        ("eq-molten-knight".to_owned(), EquationStatus::Active)
    );

    // Enhancing one blessing per required path pushes counts to (3, 2) -> Expanded.
    let enhanced_blessings = vec![
        blessing("d1", HsrPath::Destruction, BlessingEnhancement::Enhanced),
        blessing("d2", HsrPath::Destruction, BlessingEnhancement::Base),
        blessing("p1", HsrPath::Preservation, BlessingEnhancement::Enhanced),
    ];
    let statuses = evaluate_equations(&enhanced_blessings, &catalog);
    assert_eq!(
        statuses[0],
        ("eq-molten-knight".to_owned(), EquationStatus::Expanded)
    );

    // Extra base blessings beyond threshold also produce Expanded.
    let mut extra_blessings = active_blessings;
    extra_blessings.push(blessing(
        "d3",
        HsrPath::Destruction,
        BlessingEnhancement::Base,
    ));
    extra_blessings.push(blessing(
        "p2",
        HsrPath::Preservation,
        BlessingEnhancement::Base,
    ));
    let statuses = evaluate_equations(&extra_blessings, &catalog);
    assert_eq!(
        statuses[0],
        ("eq-molten-knight".to_owned(), EquationStatus::Expanded)
    );
}

#[test]
fn day_night_golden_blood_boon_cycle_rotation() {
    let mut run = RoguelikeRunState::new(
        77,
        ExpeditionMode::solo(PlayerId(1)),
        ThresholdProtocol::new(0).expect("V0"),
        100,
        sample_equations(),
    )
    .expect("run init");

    let boon = GoldenBloodBoon {
        id: "boon-tribbie-dawn".to_owned(),
        name: "Passage of Dawn".to_owned(),
        day_bonus: "+20% break efficiency during Day".to_owned(),
        night_bonus: "+25% follow-up damage during Night".to_owned(),
        active_phase: DayNightPhase::Day,
    };
    run.add_boon(boon);
    assert_eq!(run.day_night_phase, DayNightPhase::Day);
    assert_eq!(
        run.boons[0].active_bonus(),
        "+20% break efficiency during Day"
    );

    let phase = run.advance_day_night_cycle();
    assert_eq!(phase, DayNightPhase::Night);
    assert_eq!(run.boons[0].active_phase, DayNightPhase::Night);
    assert_eq!(
        run.boons[0].active_bonus(),
        "+25% follow-up damage during Night"
    );

    let phase_back = run.advance_day_night_cycle();
    assert_eq!(phase_back, DayNightPhase::Day);
    assert_eq!(run.boons[0].active_phase, DayNightPhase::Day);
}

#[test]
fn threshold_protocol_scaling_and_out_of_range_rejection() {
    let v0 = ThresholdProtocol::new(0).expect("V0 valid");
    let v8 = ThresholdProtocol::new(8).expect("V8 valid");
    let v9 = ThresholdProtocol::new(9);

    assert_eq!(v9, Err(RoguelikeError::InvalidThresholdProtocol(9)));
    assert_eq!(v0.level(), 0);
    assert_eq!(v8.level(), 8);

    let m0 = v0.modifiers();
    let m8 = v8.modifiers();
    assert_eq!(m0.enemy_hp_bps, 10_000);
    assert!(m8.enemy_hp_bps > m0.enemy_hp_bps);
    assert!(m8.enemy_toughness_bonus > m0.enemy_toughness_bonus);
    assert!(m8.forced_negative_curios > m0.forced_negative_curios);
    assert!(m8.starting_gold_delta < m0.starting_gold_delta);
}

#[test]
fn weighted_and_negative_curio_tracking() {
    let mut run = RoguelikeRunState::new(
        99,
        ExpeditionMode::solo(PlayerId(1)),
        ThresholdProtocol::new(6).expect("V6"),
        120,
        Vec::new(),
    )
    .expect("run init");

    run.add_curio(Curio {
        id: "curio-weighted-nihility".to_owned(),
        name: "Ashen Hourglass".to_owned(),
        kind: CurioKind::Weighted {
            target_path: HsrPath::Nihility,
        },
        summary: "Biases future blessings toward Nihility.".to_owned(),
    });
    run.add_curio(Curio {
        id: "curio-cuckoo-clock".to_owned(),
        name: "Broken Cuckoo Clock".to_owned(),
        kind: CurioKind::Negative,
        summary: "Reduces starting combat energy.".to_owned(),
    });
    run.add_curio(Curio {
        id: "curio-dice".to_owned(),
        name: "Amber Die".to_owned(),
        kind: CurioKind::Standard,
        summary: "Grants bonus fragments after Combat domains.".to_owned(),
    });

    assert_eq!(run.curios.len(), 3);
    assert_eq!(run.curios[0].weighted_path(), Some(HsrPath::Nihility));
    assert_eq!(run.curios[1].weighted_path(), None);
    assert!(run.curios[1].is_negative());
    assert!(!run.curios[2].is_negative());
}

#[test]
fn four_player_coop_voting_and_pooled_equation_activation() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let p4 = PlayerId(4);
    let leader = p2;

    // Validation errors.
    assert!(matches!(
        ExpeditionMode::co_op(vec![p1], p1),
        Err(RoguelikeError::InvalidCoOpSeats(1))
    ));
    assert!(matches!(
        ExpeditionMode::co_op(vec![p1, p1], p1),
        Err(RoguelikeError::DuplicateSeat(PlayerId(1)))
    ));
    assert!(matches!(
        ExpeditionMode::co_op(vec![p1, p2], p3),
        Err(RoguelikeError::LeaderNotSeated(PlayerId(3)))
    ));

    let mode = ExpeditionMode::co_op(vec![p1, p2, p3, p4], leader).expect("4p co-op");

    // 1. Strict majority (3-1) wins even against leader.
    let mut majority = MapVoteTally::new();
    majority
        .cast_vote_for_mode(&mode, p1, NodeId(10))
        .expect("p1");
    majority
        .cast_vote_for_mode(&mode, p2, NodeId(12))
        .expect("leader");
    majority
        .cast_vote_for_mode(&mode, p3, NodeId(10))
        .expect("p3");
    majority
        .cast_vote_for_mode(&mode, p4, NodeId(10))
        .expect("p4");
    assert_eq!(majority.resolve_in_mode(&mode), Some(NodeId(10)));

    // 2. 2-2 tie is broken by leader's vote.
    let mut tie = MapVoteTally::new();
    tie.cast_vote_for_mode(&mode, p1, NodeId(10)).expect("p1");
    tie.cast_vote_for_mode(&mode, p2, NodeId(12))
        .expect("leader");
    tie.cast_vote_for_mode(&mode, p3, NodeId(10)).expect("p3");
    tie.cast_vote_for_mode(&mode, p4, NodeId(12)).expect("p4");
    assert_eq!(tie.resolve_in_mode(&mode), Some(NodeId(12)));

    // 3. Tie without leader vote falls back to lowest NodeId.
    let mut no_leader = MapVoteTally::new();
    no_leader.cast_vote(p1, NodeId(15));
    no_leader.cast_vote(p3, NodeId(11));
    assert_eq!(no_leader.resolve(leader), Some(NodeId(11)));

    // Unseated player vote is rejected.
    assert_eq!(
        majority.cast_vote_for_mode(&mode, PlayerId(9), NodeId(10)),
        Err(RoguelikeError::PlayerNotInExpedition(PlayerId(9)))
    );

    // Pooled equation activation across teammates.
    let mut per_player: BTreeMap<PlayerId, Vec<Blessing>> = BTreeMap::new();
    per_player.insert(
        p1,
        vec![blessing(
            "er1",
            HsrPath::Erudition,
            BlessingEnhancement::Base,
        )],
    );
    per_player.insert(
        p2,
        vec![blessing(
            "er2",
            HsrPath::Erudition,
            BlessingEnhancement::Base,
        )],
    );
    per_player.insert(
        p3,
        vec![blessing(
            "er3",
            HsrPath::Erudition,
            BlessingEnhancement::Base,
        )],
    );
    per_player.insert(
        p4,
        vec![blessing(
            "hu1",
            HsrPath::Hunt,
            BlessingEnhancement::Enhanced,
        )],
    );

    let pooled = pooled_path_counts(&per_player);
    assert_eq!(pooled.get(&HsrPath::Erudition).copied(), Some(3));
    assert_eq!(pooled.get(&HsrPath::Hunt).copied(), Some(2));

    let catalog = sample_equations();
    let eval = evaluate_equations_from_counts(&pooled, &catalog);
    assert_eq!(
        eval[1],
        ("eq-boundary-echo".to_owned(), EquationStatus::Active)
    );
}

#[test]
fn save_file_extraction_and_snapshot_json_round_trip() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mode = ExpeditionMode::co_op(vec![p1, p2], p1).expect("2p co-op");
    let mut run = RoguelikeRunState::new(
        2026,
        mode,
        ThresholdProtocol::new(4).expect("V4"),
        150,
        sample_equations(),
    )
    .expect("run init");

    let first_edge = run.map.node(run.current_node).expect("entry").next[0];
    let _ = run.move_to_node(first_edge).expect("advance to row 1");
    run.squad_hp.apply_damage(35);
    assert!(!run.squad_hp.is_defeated());
    run.squad_hp.heal(10);
    assert_eq!(run.squad_hp.current, 125);

    run.add_blessing(
        p1,
        blessing("d1", HsrPath::Destruction, BlessingEnhancement::Enhanced),
    )
    .expect("p1 blessing");
    run.add_blessing(
        p2,
        blessing("p1", HsrPath::Preservation, BlessingEnhancement::Base),
    )
    .expect("p2 blessing");
    run.add_curio(Curio {
        id: "curio-seal".to_owned(),
        name: "Wax Seal".to_owned(),
        kind: CurioKind::Standard,
        summary: "Preserves equation state.".to_owned(),
    });
    run.add_boon(GoldenBloodBoon {
        id: "boon-cycle".to_owned(),
        name: "Mirror Tide".to_owned(),
        day_bonus: "+10% shield".to_owned(),
        night_bonus: "+10% crit".to_owned(),
        active_phase: DayNightPhase::Day,
    });
    let _ = run.advance_day_night_cycle();

    let json_a = run.to_snapshot_json().expect("serialize");
    let restored = RoguelikeRunState::from_snapshot_json(&json_a).expect("deserialize");
    assert_eq!(restored, run);
    let json_b = restored.to_snapshot_json().expect("re-serialize");
    assert_eq!(json_a, json_b);

    let save = restored.extract_save_file();
    assert_eq!(save.seed, 2026);
    assert_eq!(save.protocol.level(), 4);
    assert_eq!(save.squad_hp_remaining, 125);
    assert_eq!(save.curios.len(), 1);
    assert_eq!(save.boons.len(), 1);
    assert_eq!(
        save.equations_status[0],
        ("eq-molten-knight".to_owned(), EquationStatus::Active)
    );

    // Squad HP bounds check.
    assert!(matches!(
        SquadHp::new(0),
        Err(RoguelikeError::InvalidSquadHp(0))
    ));
    let mut hp = SquadHp::new(10).expect("valid hp");
    hp.apply_damage(99);
    assert!(hp.is_defeated());
    assert_eq!(hp.current, 0);
}
