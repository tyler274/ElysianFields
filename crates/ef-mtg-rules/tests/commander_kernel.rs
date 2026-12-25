use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::{
    AbilityId, BeginningStep, CardDef, CardDefId, Color, ColorIdentity, CombatStep,
    CommanderDeckSpec, CommanderLegality, CommanderTracker, CounterKind, DeckValidationError,
    DestroyReason, EndingStep, FormatRules, GameState, LibraryDrawState, LossReason, ManaCost,
    ManaError, ManaPool, ManaSymbol, ManaUnit, ObjectId, PermanentState, Phase, PlayerId,
    PlayerStatus, PriorityOutcome, PriorityState, SbaAction, Stack, StackItem, StackItemKind,
    TapState, TurnOrder, ZoneContents, ZoneId, ZoneKind, validate_commander_deck,
};

fn basic_land(id: &str, name: &str, color: Color) -> CardDef {
    CardDef {
        id: CardDefId::new(id),
        name: name.to_owned(),
        color_identity: ColorIdentity::from_color(color),
        is_legendary: false,
        is_basic_land: true,
        can_be_commander: false,
        commander_legality: CommanderLegality::NotEligible,
        power_toughness: None,
    }
}

fn spell_card(id: &str, name: &str, identity: ColorIdentity) -> CardDef {
    CardDef {
        id: CardDefId::new(id),
        name: name.to_owned(),
        color_identity: identity,
        is_legendary: false,
        is_basic_land: false,
        can_be_commander: false,
        commander_legality: CommanderLegality::NotEligible,
        power_toughness: None,
    }
}

fn commander_card(
    id: &str,
    name: &str,
    identity: ColorIdentity,
    legality: CommanderLegality,
) -> CardDef {
    CardDef {
        id: CardDefId::new(id),
        name: name.to_owned(),
        color_identity: identity,
        is_legendary: true,
        is_basic_land: false,
        can_be_commander: true,
        commander_legality: legality,
        power_toughness: Some((3, 4)),
    }
}

fn make_valid_azorius_deck() -> CommanderDeckSpec {
    let azorius =
        ColorIdentity::from_color(Color::White).union(ColorIdentity::from_color(Color::Blue));
    let commander = commander_card(
        "cmd-azorius",
        "Archivist Sovereign",
        azorius,
        CommanderLegality::Single,
    );

    let mut main_deck = Vec::with_capacity(99);
    for idx in 0..63 {
        let identity = match idx % 3 {
            0 => ColorIdentity::from_color(Color::White),
            1 => ColorIdentity::from_color(Color::Blue),
            _ => ColorIdentity::EMPTY,
        };
        main_deck.push(spell_card(
            &format!("card-{idx:02}"),
            &format!("Relic #{idx}"),
            identity,
        ));
    }
    for _ in 0..18 {
        main_deck.push(basic_land("basic-plains", "Plains", Color::White));
        main_deck.push(basic_land("basic-island", "Island", Color::Blue));
    }

    CommanderDeckSpec {
        commanders: vec![commander],
        main_deck,
    }
}

