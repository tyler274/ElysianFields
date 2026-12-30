#![forbid(unsafe_code)]
//! Wave G151.4 clean-room parity suite covering 54 executed scenarios across:
//! - 4-player Commander / FFA APNAP trigger ordering, same-controller permutations,
//!   CR 800.4a leaving-player stack cleanup, and CR 801 range of influence (16 scenarios)
//! - Target choice legality & scripted selection on activation (CR 601.2c / CR 602.2b)
//!   with explicit rollback hints on illegal selections (19 scenarios)
//! - Interactive choice selection on resolution (CR 608.2d) with scripted FIFO queue,
//!   strict missing-choice failure mode, and deterministic AI fallback (19 scenarios)
//!
//! Includes repeat-run FNV-1a digest determinism checks (reusing `ef_core::digest`)
//! and explicit negative mismatch diagnostic tests (zero greenwashing).

use ef_core::digest::fnv1a_64_str;
use ef_mtg_rules::g151_apnap_and_choices::{
    ControllerFilter, PodTriggerPlan, RangeOfInfluence, ResolveChoiceError, ResolveChoiceKind,
    ResolveChoiceOption, ResolveChoicePrompt, ResolveChoiceQueue, ResolveChoiceSource,
    TargetCandidate, TargetCategory, TargetChoiceQueue, TargetConstraint, TargetProtectionFlags,
    TargetSelectionError, active_seat_distance, choose_targets_on_activate,
    eliminate_player_and_cleanup_stack, is_within_range, legal_targets_for, players_within_range,
    push_pod_triggers_apnap, resolution_order_top_down, resolve_player_choice,
};
use ef_mtg_rules::{
    AbilityId, ObjectId, PendingTrigger, PlayerId, Stack, StackItem, StackItemKind, TriggerTiming,
    TurnOrder,
};

struct ParityCase {
    id: &'static str,
    category: &'static str,
    run: fn() -> Result<String, String>,
}

struct ParitySummary {
    total: usize,
    passed: usize,
    failed: usize,
    failures: Vec<String>,
    digest: u64,
}

fn expect_eq<T: PartialEq + std::fmt::Debug>(
    label: &str,
    actual: T,
    expected: T,
) -> Result<(), String> {
    if actual == expected {
        Ok(())
    } else {
        Err(format!(
            "MISMATCH[{label}]: expected={expected:?} actual={actual:?}"
        ))
    }
}

fn expect_true(label: &str, condition: bool) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(format!("MISMATCH[{label}]: expected true, got false"))
    }
}

fn pod4() -> TurnOrder {
    TurnOrder::new(vec![PlayerId(0), PlayerId(1), PlayerId(2), PlayerId(3)]).expect("4p pod")
}

fn trig(source: u64, controller: u32, ability: u64, hint: u32) -> PendingTrigger {
    PendingTrigger {
        source: ObjectId(source),
        controller: PlayerId(controller),
        ability_id: AbilityId(ability),
        timing: TriggerTiming::EntersBattlefield,
        order_hint: hint,
    }
}

fn stack_controllers(items: &[StackItem]) -> Vec<PlayerId> {
    items.iter().map(StackItem::controller).collect()
}

fn stack_abilities(items: &[StackItem]) -> Vec<u64> {
    items
        .iter()
        .map(|it| match &it.kind {
            StackItemKind::TriggeredAbility { ability_id, .. }
            | StackItemKind::ActivatedAbility { ability_id, .. } => ability_id.0,
            StackItemKind::Spell { object_id, .. } => object_id.0,
        })
        .collect()
}

fn cand(id: u64, controller: u32, category: TargetCategory) -> TargetCandidate {
    TargetCandidate {
        id: ObjectId(id),
        controller: PlayerId(controller),
        category,
        protections: TargetProtectionFlags::default(),
    }
}

fn cand_prot(
    id: u64,
    controller: u32,
    category: TargetCategory,
    protections: TargetProtectionFlags,
) -> TargetCandidate {
    TargetCandidate {
        id: ObjectId(id),
        controller: PlayerId(controller),
        category,
        protections,
    }
}

fn creature_constraint(filter: ControllerFilter, min: usize, max: usize) -> TargetConstraint {
    TargetConstraint {
        allowed_categories: vec![TargetCategory::Creature],
        controller_filter: filter,
        min_targets: min,
        max_targets: max,
        require_distinct: true,
    }
}

fn opt(id: &str, label: &str, ai_score: i32) -> ResolveChoiceOption {
    ResolveChoiceOption {
        id: id.to_owned(),
        label: label.to_owned(),
        ai_score,
    }
}

// ---------------------------------------------------------------------------
// 1. APNAP Pod Triggers, Range of Influence, CR 800.4a Cleanup (16 scenarios)
// ---------------------------------------------------------------------------

fn apnap_01_four_player_active_p0() -> Result<String, String> {
    let to = pod4();
    let mut stack = Stack::new();
    let mut next_id = 100u64;
    let plan = PodTriggerPlan::new(vec![
        trig(3, 3, 3, 0),
        trig(1, 1, 1, 0),
        trig(0, 0, 0, 0),
        trig(2, 2, 2, 0),
    ]);
    let pushed = push_pod_triggers_apnap(&mut stack, &to, PlayerId(0), plan, &mut next_id);
    let push_order: Vec<PlayerId> = pushed.iter().map(|e| e.stack_item.controller()).collect();
    expect_eq(
        "push_order",
        push_order,
        vec![PlayerId(0), PlayerId(1), PlayerId(2), PlayerId(3)],
    )?;
    let resolve_order = stack_controllers(&resolution_order_top_down(&stack));
    expect_eq(
        "resolve_order",
        resolve_order,
        vec![PlayerId(3), PlayerId(2), PlayerId(1), PlayerId(0)],
    )?;
    Ok("apnap_p0=3,2,1,0".to_owned())
}

fn apnap_02_four_player_active_p2_wraps_ring() -> Result<String, String> {
    let to = pod4();
    let mut stack = Stack::new();
    let mut next_id = 100u64;
    let plan = PodTriggerPlan::new(vec![
        trig(0, 0, 0, 0),
        trig(1, 1, 1, 0),
        trig(2, 2, 2, 0),
        trig(3, 3, 3, 0),
    ]);
    let _ = push_pod_triggers_apnap(&mut stack, &to, PlayerId(2), plan, &mut next_id);
    let resolve_order = stack_controllers(&resolution_order_top_down(&stack));
    expect_eq(
        "resolve_order",
        resolve_order,
        vec![PlayerId(1), PlayerId(0), PlayerId(3), PlayerId(2)],
    )?;
    Ok("apnap_p2=1,0,3,2".to_owned())
}

fn apnap_03_active_p3_resolves_p2_first() -> Result<String, String> {
    let to = pod4();
    let mut stack = Stack::new();
    let mut next_id = 10u64;
    let plan = PodTriggerPlan::new(vec![trig(3, 3, 1, 0), trig(2, 2, 2, 0)]);
    let _ = push_pod_triggers_apnap(&mut stack, &to, PlayerId(3), plan, &mut next_id);
    let resolve_order = stack_controllers(&resolution_order_top_down(&stack));
    expect_eq("resolve", resolve_order, vec![PlayerId(2), PlayerId(3)])?;
    Ok("apnap_p3=2,3".to_owned())
}

