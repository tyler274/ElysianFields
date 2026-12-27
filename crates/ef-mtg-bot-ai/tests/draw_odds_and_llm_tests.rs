//! Integration tests for `draw_odds` and `llm_personality` in `ef-mtg-bot-ai`.

use ef_mtg_bot_ai::{
    BotActionChoice, BotTurnDecision, CardCategory, DEFAULT_DRAW_HORIZONS, DecisionFallbackReason,
    DeckArchetype, DecklistVisibilityMode, DrawOddsCategory, DrawOddsQuery, DrawOddsReport,
    DrawPlanCandidate, DrawPlanKind, HiddenOpponentStateInput, HsrBotCharacter,
    LLM_CONTRACT_VERSION, LegalActionOption, LibraryCardEntry, LibraryOddsSnapshot,
    LlmPromptBuildRequest, LocalLlmBotDecision, LocalLlmBotPrompt, MatchBanterEvent,
    OpenDecklistCard, OpponentPromptInput, OpponentPublicPromptView, all_hsr_personalities,
    compute_land_curve_odds, contains_restricted_spoiler, hypergeom_cdf, hypergeom_expected_value,
    hypergeom_pmf, hypergeom_survival, is_printable_ascii, parse_or_fallback_bot_decision,
    score_draw_plan_with_odds, scrub_spoiler_text,
};
use ef_mtg_rules::PlayerId;

fn exact_binom_u128(n: u32, k: u32) -> u128 {
    if k > n {
        return 0;
    }
    let r = k.min(n - k);
    let mut acc = 1u128;
    for i in 0..r {
        acc = acc * u128::from(n - i) / u128::from(i + 1);
    }
    acc
}

fn exact_hypergeom_f64(pop_n: u32, successes_k: u32, draws_n: u32, hits_x: u32) -> f64 {
    if successes_k > pop_n || draws_n > pop_n || hits_x > draws_n || hits_x > successes_k {
        return 0.0;
    }
    let failures_avail = pop_n - successes_k;
    let failures_needed = draws_n - hits_x;
    if failures_needed > failures_avail {
        return 0.0;
    }
    let num =
        exact_binom_u128(successes_k, hits_x) * exact_binom_u128(failures_avail, failures_needed);
    let den = exact_binom_u128(pop_n, draws_n);
    (num as f64) / (den as f64)
}

fn sample_60_card_library(on_play: bool) -> LibraryOddsSnapshot {
    let cards = vec![
        LibraryCardEntry {
            card_id: "land_basic".to_owned(),
            card_name: "Basic Land".to_owned(),
            copies_remaining: 24,
            categories: vec![DrawOddsCategory::Land],
        },
        LibraryCardEntry {
            card_id: "creature_beat".to_owned(),
            card_name: "Core Creature".to_owned(),
            copies_remaining: 16,
            categories: vec![DrawOddsCategory::Creature],
        },
        LibraryCardEntry {
            card_id: "removal_bolt".to_owned(),
            card_name: "Targeted Removal".to_owned(),
            copies_remaining: 6,
            categories: vec![DrawOddsCategory::Removal],
        },
        LibraryCardEntry {
            card_id: "ramp_rock".to_owned(),
            card_name: "Mana Accelerator".to_owned(),
            copies_remaining: 4,
            categories: vec![DrawOddsCategory::Ramp],
        },
        LibraryCardEntry {
            card_id: "wipe_wrath".to_owned(),
            card_name: "Mass Sweeper".to_owned(),
            copies_remaining: 2,
            categories: vec![DrawOddsCategory::BoardWipe],
        },
        LibraryCardEntry {
            card_id: "counter_spell".to_owned(),
            card_name: "Stack Negate".to_owned(),
            copies_remaining: 4,
            categories: vec![DrawOddsCategory::Counterspell],
        },
        LibraryCardEntry {
            card_id: "combo_key".to_owned(),
            card_name: "Key Combo Piece".to_owned(),
            copies_remaining: 4,
            categories: vec![DrawOddsCategory::ComboPiece],
        },
    ];
    LibraryOddsSnapshot::new(60, cards, on_play)
}

