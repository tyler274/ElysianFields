//! G146 Batch B E2E coverage for `ef-boundaries`: boundary clamping, budget
//! accounting, and layer-zone isolation invariants.

#![forbid(unsafe_code)]

use ef_boundaries::{
    BoundaryBudgetState, BoundaryClampError, LayerZone, check_layer_access_pure,
    clamp_to_boundary_pure, is_layer_dependency_allowed_pure, remaining_boundary_budget_pure,
    spend_boundary_budget_pure,
};

#[test]
fn boundaries_clamping_budget_and_layer_isolation_hold() {
    assert_eq!(clamp_to_boundary_pure(i64::MIN, -10, 10), Ok(-10));
    assert_eq!(clamp_to_boundary_pure(i64::MAX, -10, 10), Ok(10));
    assert!(matches!(
        clamp_to_boundary_pure(0, 10, -10),
        Err(BoundaryClampError::InvertedRange { min: 10, max: -10 })
    ));
    assert!(is_layer_dependency_allowed_pure(
        LayerZone::UiClient,
        LayerZone::SharedCore
    ));
    assert!(!is_layer_dependency_allowed_pure(
        LayerZone::UiClient,
        LayerZone::PersistenceServer
    ));
    assert!(check_layer_access_pure(LayerZone::SharedCore, LayerZone::SharedCore).is_ok());
    assert!(matches!(
        check_layer_access_pure(LayerZone::SharedCore, LayerZone::ExternalBridge),
        Err(BoundaryClampError::UnauthorizedLayerAccess { .. })
    ));

    let budget = BoundaryBudgetState::new(100);
    let spent = spend_boundary_budget_pure(budget, 40).expect("valid spend");
    assert_eq!(remaining_boundary_budget_pure(spent), 60);
    assert!(matches!(
        spend_boundary_budget_pure(spent, 61),
        Err(BoundaryClampError::BudgetExceeded {
            requested: 61,
            remaining: 60
        })
    ));
}
