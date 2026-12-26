//! Integration tests for `ef-recursive-subgame-engine`.

use std::collections::BTreeMap;

use ef_recursive_subgame_engine::{
    COMMANDER_STARTING_LIFE, COMMANDER_TAX_PER_CAST, CardDefId, LETHAL_COMMANDER_DAMAGE,
    LossPenalty, MAX_SUBGAME_DEPTH, ObjectId, PlayerId, RecursiveSubgameEngine, SideboardCard,
    StackItemKind, SubgameConfig, SubgameEngineError, SubgameOriginKind, SubgameOutcome,
    WishRejectionReason, ZoneKind, apply_life_penalty, compute_life_loss,
    run_recursive_subgame_showcase, run_recursive_subgame_showcase_json,
};

#[test]
fn root_pod_initialization_and_validation() {
    let engine = RecursiveSubgameEngine::new_commander_pod_4p("Pod Alpha").expect("4p pod");
    assert_eq!(engine.current_depth(), 0);
    assert_eq!(engine.active_scope().seat_order.len(), 4);
    for pid in [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)] {
        let p = engine.active_scope().players.get(&pid).expect("player");
        assert_eq!(p.life, COMMANDER_STARTING_LIFE);
        assert_eq!(p.zones.command.len(), 1);
        assert_eq!(p.zones.library.len(), 11);
    }

    assert!(matches!(
        RecursiveSubgameEngine::new_root(
            "Solo",
            vec![PlayerId(1)],
            40,
            BTreeMap::new(),
            BTreeMap::new()
        ),
        Err(SubgameEngineError::InsufficientPlayers {
            min_players: 2,
            actual: 1
        })
    ));

    assert!(matches!(
        RecursiveSubgameEngine::new_root(
            "Dup",
            vec![PlayerId(1), PlayerId(1)],
            40,
            BTreeMap::new(),
            BTreeMap::new()
        ),
        Err(SubgameEngineError::DuplicatePlayer {
            player: PlayerId(1)
        })
    ));

    assert!(matches!(
        RecursiveSubgameEngine::new_root(
            "BadLife",
            vec![PlayerId(1), PlayerId(2)],
            0,
            BTreeMap::new(),
            BTreeMap::new()
        ),
        Err(SubgameEngineError::InvalidConfig { .. })
    ));
}

#[test]
fn enter_full_depth_0_through_4() {
    let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("Deep Nest").expect("4p pod");
    let mut seen_ids = vec![engine.active_scope().subgame_id];

    for expected_depth in 1..=MAX_SUBGAME_DEPTH {
        let id = engine
            .enter_subgame(SubgameConfig::shahrazad(
                40 - (expected_depth as i32) * 5,
                format!("Shahrazad #{expected_depth}"),
            ))
            .expect("depth within cap");
        assert_eq!(engine.current_depth(), expected_depth);
        assert_eq!(engine.suspended_parents().len(), expected_depth);
        assert!(!seen_ids.contains(&id));
        seen_ids.push(id);
    }
    assert_eq!(MAX_SUBGAME_DEPTH, 4);
    assert_eq!(seen_ids.len(), 5);
}

#[test]
fn reject_depth_5_hard_cap_fail_closed() {
    let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("Cap Test").expect("4p pod");
    for d in 1..=4 {
        let _ = engine
            .enter_subgame(SubgameConfig::shahrazad(20, format!("Layer {d}")))
            .expect("push depth");
    }
    let digest_at_4 = engine.active_digest();

    let err = engine
        .enter_subgame(SubgameConfig::shahrazad(20, "Layer 5 Forbidden"))
        .expect_err("depth 5 must fail closed");
    assert_eq!(
        err,
        SubgameEngineError::DepthCapExceeded {
            current_depth: 4,
            max_depth: 4
        }
    );
    assert_eq!(engine.current_depth(), 4);
    assert_eq!(engine.active_digest(), digest_at_4);
}

