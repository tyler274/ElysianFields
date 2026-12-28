//! G142.19 QA regression tests for `ef-mtg-mechanics` covering:
//! - State-based actions (life, empty library, poison, commander damage, zero toughness,
//!   lethal damage, token cease-to-exist, legend rule, planeswalker/saga/battle/attachment SBAs).
//! - CR 903.9 commander zone-change replacement and CR 903.8 commander tax accounting.
//! - Overflow/bounds guards and deterministic serialized replay digests.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_mechanics::{
    AttachmentKind, AttachmentSbaAction, AttachmentState, BattleSbaAction, BattleState, HostKind,
    HostSnapshot, LayerGuardError, LegendRuleViolation, LegendaryPermanent, LoyaltyAbility,
    MechanicError, PlaneswalkerSbaAction, PlaneswalkerState, SagaChapter, SagaSbaAction, SagaState,
    SorceryTimingContext, activate_loyalty_ability, advance_saga_lore,
    apply_damage_to_planeswalker, audit_legend_resolution_uniqueness, check_attachment_sba,
    check_battle_sba, check_planeswalker_sba, check_saga_sba, deal_damage_to_battle,
    detach_on_host_departure, detect_legend_rule_violations, mark_saga_stack_clear,
    resolve_all_legend_violations_unique, resolve_legend_rule_choice, run_mechanics_parity_suite,
    saga_chapter_step_pure,
};
use ef_mtg_rules::{
    AbilityEffectKind, COMMANDER_TAX_PER_CAST, CardDefId, CardKind, ColorIdentity, CommanderStatus,
    CommanderTracker, CounterKind, DestroyReason, FormatRules, GameAction, GameEngine, GameState,
    IllegalityReason, LETHAL_COMMANDER_DAMAGE, LETHAL_POISON_COUNTERS, LegendEntry,
    LibraryDrawState, LossReason, ManaCost, ManaSymbol, ManaUnit, ObjectId, ObjectMetadata,
    PermanentState, Phase, PlayerId, PlayerStatus, ReplacementEvent, ReplacementOutcome, SbaAction,
    SpellTiming, SummoningSickness, TapState, TargetRequirement, ZoneId, ZoneKind,
    apply_commander_hand_or_library_replacement,
};

fn make_permanent(
    object_id: ObjectId,
    controller: PlayerId,
    owner: PlayerId,
    power: i32,
    toughness: i32,
    is_creature: bool,
) -> PermanentState {
    PermanentState {
        object_id,
        card_def_id: CardDefId::new(format!("card_{}", object_id.0)),
        controller,
        owner,
        tapped_state: TapState::Untapped,
        counters: BTreeMap::new(),
        power,
        toughness,
        marked_damage: 0,
        is_creature,
    }
}

#[test]
fn player_loss_sbas_cover_life_library_poison_and_commander_damage_thresholds() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let cmd_a = ObjectId(101);
    let cmd_b = ObjectId(102);

    let mut state = GameState::new_game(FormatRules::Commander, vec![p1, p2, p3])
        .expect("valid 3-player commander game");

    // Just below all thresholds: zero loss SBAs.
    state.players.get_mut(&p1).expect("p1").life = 1;
    state.players.get_mut(&p1).expect("p1").poison_counters = LETHAL_POISON_COUNTERS - 1;
    let _ = state
        .commander_tracker
        .record_commander_combat_damage(p1, cmd_a, 10);
    let _ = state
        .commander_tracker
        .record_commander_combat_damage(p1, cmd_b, 10);
    assert!(state.check_state_based_actions().is_empty());

    // Combined 21 across two different commanders (10 + 11) is NOT lethal (CR 903.10a).
    let _ = state
        .commander_tracker
        .record_commander_combat_damage(p1, cmd_b, 1);
    assert!(state.check_state_based_actions().is_empty());

    // Exact thresholds on separate seats.
    state.players.get_mut(&p1).expect("p1").life = 0;
    state.players.get_mut(&p1).expect("p1").library_draw_state = LibraryDrawState::DrewFromEmpty;
    state.players.get_mut(&p1).expect("p1").poison_counters = LETHAL_POISON_COUNTERS;
    let _ = state.commander_tracker.record_commander_combat_damage(
        p1,
        cmd_a,
        LETHAL_COMMANDER_DAMAGE - 10,
    );

    // Primary check emits one loss reason per seat; non-short-circuiting emits all four.
    let primary = state.check_state_based_actions();
    assert_eq!(primary.len(), 1);
    assert_eq!(
        primary[0],
        SbaAction::PlayerLoses {
            player: p1,
            reason: LossReason::ZeroOrLessLife
        }
    );

    let all_losses = state.check_all_player_loss_sbas();
    assert_eq!(all_losses.len(), 4);
    assert!(all_losses.contains(&SbaAction::PlayerLoses {
        player: p1,
        reason: LossReason::ZeroOrLessLife
    }));
    assert!(all_losses.contains(&SbaAction::PlayerLoses {
        player: p1,
        reason: LossReason::EmptyLibraryDraw
    }));
    assert!(all_losses.contains(&SbaAction::PlayerLoses {
        player: p1,
        reason: LossReason::LethalPoison
    }));
    assert!(all_losses.contains(&SbaAction::PlayerLoses {
        player: p1,
        reason: LossReason::LethalCommanderDamage(cmd_a)
    }));

    // Standard format ignores 21+ commander damage.
    let mut std_state =
        GameState::new_game(FormatRules::Standard, vec![p1, p2]).expect("valid standard game");
    let _ = std_state
        .commander_tracker
        .record_commander_combat_damage(p1, cmd_a, u32::MAX);
    assert!(std_state.check_state_based_actions().is_empty());
}