fn sample_fallback(bot_seat: PlayerId, target: PlayerId) -> BotTurnDecision {
    BotTurnDecision {
        player: bot_seat,
        archetype: DeckArchetype::CedhMidrangeValue,
        choice: BotActionChoice::HoldInteraction,
        target_player: Some(target),
        threat_score: 52.0,
        rationale: "hold_interaction: baseline deterministic policy".to_owned(),
    }
}

fn sample_prompt_request(
    visibility: DecklistVisibilityMode,
    include_hidden: bool,
) -> LlmPromptBuildRequest {
    let hidden = if include_hidden {
        Some(HiddenOpponentStateInput {
            hidden_hand_cards: vec![
                "SECRET_HAND_ALPHA".to_owned(),
                "SECRET_HAND_BETA".to_owned(),
            ],
            hidden_library_order: vec!["SECRET_TOPDECK_ONE".to_owned()],
            closed_decklist_cards: vec![OpenDecklistCard {
                card_name: "SECRET_CLOSED_DECK_CARD".to_owned(),
                total_copies: 4,
                category: CardCategory::Interaction,
            }],
            opponent_secret_notes: vec!["SECRET_NOTE_ORACLE".to_owned()],
        })
    } else {
        None
    };

    LlmPromptBuildRequest {
        match_id: "match-g107-001".to_owned(),
        turn_number: 4,
        bot_seat: PlayerId(1),
        character: HsrBotCharacter::FuXuan,
        visibility,
        own_hand_cards: vec!["Counterspell".to_owned(), "Island".to_owned()],
        own_library_remaining: 52,
        legal_actions: vec![
            LegalActionOption {
                action_id: "act_hold_p2".to_owned(),
                action_kind: BotActionChoice::HoldInteraction,
                target_player: Some(PlayerId(2)),
                card_id: Some("card_counter_01".to_owned()),
                description: "Hold counterspell mana against seat 2".to_owned(),
            },
            LegalActionOption {
                action_id: "act_attack_p3".to_owned(),
                action_kind: BotActionChoice::AttackTarget,
                target_player: Some(PlayerId(3)),
                card_id: None,
                description: "Attack seat 3 with fliers".to_owned(),
            },
            LegalActionOption {
                action_id: "act_pass".to_owned(),
                action_kind: BotActionChoice::PassPriority,
                target_player: None,
                card_id: None,
                description: "Pass priority".to_owned(),
            },
        ],
        opponents: vec![
            OpponentPromptInput {
                public_view: OpponentPublicPromptView {
                    seat: PlayerId(2),
                    life: 36,
                    open_mana: 4,
                    visible_permanents: vec!["Combo Engine".to_owned()],
                    graveyard_cards: vec!["Opt".to_owned()],
                    commander_damage_dealt_max: 6,
                    combo_pieces_in_play: 2,
                    is_monarch: false,
                    has_initiative: false,
                    hand_count_public: 5,
                    open_decklist_remaining: Some(vec![OpenDecklistCard {
                        card_name: "PUBLIC_OPEN_CARD".to_owned(),
                        total_copies: 1,
                        category: CardCategory::Threat,
                    }]),
                },
                hidden_server_only: hidden,
            },
            OpponentPromptInput {
                public_view: OpponentPublicPromptView {
                    seat: PlayerId(3),
                    life: 40,
                    open_mana: 2,
                    visible_permanents: vec!["Forest".to_owned()],
                    graveyard_cards: vec![],
                    commander_damage_dealt_max: 0,
                    combo_pieces_in_play: 0,
                    is_monarch: true,
                    has_initiative: false,
                    hand_count_public: 4,
                    open_decklist_remaining: None,
                },
                hidden_server_only: None,
            },
        ],
        seed: 42,
    }
}

