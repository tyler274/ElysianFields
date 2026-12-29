//! Deterministic 4-player Commander smart-bot simulation E2E verifying zero illegal moves,
//! strict redaction, hypergeometric draw-odds lookahead, CR 310 Battle defense scoring,
//! CR 702.152 Blitz / end-step heuristics, and deterministic pod heuristic digests.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_commander_live_session::{
    CardView, CombatView, DeckId, PublicSeatView, SeatRole, SessionPhase,
};
use ef_commander_smart_bots::{
    BotPersonality, PlayerTableView, RedactedBattleInput, RedactedBlitzInput,
    SMART_BOT_SHOWCASE_SEED, SmartBotHeuristicInput, ThreatContext, default_four_personality_pod,
    evaluate_smart_bot_heuristics, run_four_bot_heuristic_simulation,
};
use ef_mtg_bot_ai::{
    BattleAttackCandidate, BattleTargetProfile, BlitzCastOption, BlitzDecision, LibraryOutsSummary,
    TacticalHeuristicConfig,
};
use ef_mtg_rules::{
    CardDefId, CardKind, Color, CommanderStatus, ManaCost, ManaPool, ManaSymbol, ObjectId, Phase,
    PlayerId, PlayerStatus, SpellTiming, SummoningSickness, TargetRequirement,
};

fn make_card(id: u64, name: &str, owner: PlayerId, kind: CardKind, mv: u32) -> CardView {
    CardView {
        object_id: ObjectId(id),
        card_def_id: CardDefId::new(format!("g148_74_{id}")),
        name: name.to_owned(),
        kind,
        timing: if kind == CardKind::Instant {
            SpellTiming::Instant
        } else {
            SpellTiming::Sorcery
        },
        mana_cost: if mv == 0 {
            ManaCost::new(Vec::new())
        } else {
            ManaCost::new(vec![ManaSymbol::Generic(mv)])
        },
        mana_production: if kind == CardKind::Land {
            vec![Color::Blue]
        } else {
            Vec::new()
        },
        power_toughness: None,
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Standard,
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        owner,
        controller: owner,
        tapped: false,
        summoning_sickness: SummoningSickness::Ready,
        marked_damage: 0,
        plus_one_counters: 0,
    }
}

fn make_seat(player: PlayerId, name: &str, life: i32, lands: u64) -> PublicSeatView {
    let battlefield = (0..lands)
        .map(|i| {
            make_card(
                player.0 as u64 * 100 + i,
                "Island",
                player,
                CardKind::Land,
                0,
            )
        })
        .collect();
    PublicSeatView {
        player,
        display_name: name.to_owned(),
        role: SeatRole::Bot,
        deck_id: DeckId::AstralExpress,
        life,
        poison_counters: 0,
        status: PlayerStatus::Active,
        hand_count: 4,
        library_count: 60,
        graveyard_count: 0,
        graveyard: Vec::new(),
        battlefield,
        command_zone: Vec::new(),
        commander_tax: BTreeMap::new(),
        mana_pool: ManaPool::default(),
        land_drops_used: 0,
        max_land_drops: 1,
        mulligans_taken: 0,
        has_kept_hand: true,
        awaiting_bottom_count: 0,
    }
}

