//! Pure-integer monotonic migration schema stepping, reversible rollback to prior
//! schema version on failure, and exact rehearsal row-count conservation.
//!
//! Zero floats, zero unordered maps, zero wall-clock calls, zero randomness,
//! `wasm32`-clean, and strictly ASCII.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Minimum allowed migration schema version.
pub const MIN_SCHEMA_VERSION: u32 = 1;
/// Hard ceiling on migration schema version numbers.
pub const MAX_SCHEMA_VERSION: u32 = 1_000;
/// Maximum bounded row count permitted in a single rehearsal step.
pub const MAX_REHEARSAL_ROWS: u64 = 10_000_000;
/// Number of unconditional Kani proof harnesses in this module.
pub const MIGRATION_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Lifecycle phase of a bounded schema migration rehearsal step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MigrationPhase {
    /// Ready to begin a strictly monotonic step.
    Idle,
    /// Step started; awaiting commit or rollback.
    Applying,
    /// Step committed with conserved row accounting.
    Committed,
    /// Step failed and rolled back to the prior schema version.
    RolledBack,
}

/// Errors emitted by fail-closed migration stepping and rollback guards.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum MigrationBoundsError {
    /// Schema version fell outside `MIN_SCHEMA_VERSION..=MAX_SCHEMA_VERSION`.
    #[error("schema version {version} out of bounds [{MIN_SCHEMA_VERSION}, {MAX_SCHEMA_VERSION}]")]
    SchemaVersionOutOfBounds {
        /// Invalid schema version.
        version: u32,
    },
    /// Migration step was not strictly monotonic.
    #[error(
        "non-monotonic schema step {from_version} -> {to_version}; expected {from_version} < target <= {MAX_SCHEMA_VERSION}"
    )]
    InvalidSchemaStep {
        /// Prior schema version.
        from_version: u32,
        /// Target schema version.
        to_version: u32,
    },
    /// Requested operation is invalid for the current migration phase.
    #[error("invalid migration phase transition from {phase:?}")]
    InvalidPhaseTransition {
        /// Current lifecycle phase.
        phase: MigrationPhase,
    },
    /// Rollback requested when no prior version snapshot exists.
    #[error("no prior schema version recorded for rollback")]
    NoPriorVersionToRollback,
    /// Rehearsal row count exceeded `MAX_REHEARSAL_ROWS`.
    #[error("rehearsal row count {total} exceeds ceiling {cap}")]
    RowCountExceedsCap {
        /// Requested total row count.
        total: u64,
        /// Configured ceiling.
        cap: u64,
    },
    /// `migrated + skipped` overflowed or did not equal `total`.
    #[error("row conservation mismatch: migrated {migrated} + skipped {skipped} != total {total}")]
    RowCountConservationMismatch {
        /// Migrated row count.
        migrated: u64,
        /// Skipped row count.
        skipped: u64,
        /// Expected total row count.
        total: u64,
    },
}

/// Checks strictly monotonic schema stepping inside `MIN_SCHEMA_VERSION..=MAX_SCHEMA_VERSION`.
#[must_use]
pub const fn is_strictly_monotonic_schema_step_pure(from_version: u32, to_version: u32) -> bool {
    from_version >= MIN_SCHEMA_VERSION
        && to_version > from_version
        && to_version <= MAX_SCHEMA_VERSION
}

/// Checks exact, overflow-free row conservation `migrated + skipped == total <= MAX_REHEARSAL_ROWS`.
#[must_use]
pub const fn check_row_conservation_pure(migrated: u64, skipped: u64, total: u64) -> bool {
    if total > MAX_REHEARSAL_ROWS {
        return false;
    }
    match migrated.checked_add(skipped) {
        Some(sum) => sum == total,
        None => false,
    }
}

/// Applies a validated monotonic migration step or rolls back cleanly to `prior_version`.
///
/// Returns `(resulting_version, committed)`.
#[must_use]
pub const fn apply_or_rollback_version_pure(
    prior_version: u32,
    target_version: u32,
    succeeded: bool,
) -> (u32, bool) {
    if !is_strictly_monotonic_schema_step_pure(prior_version, target_version) {
        return (prior_version, false);
    }
    if succeeded {
        (target_version, true)
    } else {
        (prior_version, false)
    }
}

/// Stateful rehearsal step tracker with exact row conservation and reversible rollback.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationStepState {
    current_version: u32,
    target_version: Option<u32>,
    prior_version: Option<u32>,
    phase: MigrationPhase,
    migrated_rows: u64,
    skipped_rows: u64,
    total_rows: u64,
}

impl MigrationStepState {
    /// Initializes a rehearsal state at `initial_version`.
    ///
    /// # Errors
    /// Returns [`MigrationBoundsError::SchemaVersionOutOfBounds`] when outside `1..=MAX_SCHEMA_VERSION`.
    pub const fn new(initial_version: u32) -> Result<Self, MigrationBoundsError> {
        if initial_version < MIN_SCHEMA_VERSION || initial_version > MAX_SCHEMA_VERSION {
            return Err(MigrationBoundsError::SchemaVersionOutOfBounds {
                version: initial_version,
            });
        }
        Ok(Self {
            current_version: initial_version,
            target_version: None,
            prior_version: None,
            phase: MigrationPhase::Idle,
            migrated_rows: 0,
            skipped_rows: 0,
            total_rows: 0,
        })
    }

    /// Currently active schema version.
    #[must_use]
    pub const fn current_version(self) -> u32 {
        self.current_version
    }

    /// Prior schema version captured before the active/last step.
    #[must_use]
    pub const fn prior_version(self) -> Option<u32> {
        self.prior_version
    }

