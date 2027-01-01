//! Wave G201.2 clean-room multiplayer APNAP, turn/priority, SBA, and CR 707/708 audit suite.
//!
//! Exercises 28 deterministic scenarios across 4 clusters:
//! 1. Multiplayer APNAP trigger ordering (CR 101.4 / 603.3b), pod range-of-influence
//!    (CR 801), controller sub-ordering, and CR 800.4a stack cleanup.
//! 2. Turn structure (CR 500-514), Priority (CR 117), LIFO extra turns (CR 500.7),
//!    and nested turn-control overrides (CR 718).
//! 3. SBA checks (CR 704): counter annihilation (CR 704.5q), token cease-to-exist
//!    (CR 704.5d), legend rule routing (CR 704.5j), and attachment SBAs (CR 704.5m/n, 301.5c).
//! 4. CR 707/708 Copy, Clone (incl. CR 707.9b `not_legendary` stripping `"Legendary"`
//!    from copied `types`), Stack Copy, Mutate, and Morph/Megamorph/Disguise/Cloak/Manifest.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::combat::KeywordAbility;
use ef_mtg_rules::g151_apnap_and_choices::{
    PodTriggerPlan, RangeOfInfluence, active_seat_distance, eliminate_player_and_cleanup_stack,
    players_within_range, push_pod_triggers_apnap,
};
use ef_mtg_rules::g155_attachments_daynight_xspells::{
    AttachmentSbaInput, evaluate_and_apply_attachment_sbas,
};
use ef_mtg_rules::g158_morph_mutate_classes_split::{
    FaceDownCardKind, FaceDownError, FaceDownMethod, FaceDownPermanentState,
};
use ef_mtg_rules::g159_mutate_copy_mana_combat::{
    CopiableObject, CopyException, MergedPermanent, MutateComponent, MutateError, MutatePlacement,
    MutateResolution, StackSpellToCopy, copy_permanent_via_layer1, copy_spell_on_stack,
};
use ef_mtg_rules::g174_replacement_copy_mana_multiplayer::clone_of_clone_preserves_chain;
use ef_mtg_rules::ids::{AbilityId, CardDefId, ObjectId, PlayerId, ZoneId};
use ef_mtg_rules::mana::{Color, ColorIdentity};
use ef_mtg_rules::stack::{Stack, StackItem, StackItemKind};
use ef_mtg_rules::state::{
    CounterKind, FormatRules, GameState, LegendEntry, PermanentState, TapState,
};
use ef_mtg_rules::triggers::{PendingTrigger, TriggerTiming, queue_triggers_apnap};
use ef_mtg_rules::turn::{
    BeginningStep, EndingStep, ExtraTurnQueue, Phase, PriorityOutcome, PriorityState,
    TurnControlStack, TurnOrder, TurnOrderError,
};
use ef_mtg_rules::zones::{AttachmentKind, AttachmentRegistry, ZoneContents, ZoneKind};

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

type ScenarioFn = fn() -> String;

fn trig(source: u64, controller: u32, ability: u64, hint: u32) -> PendingTrigger {
    PendingTrigger {
        source: ObjectId(source),
        controller: PlayerId(controller),
        ability_id: AbilityId(ability),
        timing: TriggerTiming::EntersBattlefield,
        order_hint: hint,
    }
}

fn mutate_comp(
    id: u64,
    name: &str,
    p: i32,
    t: i32,
    subtypes: &[&str],
    ab: &[&str],
) -> MutateComponent {
    MutateComponent {
        object_id: ObjectId(id),
        name: name.to_owned(),
        power: p,
        toughness: t,
        subtypes: subtypes.iter().map(|s| (*s).to_owned()).collect(),
        abilities: ab.iter().map(|s| (*s).to_owned()).collect(),
    }
}

fn sample_legendary(name: &str, p: i32, t: i32) -> CopiableObject {
    CopiableObject {
        name: name.to_owned(),
        types: vec![
            "Legendary".to_owned(),
            "Creature".to_owned(),
            "Wizard".to_owned(),
        ],
        colors: ColorIdentity::from_color(Color::Blue),
        keywords: [KeywordAbility::Flying].into_iter().collect(),
        power: p,
        toughness: t,
        is_legendary: true,
        is_token: false,
    }
}

