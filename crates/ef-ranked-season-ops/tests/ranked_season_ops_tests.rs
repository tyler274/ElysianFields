//! Integration tests for `ef-ranked-season-ops`.

use std::collections::BTreeSet;

use ef_campaign_meta::{CampaignState, TrailblazerAspect, WorldArc};
use ef_meta_progression::{
    MAX_MMR, MAX_RD, MIN_RD, MetaProfile, RankTier, decode_and_verify_meta_save,
};
use ef_playable_shell::{PlayableShell, RenderBudgetTier};
use ef_ranked_season_ops::{
    DEFAULT_PROMOTION_SHIELD_MATCHES, DEFAULT_VOLATILITY_BPS, Glicko2Profile, MAX_VOLATILITY_BPS,
    MIN_VOLATILITY_BPS, MatchOutcome, MatchRejectionReason, MatchTelemetryRecord, MatchmakerConfig,
    MatchmakerQueue, PodPlacementEntry, QueueEntry, QueueFormat, RankedOpsError,
    RankedSeasonOpsReport, RatingConfig, RegionCode, SeasonResetConfig, SeasonStanding,
    TelemetryAnomaly, TelemetryThresholds, apply_commander_pod_placements, apply_ranked_match,
    apply_rd_inactivity_decay, claim_season_rewards, compute_mythic_cohort_ranks,
    compute_percentile_u32, effective_latency_cap_ms, effective_rating_band, g_factor_bps,
    isqrt_u64, rollup_season_telemetry, run_ranked_season_ops_showcase,
    run_ranked_season_ops_showcase_json, soft_season_reset, sync_standing_to_shell, update_1v1,
    update_commander_pod, zero_sum_commander_delta,
};

fn cfg() -> RatingConfig {
    RatingConfig::default()
}

fn make_ticket(
    id: &str,
    rating: i32,
    ping_ms: u16,
    party_size: u8,
    wait_secs: u32,
    format: QueueFormat,
) -> QueueEntry {
    QueueEntry {
        player_id: id.to_owned(),
        party_id: (party_size > 1).then(|| format!("party-{id}")),
        party_size,
        rating,
        rd: 90,
        region: RegionCode::NaEast,
        ping_ms,
        wait_secs,
        format,
        recent_opponents: BTreeSet::new(),
    }
}

#[test]
fn rating_monotonicity_and_upset_gain_exceeds_expected_win() {
    let config = cfg();
    let mut a_vs_strong =
        Glicko2Profile::with_values(1500, 100, DEFAULT_VOLATILITY_BPS, 100, &config)
            .expect("profile");
    let mut strong = Glicko2Profile::with_values(1800, 100, DEFAULT_VOLATILITY_BPS, 100, &config)
        .expect("profile");
    let mut a_vs_weak =
        Glicko2Profile::with_values(1500, 100, DEFAULT_VOLATILITY_BPS, 100, &config)
            .expect("profile");
    let mut weak = Glicko2Profile::with_values(1200, 100, DEFAULT_VOLATILITY_BPS, 100, &config)
        .expect("profile");

    let upset =
        update_1v1(&mut a_vs_strong, &mut strong, MatchOutcome::Win, &config).expect("upset");
    let expected =
        update_1v1(&mut a_vs_weak, &mut weak, MatchOutcome::Win, &config).expect("expected");

    assert!(upset.player_a.rating_delta > 0);
    assert!(upset.player_b.rating_delta < 0);
    assert!(expected.player_a.rating_delta > 0);
    assert!(upset.player_a.rating_delta > expected.player_a.rating_delta);
    assert!(upset.player_a.new_volatility_bps > expected.player_a.new_volatility_bps);
}

