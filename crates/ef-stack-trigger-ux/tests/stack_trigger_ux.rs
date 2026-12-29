//! Comprehensive tests for `ef-stack-trigger-ux`.

use std::collections::BTreeMap;

use ef_stack_trigger_ux::{
    AlternativeCostOption, CostComponentKind, CostConfig, CostLineItem, LegalActionAvailability,
    LegalMovesSummary, ModalOption, ModalRequirements, PendingTrigger, PhaseId, PriorityHoldMode,
    PriorityPreferences, PriorityStopReason, SeatId, SeatPriorityCheck, StackItemInput,
    StackItemKind, StackPriorityController, StackUxError, TargetArrow, TargetCandidate,
    TargetRequirements, TargetSelectionSession, TargetZone, TriggerHeuristicRole,
    TriggerOrderQueue, apnap_interleave, fnv1a_64, next_seat_needing_priority,
    should_auto_pass_priority, showcase_stack_trigger_ux, showcase_stack_trigger_ux_json,
};

fn target_arrow(id: &str, label: &str, zone: TargetZone, seat: Option<SeatId>) -> TargetArrow {
    TargetArrow {
        target_id: id.to_string(),
        label: label.to_string(),
        zone,
        controller_seat: seat,
        is_legal: true,
    }
}

fn trigger(id: &str, seat: SeatId, role: TriggerHeuristicRole) -> PendingTrigger {
    PendingTrigger::new(
        id,
        format!("Source {id}"),
        format!("ability.{id}"),
        seat,
        format!("Effect of {id}"),
    )
    .with_role(role)
}

#[test]
fn lifo_stack_snapshot_orders_bottom_to_top_and_marks_only_top_resolves_next() {
    let mut ctrl = StackPriorityController::new(SeatId(0), SeatId(1), PhaseId::FirstMain);
    let spell_a = ctrl.push_item(StackItemInput::new(
        "Wrath",
        SeatId(1),
        StackItemKind::Spell,
    ));
    let trig_b = ctrl.push_item(StackItemInput::new(
        "Soul Warden",
        SeatId(0),
        StackItemKind::TriggeredAbility,
    ));
    let act_c = ctrl.push_item(StackItemInput::new(
        "Aether Vial",
        SeatId(1),
        StackItemKind::ActivatedAbility,
    ));

    let snap = ctrl.stack_snapshot(LegalActionAvailability::HasInstantSpeedAction);
    assert_eq!(snap.total_items, 3);
    assert_eq!(snap.top_item_id, Some(act_c));
    assert!(snap.can_viewer_respond);
    assert_eq!(snap.items[0].item_id, spell_a);
    assert_eq!(snap.items[0].depth_from_top, 2);
    assert!(!snap.items[0].resolves_next);
    assert!(!snap.items[0].can_respond);
    assert_eq!(snap.items[1].item_id, trig_b);
    assert_eq!(snap.items[1].depth_from_top, 1);
    assert!(!snap.items[1].resolves_next);
    assert_eq!(snap.items[2].item_id, act_c);
    assert_eq!(snap.items[2].depth_from_top, 0);
    assert!(snap.items[2].resolves_next);
    assert!(snap.items[2].can_respond);
}

#[test]
fn stack_snapshot_disables_can_respond_when_no_legal_actions() {
    let mut ctrl = StackPriorityController::new(SeatId(0), SeatId(1), PhaseId::FirstMain);
    ctrl.push_item(StackItemInput::new("Bolt", SeatId(1), StackItemKind::Spell));

    let snap = ctrl.stack_snapshot(LegalActionAvailability::NoActions);
    assert!(!snap.can_viewer_respond);
    assert!(snap.items[0].resolves_next);
    assert!(!snap.items[0].can_respond);
}

#[test]
fn lifo_pop_resolve_and_history_preserve_reverse_order() {
    let mut ctrl = StackPriorityController::new(SeatId(0), SeatId(0), PhaseId::FirstMain);
    let first = ctrl.push_item(StackItemInput::new(
        "First",
        SeatId(0),
        StackItemKind::Spell,
    ));
    let second = ctrl.push_item(StackItemInput::new(
        "Second",
        SeatId(1),
        StackItemKind::Spell,
    ));

    assert_eq!(ctrl.pop_resolve().unwrap().item_id, second);
    assert_eq!(ctrl.pop_resolve().unwrap().item_id, first);
    assert_eq!(ctrl.pop_resolve().unwrap_err(), StackUxError::EmptyStack);

    let history: Vec<_> = ctrl.resolved_history().iter().map(|i| i.item_id).collect();
    assert_eq!(history, vec![second, first]);
}

#[test]
fn push_copy_creates_copy_item_with_cr_707_tag_and_source_metadata() {
    let mut ctrl = StackPriorityController::new(SeatId(0), SeatId(1), PhaseId::FirstMain);
    let original = ctrl.push_item(StackItemInput {
        source_name: "Time Warp".to_string(),
        ability_key: None,
        controller_seat: SeatId(1),
        kind: StackItemKind::Spell,
        targets: vec![target_arrow(
            "p1",
            "Seat 1",
            TargetZone::Player,
            Some(SeatId(1)),
        )],
        modal_summary: Some("Take an extra turn".to_string()),
        x_value: Some(3),
        mana_value_paid: Some(5),
        rules_tag: Some("CR 601.2".to_string()),
        copied_from: None,
    });

    let copy_id = ctrl.push_copy(original, SeatId(0)).unwrap();
    let snap = ctrl.stack_snapshot(LegalActionAvailability::HasInstantSpeedAction);
    assert_eq!(snap.total_items, 2);
    let top = &snap.items[1];
    assert_eq!(top.item_id, copy_id);
    assert_eq!(top.kind, StackItemKind::Copy);
    assert_eq!(top.controller_seat, SeatId(0));
    assert_eq!(top.copied_from, Some(original));
    assert_eq!(top.targets.len(), 1);
    assert_eq!(top.x_value, Some(3));
    assert_eq!(top.modal_summary.as_deref(), Some("Take an extra turn"));
    assert_eq!(top.rules_tag.as_deref(), Some("CR 707.10"));
}

#[test]
fn push_copy_and_remove_item_fail_cleanly_for_missing_id() {
    let mut ctrl = StackPriorityController::new(SeatId(0), SeatId(0), PhaseId::FirstMain);
    let missing = ctrl.allocate_item_id();
    assert_eq!(
        ctrl.push_copy(missing, SeatId(0)).unwrap_err(),
        StackUxError::StackItemNotFound(missing)
    );
    assert_eq!(
        ctrl.remove_item(missing).unwrap_err(),
        StackUxError::StackItemNotFound(missing)
    );
}