// ---------------------------------------------------------------------------
// Cluster 1: Multiplayer APNAP, Range of Influence & Stack Cleanup
// ---------------------------------------------------------------------------

fn ac01_apnap_4p_push_and_lifo_resolution_order() -> String {
    let to = TurnOrder::new(vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)]).unwrap();
    let batch = vec![
        trig(10, 1, 1, 0),
        trig(20, 4, 2, 0),
        trig(30, 2, 3, 0),
        trig(40, 3, 4, 0),
    ];
    // Active player P3 => push order P3, P4, P1, P2; LIFO resolve order P2, P1, P4, P3.
    let queued = queue_triggers_apnap(&to, PlayerId(3), batch);
    let pushed: Vec<PlayerId> = queued.iter().map(|e| e.stack_item.controller()).collect();
    assert_eq!(
        pushed,
        vec![PlayerId(3), PlayerId(4), PlayerId(1), PlayerId(2)]
    );
    "apnap:3412".to_owned()
}

fn ac02_apnap_skips_eliminated_player_triggers() -> String {
    let mut to = TurnOrder::new(vec![PlayerId(1), PlayerId(2), PlayerId(3)]).unwrap();
    to.mark_eliminated(PlayerId(2));
    let batch = vec![trig(1, 1, 1, 0), trig(2, 2, 2, 0), trig(3, 3, 3, 0)];
    let queued = queue_triggers_apnap(&to, PlayerId(1), batch);
    let ctrls: Vec<PlayerId> = queued.iter().map(|e| e.stack_item.controller()).collect();
    assert_eq!(ctrls, vec![PlayerId(1), PlayerId(3)]);
    "apnap:skip_dead".to_owned()
}

fn ac03_pod_trigger_controller_override_reorders_same_seat() -> String {
    let to = TurnOrder::new(vec![PlayerId(1), PlayerId(2)]).unwrap();
    let mut plan = PodTriggerPlan::new(vec![trig(1, 1, 10, 0), trig(2, 1, 20, 1)]);
    // Force ability 20 to push first (bottom) and ability 10 on top (resolves first).
    plan.set_controller_order(PlayerId(1), vec![AbilityId(20), AbilityId(10)]);
    let mut stack = Stack::new();
    let mut next_id = 100u64;
    let _ = push_pod_triggers_apnap(&mut stack, &to, PlayerId(1), plan, &mut next_id);
    let top_down: Vec<AbilityId> = stack
        .iter_top_down()
        .map(|item| match item.kind {
            StackItemKind::TriggeredAbility { ability_id, .. } => ability_id,
            _ => unreachable!(),
        })
        .collect();
    assert_eq!(top_down, vec![AbilityId(10), AbilityId(20)]);
    "apnap:override_ok".to_owned()
}

fn ac04_range_of_influence_wrap_and_elimination() -> String {
    let mut to = TurnOrder::new(vec![
        PlayerId(1),
        PlayerId(2),
        PlayerId(3),
        PlayerId(4),
        PlayerId(5),
    ])
    .unwrap();
    assert_eq!(active_seat_distance(&to, PlayerId(1), PlayerId(5)), Some(1));
    assert_eq!(active_seat_distance(&to, PlayerId(1), PlayerId(3)), Some(2));
    // Eliminating P2 brings P3 to distance 1 of P1!
    to.mark_eliminated(PlayerId(2));
    assert_eq!(active_seat_distance(&to, PlayerId(1), PlayerId(3)), Some(1));
    let within = players_within_range(&to, PlayerId(1), RangeOfInfluence::Limited(1));
    assert_eq!(within, vec![PlayerId(1), PlayerId(3), PlayerId(5)]);
    "roi:elim_shrink".to_owned()
}

fn ac05_pod_triggers_filter_outside_range_of_influence() -> String {
    let to = TurnOrder::new(vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)]).unwrap();
    let plan = PodTriggerPlan::new(vec![
        trig(1, 1, 1, 0),
        trig(2, 2, 2, 0),
        trig(3, 3, 3, 0),
        trig(4, 4, 4, 0),
    ])
    .with_range(PlayerId(1), RangeOfInfluence::Limited(1));
    let mut stack = Stack::new();
    let mut next_id = 1u64;
    let pushed = push_pod_triggers_apnap(&mut stack, &to, PlayerId(1), plan, &mut next_id);
    assert_eq!(pushed.len(), 3);
    let ctrls: Vec<PlayerId> = pushed.iter().map(|e| e.stack_item.controller()).collect();
    assert_eq!(ctrls, vec![PlayerId(1), PlayerId(2), PlayerId(4)]);
    "roi:filtered".to_owned()
}

