//! G146.44 E2E QA suite for `ef-asset-swap-orchestrator`:
//! - Rejects control, C1, invisible/bidi chars and `%25`/`%3a`/`%40` in `character_id`
//! - Atomic swap rollback restores previous handle cleanly with zero orphan state

#![forbid(unsafe_code)]

use ef_asset_swap_orchestrator::{
    BoundedAssetSwapTable, SwapSlotCommitOutcome, UnifiedAssetSwapRegistry,
    execute_atomic_swap_pure, reserve_swap_slot_pure, starter_unified_registry,
};

#[test]
fn registry_rejects_invisible_bidi_and_encoded_character_ids() {
    let starter = starter_unified_registry().expect("starter registry");
    let template = starter.records().next().expect("at least one record");

    for bad_id in [
        "char\u{0085}id",
        "char\u{200b}id",
        "char\u{202e}id",
        "char\u{00ad}id",
        "char%3afoo",
        "char%40host",
        "char%252e",
        "../escape",
    ] {
        let mut reg = UnifiedAssetSwapRegistry::new();
        let mut bad = template.clone();
        bad.character_id = bad_id.to_owned();
        assert!(
            reg.register(bad).is_err(),
            "must reject hostile character_id {bad_id:?}"
        );
    }
}

#[test]
fn atomic_swap_failure_rolls_back_without_orphan_state() {
    let table = BoundedAssetSwapTable::new(4).expect("valid cap");
    let table = reserve_swap_slot_pure(table, 0, 101).expect("reserve");
    let (rolled, outcome) = execute_atomic_swap_pure(table, 0, 202, false).expect("rollback");
    assert_eq!(
        outcome,
        SwapSlotCommitOutcome::RolledBack {
            slot: 0,
            restored_handle: 101,
            failed_handle: 202,
            epoch: 1,
        }
    );
    assert_eq!(rolled.slots[0].active_handle, 101);
    assert!(!rolled.slots[0].swap_pending);
    assert_eq!(rolled.rollbacks_total, 1);
}
