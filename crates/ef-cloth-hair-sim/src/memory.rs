//! Arena memory budgets and typed simulation errors.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Errors emitted by deterministic cloth, hair, and hosiery simulation routines.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SimError {
    /// Requested allocation or element count exceeded a configured hard arena cap.
    #[error("simulation budget exceeded for {resource}: requested {requested}, limit {limit}")]
    BudgetExceeded {
        /// Name of the bounded resource pool.
        resource: &'static str,
        /// Number of elements requested.
        requested: usize,
        /// Hard maximum permitted by the arena budget.
        limit: usize,
    },
    /// Caller supplied non-finite, out-of-range, or structurally invalid input data.
    #[error("invalid simulation input: {0}")]
    InvalidInput(&'static str),
}

/// Fail-closed hard limits bounding deterministic simulation allocations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimulationArenaBudget {
    /// Maximum total hair nodes across all strands in a solver.
    pub max_hair_nodes: usize,
    /// Maximum total cloth vertices across all garment panels in a solver.
    pub max_cloth_vertices: usize,
    /// Maximum total constraints across a solver step.
    pub max_constraints: usize,
    /// Maximum total garment panels inside a cloth solver.
    pub max_panels: usize,
}

impl Default for SimulationArenaBudget {
    fn default() -> Self {
        Self {
            max_hair_nodes: 4096,
            max_cloth_vertices: 8192,
            max_constraints: 32_768,
            max_panels: 64,
        }
    }
}

impl SimulationArenaBudget {
    /// Validate that `requested` hair nodes fit within `max_hair_nodes`.
    pub const fn validate_hair_nodes(&self, requested: usize) -> Result<(), SimError> {
        validate_cap("hair_nodes", requested, self.max_hair_nodes)
    }

    /// Validate that `requested` cloth vertices fit within `max_cloth_vertices`.
    pub const fn validate_cloth_vertices(&self, requested: usize) -> Result<(), SimError> {
        validate_cap("cloth_vertices", requested, self.max_cloth_vertices)
    }

    /// Validate that `requested` constraints fit within `max_constraints`.
    pub const fn validate_constraints(&self, requested: usize) -> Result<(), SimError> {
        validate_cap("constraints", requested, self.max_constraints)
    }

    /// Validate that `requested` garment panels fit within `max_panels`.
    pub const fn validate_panels(&self, requested: usize) -> Result<(), SimError> {
        validate_cap("panels", requested, self.max_panels)
    }
}

const fn validate_cap(
    resource: &'static str,
    requested: usize,
    limit: usize,
) -> Result<(), SimError> {
    if requested > limit {
        Err(SimError::BudgetExceeded {
            resource,
            requested,
            limit,
        })
    } else {
        Ok(())
    }
}