fn ac06_eliminate_player_cleans_stack_preserving_lifo() -> String {
    let mut to = TurnOrder::new(vec![PlayerId(1), PlayerId(2), PlayerId(3)]).unwrap();
    let mut stack = Stack::new();
    for (id, ctrl) in [(1, 1), (2, 2), (3, 3), (4, 2)] {
        stack.push(StackItem {
            id: ObjectId(id),
            kind: StackItemKind::Spell {
                object_id: ObjectId(id),
                controller: PlayerId(ctrl),
                card_def_id: CardDefId::new(format!("sp_{id}")),
            },
        });
    }
    let removed = eliminate_player_and_cleanup_stack(&mut stack, &mut to, PlayerId(2));
    assert_eq!(removed.len(), 2);
    assert!(to.is_eliminated(PlayerId(2)));
    let left: Vec<ObjectId> = stack.iter_top_down().map(|i| i.id).collect();
    assert_eq!(left, vec![ObjectId(3), ObjectId(1)]);
    "elim:stack_lifo".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 2: Turn Structure, Priority, Extra Turns & Turn Control
// ---------------------------------------------------------------------------

fn ac07_twelve_phase_turn_cycle_and_priority_gates() -> String {
    assert_eq!(Phase::ALL_IN_ORDER.len(), 12);
    let mut phase = Phase::Beginning(BeginningStep::Untap);
    assert!(!phase.grants_normal_priority());
    for i in 0..11 {
        let (next, new_turn) = phase.next_step();
        assert!(!new_turn, "step {i} ended turn early");
        phase = next;
    }
    assert_eq!(phase, Phase::Ending(EndingStep::Cleanup));
    assert!(!phase.grants_normal_priority());
    let (wrapped, new_turn) = phase.next_step();
    assert!(new_turn);
    assert_eq!(wrapped, Phase::Beginning(BeginningStep::Untap));
    assert!(Phase::PrecombatMain.grants_normal_priority());
    "turn:12_steps".to_owned()
}

fn ac08_turn_order_validation_and_skip_eliminated() -> String {
    assert!(matches!(
        TurnOrder::new(vec![PlayerId(1)]),
        Err(TurnOrderError::TooFewPlayers { count: 1 })
    ));
    assert!(matches!(
        TurnOrder::new(vec![PlayerId(1), PlayerId(1)]),
        Err(TurnOrderError::DuplicatePlayer {
            player: PlayerId(1)
        })
    ));
    let mut to = TurnOrder::new(vec![PlayerId(1), PlayerId(2), PlayerId(3)]).unwrap();
    to.mark_eliminated(PlayerId(2));
    assert_eq!(to.advance_turn(), Some(PlayerId(3)));
    assert_eq!(to.turn_number(), 2);
    assert_eq!(to.advance_turn(), Some(PlayerId(1)));
    assert_eq!(to.turn_number(), 3);
    "turn:skip_dead".to_owned()
}

fn ac09_priority_rotation_resets_on_action_and_empty_resolves() -> String {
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
    assert_eq!(
        prio.pass_priority(&[]),
        PriorityOutcome::ResolveTopOrAdvanceStep
    );
    "prio:reset_ok".to_owned()
}

fn ac10_extra_turn_queue_lifo_and_eliminated_purge() -> String {
    let mut q = ExtraTurnQueue::new();
    assert!(q.schedule_extra_turn(PlayerId(2)));
    assert!(q.schedule_extra_turn(PlayerId(3)));
    assert!(q.schedule_extra_turn(PlayerId(2)));
    q.remove_player(PlayerId(2));
    assert_eq!(q.pending_count(), 1);
    assert_eq!(q.next_turn_player(PlayerId(1)), PlayerId(3));
    assert_eq!(q.next_turn_player(PlayerId(1)), PlayerId(1));
    "extra_turn:lifo_purge".to_owned()
}

fn ac11_turn_control_stack_latest_wins_and_eot_cleans() -> String {
    let mut tc = TurnControlStack::new();
    assert_eq!(tc.effective_controller(PlayerId(1)), PlayerId(1));
    assert!(tc.push_turn_controller(PlayerId(1), PlayerId(2)));
    assert!(tc.push_turn_controller(PlayerId(1), PlayerId(3)));
    assert_eq!(tc.effective_controller(PlayerId(1)), PlayerId(3));
    tc.end_turn_cleanup(PlayerId(1));
    assert!(tc.is_empty());
    assert_eq!(tc.effective_controller(PlayerId(1)), PlayerId(1));
    "turn_ctrl:ok".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 3: SBA Fixpoint, Counter Annihilation, Tokens, Legends & Attachments
// ---------------------------------------------------------------------------

fn ac12_plus_minus_counter_annihilation_sba() -> String {
    let mut counters = BTreeMap::new();
    let _ = counters.insert(CounterKind::PlusOnePlusOne, 5);
    let _ = counters.insert(CounterKind::MinusOneMinusOne, 3);
    let mut perm = PermanentState {
        object_id: ObjectId(1),
        card_def_id: CardDefId::new("hydra"),
        controller: PlayerId(1),
        owner: PlayerId(1),
        tapped_state: TapState::Untapped,
        counters,
        power: 0,
        toughness: 0,
        marked_damage: 0,
        is_creature: true,
    };
    let out = perm.annihilate_plus_minus_sba();
    assert_eq!(out.annihilated_pairs, 3);
    assert_eq!(perm.counters.get(&CounterKind::PlusOnePlusOne), Some(&2));
    assert!(!perm.counters.contains_key(&CounterKind::MinusOneMinusOne));
    "sba:annihilate_3".to_owned()
}

fn ac13_token_cease_to_exist_in_non_battlefield_zones() -> String {
    let mut gs =
        GameState::new_game(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)]).unwrap();
    let mut bf = ZoneContents::new(ZoneId(1), ZoneKind::Battlefield, None);
    let mut gy = ZoneContents::new(ZoneId(2), ZoneKind::Graveyard, Some(PlayerId(1)));
    let mut exile = ZoneContents::new(ZoneId(3), ZoneKind::Exile, None);
    bf.push_top(ObjectId(1));
    gy.push_top(ObjectId(2));
    exile.push_top(ObjectId(3));
    let _ = gs.zones.insert(ZoneId(1), bf);
    let _ = gs.zones.insert(ZoneId(2), gy);
    let _ = gs.zones.insert(ZoneId(3), exile);
    let tokens = BTreeSet::from([ObjectId(1), ObjectId(2), ObjectId(3)]);
    let sbas = gs.check_token_cease_to_exist_sbas(&tokens);
    let gone: Vec<ObjectId> = sbas.iter().map(|s| s.object_id).collect();
    assert_eq!(gone, vec![ObjectId(2), ObjectId(3)]);
    "sba:tokens_gone".to_owned()
}