#[test]
fn hypergeometric_matches_exact_small_deck_combinatorics_and_sums_to_one() {
    for pop_n in [1u32, 5, 10, 15, 20] {
        for successes_k in 0..=pop_n {
            for draws_n in 0..=pop_n {
                let mut total = 0.0;
                let mut cdf_running = 0.0;
                let mut ev_from_pmf = 0.0;
                for x in 0..=draws_n {
                    let p = hypergeom_pmf(pop_n, successes_k, draws_n, x);
                    let exact = exact_hypergeom_f64(pop_n, successes_k, draws_n, x);
                    assert!(p.is_finite(), "PMF must be finite");
                    assert!(
                        (p - exact).abs() < 1e-11,
                        "mismatch for N={pop_n} K={successes_k} n={draws_n} x={x}: got {p}, expected {exact}"
                    );
                    total += p;
                    cdf_running += p;
                    ev_from_pmf += f64::from(x) * p;

                    let cdf = hypergeom_cdf(pop_n, successes_k, draws_n, x);
                    assert!(
                        (cdf - cdf_running).abs() < 1e-10,
                        "CDF mismatch for N={pop_n} K={successes_k} n={draws_n} x={x}: {cdf} vs {cdf_running}"
                    );
                    let surv_next = hypergeom_survival(pop_n, successes_k, draws_n, x + 1);
                    assert!(
                        (cdf + surv_next - 1.0).abs() < 1e-10,
                        "CDF + survival identity broken: {cdf} + {surv_next}"
                    );
                }
                assert!(
                    (total - 1.0).abs() < 1e-10,
                    "PMF sum != 1.0 for N={pop_n} K={successes_k} n={draws_n}: {total}"
                );
                let ev = hypergeom_expected_value(pop_n, successes_k, draws_n);
                assert!(
                    (ev - ev_from_pmf).abs() < 1e-10,
                    "EV mismatch for N={pop_n} K={successes_k} n={draws_n}: {ev} vs {ev_from_pmf}"
                );
            }
        }
    }
}

#[test]
fn hypergeometric_degenerate_and_large_n_inputs_never_nan_or_panic() {
    // N = 0
    assert_eq!(hypergeom_pmf(0, 0, 0, 0), 1.0);
    assert_eq!(hypergeom_pmf(0, 0, 0, 1), 0.0);
    assert_eq!(hypergeom_cdf(0, 0, 0, 0), 1.0);
    assert_eq!(hypergeom_survival(0, 0, 0, 0), 1.0);
    assert_eq!(hypergeom_survival(0, 0, 0, 1), 0.0);
    assert_eq!(hypergeom_expected_value(0, 0, 0), 0.0);

    // K = 0
    assert_eq!(hypergeom_pmf(60, 0, 7, 0), 1.0);
    assert_eq!(hypergeom_pmf(60, 0, 7, 1), 0.0);
    assert_eq!(hypergeom_survival(60, 0, 7, 1), 0.0);
    assert_eq!(hypergeom_expected_value(60, 0, 7), 0.0);

    // Invalid domains: K > N, n > N
    for (n, k, d, x) in [(10, 11, 5, 1), (10, 5, 12, 1), (0, 1, 0, 0), (0, 0, 1, 0)] {
        let pmf = hypergeom_pmf(n, k, d, x);
        let cdf = hypergeom_cdf(n, k, d, x);
        let surv = hypergeom_survival(n, k, d, x);
        let ev = hypergeom_expected_value(n, k, d);
        assert!(pmf.is_finite() && pmf == 0.0);
        assert!(cdf.is_finite() && cdf == 0.0);
        assert!(surv.is_finite() && surv == 0.0);
        assert!(ev.is_finite() && ev == 0.0);
    }

    // Large population overflow safety (uses Lanczos log-gamma path when r > 64)
    let large_p = hypergeom_pmf(10_000, 3_500, 200, 70);
    let large_surv = hypergeom_survival(10_000, 3_500, 200, 70);
    let large_cdf = hypergeom_cdf(10_000, 3_500, 200, 69);
    assert!(large_p.is_finite() && large_p > 0.0 && large_p < 1.0);
    assert!((large_surv + large_cdf - 1.0).abs() < 1e-8);
    assert!((hypergeom_expected_value(10_000, 3_500, 200) - 70.0).abs() < 1e-12);
}

