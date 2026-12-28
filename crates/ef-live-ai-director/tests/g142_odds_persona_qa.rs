//! G142.16 regression QA for `ef-live-ai-director`:
//! lazy hypergeometric odds cache bounds, banter cooldown/budget/spoiler/commercial
//! voice gates, thunder propagation bounds, and deterministic digests.

#![forbid(unsafe_code)]

use ef_live_ai_director::{
    BanterBudgetConfig, BanterBudgetError, BanterBudgetGuard, BanterEmitRequest,
    DIRECTOR_COMMERCIAL_FALLBACK_UUID, DIRECTOR_MAX_REACTION_LAG_MS,
    DIRECTOR_MAX_THUNDER_DISTANCE_M, DIRECTOR_SPOILER_BOOK_5A_INDEX,
    DIRECTOR_THUNDER_SPEED_M_PER_S, DirectorDistributionMode, DirectorThreatInput,
    DirectorWeatherKind, HsrPersonaId, LazyOddsCache, LazyOddsCacheKey, MAX_BANTER_LINE_BYTES,
    MAX_HYPERGEOM_POP, MAX_ODDS_BPS, build_director_reaction_cue, director_thunder_propagation_ms,
    director_thunder_reaction_timestamp_ms, hypergeom_hit_bps_pure, score_public_threat_bps,
};

#[test]
fn lazy_odds_cache_eviction_invalidation_and_hypergeom_bounds() {
    assert_eq!(hypergeom_hit_bps_pure(0, 5, 3), 0);
    assert_eq!(hypergeom_hit_bps_pure(60, 0, 3), 0);
    assert_eq!(hypergeom_hit_bps_pure(60, 5, 0), 0);
    assert_eq!(hypergeom_hit_bps_pure(10, 10, 1), MAX_ODDS_BPS);
    assert_eq!(hypergeom_hit_bps_pure(10, 4, 7), MAX_ODDS_BPS);
    assert!(hypergeom_hit_bps_pure(MAX_HYPERGEOM_POP + 50, 12, 7) <= MAX_ODDS_BPS);

    // Zero capacity clamps to 1.
    assert_eq!(LazyOddsCache::new(0).max_entries(), 1);

    let mut cache = LazyOddsCache::new(2);
    let k1 = LazyOddsCacheKey {
        library_digest: 1,
        hand_size: 7,
        draw_count: 1,
    };
    let k2 = LazyOddsCacheKey {
        library_digest: 2,
        hand_size: 7,
        draw_count: 2,
    };
    let k3 = LazyOddsCacheKey {
        library_digest: 1,
        hand_size: 6,
        draw_count: 3,
    };

    let e1 = cache.get_or_compute(k1, 92, 34);
    assert_eq!(e1.at_least_one_bps + e1.miss_all_bps, MAX_ODDS_BPS);
    let e1_hit = cache.get_or_compute(k1, 92, 34);
    assert_eq!(e1, e1_hit);
    assert_eq!(cache.hits(), 1);
    assert_eq!(cache.misses(), 1);

    let _ = cache.get_or_compute(k2, 92, 34);
    let _ = cache.get_or_compute(k3, 92, 34);
    assert_eq!(cache.len(), 2);
    assert_eq!(cache.evictions(), 1);

    // Only k3 remains for library_digest == 1 (k1 was evicted oldest-first).
    assert_eq!(cache.invalidate_for_library(1), 1);
    assert_eq!(cache.len(), 1);
    assert_eq!(cache.invalidate_all(), 1);
    assert!(cache.is_empty());
}