#[test]
fn creature_sbas_and_token_cease_to_exist_handle_counters_and_bounds() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut state =
        GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("valid commander game");

    // 0-toughness creature -> destroyed (CR 704.5f).
    let zero_t = ObjectId(1);
    let mut c_zero = make_permanent(zero_t, p1, p1, 2, 2, true);
    let _ = c_zero.counters.insert(CounterKind::MinusOneMinusOne, 2);
    let _ = state.permanents.insert(zero_t, c_zero);

    // Lethal damage creature -> destroyed (CR 704.5g).
    let lethal = ObjectId(2);
    let mut c_lethal = make_permanent(lethal, p1, p1, 3, 4, true);
    c_lethal.marked_damage = 4;
    let _ = state.permanents.insert(lethal, c_lethal);

    // Non-creature permanent with 0 toughness and marked damage is immune.
    let artifact = ObjectId(3);
    let mut non_creature = make_permanent(artifact, p1, p1, 0, 0, false);
    non_creature.marked_damage = u32::MAX;
    let _ = state.permanents.insert(artifact, non_creature);

    // Extreme saturating counters: +u32::MAX / toughness i32::MIN stays <= 0.
    let extreme = ObjectId(4);
    let mut c_extreme = make_permanent(extreme, p1, p1, 0, i32::MIN, true);
    let _ = c_extreme
        .counters
        .insert(CounterKind::PlusOnePlusOne, u32::MAX);
    let _ = state.permanents.insert(extreme, c_extreme);

    let sbas = state.check_state_based_actions();
    assert!(sbas.contains(&SbaAction::DestroyPermanent {
        object_id: zero_t,
        reason: DestroyReason::ZeroOrLessToughness
    }));
    assert!(sbas.contains(&SbaAction::DestroyPermanent {
        object_id: lethal,
        reason: DestroyReason::LethalDamage
    }));
    assert!(sbas.contains(&SbaAction::DestroyPermanent {
        object_id: extreme,
        reason: DestroyReason::ZeroOrLessToughness
    }));
    assert!(!sbas.iter().any(|a| matches!(
        a,
        SbaAction::DestroyPermanent { object_id, .. } if *object_id == artifact
    )));

    // Token cease-to-exist (CR 704.5d): removes from graveyard, leaves battlefield intact.
    let bf_id = ZoneId(1);
    let gy_id = ZoneId(2);
    let mut bf = ef_mtg_rules::ZoneContents::new(bf_id, ZoneKind::Battlefield, None);
    let mut gy = ef_mtg_rules::ZoneContents::new(gy_id, ZoneKind::Graveyard, Some(p1));
    let tok_bf = ObjectId(50);
    let tok_gy = ObjectId(51);
    bf.push_top(tok_bf);
    gy.push_top(tok_gy);
    let _ = state.zones.insert(bf_id, bf);
    let _ = state.zones.insert(gy_id, gy);

    let token_ids = BTreeSet::from([tok_bf, tok_gy]);
    let cease = state.check_token_cease_to_exist_sbas(&token_ids);
    assert_eq!(cease.len(), 1);
    assert_eq!(cease[0].object_id, tok_gy);
    state.apply_token_cease_to_exist_sbas(&cease);
    assert!(state.zones[&bf_id].contains(tok_bf));
    assert!(!state.zones[&gy_id].contains(tok_gy));
}