#[test]
fn remove_item_counters_middle_of_stack_and_recomputes_depths() {
    let mut ctrl = StackPriorityController::new(SeatId(0), SeatId(0), PhaseId::FirstMain);
    let a = ctrl.push_item(StackItemInput::new("A", SeatId(0), StackItemKind::Spell));
    let b = ctrl.push_item(StackItemInput::new("B", SeatId(1), StackItemKind::Spell));
    let c = ctrl.push_item(StackItemInput::new("C", SeatId(0), StackItemKind::Spell));

    assert_eq!(ctrl.remove_item(b).unwrap().item_id, b);
    let snap = ctrl.stack_snapshot(LegalActionAvailability::HasInstantSpeedAction);
    assert_eq!(snap.items.len(), 2);
    assert_eq!(snap.items[0].item_id, a);
    assert_eq!(snap.items[0].depth_from_top, 1);
    assert_eq!(snap.items[1].item_id, c);
    assert_eq!(snap.items[1].depth_from_top, 0);
    assert!(snap.items[1].resolves_next);
}

#[test]
fn trigger_queue_validates_empty_duplicate_and_owner_mismatch() {
    assert_eq!(
        TriggerOrderQueue::new(SeatId(0), vec![]).unwrap_err(),
        StackUxError::EmptyTriggerQueue
    );

    let dup_err = TriggerOrderQueue::new(
        SeatId(0),
        vec![
            trigger("t1", SeatId(0), TriggerHeuristicRole::Generic),
            trigger("t1", SeatId(0), TriggerHeuristicRole::Removal),
        ],
    )
    .unwrap_err();
    assert_eq!(dup_err, StackUxError::DuplicateTriggerId("t1".to_string()));

    let owner_err = TriggerOrderQueue::new(
        SeatId(0),
        vec![trigger("t2", SeatId(2), TriggerHeuristicRole::Generic)],
    )
    .unwrap_err();
    assert_eq!(
        owner_err,
        StackUxError::TriggerOwnerMismatch {
            trigger_id: "t2".to_string(),
            expected: SeatId(0),
            actual: SeatId(2),
        }
    );
}

#[test]
fn trigger_queue_rejects_blank_trigger_id() {
    let err = TriggerOrderQueue::new(
        SeatId(0),
        vec![trigger("   ", SeatId(0), TriggerHeuristicRole::Generic)],
    )
    .unwrap_err();
    assert_eq!(err, StackUxError::EmptyTriggerId("   ".to_string()));
}

#[test]
fn trigger_queue_move_up_down_and_swap_update_bottom_to_top_order() {
    let mut queue = TriggerOrderQueue::new(
        SeatId(0),
        vec![
            trigger("a", SeatId(0), TriggerHeuristicRole::Generic),
            trigger("b", SeatId(0), TriggerHeuristicRole::Generic),
            trigger("c", SeatId(0), TriggerHeuristicRole::Generic),
        ],
    )
    .unwrap();
    assert!(queue.requires_player_ordering());

    queue.move_up(0).unwrap(); // [b, a, c]
    assert_eq!(
        queue
            .entries()
            .iter()
            .map(|t| t.trigger_id.as_str())
            .collect::<Vec<_>>(),
        vec!["b", "a", "c"]
    );
    queue.move_down(2).unwrap(); // [b, c, a]
    assert_eq!(
        queue
            .entries()
            .iter()
            .map(|t| t.trigger_id.as_str())
            .collect::<Vec<_>>(),
        vec!["b", "c", "a"]
    );
    queue.swap(0, 2).unwrap(); // [a, c, b]
    assert_eq!(
        queue
            .entries()
            .iter()
            .map(|t| t.trigger_id.as_str())
            .collect::<Vec<_>>(),
        vec!["a", "c", "b"]
    );
    // Resolution preview is top-to-bottom (reverse of placement order).
    assert_eq!(
        queue
            .resolution_preview()
            .iter()
            .map(|t| t.trigger_id.as_str())
            .collect::<Vec<_>>(),
        vec!["b", "c", "a"]
    );
}

#[test]
fn trigger_queue_move_by_id_and_bounds_checks() {
    let mut queue = TriggerOrderQueue::new(
        SeatId(0),
        vec![
            trigger("first", SeatId(0), TriggerHeuristicRole::Generic),
            trigger("second", SeatId(0), TriggerHeuristicRole::Generic),
        ],
    )
    .unwrap();

    queue.move_id_up("first").unwrap();
    assert_eq!(queue.entries()[1].trigger_id, "first");
    queue.move_id_down("first").unwrap();
    assert_eq!(queue.entries()[0].trigger_id, "first");

    assert_eq!(
        queue.move_id_up("missing").unwrap_err(),
        StackUxError::TriggerNotFound("missing".to_string())
    );
    assert_eq!(
        queue.move_up(5).unwrap_err(),
        StackUxError::TriggerIndexOutOfBounds { index: 5, len: 2 }
    );
    assert_eq!(
        queue.swap(0, 2).unwrap_err(),
        StackUxError::TriggerIndexOutOfBounds { index: 2, len: 2 }
    );
}

#[test]
fn trigger_queue_auto_order_optimal_places_setup_on_top_and_tax_on_bottom() {
    let mut queue = TriggerOrderQueue::new(
        SeatId(0),
        vec![
            trigger("mana", SeatId(0), TriggerHeuristicRole::SetupOrMana),
            trigger("tax", SeatId(0), TriggerHeuristicRole::SacrificeOrTax),
            trigger("draw", SeatId(0), TriggerHeuristicRole::DrawOrFilter),
            trigger("payoff", SeatId(0), TriggerHeuristicRole::DamageOrPayoff),
            trigger("buff", SeatId(0), TriggerHeuristicRole::BuffOrCounter),
        ],
    )
    .unwrap();

    queue.auto_order_optimal();
    let confirmed = queue.confirm_order().unwrap();
    let bottom_to_top: Vec<&str> = confirmed.iter().map(|t| t.trigger_id.as_str()).collect();
    assert_eq!(bottom_to_top, vec!["tax", "payoff", "draw", "buff", "mana"]);
    assert!(queue.is_confirmed());

    // Mutating after confirm resets confirmation state.
    queue.swap(0, 1).unwrap();
    assert!(!queue.is_confirmed());
}

