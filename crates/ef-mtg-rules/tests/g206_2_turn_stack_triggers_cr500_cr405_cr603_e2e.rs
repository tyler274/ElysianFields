//! Wave G206.2 clean-room CR 500-505 / 405 / 603 Turn, Stack & Triggers audit suite.
//!
//! Exercises 32 deterministic scenarios across 3 clusters:
//! 1. CR 500-505 / 514 / 117 / 718: 12-phase cycle, Untap/Cleanup no-normal-priority flags,
//!    TurnOrder validation/elimination/APNAP, PriorityState pass/reset/single-player,
//!    ExtraTurnQueue LIFO + cap + elimination, and TurnControlStack nested overrides.
//! 2. CR 405: Stack LIFO push/pop, AsThoughCastMetadata preservation/cleanup,
//!    `resolve_nonpermanent_zone`, `remove_where`/`remove_by_player` LIFO preservation,
//!    case-insensitive lookup, controller counts, and `assert_stack_object_exists` diagnostics.
//! 3. CR 603 / 614 / 615 / 903.9: APNAP push/resolve ordering, eliminated active-player seat,
//!    same-controller `order_hint` tie-breaking, `push_triggers_apnap` unique IDs,
//!    intervening-if create & resolution fizzle (CR 603.4), TurnWatchers (Morbid/Raid/Storm/life),
//!    CR 903.9a/b Commander redirects, and the CR 615.1 zero-amount `PreventDamage` skip fix.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_mtg_rules::combat::CommanderStatus;
use ef_mtg_rules::ids::{AbilityId, CardDefId, ObjectId, PlayerId};
use ef_mtg_rules::stack::{
    AsThoughCastMetadata, SpellResolutionDestination, Stack, StackItem, StackItemKind,
    resolve_nonpermanent_zone,
};
use ef_mtg_rules::state::{FormatRules, GameState, PermanentState, TapState};
use ef_mtg_rules::triggers::{
    InterveningIfCondition, InterveningIfResolution, PendingTrigger, ReplacementEffect,
    ReplacementEvent, ReplacementKind, ReplacementOutcome, ReplacementState, TriggerTiming,
    TurnWatchers, apply_commander_hand_or_library_replacement, apply_replacement,
    evaluate_intervening_if, filter_pending_triggers_with_intervening_if, push_triggers_apnap,
    queue_triggers_apnap, resolve_triggered_with_intervening_if, should_trigger_on_event,
};
use ef_mtg_rules::turn::{
    BeginningStep, EndingStep, ExtraTurnQueue, MAX_EXTRA_TURNS, MAX_TURN_CONTROLLERS, Phase,
    PriorityOutcome, PriorityState, TurnControlStack, TurnOrder, TurnOrderError,
};
use ef_mtg_rules::zones::ZoneKind;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

type ScenarioFn = fn() -> String;

fn spell_item(id: u64, ctrl: u32, name: &str) -> StackItem {
    StackItem {
        id: ObjectId(id),
        kind: StackItemKind::Spell {
            object_id: ObjectId(id),
            controller: PlayerId(ctrl),
            card_def_id: CardDefId::new(name),
        },
    }
}

fn ability_item(id: u64, src: u64, ctrl: u32, ab: u64, triggered: bool) -> StackItem {
    StackItem {
        id: ObjectId(id),
        kind: if triggered {
            StackItemKind::TriggeredAbility {
                source: ObjectId(src),
                controller: PlayerId(ctrl),
                ability_id: AbilityId(ab),
            }
        } else {
            StackItemKind::ActivatedAbility {
                source: ObjectId(src),
                controller: PlayerId(ctrl),
                ability_id: AbilityId(ab),
            }
        },
    }
}

fn trig(src: u64, ctrl: u32, ab: u64, hint: u32, timing: TriggerTiming) -> PendingTrigger {
    PendingTrigger {
        source: ObjectId(src),
        controller: PlayerId(ctrl),
        ability_id: AbilityId(ab),
        timing,
        order_hint: hint,
    }
}

// ---------------------------------------------------------------------------
// Cluster 1: CR 500-505 / 514 / 117 / 718 Turn Structure & Priority
// ---------------------------------------------------------------------------

