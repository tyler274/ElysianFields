use ef_commander_deck_harvester::{
    HARVESTER_BOUNDS_KANI_HARNESS_COUNT, HarvestSource, HarvesterBatchGuard, HarvesterBoundsError,
    HarvesterDisposition, HarvesterStepState, MAX_HARVESTER_BATCH_QUOTA, MAX_RATE_BUCKET_CAPACITY,
    MIN_HARVESTER_BATCH_QUOTA, RateLimitBucket, canonical_deck_key, clamp_batch_quota_pure,
    clamp_bucket_capacity_pure, try_step_harvester_pure,
};

#[test]
fn quota_and_bucket_clamps_and_conservation() {
    assert_eq!(clamp_batch_quota_pure(0), MIN_HARVESTER_BATCH_QUOTA);
    assert_eq!(clamp_batch_quota_pure(u32::MAX), MAX_HARVESTER_BATCH_QUOTA);
    assert_eq!(clamp_bucket_capacity_pure(0), 1);
    assert_eq!(
        clamp_bucket_capacity_pure(u32::MAX),
        MAX_RATE_BUCKET_CAPACITY
    );
    assert_eq!(HARVESTER_BOUNDS_KANI_HARNESS_COUNT, 2);

    let mut bucket = RateLimitBucket::new(3, 5);
    assert_eq!(bucket.capacity(), 3);
    assert_eq!(bucket.available(), 3);
    assert!(bucket.try_consume());
    assert!(bucket.try_consume());
    assert_eq!(bucket.available(), 1);
    assert_eq!(bucket.refill(10), 2);
    assert_eq!(bucket.available(), 3);
}

#[test]
fn batch_guard_dedups_rate_limits_and_conserves_accounting() {
    let mut guard = HarvesterBatchGuard::new(2, RateLimitBucket::new(2, 1));
    assert_eq!(
        canonical_deck_key(HarvestSource::Moxfield, "  Deck_ABC "),
        Some("moxfield:deck_abc".to_owned())
    );
    assert_eq!(canonical_deck_key(HarvestSource::Moxfield, "   "), None);
    assert_eq!(
        canonical_deck_key(HarvestSource::Archidekt, "bad:key"),
        None
    );

    let outcomes = [
        guard.ingest(HarvestSource::Moxfield, "deck-1"),
        guard.ingest(HarvestSource::Moxfield, "DECK-1"),
        guard.ingest(HarvestSource::Archidekt, "deck-2"),
        guard.ingest(HarvestSource::Edhrec, ""),
    ];
    assert_eq!(
        outcomes,
        [
            Ok(HarvesterDisposition::Accepted),
            Ok(HarvesterDisposition::Duplicate),
            Ok(HarvesterDisposition::RejectedRateLimit),
            Ok(HarvesterDisposition::RejectedInvalidKey),
        ]
    );
    assert_eq!(guard.refill(5), 2);
    assert_eq!(
        guard.ingest(HarvestSource::Archidekt, "deck-2"),
        Ok(HarvesterDisposition::Accepted)
    );
    assert_eq!(
        guard.ingest(HarvestSource::Edhrec, "deck-3"),
        Ok(HarvesterDisposition::RejectedQuota)
    );

    let acct = guard.accounting();
    assert_eq!(acct.accepted, 2);
    assert_eq!(acct.duplicate, 1);
    assert_eq!(acct.rejected_rate_limit, 1);
    assert_eq!(acct.rejected_invalid_key, 1);
    assert_eq!(acct.rejected_quota, 1);
    assert_eq!(acct.total_rejected(), 3);
    assert!(acct.is_conserved(6));
    assert_eq!(guard.seen_count(), 2);
}

#[test]
fn overflow_fails_closed() {
    let state = HarvesterStepState {
        quota: 4,
        bucket_capacity: 4,
        bucket_available: 4,
        accounting: ef_commander_deck_harvester::HarvesterAccounting {
            accepted: 0,
            duplicate: u32::MAX,
            rejected_quota: 0,
            rejected_rate_limit: 0,
            rejected_invalid_key: 0,
        },
    };
    assert_eq!(
        try_step_harvester_pure(
            state,
            ef_commander_deck_harvester::CandidateKind::DuplicateKey
        ),
        Err(HarvesterBoundsError::CounterOverflow)
    );
}