#[test]
fn trigger_queue_auto_order_breaks_ties_deterministically_and_honors_overrides() {
    let mut queue = TriggerOrderQueue::new(
        SeatId(0),
        vec![
            trigger("z", SeatId(0), TriggerHeuristicRole::Generic),
            trigger("a", SeatId(0), TriggerHeuristicRole::Generic),
            trigger(
                "custom-top",
                SeatId(0),
                TriggerHeuristicRole::SacrificeOrTax,
            )
            .with_weight_override(999),
        ],
    )
    .unwrap();

    queue.auto_order_optimal();
    let ids: Vec<&str> = queue
        .entries()
        .iter()
        .map(|t| t.trigger_id.as_str())
        .collect();
    assert_eq!(ids, vec!["a", "z", "custom-top"]);
}

#[test]
fn apnap_interleave_places_active_player_bottom_and_last_opponent_top() {
    let mut by_seat = BTreeMap::new();
    by_seat.insert(
        SeatId(1),
        vec![
            trigger("p1-bottom", SeatId(1), TriggerHeuristicRole::Generic),
            trigger("p1-top", SeatId(1), TriggerHeuristicRole::SetupOrMana),
        ],
    );
    by_seat.insert(
        SeatId(2),
        vec![trigger("p2-only", SeatId(2), TriggerHeuristicRole::Generic)],
    );
    by_seat.insert(
        SeatId(0),
        vec![
            trigger("p0-bottom", SeatId(0), TriggerHeuristicRole::Generic),
            trigger("p0-top", SeatId(0), TriggerHeuristicRole::SetupOrMana),
        ],
    );

    let seat_order = [SeatId(0), SeatId(1), SeatId(2), SeatId(3)];
    // Active seat = 1 -> order is [1, 2, 3, 0].
    let interleaved = apnap_interleave(SeatId(1), &seat_order, &by_seat);
    let ids: Vec<&str> = interleaved.iter().map(|t| t.trigger_id.as_str()).collect();
    assert_eq!(
        ids,
        vec!["p1-bottom", "p1-top", "p2-only", "p0-bottom", "p0-top"]
    );
}

#[test]
fn controller_commit_apnap_triggers_requires_confirmation_then_pushes_stack() {
    let mut ctrl = StackPriorityController::new(SeatId(0), SeatId(0), PhaseId::Upkeep);

    let q0 = TriggerOrderQueue::new(
        SeatId(0),
        vec![
            trigger("a0", SeatId(0), TriggerHeuristicRole::DamageOrPayoff),
            trigger("b0", SeatId(0), TriggerHeuristicRole::SetupOrMana),
        ],
    )
    .unwrap();
    let mut q1 = TriggerOrderQueue::new(
        SeatId(1),
        vec![trigger("x1", SeatId(1), TriggerHeuristicRole::Removal)],
    )
    .unwrap();
    q1.confirm_order().unwrap();

    ctrl.enqueue_simultaneous_triggers(q0).unwrap();
    ctrl.enqueue_simultaneous_triggers(q1).unwrap();

    assert_eq!(
        ctrl.commit_apnap_triggers(&[SeatId(0), SeatId(1)])
            .unwrap_err(),
        StackUxError::TriggerQueueNotConfirmed(SeatId(0))
    );

    ctrl.trigger_queue_mut(SeatId(0))
        .unwrap()
        .auto_order_optimal();
    ctrl.trigger_queue_mut(SeatId(0))
        .unwrap()
        .confirm_order()
        .unwrap();

    let pushed = ctrl.commit_apnap_triggers(&[SeatId(0), SeatId(1)]).unwrap();
    assert_eq!(pushed.len(), 3);
    assert!(ctrl.trigger_queue(SeatId(0)).is_none());

    // Bottom-to-top: a0 (bottom), b0 (mid), x1 (top resolves first).
    let snap = ctrl.stack_snapshot(LegalActionAvailability::HasInstantSpeedAction);
    let keys: Vec<&str> = snap
        .items
        .iter()
        .map(|i| i.ability_key.as_deref().unwrap())
        .collect();
    assert_eq!(keys, vec!["ability.a0", "ability.b0", "ability.x1"]);
    assert!(snap.items[2].resolves_next);
}

#[test]
fn priority_normal_pauses_on_opponent_spell_and_autopasses_own_spell() {
    let mut ctrl = StackPriorityController::new(SeatId(0), SeatId(0), PhaseId::FirstMain);
    ctrl.push_item(StackItemInput::new(
        "Own Spell",
        SeatId(0),
        StackItemKind::Spell,
    ));
    let own =
        ctrl.should_pause_for_player(LegalActionAvailability::HasInstantSpeedAction, true, false);
    assert!(!own.should_pause);
    assert_eq!(own.reason, PriorityStopReason::AutoPassOwnStackItem);

    ctrl.push_item(StackItemInput::new(
        "Counterspell",
        SeatId(1),
        StackItemKind::Spell,
    ));
    let opp =
        ctrl.should_pause_for_player(LegalActionAvailability::HasInstantSpeedAction, false, false);
    assert!(opp.should_pause);
    assert_eq!(opp.reason, PriorityStopReason::OpponentStackAction);

    let no_act = ctrl.should_pause_for_player(LegalActionAvailability::NoActions, false, false);
    assert!(!no_act.should_pause);
    assert_eq!(no_act.reason, PriorityStopReason::NoInstantSpeedActions);
}

#[test]
fn priority_full_control_this_phase_holds_then_resets_on_phase_advance() {
    let mut ctrl = StackPriorityController::new(SeatId(0), SeatId(0), PhaseId::FirstMain);
    ctrl.push_item(StackItemInput::new(
        "Own Spell",
        SeatId(0),
        StackItemKind::Spell,
    ));
    ctrl.priority_prefs_mut()
        .set_mode(PriorityHoldMode::FullControlThisPhase);

    let held = ctrl.should_pause_for_player(LegalActionAvailability::NoActions, true, false);
    assert!(held.should_pause);
    assert_eq!(held.reason, PriorityStopReason::FullControlActive);

    ctrl.advance_phase(PhaseId::BeginCombat);
    assert_eq!(ctrl.priority_prefs().mode(), PriorityHoldMode::Normal);
    let after =
        ctrl.should_pause_for_player(LegalActionAvailability::HasInstantSpeedAction, true, false);
    assert!(!after.should_pause);
}