fn ts01_phase_all_in_order_exact_12_step_wrap() -> String {
    assert_eq!(Phase::ALL_IN_ORDER.len(), 12);
    for idx in 0..12 {
        let (next, new_turn) = Phase::ALL_IN_ORDER[idx].next_step();
        let expected_next = Phase::ALL_IN_ORDER[(idx + 1) % 12];
        assert_eq!(next, expected_next);
        assert_eq!(new_turn, idx == 11);
    }
    "cr500:12_wrap".to_owned()
}

fn ts02_only_untap_and_cleanup_omit_normal_priority() -> String {
    for phase in Phase::ALL_IN_ORDER {
        let expected = !matches!(
            phase,
            Phase::Beginning(BeginningStep::Untap) | Phase::Ending(EndingStep::Cleanup)
        );
        assert_eq!(phase.grants_normal_priority(), expected);
    }
    "cr502_514:prio".to_owned()
}

fn ts03_turn_order_validation_rejects_under_two_and_duplicates() -> String {
    assert_eq!(
        TurnOrder::new(vec![PlayerId(1)]),
        Err(TurnOrderError::TooFewPlayers { count: 1 })
    );
    assert_eq!(
        TurnOrder::new(vec![PlayerId(1), PlayerId(2), PlayerId(1)]),
        Err(TurnOrderError::DuplicatePlayer {
            player: PlayerId(1)
        })
    );
    "cr103:to_err".to_owned()
}

fn ts04_turn_order_elimination_skips_in_apnap_and_advance() -> String {
    let mut to = TurnOrder::new(vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)]).unwrap();
    to.mark_eliminated(PlayerId(2));
    assert_eq!(
        to.apnap_order(),
        vec![PlayerId(1), PlayerId(3), PlayerId(4)]
    );
    assert_eq!(to.advance_turn(), Some(PlayerId(3)));
    assert_eq!(to.turn_number(), 2);
    assert_eq!(
        to.apnap_order(),
        vec![PlayerId(3), PlayerId(4), PlayerId(1)]
    );
    to.mark_eliminated(PlayerId(1));
    to.mark_eliminated(PlayerId(3));
    to.mark_eliminated(PlayerId(4));
    assert_eq!(to.advance_turn(), None);
    "cr103:elim".to_owned()
}

fn ts05_priority_state_pass_reset_on_action_and_resolve() -> String {
    let apnap = [PlayerId(1), PlayerId(2), PlayerId(3)];
    let mut prio = PriorityState::new();
    prio.grant_to_active(PlayerId(1));
    assert_eq!(
        prio.pass_priority(&apnap),
        PriorityOutcome::NextPlayer(PlayerId(2))
    );
    assert_eq!(
        prio.pass_priority(&apnap),
        PriorityOutcome::NextPlayer(PlayerId(3))
    );
    prio.record_action();
    assert_eq!(prio.consecutive_passes(), 0);
    assert_eq!(
        prio.pass_priority(&apnap),
        PriorityOutcome::NextPlayer(PlayerId(1))
    );
    assert_eq!(
        prio.pass_priority(&apnap),
        PriorityOutcome::NextPlayer(PlayerId(2))
    );
    assert_eq!(
        prio.pass_priority(&apnap),
        PriorityOutcome::ResolveTopOrAdvanceStep
    );
    assert_eq!(prio.holder(), None);
    "cr117:reset".to_owned()
}

fn ts06_priority_state_empty_and_single_player_resolve_immediately() -> String {
    let mut prio = PriorityState::new();
    assert_eq!(
        prio.pass_priority(&[]),
        PriorityOutcome::ResolveTopOrAdvanceStep
    );
    prio.grant_to_active(PlayerId(7));
    assert_eq!(
        prio.pass_priority(&[PlayerId(7)]),
        PriorityOutcome::ResolveTopOrAdvanceStep
    );
    "cr117:single".to_owned()
}

fn ts07_extra_turn_queue_lifo_order_and_elimination() -> String {
    let mut q = ExtraTurnQueue::new();
    assert!(q.schedule_extra_turn(PlayerId(2)));
    assert!(q.schedule_extra_turn(PlayerId(3)));
    assert!(q.schedule_extra_turn(PlayerId(2)));
    assert_eq!(q.pending_count(), 3);
    q.remove_player(PlayerId(3));
    assert_eq!(q.next_turn_player(PlayerId(4)), PlayerId(2));
    assert_eq!(q.next_turn_player(PlayerId(4)), PlayerId(2));
    assert_eq!(q.next_turn_player(PlayerId(4)), PlayerId(4));
    "cr500_7:lifo".to_owned()
}