#[test]
fn four_player_apnap_priority_rotation_resets_on_action() {
    let players = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mut order = TurnOrder::new(players).expect("4 players valid");
    let apnap = order.apnap_order();
    assert_eq!(
        apnap,
        vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)]
    );

    let mut priority = PriorityState::new();
    priority.grant_to_active(order.active_player());
    assert_eq!(priority.holder(), Some(PlayerId(1)));

    // P1 and P2 pass; P3 acts, resetting the consecutive pass counter.
    assert_eq!(
        priority.pass_priority(&apnap),
        PriorityOutcome::NextPlayer(PlayerId(2))
    );
    assert_eq!(
        priority.pass_priority(&apnap),
        PriorityOutcome::NextPlayer(PlayerId(3))
    );
    priority.record_action();
    assert_eq!(priority.consecutive_passes(), 0);

    // Now all four players (P3, P4, P1, P2) must pass in sequence to resolve/advance.
    assert_eq!(
        priority.pass_priority(&apnap),
        PriorityOutcome::NextPlayer(PlayerId(4))
    );
    assert_eq!(
        priority.pass_priority(&apnap),
        PriorityOutcome::NextPlayer(PlayerId(1))
    );
    assert_eq!(
        priority.pass_priority(&apnap),
        PriorityOutcome::NextPlayer(PlayerId(2))
    );
    assert_eq!(
        priority.pass_priority(&apnap),
        PriorityOutcome::ResolveTopOrAdvanceStep
    );
    assert_eq!(priority.holder(), None);

    // Eliminated players are skipped cleanly in APNAP and turn advancement.
    order.mark_eliminated(PlayerId(2));
    assert_eq!(order.advance_turn(), Some(PlayerId(3)));
    assert_eq!(order.turn_number(), 2);
    assert_eq!(
        order.apnap_order(),
        vec![PlayerId(3), PlayerId(4), PlayerId(1)]
    );
}

#[test]
fn exact_cr_500_to_514_full_turn_cycle() {
    let expected = [
        Phase::Beginning(BeginningStep::Untap),
        Phase::Beginning(BeginningStep::Upkeep),
        Phase::Beginning(BeginningStep::Draw),
        Phase::PrecombatMain,
        Phase::Combat(CombatStep::BeginningOfCombat),
        Phase::Combat(CombatStep::DeclareAttackers),
        Phase::Combat(CombatStep::DeclareBlockers),
        Phase::Combat(CombatStep::CombatDamage),
        Phase::Combat(CombatStep::EndOfCombat),
        Phase::PostcombatMain,
        Phase::Ending(EndingStep::End),
        Phase::Ending(EndingStep::Cleanup),
    ];

    let mut visited = Vec::with_capacity(12);
    let mut current = Phase::Beginning(BeginningStep::Untap);

    for idx in 0..12 {
        visited.push(current);
        let (next, new_turn) = current.next_step();
        if idx < 11 {
            assert!(!new_turn, "turn must not roll over at index {idx}");
        } else {
            assert!(new_turn, "cleanup must roll over to a new turn");
            assert_eq!(next, Phase::Beginning(BeginningStep::Untap));
        }
        current = next;
    }

    assert_eq!(visited.len(), 12);
    assert_eq!(visited.iter().copied().collect::<BTreeSet<_>>().len(), 12);
    assert_eq!(visited, expected);
    assert!(!Phase::Beginning(BeginningStep::Untap).grants_normal_priority());
    assert!(!Phase::Ending(EndingStep::Cleanup).grants_normal_priority());
    assert!(Phase::PrecombatMain.grants_normal_priority());
}

#[test]
fn commander_tax_escalates_by_two_per_cast() {
    let mut tracker = CommanderTracker::new();
    let commander_id = ObjectId(42);

    assert_eq!(tracker.commander_tax(commander_id), 0);
    assert_eq!(tracker.record_cast_from_command_zone(commander_id), 2);
    assert_eq!(tracker.commander_tax(commander_id), 2);
    assert_eq!(tracker.record_cast_from_command_zone(commander_id), 4);
    assert_eq!(tracker.commander_tax(commander_id), 4);
    assert_eq!(tracker.record_cast_from_command_zone(commander_id), 6);
    assert_eq!(tracker.commander_tax(commander_id), 6);
}

#[test]
fn lethal_commander_combat_damage_sba_triggers_at_twenty_one() {
    let players = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mut state = GameState::new_game(FormatRules::Commander, players).expect("valid game");
    let target = PlayerId(2);
    let commander = ObjectId(101);

    let _ = state
        .commander_tracker
        .record_commander_combat_damage(target, commander, 20);
    assert!(state.check_state_based_actions().is_empty());
    assert_eq!(
        state.commander_tracker.lethal_commander_damage(target),
        None
    );

    let _ = state
        .commander_tracker
        .record_commander_combat_damage(target, commander, 1);
    assert_eq!(
        state.commander_tracker.lethal_commander_damage(target),
        Some((commander, 21))
    );

    let actions = state.check_state_based_actions();
    assert_eq!(
        actions,
        vec![SbaAction::PlayerLoses {
            player: target,
            reason: LossReason::LethalCommanderDamage(commander),
        }]
    );

    state.apply_sba(&actions);
    assert_eq!(
        state.players[&target].status,
        PlayerStatus::Lost(LossReason::LethalCommanderDamage(commander))
    );
    assert!(state.turn_order.is_eliminated(target));
}