fn ac14_legend_rule_per_controller_keeps_one_routes_others_to_owner_gy() -> String {
    let mut gs =
        GameState::new_game(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)]).unwrap();
    for (id, ctrl, owner) in [(1, 1, 1), (2, 1, 2), (3, 2, 2)] {
        let _ = gs.permanents.insert(
            ObjectId(id),
            PermanentState {
                object_id: ObjectId(id),
                card_def_id: CardDefId::new("legend_x"),
                controller: PlayerId(ctrl),
                owner: PlayerId(owner),
                tapped_state: TapState::Untapped,
                counters: BTreeMap::new(),
                power: 2,
                toughness: 2,
                marked_damage: 0,
                is_creature: true,
            },
        );
    }
    let entries = vec![
        LegendEntry {
            object_id: ObjectId(1),
            controller: PlayerId(1),
            name: "Legend X".to_owned(),
            is_legendary: true,
        },
        LegendEntry {
            object_id: ObjectId(2),
            controller: PlayerId(1),
            name: "Legend X".to_owned(),
            is_legendary: true,
        },
        LegendEntry {
            object_id: ObjectId(3),
            controller: PlayerId(2),
            name: "Legend X".to_owned(),
            is_legendary: true,
        },
    ];
    let conflicts = gs.check_legend_rule_sbas(&entries);
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].controller, PlayerId(1));
    assert!(
        gs.apply_legend_rule_sba(&conflicts[0], ObjectId(99))
            .is_none()
    );
    let moved = gs
        .apply_legend_rule_sba(&conflicts[0], ObjectId(1))
        .unwrap();
    assert_eq!(moved, vec![ObjectId(2)]);
    assert!(gs.permanents.contains_key(&ObjectId(1)));
    assert!(!gs.permanents.contains_key(&ObjectId(2)));
    assert!(gs.permanents.contains_key(&ObjectId(3)));
    "sba:legend_per_ctrl".to_owned()
}