fn ts08_extra_turn_queue_enforces_cap_and_clear() -> String {
    let mut q = ExtraTurnQueue::new();
    for _ in 0..MAX_EXTRA_TURNS {
        assert!(q.schedule_extra_turn(PlayerId(1)));
    }
    assert!(!q.schedule_extra_turn(PlayerId(1)));
    q.clear();
    assert_eq!(q.pending_count(), 0);
    "cr500_7:cap".to_owned()
}

fn ts09_turn_control_stack_nested_latest_wins_and_cleanup() -> String {
    let mut tc = TurnControlStack::new();
    assert_eq!(tc.effective_controller(PlayerId(1)), PlayerId(1));
    assert!(tc.push_turn_controller(PlayerId(1), PlayerId(2)));
    assert!(tc.push_turn_controller(PlayerId(1), PlayerId(3)));
    assert!(tc.push_turn_controller(PlayerId(2), PlayerId(4)));
    assert_eq!(tc.effective_controller(PlayerId(1)), PlayerId(3));
    tc.remove_player(PlayerId(3));
    assert_eq!(tc.effective_controller(PlayerId(1)), PlayerId(2));
    tc.end_turn_cleanup(PlayerId(1));
    assert_eq!(tc.effective_controller(PlayerId(1)), PlayerId(1));
    assert_eq!(tc.effective_controller(PlayerId(2)), PlayerId(4));
    "cr718:nested".to_owned()
}