#[test]
fn reject_invalid_max_depth_above_hard_limit() {
    let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("Bad Cap").expect("4p pod");
    let mut cfg = SubgameConfig::shahrazad(40, "Over-Limit");
    cfg.max_depth = MAX_SUBGAME_DEPTH + 1;
    let err = engine
        .enter_subgame(cfg)
        .expect_err("max_depth > 4 must be rejected");
    assert_eq!(
        err,
        SubgameEngineError::InvalidMaxDepthConfig {
            requested: 5,
            hard_limit: 4
        }
    );
}

#[test]
fn commander_tax_isolated_across_all_depths() {
    let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("Tax Isolation").expect("4p");
    let p1 = PlayerId(1);
    let c1 = ObjectId(1001);

    // Depth 0: cast twice -> tax 4.
    assert_eq!(
        engine.record_commander_cast(p1, c1).expect("d0 c1"),
        COMMANDER_TAX_PER_CAST
    );
    assert_eq!(
        engine.record_commander_cast(p1, c1).expect("d0 c2"),
        COMMANDER_TAX_PER_CAST * 2
    );

    // Enter depth 1..=4, verify tax resets to 0 on entry and cast distinct counts.
    for d in 1..=4 {
        let _ = engine
            .enter_subgame(SubgameConfig::shahrazad(40, format!("Sub {d}")))
            .expect("enter");
        assert_eq!(engine.active_scope().commander_scope.commander_tax(c1), 0);
        for _ in 0..d {
            let _ = engine.record_commander_cast(p1, c1).expect("cast");
        }
        assert_eq!(
            engine.active_scope().commander_scope.commander_tax(c1),
            (d as u32) * COMMANDER_TAX_PER_CAST
        );
    }

    // Unwind back verifying every suspended depth kept its exact cast count.
    for expected_parent_casts in (0..=3).rev() {
        let report = engine
            .resolve_current_subgame(SubgameOutcome::Winner {
                winner: p1,
                losers: vec![PlayerId(2), PlayerId(3), PlayerId(4)],
            })
            .expect("unwind");
        assert!(report.parent_tax_isolated);
        assert!(report.discarded_subgame_commander_casts > 0);
        let expected_tax = if expected_parent_casts == 0 {
            4 // Depth 0 had 2 casts.
        } else {
            (expected_parent_casts as u32) * COMMANDER_TAX_PER_CAST
        };
        assert_eq!(
            engine.active_scope().commander_scope.commander_tax(c1),
            expected_tax
        );
    }
}

#[test]
fn commander_damage_ledger_isolated_and_lethal_check() {
    let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("Dmg Isolation").expect("4p");
    let p2 = PlayerId(2);
    let c1 = ObjectId(1001);

    let (root_dmg, root_lethal) = engine
        .record_commander_damage(p2, c1, 10)
        .expect("root dmg");
    assert_eq!(root_dmg, 10);
    assert!(!root_lethal);

    let _ = engine
        .enter_subgame(SubgameConfig::shahrazad(40, "Sub Dmg"))
        .expect("enter");
    assert_eq!(
        engine
            .active_scope()
            .commander_scope
            .combat_damage_dealt(p2, c1),
        0
    );

    // Deal lethal commander damage (21) inside subgame.
    let (sub_dmg, sub_lethal) = engine
        .record_commander_damage(p2, c1, LETHAL_COMMANDER_DAMAGE)
        .expect("sub lethal");
    assert_eq!(sub_dmg, 21);
    assert!(sub_lethal);
    assert_eq!(
        engine
            .active_scope()
            .commander_scope
            .lethal_commander_damage(p2),
        Some((c1, 21))
    );

    let report = engine
        .resolve_current_subgame(SubgameOutcome::Winner {
            winner: PlayerId(1),
            losers: vec![p2, PlayerId(3), PlayerId(4)],
        })
        .expect("unwind");
    assert!(report.parent_damage_isolated);
    assert_eq!(report.discarded_subgame_commander_damage, 21);
    // Root still has only 10 damage (non-lethal).
    assert_eq!(
        engine
            .active_scope()
            .commander_scope
            .combat_damage_dealt(p2, c1),
        10
    );
    assert_eq!(
        engine
            .active_scope()
            .commander_scope
            .lethal_commander_damage(p2),
        None
    );
}

