#![forbid(unsafe_code)]
//! G140 QA integration tests for `ef-roguelike-core`.
//!
//! Covers generated-map-to-DAG reachability auditing, malformed DAG boundary
//! rejections, boss-gate key invariants, relic slot/stack/synergy caps,
//! overflow-safe HP conservation across both `RunHpState` and `SquadHp`,
//! same-path equation evaluation, and deterministic snapshot/save parity.

use ef_mtg_rules::PlayerId;
use ef_roguelike_core::{
    Blessing, BlessingEnhancement, BlessingTier, BoundedRelicInventory, Curio, CurioKind,
    DagAuditReport, DagNodeKind, DagNodeSpec, DomainKind, EquationStatus, EquationTier,
    ExpeditionMode, GoldenBloodBoon, HsrPath, MAP_DAG_KANI_HARNESS_COUNT, MAX_DAG_NODES,
    MAX_RELIC_STACKS_PER_TYPE, MAX_RELIC_SYNERGY_BONUS_BPS, MAX_TOTAL_RELIC_SLOTS,
    MapDagBoundsError, PLANE_COUNT, PlaneIndex, PlaneMap, RoguelikeRunState, RunHpState, RunRng,
    SquadHp, ThresholdProtocol, apply_hp_delta_pure, can_add_relic_stack_pure,
    can_enter_boss_gate_pure, check_boss_gate, evaluate_equations, validate_roguelike_map_dag,
};

fn node_spec_from_domain(
    kind: DomainKind,
    id: u32,
    next: &[ef_roguelike_core::NodeId],
) -> DagNodeSpec {
    let dag_kind = match kind {
        DomainKind::Combat => DagNodeKind::Combat,
        DomainKind::Elite => DagNodeKind::Elite,
        DomainKind::Occurrence | DomainKind::Escapade => DagNodeKind::Event,
        DomainKind::Reward | DomainKind::Transaction | DomainKind::Respite => DagNodeKind::Rest,
        DomainKind::Boss => DagNodeKind::Boss,
    };
    DagNodeSpec {
        node_id: u16::try_from(id).expect("node id fits in u16"),
        kind: dag_kind,
        next_ids: next
            .iter()
            .map(|n| u16::try_from(n.0).expect("edge target fits in u16"))
            .collect(),
    }
}

fn plane_map_to_dag(map: &PlaneMap) -> Vec<DagNodeSpec> {
    let mut specs = Vec::new();
    for plane in &map.planes {
        for node in plane {
            let mut spec = node_spec_from_domain(node.kind, node.id.0, &node.next);
            if node.plane.get() == 1 && node.row == 0 {
                spec.kind = DagNodeKind::Start;
            }
            specs.push(spec);
        }
    }
    specs
}

#[test]
fn generated_three_plane_maps_pass_strict_dag_reachability_and_acyclicity() {
    assert_eq!(MAP_DAG_KANI_HARNESS_COUNT, 2);

    for seed in 0_u64..16 {
        let mut rng = RunRng::new(0xA1B2_0000_0000_0000 + seed);
        let map = PlaneMap::generate(seed, &mut rng);
        let specs = plane_map_to_dag(&map);
        let start_id = u16::try_from(map.planes[0][0].id.0).expect("start id");
        let plane3 = PlaneIndex::new(PLANE_COUNT).expect("plane 3");
        let boss_p3 = map.boss_node(plane3).expect("plane 3 boss");
        let boss_id = u16::try_from(boss_p3.id.0).expect("boss id");

        assert_eq!(specs.len(), 39);
        assert!(specs.len() <= MAX_DAG_NODES);
        assert!(
            boss_p3.next.is_empty(),
            "final plane boss must have no outgoing edges"
        );

        // Inter-plane boss links must point exclusively to the next plane entry.
        for plane_num in 1..PLANE_COUNT {
            let cur_plane = PlaneIndex::new(plane_num).expect("valid plane");
            let next_plane = PlaneIndex::new(plane_num + 1).expect("next plane");
            let boss = map.boss_node(cur_plane).expect("boss exists");
            let next_entry = map.entry_node(next_plane).expect("next entry exists");
            assert_eq!(boss.next, vec![next_entry.id]);
            assert!(map.plane_reaches_boss(cur_plane));
        }
        assert!(map.plane_reaches_boss(plane3));

        // Verify full 39-node DAG audit accepts every generated seed.
        let report = validate_roguelike_map_dag(&specs, start_id, boss_id)
            .expect("generated 3-plane map must be acyclic and boss-reachable");
        assert!(report.acyclic);
        assert!(report.boss_reachable);
        assert_eq!(report.node_count, 39);
        assert_eq!(report.start_node_id, start_id);
        assert_eq!(report.boss_node_id, boss_id);
        assert_eq!(report.reachable_node_ids.len(), 39);

        // Round-trip audit report through JSON without drift.
        let encoded = serde_json::to_string(&report).expect("encode audit");
        let decoded: DagAuditReport = serde_json::from_str(&encoded).expect("decode audit");
        assert_eq!(decoded, report);
    }
}