fn ts10_turn_control_stack_enforces_cap() -> String {
    let mut tc = TurnControlStack::new();
    for _ in 0..MAX_TURN_CONTROLLERS {
        assert!(tc.push_turn_controller(PlayerId(1), PlayerId(2)));
    }
    assert!(!tc.push_turn_controller(PlayerId(1), PlayerId(3)));
    assert_eq!(tc.len(), MAX_TURN_CONTROLLERS);
    assert!(!tc.is_empty());
    "cr718:cap".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 2: CR 405 Stack LIFO, Metadata, Filtering & Diagnostics
// ---------------------------------------------------------------------------

fn ts11_stack_lifo_push_peek_pop_order() -> String {
    let mut st = Stack::new();
    assert!(st.is_empty());
    st.push(spell_item(1, 1, "Bolt"));
    st.push(spell_item(2, 2, "Counterspell"));
    st.push(ability_item(3, 9, 3, 7, true));
    assert_eq!(st.len(), 3);
    assert_eq!(st.peek().unwrap().id, ObjectId(3));
    let order: Vec<ObjectId> = st.iter_top_down().map(|i| i.id).collect();
    assert_eq!(order, vec![ObjectId(3), ObjectId(2), ObjectId(1)]);
    assert_eq!(st.pop().unwrap().id, ObjectId(3));
    assert_eq!(st.pop().unwrap().id, ObjectId(2));
    assert_eq!(st.pop().unwrap().id, ObjectId(1));
    assert!(st.is_empty());
    "cr405:lifo".to_owned()
}

fn ts12_stack_metadata_exile_flag_and_pop_cleanup() -> String {
    let mut st = Stack::new();
    let meta = AsThoughCastMetadata {
        source_zone: Some(ZoneKind::Graveyard),
        exile_instead_of_graveyard: true,
        used_flash_override: true,
        used_any_color_mana: false,
    };
    assert_eq!(
        meta.resolution_destination(),
        SpellResolutionDestination::ExileInsteadOfGraveyard
    );
    st.push_with_metadata(spell_item(10, 1, "Faithless"), meta);
    assert!(st.exile_instead_of_graveyard(ObjectId(10)));
    assert_eq!(
        resolve_nonpermanent_zone(st.exile_instead_of_graveyard(ObjectId(10))),
        ZoneKind::Exile
    );
    let (item, popped_meta) = st.pop_with_metadata().unwrap();
    assert_eq!(item.id, ObjectId(10));
    assert_eq!(popped_meta, Some(meta));
    assert!(st.item_metadata(ObjectId(10)).is_none());
    assert_eq!(resolve_nonpermanent_zone(false), ZoneKind::Graveyard);
    "cr405:meta".to_owned()
}

fn ts13_stack_set_exile_flag_mutates_or_inserts_default() -> String {
    let mut st = Stack::new();
    st.push(spell_item(5, 1, "Shock"));
    assert!(!st.exile_instead_of_graveyard(ObjectId(5)));
    st.set_exile_instead_of_graveyard(ObjectId(5), true);
    assert!(st.exile_instead_of_graveyard(ObjectId(5)));
    assert_eq!(st.item_metadata(ObjectId(5)).unwrap().source_zone, None);
    let _ = st.pop();
    assert!(!st.exile_instead_of_graveyard(ObjectId(5)));
    "cr405:set_ex".to_owned()
}

fn ts14_stack_remove_by_player_preserves_lifo_and_drops_metadata() -> String {
    let mut st = Stack::new();
    st.push_with_metadata(
        spell_item(1, 1, "A"),
        AsThoughCastMetadata {
            exile_instead_of_graveyard: true,
            ..AsThoughCastMetadata::default()
        },
    );
    st.push_with_metadata(
        spell_item(2, 2, "B"),
        AsThoughCastMetadata {
            exile_instead_of_graveyard: true,
            ..AsThoughCastMetadata::default()
        },
    );
    st.push(spell_item(3, 1, "C"));
    st.push(spell_item(4, 2, "D"));
    let removed = st.remove_by_player(PlayerId(2));
    assert_eq!(
        removed.iter().map(|i| i.id).collect::<Vec<_>>(),
        vec![ObjectId(2), ObjectId(4)]
    );
    assert!(st.item_metadata(ObjectId(2)).is_none());
    assert!(st.exile_instead_of_graveyard(ObjectId(1)));
    assert_eq!(
        st.iter_top_down().map(|i| i.id).collect::<Vec<_>>(),
        vec![ObjectId(3), ObjectId(1)]
    );
    "cr800:rm_p2".to_owned()
}

fn ts15_stack_remove_where_filters_abilities_only() -> String {
    let mut st = Stack::new();
    st.push(spell_item(1, 1, "SpellA"));
    st.push(ability_item(2, 9, 1, 55, false));
    st.push(ability_item(3, 9, 2, 56, true));
    let removed = st.remove_where(|i| !matches!(i.kind, StackItemKind::Spell { .. }));
    assert_eq!(removed.len(), 2);
    assert_eq!(st.len(), 1);
    assert_eq!(st.peek().unwrap().id, ObjectId(1));
    "cr405:rm_ab".to_owned()
}

fn ts16_stack_find_by_name_case_insensitive_top_down() -> String {
    let mut st = Stack::new();
    st.push(spell_item(1, 1, "Lightning Bolt"));
    st.push(spell_item(2, 2, "lightning bolt"));
    assert!(st.find_stack_object_by_name("   ").is_none());
    let hit = st.find_stack_object_by_name("  LIGHTNING BOLT ").unwrap();
    assert_eq!(hit.id, ObjectId(2));
    assert_eq!(hit.controller(), PlayerId(2));
    "cr405:find_ci".to_owned()
}

fn ts17_stack_count_for_controller() -> String {
    let mut st = Stack::new();
    st.push(spell_item(1, 1, "A"));
    st.push(ability_item(2, 10, 2, 1, true));
    st.push(ability_item(3, 10, 1, 2, false));
    assert_eq!(st.count_stack_objects_for_controller(PlayerId(1)), 2);
    assert_eq!(st.count_stack_objects_for_controller(PlayerId(2)), 1);
    assert_eq!(st.count_stack_objects_for_controller(PlayerId(3)), 0);
    "cr405:ctrl_cnt".to_owned()
}

fn ts18_stack_assert_object_exists_found_and_mismatch_detail() -> String {
    let mut st = Stack::new();
    st.push(spell_item(1, 1, "Opt"));
    st.push(spell_item(2, 2, "Negate"));
    let ok = st.assert_stack_object_exists("negate", Some(PlayerId(2)));
    assert!(ok.found);
    assert_eq!(ok.matched_item_id, Some(ObjectId(2)));
    assert_eq!(ok.stack_len, 2);

    let miss = st.assert_stack_object_exists("Negate", Some(PlayerId(1)));
    assert!(!miss.found);
    assert_eq!(miss.matched_item_id, None);
    assert!(miss.detail.contains("stack_top_down"));
    assert!(miss.detail.contains("Negate@p2"));
    "cr405:assert".to_owned()
}

fn ts19_stack_item_controller_all_variants() -> String {
    assert_eq!(spell_item(1, 4, "S").controller(), PlayerId(4));
    assert_eq!(ability_item(2, 9, 5, 1, false).controller(), PlayerId(5));
    assert_eq!(ability_item(3, 9, 6, 2, true).controller(), PlayerId(6));
    "cr405:ctrl_var".to_owned()
}

fn ts20_stack_ability_lookup_by_id_string() -> String {
    let mut st = Stack::new();
    st.push(ability_item(10, 99, 1, 4242, true));
    assert_eq!(
        st.find_stack_object_by_name("4242").unwrap().id,
        ObjectId(10)
    );
    assert!(st.find_stack_object_by_name("9999").is_none());
    "cr405:find_ab".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 3: CR 603 APNAP, Intervening-If, Watchers & CR 615.1 Fix
// ---------------------------------------------------------------------------

fn ts21_apnap_same_controller_order_hint_and_tie_breakers() -> String {
    let to = TurnOrder::new(vec![PlayerId(1), PlayerId(2), PlayerId(3)]).unwrap();
    let batch = vec![
        trig(20, 1, 5, 2, TriggerTiming::Dies),
        trig(10, 1, 9, 1, TriggerTiming::Dies),
        trig(10, 1, 3, 1, TriggerTiming::Dies),
        trig(30, 3, 1, 0, TriggerTiming::Dies),
    ];
    let out = queue_triggers_apnap(&to, PlayerId(1), batch);
    let ids: Vec<(PlayerId, AbilityId)> = out
        .iter()
        .map(|e| {
            let StackItemKind::TriggeredAbility {
                controller,
                ability_id,
                ..
            } = e.stack_item.kind
            else {
                panic!("expected trigger");
            };
            (controller, ability_id)
        })
        .collect();
    assert_eq!(
        ids,
        vec![
            (PlayerId(1), AbilityId(3)),
            (PlayerId(1), AbilityId(9)),
            (PlayerId(1), AbilityId(5)),
            (PlayerId(3), AbilityId(1)),
        ]
    );
    "cr603:same_ctrl".to_owned()
}

fn ts22_apnap_with_eliminated_active_player_keeps_clockwise_order() -> String {
    let mut to = TurnOrder::new(vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)]).unwrap();
    to.mark_eliminated(PlayerId(2));
    let batch = vec![
        trig(1, 1, 1, 0, TriggerTiming::EndStepStart),
        trig(2, 2, 2, 0, TriggerTiming::EndStepStart),
        trig(3, 3, 3, 0, TriggerTiming::EndStepStart),
        trig(4, 4, 4, 0, TriggerTiming::EndStepStart),
    ];
    // Active seat P2 is eliminated => clockwise remaining order P3, P4, P1.
    let out = queue_triggers_apnap(&to, PlayerId(2), batch);
    let ctrls: Vec<PlayerId> = out.iter().map(|e| e.stack_item.controller()).collect();
    assert_eq!(ctrls, vec![PlayerId(3), PlayerId(4), PlayerId(1)]);
    "cr603:elim_ap".to_owned()
}

