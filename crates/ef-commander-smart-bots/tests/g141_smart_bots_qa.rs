#![forbid(unsafe_code)]

//! G141.43 QA suite for `ef-commander-smart-bots`:
//! hypergeometric draw-odds bounds and checked errors, 4-player threat ranking
//! determinism and privacy isolation, starter/design deal protection, Smart
//! Auto-Pass under 100k-token swarms, and deterministic seeded pod playtests.

use std::collections::BTreeSet;

use ef_commander_live_session::{CommanderLiveSession, SeatConfig, SeatRole, SessionConfig};
use ef_commander_smart_bots::{
    AutoPassDecision, BotPersonality, COMMANDER_LETHAL_DAMAGE, DealAcceptanceVerdict, DealProposal,
    DealRiskScope, DrawOddsQuery, MAX_BPS, MAX_HYPERGEOM_DRAWS_EXACT_WINDOW,
    MAX_HYPERGEOM_MIN_HITS, OpponentThreatInput, PrivacyEstimatorInput, SPOILER_UNLOCK_BOOK_INDEX,
    SwarmAutoPassInput, SwarmBoardState, SwarmError, ThreatOddsError, TokenSwarmBucket,
    URGENT_COMMANDER_DAMAGE_THRESHOLD, bounded_hypergeom_at_least_k_clamped_bps,
    build_persona_prompt_envelope, default_four_personality_pod, estimate_public_only_threat_bps,
    evaluate_deal_proposal, evaluate_draw_odds_checked, evaluate_four_player_pod_threats,
    evaluate_smart_autopass_under_swarm, hypergeom_at_least_one_bps,
    run_four_personality_match_bounded,
};
use ef_mtg_rules::{LossReason, ObjectId, PlayerId, PlayerStatus, SummoningSickness};

#[test]
fn hypergeom_draw_odds_bounds_monotonicity_and_checked_errors() {
    // Degenerate zero/empty inputs always stay bounded and never panic or divide by zero.
    assert_eq!(hypergeom_at_least_one_bps(0, 0, 0), 0);
    assert_eq!(hypergeom_at_least_one_bps(0, 10, 5), 0);
    assert_eq!(hypergeom_at_least_one_bps(99, 0, 7), 0);
    assert_eq!(hypergeom_at_least_one_bps(99, 10, 0), 0);
    assert_eq!(hypergeom_at_least_one_bps(99, 99, 1), MAX_BPS);
    assert_eq!(hypergeom_at_least_one_bps(99, 120, 1), MAX_BPS);
    assert_eq!(hypergeom_at_least_one_bps(10, 5, 6), MAX_BPS);
    assert_eq!(
        hypergeom_at_least_one_bps(u16::MAX, u16::MAX, u8::MAX),
        MAX_BPS
    );

    // Clamped k-hit DP stays bounded and monotonically non-increasing in k.
    for (pop, succ, draws) in [(99_u16, 36_u16, 7_u8), (60, 4, 5), (u16::MAX, 100, 12)] {
        let mut prev = MAX_BPS;
        for k in 0..=MAX_HYPERGEOM_MIN_HITS {
            let p = bounded_hypergeom_at_least_k_clamped_bps(pop, succ, draws, k);
            assert!(p <= MAX_BPS);
            assert!(p <= prev, "monotonicity violated at pop={pop} k={k}");
            prev = p;
        }
    }
    assert_eq!(
        bounded_hypergeom_at_least_k_clamped_bps(10, 5, 3, 0),
        MAX_BPS
    );
    assert_eq!(bounded_hypergeom_at_least_k_clamped_bps(0, 5, 3, 1), 0);

    // Checked queries enforce exact domain bounds and conservation.
    assert_eq!(
        evaluate_draw_odds_checked(DrawOddsQuery {
            population: 0,
            successes: 0,
            draws: 1,
            min_hits: 1
        }),
        Err(ThreatOddsError::ZeroPopulation)
    );
    assert_eq!(
        evaluate_draw_odds_checked(DrawOddsQuery {
            population: 10,
            successes: 11,
            draws: 1,
            min_hits: 1
        }),
        Err(ThreatOddsError::SuccessesExceedPopulation {
            successes: 11,
            population: 10
        })
    );
    assert_eq!(
        evaluate_draw_odds_checked(DrawOddsQuery {
            population: 99,
            successes: 10,
            draws: MAX_HYPERGEOM_DRAWS_EXACT_WINDOW + 1,
            min_hits: 1
        }),
        Err(ThreatOddsError::TooManyDrawsForWindow {
            draws: MAX_HYPERGEOM_DRAWS_EXACT_WINDOW + 1,
            max: MAX_HYPERGEOM_DRAWS_EXACT_WINDOW
        })
    );
    assert_eq!(
        evaluate_draw_odds_checked(DrawOddsQuery {
            population: 99,
            successes: 10,
            draws: 7,
            min_hits: MAX_HYPERGEOM_MIN_HITS + 1
        }),
        Err(ThreatOddsError::MinHitsUnsupported {
            min_hits: MAX_HYPERGEOM_MIN_HITS + 1,
            max: MAX_HYPERGEOM_MIN_HITS
        })
    );

    let report = evaluate_draw_odds_checked(DrawOddsQuery {
        population: 99,
        successes: 36,
        draws: 7,
        min_hits: 2,
    })
    .expect("valid checked query");
    assert_eq!(report.at_least_k_bps + report.miss_bps, MAX_BPS);
    assert!(!report.guaranteed_hit && !report.impossible_hit);
}

