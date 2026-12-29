#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_commander_live_session::{ClientCommand, RedactedTableSnapshot, SessionPhase};
use ef_commander_smart_bots::{
    BarkSituation, BotPersonality, DrawOddsQuery, MAX_BPS, MAX_HYPERGEOM_DRAWS_EXACT_WINDOW,
    MAX_HYPERGEOM_MIN_HITS, OpponentThreatInput, PrivacyEstimatorInput, SmartCommanderBot,
    ThreatContext, ThreatOddsError, URGENT_COMMANDER_DAMAGE_THRESHOLD,
    estimate_public_only_threat_bps, evaluate_draw_odds_checked, evaluate_four_player_pod_threats,
    evaluate_table_threats, showcase_commander_smart_bots, showcase_commander_smart_bots_json,
};
use ef_mtg_rules::{LossReason, Phase, PlayerId, PlayerStatus};

fn empty_snapshot(viewer: PlayerId, session_phase: SessionPhase) -> RedactedTableSnapshot {
    RedactedTableSnapshot {
        viewer,
        session_phase,
        turn_number: 1,
        phase: Phase::PrecombatMain,
        active_player: viewer,
        priority_player: Some(viewer),
        winner: None,
        viewer_hand: Vec::new(),
        viewer_library_count: 0,
        seats: Vec::new(),
        stack_top_to_bottom: Vec::new(),
        exile_zone: Vec::new(),
        combat: Default::default(),
        commander_damage_matrix: BTreeMap::new(),
        commander_damage_entries: Vec::new(),
        legal_actions: Vec::new(),
        recent_log: Vec::new(),
        recent_emotes: Vec::new(),
        replay_digest: 0,
    }
}

fn pod_seat(seat_index: u8, status: PlayerStatus) -> OpponentThreatInput {
    OpponentThreatInput {
        seat_index,
        status,
        life_total: 40,
        commander_damage_dealt_max: 0,
        commander_damage_to_viewer: 0,
        commander_on_battlefield: false,
        board_power: 0,
        evasive_creature_count: 0,
        public_combo_pieces: 0,
        public_tutor_or_engine_count: 0,
        hand_count: 7,
        extra_cards_drawn_last_cycle: 0,
        is_monarch: false,
        has_active_truce_with_viewer: false,
    }
}

#[test]
fn threat_assessment_determinism_validation_and_tie_breaking() {
    // Reject out-of-range viewer and opponent seat indices.
    let valid_pod = [
        pod_seat(0, PlayerStatus::Active),
        pod_seat(1, PlayerStatus::Active),
        pod_seat(2, PlayerStatus::Active),
        pod_seat(3, PlayerStatus::Active),
    ];
    assert_eq!(
        evaluate_four_player_pod_threats(4, &valid_pod),
        Err(ThreatOddsError::InvalidViewerSeat { seat: 4 })
    );
    let mut bad_pod = valid_pod;
    bad_pod[2].seat_index = 9;
    assert_eq!(
        evaluate_four_player_pod_threats(0, &bad_pod),
        Err(ThreatOddsError::InvalidSeatIndex { seat: 9 })
    );

    // Equal threats rank deterministically by ascending seat_index.
    let r1 = evaluate_four_player_pod_threats(0, &valid_pod).expect("pod eval 1");
    let r2 = evaluate_four_player_pod_threats(0, &valid_pod).expect("pod eval 2");
    assert_eq!(r1, r2);
    let order: Vec<u8> = r1.ranked_opponents.iter().map(|s| s.seat_index).collect();
    assert_eq!(order, vec![1, 2, 3]);
    assert_eq!(r1.primary_target, Some(1));
    assert!(r1.urgent_commander_seats.is_empty());

    // Truce discount applies below urgent threshold, waived at URGENT_COMMANDER_DAMAGE_THRESHOLD.
    let mut truce_pod = valid_pod;
    truce_pod[1].has_active_truce_with_viewer = true;
    truce_pod[1].board_power = 10;
    let truce_ok = evaluate_four_player_pod_threats(0, &truce_pod).expect("truce below urgent");
    let s1 = truce_ok
        .ranked_opponents
        .iter()
        .find(|s| s.seat_index == 1)
        .expect("seat 1");
    assert!(s1.breakdown.truce_discount_bps > 0);
    assert!(!s1.breakdown.urgent_commander_lethal);

    truce_pod[1].commander_damage_dealt_max = URGENT_COMMANDER_DAMAGE_THRESHOLD;
    let truce_broken =
        evaluate_four_player_pod_threats(0, &truce_pod).expect("truce broken on urgent");
    let s1_urgent = truce_broken
        .ranked_opponents
        .iter()
        .find(|s| s.seat_index == 1)
        .expect("seat 1 urgent");
    assert_eq!(s1_urgent.breakdown.truce_discount_bps, 0);
    assert!(s1_urgent.breakdown.urgent_commander_lethal);
    assert_eq!(truce_broken.primary_target, Some(1));
    assert_eq!(truce_broken.urgent_commander_seats, vec![1]);

    // When all opponents are eliminated, ranking is empty and primary_target is None.
    let solo_pod = [
        pod_seat(0, PlayerStatus::Active),
        pod_seat(1, PlayerStatus::Lost(LossReason::ZeroOrLessLife)),
        pod_seat(2, PlayerStatus::Lost(LossReason::Conceded)),
        pod_seat(3, PlayerStatus::Lost(LossReason::ZeroOrLessLife)),
    ];
    let solo = evaluate_four_player_pod_threats(0, &solo_pod).expect("solo pod");
    assert!(solo.ranked_opponents.is_empty());
    assert_eq!(solo.primary_target, None);
    assert!(solo.urgent_commander_seats.is_empty());
}

