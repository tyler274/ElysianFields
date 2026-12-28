//! Clean-room E2E tests for exact hypergeometric outs, keyword-complete multi-ply
//! combat lookahead, and instant-speed stack response heuristics.

#![forbid(unsafe_code)]

use ef_mtg_bot_ai::{
    CombatCreatureProfile, CombatKeywordSet, LibraryOutsSummary, StackResponseAction,
    StackResponseContext, StackThreatKind, compute_library_outs_odds, evaluate_multi_ply_combat,
    evaluate_stack_response, hypergeom_at_least_one_clamped, resolve_combat_exchange,
    select_best_block_assignment, validate_block_assignment,
};

fn creature(
    id: u64,
    power: i32,
    toughness: i32,
    mana_value: u32,
    keywords: CombatKeywordSet,
) -> CombatCreatureProfile {
    CombatCreatureProfile {
        id,
        power,
        toughness,
        damage_marked: 0,
        mana_value,
        is_commander: false,
        tapped: false,
        can_attack: true,
        keywords,
    }
}

#[test]
fn g148_hypergeom_exact_values_and_large_n_overflow_safety() {
    // Closed-form exact check: N=10, K=3, n=2 => P(X=0) = C(7,2)/C(10,2) = 21/45 = 7/15.
    // Therefore P(X>=1) = 8/15 = 0.5333333333...
    let p_small = hypergeom_at_least_one_clamped(10, 3, 2);
    assert!(
        (p_small - (8.0 / 15.0)).abs() < 1e-12,
        "expected 8/15, got {p_small}"
    );

    // Classic MTG check: 60-card deck, 4 copies, draw 7 => 1 - C(56,7)/C(60,7).
    let expected_4_in_60 = 1.0
        - (56.0 * 55.0 * 54.0 * 53.0 * 52.0 * 51.0 * 50.0)
            / (60.0 * 59.0 * 58.0 * 57.0 * 56.0 * 55.0 * 54.0);
    let actual_4_in_60 = hypergeom_at_least_one_clamped(60, 4, 7);
    assert!(
        (actual_4_in_60 - expected_4_in_60).abs() < 1e-12,
        "expected {expected_4_in_60}, got {actual_4_in_60}"
    );

    // Large population stress: zero overflow, zero NaN/Inf, clamped [0.0, 1.0].
    for &(n, k, d) in &[
        (10_000, 3_500, 200),
        (50_000, 1_000, 500),
        (0, 5, 3),
        (20, 0, 5),
        (20, 5, 0),
        (20, 99, 5),
        (20, 5, 99),
    ] {
        let p = hypergeom_at_least_one_clamped(n, k, d);
        assert!(p.is_finite(), "non-finite p for ({n},{k},{d})");
        assert!((0.0..=1.0).contains(&p), "out-of-range p={p}");
    }
    assert_eq!(hypergeom_at_least_one_clamped(0, 5, 3), 0.0);
    assert_eq!(hypergeom_at_least_one_clamped(20, 99, 5), 1.0);
    assert_eq!(hypergeom_at_least_one_clamped(20, 5, 99), 1.0);

    // Aggregate zero-peeking library summary strictly monotonic in outs and draws.
    let summary = LibraryOutsSummary {
        remaining_library: 80,
        land_outs: 28,
        removal_outs: 6,
        board_wipe_outs: 2,
        counterspell_outs: 4,
        threat_outs: 10,
    };
    let d1 = compute_library_outs_odds(&summary, 1);
    let d3 = compute_library_outs_odds(&summary, 3);
    assert!(d1.land_hit_prob > d1.threat_hit_prob);
    assert!(d1.threat_hit_prob > d1.removal_hit_prob);
    assert!(d1.removal_hit_prob > d1.counter_hit_prob);
    assert!(d1.counter_hit_prob > d1.wipe_hit_prob);
    assert!(d3.removal_hit_prob > d1.removal_hit_prob);
    assert!((d3.expected_removal - (3.0 * 6.0 / 80.0)).abs() < 1e-12);
}