#[test]
fn priority_hold_full_control_persists_across_phase_and_turn_advances() {
    let mut ctrl = StackPriorityController::new(SeatId(0), SeatId(0), PhaseId::FirstMain);
    ctrl.priority_prefs_mut()
        .set_mode(PriorityHoldMode::HoldFullControl);

    ctrl.advance_phase(PhaseId::EndStep);
    ctrl.set_active_seat(SeatId(1));
    assert_eq!(
        ctrl.priority_prefs().mode(),
        PriorityHoldMode::HoldFullControl
    );

    let decision = ctrl.should_pause_for_player(LegalActionAvailability::NoActions, false, false);
    assert!(decision.should_pause);
    assert_eq!(decision.reason, PriorityStopReason::FullControlActive);
}

#[test]
fn priority_pass_turn_autopasses_stack_and_resets_next_turn_while_honoring_stops() {
    let mut ctrl = StackPriorityController::new(SeatId(0), SeatId(1), PhaseId::FirstMain);
    ctrl.priority_prefs_mut()
        .set_mode(PriorityHoldMode::PassTurn);
    ctrl.push_item(StackItemInput::new(
        "Opp Spell",
        SeatId(1),
        StackItemKind::Spell,
    ));

    let stack_pass =
        ctrl.should_pause_for_player(LegalActionAvailability::HasInstantSpeedAction, false, false);
    assert!(!stack_pass.should_pause);
    assert_eq!(stack_pass.reason, PriorityStopReason::PassTurnActive);

    ctrl.pop_resolve().unwrap();
    ctrl.priority_prefs_mut()
        .toggle_phase_stop(SeatId(1), PhaseId::EndStep);
    ctrl.advance_phase(PhaseId::EndStep);

    let stop_pause =
        ctrl.should_pause_for_player(LegalActionAvailability::HasInstantSpeedAction, false, false);
    assert!(stop_pause.should_pause);
    assert_eq!(stop_pause.reason, PriorityStopReason::PhaseStopSet);

    ctrl.set_active_seat(SeatId(0));
    assert_eq!(ctrl.priority_prefs().mode(), PriorityHoldMode::Normal);
}

#[test]
fn priority_always_yield_abilities_add_remove_clear_and_reject_empty() {
    let mut ctrl = StackPriorityController::new(SeatId(0), SeatId(1), PhaseId::FirstMain);
    let mut input = StackItemInput::new("Soul Warden", SeatId(1), StackItemKind::TriggeredAbility);
    input.ability_key = Some("soul_warden.gain_life".to_string());
    ctrl.push_item(input);

    assert_eq!(
        ctrl.priority_prefs_mut()
            .yield_to_ability("  ")
            .unwrap_err(),
        StackUxError::EmptyAbilityKey
    );
    assert!(
        ctrl.priority_prefs_mut()
            .yield_to_ability("soul_warden.gain_life")
            .unwrap()
    );
    assert!(ctrl.priority_prefs().is_yielded("soul_warden.gain_life"));

    let yielded =
        ctrl.should_pause_for_player(LegalActionAvailability::HasInstantSpeedAction, false, false);
    assert!(!yielded.should_pause);
    assert_eq!(
        yielded.reason,
        PriorityStopReason::AllMatchingAbilitiesYielded
    );

    assert!(
        ctrl.priority_prefs_mut()
            .unyield_ability("soul_warden.gain_life")
    );
    let unyielded =
        ctrl.should_pause_for_player(LegalActionAvailability::HasInstantSpeedAction, false, false);
    assert!(unyielded.should_pause);

    ctrl.priority_prefs_mut()
        .yield_to_ability("soul_warden.gain_life")
        .unwrap();
    ctrl.priority_prefs_mut().clear_yields();
    assert!(ctrl.priority_prefs().always_yield_abilities().is_empty());
}

#[test]
fn priority_resolve_all_except_triggers_matrix() {
    let mut ctrl = StackPriorityController::new(SeatId(0), SeatId(1), PhaseId::FirstMain);
    ctrl.priority_prefs_mut()
        .set_resolve_all_except_triggers(true);

    ctrl.push_item(StackItemInput::new(
        "Opp Spell",
        SeatId(1),
        StackItemKind::Spell,
    ));
    let spell_dec =
        ctrl.should_pause_for_player(LegalActionAvailability::HasInstantSpeedAction, false, false);
    assert!(!spell_dec.should_pause);
    assert_eq!(
        spell_dec.reason,
        PriorityStopReason::ResolvedUnderExceptTriggers
    );

    let mut trig =
        StackItemInput::new("Danger Trigger", SeatId(1), StackItemKind::TriggeredAbility);
    trig.ability_key = Some("danger.win".to_string());
    ctrl.push_item(trig);

    let trig_dec =
        ctrl.should_pause_for_player(LegalActionAvailability::HasInstantSpeedAction, false, false);
    assert!(trig_dec.should_pause);
    assert_eq!(
        trig_dec.reason,
        PriorityStopReason::TriggerPausedUnderResolveAllExcept
    );

    // Explicitly yielding the trigger overrides resolve_all_except_triggers.
    ctrl.priority_prefs_mut()
        .yield_to_ability("danger.win")
        .unwrap();
    let yielded_trig =
        ctrl.should_pause_for_player(LegalActionAvailability::HasInstantSpeedAction, false, false);
    assert!(!yielded_trig.should_pause);
    assert_eq!(
        yielded_trig.reason,
        PriorityStopReason::AllMatchingAbilitiesYielded
    );
}

#[test]
fn priority_mandatory_decision_and_combat_choice_always_pause() {
    let mut ctrl = StackPriorityController::new(SeatId(0), SeatId(1), PhaseId::DeclareBlockers);
    ctrl.priority_prefs_mut()
        .set_mode(PriorityHoldMode::PassTurn);

    let mandatory = ctrl.should_pause_for_player(LegalActionAvailability::NoActions, false, true);
    assert!(mandatory.should_pause);
    assert_eq!(mandatory.reason, PriorityStopReason::MandatoryDecision);

    ctrl.priority_prefs_mut().set_mode(PriorityHoldMode::Normal);
    let combat =
        ctrl.should_pause_for_player(LegalActionAvailability::HasCombatChoice, false, false);
    assert!(combat.should_pause);
    assert_eq!(combat.reason, PriorityStopReason::CombatDecisionRequired);
}