#[test]
fn archetype_differentiation_and_ascii_barks() {
    let mut slugs = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut profiles = BTreeSet::new();
    let situations = [
        BarkSituation::MulliganKeep,
        BarkSituation::MulliganShip,
        BarkSituation::CastCommander,
        BarkSituation::CastSpell,
        BarkSituation::HoldMana,
        BarkSituation::Attack,
        BarkSituation::Lethal,
        BarkSituation::Block,
        BarkSituation::Pass,
    ];

    for personality in BotPersonality::ALL {
        assert!(slugs.insert(personality.slug()));
        assert!(names.insert(personality.display_name()));
        assert!(personality.slug().is_ascii());
        assert!(personality.display_name().is_ascii());

        let p = personality.profile();
        assert!(profiles.insert((
            p.aggression_bps,
            p.hand_size_weight_bps,
            p.monarch_bps,
            p.tapped_out_pressure_bps,
            p.chaos_jitter_bps,
        )));

        for sit in situations {
            let barks = personality.barks_for(sit);
            assert!(
                !barks.is_empty(),
                "empty bark pool for {personality:?} {sit:?}"
            );
            for bark in barks {
                assert!(
                    bark.is_ascii(),
                    "non-ASCII bark for {personality:?}: {bark}"
                );
            }
        }
    }

    assert_eq!(slugs.len(), 5);
    assert_eq!(names.len(), 5);
    assert_eq!(profiles.len(), 5);

    // Relative archetype signatures remain distinct across control/aggro/politics/opportunist.
    let herta = BotPersonality::HertaComboControl.profile();
    let jing = BotPersonality::JingYuanTokenAggro.profile();
    let aventurine = BotPersonality::AventurineHighRollPolitics.profile();
    let stelle = BotPersonality::StelleTrashPandaOpportunist.profile();
    assert!(herta.hand_size_weight_bps > jing.hand_size_weight_bps);
    assert!(jing.aggression_bps > herta.aggression_bps);
    assert!(aventurine.monarch_bps > jing.monarch_bps);
    assert!(aventurine.deal_discount_bps > jing.deal_discount_bps);
    assert!(stelle.tapped_out_pressure_bps > herta.tapped_out_pressure_bps);
}