#[test]
fn four_player_threat_ranking_privacy_isolation_and_determinism() {
    let base = OpponentThreatInput {
        seat_index: 0,
        status: PlayerStatus::Active,
        life_total: 40,
        commander_damage_dealt_max: 0,
        commander_damage_to_viewer: 0,
        commander_on_battlefield: false,
        board_power: 4,
        evasive_creature_count: 1,
        public_combo_pieces: 0,
        public_tutor_or_engine_count: 0,
        hand_count: 5,
        extra_cards_drawn_last_cycle: 0,
        is_monarch: false,
        has_active_truce_with_viewer: false,
    };

    let seats = [
        base,
        OpponentThreatInput {
            seat_index: 1,
            commander_damage_dealt_max: URGENT_COMMANDER_DAMAGE_THRESHOLD,
            commander_damage_to_viewer: URGENT_COMMANDER_DAMAGE_THRESHOLD,
            commander_on_battlefield: true,
            has_active_truce_with_viewer: true, // urgent lethal overrides truce discount
            ..base
        },
        OpponentThreatInput {
            seat_index: 2,
            status: PlayerStatus::Lost(LossReason::ZeroOrLessLife),
            commander_damage_dealt_max: COMMANDER_LETHAL_DAMAGE,
            ..base
        },
        OpponentThreatInput {
            seat_index: 3,
            is_monarch: true,
            ..base
        },
    ];

    assert_eq!(
        evaluate_four_player_pod_threats(4, &seats),
        Err(ThreatOddsError::InvalidViewerSeat { seat: 4 })
    );
    let mut bad_seat = seats;
    bad_seat[3].seat_index = 9;
    assert_eq!(
        evaluate_four_player_pod_threats(0, &bad_seat),
        Err(ThreatOddsError::InvalidSeatIndex { seat: 9 })
    );

    let r1 = evaluate_four_player_pod_threats(0, &seats).expect("valid pod ranking");
    let r2 = evaluate_four_player_pod_threats(0, &seats).expect("deterministic pod ranking");
    assert_eq!(r1, r2);
    assert_eq!(r1.ranked_opponents.len(), 2); // seat 0 viewer, seat 2 eliminated
    assert_eq!(r1.primary_target, Some(1));
    assert_eq!(r1.urgent_commander_seats, vec![1]);
    assert_eq!(r1.ranked_opponents[0].breakdown.truce_discount_bps, 0);

    // Equal-threat opponents tie-break strictly by ascending seat_index.
    let tied = [
        base,
        OpponentThreatInput {
            seat_index: 1,
            ..base
        },
        OpponentThreatInput {
            seat_index: 2,
            ..base
        },
        OpponentThreatInput {
            seat_index: 3,
            ..base
        },
    ];
    let tied_rank = evaluate_four_player_pod_threats(0, &tied).expect("tied pod");
    assert_eq!(tied_rank.primary_target, Some(1));

    // When decklists_visible == false, private/hidden hints produce zero leakage.
    let pub_a = PrivacyEstimatorInput {
        decklists_visible: false,
        public_board_score: 12,
        public_graveyard_count: 4,
        public_open_mana: 3,
        commander_casts: 1,
        public_library_size: 80,
        known_public_targets: 4,
        expected_draws: 2,
        private_decklist_threat_bps: 0,
        hidden_hand_threat_bps: 0,
    };
    let pub_b = PrivacyEstimatorInput {
        private_decklist_threat_bps: u32::MAX,
        hidden_hand_threat_bps: u32::MAX,
        ..pub_a
    };
    let ea = estimate_public_only_threat_bps(pub_a);
    let eb = estimate_public_only_threat_bps(pub_b);
    assert_eq!(ea, eb);
    assert!(!ea.used_open_decklist_info);
    assert!(ea.threat_bps <= MAX_BPS);
    assert!(ea.draw_hit_prob_bps <= MAX_BPS);
}