#[test]
fn rating_floor_and_ceiling_are_strictly_enforced() {
    let config = cfg();
    let mut floored = Glicko2Profile::with_values(1200, 120, DEFAULT_VOLATILITY_BPS, 1200, &config)
        .expect("floored");
    let mut strong = Glicko2Profile::with_values(1500, 100, DEFAULT_VOLATILITY_BPS, 100, &config)
        .expect("strong");
    let loss = update_1v1(&mut floored, &mut strong, MatchOutcome::Loss, &config).expect("loss");
    assert_eq!(floored.rating, 1200);
    assert!(loss.player_a.floor_clamped);
    assert_eq!(loss.player_a.rating_delta, 0);

    let mut ceiling_player =
        Glicko2Profile::with_values(MAX_MMR, 120, DEFAULT_VOLATILITY_BPS, 100, &config)
            .expect("ceiling");
    let mut challenger =
        Glicko2Profile::with_values(MAX_MMR - 10, 100, DEFAULT_VOLATILITY_BPS, 100, &config)
            .expect("challenger");
    let _ = update_1v1(
        &mut ceiling_player,
        &mut challenger,
        MatchOutcome::Win,
        &config,
    )
    .expect("win");
    assert_eq!(ceiling_player.rating, MAX_MMR);
}

#[test]
fn rd_tightens_on_play_clamps_bounds_and_expands_on_inactivity() {
    let config = cfg();
    let mut p = Glicko2Profile::with_values(1500, 300, DEFAULT_VOLATILITY_BPS, 100, &config)
        .expect("player");
    let mut opp =
        Glicko2Profile::with_values(1500, 60, DEFAULT_VOLATILITY_BPS, 100, &config).expect("opp");

    for _ in 0..40 {
        let _ = update_1v1(&mut p, &mut opp, MatchOutcome::Win, &config).expect("match");
        assert!((MIN_RD..=MAX_RD).contains(&p.rd));
        assert!((MIN_VOLATILITY_BPS..=MAX_VOLATILITY_BPS).contains(&p.volatility_bps));
    }
    assert!(p.rd < 300);

    let before_decay = p.rd;
    let decay = apply_rd_inactivity_decay(&mut p, 10, &config).expect("decay");
    assert!(decay.new_rd > before_decay);
    assert!(decay.new_rd <= MAX_RD);

    let max_decay = apply_rd_inactivity_decay(&mut p, 500, &config).expect("max decay");
    assert_eq!(max_decay.new_rd, MAX_RD);
    assert_eq!(isqrt_u64(0), 0);
    assert_eq!(isqrt_u64(1), 1);
    assert_eq!(isqrt_u64(144), 12);
    assert!(g_factor_bps(MIN_RD) > g_factor_bps(MAX_RD));
}

#[test]
fn equal_rating_draw_is_zero_delta_and_lowers_volatility() {
    let config = cfg();
    let mut a = Glicko2Profile::with_values(1500, 120, 700, 100, &config).expect("a");
    let mut b = Glicko2Profile::with_values(1500, 120, 700, 100, &config).expect("b");
    let pair = update_1v1(&mut a, &mut b, MatchOutcome::Draw, &config).expect("draw");
    assert_eq!(pair.player_a.rating_delta, 0);
    assert_eq!(pair.player_b.rating_delta, 0);
    assert!(pair.player_a.new_volatility_bps < 700);
    assert_eq!(
        pair.player_a.new_volatility_bps,
        pair.player_b.new_volatility_bps
    );
}

#[test]
fn commander_pod_4p_5p_6p_preserve_zero_sum_placement_deltas() {
    let config = cfg();
    for seat_count in 4..=6 {
        let mut entries: Vec<PodPlacementEntry> = (0..seat_count)
            .map(|idx| PodPlacementEntry {
                player_id: format!("seat-{idx}"),
                profile: Glicko2Profile::with_values(
                    1600,
                    100,
                    DEFAULT_VOLATILITY_BPS,
                    100,
                    &config,
                )
                .expect("profile"),
                placement: (idx + 1) as u8,
            })
            .collect();
        let batch = update_commander_pod(&mut entries, &config).expect("pod batch");
        assert_eq!(batch.seat_count, seat_count);
        assert!(batch.conservation_verified);
        assert_eq!(batch.zero_sum_placement_total, 0);
        assert_eq!(batch.glicko_raw_delta_total, 0);
        assert_eq!(
            batch.outcomes[0].zero_sum_placement_delta,
            zero_sum_commander_delta(seat_count, 1)
        );
        assert!(batch.outcomes[0].glicko_update.rating_delta > 0);
        assert!(batch.outcomes[seat_count - 1].glicko_update.rating_delta < 0);
    }
}