#[test]
fn zones_isolated_per_depth() {
    let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("Zones").expect("4p");
    let p1 = PlayerId(1);
    let top_card = engine.active_scope().players[&p1]
        .zones
        .library
        .last()
        .copied()
        .expect("card");
    let drawn_root = engine.draw_card(p1).expect("draw root");
    assert_eq!(drawn_root, Some(top_card));
    engine
        .move_card_in_active(p1, top_card, ZoneKind::Hand, ZoneKind::Graveyard)
        .expect("to graveyard");

    let _ = engine
        .enter_subgame(SubgameConfig::shahrazad(40, "Sub Zones"))
        .expect("enter");
    assert!(engine.active_scope().players[&p1].zones.hand.is_empty());
    assert!(
        engine.active_scope().players[&p1]
            .zones
            .graveyard
            .is_empty()
    );
    assert!(engine.active_scope().players[&p1].zones.exile.is_empty());

    let sub_card = engine.draw_card(p1).expect("draw sub").expect("some");
    engine
        .move_card_in_active(p1, sub_card, ZoneKind::Hand, ZoneKind::Exile)
        .expect("to exile");
    assert_eq!(
        engine.active_scope().players[&p1].zones.exile,
        vec![sub_card]
    );

    let _ = engine
        .resolve_current_subgame(SubgameOutcome::Winner {
            winner: p1,
            losers: vec![PlayerId(2)],
        })
        .expect("unwind");
    // Root graveyard still has `top_card`, root exile still empty, sub_card is back in library.
    let root_zones = &engine.active_scope().players[&p1].zones;
    assert_eq!(root_zones.graveyard, vec![top_card]);
    assert!(root_zones.exile.is_empty());
    assert!(root_zones.library.contains(&sub_card));
}

#[test]
fn stack_frames_isolated_per_depth() {
    let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("Stack Isolation").expect("4p");
    engine
        .push_stack_frame(
            ObjectId(500),
            PlayerId(1),
            StackItemKind::SubgameSpell,
            "Shahrazad",
            vec![],
        )
        .expect("push root");

    let _ = engine
        .enter_subgame(SubgameConfig::shahrazad(40, "Child"))
        .expect("enter");
    assert!(engine.active_scope().stack_frames.is_empty());
    assert!(matches!(
        engine.pop_stack_frame(),
        Err(SubgameEngineError::EmptyStack { depth: 1 })
    ));

    engine
        .push_stack_frame(
            ObjectId(600),
            PlayerId(2),
            StackItemKind::Spell,
            "Counterspell",
            vec![PlayerId(1)],
        )
        .expect("push child");
    assert_eq!(engine.active_scope().stack_frames.len(), 1);

    let report = engine
        .resolve_current_subgame(SubgameOutcome::Winner {
            winner: PlayerId(1),
            losers: vec![PlayerId(2)],
        })
        .expect("unwind");
    assert!(report.parent_stack_isolated);
    assert_eq!(report.discarded_subgame_stack_frames, 1);
    assert_eq!(engine.active_scope().stack_frames.len(), 1);
    assert_eq!(engine.active_scope().stack_frames[0].label, "Shahrazad");
}

#[test]
fn life_halving_math_even_odd_one_zero_and_negative() {
    let cases = [
        (40, 20, 20),
        (21, 11, 10),
        (19, 10, 9),
        (2, 1, 1),
        (1, 1, 0),
        (0, 0, 0),
        (-5, 0, -5),
    ];
    for (life, expected_loss, expected_after) in cases {
        assert_eq!(
            compute_life_loss(life, LossPenalty::HalveLifeRoundedUp),
            expected_loss,
            "loss for life={life}"
        );
        assert_eq!(
            apply_life_penalty(life, LossPenalty::HalveLifeRoundedUp),
            expected_after,
            "after for life={life}"
        );
    }
}

