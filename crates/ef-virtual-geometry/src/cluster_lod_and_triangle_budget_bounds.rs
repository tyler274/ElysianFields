//! Pure-integer monotonic LOD level clamping, cluster index bounds, and
//! triangle-budget clamping for virtual geometry meshlet cuts.
//!
//! Zero floats, zero unordered maps, zero wall-clock calls, zero randomness,
//! `wasm32`-clean, and strictly ASCII.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::dag::{MAX_CLUSTER_TRIS, MAX_DAG_LEVELS, MIN_CLUSTER_TRIS};

/// Maximum valid zero-based LOD level derived from `MAX_DAG_LEVELS`.
pub const MAX_LOD_LEVEL: u8 = (MAX_DAG_LEVELS as u8) - 1;
/// Hard ceiling on indexed cluster count.
pub const MAX_CLUSTERS_CAP: u32 = 1_048_576;
/// Default per-frame triangle budget.
pub const DEFAULT_TRIANGLE_BUDGET: u64 = 500_000;
/// Hard ceiling on per-frame triangle budget.
pub const MAX_TRIANGLE_BUDGET: u64 = 50_000_000;
/// Minimum canonical triangles per cluster re-exported for integer checks.
pub const CANONICAL_MIN_CLUSTER_TRIS: u32 = MIN_CLUSTER_TRIS as u32;
/// Maximum canonical triangles per cluster re-exported for integer checks.
pub const CANONICAL_MAX_CLUSTER_TRIS: u32 = MAX_CLUSTER_TRIS as u32;
/// Number of unconditional Kani proof harnesses in this module.
pub const VIRTUAL_GEOM_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Errors emitted by fail-closed LOD, cluster, and triangle-budget validators.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum VirtualGeomBoundsError {
    /// LOD level exceeded `MAX_LOD_LEVEL`.
    #[error("LOD level {level} exceeds maximum {max_level}")]
    LodLevelOutOfRange {
        /// Provided LOD level.
        level: u8,
        /// Configured ceiling.
        max_level: u8,
    },
    /// Child cluster level exceeded parent cluster level.
    #[error("non-monotonic LOD transition: child {child_level} > parent {parent_level}")]
    LodRegression {
        /// Parent LOD level.
        parent_level: u8,
        /// Child LOD level.
        child_level: u8,
    },
    /// Cluster pool has zero clusters.
    #[error("cluster pool is empty")]
    EmptyClusterPool,
    /// Cluster index fell outside `0..cluster_count`.
    #[error("cluster index {index} out of bounds for {cluster_count} clusters")]
    ClusterIndexOutOfBounds {
        /// Requested cluster index.
        index: u32,
        /// Available cluster count.
        cluster_count: u32,
    },
    /// Drawing a cluster would exceed the remaining triangle budget.
    #[error("triangle budget exceeded: drawn {drawn} > budget {budget}")]
    TriangleBudgetExceeded {
        /// Triangles requested/drawn.
        drawn: u64,
        /// Configured budget ceiling.
        budget: u64,
    },
}

/// Clamps any raw LOD level into `0..=MAX_LOD_LEVEL`.
#[must_use]
pub const fn clamp_lod_level_pure(level: u8) -> u8 {
    if level > MAX_LOD_LEVEL {
        MAX_LOD_LEVEL
    } else {
        level
    }
}

/// Checks monotonic DAG refinement (`child_level <= parent_level <= MAX_LOD_LEVEL`).
#[must_use]
pub const fn is_lod_transition_monotonic_pure(parent_level: u8, child_level: u8) -> bool {
    child_level <= parent_level && parent_level <= MAX_LOD_LEVEL
}

/// Clamps a cluster index into `0..cluster_count`, returning `None` for empty pools.
#[must_use]
pub const fn clamp_cluster_index_pure(index: u32, cluster_count: u32) -> Option<u32> {
    if cluster_count == 0 {
        return None;
    }
    let last = cluster_count - 1;
    if index > last {
        Some(last)
    } else {
        Some(index)
    }
}

/// Checks whether `index` is strictly inside `0..cluster_count`.
#[must_use]
pub const fn validate_cluster_index_pure(index: u32, cluster_count: u32) -> bool {
    cluster_count > 0 && index < cluster_count
}

/// Checked cluster index validator returning typed errors fail-closed.
///
/// # Errors
/// Fails closed on empty cluster pool or out-of-range index.
pub const fn validate_cluster_index(
    index: u32,
    cluster_count: u32,
) -> Result<u32, VirtualGeomBoundsError> {
    if cluster_count == 0 {
        return Err(VirtualGeomBoundsError::EmptyClusterPool);
    }
    if index >= cluster_count {
        return Err(VirtualGeomBoundsError::ClusterIndexOutOfBounds {
            index,
            cluster_count,
        });
    }
    Ok(index)
}

