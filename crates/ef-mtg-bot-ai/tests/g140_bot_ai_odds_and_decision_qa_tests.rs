//! Integration QA for Commander Bot AI hypergeometric draw-odds bounds,
//! deterministic tie-breaking, lethal detection, and persona-flavored scoring.

use ef_mtg_bot_ai::{
    BOT_BPS_SCALE, BPS_SCALE, BotLineCandidate, BotPrivacyScoreInput, DeckArchetype,
    DrawOddsCategory, DrawPlanCandidate, DrawPlanKind, LETHAL_COMMANDER_THRESHOLD,
    LibraryCardEntry, LibraryOddsSnapshot, all_archetypes, all_hsr_personalities,
    contains_restricted_spoiler, detect_lethal_attack_pure, hypergeom_at_least_exact_bps,
    hypergeom_at_least_k_bps, hypergeom_cdf, hypergeom_pmf, hypergeom_survival,
    score_bot_action_privacy_safe_pure, score_draw_plan_with_odds, select_best_bot_line,
};

fn build_snapshot(remaining_library: u32, outs: u32) -> LibraryOddsSnapshot {
    let mut cards = Vec::new();
    if outs > 0 {
        cards.push(LibraryCardEntry {
            card_id: "qa_out".to_owned(),
            card_name: "QA Out Card".to_owned(),
            copies_remaining: outs,
            categories: vec![DrawOddsCategory::Removal],
        });
    }
    let filler = remaining_library.saturating_sub(outs);
    if filler > 0 {
        cards.push(LibraryCardEntry {
            card_id: "qa_filler".to_owned(),
            card_name: "QA Filler Card".to_owned(),
            copies_remaining: filler,
            categories: vec![DrawOddsCategory::Land],
        });
    }
    LibraryOddsSnapshot {
        remaining_library,
        opening_hand_size: 7,
        on_play: true,
        cards,
    }
}

#[test]
fn hypergeometric_draw_odds_stay_bounded_monotonic_and_handle_edge_cases() {
    // Empty deck, zero outs, and guaranteed draw edge cases.
    assert_eq!(hypergeom_at_least_k_bps(0, 0, 0, 0), BPS_SCALE);
    assert_eq!(hypergeom_at_least_k_bps(0, 0, 0, 1), 0);
    assert_eq!(hypergeom_at_least_k_bps(99, 0, 7, 1), 0);
    assert_eq!(hypergeom_at_least_k_bps(10, 4, 10, 1), BPS_SCALE);
    assert_eq!(hypergeom_at_least_k_bps(10, 4, 10, 4), BPS_SCALE);
    assert_eq!(hypergeom_at_least_k_bps(10, 4, 10, 5), 0);
    assert_eq!(hypergeom_at_least_k_bps(5, 10, 3, 1), 0);
    assert_eq!(hypergeom_at_least_k_bps(5, 3, 10, 1), 0);

    // Exact integer hypergeometric endpoints match basis-point bounds.
    assert_eq!(hypergeom_at_least_exact_bps(0, 0, 0, 0), Ok(BOT_BPS_SCALE));
    assert_eq!(hypergeom_at_least_exact_bps(20, 0, 5, 1), Ok(0));
    assert_eq!(
        hypergeom_at_least_exact_bps(20, 5, 16, 1),
        Ok(BOT_BPS_SCALE)
    );

    // Monotonicity in remaining copies (successes_k) and draws (draws_n).
    let pop = 60u32;
    let mut prev_bps = 0u32;
    for k in 0..=15 {
        let bps = hypergeom_at_least_k_bps(pop, k, 7, 1);
        assert!(bps <= BPS_SCALE);
        assert!(
            bps >= prev_bps,
            "odds must be non-decreasing in copies k={k}"
        );
        prev_bps = bps;

        let p_surv = hypergeom_survival(pop, k, 7, 1);
        let p_cdf = hypergeom_cdf(pop, k, 7, 0);
        let p_pmf = hypergeom_pmf(pop, k, 7, 0);
        assert!((0.0..=1.0).contains(&p_surv) && p_surv.is_finite());
        assert!((0.0..=1.0).contains(&p_cdf) && p_cdf.is_finite());
        assert!((0.0..=1.0).contains(&p_pmf) && p_pmf.is_finite());
    }

    let mut prev_draw_bps = 0u32;
    for draws in 0..=20 {
        let bps = hypergeom_at_least_k_bps(pop, 6, draws, 1);
        assert!(bps <= BPS_SCALE);
        assert!(
            bps >= prev_draw_bps,
            "odds must be non-decreasing in draws={draws}"
        );
        prev_draw_bps = bps;
    }
}

