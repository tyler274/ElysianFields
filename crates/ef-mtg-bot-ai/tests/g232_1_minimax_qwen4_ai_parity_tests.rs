//! Comprehensive clean-room parity scenarios for bounded alpha-beta minimax search
//! and the opt-in localhost Qwen-4 tactical adapter with fail-closed fallback.

use std::time::Instant;

use ef_mtg_bot_ai::{
    AiDecisionSource, AiStepExecutor, AiStepRequest, COMMANDER_LETHAL_DAMAGE, CreatureKeywords,
    DEFAULT_QWEN4_ENDPOINT, DEFAULT_QWEN4_MODEL_ID, LETHAL_SCORE, MinimaxBot, MinimaxQwen4Bot,
    MinimaxSearchConfig, OfflineQwen4Backend, Qwen4AdapterConfig, Qwen4BackendError,
    Qwen4TacticalBackend, Qwen4TacticalRequest, TacticalAction, TacticalBoardState,
    TacticalPermanent, TacticalStackItem, TacticalTarget, apply_tactical_action,
    effective_mana_cost, evaluate_board, is_localhost_loopback_url, is_looping_action,
    parse_qwen4_response_envelope, score_target_choice, search_minimax,
    search_minimax_with_generator, validate_forced_blocks, verify_rollback_invariant,
};
use ef_mtg_rules::PlayerId;

const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);

struct StubBackend {
    result: Result<String, Qwen4BackendError>,
}

impl Qwen4TacticalBackend for StubBackend {
    fn rank_actions(
        &self,
        _request: &Qwen4TacticalRequest,
        _config: &Qwen4AdapterConfig,
    ) -> Result<String, Qwen4BackendError> {
        self.result.clone()
    }
}

fn spell(id: &str, cost: u32, value_bps: i32) -> TacticalAction {
    TacticalAction::CastSpell {
        action_id: id.to_owned(),
        mana_cost: cost,
        alternate_cost: None,
        cost_reduction: 0,
        cost_increase: 0,
        value_bps,
        targets: Vec::new(),
        target_amounts: Vec::new(),
        draw_cards: 0,
        life_delta_self: 0,
        life_delta_opp: 0,
        damage_to_opp: 0,
        remove_permanent_id: None,
        counter_stack_id: None,
        trigger_ev_bps: 0,
    }
}

#[test]
fn scenario_01_snapshot_rollback_invariant_is_bit_exact() {
    let mut state = TacticalBoardState::two_player(P1, 20, P2, 20, 6);
    state.permanents.push(TacticalPermanent::creature(
        10,
        P1,
        "Vanguard",
        3,
        3,
        CreatureKeywords::FLYING,
    ));
    let action = TacticalAction::CastSpell {
        action_id: "burn_and_draw".to_owned(),
        mana_cost: 3,
        alternate_cost: None,
        cost_reduction: 0,
        cost_increase: 0,
        value_bps: 200,
        targets: vec![TacticalTarget::Player(P2)],
        target_amounts: vec![(TacticalTarget::Player(P2), 3)],
        draw_cards: 1,
        life_delta_self: 0,
        life_delta_opp: 0,
        damage_to_opp: 3,
        remove_permanent_id: None,
        counter_stack_id: None,
        trigger_ev_bps: 50,
    };
    let check = verify_rollback_invariant(&state, P1, &action);
    assert!(check.ok);
    assert_ne!(check.pre_hash, check.post_hash);
    assert_eq!(check.pre_hash, check.restored_hash);
}

#[test]
fn scenario_02_anti_loop_prunes_repeated_zero_cost_ability() {
    let mut state = TacticalBoardState::two_player(P1, 20, P2, 20, 4);
    state.permanents.push(TacticalPermanent::creature(
        1,
        P1,
        "LoopEngine",
        1,
        1,
        CreatureKeywords::NONE,
    ));
    let loop_act = TacticalAction::ActivateAbility {
        action_id: "spin".to_owned(),
        source_id: 1,
        mana_cost: 0,
        value_bps: 250,
        target: None,
        repeatable: true,
    };
    state.action_history.push(loop_act.action_signature());
    assert!(is_looping_action(&state, &loop_act, 1));

    let candidates = vec![loop_act, spell("progress", 2, 180)];
    let decision = search_minimax(&state, &candidates, &[], &MinimaxSearchConfig::default());
    assert_eq!(decision.selected_index, 1);
    assert_eq!(decision.stats.loop_pruned, 1);
}