fn apnap_04_same_controller_default_hint_order() -> Result<String, String> {
    let to = pod4();
    let mut stack = Stack::new();
    let mut next_id = 10u64;
    let plan = PodTriggerPlan::new(vec![trig(1, 0, 20, 2), trig(2, 0, 10, 1)]);
    let _ = push_pod_triggers_apnap(&mut stack, &to, PlayerId(0), plan, &mut next_id);
    let ids = stack_abilities(&resolution_order_top_down(&stack));
    expect_eq("resolve_ids", ids, vec![20, 10])?;
    Ok("hints_ok".to_owned())
}

fn apnap_05_same_controller_scripted_permutation() -> Result<String, String> {
    let to = pod4();
    let mut stack = Stack::new();
    let mut next_id = 10u64;
    let mut plan = PodTriggerPlan::new(vec![trig(1, 0, 1, 0), trig(2, 0, 2, 0), trig(3, 0, 3, 0)]);
    plan.set_controller_order(PlayerId(0), vec![AbilityId(3), AbilityId(1), AbilityId(2)]);
    let _ = push_pod_triggers_apnap(&mut stack, &to, PlayerId(0), plan, &mut next_id);
    let ids = stack_abilities(&resolution_order_top_down(&stack));
    expect_eq("resolve_ids", ids, vec![2, 1, 3])?;
    Ok("perm_ok".to_owned())
}

fn apnap_06_multi_player_with_custom_permutations() -> Result<String, String> {
    let to = pod4();
    let mut stack = Stack::new();
    let mut next_id = 10u64;
    let mut plan = PodTriggerPlan::new(vec![
        trig(1, 0, 10, 0),
        trig(2, 0, 11, 0),
        trig(3, 2, 20, 0),
        trig(4, 2, 21, 0),
    ]);
    plan.set_controller_order(PlayerId(0), vec![AbilityId(11), AbilityId(10)]);
    plan.set_controller_order(PlayerId(2), vec![AbilityId(21), AbilityId(20)]);
    let _ = push_pod_triggers_apnap(&mut stack, &to, PlayerId(0), plan, &mut next_id);
    let ids = stack_abilities(&resolution_order_top_down(&stack));
    expect_eq("resolve", ids, vec![20, 21, 10, 11])?;
    Ok("multi_perm_ok".to_owned())
}

fn apnap_07_unique_monotonic_stack_object_ids() -> Result<String, String> {
    let to = pod4();
    let mut stack = Stack::new();
    let mut next_id = 500u64;
    let plan = PodTriggerPlan::new(vec![trig(1, 0, 1, 0), trig(2, 1, 2, 0), trig(3, 2, 3, 0)]);
    let pushed = push_pod_triggers_apnap(&mut stack, &to, PlayerId(0), plan, &mut next_id);
    let ids: Vec<u64> = pushed.iter().map(|e| e.stack_item.id.0).collect();
    expect_eq("ids", ids, vec![500, 501, 502])?;
    expect_eq("next_id", next_id, 503)?;
    Ok("ids=500,501,502".to_owned())
}

fn apnap_08_eliminated_player_triggers_skipped() -> Result<String, String> {
    let mut to = pod4();
    to.mark_eliminated(PlayerId(1));
    let mut stack = Stack::new();
    let mut next_id = 1u64;
    let plan = PodTriggerPlan::new(vec![
        trig(1, 0, 100, 0),
        trig(2, 1, 101, 0),
        trig(3, 2, 102, 0),
    ]);
    let _ = push_pod_triggers_apnap(&mut stack, &to, PlayerId(0), plan, &mut next_id);
    let ids = stack_abilities(&resolution_order_top_down(&stack));
    expect_eq("ids", ids, vec![102, 100])?;
    Ok("skipped_elim".to_owned())
}

fn apnap_09_cr800_4a_leaving_player_cleanup_preserves_lifo() -> Result<String, String> {
    let mut to = pod4();
    let mut stack = Stack::new();
    let mut next_id = 1u64;
    let plan = PodTriggerPlan::new(vec![
        trig(1, 0, 0, 0),
        trig(2, 1, 1, 0),
        trig(3, 2, 2, 0),
        trig(4, 3, 3, 0),
    ]);
    let _ = push_pod_triggers_apnap(&mut stack, &to, PlayerId(0), plan, &mut next_id);
    let removed = eliminate_player_and_cleanup_stack(&mut stack, &mut to, PlayerId(2));
    expect_eq("removed_len", removed.len(), 1)?;
    expect_eq("removed_ctrl", removed[0].controller(), PlayerId(2))?;
    expect_true("p2_eliminated", to.is_eliminated(PlayerId(2)))?;
    let remaining = stack_controllers(&resolution_order_top_down(&stack));
    expect_eq(
        "remaining",
        remaining,
        vec![PlayerId(3), PlayerId(1), PlayerId(0)],
    )?;
    Ok("cleanup_p2_ok".to_owned())
}

fn apnap_10_cr800_4a_cleanup_multiple_items_same_player() -> Result<String, String> {
    let mut to = pod4();
    let mut stack = Stack::new();
    let mut next_id = 1u64;
    let plan = PodTriggerPlan::new(vec![
        trig(1, 0, 10, 0),
        trig(2, 1, 11, 0),
        trig(3, 1, 12, 1),
        trig(4, 3, 13, 0),
    ]);
    let _ = push_pod_triggers_apnap(&mut stack, &to, PlayerId(0), plan, &mut next_id);
    let removed = eliminate_player_and_cleanup_stack(&mut stack, &mut to, PlayerId(1));
    expect_eq("removed_len", removed.len(), 2)?;
    let remaining = stack_controllers(&resolution_order_top_down(&stack));
    expect_eq("remaining", remaining, vec![PlayerId(3), PlayerId(0)])?;
    Ok("cleanup_multi_ok".to_owned())
}

fn apnap_11_range_all_includes_every_active_seat() -> Result<String, String> {
    let to = pod4();
    let in_range = players_within_range(&to, PlayerId(0), RangeOfInfluence::All);
    expect_eq(
        "all",
        in_range,
        vec![PlayerId(0), PlayerId(1), PlayerId(2), PlayerId(3)],
    )?;
    Ok("range_all=4".to_owned())
}

fn apnap_12_range_limited_one_excludes_opposite_seat() -> Result<String, String> {
    let to = pod4();
    expect_true(
        "p1_in",
        is_within_range(&to, PlayerId(0), PlayerId(1), RangeOfInfluence::Limited(1)),
    )?;
    expect_true(
        "p3_in",
        is_within_range(&to, PlayerId(0), PlayerId(3), RangeOfInfluence::Limited(1)),
    )?;
    expect_true(
        "p2_out",
        !is_within_range(&to, PlayerId(0), PlayerId(2), RangeOfInfluence::Limited(1)),
    )?;
    expect_eq(
        "dist_0_2",
        active_seat_distance(&to, PlayerId(0), PlayerId(2)),
        Some(2),
    )?;
    Ok("range_1_ok".to_owned())
}