#[test]
fn commander_pod_rejects_invalid_seat_count_duplicate_player_and_duplicate_placement() {
    let config = cfg();
    let mk = |id: &str, placement: u8| PodPlacementEntry {
        player_id: id.to_owned(),
        profile: Glicko2Profile::new(),
        placement,
    };
    let mut too_small = vec![mk("a", 1), mk("b", 2), mk("c", 3)];
    assert!(matches!(
        update_commander_pod(&mut too_small, &config),
        Err(RankedOpsError::InvalidPlacement { .. })
    ));

    let mut dup_player = vec![mk("a", 1), mk("a", 2), mk("c", 3), mk("d", 4)];
    assert!(matches!(
        update_commander_pod(&mut dup_player, &config),
        Err(RankedOpsError::DuplicatePlayer { .. })
    ));

    let mut dup_place = vec![mk("a", 1), mk("b", 1), mk("c", 3), mk("d", 4)];
    assert!(matches!(
        update_commander_pod(&mut dup_place, &config),
        Err(RankedOpsError::InvalidPlacement { .. })
    ));
}

#[test]
fn promotion_grants_demotion_protection_and_shields_losses_at_floor() {
    let config = cfg();
    let mut climber = SeasonStanding::seeded("stelle", 1, RankTier::Gold, 1590, 100);
    climber.ladder.division = 1;
    climber.ladder.pips = RankTier::PIPS_PER_DIVISION - 1;
    let mut opp = SeasonStanding::seeded("dan-heng", 1, RankTier::Gold, 1590, 100);

    let promo =
        apply_ranked_match(&mut climber, &mut opp, MatchOutcome::Win, &config).expect("win");
    assert!(promo.ladder_delta.promoted);
    assert_eq!(climber.ladder.tier, RankTier::Platinum);
    assert_eq!(
        climber.demotion_protection_matches,
        DEFAULT_PROMOTION_SHIELD_MATCHES
    );

    let loss1 =
        apply_ranked_match(&mut climber, &mut opp, MatchOutcome::Loss, &config).expect("loss1");
    assert!(loss1.promotion_shield_consumed);
    assert_eq!(climber.ladder.tier, RankTier::Platinum);
    assert_eq!(
        climber.demotion_protection_matches,
        DEFAULT_PROMOTION_SHIELD_MATCHES - 1
    );
}

#[test]
fn commander_season_pod_updates_placements_and_conservation() {
    let config = cfg();
    let mut standings = vec![
        SeasonStanding::seeded("s1", 1, RankTier::Silver, 1300, 110),
        SeasonStanding::seeded("s2", 1, RankTier::Silver, 1300, 110),
        SeasonStanding::seeded("s3", 1, RankTier::Silver, 1300, 110),
        SeasonStanding::seeded("s4", 1, RankTier::Silver, 1300, 110),
    ];
    let receipt =
        apply_commander_pod_placements(&mut standings, &[2, 4, 1, 3], &config).expect("pod");
    assert!(receipt.rating_batch.conservation_verified);
    assert_eq!(standings[2].commander_placements[0], 1);
    assert_eq!(standings[0].commander_placements[1], 1);
    assert_eq!(standings[3].commander_placements[2], 1);
    assert_eq!(standings[1].commander_placements[3], 1);
    assert_eq!(receipt.pip_deltas[2], ("s3".to_owned(), 2));
    assert_eq!(receipt.pip_deltas[1], ("s2".to_owned(), -1));
}