#[test]
fn legend_rule_sbas_enforce_authoritative_controller_and_fail_closed_choices() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);

    // GameState legend-rule check uses authoritative controller from `permanents`.
    let mut state =
        GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("valid commander game");
    let gy_id = ZoneId(10);
    let _ = state.zones.insert(
        gy_id,
        ef_mtg_rules::ZoneContents::new(gy_id, ZoneKind::Graveyard, Some(p1)),
    );
    let _ = state
        .permanents
        .insert(ObjectId(1), make_permanent(ObjectId(1), p1, p1, 3, 3, true));
    let _ = state
        .permanents
        .insert(ObjectId(2), make_permanent(ObjectId(2), p1, p1, 3, 3, true));
    let _ = state
        .permanents
        .insert(ObjectId(3), make_permanent(ObjectId(3), p2, p2, 3, 3, true));

    let entries = vec![
        LegendEntry {
            object_id: ObjectId(1),
            controller: p2, // stale caller controller overridden by state.permanents (p1)
            name: "Kafka".to_owned(),
            is_legendary: true,
        },
        LegendEntry {
            object_id: ObjectId(2),
            controller: p1,
            name: "Kafka".to_owned(),
            is_legendary: true,
        },
        LegendEntry {
            object_id: ObjectId(3),
            controller: p2,
            name: "Kafka".to_owned(),
            is_legendary: true,
        },
        LegendEntry {
            object_id: ObjectId(99), // not on battlefield -> ignored
            controller: p1,
            name: "Kafka".to_owned(),
            is_legendary: true,
        },
    ];
    let conflicts = state.check_legend_rule_sbas(&entries);
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].controller, p1);
    assert_eq!(conflicts[0].permanents, vec![ObjectId(1), ObjectId(2)]);

    // Invalid keep choice does not mutate state.
    assert!(
        state
            .apply_legend_rule_sba(&conflicts[0], ObjectId(3))
            .is_none()
    );
    assert!(state.permanents.contains_key(&ObjectId(1)));
    assert!(state.permanents.contains_key(&ObjectId(2)));

    let moved = state
        .apply_legend_rule_sba(&conflicts[0], ObjectId(2))
        .expect("valid keep choice");
    assert_eq!(moved, vec![ObjectId(1)]);
    assert!(state.zones[&gy_id].contains(ObjectId(1)));
    assert!(state.permanents.contains_key(&ObjectId(2)));

    // Mechanics-level 3-way conflict + duplicate ID guard.
    let perms = vec![
        LegendaryPermanent {
            object_id: ObjectId(11),
            controller: p1,
            owner: p1,
            name: "Welt".to_owned(),
        },
        LegendaryPermanent {
            object_id: ObjectId(12),
            controller: p1,
            owner: p1,
            name: "Welt".to_owned(),
        },
        LegendaryPermanent {
            object_id: ObjectId(13),
            controller: p1,
            owner: p1,
            name: "Welt".to_owned(),
        },
    ];
    let v = detect_legend_rule_violations(&perms);
    let r = resolve_legend_rule_choice(&v[0], ObjectId(12)).expect("keep 12");
    let audit = audit_legend_resolution_uniqueness(&v[0], &r).expect("audit ok");
    assert_eq!(audit.binned_count, 2);
    assert_eq!(audit.total_count, 3);
    assert!(matches!(
        resolve_all_legend_violations_unique(&perms, &[]),
        Err(LayerGuardError::LegendMissingChoice { .. })
    ));
    let dup_violation = LegendRuleViolation {
        controller: p1,
        name: "Welt".to_owned(),
        permanents: vec![ObjectId(11), ObjectId(11)],
    };
    assert!(matches!(
        resolve_legend_rule_choice(&dup_violation, ObjectId(11)),
        Err(MechanicError::InvalidLegendRuleKeep { .. })
    ));
}

