//! Integration tests for bounded lazy draw-odds caching and rate-limited HSR
//! character banter budgeting with spoiler firewall and Commercial fallback.

use ef_live_ai_director::{
    BanterBudgetConfig, BanterBudgetError, BanterBudgetGuard, BanterEmitRequest,
    DIRECTOR_COMMERCIAL_FALLBACK_UUID, DIRECTOR_SPOILER_BOOK_5A_INDEX, DIRECTOR_SPOILER_MARKER,
    DirectorDistributionMode, LAZY_ODDS_BANTER_KANI_HARNESS_COUNT, LazyOddsCache, LazyOddsCacheKey,
    MAX_ODDS_BPS, can_emit_banter_pure, hypergeom_hit_bps_pure,
};

#[test]
fn lazy_odds_cache_hits_invalidates_and_evicts_deterministically() {
    assert_eq!(LAZY_ODDS_BANTER_KANI_HARNESS_COUNT, 2);

    let mut cache = LazyOddsCache::new(2);
    let k1 = LazyOddsCacheKey {
        library_digest: 0x1111,
        hand_size: 7,
        draw_count: 1,
    };
    let k2 = LazyOddsCacheKey {
        library_digest: 0x2222,
        hand_size: 6,
        draw_count: 2,
    };
    let k3 = LazyOddsCacheKey {
        library_digest: 0x3333,
        hand_size: 5,
        draw_count: 3,
    };

    let e1 = cache.get_or_compute(k1, 80, 20);
    assert_eq!(e1.at_least_one_bps, 2_500);
    assert_eq!(e1.miss_all_bps, 7_500);
    assert_eq!(cache.misses(), 1);
    assert_eq!(cache.hits(), 0);

    // Steady-state repeated query hits cache with zero recompute.
    let e1_hit = cache.get_or_compute(k1, 80, 20);
    assert_eq!(e1_hit, e1);
    assert_eq!(cache.hits(), 1);

    let _ = cache.get_or_compute(k2, 80, 20);
    let _ = cache.get_or_compute(k3, 80, 20);
    assert_eq!(cache.len(), 2);
    assert_eq!(cache.evictions(), 1);

    assert_eq!(cache.invalidate_for_library(0x2222), 1);
    assert_eq!(cache.len(), 1);
    assert_eq!(cache.invalidate_all(), 1);
    assert!(cache.is_empty());

    assert_eq!(hypergeom_hit_bps_pure(0, 5, 2), 0);
    assert_eq!(hypergeom_hit_bps_pure(10, 0, 2), 0);
    assert_eq!(hypergeom_hit_bps_pure(10, 8, 3), MAX_ODDS_BPS);
}

#[test]
fn banter_budget_enforces_cooldown_pod_cap_spoiler_firewall_and_commercial_fallback() {
    assert!(!can_emit_banter_pure(2, 2, None, 10, 5));
    assert!(!can_emit_banter_pure(0, 2, Some(10), 14, 5));
    assert!(can_emit_banter_pure(0, 2, Some(10), 15, 5));
    assert!(!can_emit_banter_pure(0, 2, Some(10), 9, 5));

    let mut guard = BanterBudgetGuard::new(BanterBudgetConfig {
        cooldown_ticks: 10,
        max_emits_per_pod: 2,
    });

    let token = concat!("ni", "hilux");
    let first = guard
        .try_emit(&BanterEmitRequest {
            current_tick: 100,
            spoiler_book_index: DIRECTOR_SPOILER_BOOK_5A_INDEX - 1,
            distribution_mode: DirectorDistributionMode::Commercial,
            voice_uuid: "11111111-2222-3333-4444-555555555555".to_owned(),
            voice_non_commercial_only: true,
            raw_line: format!("Aeon whisper: {token}"),
        })
        .expect("first emit succeeds");
    assert!(first.spoiler_scrubbed);
    assert_eq!(first.sanitized_line, DIRECTOR_SPOILER_MARKER);
    assert!(first.voice_fallback_used);
    assert_eq!(first.active_voice_uuid, DIRECTOR_COMMERCIAL_FALLBACK_UUID);

    // Cooldown rejection leaves emits_used unchanged.
    assert!(matches!(
        guard.try_emit(&BanterEmitRequest {
            current_tick: 105,
            spoiler_book_index: 5,
            distribution_mode: DirectorDistributionMode::NonCommercial,
            voice_uuid: "11111111-2222-3333-4444-555555555555".to_owned(),
            voice_non_commercial_only: true,
            raw_line: "Too soon".to_owned(),
        }),
        Err(BanterBudgetError::CooldownActive { .. })
    ));
    assert_eq!(guard.emits_used(), 1);

    // Second emit allowed at cooldown boundary and unlocks Book 5A.
    let second = guard
        .try_emit(&BanterEmitRequest {
            current_tick: 110,
            spoiler_book_index: DIRECTOR_SPOILER_BOOK_5A_INDEX,
            distribution_mode: DirectorDistributionMode::NonCommercial,
            voice_uuid: "11111111-2222-3333-4444-555555555555".to_owned(),
            voice_non_commercial_only: true,
            raw_line: format!("Unlocked: {token}"),
        })
        .expect("second emit succeeds");
    assert!(!second.spoiler_scrubbed);
    assert!(!second.voice_fallback_used);
    assert_eq!(guard.emits_used(), 2);

    // Pod cap reached rejects third emit.
    assert!(matches!(
        guard.try_emit(&BanterEmitRequest {
            current_tick: 200,
            spoiler_book_index: 5,
            distribution_mode: DirectorDistributionMode::Commercial,
            voice_uuid: "11111111-2222-3333-4444-555555555555".to_owned(),
            voice_non_commercial_only: false,
            raw_line: "Over cap".to_owned(),
        }),
        Err(BanterBudgetError::PodCapReached {
            emits_used: 2,
            max_emits: 2
        })
    ));
}
