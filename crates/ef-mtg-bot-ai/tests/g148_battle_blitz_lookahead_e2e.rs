//! Clean-room E2E tests for hypergeometric draw-odds lookahead, CR 310 Battle
//! defense attack scoring, and CR 702.152 Blitz / end-step value heuristics.

#![forbid(unsafe_code)]

use ef_mtg_bot_ai::{
    BPS_SCALE, BattleAttackCandidate, BattleTargetProfile, BlitzCastOption, BlitzDecision,
    Cr509CombatEvalConfig, DrawOddsLookaheadInput, EndStepActionCandidate, EndStepActionKind,
    EndStepValueContext, LibraryOutsSummary, MAX_DRAW_LOOKAHEAD_TURNS, TacticalHeuristicConfig,
    evaluate_blitz_cast_value, evaluate_draw_odds_lookahead, evaluate_end_step_value_candidates,
    rank_battle_targets, score_battle_attack_line,
};

#[test]
fn g148_draw_odds_lookahead_bounds_and_stall_detection() {
    let config = TacticalHeuristicConfig::default();
    assert_eq!(
        config.battle_damage_weight_bps,
        Cr509CombatEvalConfig::default().battle_damage_value_bps
    );

    let library_outs = LibraryOutsSummary {
        remaining_library: 60,
        land_outs: 10,
        removal_outs: 6,
        board_wipe_outs: 2,
        counterspell_outs: 4,
        threat_outs: 9,
    };

    let low_land_behind = evaluate_draw_odds_lookahead(
        &DrawOddsLookaheadInput {
            library_outs,
            bonus_draws: 0,
            horizon_turns: 1,
            lands_in_play: 2,
            turn_number: 4,
            behind_on_board: true,
        },
        &config,
    );
    assert!(low_land_behind.land_stall_risk);
    assert_eq!(low_land_behind.effective_draws, 1);
    assert!(low_land_behind.land_hit_bps <= BPS_SCALE);
    assert!(low_land_behind.any_answer_hit_bps >= low_land_behind.removal_hit_bps);
    assert_eq!(low_land_behind.tempo_push_bonus_bps, 0);
    assert!(low_land_behind.rationale.is_ascii());

    // Horizon is clamped to MAX_DRAW_LOOKAHEAD_TURNS; bonus draws expand effective window.
    let expanded = evaluate_draw_odds_lookahead(
        &DrawOddsLookaheadInput {
            library_outs,
            bonus_draws: 2,
            horizon_turns: 99,
            lands_in_play: 5,
            turn_number: 5,
            behind_on_board: false,
        },
        &config,
    );
    assert_eq!(expanded.effective_draws, MAX_DRAW_LOOKAHEAD_TURNS + 2);
    assert!(!expanded.land_stall_risk);
    assert!(expanded.threat_hit_bps > low_land_behind.threat_hit_bps);
    assert!(expanded.expected_lands_x100 > low_land_behind.expected_lands_x100);
    assert!(expanded.tempo_push_bonus_bps > 0);
    assert!(expanded.any_answer_hit_bps <= BPS_SCALE);

    // Degenerate empty library stays finite, bounded, and panic-free.
    let empty = evaluate_draw_odds_lookahead(
        &DrawOddsLookaheadInput {
            library_outs: LibraryOutsSummary::default(),
            bonus_draws: 1,
            horizon_turns: 0,
            lands_in_play: 0,
            turn_number: 1,
            behind_on_board: true,
        },
        &config,
    );
    assert_eq!(empty.effective_draws, 2);
    assert_eq!(empty.land_hit_bps, 0);
    assert_eq!(empty.any_answer_hit_bps, 0);
    assert_eq!(empty.expected_lands_x100, 0);
    assert_eq!(empty.expected_answers_x100, 0);
}

#[test]
fn g148_battle_defense_attack_scoring_and_lethal_protection() {
    let config = TacticalHeuristicConfig::default();

    let siege = BattleTargetProfile {
        battle_id: 10,
        protector: 2,
        defense_counters: 4,
        flip_payoff_bps: 3_500,
        battle_mana_value: 3,
        is_siege: true,
        flip_is_wincon: false,
    };
    let chip_only = BattleTargetProfile {
        battle_id: 20,
        protector: 2,
        defense_counters: 7,
        flip_payoff_bps: 2_000,
        battle_mana_value: 5,
        is_siege: false,
        flip_is_wincon: false,
    };
    let wincon_battle = BattleTargetProfile {
        battle_id: 30,
        protector: 2,
        defense_counters: 4,
        flip_payoff_bps: 4_000,
        battle_mana_value: 4,
        is_siege: true,
        flip_is_wincon: true,
    };

    let clean_swing = BattleAttackCandidate {
        attacker_ids: vec![101, 102],
        projected_damage: 4,
        attackers_lost_value_bps: 0,
        opportunity_cost_life_damage: 4,
    };

    let defeat_score = score_battle_attack_line(&siege, &clean_swing, 25, &config);
    assert!(defeat_score.defeats_battle);
    assert!(defeat_score.recommended);
    assert!(defeat_score.rationale.is_ascii());

    let chip_score = score_battle_attack_line(&chip_only, &clean_swing, 25, &config);
    assert!(!chip_score.defeats_battle);
    assert!(defeat_score.ev_bps > chip_score.ev_bps);

    // Must NOT divert lethal damage off a player at 4 life for a non-wincon Battle.
    let diverted = score_battle_attack_line(&siege, &clean_swing, 4, &config);
    assert!(!diverted.recommended);
    assert!(diverted.ev_bps < 0);

    // Flipping a wincon Battle IS allowed even when protector is low.
    let wincon_score = score_battle_attack_line(&wincon_battle, &clean_swing, 4, &config);
    assert!(wincon_score.defeats_battle);
    assert!(wincon_score.recommended);
    assert!(wincon_score.ev_bps > defeat_score.ev_bps);

    let ranked = rank_battle_targets(
        &[
            (chip_only, clean_swing.clone(), 25),
            (siege, clean_swing.clone(), 25),
            (wincon_battle, clean_swing, 25),
        ],
        &config,
    );
    assert_eq!(ranked[0].battle_id, 30);
    assert_eq!(ranked[1].battle_id, 10);
    assert_eq!(ranked[2].battle_id, 20);
}