#[test]
fn hypergeometric_monotonicity_across_draws_and_successes() {
    let mut prev_by_draw = 0.0;
    for draws in 0..=20 {
        let p = hypergeom_survival(60, 8, draws, 1);
        assert!(p >= prev_by_draw - 1e-12);
        prev_by_draw = p;
    }

    let mut prev_by_k = 0.0;
    for k in 0..=24 {
        let p = hypergeom_survival(60, k, 7, 2);
        assert!(p >= prev_by_k - 1e-12);
        prev_by_k = p;
    }
}

#[test]
fn library_odds_report_and_land_curve_on_play_vs_draw() {
    let snap = sample_60_card_library(true);
    assert!(snap.is_consistent());

    let query = DrawOddsQuery {
        categories: vec![
            DrawOddsCategory::Land,
            DrawOddsCategory::Removal,
            DrawOddsCategory::BoardWipe,
            DrawOddsCategory::SpecificCard("combo_key".to_owned()),
        ],
        draw_horizons: DEFAULT_DRAW_HORIZONS.to_vec(),
        on_play: true,
        current_lands_secured: 0,
        min_target_hits: 1,
        remaining_outs_card_ids: vec!["wipe_wrath".to_owned(), "removal_bolt".to_owned()],
    };
    let report = DrawOddsReport::compute(&snap, &query);
    assert_eq!(report.remaining_library, 60);
    assert_eq!(report.land_curve_turns_1_to_7.len(), 7);
    assert_eq!(report.remaining_outs.matching_outs_remaining, 8);

    // Classic 24-land 60-card deck Turn 4 land drop odds on play vs draw:
    // On play: 10 cards seen. On draw: 11 cards seen.
    let curve_play = compute_land_curve_odds(60, 24, 7, true);
    let curve_draw = compute_land_curve_odds(60, 24, 7, false);
    assert_eq!(curve_play[3].turn, 4);
    assert_eq!(curve_play[3].cards_seen, 10);
    assert_eq!(curve_draw[3].cards_seen, 11);
    assert!(curve_draw[3].probability_hit_on_curve > curve_play[3].probability_hit_on_curve);
    assert!(
        (curve_play[3].probability_hit_on_curve - hypergeom_survival(60, 24, 10, 4)).abs() < 1e-12
    );
    assert!(
        (curve_draw[3].probability_hit_on_curve - hypergeom_survival(60, 24, 11, 4)).abs() < 1e-12
    );

    // SpecificCard lookup matches exact 4/60 = 1/15 on single draw.
    let combo_row = report
        .category(&DrawOddsCategory::SpecificCard("combo_key".to_owned()))
        .expect("specific card row present");
    assert_eq!(combo_row.remaining_copies, 4);
    assert!((combo_row.horizons[0].at_least_one - (4.0 / 60.0)).abs() < 1e-12);

    // Round-trip serialization check.
    let json = serde_json::to_string(&report).expect("serialize draw odds report");
    let back: DrawOddsReport = serde_json::from_str(&json).expect("deserialize draw odds report");
    assert_eq!(report.remaining_library, back.remaining_library);
    assert_eq!(
        report.land_curve_turns_1_to_7.len(),
        back.land_curve_turns_1_to_7.len()
    );
}