#[test]
fn soft_season_reset_compresses_mmr_steps_tier_boosts_rd_and_rejects_regression() {
    let rating_cfg = cfg();
    let reset_cfg = SeasonResetConfig::default();
    let mut s = SeasonStanding::seeded("ace", 1, RankTier::Mythic, 2200, 60);
    s.matches_this_season = 42;
    let _ = s.claimed_reward_tiers.insert(RankTier::Bronze);

    let err =
        soft_season_reset(&mut s, 1, &reset_cfg, &rating_cfg).expect_err("same season must fail");
    assert!(matches!(
        err,
        RankedOpsError::InvalidSeasonTransition {
            current: 1,
            target: 1
        }
    ));

    let receipt = soft_season_reset(&mut s, 2, &reset_cfg, &rating_cfg).expect("reset");
    assert_eq!(receipt.previous_peak_tier, RankTier::Mythic);
    assert_eq!(receipt.new_tier, RankTier::Platinum);
    assert_eq!(receipt.new_division, RankTier::FLOOR_DIVISION);
    assert!(receipt.new_mmr < receipt.old_mmr);
    assert!(receipt.new_mmr > reset_cfg.anchor_mmr);
    assert_eq!(receipt.new_rd, 60 + reset_cfg.rd_boost);
    assert_eq!(s.matches_this_season, 0);
    assert!(s.claimed_reward_tiers.is_empty());
}

#[test]
fn reward_track_grants_are_idempotent_and_credit_meta_profile() {
    let mut s = SeasonStanding::seeded("trailblazer", 1, RankTier::Diamond, 1900, 90);
    s.peak_tier = RankTier::Diamond;
    let mut meta = MetaProfile::with_starting_shards("trailblazer", 10);

    let first = claim_season_rewards(&mut s, &mut meta);
    assert!(!first.already_claimed);
    assert_eq!(first.granted_tiers.len(), 5);
    assert_eq!(first.shards_granted, 50 + 100 + 200 + 350 + 500);
    assert_eq!(meta.shards, 10 + 1200);
    assert!(meta.cosmetics["sleeve-express-ticket"].unlocked);
    assert!(meta.cosmetics["playmat-parlor-car"].unlocked);

    let second = claim_season_rewards(&mut s, &mut meta);
    assert!(second.already_claimed);
    assert_eq!(second.shards_granted, 0);
    assert_eq!(second.packs_granted, 0);
    assert!(second.unlocked_cosmetics.is_empty());
    assert_eq!(meta.shards, 10 + 1200);
}

#[test]
fn mythic_cohort_ranks_are_bounded_and_ordered() {
    let m1 = SeasonStanding::seeded("low", 1, RankTier::Mythic, 2000, 70);
    let m2 = SeasonStanding::seeded("mid", 1, RankTier::Mythic, 2150, 70);
    let m3 = SeasonStanding::seeded("top", 1, RankTier::Mythic, 2350, 70);
    let gold = SeasonStanding::seeded("gold", 1, RankTier::Gold, 1450, 90);

    let cohort = compute_mythic_cohort_ranks(&[m1, m2, m3, gold]);
    assert_eq!(cohort.len(), 3);
    assert!(cohort[0].percentile < cohort[1].percentile);
    assert!(cohort[1].percentile < cohort[2].percentile);
    assert_eq!(cohort[2].percentile, 100);
}

