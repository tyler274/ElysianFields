//! Integration tests for `ef-live-ai-director`.

use ef_interactive_duel::{InteractiveSession, PlayMode};
use ef_live_ai_director::{
    AiDirectorError, BoardSnapshot, CandidateAction, DifficultyTier, LiveAiDirectorReport,
    SHOWCASE_SEED, build_decision_trace, choose_action_for_session, evaluate_action_heuristic,
    format_trace_markdown, is_lethal_action, run_live_ai_director_showcase,
    run_live_ai_director_showcase_json, search_best_action, ucb1_score,
};
use ef_mtg_bot_ai::{
    BotActionChoice, LegalActionFlags, SeatBoardSummary, evaluate_multiplayer_threats,
};
use ef_mtg_rules::{LETHAL_COMMANDER_DAMAGE, PlayerId};

fn sample_4p_seats() -> Vec<SeatBoardSummary> {
    vec![
        SeatBoardSummary {
            player: PlayerId(0),
            life: 36,
            commander_damage_dealt_max: 6,
            total_power: 10,
            creature_count: 3,
            cards_in_hand: 5,
            open_mana: 5,
            combo_pieces_in_play: 0,
            is_monarch: false,
            has_initiative: false,
            is_goaded_by: None,
        },
        SeatBoardSummary {
            player: PlayerId(1),
            life: 30,
            commander_damage_dealt_max: 4,
            total_power: 7,
            creature_count: 2,
            cards_in_hand: 7,
            open_mana: 4,
            combo_pieces_in_play: 2,
            is_monarch: true,
            has_initiative: false,
            is_goaded_by: None,
        },
        SeatBoardSummary {
            player: PlayerId(2),
            life: 40,
            commander_damage_dealt_max: 12,
            total_power: 11,
            creature_count: 3,
            cards_in_hand: 4,
            open_mana: 2,
            combo_pieces_in_play: 0,
            is_monarch: false,
            has_initiative: true,
            is_goaded_by: None,
        },
        SeatBoardSummary {
            player: PlayerId(3),
            life: 24,
            commander_damage_dealt_max: 0,
            total_power: 4,
            creature_count: 2,
            cards_in_hand: 3,
            open_mana: 1,
            combo_pieces_in_play: 0,
            is_monarch: false,
            has_initiative: false,
            is_goaded_by: None,
        },
    ]
}

fn default_4p_flags() -> LegalActionFlags {
    LegalActionFlags::ATTACK
        | LegalActionFlags::CAST_SPELL
        | LegalActionFlags::HOLD_INTERACTION
        | LegalActionFlags::NEGOTIATE_POLITICS
        | LegalActionFlags::PLAY_LAND
        | LegalActionFlags::PASS_PRIORITY
}

#[test]
fn identical_seeds_produce_bit_identical_search_results() {
    let snapshot = BoardSnapshot::from_seats(PlayerId(0), 5, sample_4p_seats(), default_4p_flags());
    let profile = DifficultyTier::Mythic.default_profile(42_4242);
    let r1 = search_best_action(&snapshot, &profile).expect("first search");
    let r2 = search_best_action(&snapshot, &profile).expect("second search");
    assert_eq!(r1, r2);
    assert_eq!(r1.search_digest, r2.search_digest);
}

#[test]
fn different_seeds_preserve_validity_and_change_digest() {
    let snapshot = BoardSnapshot::from_seats(PlayerId(0), 5, sample_4p_seats(), default_4p_flags());
    let r1 = search_best_action(&snapshot, &DifficultyTier::Standard.default_profile(101))
        .expect("seed 101");
    let r2 = search_best_action(&snapshot, &DifficultyTier::Standard.default_profile(202))
        .expect("seed 202");
    assert_ne!(r1.search_digest, r2.search_digest);
    assert!(r1.nodes_expanded <= r1.max_nodes_budget);
    assert!(r2.nodes_expanded <= r2.max_nodes_budget);
}