fn ts23_push_triggers_apnap_assigns_unique_monotonic_ids() -> String {
    let to = TurnOrder::new(vec![PlayerId(1), PlayerId(2)]).unwrap();
    let mut st = Stack::new();
    let mut next_id = 500;
    let pushed = push_triggers_apnap(
        &mut st,
        &to,
        PlayerId(1),
        vec![
            trig(1, 2, 1, 0, TriggerTiming::EntersBattlefield),
            trig(1, 1, 2, 0, TriggerTiming::EntersBattlefield),
        ],
        &mut next_id,
    );
    assert_eq!(next_id, 502);
    assert_eq!(pushed[0].stack_item.id, ObjectId(500));
    assert_eq!(pushed[1].stack_item.id, ObjectId(501));
    // Top of stack is non-active player P2's trigger (resolves first).
    assert_eq!(st.peek().unwrap().controller(), PlayerId(2));
    "cr603:push_ids".to_owned()
}

fn ts24_intervening_if_fails_on_trigger_and_fizzles_on_resolution() -> String {
    let mut gs =
        GameState::new_game(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)]).unwrap();
    let _ = gs.permanents.insert(
        ObjectId(7),
        PermanentState {
            object_id: ObjectId(7),
            card_def_id: CardDefId::new("perm"),
            controller: PlayerId(1),
            owner: PlayerId(1),
            tapped_state: TapState::Untapped,
            counters: BTreeMap::new(),
            power: 2,
            toughness: 2,
            marked_damage: 0,
            is_creature: true,
        },
    );
    let watchers = TurnWatchers::new();
    let cond = InterveningIfCondition::PermanentStillOnBattlefield(ObjectId(7));
    assert!(should_trigger_on_event(&cond, &gs, &watchers));
    assert_eq!(
        resolve_triggered_with_intervening_if(&cond, &gs, &watchers),
        InterveningIfResolution::Resolve
    );
    let _ = gs.permanents.remove(&ObjectId(7));
    assert_eq!(
        resolve_triggered_with_intervening_if(&cond, &gs, &watchers),
        InterveningIfResolution::FizzledOnResolution
    );
    assert!(!should_trigger_on_event(&cond, &gs, &watchers));
    "cr603_4:fizzle".to_owned()
}