#[test]
fn g148_blitz_and_end_step_value_heuristics() {
    let config = TacticalHeuristicConfig::default();

    let blitz_opt = BlitzCastOption {
        card_id: 501,
        normal_cost: 5,
        blitz_cost: 3,
        power: 4,
        toughness: 3,
        attack_ev_bps: 1_100,
        draw_card_value_bps: 1_400,
        expected_removal_risk_bps: 6_500,
        remaining_library: 40,
        key_outs_remaining: 10,
    };

    // With 3 mana open, only Blitz is affordable.
    let only_blitz = evaluate_blitz_cast_value(&blitz_opt, 3, false, 4, &config);
    assert_eq!(only_blitz.recommended, BlitzDecision::CastBlitzed);
    assert_eq!(only_blitz.draw_out_hit_bps, 2_500); // 10/40 = 0.25 exact
    assert!(only_blitz.rationale.is_ascii());

    // With 5 mana open, behind on board, and heavy removal risk, Blitz still beats normal cast.
    let blitz_beats_normal = evaluate_blitz_cast_value(&blitz_opt, 5, true, 7, &config);
    assert_eq!(blitz_beats_normal.recommended, BlitzDecision::CastBlitzed);
    assert!(blitz_beats_normal.blitz_ev_bps > blitz_beats_normal.normal_ev_bps);

    // With low removal risk, equal cost, small attack EV, and ahead on board, normal body wins.
    let body_opt = BlitzCastOption {
        card_id: 502,
        normal_cost: 4,
        blitz_cost: 4,
        power: 6,
        toughness: 6,
        attack_ev_bps: 400,
        draw_card_value_bps: 600,
        expected_removal_risk_bps: 500,
        remaining_library: 50,
        key_outs_remaining: 1,
    };
    let normal_wins = evaluate_blitz_cast_value(&body_opt, 5, false, 4, &config);
    assert_eq!(normal_wins.recommended, BlitzDecision::CastNormal);
    assert!(normal_wins.normal_ev_bps > normal_wins.blitz_ev_bps);

    // Unaffordable in both modes holds cleanly.
    let hold = evaluate_blitz_cast_value(&blitz_opt, 1, false, 1, &config);
    assert_eq!(hold.recommended, BlitzDecision::HoldForLater);

    // End-step value ranking prefers saving a Blitzed creature from exile + drawing a card.
    let ctx = EndStepValueContext {
        available_mana: 3,
        is_opponent_end_step: true,
        behind_on_board: true,
        remaining_library: 40,
        key_outs_remaining: 12,
        opponent_threat_bps: 5_000,
    };
    let ranked = evaluate_end_step_value_candidates(
        &ctx,
        &[
            EndStepActionCandidate {
                action_id: 1,
                kind: EndStepActionKind::HoldManaPass,
                mana_cost: 0,
                base_value_bps: 400,
                cards_drawn: 0,
                avoids_exile_loss: false,
            },
            EndStepActionCandidate {
                action_id: 2,
                kind: EndStepActionKind::InstantDraw,
                mana_cost: 2,
                base_value_bps: 700,
                cards_drawn: 2,
                avoids_exile_loss: false,
            },
            EndStepActionCandidate {
                action_id: 3,
                kind: EndStepActionKind::SacrificeBlitzedForValue,
                mana_cost: 0,
                base_value_bps: 800,
                cards_drawn: 1,
                avoids_exile_loss: true,
            },
            EndStepActionCandidate {
                action_id: 4,
                kind: EndStepActionKind::InstantRemoval,
                mana_cost: 5, // too expensive: filtered out
                base_value_bps: 9_999,
                cards_drawn: 0,
                avoids_exile_loss: false,
            },
        ],
        &config,
    );
    assert_eq!(ranked.len(), 3);
    assert_eq!(ranked[0].kind, EndStepActionKind::SacrificeBlitzedForValue);
    assert!(ranked.iter().all(|e| e.action_id != 4));
    assert!(ranked[1].draw_out_hit_bps > ranked[0].draw_out_hit_bps);
}