#[test]
fn all_five_difficulty_tiers_validate_and_search_cleanly() {
    let snapshot = BoardSnapshot::from_seats(PlayerId(0), 4, sample_4p_seats(), default_4p_flags());
    assert_eq!(DifficultyTier::ALL.len(), 5);
    for tier in DifficultyTier::ALL {
        let profile = tier.default_profile(SHOWCASE_SEED);
        profile.validate().expect("default profile valid");
        let result = search_best_action(&snapshot, &profile).expect("tier search succeeds");
        assert!(result.nodes_expanded >= 1);
        assert!(result.nodes_expanded <= profile.max_nodes);
        assert_eq!(result.depth_reached, profile.search_depth);
        assert!(result.ranked_lines.len() <= profile.beam_width);
        assert_ne!(result.search_digest, 0);
    }
}

#[test]
fn higher_tiers_never_blunder_and_have_sharper_depth_budget() {
    let novice = DifficultyTier::Novice.default_profile(7);
    let standard = DifficultyTier::Standard.default_profile(7);
    let spike = DifficultyTier::Spike.default_profile(7);
    let mythic = DifficultyTier::Mythic.default_profile(7);
    assert!(novice.search_depth < standard.search_depth);
    assert!(standard.search_depth < spike.search_depth);
    assert!(spike.search_depth < mythic.search_depth);
    assert!(novice.max_nodes < standard.max_nodes);
    assert!(standard.max_nodes < spike.max_nodes);
    assert!(spike.max_nodes < mythic.max_nodes);
    assert_eq!(spike.blunder_budget, 0.0);
    assert_eq!(mythic.blunder_budget, 0.0);

    let snapshot = BoardSnapshot::from_seats(PlayerId(0), 5, sample_4p_seats(), default_4p_flags());
    for seed in 0..20 {
        let res = search_best_action(&snapshot, &DifficultyTier::Spike.default_profile(seed))
            .expect("spike search");
        assert!(!res.blunder_triggered);
        let res_m = search_best_action(&snapshot, &DifficultyTier::Mythic.default_profile(seed))
            .expect("mythic search");
        assert!(!res_m.blunder_triggered);
    }
}

#[test]
fn novice_blunder_budget_can_trigger_deterministically() {
    let snapshot = BoardSnapshot::from_seats(PlayerId(0), 5, sample_4p_seats(), default_4p_flags());
    let mut saw_blunder = false;
    for seed in 0..40 {
        let profile = DifficultyTier::Novice.default_profile(seed);
        let res = search_best_action(&snapshot, &profile).expect("novice search");
        if res.blunder_triggered {
            saw_blunder = true;
            assert!(res.chosen_reason.starts_with("blunder_budget:"));
            break;
        }
    }
    assert!(
        saw_blunder,
        "expected novice blunder budget to trigger across 40 seeds"
    );
}

#[test]
fn lethal_life_damage_is_detected_and_prioritized() {
    let mut snapshot =
        BoardSnapshot::from_seats(PlayerId(0), 6, sample_4p_seats(), default_4p_flags());
    snapshot.candidate_actions = vec![
        CandidateAction {
            action_id: "draw_cards".to_owned(),
            choice: BotActionChoice::CastSpell,
            target_player: None,
            mana_cost: 3,
            card_delta: 3,
            damage_to_target: 0,
            commander_damage_to_target: 0,
            life_delta_self: 0,
            disrupts_combo: false,
            casts_commander: false,
            political_favor_delta: 0,
            label: "Draw Three".to_owned(),
        },
        CandidateAction {
            action_id: "lethal_attack_p3".to_owned(),
            choice: BotActionChoice::AttackTarget,
            target_player: Some(PlayerId(3)),
            mana_cost: 0,
            card_delta: 0,
            damage_to_target: 24,
            commander_damage_to_target: 0,
            life_delta_self: 0,
            disrupts_combo: false,
            casts_commander: false,
            political_favor_delta: -1,
            label: "Lethal Swing on Player 3".to_owned(),
        },
    ];
    assert!(is_lethal_action(&snapshot, &snapshot.candidate_actions[1]));
    assert!(!is_lethal_action(&snapshot, &snapshot.candidate_actions[0]));

    for tier in [
        DifficultyTier::Standard,
        DifficultyTier::Spike,
        DifficultyTier::Mythic,
        DifficultyTier::CommanderPolitician,
    ] {
        let res = search_best_action(&snapshot, &tier.default_profile(99)).expect("lethal search");
        assert!(res.lethal_found);
        assert_eq!(res.chosen_action.action_id, "lethal_attack_p3");
        assert!(res.ranked_lines[0].is_lethal_line);
    }
}