fn ts25_intervening_if_all_any_morbid_raid_life_bounds() -> String {
    let gs = GameState::new_game(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)]).unwrap();
    let mut w = TurnWatchers::new();
    w.record_creature_died();
    w.record_player_attacked(PlayerId(1));
    w.record_life_lost(PlayerId(2), 5);
    w.record_spell_cast(PlayerId(1), false);
    w.record_spell_cast(PlayerId(1), true);
    assert!(w.morbid_met());
    assert!(w.raid_met(PlayerId(1)));
    assert_eq!(w.storm_copies_for_cast(), 1);
    assert_eq!(w.spells_cast_by(PlayerId(1)), 2);
    assert_eq!(w.life_lost_by(PlayerId(2)), 5);

    let all_cond = InterveningIfCondition::All(vec![
        InterveningIfCondition::Morbid,
        InterveningIfCondition::Raid {
            player: PlayerId(1),
        },
        InterveningIfCondition::MinSpellsCastThisTurn(2),
        InterveningIfCondition::PlayerLostLifeThisTurn {
            player: PlayerId(2),
            min_amount: 5,
        },
        InterveningIfCondition::PlayerLifeAtLeast {
            player: PlayerId(1),
            min_life: 40,
        },
        InterveningIfCondition::PlayerLifeAtMost {
            player: PlayerId(2),
            max_life: 40,
        },
    ]);
    assert!(evaluate_intervening_if(&all_cond, &gs, &w));

    w.reset_for_new_turn();
    assert!(!evaluate_intervening_if(&all_cond, &gs, &w));
    let any_cond = InterveningIfCondition::Any(vec![
        InterveningIfCondition::Morbid,
        InterveningIfCondition::PlayerLifeAtLeast {
            player: PlayerId(1),
            min_life: 40,
        },
    ]);
    assert!(evaluate_intervening_if(&any_cond, &gs, &w));
    "cr603_4:comp".to_owned()
}

fn ts26_filter_pending_triggers_keeps_unconditional_and_passing() -> String {
    let gs = GameState::new_game(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)]).unwrap();
    let w = TurnWatchers::new();
    let conds = BTreeMap::from([(AbilityId(1), InterveningIfCondition::Morbid)]);
    let batch = vec![
        trig(1, 1, 1, 0, TriggerTiming::EndStepStart),
        trig(2, 1, 2, 0, TriggerTiming::EndStepStart),
    ];
    let kept = filter_pending_triggers_with_intervening_if(batch, &conds, &gs, &w);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].ability_id, AbilityId(2));
    "cr603_4:filter".to_owned()
}

fn ts27_watchers_ignore_zero_damage_and_life_loss() -> String {
    let mut w = TurnWatchers::new();
    w.record_damage_dealt(PlayerId(2), 0);
    w.record_life_lost(PlayerId(2), 0);
    assert_eq!(w.damage_dealt_to(PlayerId(2)), 0);
    assert_eq!(w.life_lost_by(PlayerId(2)), 0);
    w.record_damage_dealt(PlayerId(2), 3);
    assert_eq!(w.damage_dealt_to(PlayerId(2)), 3);
    "cr603:watch_0".to_owned()
}