#[test]
fn commander_tax_saturation_and_cr903_9_zone_change_replacement() {
    // Tracker tax progression and saturation guard.
    let mut tracker = CommanderTracker::new();
    let cmd_a = ObjectId(700);
    let cmd_b = ObjectId(701);
    assert_eq!(tracker.commander_tax(cmd_a), 0);
    assert_eq!(
        tracker.record_cast_from_command_zone(cmd_a),
        COMMANDER_TAX_PER_CAST
    );
    assert_eq!(
        tracker.record_cast_from_command_zone(cmd_a),
        2 * COMMANDER_TAX_PER_CAST
    );
    assert_eq!(tracker.commander_tax(cmd_b), 0);
    let _ = tracker.command_zone_casts.insert(cmd_b, u32::MAX);
    assert_eq!(tracker.record_cast_from_command_zone(cmd_b), u32::MAX);

    // End-to-end GameEngine commander cast -> tax enforcement -> CR 903.9a destruction redirect.
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine =
        GameEngine::new(FormatRules::Commander, vec![p1, p2]).expect("engine initializes");
    engine.state.game.phase = Phase::PrecombatMain;
    engine.state.game.priority.grant_to_active(p1);

    let commander_meta = ObjectMetadata {
        object_id: cmd_a,
        card_def_id: CardDefId::new("cmd_a"),
        name: "Commander A".to_owned(),
        owner: p1,
        controller: p1,
        kind: CardKind::Creature,
        timing: SpellTiming::Sorcery,
        mana_cost: ManaCost::new(vec![ManaSymbol::Generic(1)]),
        mana_production: Vec::new(),
        power_toughness: Some((2, 2)),
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Commander,
        target_requirement: TargetRequirement::None,
        spell_effect: Some(AbilityEffectKind::Custom("none".to_owned())),
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: vec!["Legendary".to_owned(), "Creature".to_owned()],
        color_identity: ColorIdentity::EMPTY,
    };
    engine.register_card_in_zone(commander_meta, ZoneKind::Command, None);

    // First cast with {1} succeeds and bumps tax to {2}.
    engine
        .state
        .game
        .players
        .get_mut(&p1)
        .expect("p1")
        .mana_pool
        .add(ManaUnit::Colorless, 1);
    let _ = engine
        .apply_action(
            p1,
            GameAction::CastSpell {
                object_id: cmd_a,
                targets: Vec::new(),
                from_command_zone: true,
            },
        )
        .expect("first commander cast succeeds");
    assert_eq!(engine.state.game.commander_tracker.commander_tax(cmd_a), 2);

    // Resolve spell onto battlefield and deal lethal damage via SBA.
    let _ = engine
        .apply_action(p1, GameAction::ResolveTopOfStack)
        .expect("commander resolves");
    engine
        .state
        .game
        .permanents
        .get_mut(&cmd_a)
        .expect("on battlefield")
        .marked_damage = 5;
    let (sbas, outcomes) = engine.run_sba_with_replacements();
    assert_eq!(sbas.len(), 1);
    assert!(matches!(
        outcomes.as_slice(),
        [ReplacementOutcome::Replaced {
            resulting_event: ReplacementEvent::ZoneChange {
                to: ZoneKind::Command,
                ..
            },
            rule_ref,
            ..
        }] if rule_ref == "CR 903.9a"
    ));

    // Second cast with only {1} (missing {2} commander tax) fails with CommanderTaxRequired.
    engine
        .state
        .game
        .players
        .get_mut(&p1)
        .expect("p1")
        .mana_pool
        .add(ManaUnit::Colorless, 1);
    let err = engine
        .apply_action(
            p1,
            GameAction::CastSpell {
                object_id: cmd_a,
                targets: Vec::new(),
                from_command_zone: true,
            },
        )
        .expect_err("second cast without tax must fail");
    assert!(matches!(
        err,
        IllegalityReason::CommanderTaxRequired { tax: 2 }
    ));

    // CR 903.9b library redirect opt-in works and leaves graveyard events untouched.
    let to_lib = ReplacementEvent::ZoneChange {
        object_id: cmd_a,
        commander_status: CommanderStatus::Commander,
        from: ZoneKind::Battlefield,
        to: ZoneKind::Library,
    };
    assert!(matches!(
        apply_commander_hand_or_library_replacement(to_lib, true, 55),
        ReplacementOutcome::Replaced {
            resulting_event: ReplacementEvent::ZoneChange {
                to: ZoneKind::Command,
                ..
            },
            rule_ref,
            ..
        } if rule_ref == "CR 903.9b"
    ));
}

