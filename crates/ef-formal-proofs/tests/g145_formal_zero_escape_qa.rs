#![forbid(unsafe_code)]
//! G145 zero-escape and determinism QA suite for `ef-formal-proofs`.

use ef_formal_proofs::{
    CheckedManaPool, CommanderDamageLedger, ContrastCheckModel, KANI_HARNESS_COUNT, LoopGuardModel,
    MAX_SCALED_LUMINANCE, ProofZone, RedactionViewModel, SpoilerGateModel, SubgameDepthGuard,
    ZoneLedger, run_formal_proofs_showcase,
};

#[test]
fn g145_showcase_is_deterministic_and_verifies_all_models() {
    let first = run_formal_proofs_showcase();
    let second = run_formal_proofs_showcase();
    assert_eq!(first, second);
    assert!(first.all_models_verified);
    assert_eq!(first.passed_count, first.total_count);
    assert!(first.total_count >= 10);
    assert_eq!(first.kani_harness_count, KANI_HARNESS_COUNT);
    assert_ne!(first.report_digest, 0);
}

#[test]
fn g145_zone_mana_and_damage_invariants_hold_at_boundaries() {
    let mut ledger: ZoneLedger<4> = ZoneLedger::new();
    ledger.insert(10, ProofZone::Library).expect("insert 10");
    ledger.insert(20, ProofZone::Command).expect("insert 20");
    assert!(ledger.insert(10, ProofZone::Hand).is_err());
    ledger
        .move_object(10, ProofZone::Battlefield)
        .expect("move 10");
    assert!(ledger.is_conserved(2));

    let mut pool = CheckedManaPool::from_amounts([u32::MAX, 0, 0, 0, 0, 0]);
    let snap = pool;
    assert!(pool.add(0, 1).is_err());
    assert_eq!(pool, snap);

    let mut cmd: CommanderDamageLedger<4, 4> = CommanderDamageLedger::new();
    assert_eq!(cmd.deal_combat_damage(0, 1, 20), Ok(20));
    assert!(!cmd.is_lethal(0, 1));
    assert_eq!(cmd.deal_combat_damage(0, 1, 1), Ok(21));
    assert!(cmd.is_lethal(0, 1));
    assert_eq!(cmd.deal_combat_damage(0, 1, u32::MAX), Ok(u32::MAX));
    assert!(cmd.is_lethal(0, 1));
}

#[test]
fn g145_guards_redaction_spoiler_and_contrast_fail_closed() {
    let mut loops = LoopGuardModel::new(1);
    assert!(loops.step().is_ok());
    assert!(loops.step().is_err());
    assert!(loops.draw_declared());

    let mut subgames = SubgameDepthGuard::new(1);
    assert_eq!(subgames.enter_subgame(), Ok(1));
    assert!(subgames.enter_subgame().is_err());
    assert_eq!(subgames.exit_subgame(), 0);
    assert_eq!(subgames.exit_subgame(), 0);

    let base = RedactionViewModel {
        public_life: [40, 40, 40, 40],
        battlefield_count: [1, 2, 1, 2],
        hand_count: [7, 7, 7, 7],
        library_count: [92, 91, 92, 91],
        own_hand_ids: [[1, 2], [3, 4], [5, 6], [7, 8]],
        library_ids: [[10, 11], [12, 13], [14, 15], [16, 17]],
    };
    let mut alt = base;
    alt.own_hand_ids[1] = [90, 91];
    alt.library_ids = [[99, 98]; 4];
    assert_eq!(
        base.project_bytes_for_viewer(Some(0)),
        alt.project_bytes_for_viewer(Some(0))
    );
    assert_eq!(
        base.project_bytes_for_viewer(None),
        alt.project_bytes_for_viewer(None)
    );

    let gate = SpoilerGateModel::new(4);
    assert!(gate.can_access(Some(4)));
    assert!(!gate.can_access(Some(5)));
    assert!(!gate.can_access(Some(0)));
    assert!(!gate.can_access(None));

    assert_eq!(
        ContrastCheckModel::integer_contrast_ratio_x100(MAX_SCALED_LUMINANCE + 1, 0),
        None
    );
    assert!(ContrastCheckModel::passes_aa(450));
    assert!(!ContrastCheckModel::passes_aa(449));
}