#[test]
fn lethal_commander_damage_21_rule_is_detected() {
    let mut snapshot =
        BoardSnapshot::from_seats(PlayerId(0), 7, sample_4p_seats(), default_4p_flags());
    snapshot.commander_damage_taken.insert(PlayerId(2), 14);
    let swing = CandidateAction {
        action_id: "cmdr_lethal_p2".to_owned(),
        choice: BotActionChoice::AttackTarget,
        target_player: Some(PlayerId(2)),
        mana_cost: 0,
        card_delta: 0,
        damage_to_target: 7,
        commander_damage_to_target: LETHAL_COMMANDER_DAMAGE - 14,
        life_delta_self: 0,
        disrupts_combo: false,
        casts_commander: false,
        political_favor_delta: -2,
        label: "Commander Lethal on Player 2".to_owned(),
    };
    assert!(is_lethal_action(&snapshot, &swing));

    snapshot.candidate_actions = vec![
        CandidateAction::simple("pass", BotActionChoice::PassPriority, None, "Pass"),
        swing,
    ];
    let res = search_best_action(&snapshot, &DifficultyTier::Mythic.default_profile(55))
        .expect("commander lethal search");
    assert!(res.lethal_found);
    assert_eq!(res.chosen_action.action_id, "cmdr_lethal_p2");
}

#[test]
fn commander_tax_penalizes_repeated_casts() {
    let mut low_tax =
        BoardSnapshot::from_seats(PlayerId(0), 5, sample_4p_seats(), default_4p_flags());
    low_tax.available_mana = 7;
    low_tax.max_mana = 7;

    let mut high_tax = low_tax.clone();
    high_tax.commander_casts_from_zone.insert(PlayerId(0), 2); // +4 tax (CR 903.8)
    assert_eq!(high_tax.commander_tax_for(PlayerId(0)), 4);

    let cast_cmdr = CandidateAction {
        action_id: "cast_commander".to_owned(),
        choice: BotActionChoice::CastSpell,
        target_player: Some(PlayerId(1)),
        mana_cost: 3,
        card_delta: 1,
        damage_to_target: 0,
        commander_damage_to_target: 0,
        life_delta_self: 0,
        disrupts_combo: false,
        casts_commander: true,
        political_favor_delta: 0,
        label: "Cast Commander".to_owned(),
    };
    let profile = DifficultyTier::Spike.default_profile(12);
    let threats =
        evaluate_multiplayer_threats(PlayerId(0), profile.preferred_archetype, &low_tax.seats);
    let (low_bd, _) = evaluate_action_heuristic(&low_tax, &cast_cmdr, &profile, &threats);
    let (high_bd, _) = evaluate_action_heuristic(&high_tax, &cast_cmdr, &profile, &threats);
    assert!(high_bd.commander_tax_penalty < low_bd.commander_tax_penalty);
    assert!(high_bd.total < low_bd.total);
}