#[test]
fn scenario_03_anti_loop_never_prunes_pass_priority() {
    let mut state = TacticalBoardState::two_player(P1, 20, P2, 20, 0);
    state.action_history.push("pass_priority".to_owned());
    state.action_history.push("pass_priority".to_owned());
    assert!(!is_looping_action(&state, &TacticalAction::PassPriority, 1));
}

#[test]
fn scenario_04_triggered_ability_ev_breaks_tie() {
    let state = TacticalBoardState::two_player(P1, 20, P2, 20, 5);
    let plain = spell("plain_spell", 3, 200);
    let mut trigger_spell = spell("trigger_spell", 3, 200);
    if let TacticalAction::CastSpell {
        ref mut trigger_ev_bps,
        ..
    } = trigger_spell
    {
        *trigger_ev_bps = 450;
    }
    let decision = search_minimax(
        &state,
        &[plain, trigger_spell],
        &[],
        &MinimaxSearchConfig::default(),
    );
    assert_eq!(decision.selected_index, 1);
}

#[test]
fn scenario_05_modal_choice_picks_highest_ev_mode() {
    let mut state = TacticalBoardState::two_player(P1, 20, P2, 20, 4);
    state.permanents.push(TacticalPermanent::creature(
        20,
        P2,
        "Titan",
        6,
        6,
        CreatureKeywords::TRAMPLE,
    ));
    let mode_gain = TacticalAction::ChooseModal {
        action_id: "charm".to_owned(),
        mode_index: 0,
        mode_label: "gain_3_life".to_owned(),
        mana_cost: 2,
        value_bps: 120,
        target: Some(TacticalTarget::Player(P1)),
    };
    let mode_target_opp = TacticalAction::ChooseModal {
        action_id: "charm".to_owned(),
        mode_index: 1,
        mode_label: "remove_titan".to_owned(),
        mana_cost: 2,
        value_bps: 300,
        target: Some(TacticalTarget::Permanent(20)),
    };
    let decision = search_minimax(
        &state,
        &[mode_gain, mode_target_opp],
        &[],
        &MinimaxSearchConfig::default(),
    );
    assert_eq!(decision.selected_index, 1);
}

#[test]
fn scenario_06_targeting_prefers_opponent_permanent_over_own() {
    let mut state = TacticalBoardState::two_player(P1, 20, P2, 20, 3);
    state.permanents.push(TacticalPermanent::creature(
        1,
        P1,
        "Ally",
        3,
        3,
        CreatureKeywords::NONE,
    ));
    state.permanents.push(TacticalPermanent::creature(
        2,
        P2,
        "Threat",
        4,
        4,
        CreatureKeywords::FLYING,
    ));
    let own_score = score_target_choice(&state, P1, TacticalTarget::Permanent(1), 1);
    let opp_score = score_target_choice(&state, P1, TacticalTarget::Permanent(2), 1);
    assert!(own_score < 0);
    assert!(opp_score > 0);
    assert!(opp_score > own_score);
}

#[test]
fn scenario_07_targeting_stack_counter_prioritizes_high_value_threat() {
    let mut state = TacticalBoardState::two_player(P1, 20, P2, 20, 3);
    state.stack.push(TacticalStackItem {
        id: 100,
        controller: P2,
        spell_label: "MinorCantrip".to_owned(),
        mana_value: 1,
        value_bps: 150,
        stolen_from: None,
        is_counterspell: false,
        target_priority_bps: 50,
        target_id: None,
    });
    state.stack.push(TacticalStackItem {
        id: 101,
        controller: P2,
        spell_label: "GameFinisher".to_owned(),
        mana_value: 7,
        value_bps: 900,
        stolen_from: None,
        is_counterspell: false,
        target_priority_bps: 400,
        target_id: None,
    });
    let low = score_target_choice(&state, P1, TacticalTarget::StackItem(100), 1);
    let high = score_target_choice(&state, P1, TacticalTarget::StackItem(101), 1);
    assert!(high > low);
}

