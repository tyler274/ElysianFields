#![forbid(unsafe_code)]

use ef_commander_deck_harvester::{
    CandidateKind, HarvesterAccounting, HarvesterBoundsError, HarvesterDisposition,
    HarvesterStepState, MAX_HARVESTER_BATCH_QUOTA, MAX_RATE_BUCKET_CAPACITY,
    MIN_HARVESTER_BATCH_QUOTA, clamp_batch_quota_pure, clamp_bucket_capacity_pure,
    parse_moxfield_deck_json, refill_step_pure, run_deck_harvester_showcase,
    try_step_harvester_pure,
};

#[test]
fn g144_harvester_quota_bucket_conservation_and_overflow_guards() {
    assert_eq!(clamp_batch_quota_pure(0), MIN_HARVESTER_BATCH_QUOTA);
    assert_eq!(clamp_batch_quota_pure(u32::MAX), MAX_HARVESTER_BATCH_QUOTA);
    assert_eq!(clamp_bucket_capacity_pure(0), 1);
    assert_eq!(
        clamp_bucket_capacity_pure(u32::MAX),
        MAX_RATE_BUCKET_CAPACITY
    );

    let (next_avail, added) = refill_step_pure(10, 8, 99);
    assert_eq!(next_avail, 10);
    assert_eq!(added, 2);

    let mut state = HarvesterStepState {
        quota: 2,
        bucket_capacity: 1,
        bucket_available: 1,
        accounting: HarvesterAccounting::default(),
    };
    let (s1, d1) = try_step_harvester_pure(state, CandidateKind::UniqueKey).expect("step 1");
    assert_eq!(d1, HarvesterDisposition::Accepted);
    let (s2, d2) = try_step_harvester_pure(s1, CandidateKind::UniqueKey).expect("step 2");
    assert_eq!(d2, HarvesterDisposition::RejectedRateLimit);
    let (s3, d3) = try_step_harvester_pure(s2, CandidateKind::DuplicateKey).expect("step 3");
    assert_eq!(d3, HarvesterDisposition::Duplicate);
    let (s4, d4) = try_step_harvester_pure(s3, CandidateKind::InvalidKey).expect("step 4");
    assert_eq!(d4, HarvesterDisposition::RejectedInvalidKey);
    assert!(s4.accounting.is_conserved(4));

    state.accounting.duplicate = u32::MAX;
    assert_eq!(
        try_step_harvester_pure(state, CandidateKind::DuplicateKey),
        Err(HarvesterBoundsError::CounterOverflow)
    );
}

#[test]
fn g144_harvester_oversized_payload_rejected_and_showcase_deterministic() {
    let oversized = " ".repeat(16 * 1024 * 1024 + 1);
    assert!(parse_moxfield_deck_json(&oversized).is_err());

    let r1 = run_deck_harvester_showcase().expect("showcase 1");
    let r2 = run_deck_harvester_showcase().expect("showcase 2");
    assert_eq!(r1, r2);
}
