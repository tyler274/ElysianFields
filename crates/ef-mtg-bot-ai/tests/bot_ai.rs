//! Integration tests for `ef-mtg-bot-ai`.

use ef_mtg_bot_ai::{
    BotActionChoice, DeckArchetype, LegalActionFlags, SeatBoardSummary, all_archetypes,
    archetype_profile, build_archetype_deck_blueprint, choose_multiplayer_action,
    evaluate_multiplayer_threats,
};
use ef_mtg_rules::PlayerId;

fn passive_seat(player: PlayerId) -> SeatBoardSummary {
    SeatBoardSummary {
        player,
        life: 40,
        commander_damage_dealt_max: 0,
        total_power: 1,
        creature_count: 1,
        cards_in_hand: 4,
        open_mana: 1,
        combo_pieces_in_play: 0,
        is_monarch: false,
        has_initiative: false,
        is_goaded_by: None,
    }
}

#[test]
fn all_ten_archetypes_build_valid_deterministic_blueprints() {
    let archetypes = all_archetypes();
    assert_eq!(archetypes.len(), 10);

    for (idx, archetype) in archetypes.iter().copied().enumerate() {
        let seat = PlayerId(u32::try_from(idx + 1).expect("seat index fits u32"));
        let profile = archetype_profile(archetype);
        assert!(!profile.display_name.is_empty());
        assert!(!profile.signature_cards.is_empty());
        assert!((0.0..=1.0).contains(&profile.aggression));
        assert!((0.0..=1.0).contains(&profile.interaction_hold));
        assert!((0.0..=1.0).contains(&profile.combo_focus));
        assert!((0.0..=1.0).contains(&profile.political_bias));

        let first = build_archetype_deck_blueprint(archetype, seat, 42);
        let second = build_archetype_deck_blueprint(archetype, seat, 42);
        let alt_seed = build_archetype_deck_blueprint(archetype, seat, 99);

        assert_eq!(first, second);
        assert_eq!(first.seat_id, seat);
        assert_eq!(first.archetype, archetype);
        assert_eq!(first.card_names.len(), first.target_deck_size);
        assert_eq!(first.card_names[0], first.commander_name);
        assert!(!first.color_identity.is_empty());
        assert_ne!(first.blueprint_hash, alt_seed.blueprint_hash);
    }
}

#[test]
fn threat_evaluator_ranks_voltron_and_combo_above_group_hug() {
    let evaluator = PlayerId(1);
    let voltron = SeatBoardSummary {
        commander_damage_dealt_max: 18,
        total_power: 10,
        creature_count: 1,
        ..passive_seat(PlayerId(2))
    };
    let combo = SeatBoardSummary {
        combo_pieces_in_play: 2,
        open_mana: 4,
        cards_in_hand: 6,
        ..passive_seat(PlayerId(3))
    };
    let group_hug = passive_seat(PlayerId(4));

    let seats = vec![passive_seat(evaluator), group_hug, voltron, combo];
    let report = evaluate_multiplayer_threats(evaluator, DeckArchetype::CedhMidrangeValue, &seats);

    assert_eq!(report.evaluator, evaluator);
    assert_eq!(report.ranked_targets.len(), 3);
    assert!(report.ranked_targets.iter().all(|t| t.target != evaluator));

    let rank_of = |player: PlayerId| {
        report
            .ranked_targets
            .iter()
            .position(|entry| entry.target == player)
            .expect("opponent present")
    };
    assert!(rank_of(PlayerId(3)) < rank_of(PlayerId(4)));
    assert!(rank_of(PlayerId(2)) < rank_of(PlayerId(4)));
    assert_eq!(report.highest_threat, Some(PlayerId(3)));
}

#[test]
fn goad_obligation_excludes_goader_from_attack_targets() {
    let evaluator = PlayerId(1);
    let goader = PlayerId(2);
    let other_a = PlayerId(3);
    let other_b = PlayerId(4);

    let mut evaluator_seat = passive_seat(evaluator);
    evaluator_seat.is_goaded_by = Some(goader);

    // Make the goader the highest overall threat to prove Goad still forces attacking elsewhere.
    let goader_seat = SeatBoardSummary {
        commander_damage_dealt_max: 18,
        total_power: 12,
        is_monarch: true,
        ..passive_seat(goader)
    };
    let other_a_seat = SeatBoardSummary {
        has_initiative: true,
        ..passive_seat(other_a)
    };
    let other_b_seat = passive_seat(other_b);

    let seats = vec![evaluator_seat, goader_seat, other_a_seat, other_b_seat];
    let report =
        evaluate_multiplayer_threats(evaluator, DeckArchetype::VoltronCommanderDamage, &seats);

    assert_eq!(report.highest_threat, Some(goader));
    assert!(!report.goad_forced_non_source_targets.contains(&goader));
    assert!(report.goad_forced_non_source_targets.contains(&other_a));
    assert!(report.goad_forced_non_source_targets.contains(&other_b));

    let decision = choose_multiplayer_action(
        evaluator,
        DeckArchetype::VoltronCommanderDamage,
        &seats,
        LegalActionFlags::ATTACK | LegalActionFlags::CAST_SPELL | LegalActionFlags::PLAY_LAND,
        7,
    );
    assert_eq!(decision.choice, BotActionChoice::AttackTarget);
    assert_eq!(decision.target_player, Some(other_a));
    assert_ne!(decision.target_player, Some(goader));
}