#[test]
fn fixed_and_none_penalties_and_negative_rejection() {
    assert_eq!(compute_life_loss(40, LossPenalty::FixedLifeLoss(7)), 7);
    assert_eq!(apply_life_penalty(40, LossPenalty::FixedLifeLoss(7)), 33);
    assert_eq!(compute_life_loss(40, LossPenalty::None), 0);
    assert_eq!(apply_life_penalty(40, LossPenalty::None), 40);

    let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("Neg Penalty").expect("4p");
    let mut cfg = SubgameConfig::shahrazad(40, "Bad Fixed");
    cfg.penalty = LossPenalty::FixedLifeLoss(-3);
    assert!(matches!(
        engine.enter_subgame(cfg),
        Err(SubgameEngineError::InvalidConfig { .. })
    ));
}

#[test]
fn life_halving_to_zero_eliminates_player_on_return() {
    let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("Lethal Halving").expect("4p");
    engine.set_player_life(PlayerId(2), 1).expect("life 1");
    engine.set_player_life(PlayerId(3), 21).expect("life 21");

    let _ = engine
        .enter_subgame(SubgameConfig::shahrazad(20, "Shahrazad"))
        .expect("enter");
    let report = engine
        .resolve_current_subgame(SubgameOutcome::Winner {
            winner: PlayerId(1),
            losers: vec![PlayerId(2), PlayerId(3), PlayerId(4)],
        })
        .expect("unwind");

    let p2_delta = report.life_changes[&PlayerId(2)];
    assert_eq!(p2_delta.before, 1);
    assert_eq!(p2_delta.loss, 1);
    assert_eq!(p2_delta.after, 0);
    assert!(p2_delta.eliminated_by_penalty);
    assert!(engine.active_scope().players[&PlayerId(2)].eliminated);

    let p3_delta = report.life_changes[&PlayerId(3)];
    assert_eq!(p3_delta.after, 10);
    assert!(!p3_delta.eliminated_by_penalty);
    assert!(!engine.active_scope().players[&PlayerId(3)].eliminated);

    assert!(!report.life_changes.contains_key(&PlayerId(1)));
    assert_eq!(engine.active_scope().players[&PlayerId(1)].life, 40);
}

#[test]
fn draw_outcome_penalizes_all_by_default_and_configurable() {
    let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("Draw Test").expect("4p");
    let _ = engine
        .enter_subgame(SubgameConfig::shahrazad(40, "Draw Default"))
        .expect("enter");
    let report = engine
        .resolve_current_subgame(SubgameOutcome::Draw {
            participants: vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)],
        })
        .expect("unwind");
    assert_eq!(report.life_changes.len(), 4);
    for pid in [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)] {
        assert_eq!(engine.active_scope().players[&pid].life, 20);
    }

    let mut no_draw_loss = SubgameConfig::shahrazad(40, "Draw Exempt");
    no_draw_loss.draw_penalizes_all = false;
    let _ = engine.enter_subgame(no_draw_loss).expect("enter");
    let report2 = engine
        .resolve_current_subgame(SubgameOutcome::Draw {
            participants: vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)],
        })
        .expect("unwind");
    assert!(report2.life_changes.is_empty());
    for pid in [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)] {
        assert_eq!(engine.active_scope().players[&pid].life, 20);
    }
}

#[test]
fn concession_outcome_penalizes_only_conceders() {
    let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("Concede").expect("4p");
    let _ = engine
        .enter_subgame(SubgameConfig::shahrazad(40, "Concede Sub"))
        .expect("enter");
    engine.concede_player(PlayerId(3)).expect("p3 concede");
    let report = engine
        .resolve_current_subgame(SubgameOutcome::Concession {
            conceded: vec![PlayerId(3), PlayerId(4)],
            survivors: vec![PlayerId(1), PlayerId(2)],
        })
        .expect("unwind");
    assert_eq!(report.life_changes.len(), 2);
    assert_eq!(engine.active_scope().players[&PlayerId(1)].life, 40);
    assert_eq!(engine.active_scope().players[&PlayerId(2)].life, 40);
    assert_eq!(engine.active_scope().players[&PlayerId(3)].life, 20);
    assert_eq!(engine.active_scope().players[&PlayerId(4)].life, 20);
}