#[test]
fn commander_deck_validator_enforces_rules_and_basic_land_exception() {
    let valid = make_valid_azorius_deck();
    assert_eq!(validate_commander_deck(&valid), Ok(()));

    // Valid partner pair summing to 100 cards across Boros identity.
    let mut partner_deck = CommanderDeckSpec {
        commanders: vec![
            commander_card(
                "cmd-w",
                "Partner of Dawn",
                ColorIdentity::from_color(Color::White),
                CommanderLegality::Partner,
            ),
            commander_card(
                "cmd-r",
                "Partner of Ember",
                ColorIdentity::from_color(Color::Red),
                CommanderLegality::Partner,
            ),
        ],
        main_deck: (0..98)
            .map(|i| {
                if i < 49 {
                    basic_land("basic-mountain", "Mountain", Color::Red)
                } else {
                    spell_card(
                        &format!("rw-{i:02}"),
                        &format!("Boros Card #{i}"),
                        ColorIdentity::from_color(Color::White),
                    )
                }
            })
            .collect(),
    };
    assert_eq!(validate_commander_deck(&partner_deck), Ok(()));

    // Incompatible partner pair.
    partner_deck.commanders[1].commander_legality = CommanderLegality::Single;
    assert_eq!(
        validate_commander_deck(&partner_deck),
        Err(DeckValidationError::IncompatibleCommanders)
    );

    // Wrong card count (99 total).
    let mut wrong_size = make_valid_azorius_deck();
    let _ = wrong_size.main_deck.pop();
    assert_eq!(
        validate_commander_deck(&wrong_size),
        Err(DeckValidationError::InvalidDeckSize {
            expected: 100,
            actual: 99,
        })
    );

    // Duplicate non-basic card violates singleton rule.
    let mut dup = make_valid_azorius_deck();
    dup.main_deck[1] = dup.main_deck[0].clone();
    assert!(matches!(
        validate_commander_deck(&dup),
        Err(DeckValidationError::DuplicateCard { count: 2, .. })
    ));

    // Out-of-identity card rejected.
    let mut off_color = make_valid_azorius_deck();
    off_color.main_deck[0] = spell_card(
        "illegal-green",
        "Verdant Intruder",
        ColorIdentity::from_color(Color::Green),
    );
    assert!(matches!(
        validate_commander_deck(&off_color),
        Err(DeckValidationError::ColorIdentityViolation { .. })
    ));

    // Non-eligible commander rejected.
    let mut bad_cmd = make_valid_azorius_deck();
    bad_cmd.commanders[0].is_legendary = false;
    bad_cmd.commanders[0].can_be_commander = false;
    assert!(matches!(
        validate_commander_deck(&bad_cmd),
        Err(DeckValidationError::IneligibleCommander { .. })
    ));
}