#[test]
fn priority_main_phase_empty_stack_pauses_only_when_active_player_has_actions() {
    let ctrl = StackPriorityController::new(SeatId(0), SeatId(0), PhaseId::SecondMain);
    let dec =
        ctrl.should_pause_for_player(LegalActionAvailability::HasInstantSpeedAction, false, false);
    assert!(dec.should_pause);
    assert_eq!(dec.reason, PriorityStopReason::MainPhasePriorityWindow);
}

#[test]
fn target_selection_filters_legal_candidates_and_blocks_illegal_unknown_duplicates() {
    let mut session = TargetSelectionSession::new(
        ef_stack_trigger_ux::StackItemId(10),
        "Hex Bolt",
        SeatId(0),
        TargetRequirements::range(2, 2, false),
        vec![
            TargetCandidate::legal("c1", "Bear", TargetZone::Battlefield, Some(SeatId(1))),
            TargetCandidate::legal("c2", "Goblin", TargetZone::Battlefield, Some(SeatId(1))),
            TargetCandidate::illegal(
                "c3",
                "Hexproof Angel",
                TargetZone::Battlefield,
                Some(SeatId(1)),
                "hexproof",
            ),
        ],
    );

    assert_eq!(session.legal_candidates().len(), 2);
    assert_eq!(
        session.select_target("unknown").unwrap_err(),
        StackUxError::UnknownTarget("unknown".to_string())
    );
    assert_eq!(
        session.select_target("c3").unwrap_err(),
        StackUxError::IllegalTarget {
            target_id: "c3".to_string(),
            reason: "hexproof".to_string(),
        }
    );

    session.select_target("c1").unwrap();
    assert_eq!(
        session.select_target("c1").unwrap_err(),
        StackUxError::DuplicateTarget("c1".to_string())
    );
    assert!(!session.is_ready_to_confirm());
    assert_eq!(
        session.confirm().unwrap_err(),
        StackUxError::TooFewTargets {
            selected: 1,
            min: 2,
        }
    );

    session.select_target("c2").unwrap();
    assert_eq!(
        session.select_target("c2").unwrap_err(),
        StackUxError::DuplicateTarget("c2".to_string())
    );
    assert!(session.is_ready_to_confirm());
    assert!(session.deselect_target("c2"));
    assert!(!session.is_ready_to_confirm());
    session.select_target("c2").unwrap();
    let confirmed = session.confirm().unwrap();
    assert_eq!(confirmed.targets.len(), 2);
}

#[test]
fn target_selection_allows_duplicates_and_enforces_max_targets() {
    let mut session = TargetSelectionSession::new(
        ef_stack_trigger_ux::StackItemId(11),
        "Twin Ping",
        SeatId(0),
        TargetRequirements::range(1, 2, true),
        vec![TargetCandidate::legal(
            "p1",
            "Opponent",
            TargetZone::Player,
            Some(SeatId(1)),
        )],
    );

    session.select_target("p1").unwrap();
    session.select_target("p1").unwrap();
    assert_eq!(
        session.select_target("p1").unwrap_err(),
        StackUxError::TooManyTargets { max: 2 }
    );
    assert_eq!(session.confirm().unwrap().targets.len(), 2);
}

#[test]
fn modal_selector_supports_choose_two_repeat_protection_and_entwine() {
    let modal = ModalRequirements {
        min_choices: 2,
        max_choices: 2,
        allow_repeat_modes: false,
        entwine_cost_generic: Some(2),
        options: vec![
            ModalOption {
                index: 0,
                label: "Counter target spell".to_string(),
                summary: "Counter".to_string(),
                requires_target: true,
            },
            ModalOption {
                index: 1,
                label: "Draw a card".to_string(),
                summary: "Draw".to_string(),
                requires_target: false,
            },
            ModalOption {
                index: 2,
                label: "Bounce creature".to_string(),
                summary: "Bounce".to_string(),
                requires_target: true,
            },
        ],
    };

    let mut session = TargetSelectionSession::new(
        ef_stack_trigger_ux::StackItemId(12),
        "Cryptic Choice",
        SeatId(0),
        TargetRequirements::none(),
        vec![],
    )
    .with_modal(modal)
    .with_cost_config(CostConfig {
        base_generic: 1,
        base_colored: "{U}{U}{U}".to_string(),
        ..CostConfig::default()
    });

    assert_eq!(
        session.select_mode(9).unwrap_err(),
        StackUxError::InvalidModalOption(9)
    );
    session.select_mode(0).unwrap();
    assert_eq!(
        session.select_mode(0).unwrap_err(),
        StackUxError::DuplicateModalOption(0)
    );
    assert_eq!(
        session.confirm().unwrap_err(),
        StackUxError::TooFewModes {
            selected: 1,
            min: 2,
        }
    );
    session.select_mode(1).unwrap();
    assert_eq!(
        session.select_mode(2).unwrap_err(),
        StackUxError::TooManyModes { max: 2 }
    );
    assert_eq!(
        session.modal_summary().as_deref(),
        Some("Counter target spell + Draw a card")
    );

    session.set_entwine(true).unwrap();
    assert_eq!(session.selected_modes, vec![0, 1, 2]);
    let bd = session.cost_breakdown();
    assert!(bd.entwine_active);
    assert_eq!(bd.entwine_generic, 2);
    assert_eq!(bd.total_generic, 3);
    assert_eq!(bd.total_mana_value, 6);
    assert!(session.modal_summary().unwrap().starts_with("Entwine: "));

    session.set_entwine(false).unwrap();
    assert!(session.selected_modes.is_empty());
}

#[test]
fn x_value_slider_validates_bounds_and_supports_double_x_multiplier() {
    let mut no_x = TargetSelectionSession::new(
        ef_stack_trigger_ux::StackItemId(13),
        "Opt",
        SeatId(0),
        TargetRequirements::none(),
        vec![],
    );
    assert_eq!(no_x.set_x_value(1).unwrap_err(), StackUxError::NoXCost);

    let mut double_x = TargetSelectionSession::new(
        ef_stack_trigger_ux::StackItemId(14),
        "Walking Ballista",
        SeatId(0),
        TargetRequirements::none(),
        vec![],
    )
    .with_cost_config(CostConfig {
        base_generic: 0,
        base_colored: String::new(),
        max_affordable_x: Some(4),
        x_multiplier: 2,
        ..CostConfig::default()
    });

    assert_eq!(
        double_x.set_x_value(5).unwrap_err(),
        StackUxError::XOutOfRange {
            requested: 5,
            max_affordable: 4,
        }
    );
    double_x.set_x_value(3).unwrap();
    let bd = double_x.cost_breakdown();
    assert_eq!(bd.x_value, 3);
    assert_eq!(bd.x_multiplier, 2);
    assert_eq!(bd.total_generic, 6);
    assert_eq!(bd.total_mana_value, 6);
    assert!(bd.summary_line.contains("X=3 (x2)"));
}