    /// Current migration lifecycle phase.
    #[must_use]
    pub const fn phase(self) -> MigrationPhase {
        self.phase
    }

    /// Migrated row count recorded for the active/last step.
    #[must_use]
    pub const fn migrated_rows(self) -> u64 {
        self.migrated_rows
    }

    /// Skipped row count recorded for the active/last step.
    #[must_use]
    pub const fn skipped_rows(self) -> u64 {
        self.skipped_rows
    }

    /// Expected total row count for the active/last step.
    #[must_use]
    pub const fn total_rows(self) -> u64 {
        self.total_rows
    }

    /// Checks `migrated_rows + skipped_rows == total_rows <= MAX_REHEARSAL_ROWS`.
    #[must_use]
    pub const fn is_rows_conserved(self) -> bool {
        check_row_conservation_pure(self.migrated_rows, self.skipped_rows, self.total_rows)
    }

    /// Starts a strictly monotonic migration step with a bounded row total.
    ///
    /// # Errors
    /// Fails closed if already `Applying`, `target_version` is non-monotonic,
    /// or `total_rows > MAX_REHEARSAL_ROWS`.
    pub fn begin_step(
        &mut self,
        target_version: u32,
        total_rows: u64,
    ) -> Result<(), MigrationBoundsError> {
        if self.phase == MigrationPhase::Applying {
            return Err(MigrationBoundsError::InvalidPhaseTransition { phase: self.phase });
        }
        if !is_strictly_monotonic_schema_step_pure(self.current_version, target_version) {
            return Err(MigrationBoundsError::InvalidSchemaStep {
                from_version: self.current_version,
                to_version: target_version,
            });
        }
        if total_rows > MAX_REHEARSAL_ROWS {
            return Err(MigrationBoundsError::RowCountExceedsCap {
                total: total_rows,
                cap: MAX_REHEARSAL_ROWS,
            });
        }
        self.prior_version = Some(self.current_version);
        self.target_version = Some(target_version);
        self.total_rows = total_rows;
        self.migrated_rows = 0;
        self.skipped_rows = 0;
        self.phase = MigrationPhase::Applying;
        Ok(())
    }

    /// Commits the active step after verifying exact `migrated + skipped == total`.
    ///
    /// # Errors
    /// Fails closed if not `Applying` or if row counts violate conservation.
    pub fn commit_step(
        &mut self,
        migrated_rows: u64,
        skipped_rows: u64,
    ) -> Result<u32, MigrationBoundsError> {
        if self.phase != MigrationPhase::Applying {
            return Err(MigrationBoundsError::InvalidPhaseTransition { phase: self.phase });
        }
        let Some(target) = self.target_version else {
            return Err(MigrationBoundsError::InvalidPhaseTransition { phase: self.phase });
        };
        if !check_row_conservation_pure(migrated_rows, skipped_rows, self.total_rows) {
            return Err(MigrationBoundsError::RowCountConservationMismatch {
                migrated: migrated_rows,
                skipped: skipped_rows,
                total: self.total_rows,
            });
        }
        let (next_version, committed) =
            apply_or_rollback_version_pure(self.current_version, target, true);
        if !committed {
            return Err(MigrationBoundsError::InvalidSchemaStep {
                from_version: self.current_version,
                to_version: target,
            });
        }
        self.current_version = next_version;
        self.target_version = None;
        self.migrated_rows = migrated_rows;
        self.skipped_rows = skipped_rows;
        self.phase = MigrationPhase::Committed;
        Ok(self.current_version)
    }

    /// Rolls back an in-flight step cleanly to `prior_version`.
    ///
    /// # Errors
    /// Fails closed if not `Applying` or no prior version snapshot is present.
    pub fn rollback_step(&mut self) -> Result<u32, MigrationBoundsError> {
        if self.phase != MigrationPhase::Applying {
            return Err(MigrationBoundsError::InvalidPhaseTransition { phase: self.phase });
        }
        let Some(prior) = self.prior_version else {
            return Err(MigrationBoundsError::NoPriorVersionToRollback);
        };
        if !(MIN_SCHEMA_VERSION..=MAX_SCHEMA_VERSION).contains(&prior) {
            return Err(MigrationBoundsError::SchemaVersionOutOfBounds { version: prior });
        }
        let target = self.target_version.unwrap_or(prior);
        let (restored, _) = apply_or_rollback_version_pure(prior, target, false);
        self.current_version = restored;
        self.target_version = None;
        self.migrated_rows = 0;
        self.skipped_rows = 0;
        self.total_rows = 0;
        self.phase = MigrationPhase::RolledBack;
        Ok(self.current_version)
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_migration_monotonic_step_and_rollback_exact() {
        let prior: u32 = kani::any();
        let target: u32 = kani::any();
        let succeeded: bool = kani::any();

        let (result, committed) = apply_or_rollback_version_pure(prior, target, succeeded);
        if committed {
            assert!(succeeded);
            assert!(is_strictly_monotonic_schema_step_pure(prior, target));
            assert!(result == target);
            assert!(result > prior);
            assert!(result <= MAX_SCHEMA_VERSION);
        } else {
            assert!(result == prior);
        }
    }

    #[kani::proof]
    fn kani_rehearsal_row_count_conservation_exact() {
        let migrated: u64 = kani::any();
        let skipped: u64 = kani::any();
        let total: u64 = kani::any();

        let ok = check_row_conservation_pure(migrated, skipped, total);
        let math_sum = (migrated as u128) + (skipped as u128);
        assert!(ok == (total <= MAX_REHEARSAL_ROWS && math_sum == (total as u128)));
    }
}
