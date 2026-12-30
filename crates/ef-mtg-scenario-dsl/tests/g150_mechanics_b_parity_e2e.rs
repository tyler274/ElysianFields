//! Wave G150.3 parity E2E suite executing 60 scenarios across all 5 subsystems in
//! `ef_mtg_rules::g150_battle_blitz_plane`:
//! 1. Battles / Sieges (CR 310) -- 12 scenarios
//! 2. Blitz (CR 702.152) -- 12 scenarios
//! 3. Max Speed / Start Your Engines (CR 702.179) -- 12 scenarios
//! 4. Planechase Planar Deck & Chaos Die (CR 901) -- 12 scenarios
//! 5. Ordered Library Harness & Batched Rollback Scopes -- 12 scenarios
//!
//! Includes explicit negative mismatch diagnostics (zero greenwashing).

#![forbid(unsafe_code)]

use ef_mtg_rules::g150_battle_blitz_plane::{
    BatchedRollbackScope, BattleLifecycleError, BattleRegistry, BlitzError, BlitzTracker,
    MAX_SPEED, MIN_SPEED, OrderedLibraryHarness, PlanarDeckState, PlanarDieFace, PlanarError,
    PlaneCardSpec, RollbackError, SpeedError, SpeedTracker,
};
use ef_mtg_rules::planeswalker::BattleError;
use ef_mtg_rules::{ObjectId, PlayerId};

#[derive(Debug, Clone, PartialEq, Eq)]
struct SimBoard {
    life: [i32; 2],
    mana_open: u32,
    permanents: Vec<String>,
}

impl SimBoard {
    fn standard() -> Self {
        Self {
            life: [20, 20],
            mana_open: 4,
            permanents: vec!["Plains".to_owned(), "Mountain".to_owned()],
        }
    }
}

fn sample_planes() -> Vec<PlaneCardSpec> {
    vec![
        PlaneCardSpec::new_plane(
            "Belobog Foundry",
            "static_artifact_discount",
            "chaos_forge_token",
        ),
        PlaneCardSpec::new_plane(
            "Penacony Grand Lobby",
            "static_treasure_etb",
            "chaos_draw_two",
        ),
        PlaneCardSpec::new_phenomenon("Astral Drift Event", "phenom_blink_board"),
        PlaneCardSpec::new_plane(
            "Xianzhou Cloud Dock",
            "static_flyers_haste",
            "chaos_bounce_one",
        ),
    ]
}

