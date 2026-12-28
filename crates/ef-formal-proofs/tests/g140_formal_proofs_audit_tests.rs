//! Regression tests from the ef-formal-proofs deep audit.

#![forbid(unsafe_code)]

use ef_formal_proofs::{
    KANI_FV4_HARNESS_COUNT, KANI_FV5_HARNESS_COUNT, KANI_FV6_HARNESS_COUNT, KANI_HARNESS_COUNT,
    RedactionViewModel, VrptRayBudgetModel, halve_life_rounded_up, run_formal_proofs_showcase,
    subgame_life_loss_rounded_up,
};

#[test]
fn redaction_seat_tag_does_not_alias_spectator_at_seat_255() {
    let model = RedactionViewModel::<256> {
        public_life: [40; 256],
        battlefield_count: [1; 256],
        hand_count: [7; 256],
        library_count: [90; 256],
        own_hand_ids: [[1, 2]; 256],
        library_ids: [[3, 4]; 256],
    };
    let spectator = model.project_bytes_for_viewer(None);
    let seat_255 = model.project_bytes_for_viewer(Some(255));
    assert_eq!(spectator[0], 0);
    assert_eq!(seat_255[0], u8::MAX);
    assert_ne!(seat_255[0], spectator[0]);
}

#[test]
fn vrpt_proportional_allocation_and_subgame_life_halving_handle_extremes() {
    let alloc =
        VrptRayBudgetModel::allocate_exact_proportional(u32::MAX, [u32::MAX, u32::MAX, 1, 0]);
    let sum: u64 = alloc.iter().map(|&v| u64::from(v)).sum();
    assert_eq!(sum, u64::from(u32::MAX));

    assert_eq!(subgame_life_loss_rounded_up(i32::MAX), 1_073_741_824);
    assert_eq!(halve_life_rounded_up(i32::MAX), 1_073_741_823);
    assert_eq!(subgame_life_loss_rounded_up(i32::MIN), 0);
    assert_eq!(halve_life_rounded_up(i32::MIN), i32::MIN);
    assert_eq!(subgame_life_loss_rounded_up(0), 0);
    assert_eq!(halve_life_rounded_up(0), 0);
    assert_eq!(subgame_life_loss_rounded_up(1), 1);
    assert_eq!(halve_life_rounded_up(1), 0);
}

#[test]
fn harness_count_constants_remain_consistent_with_showcase() {
    let report = run_formal_proofs_showcase();
    assert!(report.all_models_verified);
    assert_eq!(report.passed_count, 10);
    assert_eq!(report.total_count, 10);
    assert_eq!(report.kani_harness_count, KANI_HARNESS_COUNT);
    assert_eq!(
        KANI_HARNESS_COUNT
            + KANI_FV4_HARNESS_COUNT
            + KANI_FV5_HARNESS_COUNT
            + KANI_FV6_HARNESS_COUNT,
        31
    );
}
