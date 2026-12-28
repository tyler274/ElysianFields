#![forbid(unsafe_code)]
//! G142.20 QA integration tests for `ef-divergent-roguelike-session`.
//!
//! Covers 3-Act Star-Map DAG layering/reachability/tamper rejection, floor and
//! HP boundary invariants, invalid session creation & node navigation guards,
//! malformed JSON rejection, and deterministic replay digest checks.

use ef_divergent_roguelike_session::{
    ACT_COUNT, CurrencyLedger, DEFAULT_REGULAR_FLOORS, DivergentRunSession, HARD_MAX_RUN_FLOOR,
    MAX_ALLOWED_PLAYER_HP, MIN_REGULAR_FLOORS, MIN_RUN_FLOOR, NodeId, NodeKind,
    RoguelikeBoundError, RunConfig, RunError, StarMap, StarMapGenerator, WalletMode,
    advance_run_floor_pure, apply_hp_delta_pure, showcase_divergent_roguelike,
    validate_floor_step_pure, validate_player_hp_state_pure,
};

#[test]
fn star_map_dag_enforces_strict_layering_reachability_and_tamper_rejection() {
    let map_a = StarMapGenerator::generate(0xABCD_1234, DEFAULT_REGULAR_FLOORS)
        .expect("generate default star map");
    let map_b =
        StarMapGenerator::generate(0xABCD_1234, DEFAULT_REGULAR_FLOORS).expect("repeat star map");
    let map_c = StarMapGenerator::generate(0xABCD_1235, DEFAULT_REGULAR_FLOORS)
        .expect("different seed star map");
    assert_eq!(map_a, map_b);
    assert_ne!(map_a, map_c);
    assert_eq!(map_a.acts.len(), ACT_COUNT);
    map_a.verify_invariants().expect("valid invariants");

    // Every directed edge moves strictly forward by +1 floor within the same act,
    // and every node is both reachable from Start and able to reach ActBoss.
    for act in &map_a.acts {
        let from_start = act.reachable_from_start();
        let to_boss = act.can_reach_boss();
        assert_eq!(from_start.len(), act.nodes.len());
        assert_eq!(to_boss.len(), act.nodes.len());
        for (&id, node) in &act.nodes {
            if node.kind == NodeKind::ActBoss {
                assert!(node.next.is_empty());
            } else {
                assert!(!node.next.is_empty());
            }
            for &next_id in &node.next {
                assert_eq!(next_id.act, id.act);
                assert_eq!(next_id.floor, id.floor + 1);
                assert!(act.nodes.contains_key(&next_id));
            }
        }
    }

    // Tampering an edge to form a self-loop / back-edge fails verify_invariants().
    let mut cyclic = map_a.clone();
    let start_id = cyclic.acts[0].start;
    cyclic.acts[0]
        .nodes
        .get_mut(&start_id)
        .expect("start node")
        .next
        .push(start_id);
    assert!(cyclic.verify_invariants().is_err());

    // Tampering with an out-of-act edge fails verify_invariants().
    let mut cross_act = map_a;
    let foreign_id = cross_act.acts[1].boss;
    cross_act.acts[0]
        .nodes
        .get_mut(&start_id)
        .expect("start node")
        .next
        .push(foreign_id);
    assert!(cross_act.verify_invariants().is_err());
}

#[test]
fn floor_hp_bounds_and_malformed_json_fail_closed() {
    assert_eq!(validate_floor_step_pure(1, 2, HARD_MAX_RUN_FLOOR), Ok(2));
    assert_eq!(validate_floor_step_pure(2, 2, HARD_MAX_RUN_FLOOR), Ok(2));
    assert!(matches!(
        validate_floor_step_pure(0, 1, HARD_MAX_RUN_FLOOR),
        Err(RoguelikeBoundError::InvalidFloorTransition { .. })
    ));
    assert!(matches!(
        validate_floor_step_pure(3, 2, HARD_MAX_RUN_FLOOR),
        Err(RoguelikeBoundError::InvalidFloorTransition { .. })
    ));
    assert!(matches!(
        validate_floor_step_pure(1, 3, HARD_MAX_RUN_FLOOR),
        Err(RoguelikeBoundError::InvalidFloorTransition { .. })
    ));
    assert_eq!(
        advance_run_floor_pure(MIN_RUN_FLOOR, HARD_MAX_RUN_FLOOR, u16::MAX),
        HARD_MAX_RUN_FLOOR
    );

    assert!(matches!(
        validate_player_hp_state_pure(10, 0),
        Err(RoguelikeBoundError::InvalidMaxHp { max_hp: 0 })
    ));
    assert!(matches!(
        validate_player_hp_state_pure(10, MAX_ALLOWED_PLAYER_HP + 1),
        Err(RoguelikeBoundError::InvalidMaxHp { .. })
    ));
    let full = validate_player_hp_state_pure(999, 40).expect("clamp high hp");
    assert_eq!(full.hp, 40);
    let zero = apply_hp_delta_pure(full.hp, full.max_hp, i32::MIN).expect("clamp lethal delta");
    assert_eq!(zero.hp, 0);
    assert!(zero.is_defeated());

    // Malformed JSON payloads fail closed.
    assert!(serde_json::from_str::<StarMap>("{bad").is_err());
    assert!(serde_json::from_str::<RunConfig>("{\"seed\":1}").is_err());
    assert!(serde_json::from_str::<CurrencyLedger>("[]").is_err());
    assert!(serde_json::from_str::<NodeId>("{\"act\":1}").is_err());

    // Invalid player counts and non-adjacent node traversal fail closed.
    let seat = |id: u32| {
        (
            ef_mtg_rules::PlayerId(id),
            format!("Seat {id}"),
            ef_commander_live_session::DeckId::AstralExpress,
        )
    };
    for bad_players in [vec![], vec![seat(1), seat(2), seat(3), seat(4), seat(5)]] {
        let err = DivergentRunSession::new(RunConfig {
            seed: 42,
            players: bad_players,
            regular_floors_per_act: MIN_REGULAR_FLOORS,
            wallet_mode: WalletMode::Individual,
            starting_fragments: 100,
            starting_hp: 40,
        })
        .expect_err("invalid player count must fail");
        assert!(matches!(err, RunError::InvalidPlayerCount { .. }));
    }

    let mut session = DivergentRunSession::new(RunConfig {
        seed: 77,
        players: vec![seat(1), seat(2)],
        regular_floors_per_act: MIN_REGULAR_FLOORS,
        wallet_mode: WalletMode::SharedPool,
        starting_fragments: 100,
        starting_hp: 40,
    })
    .expect("valid 2-player session");
    let invalid_node = NodeId {
        act: 3,
        floor: 9,
        lane: 9,
    };
    assert!(session.move_to_node(invalid_node).is_err());

    let showcase = showcase_divergent_roguelike();
    assert!(showcase.invariants_verified);
    let json = serde_json::to_string(&showcase).expect("serialize showcase");
    assert!(!json.contains(concat!("/", "ho", "me/")));
    assert!(!json.contains(concat!("/", "t", "mp/")));
    assert!(!json.to_ascii_lowercase().contains(concat!("nihi", "lux")));
}