#[test]
fn executes_12_battle_siege_parity_scenarios() {
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut passed = 0usize;

    // 1. Standard Siege registration succeeds with defense counters.
    let mut reg = BattleRegistry::new();
    let entry = reg
        .register_siege(
            ObjectId(1),
            p0,
            p1,
            5,
            "Invasion of Zendikar",
            "Awakened Skyclave",
        )
        .expect("register siege");
    assert_eq!(entry.state.defense_counters, 5);
    assert_eq!(entry.state.protector, p1);
    assert!(!entry.exiled_on_defeat);
    passed += 1;

    // 2. Rejects protector == controller (CR 310.11a).
    assert_eq!(
        reg.register_siege(ObjectId(2), p0, p0, 4, "Bad Siege", "Back"),
        Err(BattleLifecycleError::Core(
            BattleError::ProtectorMatchesController {
                controller: p0,
                protector: p0,
            }
        ))
    );
    passed += 1;

    // 3. Rejects duplicate Battle ObjectId.
    assert_eq!(
        reg.register_siege(ObjectId(1), p0, p1, 3, "Dup", "Back"),
        Err(BattleLifecycleError::DuplicateBattle(ObjectId(1)))
    );
    passed += 1;

    // 4. Rejects protector attacking own Battle (CR 310.8a).
    assert_eq!(
        reg.apply_combat_damage(ObjectId(1), p1, 2),
        Err(BattleLifecycleError::ProtectorCannotAttack {
            object_id: ObjectId(1),
            protector: p1,
        })
    );
    passed += 1;

    // 5. Partial combat damage reduces defense without defeating.
    let out = reg
        .apply_combat_damage(ObjectId(1), p0, 2)
        .expect("combat dmg");
    assert_eq!(out.previous_defense, 5);
    assert_eq!(out.remaining_defense, 3);
    assert!(!out.triggered_flip_cast);
    passed += 1;

    // 6. Rejects casting transformed backside before defeat.
    assert_eq!(
        reg.cast_transformed_backside(ObjectId(1)),
        Err(BattleLifecycleError::NotDefeated {
            object_id: ObjectId(1),
            remaining_defense: 3,
        })
    );
    passed += 1;

    // 7. Reassigns Siege protector to another opponent (multiplayer pod).
    reg.change_protector(ObjectId(1), p2)
        .expect("change protector");
    assert_eq!(reg.get(ObjectId(1)).expect("battle").state.protector, p2);
    passed += 1;

    // 8. Rejects reassigning protector to controller.
    assert_eq!(
        reg.change_protector(ObjectId(1), p0),
        Err(BattleLifecycleError::Core(
            BattleError::ProtectorMatchesController {
                controller: p0,
                protector: p0,
            }
        ))
    );
    passed += 1;

    // 9. Non-combat lethal damage defeats Battle, exiles it, and flags flip cast.
    let lethal = reg
        .apply_noncombat_damage(ObjectId(1), 5)
        .expect("spell dmg");
    assert_eq!(lethal.remaining_defense, 0);
    assert!(lethal.triggered_flip_cast);
    let after = reg.get(ObjectId(1)).expect("defeated");
    assert!(after.exiled_on_defeat);
    assert_eq!(after.combat_damage_taken, 2);
    assert_eq!(after.noncombat_damage_taken, 5);
    passed += 1;

    // 10. Rejects further damage or protector change after exile-on-defeat.
    assert_eq!(
        reg.apply_noncombat_damage(ObjectId(1), 1),
        Err(BattleLifecycleError::AlreadyExiled(ObjectId(1)))
    );
    assert_eq!(
        reg.change_protector(ObjectId(1), p1),
        Err(BattleLifecycleError::AlreadyExiled(ObjectId(1)))
    );
    passed += 1;

    // 11. Casting transformed backside succeeds under owner/controller.
    let flip = reg
        .cast_transformed_backside(ObjectId(1))
        .expect("cast backside");
    assert_eq!(flip.controller, p0);
    assert_eq!(flip.back_face_name, "Awakened Skyclave");
    assert!(flip.exiled_from_battlefield);
    passed += 1;

    // 12. Rejects double-casting backside and unknown battle lookups.
    assert_eq!(
        reg.cast_transformed_backside(ObjectId(1)),
        Err(BattleLifecycleError::BackFaceAlreadyCast(ObjectId(1)))
    );
    assert_eq!(
        reg.cast_transformed_backside(ObjectId(99)),
        Err(BattleLifecycleError::UnknownBattle(ObjectId(99)))
    );
    // Serde round-trip check.
    let json = serde_json::to_string(&reg).expect("serialize battles");
    let decoded: BattleRegistry = serde_json::from_str(&json).expect("deserialize battles");
    assert_eq!(decoded, reg);
    passed += 1;

    assert_eq!(passed, 12);
}