#[test]
fn scenario_08_targeting_amount_scales_and_spots_lethal_face_burn() {
    let state = TacticalBoardState::two_player(P1, 20, P2, 4, 3);
    let chip = score_target_choice(&state, P1, TacticalTarget::Player(P2), 2);
    let lethal = score_target_choice(&state, P1, TacticalTarget::Player(P2), 4);
    assert!(lethal > chip + 1_000_000);
}

#[test]
fn scenario_09_steal_and_cast_spell_from_stack() {
    let mut state = TacticalBoardState::two_player(P1, 20, P2, 20, 5);
    state.stack.push(TacticalStackItem {
        id: 50,
        controller: P2,
        spell_label: "TimeWarpLike".to_owned(),
        mana_value: 5,
        value_bps: 1_200,
        stolen_from: None,
        is_counterspell: false,
        target_priority_bps: 300,
        target_id: Some(2),
    });
    let steal = TacticalAction::StealAndCastSpell {
        action_id: "commandeer".to_owned(),
        stack_item_id: 50,
        mana_cost: 4,
        new_target: Some(TacticalTarget::Permanent(1)),
        value_bps: 400,
    };
    let decision = search_minimax(
        &state,
        &[TacticalAction::PassPriority, steal],
        &[],
        &MinimaxSearchConfig::default(),
    );
    assert_eq!(decision.selected_index, 1);
    assert!(apply_tactical_action(
        &mut state,
        P1,
        &decision.selected_action
    ));
    assert_eq!(state.stack[0].controller, P1);
    assert_eq!(state.stack[0].stolen_from, Some(P2));
}

#[test]
fn scenario_10_alternate_cost_and_cost_modifiers_are_honored() {
    assert_eq!(effective_mana_cost(7, None, 2, 1), 6);
    assert_eq!(effective_mana_cost(7, Some(2), 1, 0), 1);
    assert_eq!(effective_mana_cost(2, None, 5, 0), 0);

    let state = TacticalBoardState::two_player(P1, 20, P2, 20, 2);
    let expensive = spell("too_expensive", 6, 900);
    let alt_affordable = TacticalAction::CastSpell {
        action_id: "evoke_or_alt".to_owned(),
        mana_cost: 6,
        alternate_cost: Some(2),
        cost_reduction: 1,
        cost_increase: 1,
        value_bps: 650,
        targets: Vec::new(),
        target_amounts: Vec::new(),
        draw_cards: 1,
        life_delta_self: 0,
        life_delta_opp: 0,
        damage_to_opp: 0,
        remove_permanent_id: None,
        counter_stack_id: None,
        trigger_ev_bps: 0,
    };
    let decision = search_minimax(
        &state,
        &[expensive, alt_affordable],
        &[],
        &MinimaxSearchConfig::default(),
    );
    assert_eq!(decision.selected_index, 1);
}

#[test]
fn scenario_11_copy_permanent_and_copy_stack_spell() {
    let mut state = TacticalBoardState::two_player(P1, 20, P2, 20, 6);
    state.permanents.push(TacticalPermanent::creature(
        7,
        P2,
        "ApexDragon",
        5,
        5,
        CreatureKeywords::FLYING.union(CreatureKeywords::TRAMPLE),
    ));
    state.stack.push(TacticalStackItem {
        id: 88,
        controller: P1,
        spell_label: "BigSpell".to_owned(),
        mana_value: 4,
        value_bps: 800,
        stolen_from: None,
        is_counterspell: false,
        target_priority_bps: 0,
        target_id: None,
    });
    let copy_perm = TacticalAction::CopySpellOrPermanent {
        action_id: "clone_dragon".to_owned(),
        source_id: 7,
        is_stack_item: false,
        mana_cost: 4,
        copied_value_bps: 900,
    };
    let copy_stack = TacticalAction::CopySpellOrPermanent {
        action_id: "fork_spell".to_owned(),
        source_id: 88,
        is_stack_item: true,
        mana_cost: 2,
        copied_value_bps: 800,
    };
    let mut s1 = state.clone();
    assert!(apply_tactical_action(&mut s1, P1, &copy_perm));
    assert!(
        s1.permanents
            .iter()
            .any(|p| p.is_copy && p.controller == P1)
    );

    let mut s2 = state;
    assert!(apply_tactical_action(&mut s2, P1, &copy_stack));
    assert_eq!(s2.stack.len(), 2);
}