#[test]
fn cost_breakdown_computes_commander_tax_alternative_additional_and_reductions() {
    let mut session = TargetSelectionSession::new(
        ef_stack_trigger_ux::StackItemId(15),
        "Starbound Commander",
        SeatId(0),
        TargetRequirements::none(),
        vec![],
    )
    .with_cost_config(CostConfig {
        base_generic: 3,
        base_colored: "{U}{R}".to_string(),
        commander_casts_so_far: 2, // +{4} tax per CR 903.8
        max_affordable_x: Some(5),
        x_multiplier: 1,
        alternative_costs: vec![AlternativeCostOption {
            name: "Fierce Free Cast".to_string(),
            generic: 0,
            colored_symbols: String::new(),
        }],
        additional_costs: vec![CostLineItem {
            kind: CostComponentKind::AdditionalCost,
            label: "Kicker".to_string(),
            generic_delta: 1,
            colored_symbols: "{R}".to_string(),
        }],
        cost_reductions: vec![CostLineItem {
            kind: CostComponentKind::CostReduction,
            label: "Goblin Electromancer".to_string(),
            generic_delta: 2,
            colored_symbols: String::new(),
        }],
    });

    session.set_x_value(2).unwrap();
    session.toggle_additional_cost(0).unwrap();

    // Base 3 + X 2 + Tax 4 + Kicker 1 - Reduction 2 = 8 generic, {U}{R}{R} (3 pips) => MV 11.
    let bd = session.cost_breakdown();
    assert!(!bd.using_alternative_cost);
    assert_eq!(bd.commander_tax_generic, 4);
    assert_eq!(bd.total_generic, 8);
    assert_eq!(bd.total_colored, "{U}{R}{R}");
    assert_eq!(bd.total_mana_value, 11);

    // Switching to alternative cost keeps tax + X + kicker - reduction.
    session.select_alternative_cost(0).unwrap();
    let alt_bd = session.cost_breakdown();
    assert!(alt_bd.using_alternative_cost);
    assert_eq!(
        alt_bd.alternative_cost_name.as_deref(),
        Some("Fierce Free Cast")
    );
    // Alt 0 + X 2 + Tax 4 + Kicker 1 - Reduction 2 = 5 generic, {R} (1 pip) => MV 6.
    assert_eq!(alt_bd.total_generic, 5);
    assert_eq!(alt_bd.total_colored, "{R}");
    assert_eq!(alt_bd.total_mana_value, 6);

    // Clear alternative restores base mana cost.
    session.clear_alternative_cost();
    assert_eq!(session.cost_breakdown().total_generic, 8);
}

#[test]
fn cost_reduction_clamps_generic_cost_at_zero() {
    let session = TargetSelectionSession::new(
        ef_stack_trigger_ux::StackItemId(16),
        "Cheap Cantrip",
        SeatId(0),
        TargetRequirements::none(),
        vec![],
    )
    .with_cost_config(CostConfig {
        base_generic: 1,
        base_colored: "{U}".to_string(),
        cost_reductions: vec![CostLineItem {
            kind: CostComponentKind::CostReduction,
            label: "Big Discount".to_string(),
            generic_delta: -5,
            colored_symbols: String::new(),
        }],
        ..CostConfig::default()
    });

    let bd = session.cost_breakdown();
    assert_eq!(bd.total_generic, 0);
    assert_eq!(bd.total_colored, "{U}");
    assert_eq!(bd.total_mana_value, 1);
}

#[test]
fn controller_selection_lifecycle_pushes_confirmed_item_to_stack() {
    let mut ctrl = StackPriorityController::new(SeatId(0), SeatId(0), PhaseId::FirstMain);
    let session_id = ctrl.allocate_item_id();
    let mut session = TargetSelectionSession::new(
        session_id,
        "Fireball",
        SeatId(0),
        TargetRequirements::exact(1),
        vec![TargetCandidate::legal(
            "p1",
            "Opponent",
            TargetZone::Player,
            Some(SeatId(1)),
        )],
    )
    .with_cost_config(CostConfig {
        base_generic: 0,
        base_colored: "{R}".to_string(),
        max_affordable_x: Some(6),
        x_multiplier: 1,
        ..CostConfig::default()
    });
    session.select_target("p1").unwrap();
    session.set_x_value(4).unwrap();

    ctrl.begin_selection(session).unwrap();
    let other_id = ctrl.allocate_item_id();
    assert!(matches!(
        ctrl.begin_selection(TargetSelectionSession::new(
            other_id,
            "Other",
            SeatId(0),
            TargetRequirements::none(),
            vec![],
        ))
        .unwrap_err(),
        StackUxError::SelectionAlreadyActive(_)
    ));

    let pushed = ctrl
        .confirm_selection_to_stack(StackItemKind::Spell, None, Some("CR 601.2".to_string()))
        .unwrap();
    assert!(ctrl.selection().is_none());
    let snap = ctrl.stack_snapshot(LegalActionAvailability::NoActions);
    assert_eq!(snap.top_item_id, Some(pushed));
    assert_eq!(snap.items[0].x_value, Some(4));
    assert_eq!(snap.items[0].mana_value_paid, Some(5));
    assert_eq!(snap.items[0].targets[0].target_id, "p1");
}

#[test]
fn fnv1a_digest_is_deterministic_and_sensitive_to_state_changes() {
    assert_eq!(fnv1a_64(b"stack-ux"), fnv1a_64(b"stack-ux"));
    assert_ne!(fnv1a_64(b"stack-ux"), fnv1a_64(b"stack-uy"));

    let mut ctrl = StackPriorityController::new(SeatId(0), SeatId(1), PhaseId::FirstMain);
    let d1 = ctrl.state_digest();
    assert_eq!(d1.len(), 16);
    assert_eq!(d1, ctrl.state_digest());

    ctrl.push_item(StackItemInput::new(
        "Shock",
        SeatId(1),
        StackItemKind::Spell,
    ));
    let d2 = ctrl.state_digest();
    assert_ne!(d1, d2);
}