fn apnap_13_range_shrinks_when_neighbor_eliminated() -> Result<String, String> {
    let mut to = pod4();
    to.mark_eliminated(PlayerId(1));
    expect_eq(
        "dist_0_2_after_elim",
        active_seat_distance(&to, PlayerId(0), PlayerId(2)),
        Some(1),
    )?;
    expect_true(
        "p2_now_in_range_1",
        is_within_range(&to, PlayerId(0), PlayerId(2), RangeOfInfluence::Limited(1)),
    )?;
    Ok("range_shrink_ok".to_owned())
}

fn apnap_14_pod_triggers_filtered_by_range_one() -> Result<String, String> {
    let to = pod4();
    let mut stack = Stack::new();
    let mut next_id = 1u64;
    let plan = PodTriggerPlan::new(vec![
        trig(0, 0, 0, 0),
        trig(1, 1, 1, 0),
        trig(2, 2, 2, 0),
        trig(3, 3, 3, 0),
    ])
    .with_range(PlayerId(0), RangeOfInfluence::Limited(1));
    let _ = push_pod_triggers_apnap(&mut stack, &to, PlayerId(0), plan, &mut next_id);
    let ids = stack_abilities(&resolution_order_top_down(&stack));
    expect_eq("ids", ids, vec![3, 1, 0])?;
    Ok("range_filtered=3".to_owned())
}

fn apnap_15_empty_trigger_batch_leaves_stack_empty() -> Result<String, String> {
    let to = pod4();
    let mut stack = Stack::new();
    let mut next_id = 1u64;
    let pushed = push_pod_triggers_apnap(
        &mut stack,
        &to,
        PlayerId(0),
        PodTriggerPlan::new(vec![]),
        &mut next_id,
    );
    expect_true("pushed_empty", pushed.is_empty())?;
    expect_true("stack_empty", stack.is_empty())?;
    Ok("empty_ok".to_owned())
}

fn apnap_16_range_limited_zero_self_only() -> Result<String, String> {
    let to = pod4();
    let in_range = players_within_range(&to, PlayerId(2), RangeOfInfluence::Limited(0));
    expect_eq("self_only", in_range, vec![PlayerId(2)])?;
    Ok("range_0=p2".to_owned())
}

// ---------------------------------------------------------------------------
// 2. Player Target Choice on Activation (19 scenarios)
// ---------------------------------------------------------------------------

fn tgt_01_legal_single_creature() -> Result<String, String> {
    let cands = vec![cand(10, 1, TargetCategory::Creature)];
    let mut q = TargetChoiceQueue::new();
    q.enqueue(vec![ObjectId(10)]);
    let picked = choose_targets_on_activate(
        PlayerId(0),
        &cands,
        &creature_constraint(ControllerFilter::Any, 1, 1),
        &mut q,
    )
    .map_err(|e| e.to_string())?;
    expect_eq("picked", picked, vec![ObjectId(10)])?;
    Ok("single_ok".to_owned())
}

fn tgt_02_legal_targets_filters_category() -> Result<String, String> {
    let cands = vec![
        cand(1, 0, TargetCategory::Creature),
        cand(2, 0, TargetCategory::Artifact),
        cand(3, 1, TargetCategory::Land),
    ];
    let legal = legal_targets_for(
        PlayerId(0),
        &cands,
        &creature_constraint(ControllerFilter::Any, 1, 1),
    );
    expect_eq("legal", legal, vec![ObjectId(1)])?;
    Ok("cat_filter".to_owned())
}

fn tgt_03_rejects_illegal_category_with_rollback() -> Result<String, String> {
    let cands = vec![cand(2, 1, TargetCategory::Artifact)];
    let mut q = TargetChoiceQueue::new();
    q.enqueue(vec![ObjectId(2)]);
    let err = choose_targets_on_activate(
        PlayerId(0),
        &cands,
        &creature_constraint(ControllerFilter::Any, 1, 1),
        &mut q,
    )
    .unwrap_err();
    expect_true("rollback", err.requires_rollback())?;
    expect_eq(
        "err",
        err,
        TargetSelectionError::IllegalCategory {
            target_id: ObjectId(2),
            category: TargetCategory::Artifact,
        },
    )?;
    Ok("bad_cat_rollback".to_owned())
}

fn tgt_04_controller_you_allows_own() -> Result<String, String> {
    let cands = vec![
        cand(10, 0, TargetCategory::Creature),
        cand(11, 1, TargetCategory::Creature),
    ];
    let legal = legal_targets_for(
        PlayerId(0),
        &cands,
        &creature_constraint(ControllerFilter::You, 1, 1),
    );
    expect_eq("legal", legal, vec![ObjectId(10)])?;
    Ok("you_ok".to_owned())
}

fn tgt_05_controller_you_rejects_opponent() -> Result<String, String> {
    let cands = vec![cand(11, 1, TargetCategory::Creature)];
    let mut q = TargetChoiceQueue::new();
    q.enqueue(vec![ObjectId(11)]);
    let err = choose_targets_on_activate(
        PlayerId(0),
        &cands,
        &creature_constraint(ControllerFilter::You, 1, 1),
        &mut q,
    )
    .unwrap_err();
    expect_eq(
        "err",
        err,
        TargetSelectionError::IllegalController {
            target_id: ObjectId(11),
            controller: PlayerId(1),
            filter: ControllerFilter::You,
        },
    )?;
    Ok("you_rejects_opp".to_owned())
}

fn tgt_06_controller_opponent_allows_opponent() -> Result<String, String> {
    let cands = vec![
        cand(10, 0, TargetCategory::Creature),
        cand(11, 1, TargetCategory::Creature),
    ];
    let legal = legal_targets_for(
        PlayerId(0),
        &cands,
        &creature_constraint(ControllerFilter::Opponent, 1, 1),
    );
    expect_eq("legal", legal, vec![ObjectId(11)])?;
    Ok("opp_ok".to_owned())
}

fn tgt_07_controller_opponent_rejects_own() -> Result<String, String> {
    let cands = vec![cand(10, 0, TargetCategory::Creature)];
    let mut q = TargetChoiceQueue::new();
    q.enqueue(vec![ObjectId(10)]);
    let err = choose_targets_on_activate(
        PlayerId(0),
        &cands,
        &creature_constraint(ControllerFilter::Opponent, 1, 1),
        &mut q,
    )
    .unwrap_err();
    expect_eq(
        "err",
        err,
        TargetSelectionError::IllegalController {
            target_id: ObjectId(10),
            controller: PlayerId(0),
            filter: ControllerFilter::Opponent,
        },
    )?;
    Ok("opp_rejects_own".to_owned())
}