#[test]
fn deal_proposal_protection_and_spoiler_scrubbing() {
    for persona in BotPersonality::ALL {
        let starter_risk = DealProposal {
            bot_value_bps: 9_000,
            proposer_value_bps: 100,
            proposer_threat_bps: 1_000,
            risk_scope: DealRiskScope::StarterDeck,
            is_ante_deal: false,
            bot_ante_opted_in: true,
        };
        assert_eq!(
            evaluate_deal_proposal(persona, starter_risk),
            DealAcceptanceVerdict::RejectedStarterDeckProtected
        );
        let design_risk = DealProposal {
            risk_scope: DealRiskScope::LearnedDesign,
            ..starter_risk
        };
        assert_eq!(
            evaluate_deal_proposal(persona, design_risk),
            DealAcceptanceVerdict::RejectedLearnedDesignProtected
        );
        let ante_no_consent = DealProposal {
            risk_scope: DealRiskScope::Safe,
            is_ante_deal: true,
            bot_ante_opted_in: false,
            ..starter_risk
        };
        assert_eq!(
            evaluate_deal_proposal(persona, ante_no_consent),
            DealAcceptanceVerdict::RejectedAnteNotOptedIn
        );
    }

    // Build gated late-arc token without embedding it as a literal.
    let gated = concat!("Ni", "hi", "lux");
    let situation = format!("Opponent invokes {gated} on the stack.");
    let pre = build_persona_prompt_envelope(BotPersonality::HertaComboControl, 1, &situation);
    assert!(pre.redacted_spoiler_hits >= 1);
    assert!(
        !pre.public_situation_prompt
            .to_ascii_lowercase()
            .contains(&gated.to_ascii_lowercase())
    );
    let post = build_persona_prompt_envelope(
        BotPersonality::HertaComboControl,
        SPOILER_UNLOCK_BOOK_INDEX,
        &situation,
    );
    assert_eq!(post.redacted_spoiler_hits, 0);
}

#[test]
fn smart_autopass_under_swarm_and_seeded_pod_determinism() {
    let pod = default_four_personality_pod();
    let seat_configs: Vec<SeatConfig> = pod
        .iter()
        .map(|s| SeatConfig {
            seat: s.seat,
            display_name: s.personality.display_name().to_owned(),
            role: SeatRole::Bot,
            deck: s.deck,
        })
        .collect();
    let session = CommanderLiveSession::new(SessionConfig::new(0x1234, seat_configs))
        .expect("session initializes");
    let snap = session.snapshot_for(PlayerId(1)).expect("snapshot ok");

    // 100,000 identical tokens collapse to 1 bucket and overflow guards reject u64::MAX + 1.
    let mut swarm = SwarmBoardState::new();
    swarm
        .add_bucket(TokenSwarmBucket {
            owner: PlayerId(2),
            token_name: "Cloud Knight".to_owned(),
            base_power: 1,
            base_toughness: 1,
            keywords: BTreeSet::new(),
            tapped: false,
            summoning_sickness: SummoningSickness::Ready,
            is_legendary: false,
            plus_one_counters: 0,
            count: 100_000,
            representative_id: ObjectId(9_001),
        })
        .expect("100k bucket added");
    let (_, metrics) = evaluate_smart_autopass_under_swarm(
        &snap,
        PlayerId(1),
        &swarm,
        &SwarmAutoPassInput {
            open_mana: 0,
            cheapest_instant_mv: None,
            has_stack_interaction: false,
            stack_len: 0,
            incoming_swarm_is_lethal: false,
            urgent_commander_threat: false,
        },
    );
    assert_eq!(metrics.total_tokens, 100_000);
    assert_eq!(metrics.bucket_count, 1);
    assert_eq!(metrics.operations_executed, 1);

    // Overflow beyond u64::MAX fails closed with CountOverflow.
    let mut overflow_swarm = SwarmBoardState::new();
    overflow_swarm
        .add_bucket(TokenSwarmBucket {
            owner: PlayerId(2),
            token_name: "Swarm".to_owned(),
            base_power: 1,
            base_toughness: 1,
            keywords: BTreeSet::new(),
            tapped: false,
            summoning_sickness: SummoningSickness::Ready,
            is_legendary: false,
            plus_one_counters: 0,
            count: u64::MAX,
            representative_id: ObjectId(10),
        })
        .expect("u64::MAX bucket accepted");
    assert_eq!(
        overflow_swarm.add_bucket(TokenSwarmBucket {
            owner: PlayerId(2),
            token_name: "Swarm".to_owned(),
            base_power: 1,
            base_toughness: 1,
            keywords: BTreeSet::new(),
            tapped: false,
            summoning_sickness: SummoningSickness::Ready,
            is_legendary: false,
            plus_one_counters: 0,
            count: 1,
            representative_id: ObjectId(11),
        }),
        Err(SwarmError::CountOverflow)
    );

    // Auto-pass returns AutoPass when no normal priority is granted (Mulligan phase).
    let (dec, _) = evaluate_smart_autopass_under_swarm(
        &snap,
        PlayerId(1),
        &swarm,
        &SwarmAutoPassInput {
            open_mana: 4,
            cheapest_instant_mv: Some(2),
            has_stack_interaction: true,
            stack_len: 1,
            incoming_swarm_is_lethal: true,
            urgent_commander_threat: true,
        },
    );
    assert!(matches!(dec, AutoPassDecision::AutoPass { .. }));

    // Bounded seeded 4-personality pod is strictly deterministic with zero rejections/leaks.
    let m1 = run_four_personality_match_bounded(0xABCD_1234, pod, 120);
    let m2 = run_four_personality_match_bounded(0xABCD_1234, pod, 120);
    assert_eq!(m1, m2);
    assert_eq!(m1.rejected_commands, 0);
    assert!(m1.redaction_verified);
}