#[test]
fn sync_standing_to_shell_persists_verified_meta_save_envelope() {
    let mut s = SeasonStanding::seeded("stelle", 1, RankTier::Platinum, 1680, 80);
    let mut shell = PlayableShell::new("stelle", RenderBudgetTier::Desktop).expect("shell");
    let _ = claim_season_rewards(&mut s, &mut shell.meta_profile);
    let campaign = CampaignState {
        completed_chapters: ["ch-01".to_owned(), "ch-02".to_owned()]
            .into_iter()
            .collect(),
        completed_worlds: [WorldArc::HertaSpaceStation].into_iter().collect(),
        unlocked_aspects: BTreeSet::new(),
        current_world: WorldArc::JariloVI,
        active_aspect: TrailblazerAspect::Destruction,
        total_stage3d_acts_unlocked: 2,
    };

    let checksum = sync_standing_to_shell(&s, &campaign, &mut shell).expect("sync");
    assert_ne!(checksum, 0);
    let env = shell
        .profile
        .meta_save_envelope
        .as_ref()
        .expect("meta envelope");
    let decoded = decode_and_verify_meta_save(env).expect("verify envelope");
    assert_eq!(decoded.ladder.tier, RankTier::Platinum);
    assert!(
        shell
            .profile
            .unlocked_cosmetics
            .contains("sleeve-express-ticket")
    );
}

#[test]
fn matchmaker_band_and_latency_widen_and_respect_caps() {
    let mm_cfg = MatchmakerConfig::default();
    assert_eq!(effective_rating_band(0, &mm_cfg), 100);
    assert_eq!(effective_rating_band(30, &mm_cfg), 200);
    assert_eq!(
        effective_rating_band(10_000, &mm_cfg),
        mm_cfg.max_rating_band
    );

    assert_eq!(effective_latency_cap_ms(0, &mm_cfg), 60);
    assert_eq!(effective_latency_cap_ms(30, &mm_cfg), 110);
    assert_eq!(
        effective_latency_cap_ms(10_000, &mm_cfg),
        mm_cfg.max_latency_ms
    );

    let mut q = MatchmakerQueue::new(mm_cfg);
    q.enqueue(make_ticket("a", 1500, 40, 1, 0, QueueFormat::Standard1v1))
        .expect("a");
    q.enqueue(make_ticket("b", 1720, 85, 1, 0, QueueFormat::Standard1v1))
        .expect("b");

    let early = q.tick_match_1v1();
    assert!(early.formed_matches.is_empty());
    assert_eq!(early.remaining_count, 2);

    q.advance_wait(45);
    let widened = q.tick_match_1v1();
    assert_eq!(widened.formed_matches.len(), 1);
    assert_eq!(widened.remaining_count, 0);
    assert_eq!(widened.formed_matches[0].rating_spread, 220);
}

#[test]
fn matchmaker_enforces_anti_rematch_cooldown_and_party_balance() {
    let mm_cfg = MatchmakerConfig {
        anti_rematch_cooldown_matches: 2,
        max_party_size_delta: 1,
        ..MatchmakerConfig::default()
    };
    let mut q = MatchmakerQueue::new(mm_cfg);

    let solo = make_ticket("solo", 1500, 30, 1, 0, QueueFormat::Standard1v1);
    let quad = make_ticket("quad", 1500, 30, 4, 0, QueueFormat::Standard1v1);
    assert_eq!(
        q.check_pair_compatibility(&solo, &quad),
        Err(MatchRejectionReason::PartySizeImbalance)
    );

    q.record_recent_match("p1", "p2");
    let p1 = make_ticket("p1", 1500, 30, 1, 0, QueueFormat::Standard1v1);
    let p2 = make_ticket("p2", 1500, 30, 1, 0, QueueFormat::Standard1v1);
    assert_eq!(
        q.check_pair_compatibility(&p1, &p2),
        Err(MatchRejectionReason::AntiRematchCooldown)
    );

    q.decay_cooldowns();
    assert_eq!(
        q.check_pair_compatibility(&p1, &p2),
        Err(MatchRejectionReason::AntiRematchCooldown)
    );
    q.decay_cooldowns();
    assert_eq!(q.check_pair_compatibility(&p1, &p2), Ok(()));
}

