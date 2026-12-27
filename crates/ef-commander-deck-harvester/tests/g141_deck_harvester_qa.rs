#![forbid(unsafe_code)]
//! Wave G141.62 QA suite for `ef-commander-deck-harvester`.
//!
//! Covers:
//! - Harvester quota clamping, token-bucket conservation, and counter overflow guards
//! - Canonical deck-key hygiene (rejects traversal, colons, backslashes, whitespace, non-ASCII)
//! - Duplicate deck rejection and exact accounting conservation
//! - Deterministic `run_deck_harvester_showcase` and malformed JSON rejection

use ef_commander_deck_harvester::{
    CandidateKind, HarvestSource, HarvesterAccounting, HarvesterBatchGuard, HarvesterBoundsError,
    HarvesterDisposition, HarvesterError, HarvesterStepState, MAX_HARVESTER_BATCH_QUOTA,
    MAX_RATE_BUCKET_CAPACITY, MIN_HARVESTER_BATCH_QUOTA, RateLimitBucket, canonical_deck_key,
    clamp_batch_quota_pure, clamp_bucket_capacity_pure, parse_archidekt_deck_json,
    parse_edhrec_average_deck_json, parse_moxfield_deck_json, parse_spellbook_variants_json,
    run_deck_harvester_showcase, try_step_harvester_pure,
};

#[test]
fn harvester_batch_guard_dedup_quota_rate_limit_and_key_hygiene_hold() {
    assert_eq!(clamp_batch_quota_pure(0), MIN_HARVESTER_BATCH_QUOTA);
    assert_eq!(clamp_batch_quota_pure(u32::MAX), MAX_HARVESTER_BATCH_QUOTA);
    assert_eq!(clamp_bucket_capacity_pure(0), 1);
    assert_eq!(
        clamp_bucket_capacity_pure(u32::MAX),
        MAX_RATE_BUCKET_CAPACITY
    );

    // Key hygiene rejects empty, traversal, colon, backslash, whitespace, and non-ASCII.
    for bad in [
        "",
        "   ",
        "../secret",
        "a..b",
        "https://evil.example/deck",
        "foo\\bar",
        "two words",
        "caf\u{00e9}",
    ] {
        assert_eq!(
            canonical_deck_key(HarvestSource::Moxfield, bad),
            None,
            "should reject {bad:?}"
        );
    }
    assert_eq!(
        canonical_deck_key(HarvestSource::Moxfield, "  Deck_42  "),
        Some("moxfield:deck_42".to_owned())
    );

    let mut guard = HarvesterBatchGuard::new(2, RateLimitBucket::new(1, 1));
    assert_eq!(
        guard.ingest(HarvestSource::Moxfield, "deck-1"),
        Ok(HarvesterDisposition::Accepted)
    );
    assert_eq!(
        guard.ingest(HarvestSource::Moxfield, "DECK-1"),
        Ok(HarvesterDisposition::Duplicate)
    );
    assert_eq!(
        guard.ingest(HarvestSource::Moxfield, "bad:key"),
        Ok(HarvesterDisposition::RejectedInvalidKey)
    );
    assert_eq!(
        guard.ingest(HarvestSource::Moxfield, "deck-2"),
        Ok(HarvesterDisposition::RejectedRateLimit)
    );
    assert_eq!(guard.refill(5), 1); // capped to bucket capacity 1
    assert_eq!(
        guard.ingest(HarvestSource::Moxfield, "deck-2"),
        Ok(HarvesterDisposition::Accepted)
    );
    assert_eq!(guard.refill(1), 1);
    assert_eq!(
        guard.ingest(HarvestSource::Moxfield, "deck-3"),
        Ok(HarvesterDisposition::RejectedQuota)
    );

    let acct = guard.accounting();
    assert_eq!(acct.accepted, 2);
    assert_eq!(acct.duplicate, 1);
    assert_eq!(acct.rejected_invalid_key, 1);
    assert_eq!(acct.rejected_rate_limit, 1);
    assert_eq!(acct.rejected_quota, 1);
    assert!(acct.is_conserved(6));
    assert_eq!(guard.seen_count(), 2);

    // Counter overflow fails closed at u32::MAX.
    let overflow_state = HarvesterStepState {
        quota: 10,
        bucket_capacity: 10,
        bucket_available: 10,
        accounting: HarvesterAccounting {
            accepted: 10,
            rejected_quota: u32::MAX,
            ..HarvesterAccounting::default()
        },
    };
    assert_eq!(
        try_step_harvester_pure(overflow_state, CandidateKind::UniqueKey),
        Err(HarvesterBoundsError::CounterOverflow)
    );
}

#[test]
fn malformed_json_fails_closed_and_showcase_is_deterministic() {
    assert!(matches!(
        parse_moxfield_deck_json("{bad json"),
        Err(HarvesterError::Json {
            source_site: "moxfield",
            ..
        })
    ));
    assert!(matches!(
        parse_archidekt_deck_json(""),
        Err(HarvesterError::Json {
            source_site: "archidekt",
            ..
        })
    ));
    assert!(matches!(
        parse_edhrec_average_deck_json("[]"),
        Err(HarvesterError::MalformedPayload {
            source_site: "edhrec",
            ..
        })
    ));
    assert!(matches!(
        parse_spellbook_variants_json("{}"),
        Err(HarvesterError::MalformedPayload {
            source_site: "commander_spellbook",
            ..
        })
    ));

    let run_a = run_deck_harvester_showcase().expect("showcase a");
    let run_b = run_deck_harvester_showcase().expect("showcase b");
    assert_eq!(run_a, run_b);

    let json = serde_json::to_string(&run_a).expect("serialize showcase");
    assert!(json.is_ascii());
}