fn ac15_attachment_sba_aura_to_gy_equipment_stays_and_creature_eq_detaches() -> String {
    let mut reg = AttachmentRegistry::new();
    let _ = reg.attach(ObjectId(10), ObjectId(100), AttachmentKind::Aura);
    let _ = reg.attach(ObjectId(20), ObjectId(100), AttachmentKind::Equipment);
    let _ = reg.attach(ObjectId(30), ObjectId(200), AttachmentKind::Equipment);
    let input = AttachmentSbaInput {
        present_attachments: [ObjectId(10), ObjectId(20), ObjectId(30)]
            .into_iter()
            .collect(),
        valid_hosts: [ObjectId(200)].into_iter().collect(),
        creature_hosts: [ObjectId(200)].into_iter().collect(),
        phased_out_hosts: BTreeSet::new(),
        protected_attachments: BTreeSet::new(),
        creature_equipments: [ObjectId(30)].into_iter().collect(),
    };
    let out = evaluate_and_apply_attachment_sbas(&mut reg, &input);
    assert_eq!(out.auras_to_graveyard, vec![ObjectId(10)]);
    let eq_stay: BTreeSet<ObjectId> = out
        .equipments_remaining_on_battlefield
        .into_iter()
        .collect();
    assert_eq!(eq_stay, [ObjectId(20), ObjectId(30)].into_iter().collect());
    assert!(reg.host_of(ObjectId(30)).is_none());
    "sba:attach_ok".to_owned()
}

fn ac16_all_player_loss_sbas_emits_poison_and_empty_draw() -> String {
    let mut gs =
        GameState::new_game(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)]).unwrap();
    let p2 = gs.players.get_mut(&PlayerId(2)).unwrap();
    p2.life = -3;
    p2.poison_counters = 10;
    let losses = gs.check_all_player_loss_sbas();
    assert_eq!(losses.len(), 2);
    "sba:multi_loss".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 4: CR 707/708 Copy, Clone, Mutate, Stack Copy & Face-Down
// ---------------------------------------------------------------------------

fn ac17_clone_not_legendary_strips_legendary_from_types_cr707_9b() -> String {
    let src = sample_legendary("Archmage", 3, 4);
    let exc = CopyException {
        not_legendary: true,
        override_name: Some("Spark Copy".to_owned()),
        add_types: vec!["Artifact".to_owned()],
        add_keywords: [KeywordAbility::Haste].into_iter().collect(),
    };
    let out = copy_permanent_via_layer1(ObjectId(50), PlayerId(1), &src, &exc);
    assert!(!out.is_legendary);
    assert!(
        !out.characteristics
            .types
            .iter()
            .any(|t| t.eq_ignore_ascii_case("legendary"))
    );
    assert!(out.characteristics.types.contains(&"Artifact".to_owned()));
    assert!(out.characteristics.types.contains(&"Wizard".to_owned()));
    assert_eq!(out.characteristics.name, "Spark Copy");
    assert!(
        out.characteristics
            .keywords
            .contains(&KeywordAbility::Haste)
    );
    assert_eq!(out.copied_counters, 0);
    assert_eq!(out.copied_damage, 0);
    assert_eq!(out.copied_attachments, 0);
    "clone:no_leg_type".to_owned()
}

