//! G146 Batch B E2E coverage for `ef-migration-rehearsal`: monotonic schema
//! stepping, rollback safety, and exact row-count conservation.

#![forbid(unsafe_code)]

use ef_migration_rehearsal::{
    MAX_REHEARSAL_ROWS, MAX_SCHEMA_VERSION, apply_or_rollback_version_pure,
    check_row_conservation_pure, is_strictly_monotonic_schema_step_pure,
};

#[test]
fn migration_rehearsal_stepping_rollback_and_conservation_hold() {
    assert!(is_strictly_monotonic_schema_step_pure(1, 2));
    assert!(!is_strictly_monotonic_schema_step_pure(2, 2));
    assert!(!is_strictly_monotonic_schema_step_pure(
        MAX_SCHEMA_VERSION,
        MAX_SCHEMA_VERSION + 1
    ));
    assert_eq!(apply_or_rollback_version_pure(1, 2, false), (1, false));
    assert_eq!(apply_or_rollback_version_pure(1, 2, true), (2, true));
    assert_eq!(
        apply_or_rollback_version_pure(MAX_SCHEMA_VERSION, MAX_SCHEMA_VERSION + 1, true),
        (MAX_SCHEMA_VERSION, false)
    );
    assert!(check_row_conservation_pure(60, 40, 100));
    assert!(!check_row_conservation_pure(
        u64::MAX,
        1,
        MAX_REHEARSAL_ROWS
    ));
    assert!(!check_row_conservation_pure(60, 41, 100));
}