#[test]
fn partition_outcome_exempts_multiple_winners() {
    let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("Partition").expect("4p");
    let _ = engine
        .enter_subgame(SubgameConfig::shahrazad(40, "Team Win"))
        .expect("enter");
    let report = engine
        .resolve_current_subgame(SubgameOutcome::Partition {
            winners: vec![PlayerId(1), PlayerId(4)],
            losers: vec![PlayerId(2), PlayerId(3), PlayerId(4)],
        })
        .expect("unwind");
    // Player 4 is in both winners and losers; winners take precedence.
    assert!(!report.life_changes.contains_key(&PlayerId(1)));
    assert!(!report.life_changes.contains_key(&PlayerId(4)));
    assert_eq!(report.life_changes[&PlayerId(2)].after, 20);
    assert_eq!(report.life_changes[&PlayerId(3)].after, 20);
}

#[test]
fn sideboard_wish_allows_true_sideboard_and_tracks_claim() {
    let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("Wish Valid").expect("4p");
    let p1 = PlayerId(1);
    let sb_card = ObjectId(9901);
    engine
        .register_sideboard_card(SideboardCard {
            object_id: sb_card,
            card_def: CardDefId::new("sb.relic_of_wishes"),
            name: "Relic of Wishes".to_owned(),
            owner: p1,
        })
        .expect("register");

    let _ = engine
        .enter_subgame(SubgameConfig::shahrazad(40, "Sub Wish"))
        .expect("enter");
    let claim = engine.pull_wish_card(p1, sb_card).expect("wish allowed");
    assert_eq!(claim.depth, 1);
    assert!(
        engine.active_scope().players[&p1]
            .zones
            .hand
            .contains(&sb_card)
    );

    // Duplicate wish claim rejected while active.
    assert!(matches!(
        engine.check_wish_boundary(p1, sb_card),
        Err(SubgameEngineError::SideboardBoundaryViolation {
            reason: WishRejectionReason::AlreadyInActiveSubgame,
            ..
        })
    ));

    let report = engine
        .resolve_current_subgame(SubgameOutcome::Winner {
            winner: p1,
            losers: vec![PlayerId(2)],
        })
        .expect("unwind");
    assert_eq!(report.released_wish_claims, 1);
    assert!(engine.wish_claims().is_empty());
}

#[test]
fn sideboard_wish_rejects_suspended_parent_cards() {
    let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("Wish Parent").expect("4p");
    let p1 = PlayerId(1);
    let parent_stack_card = ObjectId(7777);
    let parent_lib_card = engine.active_scope().players[&p1].zones.library[0];
    engine
        .push_stack_frame(
            parent_stack_card,
            p1,
            StackItemKind::SubgameSpell,
            "Shahrazad",
            vec![],
        )
        .expect("push");

    // Enter depth 1 and draw/exile the card in depth 1 so we isolate the parent-only check.
    let _ = engine
        .enter_subgame(SubgameConfig::shahrazad(40, "Depth 1"))
        .expect("enter");
    // Remove parent_lib_card from child's hand/lib? Even simpler, parent stack card is ONLY in parent.
    assert!(matches!(
        engine.check_wish_boundary(p1, parent_stack_card),
        Err(SubgameEngineError::SideboardBoundaryViolation {
            reason: WishRejectionReason::InSuspendedParentGame,
            ..
        })
    ));
    // Card in active child library triggers AlreadyInActiveSubgame before parent check.
    assert!(matches!(
        engine.check_wish_boundary(p1, parent_lib_card),
        Err(SubgameEngineError::SideboardBoundaryViolation {
            reason: WishRejectionReason::AlreadyInActiveSubgame,
            ..
        })
    ));
}