#[test]
fn executes_12_blitz_parity_scenarios() {
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    let mut tracker = BlitzTracker::new();
    let mut passed = 0usize;

    // 1. Registering blitzed creature grants haste and queues sacrifice.
    let entry = tracker
        .register_blitzed(ObjectId(10), p0, 2)
        .expect("blitz");
    assert!(entry.haste_granted);
    assert!(entry.marker.sacrifice_at_end_step);
    assert!(entry.marker.draw_on_death);
    passed += 1;

    // 2. has_haste reflects live status.
    assert!(tracker.has_haste(ObjectId(10)));
    assert!(!tracker.has_haste(ObjectId(999)));
    passed += 1;

    // 3. Rejects duplicate registration for same ObjectId.
    assert_eq!(
        tracker.register_blitzed(ObjectId(10), p0, 2),
        Err(BlitzError::DuplicateBlitzedPermanent(ObjectId(10)))
    );
    passed += 1;

    // 4. Register second blitzed creature for p0 and one for p1.
    let _ = tracker
        .register_blitzed(ObjectId(11), p0, 2)
        .expect("blitz 11");
    let _ = tracker
        .register_blitzed(ObjectId(12), p1, 2)
        .expect("blitz 12");
    assert_eq!(tracker.active_count(), 3);
    passed += 1;

    // 5. Creature dying to removal before end step fires draw trigger once.
    let death = tracker.record_permanent_dies(ObjectId(10)).expect("dies");
    assert!(death.draw_card_triggered);
    assert_eq!(death.controller, p0);
    assert!(!tracker.has_haste(ObjectId(10)));
    passed += 1;

    // 6. Double-death report does not double-fire draw trigger.
    let dup_death = tracker
        .record_permanent_dies(ObjectId(10))
        .expect("dup die");
    assert!(!dup_death.draw_card_triggered);
    passed += 1;

    // 7. End step sacrifices only active_player's living blitzed permanents.
    let end = tracker.resolve_end_step_sacrifices(p0, 2);
    assert_eq!(end.sacrificed_ids, vec![ObjectId(11)]);
    assert_eq!(end.draw_triggers, vec![p0]);
    passed += 1;

    // 8. Opponent's blitzed creature remains active across p0's end step.
    assert!(tracker.has_haste(ObjectId(12)));
    assert_eq!(tracker.active_count(), 1);
    passed += 1;

    // 9. Re-running p0's end step is idempotent (zero duplicate sacs/draws).
    let end_again = tracker.resolve_end_step_sacrifices(p0, 2);
    assert!(end_again.sacrificed_ids.is_empty());
    assert!(end_again.draw_triggers.is_empty());
    passed += 1;

    // 10. Non-death leave (exile/bounce) prevents dies-draw and end-step sac.
    let _ = tracker
        .register_blitzed(ObjectId(13), p1, 3)
        .expect("blitz 13");
    tracker
        .record_left_battlefield_non_death(ObjectId(13))
        .expect("exile");
    let no_draw = tracker
        .record_permanent_dies(ObjectId(13))
        .expect("post-exile");
    assert!(!no_draw.draw_card_triggered);
    passed += 1;

    // 11. p1 end step sacrifices only living ObjectId(12), skipping exiled ObjectId(13).
    let end_p1 = tracker.resolve_end_step_sacrifices(p1, 3);
    assert_eq!(end_p1.sacrificed_ids, vec![ObjectId(12)]);
    assert_eq!(end_p1.draw_triggers, vec![p1]);
    assert_eq!(tracker.active_count(), 0);
    passed += 1;

    // 12. Unknown permanent errors + serde round-trip.
    assert_eq!(
        tracker.record_permanent_dies(ObjectId(404)),
        Err(BlitzError::UnknownBlitzedPermanent(ObjectId(404)))
    );
    let json = serde_json::to_string(&tracker).expect("serialize blitz");
    let decoded: BlitzTracker = serde_json::from_str(&json).expect("deserialize blitz");
    assert_eq!(decoded, tracker);
    passed += 1;

    assert_eq!(passed, 12);
}

