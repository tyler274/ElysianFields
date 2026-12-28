#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_roguelike_run_engine::{
    ExtractionRaidLedger, MAX_RAID_LOOT_SLOTS, RaidLootItemKind, RaidPhase, RaidTransitionError,
    next_raid_phase_pure,
};

#[test]
fn extraction_raid_elimination_preserves_starters_designs_and_banked_stash() {
    let mut stash = BTreeMap::new();
    stash.insert(7, 100);
    let mut ledger = ExtractionRaidLedger::new([1, 2], [42, 43], stash);
    assert_eq!(ledger.enter_battle().unwrap(), RaidPhase::Battle);
    assert_eq!(ledger.win_battle_enter_loot().unwrap(), RaidPhase::Loot);
    ledger
        .add_loot_to_satchel(7, RaidLootItemKind::GemRough, 25)
        .unwrap();
    let outcome = ledger.settle_elimination().unwrap();
    assert_eq!(outcome.forfeited_units, 25);
    assert_eq!(ledger.banked_stash.get(&7).copied(), Some(100));
    assert_eq!(ledger.starter_deck_ids.len(), 2);
    assert_eq!(ledger.learned_gemcad_designs.len(), 2);
    assert!(ledger.phase.is_terminal());
    assert!(next_raid_phase_pure(RaidPhase::Eliminated, 0).is_none());
}

#[test]
fn extraction_raid_satchel_caps_distinct_slots_and_rejects_zero_qty() {
    let mut ledger = ExtractionRaidLedger::new([1], [10], BTreeMap::new());
    ledger.enter_battle().unwrap();
    ledger.win_battle_enter_loot().unwrap();
    assert_eq!(
        ledger.add_loot_to_satchel(1, RaidLootItemKind::GemRough, 0),
        Err(RaidTransitionError::InvalidQuantity)
    );
    for id in 0..MAX_RAID_LOOT_SLOTS {
        ledger
            .add_loot_to_satchel(id as u32, RaidLootItemKind::RelicShard, 1)
            .unwrap();
    }
    assert_eq!(
        ledger.add_loot_to_satchel(999, RaidLootItemKind::RelicShard, 1),
        Err(RaidTransitionError::LootSlotsFull {
            current: MAX_RAID_LOOT_SLOTS,
            max: MAX_RAID_LOOT_SLOTS,
        })
    );
}
