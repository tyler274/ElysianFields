//! Typed error definitions for the VRM summon rig, spring-bone, material, and choreography bridge.

use thiserror::Error;

/// Convenience result alias for `ef-vrm-summon-rig-bridge`.
pub type Result<T> = std::result::Result<T, VrmSummonError>;

/// Errors emitted while validating VRM summon bindings, transforms, materials, or timelines.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum VrmSummonError {
    /// Underlying humanoid skeleton validation or FK evaluation failed.
    #[error("rig skeleton error: {0}")]
    RigAnim(String),
    /// Underlying cloth/hair arena or capsule simulation failed.
    #[error("simulation error: {0}")]
    ClothHairSim(String),
    /// Underlying VFX choreography validation failed.
    #[error("choreography timeline error: {0}")]
    Timeline(String),
    /// Required identifier string was empty or whitespace-only.
    #[error("empty identifier for field '{field}'")]
    EmptyIdentifier {
        /// Name of the field that failed validation.
        field: &'static str,
    },
    /// A floating-point value was `NaN` or infinite.
    #[error("non-finite floating-point value in '{field}'")]
    NonFiniteValue {
        /// Name of the field containing the non-finite value.
        field: &'static str,
    },
    /// A numeric parameter fell outside its permitted domain.
    #[error("value out of range for '{field}': {detail}")]
    OutOfRange {
        /// Name of the parameter that violated bounds.
        field: &'static str,
        /// Human-readable description of the violation.
        detail: String,
    },
    /// A spring-bone chain violated structural or bone-anchor invariants.
    #[error("invalid spring-bone chain '{chain}': {reason}")]
    InvalidSpringBoneChain {
        /// Identifier of the offending spring-bone chain.
        chain: String,
        /// Explanation of why the chain failed validation.
        reason: String,
    },
    /// Total spring-bone node count exceeded the arena safety budget.
    #[error("spring-bone node budget exceeded: {actual} > {max}")]
    SpringBoneBudgetExceeded {
        /// Requested total node count.
        actual: usize,
        /// Maximum permitted node count.
        max: usize,
    },
    /// A skip-mode timeline attempted to block turn progression for a non-zero duration.
    #[error("instant tactical skip animation must block for 0 ms, got {actual_ms} ms")]
    SkipAnimationBlocks {
        /// Observed non-zero blocking duration in milliseconds.
        actual_ms: u64,
    },
    /// A material table entry was missing or violated ray-rule/alpha constraints.
    #[error("invalid material entry '{material_id}': {reason}")]
    InvalidMaterial {
        /// Identifier of the offending material entry.
        material_id: String,
        /// Explanation of the constraint violation.
        reason: String,
    },
    /// A choreography plan was malformed or had a mismatched integrity digest.
    #[error("invalid summon choreography plan: {0}")]
    InvalidChoreographyPlan(String),
    /// Integrity digest did not match the recomputed FNV-1a checksum.
    #[error("digest mismatch: expected {expected:#018x}, computed {computed:#018x}")]
    DigestMismatch {
        /// Stored checksum.
        expected: u64,
        /// Recomputed checksum.
        computed: u64,
    },
    /// JSON serialization failed while producing a showcase report.
    #[error("json serialization error: {0}")]
    Serialization(String),
}