#[test]
fn hold_interaction_triggers_against_lethal_combo_with_open_mana() {
    let evaluator = PlayerId(1);
    let combo_seat = SeatBoardSummary {
        combo_pieces_in_play: 2,
        open_mana: 3,
        cards_in_hand: 5,
        ..passive_seat(PlayerId(2))
    };
    let seats = vec![
        passive_seat(evaluator),
        combo_seat,
        passive_seat(PlayerId(3)),
        passive_seat(PlayerId(4)),
    ];

    let flags = LegalActionFlags::PLAY_LAND
        | LegalActionFlags::CAST_SPELL
        | LegalActionFlags::ATTACK
        | LegalActionFlags::HOLD_INTERACTION;

    let decision = choose_multiplayer_action(
        evaluator,
        DeckArchetype::CedhRuleOfLawStax,
        &seats,
        flags,
        123,
    );

    assert_eq!(decision.choice, BotActionChoice::HoldInteraction);
    assert_eq!(decision.target_player, Some(PlayerId(2)));
    assert!(decision.threat_score > 70.0);
}

#[test]
fn tie_breaking_and_seed_determinism_are_stable() {
    let evaluator = PlayerId(10);
    let seats = vec![
        passive_seat(evaluator),
        passive_seat(PlayerId(4)),
        passive_seat(PlayerId(2)),
        passive_seat(PlayerId(3)),
    ];

    let report_a =
        evaluate_multiplayer_threats(evaluator, DeckArchetype::AristocratsTokens, &seats);
    let report_b =
        evaluate_multiplayer_threats(evaluator, DeckArchetype::AristocratsTokens, &seats);
    assert_eq!(report_a, report_b);

    let ordered_ids: Vec<PlayerId> = report_a.ranked_targets.iter().map(|t| t.target).collect();
    assert_eq!(ordered_ids, vec![PlayerId(2), PlayerId(3), PlayerId(4)]);

    let flags = LegalActionFlags::ATTACK | LegalActionFlags::CAST_SPELL;
    let d1 = choose_multiplayer_action(
        evaluator,
        DeckArchetype::AristocratsTokens,
        &seats,
        flags,
        55,
    );
    let d2 = choose_multiplayer_action(
        evaluator,
        DeckArchetype::AristocratsTokens,
        &seats,
        flags,
        55,
    );
    assert_eq!(d1, d2);
    assert_eq!(d1.target_player, Some(PlayerId(2)));
}

#[test]
fn monarch_and_initiative_increase_threat_and_group_hug_negotiates() {
    let evaluator = PlayerId(1);
    let monarch_seat = SeatBoardSummary {
        is_monarch: true,
        has_initiative: true,
        ..passive_seat(PlayerId(2))
    };
    let seats = vec![
        passive_seat(evaluator),
        monarch_seat,
        passive_seat(PlayerId(3)),
    ];

    let report = evaluate_multiplayer_threats(evaluator, DeckArchetype::GroupHugPolitics, &seats);
    assert_eq!(report.highest_threat, Some(PlayerId(2)));
    assert!(report.ranked_targets[0].score > report.ranked_targets[1].score);

    let decision = choose_multiplayer_action(
        evaluator,
        DeckArchetype::GroupHugPolitics,
        &seats,
        LegalActionFlags::ATTACK | LegalActionFlags::NEGOTIATE_POLITICS,
        9,
    );
    assert_eq!(decision.choice, BotActionChoice::NegotiatePolitics);
    assert_eq!(decision.target_player, Some(PlayerId(2)));
}

#[test]
fn serde_json_round_trip_for_all_public_types() {
    let blueprint =
        build_archetype_deck_blueprint(DeckArchetype::HsrPenaconyAlliedDraft, PlayerId(1), 17);
    let bp_json = serde_json::to_string(&blueprint).expect("serialize blueprint");
    let bp_back: ef_mtg_bot_ai::DeckBlueprint =
        serde_json::from_str(&bp_json).expect("deserialize blueprint");
    assert_eq!(blueprint, bp_back);

    let profile = archetype_profile(DeckArchetype::HsrPlanarBossSaga);
    let prof_json = serde_json::to_string(&profile).expect("serialize profile");
    let prof_back: ef_mtg_bot_ai::ArchetypeProfile =
        serde_json::from_str(&prof_json).expect("deserialize profile");
    assert_eq!(profile, prof_back);

    let seats = vec![
        passive_seat(PlayerId(1)),
        SeatBoardSummary {
            combo_pieces_in_play: 2,
            open_mana: 2,
            ..passive_seat(PlayerId(2))
        },
        passive_seat(PlayerId(3)),
    ];
    let report =
        evaluate_multiplayer_threats(PlayerId(1), DeckArchetype::SpellslingerStorm, &seats);
    let rep_json = serde_json::to_string(&report).expect("serialize report");
    let rep_back: ef_mtg_bot_ai::ThreatAssessmentReport =
        serde_json::from_str(&rep_json).expect("deserialize report");
    assert_eq!(report, rep_back);

    let decision = choose_multiplayer_action(
        PlayerId(1),
        DeckArchetype::SpellslingerStorm,
        &seats,
        LegalActionFlags::HOLD_INTERACTION | LegalActionFlags::ATTACK,
        17,
    );
    let dec_json = serde_json::to_string(&decision).expect("serialize decision");
    let dec_back: ef_mtg_bot_ai::BotTurnDecision =
        serde_json::from_str(&dec_json).expect("deserialize decision");
    assert_eq!(decision, dec_back);
}