#[test]
fn executes_12_max_speed_parity_scenarios() {
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    let mut speed = SpeedTracker::new();
    let mut passed = 0usize;

    // 1. Before Start Your Engines, player has no speed and cannot trigger loss updates.
    assert_eq!(speed.speed_of(p0), None);
    assert_eq!(
        speed.record_opponent_life_loss(p0, 1, 2),
        Err(SpeedError::NotStarted(p0))
    );
    passed += 1;

    // 2. Starting engines initializes speed to MIN_SPEED (1).
    assert_eq!(speed.start_your_engines(p0), MIN_SPEED);
    assert!(!speed.has_max_speed(p0));
    passed += 1;

    // 3. Re-starting engines is idempotent and does not reset higher speed.
    let s1 = speed.record_opponent_life_loss(p0, 1, 1).expect("t1 loss");
    assert!(s1.incremented);
    assert_eq!(s1.previous, 1);
    assert_eq!(s1.current, 2);
    assert_eq!(speed.start_your_engines(p0), 2);
    passed += 1;

    // 4. Second opponent life loss on same turn does NOT increment speed again.
    let s1_dup = speed.record_opponent_life_loss(p0, 1, 5).expect("t1 dup");
    assert!(!s1_dup.incremented);
    assert!(s1_dup.already_triggered_this_turn);
    assert_eq!(s1_dup.current, 2);
    passed += 1;

    // 5. Zero life loss is a no-op and does not consume turn trigger.
    let zero = speed.record_opponent_life_loss(p0, 2, 0).expect("t2 zero");
    assert!(!zero.incremented);
    assert!(!zero.already_triggered_this_turn);
    assert_eq!(zero.current, 2);
    passed += 1;

    // 6. Turn 2 positive life loss advances speed 2 -> 3.
    let s2 = speed.record_opponent_life_loss(p0, 2, 3).expect("t2 loss");
    assert!(s2.incremented);
    assert_eq!(s2.current, 3);
    assert!(!s2.reached_max_speed);
    passed += 1;

    // 7. Threshold checks accurately reflect speed 3 vs MAX_SPEED (4).
    assert!(speed.meets_threshold(p0, 3));
    assert!(!speed.meets_threshold(p0, MAX_SPEED));
    passed += 1;

    // 8. Turn 3 advances speed 3 -> 4 and unlocks Max Speed!
    let s3 = speed.record_opponent_life_loss(p0, 3, 1).expect("t3 loss");
    assert!(s3.incremented);
    assert_eq!(s3.current, MAX_SPEED);
    assert!(s3.reached_max_speed);
    assert!(speed.has_max_speed(p0));
    passed += 1;

    // 9. Turn 4 life loss stays clamped at MAX_SPEED (4).
    let s4 = speed.record_opponent_life_loss(p0, 4, 10).expect("t4 loss");
    assert!(!s4.incremented);
    assert_eq!(s4.current, MAX_SPEED);
    assert!(s4.reached_max_speed);
    passed += 1;

    // 10. Player p1 speed tracks independently from p0.
    assert_eq!(speed.speed_of(p1), None);
    let _ = speed.start_your_engines(p1);
    assert_eq!(speed.speed_of(p1), Some(MIN_SPEED));
    assert!(speed.has_max_speed(p0));
    assert!(!speed.has_max_speed(p1));
    passed += 1;

    // 11. Manual reset_turn_trigger allows incrementing after explicit turn boundary hook.
    speed.reset_turn_trigger(p1);
    let p1_inc = speed.record_opponent_life_loss(p1, 4, 2).expect("p1 inc");
    assert!(p1_inc.incremented);
    assert_eq!(p1_inc.current, 2);
    passed += 1;

    // 12. Serde round-trip preserves exact state.
    let json = serde_json::to_string(&speed).expect("serialize speed");
    let decoded: SpeedTracker = serde_json::from_str(&json).expect("deserialize speed");
    assert_eq!(decoded, speed);
    passed += 1;

    assert_eq!(passed, 12);
}