#[test]
fn mulligan_tutor_and_cantrip_scoring_rewards_curve_and_outs() {
    let healthy_snap = sample_60_card_library(true);
    let keep_good = score_draw_plan_with_odds(
        &healthy_snap,
        &DrawPlanCandidate {
            plan_id: "keep_3_lands".to_owned(),
            kind: DrawPlanKind::MulliganKeep,
            base_heuristic_score: 10.0,
            desired_category: DrawOddsCategory::Removal,
            draws_granted: 3,
            min_hits_needed: 1,
            lands_already_secured: 3,
            target_land_turn: 4,
            mana_cost_penalty: 0.0,
        },
        DeckArchetype::CedhMidrangeValue,
    );
    let ship_good = score_draw_plan_with_odds(
        &healthy_snap,
        &DrawPlanCandidate {
            plan_id: "ship_3_lands".to_owned(),
            kind: DrawPlanKind::MulliganShip,
            base_heuristic_score: 10.0,
            desired_category: DrawOddsCategory::Removal,
            draws_granted: 3,
            min_hits_needed: 1,
            lands_already_secured: 3,
            target_land_turn: 4,
            mana_cost_penalty: 0.0,
        },
        DeckArchetype::CedhMidrangeValue,
    );
    assert!(keep_good.total_score > ship_good.total_score);
    assert!(keep_good.land_curve_probability > 0.75);

    // Zero-land hand against low remaining land count favors shipping.
    let starved_snap = LibraryOddsSnapshot::new(
        53,
        vec![
            LibraryCardEntry {
                card_id: "land".to_owned(),
                card_name: "Land".to_owned(),
                copies_remaining: 10,
                categories: vec![DrawOddsCategory::Land],
            },
            LibraryCardEntry {
                card_id: "spell".to_owned(),
                card_name: "Spell".to_owned(),
                copies_remaining: 43,
                categories: vec![DrawOddsCategory::Creature],
            },
        ],
        true,
    );
    let keep_bad = score_draw_plan_with_odds(
        &starved_snap,
        &DrawPlanCandidate {
            plan_id: "keep_0_lands".to_owned(),
            kind: DrawPlanKind::MulliganKeep,
            base_heuristic_score: 10.0,
            desired_category: DrawOddsCategory::Removal,
            draws_granted: 3,
            min_hits_needed: 1,
            lands_already_secured: 0,
            target_land_turn: 3,
            mana_cost_penalty: 0.0,
        },
        DeckArchetype::CedhRuleOfLawStax,
    );
    let ship_bad = score_draw_plan_with_odds(
        &starved_snap,
        &DrawPlanCandidate {
            plan_id: "ship_0_lands".to_owned(),
            kind: DrawPlanKind::MulliganShip,
            base_heuristic_score: 10.0,
            desired_category: DrawOddsCategory::Removal,
            draws_granted: 3,
            min_hits_needed: 1,
            lands_already_secured: 0,
            target_land_turn: 3,
            mana_cost_penalty: 0.0,
        },
        DeckArchetype::CedhRuleOfLawStax,
    );
    assert!(ship_bad.total_score > keep_bad.total_score);

    // Tutor for a scarce existing combo piece beats tutoring for zero remaining copies.
    let tutor_present = score_draw_plan_with_odds(
        &healthy_snap,
        &DrawPlanCandidate {
            plan_id: "tutor_combo".to_owned(),
            kind: DrawPlanKind::TutorTarget,
            base_heuristic_score: 5.0,
            desired_category: DrawOddsCategory::ComboPiece,
            draws_granted: 1,
            min_hits_needed: 1,
            lands_already_secured: 3,
            target_land_turn: 4,
            mana_cost_penalty: 2.0,
        },
        DeckArchetype::CedhTurboAdNaus,
    );
    let tutor_missing = score_draw_plan_with_odds(
        &healthy_snap,
        &DrawPlanCandidate {
            plan_id: "tutor_missing".to_owned(),
            kind: DrawPlanKind::TutorTarget,
            base_heuristic_score: 5.0,
            desired_category: DrawOddsCategory::SpecificCard("absent_card".to_owned()),
            draws_granted: 1,
            min_hits_needed: 1,
            lands_already_secured: 3,
            target_land_turn: 4,
            mana_cost_penalty: 2.0,
        },
        DeckArchetype::CedhTurboAdNaus,
    );
    assert!(tutor_present.total_score > tutor_missing.total_score);
}