#[test]
fn controller_json_round_trip_is_lossless_and_preserves_digest() {
    let mut ctrl = StackPriorityController::new(SeatId(0), SeatId(1), PhaseId::DeclareAttackers);
    let item_id = ctrl.push_item(StackItemInput::new(
        "Lightning Helix",
        SeatId(1),
        StackItemKind::Spell,
    ));
    let _copy = ctrl.push_copy(item_id, SeatId(0)).unwrap();
    ctrl.priority_prefs_mut()
        .set_mode(PriorityHoldMode::FullControlThisPhase);
    ctrl.priority_prefs_mut()
        .yield_to_ability("rhystic.study")
        .unwrap();
    ctrl.priority_prefs_mut()
        .toggle_phase_stop(SeatId(1), PhaseId::EndStep);

    let mut queue = TriggerOrderQueue::new(
        SeatId(0),
        vec![
            trigger("t1", SeatId(0), TriggerHeuristicRole::DamageOrPayoff),
            trigger("t2", SeatId(0), TriggerHeuristicRole::SetupOrMana),
        ],
    )
    .unwrap();
    queue.auto_order_optimal();
    ctrl.enqueue_simultaneous_triggers(queue).unwrap();

    let before_digest = ctrl.state_digest();
    let json = ctrl.to_json().unwrap();
    let restored = StackPriorityController::from_json(&json).unwrap();

    assert_eq!(restored, ctrl);
    assert_eq!(restored.state_digest(), before_digest);
    assert!(StackPriorityController::from_json("{bad-json").is_err());
}

#[test]
fn showcase_helper_and_json_produce_valid_deterministic_payload() {
    let s1 = showcase_stack_trigger_ux();
    let s2 = showcase_stack_trigger_ux();
    assert_eq!(s1, s2);
    assert_eq!(s1.stack_snapshot.total_items, 2);
    assert_eq!(
        s1.ordered_triggers_bottom_to_top,
        vec!["trig-payoff", "trig-buff", "trig-mana"]
    );
    assert!(s1.priority_decision_opponent_spell.should_pause);
    assert!(s1.priority_decision_full_control.should_pause);
    assert_eq!(s1.selection_cost_breakdown.total_mana_value, 9);

    let json = showcase_stack_trigger_ux_json();
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed["state_digest"], s1.state_digest);
}

#[test]
fn auto_pass_defaults_true_and_supports_set_and_toggle() {
    let mut prefs = PriorityPreferences::new();
    assert!(prefs.auto_pass_when_no_legal_moves());
    assert!(PriorityPreferences::default().auto_pass_when_no_legal_moves());

    prefs.set_auto_pass_when_no_legal_moves(false);
    assert!(!prefs.auto_pass_when_no_legal_moves());
    assert!(prefs.toggle_auto_pass_when_no_legal_moves());
    assert!(prefs.auto_pass_when_no_legal_moves());
    assert!(!prefs.toggle_auto_pass_when_no_legal_moves());
    assert!(!prefs.auto_pass_when_no_legal_moves());
}

#[test]
fn auto_pass_passes_when_no_meaningful_moves_and_pure_mana_taps_do_not_block() {
    let prefs = PriorityPreferences::new();
    // Empty LegalMovesSummary represents a board where only pure mana abilities exist.
    let pure_mana_only = LegalMovesSummary::default();
    assert_eq!(pure_mana_only.total_meaningful_moves(), 0);
    assert!(should_auto_pass_priority(
        SeatId(0),
        &prefs,
        false,
        &pure_mana_only
    ));
}

#[test]
fn auto_pass_returns_false_when_preference_disabled() {
    let mut prefs = PriorityPreferences::new();
    prefs.set_auto_pass_when_no_legal_moves(false);
    assert!(!should_auto_pass_priority(
        SeatId(0),
        &prefs,
        false,
        &LegalMovesSummary::default()
    ));
}

#[test]
fn auto_pass_is_overridden_by_full_control_modes() {
    let empty = LegalMovesSummary::default();
    let mut this_phase = PriorityPreferences::new();
    this_phase.set_mode(PriorityHoldMode::FullControlThisPhase);
    assert!(!should_auto_pass_priority(
        SeatId(0),
        &this_phase,
        false,
        &empty
    ));

    let mut hold_full = PriorityPreferences::new();
    hold_full.set_mode(PriorityHoldMode::HoldFullControl);
    assert!(!should_auto_pass_priority(
        SeatId(0),
        &hold_full,
        false,
        &empty
    ));

    // Reverting FullControlThisPhase on phase advance restores smart auto-pass.
    this_phase.on_phase_advance();
    assert!(should_auto_pass_priority(
        SeatId(0),
        &this_phase,
        false,
        &empty
    ));
}

#[test]
fn auto_pass_is_overridden_by_pinned_phase_stop() {
    let prefs = PriorityPreferences::new();
    assert!(!should_auto_pass_priority(
        SeatId(0),
        &prefs,
        true,
        &LegalMovesSummary::default()
    ));
}

#[test]
fn auto_pass_is_overridden_by_pending_choice() {
    let prefs = PriorityPreferences::new();
    let pending = LegalMovesSummary {
        pending_choice: true,
        ..LegalMovesSummary::default()
    };
    assert_eq!(pending.total_meaningful_moves(), 0);
    assert!(!should_auto_pass_priority(
        SeatId(0),
        &prefs,
        false,
        &pending
    ));
}

#[test]
fn auto_pass_holds_for_each_meaningful_move_category() {
    let prefs = PriorityPreferences::new();
    let cases = [
        LegalMovesSummary {
            playable_lands: 1,
            ..LegalMovesSummary::default()
        },
        LegalMovesSummary {
            castable_spells: 1,
            ..LegalMovesSummary::default()
        },
        LegalMovesSummary {
            non_mana_abilities: 1,
            ..LegalMovesSummary::default()
        },
        LegalMovesSummary {
            legal_attackers: 2,
            ..LegalMovesSummary::default()
        },
        LegalMovesSummary {
            legal_blockers: 3,
            ..LegalMovesSummary::default()
        },
    ];
    for moves in cases {
        assert!(moves.total_meaningful_moves() > 0);
        assert!(!should_auto_pass_priority(SeatId(0), &prefs, false, &moves));
    }

    let combined = LegalMovesSummary {
        playable_lands: 1,
        castable_spells: 2,
        non_mana_abilities: 3,
        legal_attackers: 4,
        legal_blockers: 5,
        pending_choice: false,
    };
    assert_eq!(combined.total_meaningful_moves(), 15);
}

