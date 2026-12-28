#![forbid(unsafe_code)]

//! G146 cross-crate E2E verification tests for `ef-mana-autotapper-ux`:
//! exact mana-value cost conservation, commander tax arithmetic, and optimal
//! minimal autotapper source selection preserving utility/color fixers.

use ef_mana_autotapper_ux::{
    COLOR_BIT_G, COLOR_BIT_U, COLOR_BIT_W, COMMANDER_TAX_PER_CAST, CompactManaSource,
    MAX_COMMANDER_CASTS, MinimalAutotapRequest, SourcePriorityKind, commander_tax_pure,
    is_exact_payment_pure, solve_minimal_autotap, total_cost_with_commander_tax_pure,
    try_claim_source_slot_pure,
};

#[test]
fn commander_tax_and_exact_payment_conserve_mana_value() {
    assert_eq!(commander_tax_pure(0), 0);
    assert_eq!(commander_tax_pure(1), COMMANDER_TAX_PER_CAST);
    assert_eq!(commander_tax_pure(3), 3 * COMMANDER_TAX_PER_CAST);
    let max_tax = commander_tax_pure(MAX_COMMANDER_CASTS);
    assert_eq!(commander_tax_pure(u8::MAX), max_tax);
    assert_eq!(
        total_cost_with_commander_tax_pure(2, 1, 1, 2),
        2 + 1 + 1 + 2 * COMMANDER_TAX_PER_CAST
    );
    assert!(is_exact_payment_pure(8, 2, 1, 1, 2));
    assert!(!is_exact_payment_pure(7, 2, 1, 1, 2));
    assert!(!is_exact_payment_pure(9, 2, 1, 1, 2));
    // Double-tap slot claim fails closed.
    let m1 = try_claim_source_slot_pure(0, 3).expect("claim slot 3");
    assert!(try_claim_source_slot_pure(m1, 3).is_none());
    assert!(try_claim_source_slot_pure(0, 32).is_none());
}

#[test]
fn minimal_autotap_prefers_basic_lands_over_utility_and_preserves_cost() {
    let sources = [
        CompactManaSource {
            source_id: 10,
            kind: SourcePriorityKind::BasicOrColorless,
            color_mask: COLOR_BIT_W,
            tapped: false,
        },
        CompactManaSource {
            source_id: 20,
            kind: SourcePriorityKind::BasicOrColorless,
            color_mask: COLOR_BIT_U,
            tapped: false,
        },
        CompactManaSource {
            source_id: 30,
            kind: SourcePriorityKind::UtilityLand,
            color_mask: COLOR_BIT_W | COLOR_BIT_U | COLOR_BIT_G,
            tapped: false,
        },
    ];
    let req = MinimalAutotapRequest {
        color_req: [1, 0, 0, 0, 0],
        explicit_colorless: 0,
        base_generic: 1,
        prior_commander_casts: 0,
    };
    let res = solve_minimal_autotap(&sources, req).expect("autotap succeeds");
    assert_eq!(res.total_required, 2);
    assert_eq!(res.tapped_source_ids.len(), 2);
    assert!(is_exact_payment_pure(
        res.tapped_source_ids.len() as u16,
        1,
        1,
        0,
        0
    ));
    // Must tap the two basic lands instead of the 3-color utility land.
    assert!(!res.tapped_source_ids.contains(&30));
    assert!(res.tapped_source_ids.contains(&10));
    assert!(res.tapped_source_ids.contains(&20));
}
