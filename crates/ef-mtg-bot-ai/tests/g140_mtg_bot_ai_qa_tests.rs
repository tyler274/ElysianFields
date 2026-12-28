#![forbid(unsafe_code)]

use ef_mtg_bot_ai::{
    BOT_BPS_SCALE, BOT_EVAL_BOUNDS_KANI_HARNESS_COUNT, BOT_PRIVACY_KANI_HARNESS_COUNT, BPS_SCALE,
    BotActionChoice, BotAiError, BotPrivacyScoreInput, DEFAULT_BOT_SEARCH_DEPTH,
    DEFAULT_MAX_LOOKAHEAD_NODES, DeckArchetype, DrawOddsBoundError, LegalActionFlags,
    MAX_BOT_SEARCH_DEPTH, MAX_INTERACTION_RESERVE_MANA, SeatBoardSummary, all_archetypes,
    choose_multiplayer_action, clamp_odds_bps_pure, clamp_search_depth_pure,
    combine_independent_any_bps, compute_mana_reservation_pure, decklists_are_public,
    evaluate_multiplayer_threats, evaluate_privacy_safe_score, format_bps_percent,
    hypergeom_at_least_exact_bps, hypergeom_endpoint_bps_pure, score_draw_odds_line_pure,
    select_best_bot_line, step_lookahead_budget_pure, step_search_depth_pure,
};
use ef_mtg_deckbuilder::DecklistVisibility;
use ef_mtg_rules::PlayerId;

fn seat(id: u32, life: i32, power: i32, combo: usize, open_mana: u32) -> SeatBoardSummary {
    SeatBoardSummary {
        player: PlayerId(id),
        life,
        commander_damage_dealt_max: 0,
        total_power: power,
        creature_count: 1,
        cards_in_hand: 4,
        open_mana,
        combo_pieces_in_play: combo,
        is_monarch: false,
        has_initiative: false,
        is_goaded_by: None,
    }
}

#[test]
fn empty_legal_sets_and_empty_seat_lists_are_panic_free() {
    let p0 = PlayerId(0);
    for archetype in all_archetypes() {
        let decision = choose_multiplayer_action(p0, archetype, &[], LegalActionFlags::NONE, 42);
        assert_eq!(decision.player, p0);
        assert_eq!(decision.choice, BotActionChoice::PassPriority);
        assert_eq!(decision.target_player, None);
        assert!(decision.rationale.is_ascii());

        let report = evaluate_multiplayer_threats(p0, archetype, &[]);
        assert!(report.ranked_targets.is_empty());
        assert_eq!(report.highest_threat, None);
        assert!(report.goad_forced_non_source_targets.is_empty());

        let solo_only = [seat(0, 40, 5, 0, 2)];
        let solo_report = evaluate_multiplayer_threats(p0, archetype, &solo_only);
        assert!(solo_report.ranked_targets.is_empty());
        assert_eq!(solo_report.highest_threat, None);
    }

    assert!(select_best_bot_line(&[], u16::MAX, u16::MAX, true).is_none());
    assert!(select_best_bot_line(&[], 0, 0, false).is_none());

    // Error Display strings are pure ASCII.
    for err in [
        BotAiError::EmptySeatList,
        BotAiError::MissingEvaluator { evaluator: p0 },
        BotAiError::InvalidTarget {
            target: PlayerId(2),
        },
    ] {
        assert!(err.to_string().is_ascii());
    }
}

