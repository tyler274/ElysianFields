#![forbid(unsafe_code)]

//! Audit regression tests for `ef-roguelike-run-engine`:
//! prefix-only empty seed rejection, loot item-kind mismatch fail-closed guard,
//! run map layer ceiling clamping, asset immunity, and pure-ASCII diagnostics.

use std::collections::BTreeMap;

use ef_roguelike_run_engine::map::MAX_RUN_LAYERS;
use ef_roguelike_run_engine::{
    ExtractionRaidLedger, MIN_RUN_LAYERS, RaidLootItemKind, RaidPhase, generate_run_map,
    simulate_roguelike_run_with_ascension, verify_daily_challenge_seed,
};

fn is_printable_ascii(text: &str) -> bool {
    text.bytes().all(|b| (0x20..=0x7E).contains(&b))
}

#[test]
fn verify_daily_challenge_rejects_prefix_only_empty_seed_keys() {
    for key in ["daily:", "daily:   ", "weekly:", "weekly:\t "] {
        let v = verify_daily_challenge_seed(key, &[]);
        assert!(!v.verified, "expected {key:?} to fail closed");
        assert_eq!(v.score, 0);
        let reason = v.failure_reason.as_deref().expect("failure reason");
        assert!(is_printable_ascii(reason));
    }
}

#[test]
fn extraction_raid_rejects_mismatched_item_kind_and_preserves_immutable_assets() {
    let mut banked = BTreeMap::new();
    banked.insert(1, 10u64);
    let mut ledger = ExtractionRaidLedger::new([101u32, 102], [501u32, 502], banked);
    assert_eq!(ledger.enter_battle().expect("battle"), RaidPhase::Battle);
    assert_eq!(
        ledger.win_battle_enter_loot().expect("loot"),
        RaidPhase::Loot
    );

    ledger
        .add_loot_to_satchel(42, RaidLootItemKind::GemRough, 3)
        .expect("initial loot ok");
    assert!(
        ledger
            .add_loot_to_satchel(42, RaidLootItemKind::RelicShard, 2)
            .is_err(),
        "merging different RaidLootItemKind under same item_id must fail closed"
    );
    assert_eq!(ledger.raid_satchel.len(), 1);
    assert_eq!(ledger.raid_satchel[0].kind, RaidLootItemKind::GemRough);
    assert_eq!(ledger.raid_satchel[0].quantity, 3);

    let report = ledger.settle_elimination().expect("elimination settles");
    assert_eq!(report.outcome, RaidPhase::Eliminated);
    assert_eq!(report.forfeited_units, 3);
    assert_eq!(report.banked_after, 10);
    assert_eq!(report.learned_designs_preserved, 2);
    assert_eq!(report.starter_decks_preserved, 2);
}

#[test]
fn run_map_clamps_extreme_layer_counts_and_ascension_run_is_deterministic() {
    let tiny = generate_run_map(7, 0, 0);
    assert_eq!(tiny.layers, MIN_RUN_LAYERS);
    assert!(tiny.is_valid_dag());

    let huge = generate_run_map(7, u8::MAX, usize::MAX);
    assert_eq!(huge.layers, MAX_RUN_LAYERS);
    assert!(huge.is_valid_dag());

    let a = simulate_roguelike_run_with_ascension(2026_1227, u8::MAX);
    let b = simulate_roguelike_run_with_ascension(2026_1227, u8::MAX);
    assert_eq!(a, b);
    assert!(a.boss_defeated);
    assert_eq!(a.score, b.score);
    assert_eq!(a.replay_digest, b.replay_digest);
}