fn tgt_08_hexproof_blocks_opponent() -> Result<String, String> {
    let cands = vec![cand_prot(
        20,
        1,
        TargetCategory::Creature,
        TargetProtectionFlags {
            hexproof: true,
            shroud: false,
            protected_from_source: false,
        },
    )];
    let mut q = TargetChoiceQueue::new();
    q.enqueue(vec![ObjectId(20)]);
    let err = choose_targets_on_activate(
        PlayerId(0),
        &cands,
        &creature_constraint(ControllerFilter::Any, 1, 1),
        &mut q,
    )
    .unwrap_err();
    expect_eq(
        "err",
        err,
        TargetSelectionError::HexproofBlocked {
            target_id: ObjectId(20),
            actor: PlayerId(0),
        },
    )?;
    Ok("hexproof_blocks".to_owned())
}

fn tgt_09_hexproof_allows_controller() -> Result<String, String> {
    let cands = vec![cand_prot(
        20,
        0,
        TargetCategory::Creature,
        TargetProtectionFlags {
            hexproof: true,
            shroud: false,
            protected_from_source: false,
        },
    )];
    let mut q = TargetChoiceQueue::new();
    q.enqueue(vec![ObjectId(20)]);
    let picked = choose_targets_on_activate(
        PlayerId(0),
        &cands,
        &creature_constraint(ControllerFilter::Any, 1, 1),
        &mut q,
    )
    .map_err(|e| e.to_string())?;
    expect_eq("picked", picked, vec![ObjectId(20)])?;
    Ok("hexproof_self_ok".to_owned())
}

fn tgt_10_shroud_blocks_controller_and_opponent() -> Result<String, String> {
    let cands = vec![cand_prot(
        21,
        0,
        TargetCategory::Creature,
        TargetProtectionFlags {
            hexproof: false,
            shroud: true,
            protected_from_source: false,
        },
    )];
    let mut q = TargetChoiceQueue::new();
    q.enqueue(vec![ObjectId(21)]);
    let err_self = choose_targets_on_activate(
        PlayerId(0),
        &cands,
        &creature_constraint(ControllerFilter::Any, 1, 1),
        &mut q,
    )
    .unwrap_err();
    q.enqueue(vec![ObjectId(21)]);
    let err_opp = choose_targets_on_activate(
        PlayerId(1),
        &cands,
        &creature_constraint(ControllerFilter::Any, 1, 1),
        &mut q,
    )
    .unwrap_err();
    expect_eq(
        "self_shroud",
        err_self,
        TargetSelectionError::ShroudBlocked {
            target_id: ObjectId(21),
        },
    )?;
    expect_eq(
        "opp_shroud",
        err_opp,
        TargetSelectionError::ShroudBlocked {
            target_id: ObjectId(21),
        },
    )?;
    Ok("shroud_both".to_owned())
}

fn tgt_11_protection_blocks_source() -> Result<String, String> {
    let cands = vec![cand_prot(
        22,
        1,
        TargetCategory::Creature,
        TargetProtectionFlags {
            hexproof: false,
            shroud: false,
            protected_from_source: true,
        },
    )];
    let mut q = TargetChoiceQueue::new();
    q.enqueue(vec![ObjectId(22)]);
    let err = choose_targets_on_activate(
        PlayerId(0),
        &cands,
        &creature_constraint(ControllerFilter::Any, 1, 1),
        &mut q,
    )
    .unwrap_err();
    expect_eq(
        "prot",
        err,
        TargetSelectionError::ProtectionBlocked {
            target_id: ObjectId(22),
        },
    )?;
    Ok("prot_blocks".to_owned())
}

fn tgt_12_multi_target_distinct_succeeds() -> Result<String, String> {
    let cands = vec![
        cand(1, 1, TargetCategory::Creature),
        cand(2, 2, TargetCategory::Creature),
        cand(3, 3, TargetCategory::Creature),
    ];
    let mut q = TargetChoiceQueue::new();
    q.enqueue(vec![ObjectId(1), ObjectId(3)]);
    let picked = choose_targets_on_activate(
        PlayerId(0),
        &cands,
        &creature_constraint(ControllerFilter::Opponent, 2, 2),
        &mut q,
    )
    .map_err(|e| e.to_string())?;
    expect_eq("picked", picked, vec![ObjectId(1), ObjectId(3)])?;
    Ok("multi_ok".to_owned())
}

fn tgt_13_multi_target_duplicate_rejected() -> Result<String, String> {
    let cands = vec![cand(1, 1, TargetCategory::Creature)];
    let mut q = TargetChoiceQueue::new();
    q.enqueue(vec![ObjectId(1), ObjectId(1)]);
    let err = choose_targets_on_activate(
        PlayerId(0),
        &cands,
        &creature_constraint(ControllerFilter::Any, 2, 2),
        &mut q,
    )
    .unwrap_err();
    expect_eq(
        "dup",
        err,
        TargetSelectionError::DuplicateTarget {
            target_id: ObjectId(1),
        },
    )?;
    Ok("dup_rejected".to_owned())
}

fn tgt_14_multi_target_allow_repeat_when_disabled() -> Result<String, String> {
    let cands = vec![cand(1, 1, TargetCategory::Creature)];
    let mut c = creature_constraint(ControllerFilter::Any, 2, 2);
    c.require_distinct = false;
    let mut q = TargetChoiceQueue::new();
    q.enqueue(vec![ObjectId(1), ObjectId(1)]);
    let picked =
        choose_targets_on_activate(PlayerId(0), &cands, &c, &mut q).map_err(|e| e.to_string())?;
    expect_eq("picked", picked.len(), 2)?;
    Ok("repeat_ok".to_owned())
}

fn tgt_15_too_few_targets_rejected() -> Result<String, String> {
    let cands = vec![cand(1, 1, TargetCategory::Creature)];
    let mut q = TargetChoiceQueue::new();
    q.enqueue(vec![]);
    let err = choose_targets_on_activate(
        PlayerId(0),
        &cands,
        &creature_constraint(ControllerFilter::Any, 1, 2),
        &mut q,
    )
    .unwrap_err();
    expect_eq(
        "few",
        err,
        TargetSelectionError::TooFewTargets { min: 1, actual: 0 },
    )?;
    Ok("few_rejected".to_owned())
}

fn tgt_16_too_many_targets_rejected() -> Result<String, String> {
    let cands = vec![
        cand(1, 1, TargetCategory::Creature),
        cand(2, 1, TargetCategory::Creature),
    ];
    let mut q = TargetChoiceQueue::new();
    q.enqueue(vec![ObjectId(1), ObjectId(2)]);
    let err = choose_targets_on_activate(
        PlayerId(0),
        &cands,
        &creature_constraint(ControllerFilter::Any, 1, 1),
        &mut q,
    )
    .unwrap_err();
    expect_eq(
        "many",
        err,
        TargetSelectionError::TooManyTargets { max: 1, actual: 2 },
    )?;
    Ok("many_rejected".to_owned())
}