#[test]
fn extended_mechanics_sbas_and_overflow_guards_behave_safely() {
    let p1 = PlayerId(1);
    let timing = SorceryTimingContext::new(p1, Phase::PrecombatMain, true);

    // Planeswalker overflow + zero-loyalty SBA (CR 704.5i).
    let mut pw = PlaneswalkerState {
        object_id: ObjectId(300),
        controller: p1,
        loyalty: u32::MAX,
        activated_this_turn: false,
        abilities: vec![LoyaltyAbility {
            ability_index: 0,
            delta: 1,
            effect_label: "overflow".to_owned(),
        }],
    };
    assert!(matches!(
        activate_loyalty_ability(&mut pw, p1, 0, timing),
        Err(MechanicError::LoyaltyOverflow { .. })
    ));
    assert_eq!(apply_damage_to_planeswalker(&mut pw, u32::MAX), 0);
    assert!(matches!(
        check_planeswalker_sba(&[pw]).as_slice(),
        [PlaneswalkerSbaAction::PutIntoGraveyard { .. }]
    ));

    // Saga saturating lore add + stack-held sacrifice suppression (CR 704.5s).
    let mut saga = SagaState {
        object_id: ObjectId(301),
        controller: p1,
        lore_counters: u32::MAX - 1,
        chapters: vec![SagaChapter {
            chapter: 1,
            effect_label: "only".to_owned(),
        }],
        source_on_stack: false,
    };
    let step = saga_chapter_step_pure(u32::MAX - 1, 10, 1, true);
    assert_eq!(step.new_lore, u32::MAX);
    assert!(step.blocked_by_stack && !step.should_sacrifice);
    saga.lore_counters = 0;
    let triggered = advance_saga_lore(&mut saga, u32::MAX);
    assert_eq!(triggered.len(), 1);
    assert!(check_saga_sba(&[saga.clone()]).is_empty());
    mark_saga_stack_clear(&mut saga);
    assert!(matches!(
        check_saga_sba(&[saga]).as_slice(),
        [SagaSbaAction::Sacrifice { .. }]
    ));

    // Battle saturating damage -> defeat SBA (CR 704.5v).
    let mut battle = BattleState {
        object_id: ObjectId(302),
        owner: p1,
        controller: p1,
        protector: PlayerId(2),
        defense: 3,
        transformed_back_face: CardDefId::new("battle_back"),
    };
    assert_eq!(deal_damage_to_battle(&mut battle, u32::MAX), 0);
    assert!(matches!(
        check_battle_sba(&[battle]).as_slice(),
        [BattleSbaAction::DefeatAndCastTransformed { .. }]
    ));

    // Attachment SBAs: Aura binned, Equipment/Fortification retained unattached.
    let host_id = ObjectId(400);
    let mut attachments = vec![
        AttachmentState {
            object_id: ObjectId(401),
            kind: AttachmentKind::Aura,
            controller: p1,
            attached_to: Some(host_id),
            equip_cost: None,
        },
        AttachmentState {
            object_id: ObjectId(402),
            kind: AttachmentKind::Equipment,
            controller: p1,
            attached_to: Some(host_id),
            equip_cost: None,
        },
    ];
    let detached = detach_on_host_departure(&mut attachments, host_id);
    assert_eq!(detached, vec![ObjectId(401), ObjectId(402)]);
    let sbas = check_attachment_sba(&attachments, &[]);
    assert!(matches!(
        sbas.as_slice(),
        [AttachmentSbaAction::PutAuraIntoGraveyard { object_id, .. }] if *object_id == ObjectId(401)
    ));
    let legal_host = HostSnapshot {
        object_id: host_id,
        controller: p1,
        kind: HostKind::Creature,
        legal_for_aura: true,
    };
    assert!(check_attachment_sba(&attachments, &[legal_host]).len() == 1);
}

#[test]
fn deterministic_game_state_snapshot_and_mechanics_parity_replay_match() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let build_snapshot = || {
        let mut state =
            GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("valid game");
        state.players.get_mut(&p1).expect("p1").poison_counters = 4;
        let _ = state
            .commander_tracker
            .record_cast_from_command_zone(ObjectId(88));
        let _ = state
            .commander_tracker
            .record_commander_combat_damage(p2, ObjectId(88), 7);
        let _ = state
            .permanents
            .insert(ObjectId(1), make_permanent(ObjectId(1), p1, p1, 4, 4, true));
        let json = state.to_snapshot_json().expect("snapshot serialize");
        let restored = GameState::from_snapshot_json(&json).expect("snapshot deserialize");
        assert_eq!(restored, state);
        (json, run_mechanics_parity_suite())
    };

    let (json_a, suite_a) = build_snapshot();
    let (json_b, suite_b) = build_snapshot();
    assert_eq!(json_a, json_b);
    assert_eq!(suite_a, suite_b);
    assert!(suite_a.all_passed);
    assert_eq!(
        PlayerStatus::Active,
        GameState::from_snapshot_json(&json_a)
            .expect("round-trip")
            .players[&p1]
            .status
    );
}
