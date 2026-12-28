#![forbid(unsafe_code)]
//! E2E parity tests verifying CR 405 stack-object queries against `ef-mtg-rules`
//! and CR 700.2 modal spell casting (`Choose one`, `Choose two`, `Choose one or more`,
//! `Entwine`, and `Escalate`) on `CommanderRulesBridge`.

use ef_commander_rules_bridge::{
    CastSpellSpec, CommanderRulesBridge, CostModifier, ManaCost, QueuedTrigger, StackEffect,
    StackEntry, StackEntryKind,
};
use ef_mtg_rules::actions::{
    AbilityEffectKind, ModalChoiceError, ModalSpellSpec, SpellModeDef, TargetRequirement,
};
use ef_mtg_rules::mana::{
    Color, ManaCost as RulesManaCost, ManaSpendFilter, ManaSymbol as RulesManaSymbol, ManaUnit,
};
use ef_mtg_rules::stack::{Stack as RulesStack, StackItem, StackItemKind};
use ef_mtg_rules::{AbilityId, CardDefId, PlayerId};

fn four_player_bridge() -> CommanderRulesBridge {
    CommanderRulesBridge::new(vec![
        (PlayerId(1), "Seat 1".to_owned()),
        (PlayerId(2), "Seat 2".to_owned()),
        (PlayerId(3), "Seat 3".to_owned()),
        (PlayerId(4), "Seat 4".to_owned()),
    ])
    .expect("4-player bridge initializes cleanly")
}

#[test]
fn cr405_bridge_stack_queries_match_rules_stack_lifo_and_controller_parity() {
    let mut bridge = four_player_bridge();
    let mut rules_stack = RulesStack::new();
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);

    // Push two spells with the same CardDefId under different controllers + one ability.
    let s1 = bridge.alloc_object_id();
    let s2 = bridge.alloc_object_id();
    let s3 = bridge.alloc_object_id();

    let _ = bridge.stack.push(StackEntry {
        id: s1,
        controller: p1,
        kind: StackEntryKind::Spell {
            card_def_id: CardDefId::new("Lightning Bolt"),
            is_commander: false,
            owner: p1,
        },
        targets: Vec::new(),
        effect: StackEffect::DealDamage { amount: 3 },
    });
    rules_stack.push(StackItem {
        id: s1,
        kind: StackItemKind::Spell {
            object_id: s1,
            controller: p1,
            card_def_id: CardDefId::new("Lightning Bolt"),
        },
    });

    let _ = bridge.stack.push(StackEntry {
        id: s2,
        controller: p2,
        kind: StackEntryKind::Spell {
            card_def_id: CardDefId::new("Lightning Bolt"),
            is_commander: false,
            owner: p2,
        },
        targets: Vec::new(),
        effect: StackEffect::DealDamage { amount: 3 },
    });
    rules_stack.push(StackItem {
        id: s2,
        kind: StackItemKind::Spell {
            object_id: s2,
            controller: p2,
            card_def_id: CardDefId::new("Lightning Bolt"),
        },
    });

    let pushed_triggers = bridge.push_triggers_apnap(vec![QueuedTrigger {
        source: s3,
        controller: p3,
        ability_id: AbilityId(77),
        timing: "etb".to_owned(),
        order_hint: 0,
        targets: Vec::new(),
        effect: StackEffect::GainLife { amount: 1 },
    }]);
    let trig_id = pushed_triggers[0].id;
    rules_stack.push(StackItem {
        id: trig_id,
        kind: StackItemKind::TriggeredAbility {
            source: s3,
            controller: p3,
            ability_id: AbilityId(77),
        },
    });

    // Top-down duplicate match returns Seat 2's newer Lightning Bolt on both stacks.
    assert_eq!(
        bridge.stack.assert_stack_entry_exists("  lightning bolt "),
        Ok(s2)
    );
    let bolt_check = rules_stack.assert_stack_object_exists("  lightning bolt ", None);
    assert!(bolt_check.found);
    assert_eq!(bolt_check.matched_item_id, Some(s2));
    assert_eq!(bridge.stack.assert_stack_entry_exists("77"), Ok(trig_id));
    let trig_check = rules_stack.assert_stack_object_exists("77", None);
    assert!(trig_check.found);
    assert_eq!(trig_check.matched_item_id, Some(trig_id));

    // Controller counts match identically across both engines.
    for player in [p1, p2, p3, PlayerId(4)] {
        assert_eq!(
            bridge.stack.count_entries_for_controller(player),
            rules_stack.count_stack_objects_for_controller(player)
        );
    }

    // Mismatch diagnostics list stack entries top-down.
    let err = bridge
        .stack
        .assert_stack_entry_exists("Counterspell")
        .expect_err("missing spell must fail");
    assert!(err.contains("Counterspell"));
    assert!(err.contains("77"));
    assert!(err.contains("Lightning Bolt"));

    // Cast spell via bridge and verify removal by player (CR 800.4a).
    if let Some(player) = bridge.players.get_mut(&p1) {
        player.mana_pool.add(ManaUnit::Colored(Color::Red), 1);
    }
    let cast_id = bridge
        .cast_spell(CastSpellSpec {
            caster: p1,
            card_def_id: CardDefId::new("Shock"),
            object_id: None,
            from_command_zone: false,
            mana_cost: ManaCost::parse("{R}").expect("valid {R}"),
            x_value: 0,
            modifiers: Vec::<CostModifier>::new(),
            targets: Vec::new(),
            effect: StackEffect::DealDamage { amount: 2 },
        })
        .expect("shock cast succeeds")
        .0;
    assert_eq!(bridge.stack.assert_stack_entry_exists("shock"), Ok(cast_id));
    let removed = bridge.stack.remove_by_player(p1);
    assert_eq!(removed.len(), 2);
    assert_eq!(bridge.stack.count_entries_for_controller(p1), 0);
    assert!(bridge.stack.assert_stack_entry_exists("shock").is_err());
}