fn tgt_17_unknown_target_id_rejected() -> Result<String, String> {
    let cands = vec![cand(1, 1, TargetCategory::Creature)];
    let mut q = TargetChoiceQueue::new();
    q.enqueue(vec![ObjectId(99)]);
    let err = choose_targets_on_activate(
        PlayerId(0),
        &cands,
        &creature_constraint(ControllerFilter::Any, 1, 1),
        &mut q,
    )
    .unwrap_err();
    expect_eq(
        "missing",
        err,
        TargetSelectionError::TargetNotFound {
            target_id: ObjectId(99),
        },
    )?;
    Ok("unknown_rejected".to_owned())
}

fn tgt_18_missing_queued_choice_fails_loudly() -> Result<String, String> {
    let cands = vec![cand(1, 1, TargetCategory::Creature)];
    let mut q = TargetChoiceQueue::new();
    let err = choose_targets_on_activate(
        PlayerId(0),
        &cands,
        &creature_constraint(ControllerFilter::Any, 1, 1),
        &mut q,
    )
    .unwrap_err();
    expect_eq(
        "missing_q",
        err,
        TargetSelectionError::MissingQueuedChoice { actor: PlayerId(0) },
    )?;
    Ok("missing_q_ok".to_owned())
}

fn tgt_19_optional_zero_target_allowed() -> Result<String, String> {
    let cands = vec![cand(1, 1, TargetCategory::Creature)];
    let mut q = TargetChoiceQueue::new();
    q.enqueue(vec![]);
    let picked = choose_targets_on_activate(
        PlayerId(0),
        &cands,
        &creature_constraint(ControllerFilter::Any, 0, 2),
        &mut q,
    )
    .map_err(|e| e.to_string())?;
    expect_true("empty_ok", picked.is_empty())?;
    Ok("zero_ok".to_owned())
}

// ---------------------------------------------------------------------------
// 3. Player Choice on Resolution + Deterministic AI Fallback (19 scenarios)
// ---------------------------------------------------------------------------

fn res_01_scripted_pick_one() -> Result<String, String> {
    let prompt = ResolveChoicePrompt {
        prompt_id: "color".to_owned(),
        chooser: PlayerId(0),
        kind: ResolveChoiceKind::PickOneOption,
        options: vec![opt("u", "Blue", 2), opt("r", "Red", 5)],
    };
    let mut q = ResolveChoiceQueue::new();
    q.enqueue(["u"]);
    let out = resolve_player_choice(&prompt, ResolveChoiceSource::ScriptedOrAiFallback, &mut q)
        .map_err(|e| e.to_string())?;
    expect_eq("sel", out.selected_ids, vec!["u".to_owned()])?;
    expect_true("not_ai", !out.from_ai_fallback)?;
    Ok("scripted_u".to_owned())
}

fn res_02_scripted_modal_two() -> Result<String, String> {
    let prompt = ResolveChoicePrompt {
        prompt_id: "cryptic".to_owned(),
        chooser: PlayerId(0),
        kind: ResolveChoiceKind::Modal { min: 2, max: 2 },
        options: vec![
            opt("counter", "Counter", 9),
            opt("bounce", "Bounce", 4),
            opt("tap", "Tap", 6),
            opt("draw", "Draw", 8),
        ],
    };
    let mut q = ResolveChoiceQueue::new();
    q.enqueue(["counter", "draw"]);
    let out = resolve_player_choice(&prompt, ResolveChoiceSource::ScriptedOnly, &mut q)
        .map_err(|e| e.to_string())?;
    expect_eq(
        "sel",
        out.selected_ids,
        vec!["counter".to_owned(), "draw".to_owned()],
    )?;
    Ok("modal_2".to_owned())
}

fn res_03_optional_yes_no_scripted() -> Result<String, String> {
    let prompt = ResolveChoicePrompt {
        prompt_id: "rhystic".to_owned(),
        chooser: PlayerId(1),
        kind: ResolveChoiceKind::OptionalYesNo,
        options: vec![opt("yes", "Yes", 10), opt("no", "No", 1)],
    };
    let mut q = ResolveChoiceQueue::new();
    q.enqueue(["no"]);
    let out = resolve_player_choice(&prompt, ResolveChoiceSource::ScriptedOnly, &mut q)
        .map_err(|e| e.to_string())?;
    expect_eq("sel", out.selected_ids, vec!["no".to_owned()])?;
    Ok("opt_no".to_owned())
}

fn res_04_sacrifice_permanent_prompt() -> Result<String, String> {
    let prompt = ResolveChoicePrompt {
        prompt_id: "sac".to_owned(),
        chooser: PlayerId(2),
        kind: ResolveChoiceKind::SacrificePermanent,
        options: vec![opt("token", "Saproling", 9), opt("titan", "Titan", -5)],
    };
    let mut q = ResolveChoiceQueue::new();
    let out = resolve_player_choice(&prompt, ResolveChoiceSource::ScriptedOrAiFallback, &mut q)
        .map_err(|e| e.to_string())?;
    expect_eq("ai_sac", out.selected_ids, vec!["token".to_owned()])?;
    expect_true("from_ai", out.from_ai_fallback)?;
    Ok("sac_ai_token".to_owned())
}

fn res_05_discard_card_prompt() -> Result<String, String> {
    let prompt = ResolveChoicePrompt {
        prompt_id: "discard".to_owned(),
        chooser: PlayerId(3),
        kind: ResolveChoiceKind::DiscardCard,
        options: vec![opt("land", "Island", 7), opt("bomb", "Dragon", -3)],
    };
    let mut q = ResolveChoiceQueue::new();
    let out = resolve_player_choice(&prompt, ResolveChoiceSource::ScriptedOrAiFallback, &mut q)
        .map_err(|e| e.to_string())?;
    expect_eq("ai_disc", out.selected_ids, vec!["land".to_owned()])?;
    Ok("discard_ai_land".to_owned())
}

fn res_06_ai_tie_break_ascending_id() -> Result<String, String> {
    let prompt = ResolveChoicePrompt {
        prompt_id: "tie".to_owned(),
        chooser: PlayerId(0),
        kind: ResolveChoiceKind::PickOneOption,
        options: vec![
            opt("zeta", "Zeta", 5),
            opt("alpha", "Alpha", 5),
            opt("mid", "Mid", 5),
        ],
    };
    let mut q = ResolveChoiceQueue::new();
    let out = resolve_player_choice(&prompt, ResolveChoiceSource::ScriptedOrAiFallback, &mut q)
        .map_err(|e| e.to_string())?;
    expect_eq("tie_pick", out.selected_ids, vec!["alpha".to_owned()])?;
    expect_true("from_ai", out.from_ai_fallback)?;
    Ok("tie_alpha".to_owned())
}

fn res_07_ai_modal_picks_top_scores_with_tie_break() -> Result<String, String> {
    let prompt = ResolveChoicePrompt {
        prompt_id: "charm".to_owned(),
        chooser: PlayerId(0),
        kind: ResolveChoiceKind::Modal { min: 2, max: 2 },
        options: vec![
            opt("d", "D", 4),
            opt("c", "C", 8),
            opt("b", "B", 8),
            opt("a", "A", 1),
        ],
    };
    let mut q = ResolveChoiceQueue::new();
    let out = resolve_player_choice(&prompt, ResolveChoiceSource::ScriptedOrAiFallback, &mut q)
        .map_err(|e| e.to_string())?;
    expect_eq(
        "sel",
        out.selected_ids,
        vec!["b".to_owned(), "c".to_owned()],
    )?;
    Ok("ai_modal=b,c".to_owned())
}