#[test]
fn scenario_12_gain_control_beats_passing() {
    let mut state = TacticalBoardState::two_player(P1, 20, P2, 20, 5);
    state.permanents.push(TacticalPermanent::creature(
        30,
        P2,
        "Colossus",
        7,
        7,
        CreatureKeywords::INDESTRUCTIBLE,
    ));
    let steal = TacticalAction::GainControl {
        action_id: "control_magic".to_owned(),
        target_id: 30,
        mana_cost: 4,
    };
    let decision = search_minimax(
        &state,
        &[TacticalAction::PassPriority, steal],
        &[],
        &MinimaxSearchConfig::default(),
    );
    assert_eq!(decision.selected_index, 1);
    assert!(apply_tactical_action(
        &mut state,
        P1,
        &decision.selected_action
    ));
    assert_eq!(state.permanents[0].controller, P1);
    assert_eq!(state.permanents[0].gained_control_from, Some(P2));
}

#[test]
fn scenario_13_unblocked_lethal_attack_and_commander_damage_21() {
    let mut state = TacticalBoardState::two_player(P1, 20, P2, 30, 0);
    let mut cmd = TacticalPermanent::creature(
        1,
        P1,
        "CommanderBlade",
        11,
        4,
        CreatureKeywords::DOUBLE_STRIKE,
    );
    cmd.is_commander = true;
    state.permanents.push(cmd);

    let atk = TacticalAction::DeclareAttack {
        attackers: vec![1],
        defender: P2,
    };
    assert!(apply_tactical_action(&mut state, P1, &atk));
    assert_eq!(state.players[&P2].commander_damage_taken[&P1], 22);
    assert!(state.players[&P2].commander_damage_taken[&P1] >= COMMANDER_LETHAL_DAMAGE);
    assert!(state.players[&P2].lost);
    let eval = evaluate_board(&state, P1, &MinimaxSearchConfig::default().weights);
    assert_eq!(eval, LETHAL_SCORE);
}

#[test]
fn scenario_14_multi_blocker_deathtouch_trample_and_indestructible() {
    let mut state = TacticalBoardState::two_player(P1, 20, P2, 20, 0);
    let mut att = TacticalPermanent::creature(
        1,
        P1,
        "Trampler",
        6,
        6,
        CreatureKeywords::DEATHTOUCH
            .union(CreatureKeywords::TRAMPLE)
            .union(CreatureKeywords::FIRST_STRIKE),
    );
    att.attacking = true;
    state.permanents.push(att);
    state.permanents.push(TacticalPermanent::creature(
        2,
        P2,
        "BearA",
        2,
        2,
        CreatureKeywords::NONE,
    ));
    state.permanents.push(TacticalPermanent::creature(
        3,
        P2,
        "Shieldwall",
        0,
        5,
        CreatureKeywords::INDESTRUCTIBLE,
    ));
    // Pre-apply DeclareAttack unblocked assumption (6 damage).
    state.players.get_mut(&P2).unwrap().life = 14;
    let blocks = TacticalAction::DeclareBlocks {
        assignments: vec![(2, 1), (3, 1)],
    };
    assert!(apply_tactical_action(&mut state, P2, &blocks));
    // BearA dies to 1 deathtouch damage, Shieldwall survives (indestructible), 4 tramples over!
    assert!(!state.permanents.iter().any(|p| p.id == 2));
    assert!(state.permanents.iter().any(|p| p.id == 3));
    assert!(state.permanents.iter().any(|p| p.id == 1));
    assert_eq!(state.players[&P2].life, 16);
}