#[test]
fn cr700_modal_choose_two_one_or_more_entwine_and_escalate_parity() {
    let mut bridge = four_player_bridge();
    let p1 = PlayerId(1);
    if let Some(player) = bridge.players.get_mut(&p1) {
        player.mana_pool.add(ManaUnit::Colored(Color::White), 2);
        player.mana_pool.add(ManaUnit::Colorless, 4);
    }

    let modes = vec![
        SpellModeDef {
            index: 0,
            label: "Gain 3 life".to_owned(),
            target_requirement: TargetRequirement::None,
            effect: AbilityEffectKind::GainLife(3),
        },
        SpellModeDef {
            index: 1,
            label: "Draw a card".to_owned(),
            target_requirement: TargetRequirement::None,
            effect: AbilityEffectKind::DrawCards(1),
        },
        SpellModeDef {
            index: 2,
            label: "Deal 2 damage".to_owned(),
            target_requirement: TargetRequirement::AnyPlayer,
            effect: AbilityEffectKind::DealDamage(2),
        },
    ];

    // Choose two: rejects 1 mode and duplicate mode; accepts 2 distinct in canonical order.
    let choose_two = ModalSpellSpec {
        min_modes: 2,
        max_modes: 2,
        allow_duplicate_modes: false,
        entwine_extra_cost: None,
        escalate_per_extra_mode: None,
        modes: modes.clone(),
    };
    assert!(matches!(
        bridge.validate_modal_spell_for_player(
            p1,
            &choose_two,
            vec![0],
            false,
            0,
            ManaSpendFilter::Strict,
        ),
        Err(ModalChoiceError::TooFewModes { .. })
    ));
    assert_eq!(
        bridge.validate_modal_spell_for_player(
            p1,
            &choose_two,
            vec![1, 1],
            false,
            0,
            ManaSpendFilter::Strict,
        ),
        Err(ModalChoiceError::DuplicateMode { mode_index: 1 })
    );
    let exec_two = bridge
        .validate_modal_spell_for_player(
            p1,
            &choose_two,
            vec![2, 0],
            false,
            0,
            ManaSpendFilter::Strict,
        )
        .expect("choose two succeeds");
    assert_eq!(
        exec_two
            .selected_modes
            .iter()
            .map(|m| m.index)
            .collect::<Vec<_>>(),
        vec![0, 2]
    );

    // Entwine {2}: selects all modes atomically and deducts {2}.
    let entwine_spec = ModalSpellSpec {
        min_modes: 1,
        max_modes: 1,
        allow_duplicate_modes: false,
        entwine_extra_cost: Some(RulesManaCost::new(vec![RulesManaSymbol::Generic(2)])),
        escalate_per_extra_mode: None,
        modes: modes[..2].to_vec(),
    };
    let before_total = bridge.players[&p1].mana_pool.total();
    let exec_entwine = bridge
        .validate_modal_spell_for_player(
            p1,
            &entwine_spec,
            vec![1, 0],
            true,
            0,
            ManaSpendFilter::Strict,
        )
        .expect("entwine succeeds");
    assert_eq!(exec_entwine.selected_modes.len(), 2);
    assert_eq!(bridge.players[&p1].mana_pool.total(), before_total - 2);

    // Escalate {1}: choosing 3 modes requires 2 extra payments ({2}).
    let escalate_spec = ModalSpellSpec {
        min_modes: 1,
        max_modes: 1,
        allow_duplicate_modes: false,
        entwine_extra_cost: None,
        escalate_per_extra_mode: Some(RulesManaCost::new(vec![RulesManaSymbol::Generic(1)])),
        modes,
    };
    let exec_esc = bridge
        .validate_modal_spell_for_player(
            p1,
            &escalate_spec,
            vec![2, 0, 1],
            false,
            2,
            ManaSpendFilter::Strict,
        )
        .expect("escalate with 2 extra payments succeeds");
    assert_eq!(exec_esc.selected_modes.len(), 3);
    assert_eq!(bridge.players[&p1].mana_pool.total(), before_total - 4);
}