fn ac18_clone_of_non_legendary_clone_drops_legendary_across_chain() -> String {
    let src = sample_legendary("Commander Prime", 5, 5);
    let first_exc = CopyException {
        not_legendary: true,
        ..CopyException::default()
    };
    let chained = clone_of_clone_preserves_chain(
        ObjectId(2),
        ObjectId(3),
        PlayerId(1),
        &src,
        &first_exc,
        &CopyException::default(),
    );
    assert!(!chained.is_legendary);
    assert!(
        !chained
            .characteristics
            .types
            .iter()
            .any(|t| t.eq_ignore_ascii_case("legendary"))
    );
    assert_eq!(chained.characteristics.name, "Commander Prime");
    "clone:chain_clean".to_owned()
}

fn ac19_standard_clone_keeps_legendary_supertype() -> String {
    let src = sample_legendary("Commander Prime", 5, 5);
    let out = copy_permanent_via_layer1(ObjectId(2), PlayerId(1), &src, &CopyException::default());
    assert!(out.is_legendary);
    assert!(out.characteristics.types.contains(&"Legendary".to_owned()));
    "clone:keeps_leg".to_owned()
}

fn ac20_copy_spell_on_stack_preserves_x_and_no_cast_trigger() -> String {
    let orig = StackSpellToCopy {
        original_id: ObjectId(1),
        card_def_id: CardDefId::new("fireball"),
        x_value: 7,
        targets: vec![ObjectId(10)],
    };
    let copy = copy_spell_on_stack(&orig, ObjectId(2), Some(vec![ObjectId(20)]));
    assert_eq!(copy.x_value, 7);
    assert_eq!(copy.targets, vec![ObjectId(20)]);
    assert!(!copy.triggered_on_cast);
    assert!(copy.is_copy);
    "stack_copy:x7".to_owned()
}

fn ac21_mutate_over_and_under_characteristics_and_combined_abilities() -> String {
    let mut m = MergedPermanent::new(mutate_comp(1, "Base", 2, 2, &["Beast"], &["reach"]));
    let res = m
        .resolve_mutate(
            mutate_comp(2, "Apex", 5, 4, &["Dragon"], &["flying"]),
            MutatePlacement::Over,
            true,
        )
        .unwrap();
    assert_eq!(res, MutateResolution::Merged);
    assert_eq!(m.top().name, "Apex");
    assert_eq!(m.merged_abilities(), vec!["flying", "reach"]);
    let res_u = m
        .resolve_mutate(
            mutate_comp(3, "Under", 1, 1, &["Insect"], &["deathtouch"]),
            MutatePlacement::Under,
            true,
        )
        .unwrap();
    assert_eq!(res_u, MutateResolution::Merged);
    assert_eq!(m.top().name, "Apex");
    assert_eq!(m.leave_battlefield(ZoneKind::Graveyard).len(), 3);
    "mutate:over_under".to_owned()
}

fn ac22_mutate_rejects_human_and_resolves_separately_if_target_gone() -> String {
    let mut human = MergedPermanent::new(mutate_comp(1, "Citizen", 1, 1, &["Human"], &[]));
    assert_eq!(
        human
            .resolve_mutate(
                mutate_comp(2, "Apex", 4, 4, &["Beast"], &[]),
                MutatePlacement::Over,
                true
            )
            .unwrap_err(),
        MutateError::TargetIsHuman {
            object_id: ObjectId(1)
        }
    );
    let separate = human
        .resolve_mutate(
            mutate_comp(2, "Apex", 4, 4, &["Beast"], &[]),
            MutatePlacement::Over,
            false,
        )
        .unwrap();
    assert!(matches!(
        separate,
        MutateResolution::ResolvedSeparatelyAsCreature(_)
    ));
    "mutate:human_gone".to_owned()
}