fn ts28_zero_amount_prevent_damage_skips_to_next_shield_fix_cr615_1() -> String {
    let mut reps = vec![
        ReplacementEffect {
            id: 1,
            source: ObjectId(10),
            target: ObjectId(1),
            kind: ReplacementKind::PreventDamage { amount: 0 },
            state: ReplacementState::Active,
        },
        ReplacementEffect {
            id: 2,
            source: ObjectId(11),
            target: ObjectId(1),
            kind: ReplacementKind::PreventDamage { amount: 3 },
            state: ReplacementState::Active,
        },
    ];
    let out = apply_replacement(
        ReplacementEvent::Damage {
            target: ObjectId(1),
            amount: 5,
        },
        &mut reps,
    );
    assert_eq!(
        out,
        ReplacementOutcome::Replaced {
            resulting_event: ReplacementEvent::Damage {
                target: ObjectId(1),
                amount: 2,
            },
            applied_effect_id: 2,
            rule_ref: "CR 615.1".to_owned(),
        }
    );

    // Alone, a 0-point prevention effect leaves the damage event unchanged.
    let mut only_zero = vec![reps[0].clone()];
    let unchanged = apply_replacement(
        ReplacementEvent::Damage {
            target: ObjectId(1),
            amount: 5,
        },
        &mut only_zero,
    );
    assert_eq!(
        unchanged,
        ReplacementOutcome::Unchanged(ReplacementEvent::Damage {
            target: ObjectId(1),
            amount: 5,
        })
    );
    "fix:prev_0_skip".to_owned()
}

fn ts29_shield_prevent_all_once_consumes_and_skips_zero_damage() -> String {
    let mut reps = vec![ReplacementEffect {
        id: 7,
        source: ObjectId(20),
        target: ObjectId(1),
        kind: ReplacementKind::ShieldPreventAllOnce,
        state: ReplacementState::Active,
    }];
    let zero = apply_replacement(
        ReplacementEvent::Damage {
            target: ObjectId(1),
            amount: 0,
        },
        &mut reps,
    );
    assert!(matches!(zero, ReplacementOutcome::Unchanged(_)));
    assert_eq!(reps[0].state, ReplacementState::Active);

    let first = apply_replacement(
        ReplacementEvent::Damage {
            target: ObjectId(1),
            amount: 4,
        },
        &mut reps,
    );
    assert_eq!(
        first,
        ReplacementOutcome::PreventedAll {
            applied_effect_id: 7,
            rule_ref: "CR 614.1".to_owned(),
        }
    );
    assert_eq!(reps[0].state, ReplacementState::Consumed);

    let second = apply_replacement(
        ReplacementEvent::Damage {
            target: ObjectId(1),
            amount: 4,
        },
        &mut reps,
    );
    assert!(matches!(second, ReplacementOutcome::Unchanged(_)));
    "cr614:shield".to_owned()
}

fn ts30_commander_cr903_9a_replacement_reusable_across_events() -> String {
    let mut reps = vec![ReplacementEffect {
        id: 9,
        source: ObjectId(100),
        target: ObjectId(100),
        kind: ReplacementKind::CommanderDeathOrExileToCommandZone,
        state: ReplacementState::Active,
    }];
    for to in [ZoneKind::Graveyard, ZoneKind::Exile] {
        let out = apply_replacement(
            ReplacementEvent::ZoneChange {
                object_id: ObjectId(100),
                commander_status: CommanderStatus::Commander,
                from: ZoneKind::Battlefield,
                to,
            },
            &mut reps,
        );
        assert_eq!(
            out,
            ReplacementOutcome::Replaced {
                resulting_event: ReplacementEvent::ZoneChange {
                    object_id: ObjectId(100),
                    commander_status: CommanderStatus::Commander,
                    from: ZoneKind::Battlefield,
                    to: ZoneKind::Command,
                },
                applied_effect_id: 9,
                rule_ref: "CR 903.9a".to_owned(),
            }
        );
    }
    assert_eq!(reps[0].state, ReplacementState::Active);
    "cr903_9a:reuse".to_owned()
}

fn ts31_commander_cr903_9b_hand_library_opt_in_only() -> String {
    let ev = ReplacementEvent::ZoneChange {
        object_id: ObjectId(100),
        commander_status: CommanderStatus::Commander,
        from: ZoneKind::Battlefield,
        to: ZoneKind::Hand,
    };
    assert_eq!(
        apply_commander_hand_or_library_replacement(ev, false, 12),
        ReplacementOutcome::Unchanged(ev)
    );
    assert!(matches!(
        apply_commander_hand_or_library_replacement(ev, true, 12),
        ReplacementOutcome::Replaced {
            resulting_event: ReplacementEvent::ZoneChange {
                to: ZoneKind::Command,
                ..
            },
            applied_effect_id: 12,
            ..
        }
    ));
    "cr903_9b:optin".to_owned()
}