#[test]
fn all_eight_hsr_personalities_are_ascii_spoiler_safe_and_distinct() {
    let profiles = all_hsr_personalities();
    assert_eq!(profiles.len(), 8);

    let events = [
        MatchBanterEvent::OpeningHandKeep,
        MatchBanterEvent::OpeningHandMulligan,
        MatchBanterEvent::CastCommander,
        MatchBanterEvent::ComboThreatDetected,
        MatchBanterEvent::CounteredSpell,
        MatchBanterEvent::BetrayalOrGoad,
        MatchBanterEvent::BigSwingAttack,
        MatchBanterEvent::CloseVictory,
        MatchBanterEvent::Defeat,
        MatchBanterEvent::IllegalActionFallback,
    ];

    for p in &profiles {
        assert!(is_printable_ascii(&p.display_name));
        assert!(is_printable_ascii(&p.faction));
        assert!(is_printable_ascii(&p.system_style_summary));
        assert!(!contains_restricted_spoiler(&p.system_style_summary));
        assert!((0.0..=1.0).contains(&p.weights.aggression));
        assert!((0.0..=1.0).contains(&p.weights.tempo));
        assert!((0.0..=1.0).contains(&p.weights.combo_patience));
        assert!((0.0..=1.0).contains(&p.weights.politics_betrayal));
        assert!((0.0..=1.0).contains(&p.weights.bluffing));

        for ev in events {
            let line = p.banter_for(ev, 3);
            assert!(!line.is_empty());
            assert!(is_printable_ascii(&line), "non-ASCII banter: {line}");
            assert!(
                !contains_restricted_spoiler(&line),
                "spoiler banter: {line}"
            );
            assert_eq!(line, p.banter_for(ev, 3));
        }
    }
}

#[test]
fn closed_visibility_prompt_redacts_all_hidden_and_decklist_data() {
    let closed_req = sample_prompt_request(DecklistVisibilityMode::Closed, true);
    let closed_prompt = LocalLlmBotPrompt::build(&closed_req);
    assert!(closed_prompt.closed_visibility_redacted);
    assert!(closed_prompt.spoiler_firewall_enabled);
    assert!(is_printable_ascii(&closed_prompt.system_prompt));
    assert!(is_printable_ascii(&closed_prompt.user_prompt_json));

    // Fail-closed: zero hidden hand, library order, secret notes, or decklist entries leak.
    for forbidden in [
        "SECRET_HAND_ALPHA",
        "SECRET_HAND_BETA",
        "SECRET_TOPDECK_ONE",
        "SECRET_CLOSED_DECK_CARD",
        "SECRET_NOTE_ORACLE",
        "PUBLIC_OPEN_CARD",
        "open_decklist_remaining",
    ] {
        assert!(
            !closed_prompt.user_prompt_json.contains(forbidden),
            "closed prompt leaked `{forbidden}`"
        );
    }
    assert!(
        closed_prompt
            .opponents
            .iter()
            .all(|o| o.open_decklist_remaining.is_none())
    );

    // Open visibility permits open_decklist_remaining, while still redacting hidden hand/library.
    let open_req = sample_prompt_request(DecklistVisibilityMode::Open, true);
    let open_prompt = LocalLlmBotPrompt::build(&open_req);
    assert!(!open_prompt.closed_visibility_redacted);
    assert!(open_prompt.user_prompt_json.contains("PUBLIC_OPEN_CARD"));
    for still_hidden in [
        "SECRET_HAND_ALPHA",
        "SECRET_TOPDECK_ONE",
        "SECRET_CLOSED_DECK_CARD",
        "SECRET_NOTE_ORACLE",
    ] {
        assert!(
            !open_prompt.user_prompt_json.contains(still_hidden),
            "open prompt leaked hidden `{still_hidden}`"
        );
    }
}