#[test]
fn g148_all_nine_keywords_combat_legality_and_two_step_resolution() {
    let flyer = creature(
        1,
        3,
        2,
        3,
        CombatKeywordSet {
            flying: true,
            ..Default::default()
        },
    );
    let ground = creature(2, 4, 4, 3, CombatKeywordSet::default());
    let reacher = creature(
        3,
        2,
        4,
        3,
        CombatKeywordSet {
            reach: true,
            ..Default::default()
        },
    );
    assert!(!validate_block_assignment(&flyer, &[&ground]));
    assert!(validate_block_assignment(&flyer, &[&reacher]));

    // Menace requires >= 2 blockers.
    let menace = creature(
        4,
        4,
        3,
        4,
        CombatKeywordSet {
            menace: true,
            ..Default::default()
        },
    );
    let g2 = creature(5, 2, 2, 2, CombatKeywordSet::default());
    assert!(!validate_block_assignment(&menace, &[&ground]));
    assert!(validate_block_assignment(&menace, &[&ground, &g2]));
    assert!(!validate_block_assignment(&menace, &[&ground, &ground]));

    // First strike kills blocker before regular damage step.
    let fs_att = creature(
        6,
        3,
        1,
        2,
        CombatKeywordSet {
            first_strike: true,
            ..Default::default()
        },
    );
    let reg_blk = creature(7, 5, 3, 4, CombatKeywordSet::default());
    let fs_out = resolve_combat_exchange(&fs_att, &[&reg_blk]);
    assert!(!fs_out.attacker_died);
    assert_eq!(fs_out.dead_blocker_ids, vec![7]);

    // Double strike + Trample + Lifelink: first strike kills 2/2 blocker with 1 trample spillover,
    // regular step tramples all 3 power to defender, Lifelink gains all 6 life!
    let ds_trample_ll = creature(
        8,
        3,
        3,
        5,
        CombatKeywordSet {
            double_strike: true,
            trample: true,
            lifelink: true,
            ..Default::default()
        },
    );
    let chump = creature(9, 2, 2, 2, CombatKeywordSet::default());
    let ds_out = resolve_combat_exchange(&ds_trample_ll, &[&chump]);
    assert!(!ds_out.attacker_died);
    assert_eq!(ds_out.dead_blocker_ids, vec![9]);
    assert_eq!(ds_out.damage_to_defender, 4);
    assert_eq!(ds_out.attacker_life_gained, 6);

    // Deathtouch + Trample: assigns only 1 damage per blocker, tramples rest over!
    let dt_trample = creature(
        10,
        5,
        3,
        4,
        CombatKeywordSet {
            deathtouch: true,
            trample: true,
            ..Default::default()
        },
    );
    let wall = creature(11, 1, 8, 4, CombatKeywordSet::default());
    let dt_out = resolve_combat_exchange(&dt_trample, &[&wall]);
    assert!(!dt_out.attacker_died);
    assert_eq!(dt_out.dead_blocker_ids, vec![11]);
    assert_eq!(dt_out.damage_to_defender, 4);

    // Vigilance keeps attacker untapped for Ply 2 blocking.
    let vig = creature(
        12,
        4,
        4,
        4,
        CombatKeywordSet {
            vigilance: true,
            ..Default::default()
        },
    );
    let vig_out = resolve_combat_exchange(&vig, &[]);
    assert!(vig_out.attacker_remains_untapped);
    assert_eq!(vig_out.damage_to_defender, 4);
}

