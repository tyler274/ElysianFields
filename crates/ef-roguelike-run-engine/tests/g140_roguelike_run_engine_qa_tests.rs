#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_roguelike_run_engine::{
    ExtractionRaidLedger, MAX_RAID_LOOT_SLOTS, MAX_STACK_PER_LOOT_SLOT, MIN_RUN_LAYERS,
    RaidLootItemKind, RaidPhase, RaidTransitionError, RunMapError, can_add_loot_slot_pure,
    generate_run_map, next_raid_phase_pure, settle_raid_pure, simulate_roguelike_run,
    simulate_roguelike_run_with_ascension,
};

#[test]
fn raid_state_machine_and_map_transitions_fail_closed() {
    // Exhaustive RaidPhase x action_code matrix (0..=4 plus u8::MAX).
    for ord in 0..5_u8 {
        let phase = RaidPhase::from_ordinal(ord);
        for action in [0_u8, 1, 2, 3, 4, u8::MAX] {
            let next = next_raid_phase_pure(phase, action);
            if phase.is_terminal() || action >= 4 {
                assert_eq!(next, None, "phase={phase:?} action={action}");
            }
            if next == Some(RaidPhase::Extracted) {
                assert_eq!(phase, RaidPhase::Loot);
                assert_eq!(action, 2);
            }
        }
    }

    // Direct elimination from Infil and Battle works and terminal phases reject all transitions.
    for go_battle in [false, true] {
        let mut ledger = ExtractionRaidLedger::new([1], [10], BTreeMap::new());
        if go_battle {
            assert_eq!(ledger.enter_battle(), Ok(RaidPhase::Battle));
        }
        let report = ledger.settle_elimination().expect("elimination succeeds");
        assert_eq!(report.outcome, RaidPhase::Eliminated);
        assert_eq!(report.forfeited_units, 0);
        assert!(matches!(
            ledger.enter_battle(),
            Err(RaidTransitionError::InvalidTransition {
                from: RaidPhase::Eliminated,
                action: "enter_battle",
            })
        ));
        assert!(matches!(
            ledger.win_battle_enter_loot(),
            Err(RaidTransitionError::InvalidTransition {
                from: RaidPhase::Eliminated,
                action: "win_battle_enter_loot",
            })
        ));
    }

    // RunMap enforces minimum layer floor and rejects skipping straight to final boss.
    let mut map = generate_run_map(99, 1, 0);
    assert_eq!(map.layers, MIN_RUN_LAYERS);
    assert!(map.is_valid_dag());
    let boss_id = map.final_boss_id().expect("boss exists");
    assert!(matches!(
        map.advance_to(boss_id),
        Err(RunMapError::InvalidTransition { .. })
    ));
    assert!(matches!(
        map.mark_current_cleared(),
        Err(RunMapError::NoCurrentNode)
    ));
}

#[test]
fn extraction_satchel_bounds_and_u64_max_settlement_safety() {
    assert!(!can_add_loot_slot_pure(MAX_RAID_LOOT_SLOTS, false));
    assert!(can_add_loot_slot_pure(MAX_RAID_LOOT_SLOTS, true));
    assert!(!can_add_loot_slot_pure(MAX_RAID_LOOT_SLOTS + 1, true));

    // Extreme u64::MAX settlement saturates cleanly and preserves designs/starters.
    let sat_ext = settle_raid_pure(u64::MAX, 50, 9, 4, true);
    assert_eq!(sat_ext.banked_after, u64::MAX);
    assert_eq!(sat_ext.satchel_after, 0);
    assert_eq!(sat_ext.transferred, 0);
    assert_eq!(sat_ext.forfeited, 0);
    assert_eq!(sat_ext.designs_after, 9);
    assert_eq!(sat_ext.starters_after, 4);

    let sat_elim = settle_raid_pure(u64::MAX, 50, 9, 4, false);
    assert_eq!(sat_elim.banked_after, u64::MAX);
    assert_eq!(sat_elim.satchel_after, 0);
    assert_eq!(sat_elim.transferred, 0);
    assert_eq!(sat_elim.forfeited, 50);
    assert_eq!(sat_elim.designs_after, 9);
    assert_eq!(sat_elim.starters_after, 4);

    // Reject single-insert overflow above MAX_STACK_PER_LOOT_SLOT without mutating satchel.
    let mut ledger = ExtractionRaidLedger::new([1], [10], BTreeMap::new());
    ledger.enter_battle().expect("battle");
    ledger.win_battle_enter_loot().expect("loot");
    assert_eq!(
        ledger.add_loot_to_satchel(1, RaidLootItemKind::GemRough, MAX_STACK_PER_LOOT_SLOT + 1),
        Err(RaidTransitionError::QuantityOverflow {
            item_id: 1,
            current: 0,
            added: MAX_STACK_PER_LOOT_SLOT + 1,
            max: MAX_STACK_PER_LOOT_SLOT,
        })
    );
    assert!(ledger.raid_satchel.is_empty());

    // Exact MAX_STACK_PER_LOOT_SLOT succeeds.
    ledger
        .add_loot_to_satchel(1, RaidLootItemKind::RelicShard, MAX_STACK_PER_LOOT_SLOT)
        .expect("exact stack cap succeeds");
    assert_eq!(
        ledger.total_satchel_units(),
        u64::from(MAX_STACK_PER_LOOT_SLOT)
    );
}

#[test]
fn deterministic_run_and_ledger_hashing() {
    let run_a = simulate_roguelike_run(12_345);
    let run_b = simulate_roguelike_run(12_345);
    let run_other_seed = simulate_roguelike_run(54_321);
    let run_asc = simulate_roguelike_run_with_ascension(12_345, 4);

    assert_eq!(run_a, run_b);
    assert_eq!(run_a.replay_digest, run_b.replay_digest);
    assert_ne!(run_a.replay_digest, run_other_seed.replay_digest);
    assert_ne!(run_a.replay_digest, run_asc.replay_digest);
    assert!(run_a.boss_defeated);
    assert_eq!(run_a.nodes_visited, run_a.nodes_cleared);

    // Ledger digest is deterministic, order-independent for sets/maps, and sensitive to state.
    let mut stash_a = BTreeMap::new();
    stash_a.insert(1, 10);
    stash_a.insert(2, 20);
    let l1 = ExtractionRaidLedger::new([2, 1], [100, 99], stash_a);

    let mut stash_b = BTreeMap::new();
    stash_b.insert(2, 20);
    stash_b.insert(1, 10);
    let mut l2 = ExtractionRaidLedger::new([1, 2], [99, 100], stash_b);

    assert_eq!(l1.digest(), l2.digest());
    let _ = l2.learn_gemcad_design(101);
    assert_ne!(l1.digest(), l2.digest());

    let json = serde_json::to_string(&run_a).expect("serialize run report");
    assert!(json.is_ascii());
    let round: ef_roguelike_run_engine::RoguelikeRunReport =
        serde_json::from_str(&json).expect("deserialize run report");
    assert_eq!(round.replay_digest, run_a.replay_digest);
}