#[test]
fn g148_redacted_smart_bot_heuristics_integrates_odds_battle_blitz_and_end_step() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let p4 = PlayerId(4);

    let view = PlayerTableView {
        viewer: p1,
        session_phase: SessionPhase::ActiveGame,
        turn_number: 6,
        phase: Phase::PrecombatMain,
        active_player: p2, // opponent end-step timing bonus applies
        priority_player: Some(p1),
        winner: None,
        viewer_hand: vec![make_card(900, "Opt", p1, CardKind::Instant, 1)],
        viewer_library_count: 50,
        seats: vec![
            make_seat(p1, "Herta", 20, 4),
            make_seat(p2, "Bronya", 35, 5),
            make_seat(p3, "JingYuan", 30, 5),
            make_seat(p4, "Aventurine", 4, 4),
        ],
        stack_top_to_bottom: Vec::new(),
        exile_zone: Vec::new(),
        combat: CombatView::default(),
        commander_damage_matrix: BTreeMap::new(),
        commander_damage_entries: Vec::new(),
        legal_actions: Vec::new(),
        recent_log: Vec::new(),
        recent_emotes: Vec::new(),
        replay_digest: 77,
    };

    let input = SmartBotHeuristicInput {
        viewer: p1,
        personality: BotPersonality::HertaComboControl,
        context: ThreatContext::default(),
        library_outs: LibraryOutsSummary {
            remaining_library: 50,
            land_outs: 16,
            removal_outs: 6,
            board_wipe_outs: 2,
            counterspell_outs: 4,
            threat_outs: 8,
        },
        bonus_draws: 1,
        draw_horizon_turns: 2,
        battles: vec![
            RedactedBattleInput {
                profile: BattleTargetProfile {
                    battle_id: 71,
                    protector: p2.0,
                    defense_counters: 4,
                    flip_payoff_bps: 3_600,
                    battle_mana_value: 3,
                    is_siege: true,
                    flip_is_wincon: false,
                },
                candidate: BattleAttackCandidate {
                    attacker_ids: vec![1, 2],
                    projected_damage: 4,
                    attackers_lost_value_bps: 0,
                    opportunity_cost_life_damage: 4,
                },
            },
            RedactedBattleInput {
                profile: BattleTargetProfile {
                    battle_id: 72,
                    protector: p4.0, // lethal player at 4 life
                    defense_counters: 4,
                    flip_payoff_bps: 2_500,
                    battle_mana_value: 3,
                    is_siege: true,
                    flip_is_wincon: false,
                },
                candidate: BattleAttackCandidate {
                    attacker_ids: vec![1, 2],
                    projected_damage: 4,
                    attackers_lost_value_bps: 0,
                    opportunity_cost_life_damage: 4,
                },
            },
        ],
        blitz_candidates: vec![RedactedBlitzInput {
            option: BlitzCastOption {
                card_id: 801,
                normal_cost: 5,
                blitz_cost: 3,
                power: 4,
                toughness: 2,
                attack_ev_bps: 1_200,
                draw_card_value_bps: 1_300,
                expected_removal_risk_bps: 6_000,
                remaining_library: 0, // populated from library_outs
                key_outs_remaining: 10,
            },
        }],
        config: TacticalHeuristicConfig::default(),
    };

    let plan_a = evaluate_smart_bot_heuristics(&input, &view);
    let plan_b = evaluate_smart_bot_heuristics(&input, &view);
    assert_eq!(plan_a, plan_b);
    assert_eq!(plan_a.recommended_battle_target, Some(71));
    assert!(!plan_a.battle_rankings[1].recommended);
    assert_eq!(
        plan_a.blitz_assessments[0].recommended,
        BlitzDecision::CastBlitzed
    );
    assert_eq!(plan_a.blitz_assessments[0].draw_out_hit_bps, 2_000); // 10/50 exact
    assert_eq!(plan_a.recommended_blitz_cards, vec![801]);
    assert!(!plan_a.end_step_ranking.is_empty());
    assert!(plan_a.draw_lookahead.rationale.is_ascii());
    assert_ne!(plan_a.plan_digest, 0);
}

#[test]
fn g148_four_player_smart_bot_simulation_zero_illegal_moves_and_deterministic_digest() {
    let pod = default_four_personality_pod();
    let run_a = run_four_bot_heuristic_simulation(SMART_BOT_SHOWCASE_SEED, pod, 450);
    let run_b = run_four_bot_heuristic_simulation(SMART_BOT_SHOWCASE_SEED, pod, 450);

    // Zero illegal moves & strict redaction verified across all 4 seats.
    assert_eq!(run_a.match_report.rejected_commands, 0);
    assert_eq!(run_b.match_report.rejected_commands, 0);
    assert!(run_a.match_report.redaction_verified);
    assert!(run_b.match_report.redaction_verified);
    assert!(run_a.match_report.total_commands > 0);
    assert_eq!(run_a.seat_plans.len(), 4);

    // Exact determinism of both authoritative match replay digest and heuristic pod digest.
    assert_eq!(
        run_a.match_report.replay_digest,
        run_b.match_report.replay_digest
    );
    assert_eq!(run_a.pod_heuristic_digest, run_b.pod_heuristic_digest);
    assert_ne!(run_a.pod_heuristic_digest, 0);

    // Different seed produces distinct replay + heuristic digest.
    let run_other = run_four_bot_heuristic_simulation(SMART_BOT_SHOWCASE_SEED ^ 0x55AA, pod, 450);
    assert_eq!(run_other.match_report.rejected_commands, 0);
    assert!(run_other.match_report.redaction_verified);
    assert_ne!(run_other.pod_heuristic_digest, run_a.pod_heuristic_digest);

    for plan in &run_a.seat_plans {
        assert!(plan.draw_lookahead.land_hit_bps <= 10_000);
        assert!(plan.draw_lookahead.any_answer_hit_bps <= 10_000);
        assert!(plan.draw_lookahead.threat_hit_bps <= 10_000);
        assert!(plan.draw_lookahead.rationale.is_ascii());
    }
}