#[test]
fn scenario_15_menace_rejects_single_block_and_accepts_double_block() {
    let mut state = TacticalBoardState::two_player(P1, 20, P2, 20, 0);
    let mut menace = TacticalPermanent::creature(1, P1, "Stalker", 4, 3, CreatureKeywords::MENACE);
    menace.attacking = true;
    state.permanents.push(menace);
    state.permanents.push(TacticalPermanent::creature(
        2,
        P2,
        "Guard1",
        2,
        2,
        CreatureKeywords::NONE,
    ));
    state.permanents.push(TacticalPermanent::creature(
        3,
        P2,
        "Guard2",
        2,
        2,
        CreatureKeywords::NONE,
    ));
    assert!(!validate_forced_blocks(&state, P2, &[(2, 1)]));
    assert!(validate_forced_blocks(&state, P2, &[(2, 1), (3, 1)]));
    assert!(validate_forced_blocks(&state, P2, &[]));
}

#[test]
fn scenario_16_forced_blocks_pending_and_must_block_and_lure() {
    let mut state = TacticalBoardState::two_player(P1, 20, P2, 20, 0);
    let mut lure = TacticalPermanent::creature(1, P1, "Lure", 3, 3, CreatureKeywords::NONE);
    lure.attacking = true;
    lure.must_be_blocked = true;
    state.permanents.push(lure);
    state.permanents.push(TacticalPermanent::creature(
        2,
        P2,
        "DutyGuard",
        2,
        2,
        CreatureKeywords::MUST_BLOCK,
    ));
    state.pending_forced_blocks.push((2, 1));
    assert!(!validate_forced_blocks(&state, P2, &[]));
    assert!(validate_forced_blocks(&state, P2, &[(2, 1)]));
}

#[test]
fn scenario_17_lifelink_swing_in_attack_simulation() {
    let mut state = TacticalBoardState::two_player(P1, 10, P2, 15, 0);
    state.permanents.push(TacticalPermanent::creature(
        1,
        P1,
        "Angel",
        4,
        4,
        CreatureKeywords::FLYING.union(CreatureKeywords::LIFELINK),
    ));
    let atk = TacticalAction::DeclareAttack {
        attackers: vec![1],
        defender: P2,
    };
    assert!(apply_tactical_action(&mut state, P1, &atk));
    assert_eq!(state.players[&P1].life, 14);
    assert_eq!(state.players[&P2].life, 11);
}

#[test]
fn scenario_18_alpha_beta_with_opponent_replies_and_tt_hits() {
    let state = TacticalBoardState::two_player(P1, 20, P2, 20, 5);
    let candidates = vec![
        spell("safe_draw", 2, 400),
        spell("greedy_slow", 5, 420),
        TacticalAction::PassPriority,
    ];
    let replies = vec![
        TacticalAction::CastSpell {
            action_id: "opp_burn".to_owned(),
            mana_cost: 2,
            alternate_cost: None,
            cost_reduction: 0,
            cost_increase: 0,
            value_bps: 250,
            targets: Vec::new(),
            target_amounts: Vec::new(),
            draw_cards: 0,
            life_delta_self: 0,
            life_delta_opp: -3,
            damage_to_opp: 0,
            remove_permanent_id: None,
            counter_stack_id: None,
            trigger_ev_bps: 0,
        },
        TacticalAction::PassPriority,
    ];
    let cfg = MinimaxSearchConfig {
        max_depth: 3,
        ..MinimaxSearchConfig::default()
    };
    let decision = search_minimax(&state, &candidates, &replies, &cfg);
    assert!(decision.stats.nodes_visited >= 3);
    assert!(decision.stats.rollback_verified);
}

#[test]
fn scenario_19_generator_multi_ply_search_selects_lethal() {
    let mut state = TacticalBoardState::two_player(P1, 20, P2, 5, 4);
    state.permanents.push(TacticalPermanent::creature(
        1,
        P1,
        "Striker",
        5,
        2,
        CreatureKeywords::HASTE,
    ));
    let generator = |s: &TacticalBoardState, actor: PlayerId| {
        if actor == P1 && s.permanents.iter().any(|p| p.id == 1 && !p.tapped) {
            vec![
                TacticalAction::PassPriority,
                TacticalAction::DeclareAttack {
                    attackers: vec![1],
                    defender: P2,
                },
            ]
        } else {
            vec![TacticalAction::PassPriority]
        }
    };
    let decision =
        search_minimax_with_generator(&state, &MinimaxSearchConfig::default(), &generator);
    assert_eq!(decision.selected_index, 1);
    assert!(decision.score >= LETHAL_SCORE);
    assert!(decision.stats.rollback_verified);
}

