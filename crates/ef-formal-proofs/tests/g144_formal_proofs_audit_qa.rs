#![forbid(unsafe_code)]

use ef_formal_proofs::{
    CLUSTER_PAGE_BYTES, CheckedManaPool, CommanderDamageLedger, CurrencyWarsLedgerModel,
    DraftPodModel, KANI_HARNESS_COUNT, MAX_SUBGAME_DEPTH, MeshletPagePool, ProofZone,
    SubgameDepthStackModel, ZoneLedger, halve_life_rounded_up, run_formal_proofs_showcase,
    subgame_life_loss_rounded_up,
};

#[test]
fn formal_proofs_showcase_is_deterministic_and_all_verified() {
    let a = run_formal_proofs_showcase();
    let b = run_formal_proofs_showcase();
    assert_eq!(a.report_digest, b.report_digest);
    assert!(a.all_models_verified);
    assert_eq!(a.passed_count, a.total_count);
    assert!(a.kani_harness_count >= KANI_HARNESS_COUNT);
}

#[test]
fn engine_ledgers_enforce_conservation_and_overflow_safety() {
    let mut zones: ZoneLedger<4> = ZoneLedger::new();
    assert!(zones.insert(1, ProofZone::Library).is_ok());
    assert!(zones.insert(1, ProofZone::Hand).is_err());
    assert!(zones.move_object(1, ProofZone::Command).is_ok());
    assert!(zones.is_conserved(1));

    let mut mana = CheckedManaPool::from_amounts([u32::MAX, 0, 0, 0, 0, 0]);
    assert!(mana.add(0, 1).is_err());
    assert_eq!(mana.buckets()[0], u32::MAX);

    let mut cmd: CommanderDamageLedger<4, 4> = CommanderDamageLedger::new();
    assert_eq!(cmd.deal_combat_damage(0, 0, 20), Ok(20));
    assert!(!cmd.is_lethal(0, 0));
    assert_eq!(cmd.deal_combat_damage(0, 0, 1), Ok(21));
    assert!(cmd.is_lethal(0, 0));
    assert_eq!(cmd.deal_combat_damage(0, 0, u32::MAX), Ok(u32::MAX));
    assert!(cmd.deal_combat_damage(9, 0, 1).is_err());
}

#[test]
fn subgame_draft_currency_and_page_pool_bounds_hold() {
    let mut stack = SubgameDepthStackModel::new(u8::MAX);
    assert_eq!(stack.max_depth(), MAX_SUBGAME_DEPTH);
    for expected in 1..=MAX_SUBGAME_DEPTH {
        assert_eq!(stack.enter(), Some(expected));
    }
    assert_eq!(stack.enter(), None);
    assert_eq!(stack.unwind(), MAX_SUBGAME_DEPTH - 1);
    assert_eq!(subgame_life_loss_rounded_up(i32::MAX), 1_073_741_824);
    assert_eq!(halve_life_rounded_up(i32::MAX), 1_073_741_823);
    assert_eq!(halve_life_rounded_up(0), 0);
    assert_eq!(halve_life_rounded_up(-5), -5);

    let mut pod = DraftPodModel::default();
    let initial_total = pod.total_cards();
    assert!(pod.pick_card(0));
    pod.pass_packs(0);
    assert_eq!(pod.total_cards(), initial_total);

    let cw = CurrencyWarsLedgerModel::new(10, 500);
    assert_eq!(cw.total_gold(), 540);
    assert_eq!(cw.weighted_units(9), None);

    let mut pool: MeshletPagePool<2> = MeshletPagePool::new();
    assert_eq!(MeshletPagePool::<2>::checked_pool_offset(2, 0), None);
    assert_eq!(
        MeshletPagePool::<2>::checked_pool_offset(0, CLUSTER_PAGE_BYTES),
        None
    );
    assert!(pool.alloc_in_page(0, CLUSTER_PAGE_BYTES).is_ok());
    assert!(pool.alloc_in_page(0, 1).is_err());
    assert!(pool.free_in_page(1, 1).is_err());
}