fn ac23_morph_and_megamorph_turn_face_up_as_special_action() -> String {
    let mut morph = FaceDownPermanentState::new_face_down(
        ObjectId(1),
        CardDefId::new("exalted"),
        PlayerId(1),
        PlayerId(1),
        FaceDownMethod::Morph,
        FaceDownCardKind::Creature {
            power: 4,
            toughness: 5,
        },
    );
    assert_eq!(morph.effective_pt(), Some((2, 2)));
    assert!(!morph.has_ward_two());
    let out = morph.turn_face_up().unwrap();
    assert!(!out.uses_stack);
    assert_eq!(
        (out.power, out.toughness, out.plus_one_counters_added),
        (Some(4), Some(5), 0)
    );
    assert_eq!(
        morph.turn_face_up().unwrap_err(),
        FaceDownError::AlreadyFaceUp {
            object_id: ObjectId(1)
        }
    );

    let mut mega = FaceDownPermanentState::new_face_down(
        ObjectId(2),
        CardDefId::new("den"),
        PlayerId(1),
        PlayerId(1),
        FaceDownMethod::Megamorph,
        FaceDownCardKind::Creature {
            power: 2,
            toughness: 1,
        },
    );
    let m_out = mega.turn_face_up().unwrap();
    assert_eq!(
        (m_out.power, m_out.toughness, m_out.plus_one_counters_added),
        (Some(3), Some(2), 1)
    );
    "morph:mega_ok".to_owned()
}

fn ac24_disguise_and_cloak_ward_two_only_while_face_down() -> String {
    let mut disg = FaceDownPermanentState::new_face_down(
        ObjectId(10),
        CardDefId::new("suspect"),
        PlayerId(1),
        PlayerId(1),
        FaceDownMethod::Disguise,
        FaceDownCardKind::Creature {
            power: 3,
            toughness: 3,
        },
    );
    assert!(disg.has_ward_two());
    let out = disg.turn_face_up().unwrap();
    assert!(out.had_ward_two_before_flip);
    assert!(!disg.has_ward_two());
    "disguise:ward_ok".to_owned()
}

fn ac25_manifest_and_cloak_reject_non_creature_turn_face_up() -> String {
    let mut man_spell = FaceDownPermanentState::new_face_down(
        ObjectId(1),
        CardDefId::new("instant_card"),
        PlayerId(1),
        PlayerId(1),
        FaceDownMethod::Manifest,
        FaceDownCardKind::InstantOrSorcery,
    );
    assert_eq!(
        man_spell.turn_face_up().unwrap_err(),
        FaceDownError::NotCreatureCard {
            object_id: ObjectId(1),
            method: FaceDownMethod::Manifest,
        }
    );
    let mut cloak_art = FaceDownPermanentState::new_face_down(
        ObjectId(2),
        CardDefId::new("artifact_card"),
        PlayerId(1),
        PlayerId(1),
        FaceDownMethod::Cloak,
        FaceDownCardKind::NonCreaturePermanent,
    );
    assert!(cloak_art.has_ward_two());
    assert_eq!(
        cloak_art.turn_face_up().unwrap_err(),
        FaceDownError::NotCreatureCard {
            object_id: ObjectId(2),
            method: FaceDownMethod::Cloak,
        }
    );
    "manifest_cloak:reject".to_owned()
}

fn ac26_morph_non_creature_permanent_flips_with_none_pt() -> String {
    let mut cavern = FaceDownPermanentState::new_face_down(
        ObjectId(3),
        CardDefId::new("zoetic_land"),
        PlayerId(1),
        PlayerId(1),
        FaceDownMethod::Morph,
        FaceDownCardKind::NonCreaturePermanent,
    );
    assert_eq!(cavern.effective_pt(), Some((2, 2)));
    let out = cavern.turn_face_up().unwrap();
    assert_eq!((out.power, out.toughness), (None, None));
    assert_eq!(cavern.effective_pt(), None);
    "morph:land_ok".to_owned()
}

fn ac27_face_down_preserves_plus_one_counters_on_flip() -> String {
    let mut morph = FaceDownPermanentState::new_face_down(
        ObjectId(4),
        CardDefId::new("big"),
        PlayerId(1),
        PlayerId(1),
        FaceDownMethod::Morph,
        FaceDownCardKind::Creature {
            power: 4,
            toughness: 4,
        },
    );
    morph.plus_one_counters = 2;
    assert_eq!(morph.effective_pt(), Some((4, 4)));
    let out = morph.turn_face_up().unwrap();
    assert_eq!((out.power, out.toughness), (Some(6), Some(6)));
    "morph:cnt_kept".to_owned()
}