#[test]
fn banter_budget_cooldown_pod_cap_spoiler_and_commercial_gate() {
    let mut guard = BanterBudgetGuard::new(BanterBudgetConfig {
        cooldown_ticks: 10,
        max_emits_per_pod: 2,
    });

    // Empty and oversized lines fail closed without advancing counters.
    let empty_err = guard.try_emit(&BanterEmitRequest {
        current_tick: 0,
        spoiler_book_index: 0,
        distribution_mode: DirectorDistributionMode::Commercial,
        voice_uuid: "local-clone-kafka".to_owned(),
        voice_non_commercial_only: true,
        raw_line: String::new(),
    });
    assert!(matches!(
        empty_err,
        Err(BanterBudgetError::InvalidLineLength { len: 0 })
    ));

    let too_long_err = guard.try_emit(&BanterEmitRequest {
        current_tick: 0,
        spoiler_book_index: 0,
        distribution_mode: DirectorDistributionMode::Commercial,
        voice_uuid: "local-clone-kafka".to_owned(),
        voice_non_commercial_only: true,
        raw_line: "x".repeat(MAX_BANTER_LINE_BYTES + 1),
    });
    assert!(matches!(
        too_long_err,
        Err(BanterBudgetError::InvalidLineLength { .. })
    ));
    assert_eq!(guard.emits_used(), 0);

    // Pre-Book 5A line containing gated v4.x token (via concat!) is scrubbed and Commercial
    // routes cloned voice to DIRECTOR_COMMERCIAL_FALLBACK_UUID.
    let gated_line = format!("Beware {}", concat!("Ni", "hi", "lux"));
    let first = guard
        .try_emit(&BanterEmitRequest {
            current_tick: 10,
            spoiler_book_index: DIRECTOR_SPOILER_BOOK_5A_INDEX - 1,
            distribution_mode: DirectorDistributionMode::Commercial,
            voice_uuid: "local-clone-kafka".to_owned(),
            voice_non_commercial_only: true,
            raw_line: gated_line.clone(),
        })
        .expect("first emit succeeds");
    assert!(first.spoiler_scrubbed);
    assert!(first.voice_fallback_used);
    assert_eq!(first.active_voice_uuid, DIRECTOR_COMMERCIAL_FALLBACK_UUID);
    assert!(!first.sanitized_line.contains(concat!("Ni", "hi", "lux")));

    // Non-monotonic tick and active cooldown fail closed.
    assert!(matches!(
        guard.try_emit(&BanterEmitRequest {
            current_tick: 9,
            spoiler_book_index: DIRECTOR_SPOILER_BOOK_5A_INDEX,
            distribution_mode: DirectorDistributionMode::NonCommercial,
            voice_uuid: "local-clone-kafka".to_owned(),
            voice_non_commercial_only: true,
            raw_line: "Check.".to_owned(),
        }),
        Err(BanterBudgetError::NonMonotonicTick { .. })
    ));
    assert!(matches!(
        guard.try_emit(&BanterEmitRequest {
            current_tick: 19,
            spoiler_book_index: DIRECTOR_SPOILER_BOOK_5A_INDEX,
            distribution_mode: DirectorDistributionMode::NonCommercial,
            voice_uuid: "local-clone-kafka".to_owned(),
            voice_non_commercial_only: true,
            raw_line: "Check.".to_owned(),
        }),
        Err(BanterBudgetError::CooldownActive { .. })
    ));

    // At Book 5A+, gated token is allowed in NonCommercial mode, then pod cap rejects 3rd emit.
    let second = guard
        .try_emit(&BanterEmitRequest {
            current_tick: 20,
            spoiler_book_index: DIRECTOR_SPOILER_BOOK_5A_INDEX,
            distribution_mode: DirectorDistributionMode::NonCommercial,
            voice_uuid: "local-clone-kafka".to_owned(),
            voice_non_commercial_only: true,
            raw_line: gated_line,
        })
        .expect("second emit succeeds");
    assert!(!second.spoiler_scrubbed);
    assert!(!second.voice_fallback_used);
    assert_eq!(second.emits_used, 2);

    assert!(matches!(
        guard.try_emit(&BanterEmitRequest {
            current_tick: 100,
            spoiler_book_index: DIRECTOR_SPOILER_BOOK_5A_INDEX,
            distribution_mode: DirectorDistributionMode::Commercial,
            voice_uuid: String::new(),
            voice_non_commercial_only: false,
            raw_line: "Over cap.".to_owned(),
        }),
        Err(BanterBudgetError::PodCapReached {
            emits_used: 2,
            max_emits: 2,
        })
    ));
}

#[test]
fn weather_reaction_thunder_bounds_and_deterministic_digests() {
    let max_delay = director_thunder_propagation_ms(u32::MAX);
    assert_eq!(
        max_delay,
        ((u64::from(DIRECTOR_MAX_THUNDER_DISTANCE_M) * 1_000)
            / u64::from(DIRECTOR_THUNDER_SPEED_M_PER_S)) as u32
    );
    assert_eq!(
        director_thunder_reaction_timestamp_ms(u64::MAX, u32::MAX, u32::MAX),
        u64::MAX
    );
    assert_eq!(
        director_thunder_reaction_timestamp_ms(1_000, 343, u32::MAX),
        1_000 + 1_000 + u64::from(DIRECTOR_MAX_REACTION_LAG_MS)
    );

    let threat_secret = DirectorThreatInput {
        decklists_visible: false,
        public_board_score: 10,
        public_open_mana: 4,
        public_commander_casts: 1,
        hidden_hand_threat_bps: 1_000,
        private_decklist_threat_bps: 1_500,
    };
    let threat_clean = DirectorThreatInput {
        hidden_hand_threat_bps: 0,
        private_decklist_threat_bps: 0,
        ..threat_secret
    };
    assert_eq!(
        score_public_threat_bps(threat_secret),
        score_public_threat_bps(threat_clean)
    );

    let cue_a = build_director_reaction_cue(
        HsrPersonaId::March7th,
        DirectorWeatherKind::LightningStorm,
        5_000,
        686,
        250,
        threat_secret,
        DirectorDistributionMode::Commercial,
        true,
        1,
        None,
    );
    let cue_b = build_director_reaction_cue(
        HsrPersonaId::March7th,
        DirectorWeatherKind::LightningStorm,
        5_000,
        686,
        250,
        threat_clean,
        DirectorDistributionMode::Commercial,
        true,
        1,
        None,
    );
    assert_eq!(cue_a, cue_b);
    assert_eq!(cue_a.propagation_delay_ms, 2_000);
    assert_eq!(cue_a.reaction_ts_ms, 7_250);
    assert!(cue_a.commercial_fallback_used);
    assert_eq!(cue_a.voice_uuid, DIRECTOR_COMMERCIAL_FALLBACK_UUID);
    assert_eq!(cue_a.digest_hex.len(), 16);

    let clear_cue = build_director_reaction_cue(
        HsrPersonaId::March7th,
        DirectorWeatherKind::Clear,
        5_000,
        686,
        250,
        threat_clean,
        DirectorDistributionMode::Commercial,
        false,
        1,
        None,
    );
    assert_eq!(clear_cue.propagation_delay_ms, 0);
    assert_eq!(clear_cue.reaction_ts_ms, 5_000);
    assert!(clear_cue.commercial_fallback_used);
}
