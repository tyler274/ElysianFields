use ef_migration_rehearsal::{
    MAX_REHEARSAL_ROWS, MAX_SCHEMA_VERSION, MigrationBoundsError, MigrationPhase,
    MigrationStepState, apply_or_rollback_version_pure, check_row_conservation_pure,
};

#[test]
fn monotonic_migration_step_commit_and_row_conservation() {
    assert_eq!(
        MigrationStepState::new(0),
        Err(MigrationBoundsError::SchemaVersionOutOfBounds { version: 0 })
    );
    assert_eq!(
        MigrationStepState::new(MAX_SCHEMA_VERSION + 1),
        Err(MigrationBoundsError::SchemaVersionOutOfBounds {
            version: MAX_SCHEMA_VERSION + 1,
        })
    );

    let mut state = MigrationStepState::new(1).expect("valid v1");
    assert_eq!(state.phase(), MigrationPhase::Idle);

    // Reject downgrade or equal-version step fail-closed.
    assert_eq!(
        state.begin_step(1, 100),
        Err(MigrationBoundsError::InvalidSchemaStep {
            from_version: 1,
            to_version: 1,
        })
    );
    assert_eq!(
        state.begin_step(2, MAX_REHEARSAL_ROWS + 1),
        Err(MigrationBoundsError::RowCountExceedsCap {
            total: MAX_REHEARSAL_ROWS + 1,
            cap: MAX_REHEARSAL_ROWS,
        })
    );

    state.begin_step(2, 468).expect("begin 1->2");
    assert_eq!(state.phase(), MigrationPhase::Applying);

    // Row mismatch fails closed without committing.
    assert_eq!(
        state.commit_step(400, 60),
        Err(MigrationBoundsError::RowCountConservationMismatch {
            migrated: 400,
            skipped: 60,
            total: 468,
        })
    );
    assert_eq!(state.current_version(), 1);

    assert_eq!(state.commit_step(460, 8), Ok(2));
    assert_eq!(state.phase(), MigrationPhase::Committed);
    assert!(state.is_rows_conserved());
    assert_eq!(state.prior_version(), Some(1));
}

#[test]
fn rollback_restores_prior_version_and_guards_overflow() {
    assert_eq!(apply_or_rollback_version_pure(3, 4, true), (4, true));
    assert_eq!(apply_or_rollback_version_pure(3, 4, false), (3, false));
    assert_eq!(apply_or_rollback_version_pure(4, 3, true), (4, false));
    assert!(!check_row_conservation_pure(u64::MAX, 1, 0));

    let mut state = MigrationStepState::new(5).expect("valid v5");
    assert_eq!(
        state.rollback_step(),
        Err(MigrationBoundsError::InvalidPhaseTransition {
            phase: MigrationPhase::Idle,
        })
    );

    state.begin_step(6, 500).expect("begin 5->6");
    assert_eq!(state.rollback_step(), Ok(5));
    assert_eq!(state.current_version(), 5);
    assert_eq!(state.phase(), MigrationPhase::RolledBack);
    assert_eq!(state.total_rows(), 0);
    assert!(state.is_rows_conserved());
}