fn res_08_ai_handles_negative_scores() -> Result<String, String> {
    let prompt = ResolveChoicePrompt {
        prompt_id: "bad_choices".to_owned(),
        chooser: PlayerId(0),
        kind: ResolveChoiceKind::PickOneOption,
        options: vec![opt("worse", "Worse", -20), opt("less_bad", "Less", -3)],
    };
    let mut q = ResolveChoiceQueue::new();
    let out = resolve_player_choice(&prompt, ResolveChoiceSource::ScriptedOrAiFallback, &mut q)
        .map_err(|e| e.to_string())?;
    expect_eq("sel", out.selected_ids, vec!["less_bad".to_owned()])?;
    Ok("neg_ok".to_owned())
}

fn res_09_strict_scripted_only_fails_when_missing() -> Result<String, String> {
    let prompt = ResolveChoicePrompt {
        prompt_id: "req".to_owned(),
        chooser: PlayerId(1),
        kind: ResolveChoiceKind::PickOneOption,
        options: vec![opt("a", "A", 1)],
    };
    let mut q = ResolveChoiceQueue::new();
    let err =
        resolve_player_choice(&prompt, ResolveChoiceSource::ScriptedOnly, &mut q).unwrap_err();
    expect_eq(
        "err",
        err,
        ResolveChoiceError::MissingScriptedChoice {
            prompt_id: "req".to_owned(),
            chooser: PlayerId(1),
        },
    )?;
    Ok("strict_missing".to_owned())
}

fn res_10_unknown_option_rejected() -> Result<String, String> {
    let prompt = ResolveChoicePrompt {
        prompt_id: "p".to_owned(),
        chooser: PlayerId(0),
        kind: ResolveChoiceKind::PickOneOption,
        options: vec![opt("a", "A", 1)],
    };
    let mut q = ResolveChoiceQueue::new();
    q.enqueue(["bogus"]);
    let err =
        resolve_player_choice(&prompt, ResolveChoiceSource::ScriptedOnly, &mut q).unwrap_err();
    expect_eq(
        "err",
        err,
        ResolveChoiceError::UnknownOption {
            prompt_id: "p".to_owned(),
            option_id: "bogus".to_owned(),
        },
    )?;
    Ok("unknown_opt".to_owned())
}

fn res_11_duplicate_option_rejected() -> Result<String, String> {
    let prompt = ResolveChoicePrompt {
        prompt_id: "dup".to_owned(),
        chooser: PlayerId(0),
        kind: ResolveChoiceKind::Modal { min: 2, max: 2 },
        options: vec![opt("a", "A", 1), opt("b", "B", 2)],
    };
    let mut q = ResolveChoiceQueue::new();
    q.enqueue(["a", "a"]);
    let err =
        resolve_player_choice(&prompt, ResolveChoiceSource::ScriptedOnly, &mut q).unwrap_err();
    expect_eq(
        "err",
        err,
        ResolveChoiceError::DuplicateOption {
            prompt_id: "dup".to_owned(),
            option_id: "a".to_owned(),
        },
    )?;
    Ok("dup_opt".to_owned())
}

fn res_12_invalid_selection_count_too_few() -> Result<String, String> {
    let prompt = ResolveChoicePrompt {
        prompt_id: "cnt".to_owned(),
        chooser: PlayerId(0),
        kind: ResolveChoiceKind::Modal { min: 2, max: 3 },
        options: vec![opt("a", "A", 1), opt("b", "B", 2), opt("c", "C", 3)],
    };
    let mut q = ResolveChoiceQueue::new();
    q.enqueue(["a"]);
    let err =
        resolve_player_choice(&prompt, ResolveChoiceSource::ScriptedOnly, &mut q).unwrap_err();
    expect_eq(
        "err",
        err,
        ResolveChoiceError::InvalidSelectionCount {
            prompt_id: "cnt".to_owned(),
            min: 2,
            max: 3,
            actual: 1,
        },
    )?;
    Ok("count_few".to_owned())
}

fn res_13_invalid_selection_count_too_many() -> Result<String, String> {
    let prompt = ResolveChoicePrompt {
        prompt_id: "cnt2".to_owned(),
        chooser: PlayerId(0),
        kind: ResolveChoiceKind::Modal { min: 1, max: 1 },
        options: vec![opt("a", "A", 1), opt("b", "B", 2)],
    };
    let mut q = ResolveChoiceQueue::new();
    q.enqueue(["a", "b"]);
    let err =
        resolve_player_choice(&prompt, ResolveChoiceSource::ScriptedOnly, &mut q).unwrap_err();
    expect_eq(
        "err",
        err,
        ResolveChoiceError::InvalidSelectionCount {
            prompt_id: "cnt2".to_owned(),
            min: 1,
            max: 1,
            actual: 2,
        },
    )?;
    Ok("count_many".to_owned())
}

fn res_14_empty_options_rejected() -> Result<String, String> {
    let prompt = ResolveChoicePrompt {
        prompt_id: "empty".to_owned(),
        chooser: PlayerId(0),
        kind: ResolveChoiceKind::PickOneOption,
        options: vec![],
    };
    let mut q = ResolveChoiceQueue::new();
    let err = resolve_player_choice(&prompt, ResolveChoiceSource::ScriptedOrAiFallback, &mut q)
        .unwrap_err();
    expect_eq(
        "err",
        err,
        ResolveChoiceError::EmptyOptions {
            prompt_id: "empty".to_owned(),
        },
    )?;
    Ok("empty_rejected".to_owned())
}

fn res_15_scripted_queue_fifo_then_ai_fallback() -> Result<String, String> {
    let prompt = ResolveChoicePrompt {
        prompt_id: "seq".to_owned(),
        chooser: PlayerId(0),
        kind: ResolveChoiceKind::PickOneOption,
        options: vec![opt("low", "Low", 1), opt("high", "High", 9)],
    };
    let mut q = ResolveChoiceQueue::new();
    q.enqueue(["low"]);
    let first = resolve_player_choice(&prompt, ResolveChoiceSource::ScriptedOrAiFallback, &mut q)
        .map_err(|e| e.to_string())?;
    let second = resolve_player_choice(&prompt, ResolveChoiceSource::ScriptedOrAiFallback, &mut q)
        .map_err(|e| e.to_string())?;
    expect_eq("first", first.selected_ids, vec!["low".to_owned()])?;
    expect_true("first_scripted", !first.from_ai_fallback)?;
    expect_eq("second", second.selected_ids, vec!["high".to_owned()])?;
    expect_true("second_ai", second.from_ai_fallback)?;
    Ok("fifo_then_ai".to_owned())
}

