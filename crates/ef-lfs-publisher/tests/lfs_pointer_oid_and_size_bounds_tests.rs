use ef_lfs_publisher::{
    HARD_MAX_LFS_OBJECT_BYTES, LFS_OID_HEX_LEN, LfsBatchByteLedger, LfsPointerBoundError,
    MIN_LFS_OBJECT_SIZE_BYTES, checked_accumulate_lfs_batch_bytes_pure,
    clamp_lfs_object_size_ceiling_pure, validate_lfs_object_size_pure, validate_lfs_oid_hex_pure,
};

fn valid_oid(ch: char) -> String {
    std::iter::repeat_n(ch, LFS_OID_HEX_LEN).collect()
}

#[test]
fn lfs_oid_validation_rejects_bad_length_uppercase_and_non_hex() {
    let ok = valid_oid('a');
    assert_eq!(validate_lfs_oid_hex_pure(&ok), Ok(ok.as_str()));

    assert_eq!(
        validate_lfs_oid_hex_pure("abc123"),
        Err(LfsPointerBoundError::InvalidOidLength { actual_len: 6 })
    );
    assert_eq!(
        validate_lfs_oid_hex_pure(&valid_oid('A')),
        Err(LfsPointerBoundError::InvalidOidCharacter {
            index: 0,
            byte: b'A',
        })
    );
    let mut non_hex = valid_oid('0');
    non_hex.replace_range(63..64, "z");
    assert_eq!(
        validate_lfs_oid_hex_pure(&non_hex),
        Err(LfsPointerBoundError::InvalidOidCharacter {
            index: 63,
            byte: b'z',
        })
    );
}

#[test]
fn lfs_object_size_ceiling_clamping_and_validation() {
    assert_eq!(
        clamp_lfs_object_size_ceiling_pure(0),
        MIN_LFS_OBJECT_SIZE_BYTES
    );
    assert_eq!(
        clamp_lfs_object_size_ceiling_pure(u64::MAX),
        HARD_MAX_LFS_OBJECT_BYTES
    );

    assert_eq!(validate_lfs_object_size_pure(1_024, 2_048), Ok(1_024));
    assert_eq!(
        validate_lfs_object_size_pure(0, 2_048),
        Err(LfsPointerBoundError::ObjectSizeOutOfBounds {
            size_bytes: 0,
            max_bytes: 2_048,
        })
    );
    assert_eq!(
        validate_lfs_object_size_pure(2_049, 2_048),
        Err(LfsPointerBoundError::ObjectSizeOutOfBounds {
            size_bytes: 2_049,
            max_bytes: 2_048,
        })
    );
}

#[test]
fn lfs_batch_byte_ledger_prevents_overflow_and_preserves_state_on_error() {
    assert_eq!(
        checked_accumulate_lfs_batch_bytes_pure(100, 50, 200),
        Some(150)
    );
    assert_eq!(checked_accumulate_lfs_batch_bytes_pure(100, 101, 200), None);
    assert_eq!(
        checked_accumulate_lfs_batch_bytes_pure(u64::MAX - 5, 6, u64::MAX),
        None
    );

    let mut ledger = LfsBatchByteLedger::new(1_000);
    assert_eq!(ledger.record_object(&valid_oid('1'), 600, 1_000), Ok(600));
    assert_eq!(ledger.object_count, 1);
    assert_eq!(
        ledger.record_object(&valid_oid('2'), 500, 1_000),
        Err(LfsPointerBoundError::BatchByteBudgetExceeded {
            accumulated: 600,
            object_bytes: 500,
            max_batch_bytes: 1_000,
        })
    );
    // Failed record must not mutate counters.
    assert_eq!(ledger.object_count, 1);
    assert_eq!(ledger.total_bytes, 600);
}
