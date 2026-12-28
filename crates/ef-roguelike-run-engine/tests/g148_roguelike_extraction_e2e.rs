#![forbid(unsafe_code)]
//! E2E tests for roguelike extraction raid loot/loss conservation, permanent learned-design
//! retention, and starter-deck immunity guarantees.

use std::collections::BTreeMap;

use ef_roguelike_run_engine::{
    ExtractionRaidLedger, MAX_RAID_LOOT_SLOTS, MAX_STACK_PER_LOOT_SLOT, RaidLootItemKind,
    RaidPhase, RaidTransitionError, settle_raid_pure, simulate_roguelike_run,
};

#[test]
fn roguelike_extraction_conserves_stash_and_preserves_designs_and_starters() {
    let mut initial_stash = BTreeMap::new();
    let _ = initial_stash.insert(10, 50u64);
    let mut ledger = ExtractionRaidLedger::new([1u32, 2, 3], [100u32, 101], initial_stash);
    assert_eq!(ledger.phase, RaidPhase::Infil);

    // Reject illegal skip directly to extraction.
    assert!(matches!(
        ledger.settle_extraction(),
        Err(RaidTransitionError::InvalidTransition { .. })
    ));

    let _ = ledger.enter_battle().expect("enter battle");
    let _ = ledger.win_battle_enter_loot().expect("win battle -> loot");
    ledger
        .add_loot_to_satchel(10, RaidLootItemKind::GemRough, 25)
        .expect("add gem rough");
    ledger
        .add_loot_to_satchel(20, RaidLootItemKind::RelicShard, 15)
        .expect("add relic shard");

    // Reject zero and overflow quantities.
    assert_eq!(
        ledger.add_loot_to_satchel(30, RaidLootItemKind::UnbankedMaterial, 0),
        Err(RaidTransitionError::InvalidQuantity)
    );
    assert!(matches!(
        ledger.add_loot_to_satchel(
            30,
            RaidLootItemKind::UnbankedMaterial,
            MAX_STACK_PER_LOOT_SLOT + 1
        ),
        Err(RaidTransitionError::QuantityOverflow { .. })
    ));

    // Learn a new GemCAD design mid-raid.
    assert!(ledger.learn_gemcad_design(102));

    let report = ledger.settle_extraction().expect("extract");
    assert_eq!(report.outcome, RaidPhase::Extracted);
    assert_eq!(report.banked_before, 50);
    assert_eq!(report.banked_after, 90);
    assert_eq!(report.transferred_units, 40);
    assert_eq!(report.forfeited_units, 0);
    assert_eq!(report.learned_designs_preserved, 3);
    assert_eq!(report.starter_decks_preserved, 3);
    assert_eq!(ledger.total_satchel_units(), 0);
}

#[test]
fn roguelike_elimination_forfeits_only_satchel_and_enforces_slot_cap() {
    let mut initial_stash = BTreeMap::new();
    let _ = initial_stash.insert(1, 200u64);
    let mut ledger = ExtractionRaidLedger::new([7u32, 8], [500u32], initial_stash);

    let _ = ledger.enter_battle().expect("enter battle");
    let _ = ledger.win_battle_enter_loot().expect("win battle -> loot");
    for i in 0..MAX_RAID_LOOT_SLOTS {
        let id = u32::try_from(i + 1).expect("small id");
        ledger
            .add_loot_to_satchel(id, RaidLootItemKind::GemRough, 2)
            .expect("slot fits");
    }
    assert!(matches!(
        ledger.add_loot_to_satchel(999, RaidLootItemKind::GemRough, 1),
        Err(RaidTransitionError::LootSlotsFull { .. })
    ));

    let report = ledger.settle_elimination().expect("eliminate");
    assert_eq!(report.outcome, RaidPhase::Eliminated);
    assert_eq!(report.banked_before, 200);
    assert_eq!(report.banked_after, 200);
    assert_eq!(report.transferred_units, 0);
    assert_eq!(report.forfeited_units, (MAX_RAID_LOOT_SLOTS as u64) * 2);
    assert_eq!(report.learned_designs_preserved, 1);
    assert_eq!(report.starter_decks_preserved, 2);

    // Pure saturation check at u64::MAX.
    let sat = settle_raid_pure(u64::MAX, 100, 5, 4, true);
    assert_eq!(sat.banked_after, u64::MAX);
    assert_eq!(sat.designs_after, 5);
    assert_eq!(sat.starters_after, 4);

    // Determinism check on full simulated roguelike run.
    let r1 = simulate_roguelike_run(0x1480_3600);
    let r2 = simulate_roguelike_run(0x1480_3600);
    assert_eq!(r1, r2);
    assert!(r1.boss_defeated);
}