/// Computes overflow-safe total triangles for `cluster_count * tris_per_cluster`.
#[must_use]
pub const fn checked_cluster_tris_pure(cluster_count: u32, tris_per_cluster: u32) -> Option<u64> {
    (cluster_count as u64).checked_mul(tris_per_cluster as u64)
}

/// Pure whole-cluster triangle budget allocation preserving `new_drawn <= budget`.
///
/// Returns `(new_drawn, granted, admitted)`.
#[must_use]
pub const fn allocate_triangles_bounded_pure(
    drawn: u64,
    budget: u64,
    cluster_tris: u64,
) -> (u64, u64, bool) {
    let eff_drawn = if drawn < budget { drawn } else { budget };
    let headroom = budget - eff_drawn;
    if cluster_tris <= headroom {
        (eff_drawn + cluster_tris, cluster_tris, true)
    } else {
        (eff_drawn, 0, false)
    }
}

/// Per-frame bounded triangle budget accumulator for cluster cut selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriangleBudgetState {
    budget: u64,
    drawn: u64,
    accepted_clusters: u64,
    culled_clusters: u64,
}

impl TriangleBudgetState {
    /// Creates a frame budget tracker clamped to `0..=MAX_TRIANGLE_BUDGET`.
    #[must_use]
    pub const fn new(raw_budget: u64) -> Self {
        let budget = if raw_budget > MAX_TRIANGLE_BUDGET {
            MAX_TRIANGLE_BUDGET
        } else {
            raw_budget
        };
        Self {
            budget,
            drawn: 0,
            accepted_clusters: 0,
            culled_clusters: 0,
        }
    }

    /// Configured triangle ceiling.
    #[must_use]
    pub const fn budget(self) -> u64 {
        self.budget
    }

    /// Triangles committed so far in the frame.
    #[must_use]
    pub const fn drawn(self) -> u64 {
        self.drawn
    }

    /// Accepted cluster count.
    #[must_use]
    pub const fn accepted_clusters(self) -> u64 {
        self.accepted_clusters
    }

    /// Culled cluster count.
    #[must_use]
    pub const fn culled_clusters(self) -> u64 {
        self.culled_clusters
    }

    /// Checks `drawn <= budget`.
    #[must_use]
    pub const fn is_within_budget(self) -> bool {
        self.drawn <= self.budget
    }

    /// Attempts to draw an entire cluster within the remaining triangle budget.
    pub fn try_draw_cluster(&mut self, cluster_tris: u32) -> bool {
        let (next_drawn, _granted, admitted) =
            allocate_triangles_bounded_pure(self.drawn, self.budget, u64::from(cluster_tris));
        self.drawn = next_drawn;
        if admitted {
            self.accepted_clusters = self.accepted_clusters.saturating_add(1);
        } else {
            self.culled_clusters = self.culled_clusters.saturating_add(1);
        }
        admitted
    }

    /// Resets per-frame counters while preserving `budget`.
    pub fn reset_frame(&mut self) {
        self.drawn = 0;
        self.accepted_clusters = 0;
        self.culled_clusters = 0;
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_lod_level_and_cluster_index_bounds() {
        let level: u8 = kani::any();
        assert!(clamp_lod_level_pure(level) <= MAX_LOD_LEVEL);

        let parent_level: u8 = kani::any();
        let child_level: u8 = kani::any();
        assert!(
            is_lod_transition_monotonic_pure(parent_level, child_level)
                == (child_level <= parent_level && parent_level <= MAX_LOD_LEVEL)
        );

        let index: u32 = kani::any();
        let cluster_count: u32 = kani::any();
        match clamp_cluster_index_pure(index, cluster_count) {
            None => assert!(cluster_count == 0),
            Some(clamped) => {
                assert!(clamped < cluster_count);
                assert!(validate_cluster_index_pure(clamped, cluster_count));
            }
        }
    }

    #[kani::proof]
    fn kani_triangle_budget_clamping_never_exceeds_budget() {
        let drawn: u64 = kani::any();
        let budget: u64 = kani::any();
        let cluster_tris: u64 = kani::any();

        let eff_drawn = if drawn < budget { drawn } else { budget };
        let (new_drawn, granted, admitted) =
            allocate_triangles_bounded_pure(drawn, budget, cluster_tris);
        assert!(new_drawn <= budget);
        assert!(granted <= cluster_tris);
        if admitted {
            assert!(granted == cluster_tris);
            assert!(new_drawn == eff_drawn + cluster_tris);
        } else {
            assert!(granted == 0);
            assert!(new_drawn == eff_drawn);
            assert!(cluster_tris > budget - eff_drawn);
        }
    }
}