#[test]
fn commander_politician_identifies_combo_threat_and_values_politics() {
    let snapshot = BoardSnapshot::from_seats(PlayerId(0), 5, sample_4p_seats(), default_4p_flags());
    let profile = DifficultyTier::CommanderPolitician.default_profile(2026);
    let res = search_best_action(&snapshot, &profile).expect("politician search");
    assert_eq!(res.threat_report.highest_threat, Some(PlayerId(1)));
    assert!(
        matches!(
            res.chosen_action.choice,
            BotActionChoice::NegotiatePolitics | BotActionChoice::HoldInteraction
        ),
        "expected political or combo-respecting action, got {:?}",
        res.chosen_action.choice
    );
}

#[test]
fn goad_restriction_excludes_goader_from_generated_attacks() {
    let mut seats = sample_4p_seats();
    seats[0].is_goaded_by = Some(PlayerId(2));
    let snapshot = BoardSnapshot::from_seats(PlayerId(0), 4, seats, LegalActionFlags::ATTACK);
    let profile = DifficultyTier::Spike.default_profile(33);
    let res = search_best_action(&snapshot, &profile).expect("goaded attack search");
    assert!(!res.threat_report.goad_forced_non_source_targets.is_empty());
    assert!(
        !res.threat_report
            .goad_forced_non_source_targets
            .contains(&PlayerId(2))
    );
    assert_ne!(res.chosen_action.target_player, Some(PlayerId(2)));
}

#[test]
fn hard_node_budget_is_strictly_enforced() {
    let snapshot = BoardSnapshot::from_seats(PlayerId(0), 5, sample_4p_seats(), default_4p_flags());
    for budget in [1_usize, 3, 7, 15, 64] {
        let profile = DifficultyTier::Mythic
            .default_profile(19)
            .with_max_nodes(budget)
            .expect("valid budget");
        let res = search_best_action(&snapshot, &profile).expect("bounded search");
        assert!(
            res.nodes_expanded <= budget,
            "expanded {} > budget {budget}",
            res.nodes_expanded
        );
    }
}

#[test]
fn ucb1_returns_infinity_for_unvisited_and_rewards_higher_mean() {
    assert!(ucb1_score(0.0, 10, 0, 1.414).is_infinite());
    let low = ucb1_score(10.0, 20, 5, 1.414);
    let high = ucb1_score(25.0, 20, 5, 1.414);
    assert!(high > low);
    let less_visited = ucb1_score(10.0, 40, 2, 1.414);
    let more_visited = ucb1_score(10.0, 40, 20, 1.414);
    assert!(less_visited > more_visited);
}

#[test]
fn explainability_trace_invariants_hold() {
    let snapshot = BoardSnapshot::from_seats(PlayerId(0), 5, sample_4p_seats(), default_4p_flags());
    let profile = DifficultyTier::Spike.default_profile(777);
    let res = search_best_action(&snapshot, &profile).expect("spike search");
    let trace = build_decision_trace(&snapshot, &res, profile.tier, 3);

    assert_eq!(trace.tier, DifficultyTier::Spike);
    assert_eq!(trace.selected_action_id, res.chosen_action.action_id);
    assert!(trace.top_k_lines.len() <= 3);
    assert!(!trace.top_k_lines.is_empty());
    assert_eq!(trace.top_k_lines[0].rank, 1);
    assert_eq!(trace.top_k_lines[0].delta_from_best, 0.0);
    for line in trace.top_k_lines.iter().skip(1) {
        assert!(line.delta_from_best <= 0.0);
    }
    assert_eq!(trace.threat_attributions.len(), 3);
    let share_sum: f64 = trace
        .threat_attributions
        .iter()
        .map(|t| t.share_percent)
        .sum();
    assert!((share_sum - 100.0).abs() < 1e-6);
    assert!(!trace.counterplay_tips.is_empty());
    assert!(!trace.narrative.is_empty());
    assert_ne!(trace.trace_digest, 0);

    let md = format_trace_markdown(&trace);
    assert!(md.contains("Top Candidate Lines"));
    assert!(md.contains("Threat Attribution"));
    assert!(md.contains("Counterplay Tips"));
}