#[test]
fn executes_12_planechase_parity_scenarios() {
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    let mut passed = 0usize;

    // 1. Rolling before entering any plane fails cleanly.
    let mut empty = PlanarDeckState::new(Vec::new(), 42);
    assert_eq!(empty.planeswalk(), Err(PlanarError::EmptyPlanarDeck));
    assert_eq!(empty.roll_planar_die(p0), Err(PlanarError::NoActivePlane));
    passed += 1;

    // 2. First planeswalk reveals top plane with static effect active.
    let mut deck = PlanarDeckState::new(sample_planes(), 1337);
    let w1 = deck.planeswalk().expect("walk 1");
    assert_eq!(w1.left_plane, None);
    assert_eq!(w1.entered_plane, "Belobog Foundry");
    assert_eq!(w1.static_effect_id, "static_artifact_discount");
    assert!(!w1.is_phenomenon);
    assert_eq!(deck.deck_len(), 3);
    passed += 1;

    // 3. First roll of turn is free (0 mana).
    deck.queue_next_die_face(PlanarDieFace::Blank);
    let r1 = deck.roll_planar_die(p0).expect("roll 1");
    assert_eq!(r1.face, PlanarDieFace::Blank);
    assert_eq!(r1.mana_cost_paid, 0);
    assert!(r1.planeswalked.is_none());
    assert!(r1.chaos_trigger_id.is_none());
    passed += 1;

    // 4. Second roll costs 1 generic mana and fires active plane's Chaos trigger.
    deck.queue_next_die_face(PlanarDieFace::Chaos);
    let r2 = deck.roll_planar_die(p0).expect("roll 2");
    assert_eq!(r2.face, PlanarDieFace::Chaos);
    assert_eq!(r2.mana_cost_paid, 1);
    assert_eq!(r2.chaos_trigger_id.as_deref(), Some("chaos_forge_token"));
    assert_eq!(deck.chaos_history().len(), 1);
    passed += 1;

    // 5. Third roll costs 2 generic mana and planeswalks to next plane.
    deck.queue_next_die_face(PlanarDieFace::Planeswalk);
    let r3 = deck.roll_planar_die(p0).expect("roll 3");
    assert_eq!(r3.mana_cost_paid, 2);
    let walk = r3.planeswalked.expect("planeswalked");
    assert_eq!(walk.left_plane.as_deref(), Some("Belobog Foundry"));
    assert_eq!(walk.entered_plane, "Penacony Grand Lobby");
    passed += 1;

    // 6. begin_new_turn resets roll cost back to 0.
    deck.begin_new_turn();
    assert_eq!(deck.rolls_this_turn(), 0);
    deck.queue_next_die_face(PlanarDieFace::Chaos);
    let r4 = deck.roll_planar_die(p1).expect("roll 4");
    assert_eq!(r4.mana_cost_paid, 0);
    assert_eq!(r4.chaos_trigger_id.as_deref(), Some("chaos_draw_two"));
    passed += 1;

    // 7. Planeswalking onto a Phenomenon sets is_phenomenon = true.
    let w3 = deck.planeswalk().expect("walk phenomenon");
    assert_eq!(w3.entered_plane, "Astral Drift Event");
    assert!(w3.is_phenomenon);
    passed += 1;

    // 8. Full rotation wraps back to the first plane on bottom.
    let w4 = deck.planeswalk().expect("walk 4");
    assert_eq!(w4.entered_plane, "Xianzhou Cloud Dock");
    let w5 = deck.planeswalk().expect("walk 5");
    assert_eq!(w5.entered_plane, "Belobog Foundry");
    assert_eq!(deck.walk_count(), 5);
    passed += 1;

    // 9. Deterministic seeded die rolls match bit-for-bit across runs.
    let mut a = PlanarDeckState::new(sample_planes(), 999_999);
    let mut b = PlanarDeckState::new(sample_planes(), 999_999);
    let _ = a.planeswalk();
    let _ = b.planeswalk();
    let seq_a: Vec<PlanarDieFace> = (0..16)
        .map(|_| a.roll_planar_die(p0).expect("a").face)
        .collect();
    let seq_b: Vec<PlanarDieFace> = (0..16)
        .map(|_| b.roll_planar_die(p0).expect("b").face)
        .collect();
    assert_eq!(seq_a, seq_b);
    passed += 1;

    // 10. Distinct seeds diverge on die roll sequences.
    let mut c = PlanarDeckState::new(sample_planes(), 1);
    let _ = c.planeswalk();
    let seq_c: Vec<PlanarDieFace> = (0..16)
        .map(|_| c.roll_planar_die(p0).expect("c").face)
        .collect();
    assert_ne!(seq_a, seq_c);
    passed += 1;

    // 11. Chaos history tracks exact roller attribution.
    assert_eq!(
        deck.chaos_history()[0],
        (p0, "chaos_forge_token".to_owned())
    );
    assert_eq!(deck.chaos_history()[1], (p1, "chaos_draw_two".to_owned()));
    passed += 1;

    // 12. Serde round-trip preserves active plane, deck order, and roll count.
    let json = serde_json::to_string(&deck).expect("serialize planar");
    let decoded: PlanarDeckState = serde_json::from_str(&json).expect("deserialize planar");
    assert_eq!(decoded, deck);
    passed += 1;

    assert_eq!(passed, 12);
}

