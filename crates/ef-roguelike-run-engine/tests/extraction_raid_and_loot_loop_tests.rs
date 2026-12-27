//! Integration tests for
//! `ef_roguelike_run_engine::extraction_raid_and_loot_loop`.

use std::collections::BTreeMap;

use ef_roguelike_run_engine::{
    EXTRACTION_RAID_KANI_HARNESS_COUNT, ExtractionRaidLedger, MAX_RAID_LOOT_SLOTS,
    MAX_STACK_PER_LOOT_SLOT, RaidLootItemKind, RaidPhase, RaidTransitionError,
    can_add_loot_slot_pure, next_raid_phase_pure, settle_raid_pure,
};

#[test]
fn successful_extraction_banks_all_satchel_loot_and_preserves_immunes() {
    assert_eq!(EXTRACTION_RAID_KANI_HARNESS_COUNT, 2);

    let mut stash = BTreeMap::new();
    stash.insert(10, 50);
    let mut ledger = ExtractionRaidLedger::new([1, 2], [100, 101], stash);
    assert_eq!(ledger.phase, RaidPhase::Infil);

    // Cannot extract or loot directly from Infil.
    assert!(ledger.settle_extraction().is_err());
    assert!(
        ledger
            .add_loot_to_satchel(10, RaidLootItemKind::GemRough, 5)
            .is_err()
    );

    assert_eq!(ledger.enter_battle().unwrap(), RaidPhase::Battle);
    assert_eq!(ledger.win_battle_enter_loot().unwrap(), RaidPhase::Loot);
    assert!(ledger.learn_gemcad_design(102));

    ledger
        .add_loot_to_satchel(10, RaidLootItemKind::GemRough, 15)
        .unwrap();
    ledger
        .add_loot_to_satchel(20, RaidLootItemKind::UnbankedMaterial, 8)
        .unwrap();
    assert_eq!(ledger.total_satchel_units(), 23);

    // Multi-encounter loop: Loot -> Battle -> Loot.
    assert_eq!(ledger.enter_battle().unwrap(), RaidPhase::Battle);
    assert_eq!(ledger.win_battle_enter_loot().unwrap(), RaidPhase::Loot);
    ledger
        .add_loot_to_satchel(10, RaidLootItemKind::GemRough, 5)
        .unwrap();
    assert_eq!(ledger.total_satchel_units(), 28);

    let report = ledger.settle_extraction().unwrap();
    assert_eq!(report.outcome, RaidPhase::Extracted);
    assert_eq!(report.banked_before, 50);
    assert_eq!(report.banked_after, 78);
    assert_eq!(report.transferred_units, 28);
    assert_eq!(report.forfeited_units, 0);
    assert_eq!(report.satchel_after, 0);
    assert_eq!(report.learned_designs_preserved, 3);
    assert_eq!(report.starter_decks_preserved, 2);
    assert_eq!(ledger.banked_stash.get(&10).copied(), Some(70));
    assert_eq!(ledger.banked_stash.get(&20).copied(), Some(8));

    // Terminal state rejects further transitions.
    assert!(ledger.enter_battle().is_err());
    assert!(ledger.settle_elimination().is_err());
}

#[test]
fn elimination_forfeits_only_satchel_and_protects_designs_stash_and_starters() {
    let mut stash = BTreeMap::new();
    stash.insert(7, 200);
    let mut ledger = ExtractionRaidLedger::new([1, 2, 3], [500, 501], stash);

    ledger.enter_battle().unwrap();
    ledger.win_battle_enter_loot().unwrap();
    ledger
        .add_loot_to_satchel(99, RaidLootItemKind::RelicShard, 12)
        .unwrap();
    ledger.learn_gemcad_design(502);

    let report = ledger.settle_elimination().unwrap();
    assert_eq!(report.outcome, RaidPhase::Eliminated);
    assert_eq!(report.banked_before, 200);
    assert_eq!(report.banked_after, 200);
    assert_eq!(report.transferred_units, 0);
    assert_eq!(report.forfeited_units, 12);
    assert_eq!(report.satchel_after, 0);
    assert_eq!(report.learned_designs_preserved, 3);
    assert_eq!(report.starter_decks_preserved, 3);
    assert!(ledger.raid_satchel.is_empty());
    assert!(ledger.learned_gemcad_designs.contains(&502));
    assert!(ledger.starter_deck_ids.contains(&1));
    assert_eq!(ledger.banked_stash.get(&7).copied(), Some(200));

    // Terminal state rejects extraction.
    assert!(ledger.settle_extraction().is_err());
}

#[test]
fn bounded_satchel_capacity_stack_limits_and_pure_helpers() {
    let mut ledger = ExtractionRaidLedger::new([1], [10], BTreeMap::new());
    ledger.enter_battle().unwrap();
    ledger.win_battle_enter_loot().unwrap();

    for i in 0..MAX_RAID_LOOT_SLOTS {
        ledger
            .add_loot_to_satchel(i as u32 + 1, RaidLootItemKind::GemRough, 2)
            .unwrap();
    }
    assert!(matches!(
        ledger.add_loot_to_satchel(999, RaidLootItemKind::GemRough, 1),
        Err(RaidTransitionError::LootSlotsFull { .. })
    ));

    // Merging into existing slot still works up to stack cap.
    assert!(matches!(
        ledger.add_loot_to_satchel(1, RaidLootItemKind::GemRough, MAX_STACK_PER_LOOT_SLOT),
        Err(RaidTransitionError::QuantityOverflow { .. })
    ));
    assert!(matches!(
        ledger.add_loot_to_satchel(1, RaidLootItemKind::GemRough, 0),
        Err(RaidTransitionError::InvalidQuantity)
    ));

    assert!(can_add_loot_slot_pure(MAX_RAID_LOOT_SLOTS - 1, false));
    assert!(!can_add_loot_slot_pure(MAX_RAID_LOOT_SLOTS, false));
    assert_eq!(next_raid_phase_pure(RaidPhase::Extracted, 0), None);
    assert_eq!(
        next_raid_phase_pure(RaidPhase::Loot, 2),
        Some(RaidPhase::Extracted)
    );

    let ext = settle_raid_pure(100, 25, 4, 2, true);
    assert_eq!(ext.banked_after, 125);
    assert_eq!(ext.transferred, 25);
    assert_eq!(ext.forfeited, 0);
    assert_eq!(ext.designs_after, 4);
    assert_eq!(ext.starters_after, 2);

    let elim = settle_raid_pure(100, 25, 4, 2, false);
    assert_eq!(elim.banked_after, 100);
    assert_eq!(elim.transferred, 0);
    assert_eq!(elim.forfeited, 25);
    assert_eq!(elim.designs_after, 4);
    assert_eq!(elim.starters_after, 2);
}