#[test]
fn stack_orders_items_lifo() {
    let mut stack = Stack::new();
    assert!(stack.is_empty());

    let spell = StackItem {
        id: ObjectId(1),
        kind: StackItemKind::Spell {
            object_id: ObjectId(1),
            controller: PlayerId(1),
            card_def_id: CardDefId::new("counter-spell"),
        },
    };
    let activated = StackItem {
        id: ObjectId(2),
        kind: StackItemKind::ActivatedAbility {
            source: ObjectId(10),
            controller: PlayerId(2),
            ability_id: AbilityId(7),
        },
    };
    let triggered = StackItem {
        id: ObjectId(3),
        kind: StackItemKind::TriggeredAbility {
            source: ObjectId(11),
            controller: PlayerId(3),
            ability_id: AbilityId(9),
        },
    };

    stack.push(spell);
    stack.push(activated);
    stack.push(triggered);

    assert_eq!(stack.len(), 3);
    assert_eq!(
        stack
            .iter_top_down()
            .map(|item| item.id)
            .collect::<Vec<_>>(),
        vec![ObjectId(3), ObjectId(2), ObjectId(1)]
    );
    assert_eq!(stack.peek().map(|item| item.id), Some(ObjectId(3)));
    assert_eq!(stack.pop().map(|item| item.controller()), Some(PlayerId(3)));
    assert_eq!(stack.pop().map(|item| item.id), Some(ObjectId(2)));
    assert_eq!(stack.pop().map(|item| item.id), Some(ObjectId(1)));
    assert_eq!(stack.pop(), None);
}

#[test]
fn mana_pool_spending_is_atomic_and_typed() {
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colored(Color::Blue), 2);
    pool.add(ManaUnit::Colored(Color::White), 1);
    pool.add(ManaUnit::Colorless, 2);

    let cost = ManaCost::new(vec![
        ManaSymbol::Generic(2),
        ManaSymbol::Colored(Color::Blue),
        ManaSymbol::Hybrid(Color::White, Color::Black),
        ManaSymbol::Colorless,
    ]);
    assert_eq!(cost.mana_value(), 5);
    assert_eq!(pool.spend_cost(&cost), Ok(()));
    assert!(pool.is_empty());

    // Insufficient colored mana leaves pool unchanged and returns typed error.
    let mut partial = ManaPool::new();
    partial.add(ManaUnit::Colored(Color::Red), 1);
    partial.add(ManaUnit::Colorless, 4);
    let spell_cost = ManaCost::new(vec![
        ManaSymbol::Generic(1),
        ManaSymbol::Colored(Color::Red),
        ManaSymbol::Colored(Color::Red),
    ]);
    assert_eq!(
        partial.spend_cost(&spell_cost),
        Err(ManaError::InsufficientColored {
            color: Color::Red,
            required: 2,
            available: 1,
        })
    );
    assert_eq!(partial.total(), 5);

    // Hybrid + generic backtracking avoids greedy failure.
    let mut hybrid_pool = ManaPool::new();
    hybrid_pool.add(ManaUnit::Colored(Color::White), 1);
    hybrid_pool.add(ManaUnit::Colored(Color::Blue), 1);
    let hybrid_cost = ManaCost::new(vec![
        ManaSymbol::Hybrid(Color::White, Color::Blue),
        ManaSymbol::Hybrid(Color::White, Color::Black),
    ]);
    assert_eq!(hybrid_pool.spend_cost(&hybrid_cost), Ok(()));
    assert!(hybrid_pool.is_empty());

    // Step-end emptying clears remaining mana.
    let mut lingering = ManaPool::new();
    lingering.add(ManaUnit::Colored(Color::Green), 3);
    lingering.empty_on_step_end();
    assert!(lingering.is_empty());
}