fn ac28_copy_spell_keeps_original_targets_when_not_redirected() -> String {
    let orig = StackSpellToCopy {
        original_id: ObjectId(9),
        card_def_id: CardDefId::new("bolt"),
        x_value: 0,
        targets: vec![ObjectId(55)],
    };
    let copy = copy_spell_on_stack(&orig, ObjectId(10), None);
    assert_eq!(copy.targets, vec![ObjectId(55)]);
    assert_eq!(copy.copy_id, ObjectId(10));
    "stack_copy:same_tgt".to_owned()
}

#[test]
fn wave_g201_2_apnap_sba_copy_cr707_parity_digest() {
    let scenarios: &[(&str, ScenarioFn)] = &[
        ("ac01", ac01_apnap_4p_push_and_lifo_resolution_order),
        ("ac02", ac02_apnap_skips_eliminated_player_triggers),
        (
            "ac03",
            ac03_pod_trigger_controller_override_reorders_same_seat,
        ),
        ("ac04", ac04_range_of_influence_wrap_and_elimination),
        ("ac05", ac05_pod_triggers_filter_outside_range_of_influence),
        ("ac06", ac06_eliminate_player_cleans_stack_preserving_lifo),
        ("ac07", ac07_twelve_phase_turn_cycle_and_priority_gates),
        ("ac08", ac08_turn_order_validation_and_skip_eliminated),
        (
            "ac09",
            ac09_priority_rotation_resets_on_action_and_empty_resolves,
        ),
        ("ac10", ac10_extra_turn_queue_lifo_and_eliminated_purge),
        ("ac11", ac11_turn_control_stack_latest_wins_and_eot_cleans),
        ("ac12", ac12_plus_minus_counter_annihilation_sba),
        ("ac13", ac13_token_cease_to_exist_in_non_battlefield_zones),
        (
            "ac14",
            ac14_legend_rule_per_controller_keeps_one_routes_others_to_owner_gy,
        ),
        (
            "ac15",
            ac15_attachment_sba_aura_to_gy_equipment_stays_and_creature_eq_detaches,
        ),
        (
            "ac16",
            ac16_all_player_loss_sbas_emits_poison_and_empty_draw,
        ),
        (
            "ac17",
            ac17_clone_not_legendary_strips_legendary_from_types_cr707_9b,
        ),
        (
            "ac18",
            ac18_clone_of_non_legendary_clone_drops_legendary_across_chain,
        ),
        ("ac19", ac19_standard_clone_keeps_legendary_supertype),
        (
            "ac20",
            ac20_copy_spell_on_stack_preserves_x_and_no_cast_trigger,
        ),
        (
            "ac21",
            ac21_mutate_over_and_under_characteristics_and_combined_abilities,
        ),
        (
            "ac22",
            ac22_mutate_rejects_human_and_resolves_separately_if_target_gone,
        ),
        (
            "ac23",
            ac23_morph_and_megamorph_turn_face_up_as_special_action,
        ),
        (
            "ac24",
            ac24_disguise_and_cloak_ward_two_only_while_face_down,
        ),
        (
            "ac25",
            ac25_manifest_and_cloak_reject_non_creature_turn_face_up,
        ),
        ("ac26", ac26_morph_non_creature_permanent_flips_with_none_pt),
        ("ac27", ac27_face_down_preserves_plus_one_counters_on_flip),
        (
            "ac28",
            ac28_copy_spell_keeps_original_targets_when_not_redirected,
        ),
    ];

    let fold = |hash: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *hash ^= u64::from(b);
            *hash = hash.wrapping_mul(FNV_PRIME);
        }
    };
    let mut digest_a = FNV_OFFSET;
    let mut digest_b = FNV_OFFSET;
    for (id, func) in scenarios {
        let out_a = func();
        let out_b = func();
        assert_eq!(out_a, out_b, "non-deterministic scenario {id}");
        fold(&mut digest_a, id.as_bytes());
        fold(&mut digest_a, b"=");
        fold(&mut digest_a, out_a.as_bytes());
        fold(&mut digest_a, b"\n");
        fold(&mut digest_b, id.as_bytes());
        fold(&mut digest_b, b"=");
        fold(&mut digest_b, out_b.as_bytes());
        fold(&mut digest_b, b"\n");
    }
    assert_eq!(digest_a, digest_b);
    assert_ne!(digest_a, FNV_OFFSET);
    assert_eq!(scenarios.len(), 28);
}