#[test]
fn empty_sets_legal_action_fallback_and_draw_odds_bounds() {
    let ctx = ThreatContext::default();
    for phase in [
        SessionPhase::Mulligan,
        SessionPhase::ActiveGame,
        SessionPhase::GameOver { winner: None },
    ] {
        let view = empty_snapshot(PlayerId(1), phase);
        let report = evaluate_table_threats(
            PlayerId(1),
            BotPersonality::BronyaTempoMidrange,
            &view,
            &ctx,
        );
        assert!(report.scores.is_empty());
        assert_eq!(report.highest_threat, None);
        assert_eq!(report.archenemy, None);

        let mut bot = SmartCommanderBot::new(PlayerId(1), BotPersonality::BronyaTempoMidrange, 42);
        let decision = bot.choose_action(&view);
        assert_eq!(decision.command, ClientCommand::PassPriority);
        assert!(decision.rationale.is_ascii());
        assert!(decision.bark.is_ascii());
    }

    // Checked draw-odds error boundaries.
    assert_eq!(
        evaluate_draw_odds_checked(DrawOddsQuery {
            population: 0,
            successes: 0,
            draws: 1,
            min_hits: 1,
        }),
        Err(ThreatOddsError::ZeroPopulation)
    );
    assert_eq!(
        evaluate_draw_odds_checked(DrawOddsQuery {
            population: 10,
            successes: 11,
            draws: 1,
            min_hits: 1,
        }),
        Err(ThreatOddsError::SuccessesExceedPopulation {
            successes: 11,
            population: 10,
        })
    );
    assert_eq!(
        evaluate_draw_odds_checked(DrawOddsQuery {
            population: 99,
            successes: 10,
            draws: MAX_HYPERGEOM_DRAWS_EXACT_WINDOW + 1,
            min_hits: 1,
        }),
        Err(ThreatOddsError::TooManyDrawsForWindow {
            draws: MAX_HYPERGEOM_DRAWS_EXACT_WINDOW + 1,
            max: MAX_HYPERGEOM_DRAWS_EXACT_WINDOW,
        })
    );
    assert_eq!(
        evaluate_draw_odds_checked(DrawOddsQuery {
            population: 99,
            successes: 10,
            draws: 5,
            min_hits: MAX_HYPERGEOM_MIN_HITS + 1,
        }),
        Err(ThreatOddsError::MinHitsUnsupported {
            min_hits: MAX_HYPERGEOM_MIN_HITS + 1,
            max: MAX_HYPERGEOM_MIN_HITS,
        })
    );

    // min_hits == 0 is always guaranteed; successes < min_hits is impossible.
    let zero_hits = evaluate_draw_odds_checked(DrawOddsQuery {
        population: 60,
        successes: 0,
        draws: 3,
        min_hits: 0,
    })
    .expect("zero min_hits");
    assert_eq!(zero_hits.at_least_k_bps, MAX_BPS);
    assert_eq!(zero_hits.miss_bps, 0);
    assert!(zero_hits.guaranteed_hit);

    let impossible = evaluate_draw_odds_checked(DrawOddsQuery {
        population: 60,
        successes: 1,
        draws: 5,
        min_hits: 2,
    })
    .expect("impossible hits");
    assert_eq!(impossible.at_least_k_bps, 0);
    assert_eq!(impossible.miss_bps, MAX_BPS);
    assert!(impossible.impossible_hit);
}

#[test]
fn deterministic_privacy_digest_and_showcase_output() {
    let base = PrivacyEstimatorInput {
        decklists_visible: false,
        public_board_score: 12,
        public_graveyard_count: 3,
        public_open_mana: 4,
        commander_casts: 1,
        public_library_size: 80,
        known_public_targets: 6,
        expected_draws: 2,
        private_decklist_threat_bps: 0,
        hidden_hand_threat_bps: 0,
    };
    let mut poisoned = base;
    poisoned.private_decklist_threat_bps = 9_999;
    poisoned.hidden_hand_threat_bps = 9_999;

    let e1 = estimate_public_only_threat_bps(base);
    let e2 = estimate_public_only_threat_bps(poisoned);
    assert_eq!(
        e1, e2,
        "hidden hints must not change hidden-decklist digest"
    );
    assert!(!e1.used_open_decklist_info);
    assert!(e1.threat_bps <= MAX_BPS);
    assert!(e1.draw_hit_prob_bps <= MAX_BPS);

    let mut public_changed = base;
    public_changed.public_open_mana = 7;
    assert_ne!(
        estimate_public_only_threat_bps(public_changed).digest_u64,
        e1.digest_u64
    );

    let s1 = showcase_commander_smart_bots();
    let s2 = showcase_commander_smart_bots();
    assert_eq!(s1.personalities.len(), 5);
    assert_eq!(s1.match_report.replay_digest, s2.match_report.replay_digest);
    assert_eq!(s1.match_report.rejected_commands, 0);
    assert!(s1.match_report.redaction_verified);

    let json = showcase_commander_smart_bots_json();
    assert!(json.is_ascii());
    assert!(!json.contains(concat!("/", "ho", "me/")));
    assert!(!json.contains(concat!("/", "t", "mp/")));
}
