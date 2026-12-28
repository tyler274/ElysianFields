//! Integration tests for pure-integer MTG Arena auto-pass priority decisions
//! and bounded conserving large-game token stack batching.

use ef_mtg_rules::{
    AutoPassVerdict, MAX_DISTINCT_TOKEN_BUCKETS, MAX_TOKENS_PER_BUCKET, MAX_TOTAL_TOKENS,
    TokenScaleError, TokenStackLedger, decide_autopass_priority, destroy_token_count_pure,
    split_token_count_pure,
};

#[test]
fn autopass_passes_only_for_priority_holder_with_zero_legal_actions() {
    assert_eq!(
        decide_autopass_priority(1, 1, true, 0),
        AutoPassVerdict::AutoPass
    );
    assert!(decide_autopass_priority(1, 1, true, 0).should_pass());

    assert_eq!(
        decide_autopass_priority(1, 1, false, 0),
        AutoPassVerdict::HoldDisabled
    );
    assert_eq!(
        decide_autopass_priority(1, 2, true, 0),
        AutoPassVerdict::HoldNotPriorityHolder
    );
    assert_eq!(
        decide_autopass_priority(1, 1, true, 3),
        AutoPassVerdict::HoldHasLegalActions
    );
    assert!(!decide_autopass_priority(1, 2, true, 0).should_pass());
    assert!(!decide_autopass_priority(1, 1, true, 1).should_pass());
}

#[test]
fn token_stack_ledger_batches_thousands_and_conserves_across_split_merge_destroy() {
    let mut ledger = TokenStackLedger::new();
    assert_eq!(ledger.spawn_tokens(1, 25_000), Ok(25_000));
    assert_eq!(ledger.spawn_tokens(1, 15_000), Ok(40_000));
    assert_eq!(ledger.total_tokens(), 40_000);

    // Split 12_500 into bucket 2 -> exact conservation.
    assert!(ledger.split_bucket(1, 2, 12_500).is_ok());
    assert_eq!(ledger.bucket_tokens(1), 27_500);
    assert_eq!(ledger.bucket_tokens(2), 12_500);
    assert_eq!(ledger.total_tokens(), 40_000);

    // Insufficient split fails closed without mutation.
    assert_eq!(
        ledger.split_bucket(2, 3, 20_000),
        Err(TokenScaleError::InsufficientTokens {
            bucket_id: 2,
            available: 12_500,
            requested: 20_000,
        })
    );
    assert_eq!(ledger.total_tokens(), 40_000);

    // Merge bucket 2 back into bucket 1 -> bucket 2 removed, total conserved.
    assert_eq!(ledger.merge_buckets(2, 1), Ok(40_000));
    assert_eq!(ledger.bucket_count(), 1);
    assert_eq!(ledger.total_tokens(), 40_000);

    // Destroy more than available removes only available.
    assert_eq!(ledger.destroy_tokens(1, 50_000), Ok(40_000));
    assert_eq!(ledger.bucket_count(), 0);
    assert_eq!(ledger.total_tokens(), 0);

    // Per-bucket cap enforced.
    assert_eq!(
        ledger.spawn_tokens(99, MAX_TOKENS_PER_BUCKET + 1),
        Err(TokenScaleError::BucketTokenCapExceeded {
            bucket_id: 99,
            attempted: u128::from(MAX_TOKENS_PER_BUCKET) + 1,
            max: MAX_TOKENS_PER_BUCKET,
        })
    );

    // Distinct bucket cap enforced.
    for id in 0..MAX_DISTINCT_TOKEN_BUCKETS as u64 {
        assert!(ledger.spawn_tokens(id, 1).is_ok());
    }
    assert_eq!(
        ledger.spawn_tokens(999, 1),
        Err(TokenScaleError::DistinctBucketCapExceeded {
            active: MAX_DISTINCT_TOKEN_BUCKETS,
            max: MAX_DISTINCT_TOKEN_BUCKETS,
        })
    );

    assert_eq!(split_token_count_pure(10, u64::MAX - 2, 5, u64::MAX), None);
    assert_eq!(destroy_token_count_pure(12, 5), (7, 5));
    assert_eq!(destroy_token_count_pure(12, 99), (0, 12));

    // Global token cap enforced across buckets.
    let mut big = TokenStackLedger::new();
    for id in 0..10u64 {
        assert_eq!(
            big.spawn_tokens(id, MAX_TOKENS_PER_BUCKET),
            Ok(MAX_TOKENS_PER_BUCKET)
        );
    }
    assert_eq!(big.total_tokens(), MAX_TOTAL_TOKENS);
    assert_eq!(
        big.spawn_tokens(10, 1),
        Err(TokenScaleError::TotalTokenCapExceeded {
            attempted: u128::from(MAX_TOTAL_TOKENS) + 1,
            max: MAX_TOTAL_TOKENS,
        })
    );
}