#[test]
fn scenario_20_qwen4_disabled_returns_pure_minimax() {
    let mut bot = MinimaxQwen4Bot::<OfflineQwen4Backend>::offline_default();
    assert_eq!(bot.bot_name(), "minimax_qwen4_hybrid");
    let req = AiStepRequest {
        state: TacticalBoardState::two_player(P1, 20, P2, 20, 4),
        candidates: vec![spell("weak", 2, 100), spell("strong", 2, 500)],
        opponent_responses: Vec::new(),
        prompt_context: None,
    };
    let decision = bot.choose_action(&req);
    assert_eq!(decision.source, AiDecisionSource::Minimax);
    assert_eq!(decision.selected_index, 1);
    assert!(decision.fallback_reason.is_none());
}

#[test]
fn scenario_21_qwen4_fail_closed_on_offline_timeout_malformed_illegal_low_conf() {
    let cases = vec![
        Err(Qwen4BackendError::Offline),
        Err(Qwen4BackendError::Timeout {
            elapsed_ms: 2_000,
            limit_ms: 1_500,
        }),
        Ok("{not json".to_owned()),
        Ok(r#"{"chosen_index":99,"confidence_bps":9000,"rationale":"oops","alternative_index":null}"#.to_owned()),
        Ok(r#"{"chosen_index":0,"confidence_bps":2000,"rationale":"unsure","alternative_index":1}"#.to_owned()),
        Ok(r#"{"chosen_index":0,"confidence_bps":9000,"rationale":"bad\u00e9","alternative_index":null}"#.to_owned()),
    ];
    let req = AiStepRequest {
        state: TacticalBoardState::two_player(P1, 20, P2, 20, 4),
        candidates: vec![spell("weak", 2, 100), spell("strong", 2, 500)],
        opponent_responses: Vec::new(),
        prompt_context: Some("main_phase".to_owned()),
    };
    for backend_res in cases {
        let mut bot = MinimaxQwen4Bot::new(
            MinimaxSearchConfig::default(),
            Qwen4AdapterConfig::enabled_localhost(),
            StubBackend {
                result: backend_res,
            },
        );
        let d = bot.choose_action(&req);
        assert_eq!(d.source, AiDecisionSource::MinimaxFallback);
        assert_eq!(d.selected_index, 1);
        assert!(d.fallback_reason.is_some());
    }
}

#[test]
fn scenario_22_qwen4_openai_envelope_reranks_valid_legal_choice() {
    let envelope = r#"{
        "choices": [{
            "message": {
                "content": "{\"chosen_index\":0,\"confidence_bps\":8200,\"rationale\":\"holding board tempo against wrath\",\"alternative_index\":1}"
            }
        }]
    }"#;
    let parsed = parse_qwen4_response_envelope(envelope, 2).expect("valid envelope");
    assert_eq!(parsed.chosen_index, 0);
    assert_eq!(parsed.confidence_bps, 8_200);

    let mut bot = MinimaxQwen4Bot::new(
        MinimaxSearchConfig::default(),
        Qwen4AdapterConfig::enabled_localhost(),
        StubBackend {
            result: Ok(envelope.to_owned()),
        },
    );
    let req = AiStepRequest {
        state: TacticalBoardState::two_player(P1, 20, P2, 20, 4),
        candidates: vec![spell("tempo_hold", 2, 300), spell("overextend", 4, 450)],
        opponent_responses: Vec::new(),
        prompt_context: None,
    };
    let decision = bot.choose_action(&req);
    assert_eq!(decision.source, AiDecisionSource::Qwen4Ranked);
    assert_eq!(decision.selected_index, 0);
    assert!(decision.fallback_reason.is_none());
}

#[test]
fn scenario_23_qwen4_rejects_non_localhost_endpoints() {
    assert!(is_localhost_loopback_url(DEFAULT_QWEN4_ENDPOINT));
    assert!(is_localhost_loopback_url(
        "http://localhost:8000/v1/chat/completions"
    ));
    assert!(is_localhost_loopback_url(
        "http://[::1]:8080/v1/chat/completions"
    ));
    assert!(!is_localhost_loopback_url(
        "https://api.example.com/v1/chat/completions"
    ));
    assert!(!is_localhost_loopback_url("http://127.0.0.1@evil.com/v1"));
    assert!(!is_localhost_loopback_url("http://127.0.0.1:0/v1"));

    let mut cfg = Qwen4AdapterConfig::enabled_localhost();
    cfg.endpoint_url = Some("https://remote.invalid/v1/chat/completions".to_owned());
    assert!(cfg.validate().is_err());
    assert_eq!(DEFAULT_QWEN4_MODEL_ID, "qwen4-tactical-instruct");
}

#[test]
fn scenario_24_minimax_alpha_beta_benchmark_under_50ms_per_ply() {
    let mut state = TacticalBoardState::two_player(P1, 20, P2, 20, 8);
    for i in 1..=4 {
        state.permanents.push(TacticalPermanent::creature(
            i,
            P1,
            "Att",
            i as i32,
            2,
            CreatureKeywords::NONE,
        ));
        state.permanents.push(TacticalPermanent::creature(
            10 + i,
            P2,
            "Def",
            2,
            i as i32,
            CreatureKeywords::NONE,
        ));
    }
    let candidates: Vec<TacticalAction> = (0..8)
        .map(|i| spell(&format!("cand_{i}"), (i % 5) as u32, i * 100))
        .collect();
    let replies: Vec<TacticalAction> = (0..8)
        .map(|i| spell(&format!("reply_{i}"), (i % 4) as u32, i * 80))
        .collect();
    let cfg = MinimaxSearchConfig {
        max_depth: 3,
        max_nodes: 4_096,
        ..MinimaxSearchConfig::default()
    };

    let mut bot = MinimaxBot::new(cfg);
    let req = AiStepRequest {
        state,
        candidates,
        opponent_responses: replies,
        prompt_context: None,
    };
    let start = Instant::now();
    let decision = bot.choose_action(&req);
    let elapsed_ms = start.elapsed().as_millis();

    assert_eq!(decision.source, AiDecisionSource::Minimax);
    assert!(decision.stats.rollback_verified);
    assert!(
        elapsed_ms < 50,
        "alpha-beta ply took {elapsed_ms}ms (limit 50ms)"
    );
}

#[test]
fn scenario_25_m1_rejects_illegal_flying_tapped_duplicate_and_multi_attacker_blocks() {
    let mut state = TacticalBoardState::two_player(P1, 20, P2, 20, 0);
    let mut flyer = TacticalPermanent::creature(1, P1, "SkyDrake", 3, 2, CreatureKeywords::FLYING);
    flyer.attacking = true;
    let mut menace =
        TacticalPermanent::creature(4, P1, "MenaceWolf", 4, 3, CreatureKeywords::MENACE);
    menace.attacking = true;
    state.permanents.push(flyer);
    state.permanents.push(menace);

    // Ground creature cannot block flyer.
    state.permanents.push(TacticalPermanent::creature(
        2,
        P2,
        "GroundBear",
        2,
        2,
        CreatureKeywords::NONE,
    ));
    // Tapped creature cannot block.
    let mut tapped =
        TacticalPermanent::creature(3, P2, "TiredGuard", 2, 2, CreatureKeywords::REACH);
    tapped.tapped = true;
    state.permanents.push(tapped);
    // Legal blocker for ground menace.
    state.permanents.push(TacticalPermanent::creature(
        5,
        P2,
        "Scout",
        2,
        2,
        CreatureKeywords::NONE,
    ));

    // Illegal: non-flying/non-reach blocking flying.
    assert!(!validate_forced_blocks(&state, P2, &[(2, 1)]));
    // Illegal: tapped creature blocking.
    assert!(!validate_forced_blocks(&state, P2, &[(3, 1)]));
    // Illegal: duplicate pair spoofing MENACE (count == 2 with same blocker ID).
    assert!(!validate_forced_blocks(&state, P2, &[(2, 4), (2, 4)]));
    // Illegal: same blocker assigned to two attackers.
    assert!(!validate_forced_blocks(&state, P2, &[(2, 1), (2, 4)]));
    // Legal: two distinct untapped creatures blocking menace attacker.
    assert!(validate_forced_blocks(&state, P2, &[(2, 4), (5, 4)]));
}

#[test]
fn scenario_26_m2_first_strike_kills_blocker_before_regular_strike_back() {
    let mut state = TacticalBoardState::two_player(P1, 20, P2, 20, 0);
    let att =
        TacticalPermanent::creature(1, P1, "FirstStriker", 6, 2, CreatureKeywords::FIRST_STRIKE);
    state.permanents.push(att);
    state.permanents.push(TacticalPermanent::creature(
        2,
        P2,
        "RegularBear",
        2,
        2,
        CreatureKeywords::NONE,
    ));
    assert!(apply_tactical_action(
        &mut state,
        P1,
        &TacticalAction::DeclareAttack {
            attackers: vec![1],
            defender: P2,
        }
    ));
    assert!(apply_tactical_action(
        &mut state,
        P2,
        &TacticalAction::DeclareBlocks {
            assignments: vec![(2, 1)],
        }
    ));
    // First-strike attacker kills the 2/2 blocker before regular damage and survives.
    assert!(state.permanents.iter().any(|p| p.id == 1));
    assert!(!state.permanents.iter().any(|p| p.id == 2));
    assert_eq!(state.players[&P2].life, 20);
}

#[test]
fn scenario_27_m2_chump_blocking_commander_rolls_back_commander_damage_and_lifelink() {
    let mut state = TacticalBoardState::two_player(P1, 20, P2, 30, 0);
    let mut cmd = TacticalPermanent::creature(
        1,
        P1,
        "CommanderBlade",
        11,
        4,
        CreatureKeywords::DOUBLE_STRIKE.union(CreatureKeywords::LIFELINK),
    );
    cmd.is_commander = true;
    state.permanents.push(cmd);
    state.permanents.push(TacticalPermanent::creature(
        2,
        P2,
        "ChumpToken",
        1,
        1,
        CreatureKeywords::NONE,
    ));

    assert!(apply_tactical_action(
        &mut state,
        P1,
        &TacticalAction::DeclareAttack {
            attackers: vec![1],
            defender: P2,
        }
    ));
    // Before block, pre-credit assumes lethal unblocked commander damage (22) and lifelink (+22).
    assert_eq!(state.players[&P2].commander_damage_taken[&P1], 22);
    assert!(state.players[&P2].lost);

    // Chump block absorbs all non-trample commander damage: no commander damage, P2 survives,
    // and lifelink is credited once for the 11 damage dealt to the blocker in First-Strike step
    // (blocker dies before regular step so second strike deals 0).
    assert!(apply_tactical_action(
        &mut state,
        P2,
        &TacticalAction::DeclareBlocks {
            assignments: vec![(2, 1)],
        }
    ));
    assert_eq!(state.players[&P2].commander_damage_taken[&P1], 0);
    assert!(!state.players[&P2].lost);
    assert_eq!(state.players[&P2].life, 30);
    assert_eq!(state.players[&P1].life, 31);
    assert!(evaluate_board(&state, P2, &MinimaxSearchConfig::default().weights) > -LETHAL_SCORE);
}

#[test]
fn scenario_28_m3_off_turn_priority_scores_positive_ev_instant_positively() {
    let mut state = TacticalBoardState::two_player(P1, 20, P2, 20, 4);
    // P1 is active, but P2 holds priority on P1's turn.
    state.active_player = P1;
    state.priority_player = P2;
    let instant_ev = spell("instant_value", 2, 500);
    let decision = search_minimax(
        &state,
        &[TacticalAction::PassPriority, instant_ev],
        &[],
        &MinimaxSearchConfig::default(),
    );
    assert_eq!(decision.selected_index, 1);
    assert_eq!(state.accumulated_value_bps.get(&P2).copied(), None);

    // Also verify post-apply score from P2's perspective rises cleanly.
    let before = evaluate_board(&state, P2, &MinimaxSearchConfig::default().weights);
    let mut after_state = state.clone();
    assert!(apply_tactical_action(
        &mut after_state,
        P2,
        &decision.selected_action
    ));
    let after = evaluate_board(&after_state, P2, &MinimaxSearchConfig::default().weights);
    assert!(after > before);
}
