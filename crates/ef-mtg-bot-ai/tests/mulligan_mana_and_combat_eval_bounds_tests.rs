//! Integration tests for
//! `ef_mtg_bot_ai::mulligan_mana_and_combat_eval_bounds`.

use ef_mtg_bot_ai::{
    BOT_EVAL_BOUNDS_KANI_HARNESS_COUNT, BotLineCandidate, DEFAULT_BOT_SEARCH_DEPTH,
    LETHAL_COMMANDER_THRESHOLD, MAX_BOT_SEARCH_DEPTH, MAX_INTERACTION_RESERVE_MANA,
    clamp_odds_bps_pure, clamp_search_depth_pure, compute_mana_reservation_pure,
    detect_lethal_attack_pure, score_draw_odds_line_pure, select_best_bot_line,
    step_search_depth_pure,
};

#[test]
fn draw_odds_line_selection_honors_mana_reservation_and_ties() {
    assert_eq!(BOT_EVAL_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_odds_bps_pure(25_000), 10_000);
    assert!(score_draw_odds_line_pure(100, 4_000) < score_draw_odds_line_pure(100, 8_000));

    let plan = compute_mana_reservation_pure(6, 2, true);
    assert_eq!(plan.reserved_for_interaction, 2);
    assert_eq!(plan.spendable_mainphase, 4);

    let no_instant = compute_mana_reservation_pure(6, 2, false);
    assert_eq!(no_instant.reserved_for_interaction, 0);
    assert_eq!(no_instant.spendable_mainphase, 6);

    let capped = compute_mana_reservation_pure(20, 50, true);
    assert_eq!(
        capped.reserved_for_interaction,
        MAX_INTERACTION_RESERVE_MANA
    );
    assert_eq!(capped.spendable_mainphase, 12);

    let candidates = [
        // Sorcery needing 6 mana: unaffordable while holding 2 up for interaction.
        BotLineCandidate {
            line_id: 1,
            base_value: 200,
            success_odds_bps: 9_000,
            mana_cost: 6,
            is_instant_interaction: false,
        },
        // Sorcery needing 4 mana: fits inside spendable main-phase budget.
        BotLineCandidate {
            line_id: 2,
            base_value: 100,
            success_odds_bps: 8_000,
            mana_cost: 4,
            is_instant_interaction: false,
        },
        // Equal EV line with higher ID loses tie-break to line_id=2.
        BotLineCandidate {
            line_id: 3,
            base_value: 100,
            success_odds_bps: 8_000,
            mana_cost: 3,
            is_instant_interaction: false,
        },
    ];
    let picked = select_best_bot_line(&candidates, 6, 2, true).expect("line 2 selected");
    assert_eq!(picked.line_id, 2);
    assert_eq!(picked.expected_value, 80);

    // Without holding instant interaction, line 1 wins outright.
    let greedy = select_best_bot_line(&candidates, 6, 2, false).expect("line 1 selected");
    assert_eq!(greedy.line_id, 1);
    assert_eq!(greedy.expected_value, 180);
}

#[test]
fn lethal_attack_detection_and_search_depth_bounds() {
    assert_eq!(LETHAL_COMMANDER_THRESHOLD, 21);
    assert_eq!(DEFAULT_BOT_SEARCH_DEPTH, 3);
    assert_eq!(clamp_search_depth_pure(0), 1);
    assert_eq!(clamp_search_depth_pure(99), MAX_BOT_SEARCH_DEPTH);
    assert_eq!(step_search_depth_pure(2, 3), Some(3));
    assert_eq!(step_search_depth_pure(3, 3), None);

    let safe = detect_lethal_attack_pure(10, 40, 10, 10);
    assert!(!safe.life_lethal);
    assert!(!safe.commander_lethal);
    assert!(!safe.any_lethal);

    let cmdr_kill = detect_lethal_attack_pure(11, 40, 11, 10);
    assert!(!cmdr_kill.life_lethal);
    assert!(cmdr_kill.commander_lethal);
    assert!(cmdr_kill.any_lethal);

    let life_kill = detect_lethal_attack_pure(12, 12, 0, 0);
    assert!(life_kill.life_lethal);
    assert!(!life_kill.commander_lethal);
    assert!(life_kill.any_lethal);
}