fn res_16_modal_variable_range_accepts_zero() -> Result<String, String> {
    let prompt = ResolveChoicePrompt {
        prompt_id: "up_to".to_owned(),
        chooser: PlayerId(0),
        kind: ResolveChoiceKind::Modal { min: 0, max: 2 },
        options: vec![opt("a", "A", 1), opt("b", "B", 2)],
    };
    let mut q = ResolveChoiceQueue::new();
    q.enqueue(Vec::<String>::new());
    let out = resolve_player_choice(&prompt, ResolveChoiceSource::ScriptedOnly, &mut q)
        .map_err(|e| e.to_string())?;
    expect_true("zero_sel", out.selected_ids.is_empty())?;
    Ok("modal_0".to_owned())
}

fn res_17_scripted_choice_preserves_order() -> Result<String, String> {
    let prompt = ResolveChoicePrompt {
        prompt_id: "ord".to_owned(),
        chooser: PlayerId(0),
        kind: ResolveChoiceKind::Modal { min: 2, max: 2 },
        options: vec![opt("a", "A", 1), opt("b", "B", 2), opt("c", "C", 3)],
    };
    let mut q = ResolveChoiceQueue::new();
    q.enqueue(["c", "a"]);
    let out = resolve_player_choice(&prompt, ResolveChoiceSource::ScriptedOnly, &mut q)
        .map_err(|e| e.to_string())?;
    expect_eq(
        "order",
        out.selected_ids,
        vec!["c".to_owned(), "a".to_owned()],
    )?;
    Ok("order_c_a".to_owned())
}

