//! Integration tests for strict boundary range clamping, fail-closed cross-layer
//! permission guards, and bounded budget accounting.

use ef_boundaries::{
    BoundaryBudgetState, BoundaryClampError, LayerZone, check_layer_access_pure,
    clamp_to_boundary_normalized_pure, clamp_to_boundary_pure, is_layer_dependency_allowed_pure,
    remaining_boundary_budget_pure, spend_boundary_budget_pure,
};

#[test]
fn boundary_clamping_and_cross_layer_matrix_fail_closed() {
    assert_eq!(clamp_to_boundary_pure(-5, 0, 100), Ok(0));
    assert_eq!(clamp_to_boundary_pure(42, 0, 100), Ok(42));
    assert_eq!(clamp_to_boundary_pure(150, 0, 100), Ok(100));
    assert_eq!(
        clamp_to_boundary_pure(10, 50, 20),
        Err(BoundaryClampError::InvertedRange { min: 50, max: 20 })
    );
    assert_eq!(clamp_to_boundary_normalized_pure(10, 50, 20), 20);
    assert_eq!(clamp_to_boundary_normalized_pure(60, 50, 20), 50);

    // Allowed dependencies.
    assert!(check_layer_access_pure(LayerZone::SharedCore, LayerZone::SharedCore).is_ok());
    assert!(check_layer_access_pure(LayerZone::HeadlessDomain, LayerZone::SharedCore).is_ok());
    assert!(check_layer_access_pure(LayerZone::UiClient, LayerZone::HeadlessDomain).is_ok());
    assert!(
        check_layer_access_pure(LayerZone::PersistenceServer, LayerZone::HeadlessDomain).is_ok()
    );
    assert!(check_layer_access_pure(LayerZone::ExternalBridge, LayerZone::SharedCore).is_ok());

    // Forbidden cross-layer dependencies fail closed.
    assert!(!is_layer_dependency_allowed_pure(
        LayerZone::SharedCore,
        LayerZone::HeadlessDomain
    ));
    assert_eq!(
        check_layer_access_pure(LayerZone::UiClient, LayerZone::PersistenceServer),
        Err(BoundaryClampError::UnauthorizedLayerAccess {
            from_layer: LayerZone::UiClient,
            to_layer: LayerZone::PersistenceServer,
        })
    );
    assert_eq!(
        check_layer_access_pure(LayerZone::UiClient, LayerZone::ExternalBridge),
        Err(BoundaryClampError::UnauthorizedLayerAccess {
            from_layer: LayerZone::UiClient,
            to_layer: LayerZone::ExternalBridge,
        })
    );
    assert_eq!(
        check_layer_access_pure(LayerZone::PersistenceServer, LayerZone::UiClient),
        Err(BoundaryClampError::UnauthorizedLayerAccess {
            from_layer: LayerZone::PersistenceServer,
            to_layer: LayerZone::UiClient,
        })
    );
}

#[test]
fn boundary_budget_accounting_conserves_allowance_and_rejects_overspend() {
    let b0 = BoundaryBudgetState::new(100);
    assert_eq!(remaining_boundary_budget_pure(b0), 100);

    let b1 = spend_boundary_budget_pure(b0, 35).expect("spend 35");
    assert_eq!(b1.spent, 35);
    assert_eq!(remaining_boundary_budget_pure(b1), 65);

    assert_eq!(
        spend_boundary_budget_pure(b1, 66),
        Err(BoundaryClampError::BudgetExceeded {
            requested: 66,
            remaining: 65,
        })
    );

    let b2 = spend_boundary_budget_pure(b1, 65).expect("spend remaining 65");
    assert_eq!(b2.spent, 100);
    assert_eq!(remaining_boundary_budget_pure(b2), 0);

    assert_eq!(
        spend_boundary_budget_pure(b2, 1),
        Err(BoundaryClampError::BudgetExceeded {
            requested: 1,
            remaining: 0,
        })
    );

    // Corrupted state above limit fails closed.
    let corrupted = BoundaryBudgetState {
        limit: 50,
        spent: 60,
    };
    assert_eq!(
        spend_boundary_budget_pure(corrupted, 0),
        Err(BoundaryClampError::BudgetExceeded {
            requested: 0,
            remaining: 0,
        })
    );
}