#[test]
fn matchmaker_assembles_4p_commander_pod_with_authoritative_sync_checksum() {
    let mut q = MatchmakerQueue::new(MatchmakerConfig::default());
    for i in 0..4 {
        q.enqueue(make_ticket(
            &format!("cmd-{i}"),
            1550 + i * 20,
            40,
            1,
            0,
            QueueFormat::CommanderPod4p,
        ))
        .expect("enqueue");
    }
    let res = q.tick_match_commander_pod().expect("pod tick");
    assert_eq!(res.formed_matches.len(), 1);
    assert_eq!(res.formed_matches[0].player_ids.len(), 4);
    assert!(res.formed_matches[0].sync_checkpoint_checksum.is_some());
    assert_eq!(res.remaining_count, 0);
}

#[test]
fn telemetry_rollup_computes_percentiles_mirror_rate_and_detects_anomalies() {
    assert_eq!(compute_percentile_u32(&[10, 20, 30, 40, 50], 50), 30);
    assert_eq!(compute_percentile_u32(&[10, 20, 30, 40, 50], 95), 50);
    assert!(matches!(
        rollup_season_telemetry(1, &[], &TelemetryThresholds::default()),
        Err(RankedOpsError::EmptyTelemetryInput)
    ));

    let unbalanced: Vec<MatchTelemetryRecord> = (0..8)
        .map(|i| MatchTelemetryRecord {
            match_id: format!("m-{i}"),
            format: QueueFormat::Standard1v1,
            queue_wait_secs: if i == 7 { 140 } else { 20 },
            winner_archetype: "Mono-Red".to_owned(),
            loser_archetype: "Esper".to_owned(),
            winner_colors: "R".to_owned(),
            loser_colors: "WUB".to_owned(),
            mirror_match: i < 3,
            duration_secs: 420,
            latency_ms: if i == 7 { 220 } else { 40 },
        })
        .collect();

    let report = rollup_season_telemetry(1, &unbalanced, &TelemetryThresholds::default())
        .expect("telemetry");
    assert!(!report.healthy);
    assert_eq!(report.mirror_match_count, 3);
    assert_eq!(report.queue_wait_p95_secs, 140);
    assert!(
        report
            .anomalies
            .iter()
            .any(|a| matches!(a, TelemetryAnomaly::QueueWaitP95Spike { .. }))
    );
    assert!(
        report
            .anomalies
            .iter()
            .any(|a| matches!(a, TelemetryAnomaly::HighMirrorMatchRate { .. }))
    );
    assert!(
        report
            .anomalies
            .iter()
            .any(|a| matches!(a, TelemetryAnomaly::HighLatencyTail { .. }))
    );
    assert!(
        report
            .anomalies
            .iter()
            .any(|a| matches!(a, TelemetryAnomaly::ColorWinRateOutOfBounds { .. }))
    );
    assert!(
        report
            .anomalies
            .iter()
            .any(|a| matches!(a, TelemetryAnomaly::ArchetypeWinRateOutOfBounds { .. }))
    );
}

#[test]
fn showcase_is_deterministic_passes_all_checks_and_roundtrips_json() {
    let a = run_ranked_season_ops_showcase().expect("showcase a");
    let b = run_ranked_season_ops_showcase().expect("showcase b");
    assert_eq!(a, b);
    assert!(a.all_checks_passed);
    assert_eq!(a.climber_peak_tier, RankTier::Mythic);
    assert_eq!(a.commander_zero_sum_total, 0);
    assert!(a.promotion_shield_verified);
    assert!(a.reward_shards_first_claim > 0);
    assert_eq!(a.reward_shards_duplicate_claim, 0);
    assert!(a.commander_pod_sync_checksum.is_some());
    assert!(a.telemetry.healthy);

    let json = run_ranked_season_ops_showcase_json().expect("json");
    let parsed: RankedSeasonOpsReport = serde_json::from_str(&json).expect("decode json");
    assert_eq!(parsed, a);
}
