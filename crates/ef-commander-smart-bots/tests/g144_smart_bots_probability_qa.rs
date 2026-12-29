#![forbid(unsafe_code)]

use ef_commander_smart_bots::{
    BotPersonality, CandidateLine, MAX_BPS, bounded_hypergeom_at_least_k_clamped_bps,
    choose_mulligan_with_odds, default_four_personality_pod, evaluate_play_to_outs_line,
    run_four_personality_match_bounded,
};

#[test]
fn g144_mulligan_and_play_to_outs_clamp_bounds_and_break_ties() {
    // Empty hand, empty library, and over-declared remaining counts stay strictly within [0, MAX_BPS].
    let empty_report =
        choose_mulligan_with_odds(&[], 0, 50, 50, 0, BotPersonality::HertaComboControl);
    assert!(empty_report.keep_ev_bps <= MAX_BPS);
    assert!(empty_report.mulligan_ev_bps <= MAX_BPS);
    assert!(empty_report.early_play_odds_bps <= MAX_BPS);
    for odds in empty_report.land_drop_odds_bps {
        assert_eq!(odds, 0);
    }

    // Turn 1..=4 land-drop odds are monotonically non-increasing and <= MAX_BPS.
    let normal_report =
        choose_mulligan_with_odds(&[], 99, 36, 12, 0, BotPersonality::BronyaTempoMidrange);
    assert!(normal_report.keep_ev_bps <= MAX_BPS);
    assert!(normal_report.early_play_odds_bps <= MAX_BPS);
    for pair in normal_report.land_drop_odds_bps.windows(2) {
        assert!(pair[0] <= MAX_BPS);
        assert!(pair[1] <= MAX_BPS);
        assert!(pair[0] >= pair[1]);
    }

    // After 3 mulligans, bot always keeps to prevent infinite mulligan loops.
    let forced_keep =
        choose_mulligan_with_odds(&[], 0, 0, 0, 3, BotPersonality::JingYuanTokenAggro);
    assert!(forced_keep.should_keep);
    assert_eq!(forced_keep.mulligan_ev_bps, 0);

    // evaluate_play_to_outs_line clamps threat > MAX_BPS, oversized outs/draws, and breaks ties by line_id.
    let tied_lines = vec![
        CandidateLine {
            line_id: 20,
            label: "line-b".to_owned(),
            immediate_value_bps: 1_000,
            outs_unlocked: 999,
            remaining_library: 10,
            draws_available: 999,
            exposes_to_interaction: true,
        },
        CandidateLine {
            line_id: 5,
            label: "line-a".to_owned(),
            immediate_value_bps: 1_000,
            outs_unlocked: 10,
            remaining_library: 10,
            draws_available: 10,
            exposes_to_interaction: true,
        },
        CandidateLine {
            line_id: 1,
            label: "empty-lib".to_owned(),
            immediate_value_bps: 0,
            outs_unlocked: 5,
            remaining_library: 0,
            draws_available: 3,
            exposes_to_interaction: false,
        },
    ];
    let eval_a = evaluate_play_to_outs_line(
        &tied_lines,
        true,
        u32::MAX,
        BotPersonality::AventurineHighRollPolitics,
    );
    let eval_b = evaluate_play_to_outs_line(
        &tied_lines,
        true,
        MAX_BPS,
        BotPersonality::AventurineHighRollPolitics,
    );
    assert_eq!(eval_a, eval_b);
    assert_eq!(eval_a[0].line_id, 5);
    assert_eq!(eval_a[1].line_id, 20);
    assert_eq!(eval_a[0].draw_out_bps, MAX_BPS);
    let empty_eval = eval_a.iter().find(|e| e.line_id == 1).expect("empty line");
    assert_eq!(empty_eval.draw_out_bps, 0);
}

#[test]
fn g144_clamped_hypergeom_bounds_and_bounded_match_determinism() {
    assert_eq!(bounded_hypergeom_at_least_k_clamped_bps(0, 5, 3, 1), 0);
    assert_eq!(bounded_hypergeom_at_least_k_clamped_bps(10, 0, 3, 1), 0);
    assert_eq!(bounded_hypergeom_at_least_k_clamped_bps(10, 5, 0, 1), 0);
    assert_eq!(
        bounded_hypergeom_at_least_k_clamped_bps(10, 5, 3, 0),
        MAX_BPS
    );
    assert_eq!(
        bounded_hypergeom_at_least_k_clamped_bps(10, 99, 99, 4),
        MAX_BPS
    );
    assert!(bounded_hypergeom_at_least_k_clamped_bps(99, 36, 7, 2) <= MAX_BPS);

    let pod = default_four_personality_pod();
    let r1 = run_four_personality_match_bounded(42_424, pod, 25);
    let r2 = run_four_personality_match_bounded(42_424, pod, 25);
    assert_eq!(r1, r2);
    assert!(r1.total_commands <= 25);
}