#[test]
fn executes_12_ordered_library_and_batched_rollback_parity_scenarios() {
    let p0 = PlayerId(0);
    let mut lib = OrderedLibraryHarness::new();
    let mut passed = 0usize;

    // 1. Exact top-to-bottom initialization and assertion.
    lib.init_top_to_bottom(
        p0,
        ["Brainstorm", "Fetchland", "Bolt", "Island", "Counterspell"],
    );
    lib.assert_top_order(p0, &["Brainstorm", "Fetchland", "Bolt"])
        .expect("top ok");
    passed += 1;

    // 2. Exact bottom order assertion (top-to-bottom ending at very bottom).
    lib.assert_bottom_order(p0, &["Island", "Counterspell"])
        .expect("bottom ok");
    passed += 1;

    // 3. Negative top-order mismatch diagnostic reports exact first_diff_index.
    let top_err = lib
        .assert_top_order(p0, &["Brainstorm", "WRONG", "Bolt"])
        .expect_err("mismatch");
    assert_eq!(top_err.first_diff_index, Some(1));
    assert_eq!(top_err.edge, "top");
    assert!(top_err.to_string().contains("WRONG"));
    passed += 1;

    // 4. Negative bottom-order mismatch diagnostic reports exact first_diff_index.
    let bot_err = lib
        .assert_bottom_order(p0, &["Island", "WRONG"])
        .expect_err("bot mismatch");
    assert_eq!(bot_err.first_diff_index, Some(1));
    assert_eq!(bot_err.edge, "bottom");
    passed += 1;

    // 5. put_on_top and put_on_bottom mutate exact ends.
    lib.put_on_top(p0, "Ponder");
    lib.put_on_bottom(p0, "Sol Ring");
    lib.assert_top_order(p0, &["Ponder", "Brainstorm"])
        .expect("after top");
    lib.assert_bottom_order(p0, &["Counterspell", "Sol Ring"])
        .expect("after bot");
    passed += 1;

    // 6. draw_top and move_top_to_bottom (scry bottom) preserve exact card count.
    let drawn = lib.draw_top(p0).expect("draw");
    assert_eq!(drawn.as_str(), "Ponder");
    let scried = lib.move_top_to_bottom(p0).expect("scry");
    assert_eq!(scried.as_str(), "Brainstorm");
    lib.assert_bottom_order(p0, &["Sol Ring", "Brainstorm"])
        .expect("scry bottom");
    assert_eq!(lib.len(p0), 6);
    passed += 1;

    // 7. Deterministic shuffle reproduces identical order for equal seeds.
    let mut lib_a = lib.clone();
    let mut lib_b = lib.clone();
    lib_a.shuffle_deterministic(p0, 2026);
    lib_b.shuffle_deterministic(p0, 2026);
    assert_eq!(lib_a.peek_top(p0, 6), lib_b.peek_top(p0, 6));
    passed += 1;

    // 8. BatchedRollbackScope restores multi-action batch atomically.
    let mut board = SimBoard::standard();
    let initial = board.clone();
    let mut scopes = BatchedRollbackScope::new();
    scopes.begin_scope("combat_batch", &board);
    board.life[1] -= 5;
    scopes.record_step();
    board.mana_open -= 2;
    scopes.record_step();
    board.permanents.push("Token".to_owned());
    scopes.record_step();
    let reverted = scopes.rollback_scope(&mut board).expect("rollback");
    assert_eq!(reverted, 3);
    assert_eq!(board, initial);
    passed += 1;

    // 9. Nested scope commit retains inner changes until outer rollback reverts both.
    scopes.begin_scope("outer", &board);
    board.mana_open = 3;
    scopes.record_step();
    scopes.begin_scope("inner", &board);
    board.life[0] -= 2;
    scopes.record_step();
    assert_eq!(scopes.commit_scope("inner").expect("commit inner"), 1);
    assert_eq!(board.life[0], 18);
    assert_eq!(scopes.depth(), 1);
    assert_eq!(
        scopes.rollback_scope(&mut board).expect("rollback outer"),
        2
    );
    assert_eq!(board, initial);
    passed += 1;

    // 10. Mismatched commit label fails closed without popping frame.
    scopes.begin_scope("alpha", &board);
    assert_eq!(
        scopes.commit_scope("beta"),
        Err(RollbackError::ScopeLabelMismatch {
            expected: "beta".to_owned(),
            found: "alpha".to_owned(),
        })
    );
    assert_eq!(scopes.depth(), 1);
    passed += 1;

    // 11. abort_all unwinds nested scopes all the way to outermost snapshot.
    board.life[1] = 10;
    scopes.record_step();
    scopes.begin_scope("nested", &board);
    board.life[1] = 1;
    scopes.record_step();
    let total_reverted = scopes.abort_all(&mut board).expect("abort all");
    assert_eq!(total_reverted, 2);
    assert_eq!(scopes.depth(), 0);
    assert_eq!(board, initial);
    passed += 1;

    // 12. Unmatched commit/rollback/abort on empty stack return NoActiveScope.
    assert_eq!(
        scopes.commit_scope("none"),
        Err(RollbackError::NoActiveScope)
    );
    assert_eq!(
        scopes.rollback_scope(&mut board),
        Err(RollbackError::NoActiveScope)
    );
    assert_eq!(
        scopes.abort_all(&mut board),
        Err(RollbackError::NoActiveScope)
    );
    passed += 1;

    assert_eq!(passed, 12);
}