fn res_18_serde_roundtrip_queues_and_plan() -> Result<String, String> {
    let mut tq = TargetChoiceQueue::new();
    tq.enqueue(vec![ObjectId(5), ObjectId(6)]);
    let tq_rt: TargetChoiceQueue =
        serde_json::from_str(&serde_json::to_string(&tq).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    expect_eq("tq", tq_rt, tq)?;

    let mut rq = ResolveChoiceQueue::new();
    rq.enqueue(["x", "y"]);
    let rq_rt: ResolveChoiceQueue =
        serde_json::from_str(&serde_json::to_string(&rq).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    expect_eq("rq", rq_rt, rq)?;
    Ok("serde_ok".to_owned())
}

fn res_19_ai_deterministic_across_repeated_calls() -> Result<String, String> {
    let prompt = ResolveChoicePrompt {
        prompt_id: "det".to_owned(),
        chooser: PlayerId(0),
        kind: ResolveChoiceKind::Modal { min: 2, max: 3 },
        options: vec![
            opt("o1", "One", 3),
            opt("o2", "Two", 7),
            opt("o3", "Three", 7),
            opt("o4", "Four", 1),
        ],
    };
    let mut q1 = ResolveChoiceQueue::new();
    let mut q2 = ResolveChoiceQueue::new();
    let r1 = resolve_player_choice(&prompt, ResolveChoiceSource::ScriptedOrAiFallback, &mut q1)
        .map_err(|e| e.to_string())?;
    let r2 = resolve_player_choice(&prompt, ResolveChoiceSource::ScriptedOrAiFallback, &mut q2)
        .map_err(|e| e.to_string())?;
    expect_eq("det", r1, r2)?;
    Ok("ai_det_ok".to_owned())
}

fn all_parity_cases() -> Vec<ParityCase> {
    vec![
        // APNAP / Range / CR 800.4a (16)
        ParityCase {
            id: "apnap-01",
            category: "apnap",
            run: apnap_01_four_player_active_p0,
        },
        ParityCase {
            id: "apnap-02",
            category: "apnap",
            run: apnap_02_four_player_active_p2_wraps_ring,
        },
        ParityCase {
            id: "apnap-03",
            category: "apnap",
            run: apnap_03_active_p3_resolves_p2_first,
        },
        ParityCase {
            id: "apnap-04",
            category: "apnap",
            run: apnap_04_same_controller_default_hint_order,
        },
        ParityCase {
            id: "apnap-05",
            category: "apnap",
            run: apnap_05_same_controller_scripted_permutation,
        },
        ParityCase {
            id: "apnap-06",
            category: "apnap",
            run: apnap_06_multi_player_with_custom_permutations,
        },
        ParityCase {
            id: "apnap-07",
            category: "apnap",
            run: apnap_07_unique_monotonic_stack_object_ids,
        },
        ParityCase {
            id: "apnap-08",
            category: "apnap",
            run: apnap_08_eliminated_player_triggers_skipped,
        },
        ParityCase {
            id: "apnap-09",
            category: "apnap",
            run: apnap_09_cr800_4a_leaving_player_cleanup_preserves_lifo,
        },
        ParityCase {
            id: "apnap-10",
            category: "apnap",
            run: apnap_10_cr800_4a_cleanup_multiple_items_same_player,
        },
        ParityCase {
            id: "apnap-11",
            category: "apnap",
            run: apnap_11_range_all_includes_every_active_seat,
        },
        ParityCase {
            id: "apnap-12",
            category: "apnap",
            run: apnap_12_range_limited_one_excludes_opposite_seat,
        },
        ParityCase {
            id: "apnap-13",
            category: "apnap",
            run: apnap_13_range_shrinks_when_neighbor_eliminated,
        },
        ParityCase {
            id: "apnap-14",
            category: "apnap",
            run: apnap_14_pod_triggers_filtered_by_range_one,
        },
        ParityCase {
            id: "apnap-15",
            category: "apnap",
            run: apnap_15_empty_trigger_batch_leaves_stack_empty,
        },
        ParityCase {
            id: "apnap-16",
            category: "apnap",
            run: apnap_16_range_limited_zero_self_only,
        },
        // Activation targeting (19)
        ParityCase {
            id: "tgt-01",
            category: "targeting",
            run: tgt_01_legal_single_creature,
        },
        ParityCase {
            id: "tgt-02",
            category: "targeting",
            run: tgt_02_legal_targets_filters_category,
        },
        ParityCase {
            id: "tgt-03",
            category: "targeting",
            run: tgt_03_rejects_illegal_category_with_rollback,
        },
        ParityCase {
            id: "tgt-04",
            category: "targeting",
            run: tgt_04_controller_you_allows_own,
        },
        ParityCase {
            id: "tgt-05",
            category: "targeting",
            run: tgt_05_controller_you_rejects_opponent,
        },
        ParityCase {
            id: "tgt-06",
            category: "targeting",
            run: tgt_06_controller_opponent_allows_opponent,
        },
        ParityCase {
            id: "tgt-07",
            category: "targeting",
            run: tgt_07_controller_opponent_rejects_own,
        },
        ParityCase {
            id: "tgt-08",
            category: "targeting",
            run: tgt_08_hexproof_blocks_opponent,
        },
        ParityCase {
            id: "tgt-09",
            category: "targeting",
            run: tgt_09_hexproof_allows_controller,
        },
        ParityCase {
            id: "tgt-10",
            category: "targeting",
            run: tgt_10_shroud_blocks_controller_and_opponent,
        },
        ParityCase {
            id: "tgt-11",
            category: "targeting",
            run: tgt_11_protection_blocks_source,
        },
        ParityCase {
            id: "tgt-12",
            category: "targeting",
            run: tgt_12_multi_target_distinct_succeeds,
        },
        ParityCase {
            id: "tgt-13",
            category: "targeting",
            run: tgt_13_multi_target_duplicate_rejected,
        },
        ParityCase {
            id: "tgt-14",
            category: "targeting",
            run: tgt_14_multi_target_allow_repeat_when_disabled,
        },
        ParityCase {
            id: "tgt-15",
            category: "targeting",
            run: tgt_15_too_few_targets_rejected,
        },
        ParityCase {
            id: "tgt-16",
            category: "targeting",
            run: tgt_16_too_many_targets_rejected,
        },
        ParityCase {
            id: "tgt-17",
            category: "targeting",
            run: tgt_17_unknown_target_id_rejected,
        },
        ParityCase {
            id: "tgt-18",
            category: "targeting",
            run: tgt_18_missing_queued_choice_fails_loudly,
        },
        ParityCase {
            id: "tgt-19",
            category: "targeting",
            run: tgt_19_optional_zero_target_allowed,
        },
        // Resolve choices + AI fallback (19)
        ParityCase {
            id: "res-01",
            category: "resolve_choice",
            run: res_01_scripted_pick_one,
        },
        ParityCase {
            id: "res-02",
            category: "resolve_choice",
            run: res_02_scripted_modal_two,
        },
        ParityCase {
            id: "res-03",
            category: "resolve_choice",
            run: res_03_optional_yes_no_scripted,
        },
        ParityCase {
            id: "res-04",
            category: "resolve_choice",
            run: res_04_sacrifice_permanent_prompt,
        },
        ParityCase {
            id: "res-05",
            category: "resolve_choice",
            run: res_05_discard_card_prompt,
        },
        ParityCase {
            id: "res-06",
            category: "resolve_choice",
            run: res_06_ai_tie_break_ascending_id,
        },
        ParityCase {
            id: "res-07",
            category: "resolve_choice",
            run: res_07_ai_modal_picks_top_scores_with_tie_break,
        },
        ParityCase {
            id: "res-08",
            category: "resolve_choice",
            run: res_08_ai_handles_negative_scores,
        },
        ParityCase {
            id: "res-09",
            category: "resolve_choice",
            run: res_09_strict_scripted_only_fails_when_missing,
        },
        ParityCase {
            id: "res-10",
            category: "resolve_choice",
            run: res_10_unknown_option_rejected,
        },
        ParityCase {
            id: "res-11",
            category: "resolve_choice",
            run: res_11_duplicate_option_rejected,
        },
        ParityCase {
            id: "res-12",
            category: "resolve_choice",
            run: res_12_invalid_selection_count_too_few,
        },
        ParityCase {
            id: "res-13",
            category: "resolve_choice",
            run: res_13_invalid_selection_count_too_many,
        },
        ParityCase {
            id: "res-14",
            category: "resolve_choice",
            run: res_14_empty_options_rejected,
        },
        ParityCase {
            id: "res-15",
            category: "resolve_choice",
            run: res_15_scripted_queue_fifo_then_ai_fallback,
        },
        ParityCase {
            id: "res-16",
            category: "resolve_choice",
            run: res_16_modal_variable_range_accepts_zero,
        },
        ParityCase {
            id: "res-17",
            category: "resolve_choice",
            run: res_17_scripted_choice_preserves_order,
        },
        ParityCase {
            id: "res-18",
            category: "resolve_choice",
            run: res_18_serde_roundtrip_queues_and_plan,
        },
        ParityCase {
            id: "res-19",
            category: "resolve_choice",
            run: res_19_ai_deterministic_across_repeated_calls,
        },
    ]
}

fn execute_suite() -> ParitySummary {
    let cases = all_parity_cases();
    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut failures = Vec::new();
    let mut transcript = String::new();

    for case in &cases {
        match (case.run)() {
            Ok(detail) => {
                passed += 1;
                transcript.push_str(case.id);
                transcript.push(':');
                transcript.push_str(case.category);
                transcript.push(':');
                transcript.push_str(&detail);
                transcript.push('\n');
            }
            Err(err) => {
                failed += 1;
                failures.push(format!("{} ({}): {err}", case.id, case.category));
            }
        }
    }

    ParitySummary {
        total: cases.len(),
        passed,
        failed,
        failures,
        digest: fnv1a_64_str(&transcript),
    }
}

#[test]
fn g151_apnap_and_choices_54_parity_scenarios_pass_deterministically() {
    let run1 = execute_suite();
    let run2 = execute_suite();
    assert!(
        run1.total >= 50,
        "expected >= 50 scenarios, got {}",
        run1.total
    );
    assert_eq!(run1.failed, 0, "failures: {:?}", run1.failures);
    assert_eq!(run1.total, 54);
    assert_eq!(run1.passed, 54);
    assert_eq!(run2.failed, 0, "failures: {:?}", run2.failures);
    assert_eq!(
        run1.digest, run2.digest,
        "parity digest must repeat cleanly"
    );
    println!(
        "G151_4_STATS total={} passed={} failed={} digest={:016x}",
        run1.total, run1.passed, run1.failed, run1.digest
    );
}

#[test]
fn g151_apnap_and_choices_negative_mismatch_diagnostics_fail_loudly() {
    // 1. APNAP order mismatch is reported loudly.
    let e1 = expect_eq(
        "apnap_order",
        vec![PlayerId(3), PlayerId(2)],
        vec![PlayerId(0), PlayerId(1)],
    )
    .unwrap_err();
    assert!(e1.contains("MISMATCH[apnap_order]"));

    // 2. Illegal hexproof target expectation mismatch is caught loudly.
    let cands = vec![cand_prot(
        5,
        1,
        TargetCategory::Creature,
        TargetProtectionFlags {
            hexproof: true,
            shroud: false,
            protected_from_source: false,
        },
    )];
    let mut tq = TargetChoiceQueue::new();
    tq.enqueue(vec![ObjectId(5)]);
    let res = choose_targets_on_activate(
        PlayerId(0),
        &cands,
        &creature_constraint(ControllerFilter::Any, 1, 1),
        &mut tq,
    );
    let e2 = expect_true("hexproof_should_not_pass", res.is_ok()).unwrap_err();
    assert!(e2.contains("MISMATCH[hexproof_should_not_pass]"));

    // 3. Missing scripted choice under ScriptedOnly must never silently pass.
    let prompt = ResolveChoicePrompt {
        prompt_id: "strict".to_owned(),
        chooser: PlayerId(0),
        kind: ResolveChoiceKind::PickOneOption,
        options: vec![opt("x", "X", 10)],
    };
    let mut rq = ResolveChoiceQueue::new();
    let r = resolve_player_choice(&prompt, ResolveChoiceSource::ScriptedOnly, &mut rq);
    let e3 = expect_true("strict_should_not_fallback", r.is_ok()).unwrap_err();
    assert!(e3.contains("MISMATCH[strict_should_not_fallback]"));
}