#[test]
fn dag_validator_rejects_malformed_graphs_and_disconnected_cycles() {
    // Empty DAG.
    assert_eq!(
        validate_roguelike_map_dag(&[], 0, 0),
        Err(MapDagBoundsError::EmptyDag)
    );

    // Exact ceiling passes; ceiling + 1 fails closed.
    let make_chain = |len: usize| -> Vec<DagNodeSpec> {
        (0..len)
            .map(|i| {
                let id = u16::try_from(i).expect("index fits u16");
                let kind = if i == 0 {
                    DagNodeKind::Start
                } else if i + 1 == len {
                    DagNodeKind::Boss
                } else {
                    DagNodeKind::Combat
                };
                let next_ids = if i + 1 < len {
                    vec![id + 1]
                } else {
                    Vec::new()
                };
                DagNodeSpec {
                    node_id: id,
                    kind,
                    next_ids,
                }
            })
            .collect()
    };

    let at_cap = make_chain(MAX_DAG_NODES);
    let last_cap = u16::try_from(MAX_DAG_NODES - 1).expect("fits u16");
    let cap_report =
        validate_roguelike_map_dag(&at_cap, 0, last_cap).expect("exact MAX_DAG_NODES allowed");
    assert_eq!(cap_report.node_count, MAX_DAG_NODES);
    assert_eq!(cap_report.reachable_node_ids.len(), MAX_DAG_NODES);

    let over_cap = make_chain(MAX_DAG_NODES + 1);
    assert_eq!(
        validate_roguelike_map_dag(&over_cap, 0, last_cap + 1),
        Err(MapDagBoundsError::TooManyNodes {
            count: MAX_DAG_NODES + 1,
            max: MAX_DAG_NODES,
        })
    );

    // Duplicate node id.
    let dup = vec![
        DagNodeSpec {
            node_id: 1,
            kind: DagNodeKind::Start,
            next_ids: vec![2],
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

    // Unknown start, boss, and dangling edge target.
    let valid_min = vec![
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
    ];
    assert_eq!(
        validate_roguelike_map_dag(&valid_min, 99, 1),
        Err(MapDagBoundsError::UnknownNodeId { node_id: 99 })
    );
    assert_eq!(
        validate_roguelike_map_dag(&valid_min, 0, 88),
        Err(MapDagBoundsError::UnknownNodeId { node_id: 88 })
    );
    let mut dangling = valid_min.clone();
    dangling[0].next_ids.push(77);
    assert_eq!(
        validate_roguelike_map_dag(&dangling, 0, 1),
        Err(MapDagBoundsError::UnknownNodeId { node_id: 77 })
    );

    // Self-loop cycle.
    let self_loop = vec![DagNodeSpec {
        node_id: 5,
        kind: DagNodeKind::Boss,
        next_ids: vec![5],
    }];
    assert_eq!(
        validate_roguelike_map_dag(&self_loop, 5, 5),
        Err(MapDagBoundsError::CycleDetected { node_id: 5 })
    );

    // Disconnected cycle must still be caught even when start->boss is valid.
    let mut with_island_cycle = valid_min;
    with_island_cycle.push(DagNodeSpec {
        node_id: 10,
        kind: DagNodeKind::Event,
        next_ids: vec![11],
    });
    with_island_cycle.push(DagNodeSpec {
        node_id: 11,
        kind: DagNodeKind::Event,
        next_ids: vec![10],
    });
    assert_eq!(
        validate_roguelike_map_dag(&with_island_cycle, 0, 1),
        Err(MapDagBoundsError::CycleDetected { node_id: 10 })
    );
}

#[test]
fn boss_gate_invariants_and_relic_caps_fail_closed() {
    // Exhaustive boss gate boundary sweep.
    for required in 0_u8..=5 {
        for held in 0_u8..=5 {
            let expected_open = held >= required;
            assert_eq!(can_enter_boss_gate_pure(required, held), expected_open);
            if expected_open {
                assert_eq!(check_boss_gate(required, held), Ok(()));
            } else {
                assert_eq!(
                    check_boss_gate(required, held),
                    Err(MapDagBoundsError::BossGateLocked {
                        required_keys: required,
                        held_keys: held,
                    })
                );
            }
        }
    }
    assert_eq!(check_boss_gate(0, 0), Ok(()));
    assert_eq!(check_boss_gate(u8::MAX, u8::MAX), Ok(()));
    assert_eq!(
        check_boss_gate(u8::MAX, u8::MAX - 1),
        Err(MapDagBoundsError::BossGateLocked {
            required_keys: u8::MAX,
            held_keys: u8::MAX - 1,
        })
    );

    // Pure relic stack overflow guards.
    assert!(can_add_relic_stack_pure(5, 0, MAX_RELIC_STACKS_PER_TYPE));
    assert!(!can_add_relic_stack_pure(250, 20, u8::MAX));

    // Fill all MAX_TOTAL_RELIC_SLOTS (16) slots to MAX_RELIC_STACKS_PER_TYPE (5).
    let mut inv = BoundedRelicInventory::new();
    for slot in 0..MAX_TOTAL_RELIC_SLOTS {
        let relic_id = u16::try_from(slot).expect("slot fits u16");
        assert_eq!(
            inv.add_relic_stack(relic_id, MAX_RELIC_STACKS_PER_TYPE),
            Ok(5)
        );
        assert_eq!(inv.add_relic_stack(relic_id, 0), Ok(5));
    }
    assert_eq!(inv.stacks.len(), MAX_TOTAL_RELIC_SLOTS);
    assert_eq!(
        inv.total_stacks(),
        u32::try_from(MAX_TOTAL_RELIC_SLOTS).expect("fits") * u32::from(MAX_RELIC_STACKS_PER_TYPE)
    );

    // Zero-stack add for a new relic does not allocate a slot.
    assert_eq!(inv.add_relic_stack(999, 0), Ok(0));
    assert_eq!(inv.stacks.len(), MAX_TOTAL_RELIC_SLOTS);

    // Non-zero add for a 17th distinct relic fails closed.
    assert_eq!(
        inv.add_relic_stack(999, 1),
        Err(MapDagBoundsError::RelicSlotCapExceeded {
            max: MAX_TOTAL_RELIC_SLOTS,
        })
    );

    // Synergy bonus: exact below ceiling, clamped at MAX_RELIC_SYNERGY_BONUS_BPS, saturation-safe.
    assert_eq!(inv.compute_synergy_bonus_bps(50), 4_000);
    assert_eq!(
        inv.compute_synergy_bonus_bps(100),
        MAX_RELIC_SYNERGY_BONUS_BPS
    );
    assert_eq!(
        inv.compute_synergy_bonus_bps(u16::MAX),
        MAX_RELIC_SYNERGY_BONUS_BPS
    );

    // Fresh inventory rejects single overflow add without mutating state.
    let mut empty_inv = BoundedRelicInventory::new();
    assert_eq!(
        empty_inv.add_relic_stack(42, u8::MAX),
        Err(MapDagBoundsError::RelicStackCapExceeded {
            relic_id: 42,
            next: u16::from(u8::MAX),
            max: MAX_RELIC_STACKS_PER_TYPE,
        })
    );
    assert!(empty_inv.stacks.is_empty());

    // Round-trip relic inventory through JSON.
    let inv_json = serde_json::to_string(&inv).expect("encode relics");
    let inv_back: BoundedRelicInventory = serde_json::from_str(&inv_json).expect("decode relics");
    assert_eq!(inv_back, inv);
}

#[test]
fn hp_conservation_holds_across_kernel_run_state_and_squad_hp() {
    // Pure kernel clamps out-of-range starting HP and extreme signed deltas.
    assert_eq!(apply_hp_delta_pure(150, 100, 0), 100);
    assert_eq!(apply_hp_delta_pure(50, 0, i32::MAX), 0);
    assert_eq!(apply_hp_delta_pure(50, 0, i32::MIN), 0);
    assert_eq!(apply_hp_delta_pure(u32::MAX, u32::MAX, i32::MAX), u32::MAX);
    assert_eq!(apply_hp_delta_pure(0, u32::MAX, i32::MIN), 0);
    assert_eq!(
        apply_hp_delta_pure(u32::MAX, u32::MAX, i32::MIN),
        u32::MAX - (i32::MAX as u32) - 1
    );

    // RunHpState zero-delta no-ops and repeated clamping.
    let mut run_hp = RunHpState::new(80).expect("valid max_hp");
    assert_eq!(run_hp.apply_damage(0), 80);
    assert_eq!(run_hp.apply_heal(0), 80);
    for step in 0_u32..50 {
        let amt = (step * 17) % 120;
        let after_dmg = run_hp.apply_damage(amt);
        assert!(after_dmg <= run_hp.max_hp);
        assert_eq!(run_hp.is_alive(), after_dmg > 0);
        let after_heal = run_hp.apply_heal((step * 29) % 150);
        assert!(after_heal <= run_hp.max_hp);
        assert_eq!(run_hp.is_alive(), after_heal > 0);
    }

    // Large max_hp > i32::MAX documents the i32 delta clamp in apply_damage/apply_heal.
    let mut huge_hp = RunHpState::new(u32::MAX).expect("valid u32::MAX");
    let after_one_max_hit = huge_hp.apply_damage(u32::MAX);
    assert_eq!(after_one_max_hit, u32::MAX - (i32::MAX as u32));
    assert_eq!(huge_hp.apply_heal(u32::MAX), u32::MAX);

    // SquadHp invariants: min valid max=1, zero underflow clamp, cap at max, revive on heal.
    let mut squad = SquadHp::new(1).expect("min valid squad hp");
    assert!(!squad.is_defeated());
    squad.apply_damage(u32::MAX);
    assert_eq!(squad.current, 0);
    assert!(squad.is_defeated());
    squad.heal(50);
    assert_eq!(squad.current, 1);
    assert!(!squad.is_defeated());
}

#[test]
fn same_path_equations_and_deterministic_run_snapshot_digest_parity() {
    let same_path_eq = ef_roguelike_core::DivergentEquation {
        id: "eq-pure-hunt".to_owned(),
        name: "Pure Hunt".to_owned(),
        tier: EquationTier::ThreeStar,
        primary_path: HsrPath::Hunt,
        primary_required: 2,
        secondary_path: HsrPath::Hunt,
        secondary_required: 1,
        effect_summary: "Stacks Hunt blessings toward a combined threshold.".to_owned(),
    };
    let catalog = vec![same_path_eq];

    let mk_blessing = |id: &str, enh: BlessingEnhancement| Blessing {
        id: id.to_owned(),
        name: id.to_owned(),
        path: HsrPath::Hunt,
        tier: BlessingTier::TwoStar,
        enhancement: enh,
        summary: "Hunt blessing".to_owned(),
    };

    // Total weight 2 < 3 -> Dormant; weight 3 -> Active; weight 4 -> Active; weight 5 -> Expanded.
    let b2 = vec![mk_blessing("h1", BlessingEnhancement::Enhanced)];
    assert_eq!(
        evaluate_equations(&b2, &catalog)[0].1,
        EquationStatus::Dormant
    );
    let b3 = vec![
        mk_blessing("h1", BlessingEnhancement::Enhanced),
        mk_blessing("h2", BlessingEnhancement::Base),
    ];
    assert_eq!(
        evaluate_equations(&b3, &catalog)[0].1,
        EquationStatus::Active
    );
    let b4 = vec![
        mk_blessing("h1", BlessingEnhancement::Enhanced),
        mk_blessing("h2", BlessingEnhancement::Enhanced),
    ];
    assert_eq!(
        evaluate_equations(&b4, &catalog)[0].1,
        EquationStatus::Active
    );
    let b5 = vec![
        mk_blessing("h1", BlessingEnhancement::Enhanced),
        mk_blessing("h2", BlessingEnhancement::Enhanced),
        mk_blessing("h3", BlessingEnhancement::Base),
    ];
    assert_eq!(
        evaluate_equations(&b5, &catalog)[0].1,
        EquationStatus::Expanded
    );

    // Deterministic replay produces identical canonical JSON snapshots and RNG continuation.
    let run_once = |seed: u64| -> (String, ef_roguelike_core::RunSaveFile, u64) {
        let p1 = PlayerId(1);
        let p2 = PlayerId(2);
        let mode = ExpeditionMode::co_op(vec![p1, p2], p1).expect("co-op mode");
        let mut run = RoguelikeRunState::new(
            seed,
            mode,
            ThresholdProtocol::new(5).expect("V5"),
            200,
            catalog.clone(),
        )
        .expect("run init");

        for _ in 0..3 {
            let next_id = run.map.node(run.current_node).expect("cur").next[0];
            let _ = run.move_to_node(next_id).expect("legal step");
        }
        run.squad_hp.apply_damage(45);
        run.squad_hp.heal(15);
        run.add_blessing(p1, mk_blessing("h1", BlessingEnhancement::Enhanced))
            .expect("p1");
        run.add_blessing(p2, mk_blessing("h2", BlessingEnhancement::Base))
            .expect("p2");
        run.add_curio(Curio {
            id: "c-weighted".to_owned(),
            name: "Weighted Token".to_owned(),
            kind: CurioKind::Weighted {
                target_path: HsrPath::Hunt,
            },
            summary: "Biases Hunt.".to_owned(),
        });
        run.add_boon(GoldenBloodBoon {
            id: "b-dawn".to_owned(),
            name: "Dawn Signet".to_owned(),
            day_bonus: "day".to_owned(),
            night_bonus: "night".to_owned(),
            active_phase: ef_roguelike_core::DayNightPhase::Day,
        });
        let _ = run.advance_day_night_cycle();

        let json = run.to_snapshot_json().expect("snapshot json");
        let mut restored = RoguelikeRunState::from_snapshot_json(&json).expect("restore json");
        assert_eq!(restored, run);
        let save = restored.extract_save_file();
        let next_roll = restored.rng.next_u64();
        (json, save, next_roll)
    };

    let (json_a, save_a, roll_a) = run_once(0xDEAD_BEEF_CAFE_0042);
    let (json_b, save_b, roll_b) = run_once(0xDEAD_BEEF_CAFE_0042);
    let (json_c, _, roll_c) = run_once(0xDEAD_BEEF_CAFE_0043);

    assert_eq!(json_a, json_b);
    assert_eq!(save_a, save_b);
    assert_eq!(roll_a, roll_b);
    assert_ne!(json_a, json_c);
    assert_ne!(roll_a, roll_c);
    assert_eq!(save_a.equations_status[0].1, EquationStatus::Active);
    assert_eq!(save_a.squad_hp_remaining, 170);
}