#[test]
fn error_paths_reject_invalid_snapshots_and_profiles() {
    let empty = BoardSnapshot::from_seats(PlayerId(0), 1, Vec::new(), default_4p_flags());
    assert!(matches!(
        search_best_action(&empty, &DifficultyTier::Standard.default_profile(1)),
        Err(AiDirectorError::EmptySeats)
    ));

    let missing_eval =
        BoardSnapshot::from_seats(PlayerId(99), 1, sample_4p_seats(), default_4p_flags());
    assert!(matches!(
        search_best_action(&missing_eval, &DifficultyTier::Standard.default_profile(1)),
        Err(AiDirectorError::MissingEvaluator {
            evaluator: PlayerId(99)
        })
    ));

    let mut dup_seats = sample_4p_seats();
    dup_seats[1].player = PlayerId(0);
    let dup_snap = BoardSnapshot::from_seats(PlayerId(0), 1, dup_seats, default_4p_flags());
    assert!(matches!(
        search_best_action(&dup_snap, &DifficultyTier::Standard.default_profile(1)),
        Err(AiDirectorError::DuplicateSeat { seat: PlayerId(0) })
    ));

    let zero_nodes = DifficultyTier::Standard
        .default_profile(1)
        .with_max_nodes(0);
    assert!(matches!(
        zero_nodes,
        Err(AiDirectorError::ZeroSearchBudget { .. })
    ));

    let mut bad_blunder = DifficultyTier::Standard.default_profile(1);
    bad_blunder.blunder_budget = 1.5;
    assert!(matches!(
        bad_blunder.validate(),
        Err(AiDirectorError::InvalidProfile { .. })
    ));

    let mut nan_weight = DifficultyTier::Standard.default_profile(1);
    nan_weight.weights.lethality = f64::NAN;
    assert!(matches!(
        nan_weight.validate(),
        Err(AiDirectorError::InvalidProfile { .. })
    ));
}

#[test]
fn bridges_live_interactive_duel_commander_session() {
    let mut session =
        InteractiveSession::new(PlayMode::Commander, SHOWCASE_SEED).expect("commander session");
    let profile = DifficultyTier::Spike.default_profile(SHOWCASE_SEED);
    let (action_id, result) =
        choose_action_for_session(&session, &profile).expect("choose legal action");
    assert!(
        session
            .legal_actions()
            .iter()
            .any(|a| a.action_id == action_id)
    );
    assert!(result.nodes_expanded <= profile.max_nodes);
    let outcome = session.apply_action(&action_id).expect("apply AI action");
    assert_eq!(outcome.action_id, action_id);
}

#[test]
fn showcase_passes_all_checks_and_is_deterministic() {
    let first = run_live_ai_director_showcase();
    let second = run_live_ai_director_showcase();
    assert_eq!(first, second);
    assert!(first.all_checks_passed);
    assert_eq!(first.tiers_evaluated, 5);
    assert_eq!(first.commander_4p_top_threat, Some(PlayerId(1)));
    assert_eq!(first.interactive_session_mode, "commander");
    assert!(first.interactive_actions_applied > 0);
    assert_eq!(first.playtest_pods_played, 4);
    assert!(first.total_nodes_expanded > 0);
    assert_ne!(first.report_digest, 0);
    assert!(!first.sample_trace.counterplay_tips.is_empty());
}

#[test]
fn showcase_json_round_trips_cleanly() {
    let json = run_live_ai_director_showcase_json().expect("serialize showcase json");
    let decoded: LiveAiDirectorReport =
        serde_json::from_str(&json).expect("deserialize showcase json");
    assert_eq!(decoded, run_live_ai_director_showcase());
}

#[test]
fn tier_serde_round_trip_covers_all_variants() {
    for tier in DifficultyTier::ALL {
        let enc = serde_json::to_string(&tier).expect("encode tier");
        let dec: DifficultyTier = serde_json::from_str(&enc).expect("decode tier");
        assert_eq!(tier, dec);
    }
}