fn ts32_apnap_empty_seat_order_or_absent_controller_ignored() -> String {
    let to = TurnOrder::new(vec![PlayerId(1), PlayerId(2)]).unwrap();
    let out = queue_triggers_apnap(
        &to,
        PlayerId(1),
        vec![trig(1, 99, 1, 0, TriggerTiming::SpellCast)],
    );
    assert!(out.is_empty());
    "cr603:unknown".to_owned()
}

#[test]
fn wave_g206_2_turn_stack_triggers_cr500_cr405_cr603_parity_digest() {
    let scenarios: &[(&str, ScenarioFn)] = &[
        ("ts01", ts01_phase_all_in_order_exact_12_step_wrap),
        ("ts02", ts02_only_untap_and_cleanup_omit_normal_priority),
        (
            "ts03",
            ts03_turn_order_validation_rejects_under_two_and_duplicates,
        ),
        (
            "ts04",
            ts04_turn_order_elimination_skips_in_apnap_and_advance,
        ),
        ("ts05", ts05_priority_state_pass_reset_on_action_and_resolve),
        (
            "ts06",
            ts06_priority_state_empty_and_single_player_resolve_immediately,
        ),
        ("ts07", ts07_extra_turn_queue_lifo_order_and_elimination),
        ("ts08", ts08_extra_turn_queue_enforces_cap_and_clear),
        (
            "ts09",
            ts09_turn_control_stack_nested_latest_wins_and_cleanup,
        ),
        ("ts10", ts10_turn_control_stack_enforces_cap),
        ("ts11", ts11_stack_lifo_push_peek_pop_order),
        ("ts12", ts12_stack_metadata_exile_flag_and_pop_cleanup),
        ("ts13", ts13_stack_set_exile_flag_mutates_or_inserts_default),
        (
            "ts14",
            ts14_stack_remove_by_player_preserves_lifo_and_drops_metadata,
        ),
        ("ts15", ts15_stack_remove_where_filters_abilities_only),
        ("ts16", ts16_stack_find_by_name_case_insensitive_top_down),
        ("ts17", ts17_stack_count_for_controller),
        (
            "ts18",
            ts18_stack_assert_object_exists_found_and_mismatch_detail,
        ),
        ("ts19", ts19_stack_item_controller_all_variants),
        ("ts20", ts20_stack_ability_lookup_by_id_string),
        (
            "ts21",
            ts21_apnap_same_controller_order_hint_and_tie_breakers,
        ),
        (
            "ts22",
            ts22_apnap_with_eliminated_active_player_keeps_clockwise_order,
        ),
        (
            "ts23",
            ts23_push_triggers_apnap_assigns_unique_monotonic_ids,
        ),
        (
            "ts24",
            ts24_intervening_if_fails_on_trigger_and_fizzles_on_resolution,
        ),
        ("ts25", ts25_intervening_if_all_any_morbid_raid_life_bounds),
        (
            "ts26",
            ts26_filter_pending_triggers_keeps_unconditional_and_passing,
        ),
        ("ts27", ts27_watchers_ignore_zero_damage_and_life_loss),
        (
            "ts28",
            ts28_zero_amount_prevent_damage_skips_to_next_shield_fix_cr615_1,
        ),
        (
            "ts29",
            ts29_shield_prevent_all_once_consumes_and_skips_zero_damage,
        ),
        (
            "ts30",
            ts30_commander_cr903_9a_replacement_reusable_across_events,
        ),
        ("ts31", ts31_commander_cr903_9b_hand_library_opt_in_only),
        (
            "ts32",
            ts32_apnap_empty_seat_order_or_absent_controller_ignored,
        ),
    ];

    let fold = |hash: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *hash ^= u64::from(b);
            *hash = hash.wrapping_mul(FNV_PRIME);
        }
    };

    let mut digest = FNV_OFFSET;
    for &(label, run) in scenarios {
        let token = run();
        assert!(!token.is_empty(), "empty token for {label}");
        fold(&mut digest, label.as_bytes());
        fold(&mut digest, b":");
        fold(&mut digest, token.as_bytes());
        fold(&mut digest, b";");
    }
    assert_eq!(scenarios.len(), 32);
    assert_ne!(digest, FNV_OFFSET);
    println!("G206_2_DIGEST=0x{digest:016x}");
}
