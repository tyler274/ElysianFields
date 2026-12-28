//! Pure-integer strict boundary range clamping, fail-closed cross-layer permission
//! guards, and bounded budget accounting.
//!
//! Zero floats, zero unordered maps, `wasm32`-clean, `#![forbid(unsafe_code)]`,
//! and strictly deterministic.

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const BOUNDARIES_KANI_HARNESS_COUNT: usize = 2;

/// Architectural layer zones ordered for strict fail-closed dependency checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LayerZone {
    /// Shared pure-core crates (`ef-core`, math, digests).
    SharedCore,
    /// Headless rules, simulation, and domain crates.
    HeadlessDomain,
    /// Rendering and client UI crates.
    UiClient,
    /// Database, storage, and server persistence crates.
    PersistenceServer,
    /// Native OS or external platform bridges.
    ExternalBridge,
}

/// Validation error returned by checked boundary clamp, access, and budget guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoundaryClampError {
    /// Range bounds were inverted (`min > max`).
    InvertedRange { min: i64, max: i64 },
    /// Attempted cross-layer dependency violates workspace isolation rules.
    UnauthorizedLayerAccess {
        from_layer: LayerZone,
        to_layer: LayerZone,
    },
    /// Requested budget spend exceeds remaining allowance.
    BudgetExceeded { requested: u64, remaining: u64 },
    /// Budget arithmetic would overflow `u64::MAX`.
    BudgetOverflow,
}

/// Checked inclusive clamping of `value` into `[min, max]`, rejecting `min > max`.
pub const fn clamp_to_boundary_pure(
    value: i64,
    min: i64,
    max: i64,
) -> Result<i64, BoundaryClampError> {
    if min > max {
        return Err(BoundaryClampError::InvertedRange { min, max });
    }
    if value < min {
        Ok(min)
    } else if value > max {
        Ok(max)
    } else {
        Ok(value)
    }
}

/// Total clamping helper normalizing `(a, b)` into `[min(a, b), max(a, b)]`.
#[must_use]
pub const fn clamp_to_boundary_normalized_pure(value: i64, a: i64, b: i64) -> i64 {
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    if value < lo {
        lo
    } else if value > hi {
        hi
    } else {
        value
    }
}

/// Strict workspace cross-layer permission matrix (fail-closed by default).
///
/// - `SharedCore` may access only `SharedCore`.
/// - `HeadlessDomain` may access `SharedCore` and `HeadlessDomain`.
/// - `UiClient`, `PersistenceServer`, and `ExternalBridge` are mutually isolated
///   and may each access only `SharedCore`, `HeadlessDomain`, and themselves.
#[must_use]
pub const fn is_layer_dependency_allowed_pure(from: LayerZone, to: LayerZone) -> bool {
    match from {
        LayerZone::SharedCore => matches!(to, LayerZone::SharedCore),
        LayerZone::HeadlessDomain => {
            matches!(to, LayerZone::SharedCore | LayerZone::HeadlessDomain)
        }
        LayerZone::UiClient => matches!(
            to,
            LayerZone::SharedCore | LayerZone::HeadlessDomain | LayerZone::UiClient
        ),
        LayerZone::PersistenceServer => matches!(
            to,
            LayerZone::SharedCore | LayerZone::HeadlessDomain | LayerZone::PersistenceServer
        ),
        LayerZone::ExternalBridge => matches!(
            to,
            LayerZone::SharedCore | LayerZone::HeadlessDomain | LayerZone::ExternalBridge
        ),
    }
}

/// Validates a cross-layer access edge, failing closed on any unauthorized target.
pub const fn check_layer_access_pure(
    from_layer: LayerZone,
    to_layer: LayerZone,
) -> Result<(), BoundaryClampError> {
    if !is_layer_dependency_allowed_pure(from_layer, to_layer) {
        return Err(BoundaryClampError::UnauthorizedLayerAccess {
            from_layer,
            to_layer,
        });
    }
    Ok(())
}

/// Bounded integer budget state enforcing `spent <= limit`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoundaryBudgetState {
    /// Total allowed budget ceiling.
    pub limit: u64,
    /// Cumulative budget consumed so far (`<= limit`).
    pub spent: u64,
}

impl BoundaryBudgetState {
    /// Creates a fresh budget state with zero consumed units.
    #[must_use]
    pub const fn new(limit: u64) -> Self {
        Self { limit, spent: 0 }
    }
}

/// Returns remaining budget (`0` if already exhausted or corrupted above `limit`).
#[must_use]
pub const fn remaining_boundary_budget_pure(state: BoundaryBudgetState) -> u64 {
    state.limit.saturating_sub(state.spent)
}

/// Deducts `amount` from `state` atomically, failing closed if it would exceed `limit`.
pub const fn spend_boundary_budget_pure(
    state: BoundaryBudgetState,
    amount: u64,
) -> Result<BoundaryBudgetState, BoundaryClampError> {
    let remaining = remaining_boundary_budget_pure(state);
    if state.spent > state.limit || amount > remaining {
        return Err(BoundaryClampError::BudgetExceeded {
            requested: amount,
            remaining,
        });
    }
    let Some(next_spent) = state.spent.checked_add(amount) else {
        return Err(BoundaryClampError::BudgetOverflow);
    };
    if next_spent > state.limit {
        return Err(BoundaryClampError::BudgetExceeded {
            requested: amount,
            remaining,
        });
    }
    Ok(BoundaryBudgetState {
        limit: state.limit,
        spent: next_spent,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_boundary_clamp_and_layer_isolation_sound() {
        let value: i64 = kani::any();
        let a: i64 = kani::any();
        let b: i64 = kani::any();

        let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
        let clamped = clamp_to_boundary_normalized_pure(value, a, b);
        assert!(clamped >= lo && clamped <= hi);

        if a > b {
            assert!(matches!(
                clamp_to_boundary_pure(value, a, b),
                Err(BoundaryClampError::InvertedRange { .. })
            ));
        } else {
            assert!(clamp_to_boundary_pure(value, a, b) == Ok(clamped));
        }

        // SharedCore isolation & mutual isolation across Ui/Persistence/Bridge.
        assert!(!is_layer_dependency_allowed_pure(
            LayerZone::SharedCore,
            LayerZone::HeadlessDomain
        ));
        assert!(!is_layer_dependency_allowed_pure(
            LayerZone::UiClient,
            LayerZone::PersistenceServer
        ));
        assert!(!is_layer_dependency_allowed_pure(
            LayerZone::UiClient,
            LayerZone::ExternalBridge
        ));
        assert!(!is_layer_dependency_allowed_pure(
            LayerZone::PersistenceServer,
            LayerZone::ExternalBridge
        ));
        assert!(is_layer_dependency_allowed_pure(
            LayerZone::UiClient,
            LayerZone::HeadlessDomain
        ));
    }

    #[kani::proof]
    fn kani_boundary_budget_conservation_never_exceeds_limit() {
        let limit: u64 = kani::any();
        let spent: u64 = kani::any();
        let amount: u64 = kani::any();

        let state = BoundaryBudgetState { limit, spent };
        if let Ok(next) = spend_boundary_budget_pure(state, amount) {
            assert!(next.limit == limit);
            assert!(next.spent <= next.limit);
            assert!(next.spent == spent + amount);
            assert!(remaining_boundary_budget_pure(next) + next.spent == next.limit);
        }
    }
}