#[test]
fn auto_pass_deserializes_legacy_json_without_field_as_true() {
    let legacy_prefs_json = r#"{
        "mode": "Normal",
        "always_yield_abilities": [],
        "resolve_all_except_triggers": false,
        "phase_stops": []
    }"#;
    let prefs: PriorityPreferences = serde_json::from_str(legacy_prefs_json).unwrap();
    assert!(prefs.auto_pass_when_no_legal_moves());

    let explicit_false_json = r#"{
        "mode": "Normal",
        "always_yield_abilities": [],
        "resolve_all_except_triggers": false,
        "auto_pass_when_no_legal_moves": false,
        "phase_stops": []
    }"#;
    let disabled: PriorityPreferences = serde_json::from_str(explicit_false_json).unwrap();
    assert!(!disabled.auto_pass_when_no_legal_moves());

    let ctrl_json = r#"{
        "viewer_seat": 0,
        "active_seat": 1,
        "phase": "FirstMain",
        "next_item_id": 1,
        "stack": [],
        "pending_trigger_queues": {},
        "priority": {
            "mode": "Normal",
            "always_yield_abilities": [],
            "resolve_all_except_triggers": false,
            "phase_stops": []
        },
        "active_selection": null,
        "resolved_history": []
    }"#;
    let ctrl = StackPriorityController::from_json(ctrl_json).unwrap();
    assert!(ctrl.priority_prefs().auto_pass_when_no_legal_moves());
}

#[test]
fn next_seat_needing_priority_preserves_four_player_seat_independence() {
    let auto_pass_on = PriorityPreferences::new();
    let mut auto_pass_off = PriorityPreferences::new();
    auto_pass_off.set_auto_pass_when_no_legal_moves(false);

    let no_moves = LegalMovesSummary::default();
    let has_instant = LegalMovesSummary {
        castable_spells: 1,
        ..LegalMovesSummary::default()
    };
    let has_ability = LegalMovesSummary {
        non_mana_abilities: 1,
        ..LegalMovesSummary::default()
    };

    // Seat 0 auto-passes (no moves), Seats 1..3 each stop independently.
    let table = [
        SeatPriorityCheck {
            seat: SeatId(0),
            prefs: &auto_pass_on,
            current_step_pinned: false,
            moves: no_moves,
        },
        SeatPriorityCheck {
            seat: SeatId(1),
            prefs: &auto_pass_on,
            current_step_pinned: false,
            moves: has_instant,
        },
        SeatPriorityCheck {
            seat: SeatId(2),
            prefs: &auto_pass_on,
            current_step_pinned: false,
            moves: has_ability,
        },
        SeatPriorityCheck {
            seat: SeatId(3),
            prefs: &auto_pass_off,
            current_step_pinned: false,
            moves: no_moves,
        },
    ];
    assert_eq!(
        next_seat_needing_priority(&table, SeatId(0)),
        Some(SeatId(1))
    );
    assert_eq!(
        next_seat_needing_priority(&table, SeatId(2)),
        Some(SeatId(2))
    );
    assert_eq!(
        next_seat_needing_priority(&table, SeatId(3)),
        Some(SeatId(3))
    );

    // Only Seat 2 has a pinned stop while all other seats auto-pass.
    let pinned_table = [
        SeatPriorityCheck {
            seat: SeatId(0),
            prefs: &auto_pass_on,
            current_step_pinned: false,
            moves: no_moves,
        },
        SeatPriorityCheck {
            seat: SeatId(1),
            prefs: &auto_pass_on,
            current_step_pinned: false,
            moves: no_moves,
        },
        SeatPriorityCheck {
            seat: SeatId(2),
            prefs: &auto_pass_on,
            current_step_pinned: true,
            moves: no_moves,
        },
        SeatPriorityCheck {
            seat: SeatId(3),
            prefs: &auto_pass_on,
            current_step_pinned: false,
            moves: no_moves,
        },
    ];
    assert_eq!(
        next_seat_needing_priority(&pinned_table, SeatId(3)),
        Some(SeatId(2))
    );

    // Every seat auto-passes -> None.
    let all_pass = [
        SeatPriorityCheck {
            seat: SeatId(0),
            prefs: &auto_pass_on,
            current_step_pinned: false,
            moves: no_moves,
        },
        SeatPriorityCheck {
            seat: SeatId(1),
            prefs: &auto_pass_on,
            current_step_pinned: false,
            moves: no_moves,
        },
    ];
    assert_eq!(next_seat_needing_priority(&all_pass, SeatId(0)), None);
    assert_eq!(next_seat_needing_priority(&[], SeatId(0)), None);
}

#[test]
fn auto_pass_saturating_add_handles_usize_max_and_pass_turn_respects_toggle() {
    let huge = LegalMovesSummary {
        playable_lands: usize::MAX,
        castable_spells: 10,
        ..LegalMovesSummary::default()
    };
    assert_eq!(huge.total_meaningful_moves(), usize::MAX);

    let mut pass_turn_disabled = PriorityPreferences::new();
    pass_turn_disabled.set_mode(PriorityHoldMode::PassTurn);
    pass_turn_disabled.set_auto_pass_when_no_legal_moves(false);
    assert!(!should_auto_pass_priority(
        SeatId(0),
        &pass_turn_disabled,
        false,
        &LegalMovesSummary::default()
    ));

    let mut pass_turn_enabled = PriorityPreferences::new();
    pass_turn_enabled.set_mode(PriorityHoldMode::PassTurn);
    assert!(should_auto_pass_priority(
        SeatId(0),
        &pass_turn_enabled,
        false,
        &LegalMovesSummary::default()
    ));
}

#[test]
fn stack_trigger_showcase_snapshot_is_ascii_safe_and_deterministic() {
    let first = showcase_stack_trigger_ux();
    let second = showcase_stack_trigger_ux();
    assert_eq!(first, second);
    assert_eq!(first.state_digest, second.state_digest);

    let first_json = showcase_stack_trigger_ux_json();
    let second_json = showcase_stack_trigger_ux_json();
    assert_eq!(first_json, second_json);
    assert!(
        first_json.is_ascii(),
        "stack trigger showcase JSON contains non-ASCII chars"
    );

    let restored: ef_stack_trigger_ux::StackTriggerUxShowcase =
        serde_json::from_str(&first_json).expect("round-trip showcase JSON");
    assert_eq!(restored, first);
}
