#![forbid(unsafe_code)]

//! Integration QA covering turn-stop override precedence, London Mulligan and
//! Bo3 sideboard conservation, adaptive tooltip generation, and card anatomy
//! explainer stack depth/layout clamping invariants.

use ef_arena_ux::{
    BO3_MAX_SIDEBOARD_CARDS, BO3_MIN_MAINDECK_CARDS, Bo3DecklistPool, ControlMode,
    LONDON_STARTING_HAND_SIZE, MAX_EXPLAINER_CARDS, MAX_EXPLAINER_DEPTH, MAX_LONDON_MULLIGANS,
    MulliganSideboardError, PriorityStopConfig, RewindOffer, TooltipTone, TurnStopOverrideDecision,
    apply_bo3_swap_pure, apply_london_mulligan_partition, build_action_tooltip,
    build_explainer_stack_bounded, compute_layout_height_clamped, compute_london_mulligan_pure,
    evaluate_phase_stop_with_config, evaluate_turn_stop_override_pure, extract_mechanics_from_text,
    tokenize_mana_cost,
};
use ef_mtg_rules::{ActionLegality, Phase};
use ef_mtg_tutorial::GuidanceLevel;

#[test]
fn turn_stop_override_precedence_and_smart_pass_hold() {
    assert_eq!(
        evaluate_turn_stop_override_pure(true, false, 0),
        TurnStopOverrideDecision::PauseFullControl
    );
    assert_eq!(
        evaluate_turn_stop_override_pure(false, true, 0),
        TurnStopOverrideDecision::PauseExplicitStop
    );
    assert_eq!(
        evaluate_turn_stop_override_pure(false, false, 2),
        TurnStopOverrideDecision::PauseLegalActionAvailable
    );
    assert_eq!(
        evaluate_turn_stop_override_pure(false, false, 0),
        TurnStopOverrideDecision::AutoPass
    );

    let mut cfg = PriorityStopConfig::default();
    cfg.own_turn_stops.insert(Phase::PrecombatMain);
    assert_eq!(
        evaluate_phase_stop_with_config(Phase::PrecombatMain, true, 0, &cfg),
        TurnStopOverrideDecision::PauseExplicitStop
    );
    assert_eq!(
        evaluate_phase_stop_with_config(Phase::PrecombatMain, false, 0, &cfg),
        TurnStopOverrideDecision::AutoPass
    );
    cfg.control_mode = ControlMode::FullControl;
    assert_eq!(
        evaluate_phase_stop_with_config(Phase::PostcombatMain, false, 0, &cfg),
        TurnStopOverrideDecision::PauseFullControl
    );
}

#[test]
fn london_mulligan_and_bo3_sideboard_conservation_fail_closed() {
    let keep_6 = compute_london_mulligan_pure(60, 1, 1);
    assert!(keep_6.valid);
    assert_eq!(keep_6.drawn_hand, LONDON_STARTING_HAND_SIZE);
    assert_eq!(keep_6.kept_hand, 6);
    assert_eq!(keep_6.remaining_library, 54);

    let invalid_bottom = compute_london_mulligan_pure(60, 2, 1);
    assert!(!invalid_bottom.valid);
    let too_many_mulls = compute_london_mulligan_pure(60, MAX_LONDON_MULLIGANS + 1, 7);
    assert!(!too_many_mulls.valid);

    let lib: Vec<u32> = (10..63).collect();
    let hand: Vec<u32> = (1..8).collect();
    let out = apply_london_mulligan_partition(&lib, &hand, &[3, 7], 2).expect("mull to 5");
    assert_eq!(out.kept_hand_ids.len(), 5);
    assert_eq!(out.resulting_library_ids.len(), lib.len() + 2);
    assert_eq!(
        apply_london_mulligan_partition(&lib, &hand, &[99], 1),
        Err(MulliganSideboardError::BottomCardNotInHand { card_id: 99 })
    );
    assert_eq!(
        apply_london_mulligan_partition(&lib, &hand, &[1], 2),
        Err(MulliganSideboardError::WrongBottomCount {
            got: 1,
            required: 2,
        })
    );

    let ok_swap = apply_bo3_swap_pure(BO3_MIN_MAINDECK_CARDS, BO3_MAX_SIDEBOARD_CARDS, 2, 2);
    assert!(ok_swap.valid);
    assert_eq!(ok_swap.maindeck, BO3_MIN_MAINDECK_CARDS);
    assert_eq!(ok_swap.sideboard, BO3_MAX_SIDEBOARD_CARDS);
    assert!(!apply_bo3_swap_pure(BO3_MIN_MAINDECK_CARDS, BO3_MAX_SIDEBOARD_CARDS, 2, 1).valid);

    let mut pool = Bo3DecklistPool {
        maindeck_cards: (0..60).collect(),
        sideboard_cards: (60..75).collect(),
    };
    let swapped = pool.swap_cards(&[1, 2], &[60, 61]).expect("valid swap");
    assert_eq!(swapped.total, 75);
    assert_eq!(pool.maindeck_cards.len(), 60);
    assert_eq!(pool.sideboard_cards.len(), 15);
    assert!(pool.swap_cards(&[999], &[2]).is_err());
}

#[test]
fn adaptive_legal_tooltips_and_explainer_bounds_are_deterministic_and_ascii() {
    for guidance in [
        GuidanceLevel::HandHeld,
        GuidanceLevel::ContextualHints,
        GuidanceLevel::CoachOnDemand,
        GuidanceLevel::Experienced,
    ] {
        let card = build_action_tooltip("Cast Bolt", &ActionLegality::Legal, guidance);
        assert!(card.headline.is_ascii());
        assert!(card.body.is_ascii());
        assert_eq!(card.offer_rewind, RewindOffer::Hide);
        if guidance == GuidanceLevel::HandHeld {
            assert_eq!(card.tone, TooltipTone::Encouraging);
        }
    }

    let mana = tokenize_mana_cost("{2}{R}{U}");
    assert_eq!(mana.len(), 3);
    let mechanics =
        extract_mechanics_from_text(&[], &[], "Flying, Lifelink, Vigilance", "Creature");
    assert!(!mechanics.is_empty());

    let stack = build_explainer_stack_bounded(&mechanics, 99, 999);
    assert!(stack.len() <= MAX_EXPLAINER_CARDS);
    assert!(
        stack
            .iter()
            .all(|entry| entry.depth <= MAX_EXPLAINER_DEPTH && entry.title.is_ascii())
    );

    let (h_fit, ovf_fit) = compute_layout_height_clamped(200, 4, 24, 1, 8);
    assert!((h_fit, ovf_fit) == (104, false));
    let (h_cap, ovf_cap) = compute_layout_height_clamped(100, 10, 24, 2, 8);
    assert!((h_cap, ovf_cap) == (100, true));
}