#[test]
fn deterministic_tie_breaking_mana_reservation_and_lethal_detection_hold() {
    assert!(select_best_bot_line(&[], 5, 2, true).is_none());

    // Equal expected value must deterministically select lowest line_id regardless of order.
    let line_a = BotLineCandidate {
        line_id: 10,
        base_value: 100,
        success_odds_bps: 5_000,
        mana_cost: 3,
        is_instant_interaction: false,
    };
    let line_b = BotLineCandidate {
        line_id: 4,
        base_value: 200,
        success_odds_bps: 2_500,
        mana_cost: 3,
        is_instant_interaction: false,
    };
    let picked_ab = select_best_bot_line(&[line_a, line_b], 5, 2, true).expect("affordable");
    let picked_ba = select_best_bot_line(&[line_b, line_a], 5, 2, true).expect("affordable");
    assert_eq!(picked_ab, picked_ba);
    assert_eq!(picked_ab.line_id, 4);
    assert_eq!(picked_ab.expected_value, 50);
    assert!(picked_ab.reserved_mana_honored);

    // Sorcery-speed line requiring reserved mana is rejected; instant interaction stays legal.
    let sorcery_expensive = BotLineCandidate {
        line_id: 1,
        base_value: 500,
        success_odds_bps: 10_000,
        mana_cost: 4,
        is_instant_interaction: false,
    };
    let instant_hold = BotLineCandidate {
        line_id: 2,
        base_value: 120,
        success_odds_bps: 10_000,
        mana_cost: 4,
        is_instant_interaction: true,
    };
    let chosen =
        select_best_bot_line(&[sorcery_expensive, instant_hold], 5, 2, true).expect("instant fits");
    assert_eq!(chosen.line_id, 2);

    // Lethal attack verdicts across life, 21 commander damage, non-lethal, and u32::MAX.
    let non_lethal = detect_lethal_attack_pure(5, 40, 5, 10);
    assert!(!non_lethal.any_lethal);
    assert!(!non_lethal.life_lethal);
    assert!(!non_lethal.commander_lethal);

    let life_kill = detect_lethal_attack_pure(40, 40, 0, 0);
    assert!(life_kill.life_lethal);
    assert!(!life_kill.commander_lethal);
    assert!(life_kill.any_lethal);

    let cmdr_kill = detect_lethal_attack_pure(6, 40, 6, LETHAL_COMMANDER_THRESHOLD - 6);
    assert!(!cmdr_kill.life_lethal);
    assert!(cmdr_kill.commander_lethal);
    assert!(cmdr_kill.any_lethal);

    let sat_kill = detect_lethal_attack_pure(u32::MAX, 1, u32::MAX, u32::MAX);
    assert!(sat_kill.any_lethal);
    assert_eq!(sat_kill.projected_commander_damage, u32::MAX);
}

#[test]
fn personas_and_draw_plan_scoring_handle_all_archetypes_and_privacy_safely() {
    let personalities = all_hsr_personalities();
    assert!(!personalities.is_empty());
    for p in personalities {
        let w = &p.weights;
        for val in [
            w.aggression,
            w.tempo,
            w.combo_patience,
            w.politics_betrayal,
            w.bluffing,
        ] {
            assert!(val.is_finite(), "weight must be finite");
            assert!((0.0..=1.0).contains(&val), "weight {val} out of [0, 1]");
        }
        assert!(!contains_restricted_spoiler(&p.display_name));
        assert!(!contains_restricted_spoiler(&p.voice_tone));
    }

    // Score draw plans across all 10 archetypes on empty, 0-out, and guaranteed snapshots.
    let candidate = DrawPlanCandidate {
        plan_id: "qa_removal_line".to_owned(),
        kind: DrawPlanKind::CantripSelect,
        base_heuristic_score: 10.0,
        desired_category: DrawOddsCategory::Removal,
        draws_granted: 3,
        min_hits_needed: 1,
        lands_already_secured: 3,
        target_land_turn: 4,
        mana_cost_penalty: 0.5,
    };
    let snapshots = [
        build_snapshot(0, 0),
        build_snapshot(60, 0),
        build_snapshot(5, 5),
    ];
    for archetype in all_archetypes() {
        for snap in &snapshots {
            let scored = score_draw_plan_with_odds(snap, &candidate, archetype);
            assert!(scored.total_score.is_finite());
            assert!(scored.expected_hits.is_finite());
            assert!(scored.hit_probability.is_finite());
            assert!((0.0..=1.0).contains(&scored.hit_probability));
        }
    }

    // Higher outs must yield >= hit probability for a fixed archetype and snapshot size.
    let low_outs = score_draw_plan_with_odds(
        &build_snapshot(60, 2),
        &candidate,
        DeckArchetype::CedhMidrangeValue,
    );
    let high_outs = score_draw_plan_with_odds(
        &build_snapshot(60, 12),
        &candidate,
        DeckArchetype::CedhMidrangeValue,
    );
    assert!(high_outs.hit_probability >= low_outs.hit_probability);

    // Privacy-safe scoring blocks hidden hands always and closed decklists when private.
    let input = BotPrivacyScoreInput {
        public_board_score: 42,
        hidden_hand_score: 999,
        closed_decklist_score: 500,
        decklists_visible: false,
    };
    assert_eq!(score_bot_action_privacy_safe_pure(input), 42);
    assert_eq!(
        score_bot_action_privacy_safe_pure(BotPrivacyScoreInput {
            decklists_visible: true,
            ..input
        }),
        542
    );
}