#[test]
fn sideboard_wish_rejects_other_player_and_unregistered_cards() {
    let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("Wish Owner").expect("4p");
    let p2_card = ObjectId(9902);
    engine
        .register_sideboard_card(SideboardCard {
            object_id: p2_card,
            card_def: CardDefId::new("sb.p2_secret"),
            name: "P2 Secret".to_owned(),
            owner: PlayerId(2),
        })
        .expect("register");

    let _ = engine
        .enter_subgame(SubgameConfig::shahrazad(40, "Sub Owner"))
        .expect("enter");
    assert!(matches!(
        engine.check_wish_boundary(PlayerId(1), p2_card),
        Err(SubgameEngineError::SideboardBoundaryViolation {
            reason: WishRejectionReason::NotOwnedByRequester,
            ..
        })
    ));
    assert!(matches!(
        engine.check_wish_boundary(PlayerId(1), ObjectId(123456)),
        Err(SubgameEngineError::SideboardBoundaryViolation {
            reason: WishRejectionReason::NotInSideboardPool,
            ..
        })
    ));
}

#[test]
fn bit_exact_parent_digest_restoration_on_full_unwind() {
    let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("Exact Digest").expect("4p");
    let initial_root_digest = engine.active_digest();

    for d in 1..=4 {
        let cfg = SubgameConfig {
            max_depth: MAX_SUBGAME_DEPTH,
            starting_life: 25,
            penalty: LossPenalty::None,
            origin_kind: SubgameOriginKind::EnterTheDungeon,
            source_spell_name: format!("Dungeon L{d}"),
            draw_penalizes_all: true,
            return_shuffle_seed: None,
        };
        let _ = engine.enter_subgame(cfg).expect("enter");
        let _ = engine
            .record_commander_cast(PlayerId(1), ObjectId(1001))
            .expect("cast");
    }

    for _ in 0..4 {
        let report = engine
            .resolve_current_subgame(SubgameOutcome::Winner {
                winner: PlayerId(1),
                losers: vec![PlayerId(2), PlayerId(3), PlayerId(4)],
            })
            .expect("unwind");
        assert!(report.parent_digest_parity_ok);
        assert_eq!(
            report.parent_digest_before,
            report.parent_digest_restored_pre_penalty
        );
        assert_eq!(
            report.parent_digest_after_penalty,
            report.parent_digest_before
        );
    }

    assert_eq!(engine.current_depth(), 0);
    assert_eq!(engine.active_digest(), initial_root_digest);
}

#[test]
fn tampered_parent_snapshot_fails_closed_with_digest_mismatch() {
    let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("Tamper").expect("4p");
    let _ = engine
        .enter_subgame(SubgameConfig::shahrazad(40, "Sub Tamper"))
        .expect("enter");

    let mut json_val: serde_json::Value =
        serde_json::from_str(&engine.to_snapshot_json().expect("ser")).expect("val");
    // Corrupt parent_digest_before inside the suspended parent frame.
    let frame = &mut json_val["suspended_parents"][0];
    frame["parent_digest_before"] = serde_json::json!(0xdead_beef_cafe_babe_u64);
    let mut tampered =
        RecursiveSubgameEngine::from_snapshot_json(&serde_json::to_string(&json_val).expect("str"))
            .expect("de");

    let err = tampered
        .resolve_current_subgame(SubgameOutcome::Winner {
            winner: PlayerId(1),
            losers: vec![PlayerId(2)],
        })
        .expect_err("tampered snapshot must fail closed");
    assert!(matches!(
        err,
        SubgameEngineError::ParentDigestMismatch {
            resolved_depth: 1,
            expected: 0xdead_beef_cafe_babe_u64,
            ..
        }
    ));
    // Suspended frame was preserved on error.
    assert_eq!(tampered.suspended_parents().len(), 1);
}