#[test]
fn llm_decision_parser_accepts_legal_and_falls_back_on_illegal_or_spoiler() {
    let prompt =
        LocalLlmBotPrompt::build(&sample_prompt_request(DecklistVisibilityMode::Closed, true));
    let fallback = sample_fallback(PlayerId(1), PlayerId(2));

    // 1. Valid whitelisted decision is accepted.
    let valid = LocalLlmBotDecision {
        contract_version: LLM_CONTRACT_VERSION,
        action_id: "act_hold_p2".to_owned(),
        action_kind: BotActionChoice::HoldInteraction,
        target_player: Some(PlayerId(2)),
        card_id: Some("card_counter_01".to_owned()),
        banter_line: "As foreseen, I hold the counter.".to_owned(),
        reasoning_short: "opponent shows 2 combo pieces with open mana".to_owned(),
    };
    let valid_json = serde_json::to_string(&valid).expect("serialize valid decision");
    let accepted = parse_or_fallback_bot_decision(
        &valid_json,
        &prompt,
        &fallback,
        HsrBotCharacter::FuXuan,
        11,
    );
    assert!(accepted.used_llm_decision);
    assert_eq!(accepted.fallback_reason, None);
    assert_eq!(accepted.selected_action_id.as_deref(), Some("act_hold_p2"));
    assert_eq!(
        accepted.selected_card_id.as_deref(),
        Some("card_counter_01")
    );

    // 2. Hallucinated action ID falls back deterministically.
    let bad_action = LocalLlmBotDecision {
        action_id: "act_cast_black_lotus".to_owned(),
        ..valid.clone()
    };
    let res_bad_action = parse_or_fallback_bot_decision(
        &serde_json::to_string(&bad_action).expect("serialize"),
        &prompt,
        &fallback,
        HsrBotCharacter::FuXuan,
        11,
    );
    assert!(!res_bad_action.used_llm_decision);
    assert_eq!(
        res_bad_action.fallback_reason,
        Some(DecisionFallbackReason::IllegalActionId)
    );
    assert_eq!(res_bad_action.decision.choice, fallback.choice);

    // 3. Hallucinated card ID falls back deterministically.
    let bad_card = LocalLlmBotDecision {
        card_id: Some("card_hallucinated_99".to_owned()),
        ..valid.clone()
    };
    let res_bad_card = parse_or_fallback_bot_decision(
        &serde_json::to_string(&bad_card).expect("serialize"),
        &prompt,
        &fallback,
        HsrBotCharacter::FuXuan,
        11,
    );
    assert!(!res_bad_card.used_llm_decision);
    assert_eq!(
        res_bad_card.fallback_reason,
        Some(DecisionFallbackReason::IllegalCardId)
    );

    // 4. Targeting self or wrong target falls back deterministically.
    let bad_target = LocalLlmBotDecision {
        target_player: Some(PlayerId(1)),
        ..valid.clone()
    };
    let res_bad_target = parse_or_fallback_bot_decision(
        &serde_json::to_string(&bad_target).expect("serialize"),
        &prompt,
        &fallback,
        HsrBotCharacter::FuXuan,
        11,
    );
    assert!(!res_bad_target.used_llm_decision);
    assert_eq!(
        res_bad_target.fallback_reason,
        Some(DecisionFallbackReason::IllegalTargetPlayer)
    );

    // 5. Spoiler token in banter triggers SpoilerLeakDetected fallback.
    let spoiler_word = ["Nihi", "lux"].concat();
    let bad_spoiler = LocalLlmBotDecision {
        banter_line: format!("I heard {spoiler_word} laugh."),
        ..valid.clone()
    };
    let res_spoiler = parse_or_fallback_bot_decision(
        &serde_json::to_string(&bad_spoiler).expect("serialize"),
        &prompt,
        &fallback,
        HsrBotCharacter::FuXuan,
        11,
    );
    assert!(!res_spoiler.used_llm_decision);
    assert_eq!(
        res_spoiler.fallback_reason,
        Some(DecisionFallbackReason::SpoilerLeakDetected)
    );
    assert!(!contains_restricted_spoiler(&res_spoiler.banter_line));

    // 6. Malformed JSON falls back deterministically.
    let res_bad_json = parse_or_fallback_bot_decision(
        "{not valid json",
        &prompt,
        &fallback,
        HsrBotCharacter::FuXuan,
        11,
    );
    assert!(!res_bad_json.used_llm_decision);
    assert_eq!(
        res_bad_json.fallback_reason,
        Some(DecisionFallbackReason::InvalidJson)
    );

    // 7. Scrubber strips mixed-case spoiler tokens and non-ASCII bytes cleanly.
    let mixed = ["NiHi", "LuX"].concat();
    let scrubbed = scrub_spoiler_text(&format!("Test {mixed} ok!"));
    assert_eq!(scrubbed, "Test [redacted] ok!");
    assert!(!contains_restricted_spoiler(&scrubbed));
    assert!(is_printable_ascii(&scrubbed));
}