#[test]
fn g148_multi_ply_combat_beats_naive_attack_all_and_is_deterministic() {
    // Holding back a 3/3 defender avoids a lethal 6-power crackback when opp is at 10 life.
    let my_creatures = vec![
        creature(1, 3, 3, 3, CombatKeywordSet::default()),
        creature(2, 2, 2, 2, CombatKeywordSet::default()),
    ];
    let opp_creatures = vec![creature(10, 6, 6, 5, CombatKeywordSet::default())];

    let smart_plan = evaluate_multi_ply_combat(&my_creatures, &opp_creatures, 15, 6, 0, 2);
    assert!(smart_plan.attacker_ids.is_empty());

    // Compare explicitly against naive attack-all EV: swinging into a 6/6 loses board + dies to crackback.
    let all_in_crackback = select_best_block_assignment(&opp_creatures, &[], 6, 0);
    assert!(!all_in_crackback.prevents_lethal);

    // Determinism check: identical inputs produce bit-exact plans.
    let smart_plan_2 = evaluate_multi_ply_combat(&my_creatures, &opp_creatures, 15, 6, 0, 2);
    assert_eq!(smart_plan, smart_plan_2);

    // Lethal commander damage detection (17 prior + 4 unblockable flyer = 21 lethal!).
    let mut cmd_flyer = creature(
        20,
        4,
        4,
        4,
        CombatKeywordSet {
            flying: true,
            ..Default::default()
        },
    );
    cmd_flyer.is_commander = true;
    let lethal_plan = evaluate_multi_ply_combat(&[cmd_flyer], &opp_creatures, 35, 5, 17, 2);
    assert!(lethal_plan.is_lethal);
    assert_eq!(lethal_plan.attacker_ids, vec![20]);
    assert_eq!(lethal_plan.projected_commander_damage, 4);

    // Vigilance attacker safely attacks even when facing lethal crackback because it stays up to block.
    let my_vig = vec![creature(
        30,
        3,
        6,
        4,
        CombatKeywordSet {
            vigilance: true,
            flying: true,
            ..Default::default()
        },
    )];
    let opp_ground_6 = vec![creature(31, 6, 4, 4, CombatKeywordSet::default())];
    let vig_plan = evaluate_multi_ply_combat(&my_vig, &opp_ground_6, 20, 6, 0, 2);
    assert_eq!(vig_plan.attacker_ids, vec![30]);
    assert_eq!(vig_plan.counter_swing_damage_taken, 0);
}

#[test]
fn g148_stack_response_holds_interaction_for_high_threat_and_taps_out_safely() {
    let hold_ctx = StackResponseContext {
        threat_kind: StackThreatKind::ComboWinPiece,
        opponent_lethal_threat_prob: 0.72,
        remaining_library: 60,
        answer_outs_remaining: 2,
        draws_until_next_window: 1,
        available_mana: 4,
        interaction_mana_cost: 2,
        sorcery_speed_play_ev_bps: 6_500,
        has_instant_interaction_in_hand: true,
        at_stack_decision: false,
    };
    let hold_dec = evaluate_stack_response(&hold_ctx);
    assert_eq!(hold_dec.action, StackResponseAction::HoldInteraction);
    assert_eq!(hold_dec.mana_to_hold, 2);
    assert!(hold_dec.rationale.is_ascii());

    let stack_now_ctx = StackResponseContext {
        at_stack_decision: true,
        threat_kind: StackThreatKind::LethalSpellOrBurn,
        ..hold_ctx
    };
    let stack_dec = evaluate_stack_response(&stack_now_ctx);
    assert_eq!(stack_dec.action, StackResponseAction::RespondNow);

    // Low threat probability + many backup answers => safe to tap out on main phase.
    let tapout_ctx = StackResponseContext {
        threat_kind: StackThreatKind::UtilityOrCantrip,
        opponent_lethal_threat_prob: 0.08,
        remaining_library: 40,
        answer_outs_remaining: 15,
        draws_until_next_window: 2,
        available_mana: 4,
        interaction_mana_cost: 2,
        sorcery_speed_play_ev_bps: 7_000,
        has_instant_interaction_in_hand: true,
        at_stack_decision: false,
    };
    let tapout_dec = evaluate_stack_response(&tapout_ctx);
    assert_eq!(tapout_dec.action, StackResponseAction::TapOutMainPhase);
    assert_eq!(tapout_dec.mana_to_hold, 0);

    // NaN/Inf threat probability is sanitized cleanly to 0.0.
    let nan_ctx = StackResponseContext {
        opponent_lethal_threat_prob: f64::NAN,
        ..hold_ctx
    };
    let nan_dec = evaluate_stack_response(&nan_ctx);
    assert!(nan_dec.threat_probability.is_finite());
    assert_eq!(nan_dec.threat_probability, 0.0);
}