#[test]
fn optional_deterministic_shuffle_on_return() {
    let run_once = |seed: u64| {
        let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("Shuffle").expect("4p");
        let mut cfg = SubgameConfig::shahrazad(40, "Shuffled Return");
        cfg.return_shuffle_seed = Some(seed);
        let _ = engine.enter_subgame(cfg).expect("enter");
        let _ = engine
            .resolve_current_subgame(SubgameOutcome::Winner {
                winner: PlayerId(1),
                losers: vec![PlayerId(2)],
            })
            .expect("unwind");
        (
            engine.active_scope().players[&PlayerId(1)]
                .zones
                .library
                .clone(),
            engine.active_digest(),
        )
    };

    let (lib_a, dig_a) = run_once(0x4242_1337);
    let (lib_b, dig_b) = run_once(0x4242_1337);
    let (lib_c, dig_c) = run_once(0x9999_0001);
    assert_eq!(lib_a, lib_b);
    assert_eq!(dig_a, dig_b);
    assert_ne!(lib_a, lib_c);
    assert_ne!(dig_a, dig_c);
}

#[test]
fn snapshot_roundtrip_mid_nesting_preserves_full_stack_digest() {
    let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("Roundtrip").expect("4p");
    for d in 1..=3 {
        let _ = engine
            .enter_subgame(SubgameConfig::shahrazad(40, format!("L{d}")))
            .expect("enter");
        let _ = engine
            .record_commander_cast(PlayerId(2), ObjectId(2001))
            .expect("cast");
    }
    let before_digest = engine.full_stack_digest();
    let json = engine.to_snapshot_json().expect("ser");
    let mut restored = RecursiveSubgameEngine::from_snapshot_json(&json).expect("de");
    assert_eq!(restored.full_stack_digest(), before_digest);
    assert_eq!(restored.current_depth(), 3);

    // Continue to depth 4 and unwind back to 0.
    let _ = restored
        .enter_subgame(SubgameConfig::shahrazad(20, "L4"))
        .expect("enter 4");
    for _ in 0..4 {
        let r = restored
            .resolve_current_subgame(SubgameOutcome::Winner {
                winner: PlayerId(1),
                losers: vec![PlayerId(2), PlayerId(3), PlayerId(4)],
            })
            .expect("unwind");
        assert!(r.parent_digest_parity_ok);
    }
    assert_eq!(restored.current_depth(), 0);
}

#[test]
fn unwind_at_root_returns_no_active_subgame() {
    let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("Root Unwind").expect("4p");
    let err = engine
        .resolve_current_subgame(SubgameOutcome::Winner {
            winner: PlayerId(1),
            losers: vec![PlayerId(2)],
        })
        .expect_err("cannot unwind at root");
    assert_eq!(err, SubgameEngineError::NoActiveSubgame);
}

#[test]
fn showcase_api_and_json_deterministic() {
    let report_a = run_recursive_subgame_showcase().expect("showcase a");
    let report_b = run_recursive_subgame_showcase().expect("showcase b");
    assert_eq!(report_a, report_b);

    assert_eq!(report_a.max_depth_cap, 4);
    assert_eq!(report_a.max_depth_reached, 4);
    assert!(report_a.depth_5_rejected_fail_closed);
    assert!(report_a.all_parent_digests_exact);
    assert!(report_a.all_commander_scopes_isolated);
    assert!(report_a.sideboard_boundary_enforced);
    assert_eq!(report_a.unwound_frame_count, 4);
    assert_eq!(report_a.final_root_commander_tax_casts, 1);
    assert_eq!(report_a.final_root_commander_damage, 6);
    assert_eq!(report_a.halving_checks.len(), 4);

    let json_a = run_recursive_subgame_showcase_json().expect("json a");
    let json_b = run_recursive_subgame_showcase_json().expect("json b");
    assert_eq!(json_a, json_b);
    let parsed: serde_json::Value = serde_json::from_str(&json_a).expect("valid json");
    assert_eq!(parsed["max_depth_reached"], 4);
    assert_eq!(parsed["depth_5_rejected_fail_closed"], true);
}