#[test]
fn deterministic_snapshot_round_trip_preserves_state_and_sba() {
    let players = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mut state = GameState::new_game(FormatRules::Commander, players).expect("valid game");

    assert_eq!(state.format.starting_life(), 40);
    assert_eq!(FormatRules::Standard.starting_life(), 20);
    assert_eq!(FormatRules::HsrStoryDuel.starting_life(), 40);
    assert!(!FormatRules::Standard.uses_commander_rules());
    assert!(FormatRules::HsrStoryDuel.uses_commander_rules());

    let mut battlefield = ZoneContents::new(ZoneId(1), ZoneKind::Battlefield, None);
    battlefield.push_top(ObjectId(50));
    battlefield.push_top(ObjectId(51));
    let _ = state.zones.insert(ZoneId(1), battlefield);

    let _ = state.permanents.insert(
        ObjectId(50),
        PermanentState {
            object_id: ObjectId(50),
            card_def_id: CardDefId::new("withered-bear"),
            controller: PlayerId(1),
            owner: PlayerId(1),
            tapped_state: TapState::Tapped,
            counters: BTreeMap::from([(CounterKind::MinusOneMinusOne, 2)]),
            power: 2,
            toughness: 2,
            marked_damage: 0,
            is_creature: true,
        },
    );
    let _ = state.permanents.insert(
        ObjectId(51),
        PermanentState {
            object_id: ObjectId(51),
            card_def_id: CardDefId::new("scarred-knight"),
            controller: PlayerId(2),
            owner: PlayerId(2),
            tapped_state: TapState::Untapped,
            counters: BTreeMap::new(),
            power: 3,
            toughness: 3,
            marked_damage: 3,
            is_creature: true,
        },
    );

    if let Some(p3) = state.players.get_mut(&PlayerId(3)) {
        p3.library_draw_state = LibraryDrawState::DrewFromEmpty;
    }
    let _ = state
        .commander_tracker
        .record_cast_from_command_zone(ObjectId(90));
    let _ = state
        .commander_tracker
        .record_commander_combat_damage(PlayerId(4), ObjectId(90), 21);

    let json_a = state.to_snapshot_json().expect("serialize a");
    let restored = GameState::from_snapshot_json(&json_a).expect("deserialize");
    let json_b = restored.to_snapshot_json().expect("serialize b");

    assert_eq!(json_a, json_b);
    assert_eq!(state, restored);

    let expected_sba = vec![
        SbaAction::PlayerLoses {
            player: PlayerId(3),
            reason: LossReason::EmptyLibraryDraw,
        },
        SbaAction::PlayerLoses {
            player: PlayerId(4),
            reason: LossReason::LethalCommanderDamage(ObjectId(90)),
        },
        SbaAction::DestroyPermanent {
            object_id: ObjectId(50),
            reason: DestroyReason::ZeroOrLessToughness,
        },
        SbaAction::DestroyPermanent {
            object_id: ObjectId(51),
            reason: DestroyReason::LethalDamage,
        },
    ];
    assert_eq!(state.check_state_based_actions(), expected_sba);
    assert_eq!(restored.check_state_based_actions(), expected_sba);

    let mut applied = restored;
    applied.apply_sba(&expected_sba);
    assert!(applied.permanents.is_empty());
    assert!(applied.zones[&ZoneId(1)].is_empty());
    assert!(applied.turn_order.is_eliminated(PlayerId(3)));
    assert!(applied.turn_order.is_eliminated(PlayerId(4)));
}

