#![forbid(unsafe_code)]

use ef_mtg_bot_ai::{
    BotActionChoice, DeckArchetype, LETHAL_COMMANDER_THRESHOLD, LegalActionFlags,
    MAX_BOT_SEARCH_DEPTH, MAX_INTERACTION_RESERVE_MANA, SeatBoardSummary,
    choose_multiplayer_action, clamp_search_depth_pure, compute_mana_reservation_pure,
    detect_lethal_attack_pure, evaluate_multiplayer_threats, scrub_spoiler_text,
};
use ef_mtg_rules::PlayerId;

fn seat(id: u32, life: i32, power: i32, combo_pieces: usize, is_monarch: bool) -> SeatBoardSummary {
    SeatBoardSummary {
        player: PlayerId(id),
        life,
        commander_damage_dealt_max: 0,
        total_power: power,
        creature_count: usize::from(power > 0),
        cards_in_hand: 4,
        open_mana: 4,
        combo_pieces_in_play: combo_pieces,
        is_monarch,
        has_initiative: false,
        is_goaded_by: None,
    }
}

#[test]
fn threat_assessment_handles_empty_list_excludes_evaluator_and_ranks_deterministically() {
    let empty = evaluate_multiplayer_threats(PlayerId(0), DeckArchetype::CedhMidrangeValue, &[]);
    assert!(empty.ranked_targets.is_empty());
    assert_eq!(empty.highest_threat, None);

    let seats = vec![
        seat(0, 40, 2, 0, false),
        seat(1, 35, 3, 0, false),
        seat(2, 40, 12, 2, true),
        seat(3, 25, 1, 0, false),
    ];
    let a = evaluate_multiplayer_threats(PlayerId(0), DeckArchetype::CedhMidrangeValue, &seats);
    let b = evaluate_multiplayer_threats(PlayerId(0), DeckArchetype::CedhMidrangeValue, &seats);
    assert_eq!(a, b);
    assert_eq!(a.highest_threat, Some(PlayerId(2)));
    assert_eq!(a.ranked_targets.len(), 3);
    assert!(a.ranked_targets.iter().all(|s| s.target != PlayerId(0)));
}

#[test]
fn multiplayer_policy_respects_legal_flags_and_bounds_eval_helpers() {
    let seats = vec![
        seat(0, 40, 10, 0, false),
        seat(1, 10, 1, 0, false),
        seat(2, 40, 1, 0, false),
    ];

    // With only PASS_PRIORITY legal, AI must never invent an illegal action.
    let pass_only = choose_multiplayer_action(
        PlayerId(0),
        DeckArchetype::VoltronCommanderDamage,
        &seats,
        LegalActionFlags::PASS_PRIORITY,
        7,
    );
    assert_eq!(pass_only.choice, BotActionChoice::PassPriority);

    // Identical seed and state produce identical decision.
    let flags = LegalActionFlags::from_bits(
        LegalActionFlags::PLAY_LAND.bits()
            | LegalActionFlags::CAST_SPELL.bits()
            | LegalActionFlags::ATTACK.bits(),
    );
    let d1 = choose_multiplayer_action(
        PlayerId(0),
        DeckArchetype::CedhMidrangeValue,
        &seats,
        flags,
        1234,
    );
    let d2 = choose_multiplayer_action(
        PlayerId(0),
        DeckArchetype::CedhMidrangeValue,
        &seats,
        flags,
        1234,
    );
    assert_eq!(d1, d2);

    // Pure eval bounds and spoiler scrubber.
    assert_eq!(clamp_search_depth_pure(u8::MAX), MAX_BOT_SEARCH_DEPTH);
    let reserve = compute_mana_reservation_pure(10, 20, true);
    assert!(reserve.reserved_for_interaction <= MAX_INTERACTION_RESERVE_MANA);
    assert_eq!(
        reserve.reserved_for_interaction + reserve.spendable_mainphase,
        reserve.total_mana
    );
    let _ = detect_lethal_attack_pure(21, 40, 0, 21);
    assert_eq!(LETHAL_COMMANDER_THRESHOLD, 21);

    let gated = concat!("Ni", "hi", "lux");
    let scrubbed = scrub_spoiler_text(&format!("Speaker {gated} speaks."));
    assert!(
        !scrubbed
            .to_ascii_lowercase()
            .contains(&gated.to_ascii_lowercase())
    );
    assert!(scrubbed.is_ascii());
}
