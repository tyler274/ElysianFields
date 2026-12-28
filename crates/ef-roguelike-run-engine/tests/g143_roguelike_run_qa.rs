#![forbid(unsafe_code)]

use ef_roguelike_run_engine::{
    ChallengeKind, MAX_RAID_LOOT_SLOTS, RaidLootItemKind, RaidPhase, can_add_loot_slot_pure,
    derive_challenge_seed, generate_run_map, next_raid_phase_pure, settle_raid_pure,
    simulate_roguelike_run,
};

#[test]
fn raid_phase_machine_loot_slot_cap_and_pure_settlement_hold() {
    assert_eq!(
        next_raid_phase_pure(RaidPhase::Infil, 0),
        Some(RaidPhase::Battle)
    );
    assert_eq!(
        next_raid_phase_pure(RaidPhase::Battle, 1),
        Some(RaidPhase::Loot)
    );
    assert_eq!(
        next_raid_phase_pure(RaidPhase::Battle, 3),
        Some(RaidPhase::Eliminated)
    );
    assert_eq!(
        next_raid_phase_pure(RaidPhase::Loot, 2),
        Some(RaidPhase::Extracted)
    );
    assert_eq!(next_raid_phase_pure(RaidPhase::Extracted, 0), None);
    assert_eq!(next_raid_phase_pure(RaidPhase::Eliminated, 2), None);

    assert!(can_add_loot_slot_pure(0, false));
    assert!(!can_add_loot_slot_pure(MAX_RAID_LOOT_SLOTS, false));
    assert!(can_add_loot_slot_pure(MAX_RAID_LOOT_SLOTS, true));

    let ext = settle_raid_pure(100, 40, 3, 2, true);
    assert_eq!(ext.banked_after, 140);
    assert_eq!(ext.forfeited, 0);
    assert_eq!(ext.designs_after, 3);
    assert_eq!(ext.starters_after, 2);

    let elim = settle_raid_pure(100, 40, 3, 2, false);
    assert_eq!(elim.banked_after, 100);
    assert_eq!(elim.forfeited, 40);
    assert_eq!(elim.designs_after, 3);
    assert_eq!(elim.starters_after, 2);

    let _ = RaidLootItemKind::GemRough;
}

#[test]
fn daily_seed_derivation_map_dag_and_simulation_are_deterministic() {
    let s1 = derive_challenge_seed(ChallengeKind::Daily, "2026-12-27");
    let s2 = derive_challenge_seed(ChallengeKind::Daily, "2026-12-27");
    let s3 = derive_challenge_seed(ChallengeKind::Daily, "2026-12-28");
    assert_eq!(s1, s2);
    assert_ne!(s1.seed, s3.seed);

    let map = generate_run_map(s1.seed, 5, 10);
    assert!(map.is_valid_dag());

    let r1 = simulate_roguelike_run(s1.seed);
    let r2 = simulate_roguelike_run(s1.seed);
    assert_eq!(r1, r2);
    assert!(serde_json::to_string(&r1).expect("json").is_ascii());
}