#[test]
fn cr_704_5f_5g_non_creature_sba_guard_and_graveyard_routing() {
    let players = vec![PlayerId(1), PlayerId(2)];
    let mut state = GameState::new_game(FormatRules::Commander, players).expect("valid game");

    let mut battlefield = ZoneContents::new(ZoneId(1), ZoneKind::Battlefield, None);
    let p1_gy = ZoneContents::new(ZoneId(2), ZoneKind::Graveyard, Some(PlayerId(1)));
    let p2_gy = ZoneContents::new(ZoneId(3), ZoneKind::Graveyard, Some(PlayerId(2)));
    battlefield.push_top(ObjectId(10));
    battlefield.push_top(ObjectId(20));
    battlefield.push_top(ObjectId(30));
    let _ = state.zones.insert(ZoneId(1), battlefield);
    let _ = state.zones.insert(ZoneId(2), p1_gy);
    let _ = state.zones.insert(ZoneId(3), p2_gy);

    // Non-creature permanent (e.g. land) with 0/0 stats and marked damage survives SBAs.
    let _ = state.permanents.insert(
        ObjectId(10),
        PermanentState {
            object_id: ObjectId(10),
            card_def_id: CardDefId::new("plains"),
            controller: PlayerId(1),
            owner: PlayerId(1),
            tapped_state: TapState::Untapped,
            counters: BTreeMap::new(),
            power: 0,
            toughness: 0,
            marked_damage: 5,
            is_creature: false,
        },
    );
    // Creature owned by P1 (controlled by P2) with 0 toughness -> routed to P1's graveyard.
    let _ = state.permanents.insert(
        ObjectId(20),
        PermanentState {
            object_id: ObjectId(20),
            card_def_id: CardDefId::new("shrunk-bear"),
            controller: PlayerId(2),
            owner: PlayerId(1),
            tapped_state: TapState::Untapped,
            counters: BTreeMap::from([(CounterKind::MinusOneMinusOne, 2)]),
            power: 2,
            toughness: 2,
            marked_damage: 0,
            is_creature: true,
        },
    );
    // Creature owned by P2 with lethal damage -> routed to P2's graveyard.
    let _ = state.permanents.insert(
        ObjectId(30),
        PermanentState {
            object_id: ObjectId(30),
            card_def_id: CardDefId::new("damaged-knight"),
            controller: PlayerId(2),
            owner: PlayerId(2),
            tapped_state: TapState::Untapped,
            counters: BTreeMap::new(),
            power: 3,
            toughness: 3,
            marked_damage: 3,
            is_creature: true,
        },
    );

    let sbas = state.check_state_based_actions();
    assert_eq!(
        sbas,
        vec![
            SbaAction::DestroyPermanent {
                object_id: ObjectId(20),
                reason: DestroyReason::ZeroOrLessToughness,
            },
            SbaAction::DestroyPermanent {
                object_id: ObjectId(30),
                reason: DestroyReason::LethalDamage,
            },
        ]
    );

    state.apply_sba(&sbas);
    assert!(state.permanents.contains_key(&ObjectId(10)));
    assert!(state.zones[&ZoneId(1)].contains(ObjectId(10)));
    assert!(!state.permanents.contains_key(&ObjectId(20)));
    assert!(!state.permanents.contains_key(&ObjectId(30)));
    assert!(!state.zones[&ZoneId(1)].contains(ObjectId(20)));
    assert!(!state.zones[&ZoneId(1)].contains(ObjectId(30)));
    assert!(state.zones[&ZoneId(2)].contains(ObjectId(20)));
    assert!(state.zones[&ZoneId(3)].contains(ObjectId(30)));

    // Legacy snapshot JSON without `is_creature` defaults to `true`.
    let legacy_json = serde_json::json!({
        "object_id": 99,
        "card_def_id": "legacy-creature",
        "controller": 1,
        "owner": 1,
        "tapped_state": "untapped",
        "counters": {},
        "power": 2,
        "toughness": 2,
        "marked_damage": 0
    });
    let legacy: PermanentState =
        serde_json::from_value(legacy_json).expect("legacy permanent deserializes");
    assert!(legacy.is_creature);
}

#[test]
fn stack_remove_where_and_remove_by_player_preserve_lifo_order() {
    let mut stack = Stack::new();
    for (id, ctrl) in [(1, 1), (2, 2), (3, 3), (4, 2), (5, 1)] {
        stack.push(StackItem {
            id: ObjectId(id),
            kind: StackItemKind::ActivatedAbility {
                source: ObjectId(100 + id),
                controller: PlayerId(ctrl),
                ability_id: AbilityId(id),
            },
        });
    }

    let removed_p2 = stack.remove_by_player(PlayerId(2));
    assert_eq!(
        removed_p2.iter().map(|i| i.id).collect::<Vec<_>>(),
        vec![ObjectId(2), ObjectId(4)]
    );
    assert_eq!(
        stack.iter_top_down().map(|i| i.id).collect::<Vec<_>>(),
        vec![ObjectId(5), ObjectId(3), ObjectId(1)]
    );

    let removed_odd = stack.remove_where(|item| item.id == ObjectId(3));
    assert_eq!(removed_odd.len(), 1);
    assert_eq!(removed_odd[0].id, ObjectId(3));
    assert_eq!(
        stack.iter_top_down().map(|i| i.id).collect::<Vec<_>>(),
        vec![ObjectId(5), ObjectId(1)]
    );
}