#[test]
fn mana_reservation_search_depth_and_line_scoring_bounds_hold() {
    assert_eq!(BOT_EVAL_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(BOT_PRIVACY_KANI_HARNESS_COUNT, 2);

    // Conservation across extremes.
    for (total, req, instant) in [
        (0, 0, false),
        (0, 10, true),
        (5, u16::MAX, true),
        (20, MAX_INTERACTION_RESERVE_MANA + 5, true),
        (u16::MAX, u16::MAX, true),
        (u16::MAX, u16::MAX, false),
    ] {
        let plan = compute_mana_reservation_pure(total, req, instant);
        assert_eq!(
            plan.reserved_for_interaction + plan.spendable_mainphase,
            plan.total_mana
        );
        assert!(plan.reserved_for_interaction <= MAX_INTERACTION_RESERVE_MANA);
        if !instant {
            assert_eq!(plan.reserved_for_interaction, 0);
        }
    }

    // Search depth clamping and monotonic step progression.
    assert_eq!(clamp_search_depth_pure(0), 1);
    assert_eq!(
        clamp_search_depth_pure(DEFAULT_BOT_SEARCH_DEPTH),
        DEFAULT_BOT_SEARCH_DEPTH
    );
    assert_eq!(
        clamp_search_depth_pure(MAX_BOT_SEARCH_DEPTH),
        MAX_BOT_SEARCH_DEPTH
    );
    assert_eq!(clamp_search_depth_pure(u8::MAX), MAX_BOT_SEARCH_DEPTH);
    assert_eq!(step_search_depth_pure(1, MAX_BOT_SEARCH_DEPTH), Some(2));
    assert_eq!(
        step_search_depth_pure(MAX_BOT_SEARCH_DEPTH, MAX_BOT_SEARCH_DEPTH),
        None
    );

    // Odds clamping and overflow-free expected value scaling.
    assert_eq!(clamp_odds_bps_pure(0), 0);
    assert_eq!(clamp_odds_bps_pure(BOT_BPS_SCALE), BOT_BPS_SCALE);
    assert_eq!(clamp_odds_bps_pure(BOT_BPS_SCALE + 1), BOT_BPS_SCALE);
    assert_eq!(clamp_odds_bps_pure(u16::MAX), BOT_BPS_SCALE);
    assert_eq!(
        score_draw_odds_line_pure(i32::MAX, u16::MAX),
        i64::from(i32::MAX)
    );
    assert_eq!(
        score_draw_odds_line_pure(i32::MIN, u16::MAX),
        i64::from(i32::MIN)
    );
    assert_eq!(score_draw_odds_line_pure(1_000, 0), 0);
    assert!(score_draw_odds_line_pure(1_000, 7_500) >= score_draw_odds_line_pure(1_000, 2_500));
}

#[test]
fn privacy_receipt_hypergeom_endpoints_and_lookahead_budget_hold() {
    let input = BotPrivacyScoreInput {
        public_board_score: 120,
        hidden_hand_score: 9_999,
        closed_decklist_score: 500,
        decklists_visible: true,
    };
    let closed_receipt =
        evaluate_privacy_safe_score("attack_top", DecklistVisibility::Closed, input);
    let closed_receipt_b =
        evaluate_privacy_safe_score("attack_top", DecklistVisibility::Closed, input);
    assert_eq!(closed_receipt, closed_receipt_b);
    assert_eq!(closed_receipt.effective_score, 120);
    assert!(closed_receipt.hidden_hand_zeroed);
    assert!(closed_receipt.closed_decklist_zeroed);
    assert_eq!(closed_receipt.decision_digest.len(), 16);

    assert!(decklists_are_public(DecklistVisibility::Open));
    assert!(!decklists_are_public(DecklistVisibility::Closed));
    let open_receipt = evaluate_privacy_safe_score("attack_top", DecklistVisibility::Open, input);
    assert_eq!(open_receipt.effective_score, 620);
    assert!(open_receipt.hidden_hand_zeroed);
    assert!(!open_receipt.closed_decklist_zeroed);
    assert_ne!(open_receipt.decision_digest, closed_receipt.decision_digest);

    // Exact integer hypergeometric endpoints and population ceiling guard.
    assert_eq!(hypergeom_endpoint_bps_pure(50, 0, 7, 1), Some(0));
    assert_eq!(
        hypergeom_endpoint_bps_pure(20, 20, 1, 1),
        Some(BOT_BPS_SCALE)
    );
    assert_eq!(
        hypergeom_endpoint_bps_pure(20, 10, 20, 1),
        Some(BOT_BPS_SCALE)
    );
    assert_eq!(hypergeom_endpoint_bps_pure(20, 10, 11, 1), None);
    assert_eq!(
        hypergeom_at_least_exact_bps(20, 10, 11, 1),
        Ok(BOT_BPS_SCALE)
    );
    assert_eq!(
        hypergeom_at_least_exact_bps(101, 10, 7, 1),
        Err(DrawOddsBoundError::PopulationTooLarge {
            population: 101,
            max_pop: 100,
        })
    );
    assert!(DrawOddsBoundError::Overflow.to_string().is_ascii());

    // Lookahead budget bounds.
    let mut visited = 0u32;
    while let Some(next) = step_lookahead_budget_pure(visited, DEFAULT_MAX_LOOKAHEAD_NODES) {
        assert!(next <= DEFAULT_MAX_LOOKAHEAD_NODES);
        visited = next;
    }
    assert_eq!(visited, DEFAULT_MAX_LOOKAHEAD_NODES);

    // Independent combination and formatting helpers.
    let combined = combine_independent_any_bps(&[5_000, 5_000]);
    assert!(combined <= BPS_SCALE);
    assert!(combined > 5_000);
    assert_eq!(combine_independent_any_bps(&[]), 0);
    assert!(format_bps_percent(0).is_ascii());
    assert!(format_bps_percent(BPS_SCALE).is_ascii());
}

#[test]
fn threat_tiebreak_combo_hold_goad_and_seed_determinism_hold() {
    let mut s0 = seat(0, 40, 4, 0, 3);
    s0.is_goaded_by = Some(PlayerId(1));
    let s1 = seat(1, 40, 4, 0, 2);
    let s2 = seat(2, 40, 4, 0, 2);
    let s3 = seat(3, 40, 4, 0, 2);

    // Exact tie breaks by ascending PlayerId regardless of slice ordering.
    let forward = evaluate_multiplayer_threats(
        PlayerId(0),
        DeckArchetype::CedhMidrangeValue,
        &[s0.clone(), s1.clone(), s2.clone(), s3.clone()],
    );
    let reversed = evaluate_multiplayer_threats(
        PlayerId(0),
        DeckArchetype::CedhMidrangeValue,
        &[s3.clone(), s2.clone(), s1.clone(), s0.clone()],
    );
    assert_eq!(forward.ranked_targets, reversed.ranked_targets);
    assert_eq!(forward.highest_threat, Some(PlayerId(1)));
    assert!(
        forward
            .ranked_targets
            .iter()
            .all(|t| t.target != PlayerId(0))
    );
    assert!(
        !forward
            .goad_forced_non_source_targets
            .contains(&PlayerId(1))
    );
    assert!(
        forward
            .goad_forced_non_source_targets
            .contains(&PlayerId(2))
    );
    assert!(
        forward
            .goad_forced_non_source_targets
            .contains(&PlayerId(3))
    );

    // Combo opponent with open mana triggers HoldInteraction deterministically.
    let combo_seat = seat(2, 40, 2, 2, 3);
    let seats = [s0, s1, combo_seat, s3];
    let flags = LegalActionFlags::HOLD_INTERACTION
        | LegalActionFlags::ATTACK
        | LegalActionFlags::PASS_PRIORITY;
    let d1 = choose_multiplayer_action(
        PlayerId(0),
        DeckArchetype::CedhMidrangeValue,
        &seats,
        flags,
        77,
    );
    let d2 = choose_multiplayer_action(
        PlayerId(0),
        DeckArchetype::CedhMidrangeValue,
        &seats,
        flags,
        77,
    );
    assert_eq!(d1, d2);
    assert_eq!(d1.choice, BotActionChoice::HoldInteraction);
    assert_eq!(d1.target_player, Some(PlayerId(2)));
    assert!(d1.rationale.is_ascii());
}
