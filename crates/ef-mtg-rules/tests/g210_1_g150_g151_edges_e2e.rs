#![forbid(unsafe_code)]
//! Wave G210.1: Clean-room Comprehensive Rules audit suite covering:
//! - `g150_battle_blitz_plane`: CR 310 Battles, CR 702.152 Blitz,
//!   CR 702.179 Max Speed, CR 901 Planechase, ordered library harness,
//!   and nested batched rollback scopes.
//! - `g150_blink_emblem_coin`: CR 701.15/400.7 BlinkScheduler & zone sync,
//!   CR 701.34/708 Manifest blink, CR 702.62/702.126 exiled-card counters &
//!   Suspend upkeep, CR 114 Emblem effects, and CR 705 CoinFlipQueue.
//! - `g151_apnap_and_choices`: CR 603.3b/801/800.4a APNAP pod triggers &
//!   range of influence, CR 601.2c/602.2b target legality, and CR 608.2d
//!   resolution choices + deterministic AI fallback.

use std::collections::BTreeMap;

use ef_mtg_rules::g150_battle_blitz_plane::{
    BatchedRollbackScope, BattleLifecycleError, BattleRegistry, BlitzError, BlitzTracker,
    MAX_SPEED, MIN_SPEED, OrderedLibraryHarness, PlanarDeckState, PlanarDieFace, PlanarError,
    PlaneCardSpec, RollbackError as ScopeRollbackError, SpeedError, SpeedTracker,
};
use ef_mtg_rules::g150_blink_emblem_coin::{
    BlinkError, BlinkResolution, BlinkScheduler, BlinkTiming, CoinFace, CoinFlipQueue,
    CoinFlipTrigger, CoinFlipTriggerKind, EmblemEffectError, EmblemEffectKind,
    EmblemEffectRegistry, EmblemTriggerEvent, ExiledCardCounterKind, ExiledCardCounterLedger,
    MANIFEST_FACE_DOWN_DEF, ManifestBlinkOutcome, ManifestCardKind, ManifestCardSpec,
    ManifestError, TargetBlink, execute_target_blink, manifest_card, run_manifest_then_blink,
};
use ef_mtg_rules::g151_apnap_and_choices::{
    ControllerFilter, PodTriggerPlan, RangeOfInfluence, ResolveChoiceError, ResolveChoiceKind,
    ResolveChoiceOption, ResolveChoicePrompt, ResolveChoiceQueue, ResolveChoiceSource,
    TargetCandidate, TargetCategory, TargetChoiceQueue, TargetConstraint, TargetProtectionFlags,
    TargetSelectionError, active_seat_distance, choose_targets_on_activate,
    eliminate_player_and_cleanup_stack, is_within_range, legal_targets_for, players_within_range,
    push_pod_triggers_apnap, resolution_order_top_down, resolve_player_choice,
};
use ef_mtg_rules::planeswalker::BattleError;
use ef_mtg_rules::stack::{Stack, StackItem, StackItemKind};
use ef_mtg_rules::triggers::{PendingTrigger, TriggerTiming};
use ef_mtg_rules::turn::TurnOrder;
use ef_mtg_rules::zones::{AttachmentKind, ZoneContents, ZoneKind};
use ef_mtg_rules::{
    AbilityId, CardDefId, CounterKind, FormatRules, GameState, ObjectId, PermanentState, PlayerId,
    TapState, ZoneId,
};

fn perm(id: u64, owner: u32, controller: u32, power: i32, toughness: i32) -> PermanentState {
    PermanentState {
        object_id: ObjectId(id),
        card_def_id: CardDefId::new(format!("c_{id}")),
        controller: PlayerId(controller),
        owner: PlayerId(owner),
        tapped_state: TapState::Tapped,
        counters: BTreeMap::from([(CounterKind::PlusOnePlusOne, 2)]),
        power,
        toughness,
        marked_damage: 1,
        is_creature: true,
    }
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn s01_battle_registry_siege_lifecycle_and_errors() -> String {
    let (p1, p2, p3) = (PlayerId(1), PlayerId(2), PlayerId(3));
    let bid = ObjectId(10);
    let mut reg = BattleRegistry::new();
    assert!(reg.is_empty());
    assert_eq!(
        reg.register_siege(bid, p1, p1, 4, "Siege Front", "Siege Back"),
        Err(BattleLifecycleError::Core(
            BattleError::ProtectorMatchesController {
                controller: p1,
                protector: p1,
            }
        ))
    );
    let _ = reg
        .register_siege(bid, p1, p2, 4, "Siege Front", "Siege Back")
        .expect("register");
    assert_eq!(
        reg.register_siege(bid, p1, p2, 4, "Dup", "Dup Back"),
        Err(BattleLifecycleError::DuplicateBattle(bid))
    );
    assert_eq!(
        reg.apply_combat_damage(bid, p2, 2),
        Err(BattleLifecycleError::ProtectorCannotAttack {
            object_id: bid,
            protector: p2,
        })
    );
    assert_eq!(
        reg.cast_transformed_backside(bid),
        Err(BattleLifecycleError::NotDefeated {
            object_id: bid,
            remaining_defense: 4,
        })
    );
    reg.change_protector(bid, p3).expect("reassign");
    let _ = reg.apply_combat_damage(bid, p2, 2).expect("hit");
    let lethal = reg.apply_noncombat_damage(bid, 5).expect("lethal");
    assert!(lethal.triggered_flip_cast);
    assert_eq!(
        reg.apply_noncombat_damage(bid, 1),
        Err(BattleLifecycleError::AlreadyExiled(bid))
    );
    assert_eq!(
        reg.change_protector(bid, p2),
        Err(BattleLifecycleError::AlreadyExiled(bid))
    );
    let cast = reg.cast_transformed_backside(bid).expect("flip cast");
    assert_eq!(cast.back_face_name, "Siege Back");
    assert_eq!(
        reg.cast_transformed_backside(bid),
        Err(BattleLifecycleError::BackFaceAlreadyCast(bid))
    );
    assert_eq!(reg.get(bid).expect("entry").combat_damage_taken, 2);
    assert_eq!(reg.get(bid).expect("entry").noncombat_damage_taken, 5);
    "s01:battle_registry".to_owned()
}

fn s02_battle_registry_zero_defense_starts_defeated() -> String {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let bid = ObjectId(11);
    let mut reg = BattleRegistry::new();
    let e = reg
        .register_siege(bid, p1, p2, 0, "Zero Front", "Zero Back")
        .expect("reg");
    assert!(e.exiled_on_defeat);
    assert_eq!(
        reg.apply_combat_damage(bid, p1, 1),
        Err(BattleLifecycleError::AlreadyExiled(bid))
    );
    let cast = reg.cast_transformed_backside(bid).expect("cast");
    assert_eq!(cast.controller, p1);
    "s02:battle_zero_def".to_owned()
}

fn s03_blitz_tracker_end_step_death_and_bounce() -> String {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let (b1, b2, b3) = (ObjectId(1), ObjectId(2), ObjectId(3));
    let mut tr = BlitzTracker::new();
    let _ = tr.register_blitzed(b1, p1, 1).expect("b1");
    assert_eq!(
        tr.register_blitzed(b1, p1, 1),
        Err(BlitzError::DuplicateBlitzedPermanent(b1))
    );
    let _ = tr.register_blitzed(b2, p1, 1).expect("b2");
    let _ = tr.register_blitzed(b3, p2, 1).expect("b3");
    assert!(tr.has_haste(b1));
    assert_eq!(tr.active_count(), 3);

    // Non-death bounce clears haste and suppresses death draw.
    tr.record_left_battlefield_non_death(b2).expect("bounce");
    assert!(!tr.has_haste(b2));
    let after_bounce = tr.record_permanent_dies(b2).expect("dies after bounce");
    assert!(!after_bounce.draw_card_triggered);

    // End step sacrifices only living p1 blitzed permanents and triggers draw once.
    let end = tr.resolve_end_step_sacrifices(p1, 1);
    assert_eq!(end.sacrificed_ids, vec![b1]);
    assert_eq!(end.draw_triggers, vec![p1]);
    assert!(!tr.has_haste(b1));

    // p2 dies before end step -> draws once.
    let d3 = tr.record_permanent_dies(b3).expect("b3 dies");
    assert!(d3.draw_card_triggered);
    let d3_dup = tr.record_permanent_dies(b3).expect("b3 dup");
    assert!(!d3_dup.draw_card_triggered);
    assert_eq!(tr.active_count(), 0);
    "s03:blitz_tracker".to_owned()
}

fn s04_speed_tracker_once_per_turn_and_max_speed() -> String {
    let p1 = PlayerId(1);
    let mut st = SpeedTracker::new();
    assert_eq!(
        st.record_opponent_life_loss(p1, 1, 3),
        Err(SpeedError::NotStarted(p1))
    );
    assert_eq!(st.start_your_engines(p1), MIN_SPEED);
    assert_eq!(st.start_your_engines(p1), MIN_SPEED); // idempotent

    // Zero life loss does not consume the once-per-turn trigger.
    let z = st.record_opponent_life_loss(p1, 1, 0).expect("zero");
    assert!(!z.incremented);
    assert!(!z.already_triggered_this_turn);

    let t1 = st.record_opponent_life_loss(p1, 1, 2).expect("t1");
    assert_eq!(t1.current, 2);
    assert!(t1.incremented);
    let t1_dup = st.record_opponent_life_loss(p1, 1, 5).expect("t1 dup");
    assert!(!t1_dup.incremented);
    assert!(t1_dup.already_triggered_this_turn);

    let _ = st.record_opponent_life_loss(p1, 2, 1).expect("t2");
    let t3 = st.record_opponent_life_loss(p1, 3, 1).expect("t3");
    assert_eq!(t3.current, MAX_SPEED);
    assert!(t3.reached_max_speed);
    assert!(st.has_max_speed(p1));
    assert!(st.meets_threshold(p1, 4));

    let t4 = st.record_opponent_life_loss(p1, 4, 10).expect("t4");
    assert!(!t4.incremented);
    assert!(t4.reached_max_speed);
    "s04:speed_tracker".to_owned()
}

fn s05_planar_deck_walk_chaos_and_cost_escalation() -> String {
    let p1 = PlayerId(1);
    let mut deck = PlanarDeckState::new(
        vec![
            PlaneCardSpec::new_plane("Plane A", "stat_a", "chaos_a"),
            PlaneCardSpec::new_phenomenon("Phenom B", "eff_b"),
        ],
        42,
    );
    assert_eq!(deck.roll_planar_die(p1), Err(PlanarError::NoActivePlane));
    let w1 = deck.planeswalk().expect("first walk");
    assert_eq!(w1.entered_plane, "Plane A");
    assert_eq!(w1.left_plane, None);
    assert_eq!(deck.deck_len(), 1);

    deck.queue_next_die_face(PlanarDieFace::Blank);
    deck.queue_next_die_face(PlanarDieFace::Chaos);
    deck.queue_next_die_face(PlanarDieFace::Planeswalk);

    let r0 = deck.roll_planar_die(p1).expect("blank");
    assert_eq!(r0.mana_cost_paid, 0);
    assert_eq!(r0.face, PlanarDieFace::Blank);
    let r1 = deck.roll_planar_die(p1).expect("chaos");
    assert_eq!(r1.mana_cost_paid, 1);
    assert_eq!(r1.chaos_trigger_id.as_deref(), Some("chaos_a"));
    let r2 = deck.roll_planar_die(p1).expect("walk");
    assert_eq!(r2.mana_cost_paid, 2);
    assert!(r2.planeswalked.expect("walked").is_phenomenon);
    assert_eq!(deck.walk_count(), 2);
    assert_eq!(deck.chaos_history().len(), 1);

    deck.begin_new_turn();
    assert_eq!(deck.rolls_this_turn(), 0);
    "s05:planar_deck".to_owned()
}

fn s06_planar_die_empty_deck_failure_is_atomic() -> String {
    let p1 = PlayerId(1);
    let mut deck = PlanarDeckState::new(vec![PlaneCardSpec::new_plane("Solo Plane", "s", "c")], 7);
    let _ = deck.planeswalk().expect("enter solo");
    assert_eq!(deck.deck_len(), 0);
    deck.queue_next_die_face(PlanarDieFace::Planeswalk);
    assert_eq!(deck.roll_planar_die(p1), Err(PlanarError::EmptyPlanarDeck));
    // Fix verified: failed roll must NOT increment rolls_this_turn or swallow scripted face.
    assert_eq!(deck.rolls_this_turn(), 0);
    // Scripted Planeswalk remains at the front of the queue after the failed roll.
    assert_eq!(deck.roll_planar_die(p1), Err(PlanarError::EmptyPlanarDeck));
    assert_eq!(deck.rolls_this_turn(), 0);
    "s06:planar_atomic_fail".to_owned()
}

fn s07_ordered_library_harness_top_bottom_and_shuffle() -> String {
    let p1 = PlayerId(1);
    let mut lib = OrderedLibraryHarness::new();
    lib.init_top_to_bottom(p1, ["A", "B", "C"]);
    lib.put_on_top(p1, "TOP");
    lib.put_on_bottom(p1, "BOT");
    assert_eq!(lib.len(p1), 5);
    assert!(lib.assert_top_order(p1, &["TOP", "A"]).is_ok());
    assert!(lib.assert_bottom_order(p1, &["C", "BOT"]).is_ok());

    let err = lib
        .assert_top_order(p1, &["TOP", "X"])
        .expect_err("mismatch");
    assert_eq!(err.first_diff_index, Some(1));
    assert!(err.to_string().contains("first_diff=Some(1)"));

    assert_eq!(lib.move_top_to_bottom(p1).expect("scry").as_str(), "TOP");
    assert_eq!(lib.draw_top(p1).expect("draw").as_str(), "A");
    assert_eq!(lib.peek_bottom(p1, 2), vec!["BOT", "TOP"]);

    let mut lib2 = lib.clone();
    lib.shuffle_deterministic(p1, 999);
    lib2.shuffle_deterministic(p1, 999);
    assert_eq!(lib, lib2);
    "s07:ordered_lib".to_owned()
}

fn s08_batched_rollback_scope_nested_commit_and_abort() -> String {
    let mut sc: BatchedRollbackScope<Vec<i32>> = BatchedRollbackScope::new();
    let mut data = vec![1];
    assert_eq!(sc.commit_scope("x"), Err(ScopeRollbackError::NoActiveScope));
    assert_eq!(
        sc.rollback_scope(&mut data),
        Err(ScopeRollbackError::NoActiveScope)
    );
    sc.begin_scope("outer", &data);
    data.push(2);
    sc.record_step();
    sc.begin_scope("inner", &data);
    data.push(3);
    sc.record_step();
    assert_eq!(
        sc.commit_scope("wrong"),
        Err(ScopeRollbackError::ScopeLabelMismatch {
            expected: "wrong".to_owned(),
            found: "inner".to_owned(),
        })
    );
    assert_eq!(sc.current_scope_steps(), Some(1));
    assert_eq!(sc.rollback_scope(&mut data), Ok(1));
    assert_eq!(data, vec![1, 2]);
    sc.begin_scope("inner2", &data);
    data.push(4);
    sc.record_step();
    assert_eq!(sc.commit_scope("inner2"), Ok(1));
    assert_eq!(data, vec![1, 2, 4]);
    // Outer scope recorded all 3 steps (outer + rolled-back inner + committed inner2).
    assert_eq!(sc.abort_all(&mut data), Ok(3));
    assert_eq!(data, vec![1]);
    assert_eq!(sc.depth(), 0);
    "s08:rollback_scope".to_owned()
}

fn s09_immediate_blink_syncs_per_player_bf_and_resets_state() -> String {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let (old_id, new_id, eq_id) = (ObjectId(10), ObjectId(11), ObjectId(12));
    let mut gs = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("init");
    let bf1 = ZoneContents::new(ZoneId(101), ZoneKind::Battlefield, Some(p1));
    let mut bf2 = ZoneContents::new(ZoneId(102), ZoneKind::Battlefield, Some(p2));
    bf2.push_top(old_id);
    bf2.push_top(eq_id);
    let _ = gs.zones.insert(ZoneId(101), bf1);
    let _ = gs.zones.insert(ZoneId(102), bf2);
    let _ = gs.permanents.insert(old_id, perm(10, 1, 2, 3, 4)); // owned by p1, stolen by p2
    let _ = gs.permanents.insert(eq_id, perm(12, 2, 2, 0, 0));
    gs.attachments
        .attach(eq_id, old_id, AttachmentKind::Equipment)
        .expect("attach");
    gs.mark_attacking(old_id);
    gs.mark_blitzed(old_id, p2);

    let out =
        execute_target_blink(&mut gs, TargetBlink::immediate(old_id), Some(new_id)).expect("blink");
    assert_eq!(out.returned_id(), Some(new_id));
    assert!(out.ltb_triggered && out.etb_triggered);
    assert!(out.lki.previous_markers.blitzed);
    assert!(out.lki.previous_markers.attacking);
    assert_eq!(out.lki.detached_attachments, vec![eq_id]);
    assert!(!gs.zones[&ZoneId(102)].contains(old_id));
    assert!(!gs.zones[&ZoneId(102)].contains(new_id));
    assert!(gs.zones[&ZoneId(101)].contains(new_id));
    assert_eq!(gs.permanents[&new_id].controller, p1);
    assert_eq!(gs.permanents[&new_id].tapped_state, TapState::Untapped);
    assert!(gs.permanents[&new_id].counters.is_empty());
    "s09:immediate_blink_zone".to_owned()
}

fn s10_delayed_end_step_blink_exile_and_return_zone_sync() -> String {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let oid = ObjectId(20);
    let mut gs = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("init");
    let bf1 = ZoneContents::new(ZoneId(101), ZoneKind::Battlefield, Some(p1));
    let mut bf2 = ZoneContents::new(ZoneId(102), ZoneKind::Battlefield, Some(p2));
    let ex1 = ZoneContents::new(ZoneId(201), ZoneKind::Exile, Some(p1));
    bf2.push_top(oid);
    let _ = gs.zones.insert(ZoneId(101), bf1);
    let _ = gs.zones.insert(ZoneId(102), bf2);
    let _ = gs.zones.insert(ZoneId(201), ex1);
    let _ = gs.permanents.insert(oid, perm(20, 1, 2, 2, 2));

    let mut sched = BlinkScheduler::new();
    let pend = sched
        .execute_blink(&mut gs, TargetBlink::end_step(oid), None, Some(p1))
        .expect("schedule");
    assert!(pend.is_pending_end_step());
    assert!(!gs.zones[&ZoneId(102)].contains(oid));
    assert!(gs.zones[&ZoneId(201)].contains(oid));
    assert_eq!(sched.pending_len(), 1);

    // Wrong player's end step leaves card exiled.
    let mut next_id = 30;
    let empty = sched
        .flush_end_step_blinks(&mut gs, p2, &mut next_id)
        .expect("flush p2");
    assert!(empty.is_empty());
    assert!(gs.zones[&ZoneId(201)].contains(oid));

    // Owner's end step moves card from Exile into owner's Battlefield with fresh ID.
    let ret = sched
        .flush_end_step_blinks(&mut gs, p1, &mut next_id)
        .expect("flush p1");
    assert_eq!(ret.len(), 1);
    let new_id = ret[0].returned_id().expect("new_id");
    assert!(!gs.zones[&ZoneId(201)].contains(oid));
    assert!(gs.zones[&ZoneId(101)].contains(new_id));
    assert!(sched.is_empty());
    "s10:delayed_blink_zone".to_owned()
}

fn s11_blink_token_ceases_and_error_guards() -> String {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let (tok, occ) = (ObjectId(40), ObjectId(41));
    let mut gs = GameState::new_game(FormatRules::Standard, vec![p1, p2]).expect("init");
    let mut bf = ZoneContents::new(ZoneId(1), ZoneKind::Battlefield, None);
    let ex = ZoneContents::new(ZoneId(2), ZoneKind::Exile, None);
    bf.push_top(tok);
    bf.push_top(occ);
    let _ = gs.zones.insert(ZoneId(1), bf);
    let _ = gs.zones.insert(ZoneId(2), ex);
    let _ = gs.permanents.insert(tok, perm(40, 1, 1, 1, 1));
    let _ = gs.permanents.insert(occ, perm(41, 1, 1, 1, 1));

    let mut sched = BlinkScheduler::new();
    assert_eq!(
        sched.execute_blink(&mut gs, TargetBlink::immediate(tok), Some(tok), None),
        Err(BlinkError::FreshIdEqualsOldId {
            old_id: tok,
            fresh_id: tok,
        })
    );
    assert_eq!(
        sched.execute_blink(&mut gs, TargetBlink::immediate(tok), Some(occ), None),
        Err(BlinkError::FreshIdOccupied { fresh_id: occ })
    );
    let out = sched
        .execute_blink(&mut gs, TargetBlink::end_step(tok).as_token(), None, None)
        .expect("token blink");
    assert!(out.ceased_as_token());
    assert_eq!(out.resolution, BlinkResolution::CeasedAsToken);
    assert_eq!(out.timing, BlinkTiming::EndStep);
    assert!(!gs.zones[&ZoneId(1)].contains(tok));
    assert!(!gs.zones[&ZoneId(2)].contains(tok));
    assert!(sched.is_empty());
    "s11:blink_token_errors".to_owned()
}

fn s12_manifest_blink_permanent_and_nonpermanent_zone_sync() -> String {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut gs = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("init");
    let _ = gs.zones.insert(
        ZoneId(101),
        ZoneContents::new(ZoneId(101), ZoneKind::Battlefield, Some(p1)),
    );
    let _ = gs.zones.insert(
        ZoneId(102),
        ZoneContents::new(ZoneId(102), ZoneKind::Battlefield, Some(p2)),
    );
    let _ = gs.zones.insert(
        ZoneId(201),
        ZoneContents::new(ZoneId(201), ZoneKind::Exile, Some(p1)),
    );
    let mut lib1 = ZoneContents::new(ZoneId(301), ZoneKind::Library, Some(p1));
    lib1.push_top(ObjectId(50));
    let _ = gs.zones.insert(ZoneId(301), lib1);
    assert_eq!(gs.zones[&ZoneId(301)].len(), 1);

    let man_perm = manifest_card(
        &mut gs,
        ObjectId(50),
        ManifestCardSpec {
            card_def_id: CardDefId::new("big_beast"),
            owner: p1,
            controller: p2,
            kind: ManifestCardKind::Permanent {
                power: 6,
                toughness: 6,
                is_creature: true,
            },
        },
    )
    .expect("manifest perm");
    assert_eq!(gs.zones[&ZoneId(301)].len(), 0);
    assert!(!gs.zones[&ZoneId(301)].contains(ObjectId(50)));
    assert_eq!(
        gs.permanents[&ObjectId(50)].card_def_id.as_str(),
        MANIFEST_FACE_DOWN_DEF
    );
    assert!(gs.zones[&ZoneId(102)].contains(ObjectId(50)));
    assert_eq!(
        run_manifest_then_blink(&mut gs, &man_perm, ObjectId(50)),
        Err(ManifestError::FreshIdEqualsOldId {
            old_id: ObjectId(50),
            fresh_id: ObjectId(50),
        })
    );

    let res = run_manifest_then_blink(&mut gs, &man_perm, ObjectId(51)).expect("blink perm");
    assert!(matches!(
        res,
        ManifestBlinkOutcome::ReturnedFaceUp {
            new_id: ObjectId(51),
            power: 6,
            toughness: 6,
            ..
        }
    ));
    assert!(!gs.zones[&ZoneId(102)].contains(ObjectId(50)));
    assert!(gs.zones[&ZoneId(101)].contains(ObjectId(51)));

    let man_inst = manifest_card(
        &mut gs,
        ObjectId(60),
        ManifestCardSpec {
            card_def_id: CardDefId::new("bolt"),
            owner: p1,
            controller: p1,
            kind: ManifestCardKind::Instant,
        },
    )
    .expect("manifest inst");
    let res_inst = run_manifest_then_blink(&mut gs, &man_inst, ObjectId(61)).expect("blink inst");
    assert!(matches!(
        res_inst,
        ManifestBlinkOutcome::StayedExiledNonPermanent {
            etb_triggered: false,
            ..
        }
    ));
    assert!(!gs.zones[&ZoneId(101)].contains(ObjectId(60)));
    assert!(gs.zones[&ZoneId(201)].contains(ObjectId(60)));
    "s12:manifest_zone_sync".to_owned()
}

fn s13_exiled_card_counter_ledger_suspend_upkeep() -> String {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let (s1, s2, c1) = (ObjectId(1), ObjectId(2), ObjectId(3));
    let mut led = ExiledCardCounterLedger::new();
    assert_eq!(
        led.register_suspended(s1, p1, CardDefId::new("rift_bolt"), 1),
        1
    );
    assert_eq!(
        led.register_suspended(s2, p2, CardDefId::new("ancestral"), 2),
        2
    );
    assert_eq!(
        led.add_counter_for_owner(
            c1,
            p1,
            CardDefId::new("silver_card"),
            ExiledCardCounterKind::Silver,
            3,
        ),
        3
    );
    assert_eq!(
        led.add_counter(c1, ExiledCardCounterKind::Custom("void".to_owned()), 2),
        2
    );
    assert_eq!(led.total_for(c1), 5);
    assert_eq!(
        led.cards_with_counter(&ExiledCardCounterKind::Time),
        vec![s1, s2]
    );

    let tick1 = led.tick_suspend_upkeep(p1);
    assert_eq!(tick1.ticked_cards, vec![s1]);
    assert_eq!(tick1.free_cast_triggers.len(), 1);
    assert_eq!(tick1.free_cast_triggers[0].object_id, s1);
    assert!(!led.has_counter_kind(s1, &ExiledCardCounterKind::Time));

    let tick2 = led.tick_suspend_upkeep(p1);
    assert!(tick2.ticked_cards.is_empty());
    assert!(led.canonical_summary().contains("Silver=3"));
    assert_eq!(led.remove_counter(c1, &ExiledCardCounterKind::Silver, 9), 0);
    led.clear_card(s1);
    assert_eq!(led.tracked_card_count(), 2);
    "s13:exiled_suspend".to_owned()
}

fn s14_emblem_effect_registry_immutability_and_queries() -> String {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut reg = EmblemEffectRegistry::new();
    assert!(reg.is_empty());
    reg.push_effect(
        ObjectId(1),
        p1,
        "Gideon",
        "+1/+1",
        EmblemEffectKind::StaticPowerToughnessBonus {
            power: 1,
            toughness: 1,
        },
    )
    .expect("pt");
    reg.push_effect(
        ObjectId(2),
        p1,
        "Cost PW",
        "reduce 2",
        EmblemEffectKind::StaticCostReduction { generic: 2 },
    )
    .expect("cost");
    reg.push_effect(
        ObjectId(3),
        p1,
        "Elspeth",
        "indestructible",
        EmblemEffectKind::StaticKeywordGrant {
            keyword: "indestructible".to_owned(),
        },
    )
    .expect("kw");
    let ev = EmblemTriggerEvent::SpellCastBy { player: p1 };
    assert_eq!(ev.player(), p1);
    reg.push_effect(
        ObjectId(4),
        p2,
        "Chandra",
        "damage",
        EmblemEffectKind::TriggeredDamage {
            on_event: ev.clone(),
            amount: 3,
        },
    )
    .expect("trig");

    assert_eq!(reg.passive_pt_bonus(p1), (1, 1));
    assert_eq!(reg.passive_cost_reduction(p1), 2);
    assert_eq!(reg.passive_granted_keywords(p1), vec!["indestructible"]);
    assert_eq!(reg.matching_triggers(&ev).len(), 1);
    assert_eq!(reg.as_base().len(), 4);
    assert!(matches!(
        reg.attempt_destroy(ObjectId(1)),
        Err(EmblemEffectError::ImmutableCommandZoneObject {
            action: "destroyed",
            ..
        })
    ));
    assert!(matches!(
        reg.attempt_exile(ObjectId(1)),
        Err(EmblemEffectError::ImmutableCommandZoneObject {
            action: "exiled",
            ..
        })
    ));
    assert!(matches!(
        reg.attempt_bounce(ObjectId(1)),
        Err(EmblemEffectError::ImmutableCommandZoneObject {
            action: "bounced",
            ..
        })
    ));
    "s14:emblem_registry".to_owned()
}

fn s15_coin_flip_queue_scripted_triggers_and_stats() -> String {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut q = CoinFlipQueue::new(123);
    assert!(q.register_trigger(CoinFlipTrigger {
        label: "on_win".to_owned(),
        watch_player: Some(p1),
        kind: CoinFlipTriggerKind::OnWin,
    }));
    assert!(q.register_trigger(CoinFlipTrigger {
        label: "on_tails_any".to_owned(),
        watch_player: None,
        kind: CoinFlipTriggerKind::OnTails,
    }));
    assert!(q.register_trigger(CoinFlipTrigger {
        label: "on_lose".to_owned(),
        watch_player: Some(p2),
        kind: CoinFlipTriggerKind::OnLose,
    }));
    assert_eq!(q.enqueue_faces([CoinFace::Heads, CoinFace::Tails]), 2);
    assert_eq!(q.queued_len(), 2);

    let f0 = q.flip_with_call(p1, CoinFace::Heads);
    assert!(f0.from_scripted_queue && f0.won);
    assert_eq!(f0.fired_triggers, vec!["on_win"]);
    let f1 = q.flip_uncalled(p2);
    assert!(f1.from_scripted_queue && !f1.won);
    assert_eq!(f1.fired_triggers, vec!["on_tails_any", "on_lose"]);
    let f2 = q.flip_uncalled(p1);
    assert!(!f2.from_scripted_queue);
    assert_eq!(q.flips_total(), 3);
    assert_eq!(q.wins_total() + q.losses_total(), 3);
    assert_eq!(q.heads_total() + q.tails_total(), 3);
    "s15:coin_flips".to_owned()
}

fn s16_range_of_influence_circular_distance_and_elimination() -> String {
    let (p1, p2, p3, p4) = (PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4));
    let mut to = TurnOrder::new(vec![p1, p2, p3, p4]).expect("to");
    assert_eq!(active_seat_distance(&to, p1, p4), Some(1));
    assert_eq!(active_seat_distance(&to, p1, p3), Some(2));
    assert!(is_within_range(&to, p1, p2, RangeOfInfluence::Limited(1)));
    assert!(!is_within_range(&to, p1, p3, RangeOfInfluence::Limited(1)));
    assert_eq!(
        players_within_range(&to, p1, RangeOfInfluence::Limited(1)),
        vec![p1, p2, p4]
    );
    // Eliminating p2 shrinks distance between p1 and p3 from 2 to 1.
    to.mark_eliminated(p2);
    assert_eq!(active_seat_distance(&to, p1, p3), Some(1));
    assert_eq!(active_seat_distance(&to, p1, p2), None);
    assert!(!is_within_range(&to, p1, p2, RangeOfInfluence::All));
    assert_eq!(
        players_within_range(&to, p1, RangeOfInfluence::Limited(1)),
        vec![p1, p3, p4]
    );
    "s16:range_of_influence".to_owned()
}

fn s17_push_pod_triggers_apnap_range_and_suborder() -> String {
    let (p1, p2, p3, p4) = (PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4));
    let to = TurnOrder::new(vec![p1, p2, p3, p4]).expect("to");
    let mut stack = Stack::new();
    let (a1, a2, a3) = (AbilityId(1), AbilityId(2), AbilityId(3));
    let b1 = AbilityId(4);
    let mut plan = PodTriggerPlan::new(vec![
        PendingTrigger {
            source: ObjectId(1),
            controller: p1,
            ability_id: a1,
            timing: TriggerTiming::EntersBattlefield,
            order_hint: 0,
        },
        PendingTrigger {
            source: ObjectId(2),
            controller: p1,
            ability_id: a2,
            timing: TriggerTiming::EntersBattlefield,
            order_hint: 0,
        },
        PendingTrigger {
            source: ObjectId(3),
            controller: p3, // distance 2 from p1 -> excluded by Limited(1)
            ability_id: a3,
            timing: TriggerTiming::EntersBattlefield,
            order_hint: 0,
        },
        PendingTrigger {
            source: ObjectId(4),
            controller: p2,
            ability_id: b1,
            timing: TriggerTiming::EntersBattlefield,
            order_hint: 0,
        },
    ])
    .with_range(p1, RangeOfInfluence::Limited(1));
    plan.set_controller_order(p1, vec![a2, a1]);

    let mut next_id = 100;
    let pushed = push_pod_triggers_apnap(&mut stack, &to, p1, plan, &mut next_id);
    assert_eq!(pushed.len(), 3);
    let top_down: Vec<_> = resolution_order_top_down(&stack)
        .into_iter()
        .map(|item| match item.kind {
            StackItemKind::TriggeredAbility {
                controller,
                ability_id,
                ..
            } => (controller, ability_id),
            other => panic!("unexpected stack item: {other:?}"),
        })
        .collect();
    // Non-active p2 resolves first (top); for p1, override [a2, a1] pushes a2 below a1.
    assert_eq!(top_down, vec![(p2, b1), (p1, a1), (p1, a2)]);
    "s17:pod_triggers_apnap".to_owned()
}

fn s18_eliminate_player_and_cleanup_stack_preserves_lifo() -> String {
    let (p1, p2, p3) = (PlayerId(1), PlayerId(2), PlayerId(3));
    let mut to = TurnOrder::new(vec![p1, p2, p3]).expect("to");
    let mut stack = Stack::new();
    for (id, ctrl) in [(1, p1), (2, p2), (3, p3), (4, p2)] {
        stack.push(StackItem {
            id: ObjectId(id),
            kind: StackItemKind::Spell {
                object_id: ObjectId(id + 10),
                controller: ctrl,
                card_def_id: CardDefId::new("s"),
            },
        });
    }
    let removed = eliminate_player_and_cleanup_stack(&mut stack, &mut to, p2);
    assert_eq!(removed.len(), 2);
    assert!(to.is_eliminated(p2));
    let remaining: Vec<_> = resolution_order_top_down(&stack)
        .into_iter()
        .map(|i| i.id)
        .collect();
    assert_eq!(remaining, vec![ObjectId(3), ObjectId(1)]);
    "s18:elim_stack_lifo".to_owned()
}

fn s19_target_selection_all_legality_checks_and_rollback() -> String {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let cands = vec![
        TargetCandidate {
            id: ObjectId(1),
            controller: p1,
            category: TargetCategory::Creature,
            protections: TargetProtectionFlags {
                hexproof: true,
                ..Default::default()
            },
        },
        TargetCandidate {
            id: ObjectId(2),
            controller: p2,
            category: TargetCategory::Creature,
            protections: TargetProtectionFlags {
                hexproof: true,
                ..Default::default()
            },
        },
        TargetCandidate {
            id: ObjectId(3),
            controller: p1,
            category: TargetCategory::Creature,
            protections: TargetProtectionFlags {
                shroud: true,
                ..Default::default()
            },
        },
        TargetCandidate {
            id: ObjectId(4),
            controller: p2,
            category: TargetCategory::Creature,
            protections: TargetProtectionFlags {
                protected_from_source: true,
                ..Default::default()
            },
        },
        TargetCandidate {
            id: ObjectId(5),
            controller: p2,
            category: TargetCategory::Artifact,
            protections: TargetProtectionFlags::default(),
        },
        TargetCandidate {
            id: ObjectId(6),
            controller: p2,
            category: TargetCategory::Creature,
            protections: TargetProtectionFlags::default(),
        },
    ];
    let cons = TargetConstraint {
        allowed_categories: vec![TargetCategory::Creature],
        controller_filter: ControllerFilter::Any,
        min_targets: 1,
        max_targets: 2,
        require_distinct: true,
    };
    // Own hexproof (1) and normal opponent creature (6) are legal.
    assert_eq!(
        legal_targets_for(p1, &cands, &cons),
        vec![ObjectId(1), ObjectId(6)]
    );

    let mut q = TargetChoiceQueue::new();
    let miss = choose_targets_on_activate(p1, &cands, &cons, &mut q).expect_err("missing");
    assert!(miss.requires_rollback());
    assert_eq!(
        miss,
        TargetSelectionError::MissingQueuedChoice { actor: p1 }
    );
    q.enqueue(vec![]);
    assert!(matches!(
        choose_targets_on_activate(p1, &cands, &cons, &mut q),
        Err(TargetSelectionError::TooFewTargets { min: 1, actual: 0 })
    ));
    q.enqueue(vec![ObjectId(1), ObjectId(6), ObjectId(2)]);
    assert!(matches!(
        choose_targets_on_activate(p1, &cands, &cons, &mut q),
        Err(TargetSelectionError::TooManyTargets { max: 2, actual: 3 })
    ));
    q.enqueue(vec![ObjectId(6), ObjectId(6)]);
    assert_eq!(
        choose_targets_on_activate(p1, &cands, &cons, &mut q),
        Err(TargetSelectionError::DuplicateTarget {
            target_id: ObjectId(6)
        })
    );
    q.enqueue(vec![ObjectId(99)]);
    assert_eq!(
        choose_targets_on_activate(p1, &cands, &cons, &mut q),
        Err(TargetSelectionError::TargetNotFound {
            target_id: ObjectId(99)
        })
    );
    q.enqueue(vec![ObjectId(5)]);
    assert!(matches!(
        choose_targets_on_activate(p1, &cands, &cons, &mut q),
        Err(TargetSelectionError::IllegalCategory { .. })
    ));
    q.enqueue(vec![ObjectId(3)]);
    assert!(matches!(
        choose_targets_on_activate(p1, &cands, &cons, &mut q),
        Err(TargetSelectionError::ShroudBlocked { .. })
    ));
    q.enqueue(vec![ObjectId(2)]);
    assert!(matches!(
        choose_targets_on_activate(p1, &cands, &cons, &mut q),
        Err(TargetSelectionError::HexproofBlocked { .. })
    ));
    q.enqueue(vec![ObjectId(4)]);
    assert!(matches!(
        choose_targets_on_activate(p1, &cands, &cons, &mut q),
        Err(TargetSelectionError::ProtectionBlocked { .. })
    ));
    q.enqueue(vec![ObjectId(1), ObjectId(6)]);
    assert_eq!(
        choose_targets_on_activate(p1, &cands, &cons, &mut q),
        Ok(vec![ObjectId(1), ObjectId(6)])
    );
    "s19:target_legality".to_owned()
}

fn s20_target_controller_filters_you_and_opponent() -> String {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let cands = vec![
        TargetCandidate {
            id: ObjectId(1),
            controller: p1,
            category: TargetCategory::Creature,
            protections: TargetProtectionFlags::default(),
        },
        TargetCandidate {
            id: ObjectId(2),
            controller: p2,
            category: TargetCategory::Creature,
            protections: TargetProtectionFlags::default(),
        },
    ];
    let you_cons = TargetConstraint {
        allowed_categories: vec![TargetCategory::Creature],
        controller_filter: ControllerFilter::You,
        min_targets: 1,
        max_targets: 1,
        require_distinct: true,
    };
    let opp_cons = TargetConstraint {
        controller_filter: ControllerFilter::Opponent,
        ..you_cons.clone()
    };
    let mut q = TargetChoiceQueue::new();
    q.enqueue(vec![ObjectId(2)]);
    assert!(matches!(
        choose_targets_on_activate(p1, &cands, &you_cons, &mut q),
        Err(TargetSelectionError::IllegalController {
            filter: ControllerFilter::You,
            ..
        })
    ));
    q.enqueue(vec![ObjectId(1)]);
    assert!(matches!(
        choose_targets_on_activate(p1, &cands, &opp_cons, &mut q),
        Err(TargetSelectionError::IllegalController {
            filter: ControllerFilter::Opponent,
            ..
        })
    ));
    assert_eq!(legal_targets_for(p1, &cands, &you_cons), vec![ObjectId(1)]);
    assert_eq!(legal_targets_for(p1, &cands, &opp_cons), vec![ObjectId(2)]);
    "s20:target_ctrl_filter".to_owned()
}

fn s21_resolve_player_choice_scripted_errors_and_ai_tiebreak() -> String {
    let p1 = PlayerId(1);
    let prompt = ResolveChoicePrompt {
        prompt_id: "modal_1".to_owned(),
        chooser: p1,
        kind: ResolveChoiceKind::Modal { min: 2, max: 2 },
        options: vec![
            ResolveChoiceOption {
                id: "opt_c".to_owned(),
                label: "C".to_owned(),
                ai_score: 10,
            },
            ResolveChoiceOption {
                id: "opt_a".to_owned(),
                label: "A".to_owned(),
                ai_score: 10,
            },
            ResolveChoiceOption {
                id: "opt_b".to_owned(),
                label: "B".to_owned(),
                ai_score: 5,
            },
        ],
    };
    let mut q = ResolveChoiceQueue::new();
    assert!(matches!(
        resolve_player_choice(&prompt, ResolveChoiceSource::ScriptedOnly, &mut q),
        Err(ResolveChoiceError::MissingScriptedChoice { .. })
    ));
    q.enqueue(["opt_a"]);
    assert!(matches!(
        resolve_player_choice(&prompt, ResolveChoiceSource::ScriptedOnly, &mut q),
        Err(ResolveChoiceError::InvalidSelectionCount {
            min: 2,
            max: 2,
            actual: 1,
            ..
        })
    ));
    q.enqueue(["opt_a", "opt_a"]);
    assert!(matches!(
        resolve_player_choice(&prompt, ResolveChoiceSource::ScriptedOnly, &mut q),
        Err(ResolveChoiceError::DuplicateOption { .. })
    ));
    q.enqueue(["opt_a", "ghost"]);
    assert!(matches!(
        resolve_player_choice(&prompt, ResolveChoiceSource::ScriptedOnly, &mut q),
        Err(ResolveChoiceError::UnknownOption { .. })
    ));
    q.enqueue(["opt_b", "opt_c"]);
    let scr = resolve_player_choice(&prompt, ResolveChoiceSource::ScriptedOnly, &mut q)
        .expect("scripted");
    assert!(!scr.from_ai_fallback);
    assert_eq!(scr.selected_ids, vec!["opt_b", "opt_c"]);

    // AI fallback sorts by ai_score descending, then id ascending.
    let ai = resolve_player_choice(&prompt, ResolveChoiceSource::ScriptedOrAiFallback, &mut q)
        .expect("ai");
    assert!(ai.from_ai_fallback);
    assert_eq!(ai.selected_ids, vec!["opt_a", "opt_c"]);
    "s21:resolve_choice".to_owned()
}

fn s22_resolve_choice_empty_options_and_zero_min() -> String {
    let p1 = PlayerId(1);
    let mut q = ResolveChoiceQueue::new();
    let req_empty = ResolveChoicePrompt {
        prompt_id: "empty_req".to_owned(),
        chooser: p1,
        kind: ResolveChoiceKind::PickOneOption,
        options: vec![],
    };
    assert!(matches!(
        resolve_player_choice(
            &req_empty,
            ResolveChoiceSource::ScriptedOrAiFallback,
            &mut q
        ),
        Err(ResolveChoiceError::EmptyOptions { .. })
    ));
    let opt_empty = ResolveChoicePrompt {
        prompt_id: "empty_opt".to_owned(),
        chooser: p1,
        kind: ResolveChoiceKind::Modal { min: 0, max: 2 },
        options: vec![],
    };
    let res = resolve_player_choice(
        &opt_empty,
        ResolveChoiceSource::ScriptedOrAiFallback,
        &mut q,
    )
    .expect("zero min empty");
    assert!(res.selected_ids.is_empty());
    "s22:choice_empty_bounds".to_owned()
}

fn s23_emblem_static_and_triggered_isolation_across_players() -> String {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut reg = EmblemEffectRegistry::new();
    reg.push_effect(
        ObjectId(1),
        p1,
        "A",
        "draw",
        EmblemEffectKind::TriggeredDraw {
            on_event: EmblemTriggerEvent::UpkeepOf { player: p1 },
            count: 1,
        },
    )
    .expect("e1");
    reg.push_effect(
        ObjectId(2),
        p2,
        "B",
        "gain",
        EmblemEffectKind::TriggeredLifeGain {
            on_event: EmblemTriggerEvent::EndStepOf { player: p2 },
            amount: 4,
        },
    )
    .expect("e2");
    assert_eq!(reg.passive_pt_bonus(p2), (0, 0));
    assert_eq!(reg.passive_cost_reduction(p2), 0);
    assert!(reg.passive_granted_keywords(p2).is_empty());
    assert_eq!(
        reg.matching_triggers(&EmblemTriggerEvent::UpkeepOf { player: p2 })
            .len(),
        0
    );
    assert_eq!(
        reg.matching_triggers(&EmblemTriggerEvent::EndStepOf { player: p2 })
            .len(),
        1
    );
    "s23:emblem_isolation".to_owned()
}

fn s24_blink_shared_battlefield_fallback_layout() -> String {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let (old_id, new_id) = (ObjectId(70), ObjectId(71));
    let mut gs = GameState::new_game(FormatRules::Standard, vec![p1, p2]).expect("init");
    let mut shared_bf = ZoneContents::new(ZoneId(1), ZoneKind::Battlefield, None);
    shared_bf.push_top(old_id);
    let _ = gs.zones.insert(ZoneId(1), shared_bf);
    let _ = gs.permanents.insert(old_id, perm(70, 1, 2, 2, 3));
    let out =
        execute_target_blink(&mut gs, TargetBlink::immediate(old_id), Some(new_id)).expect("blink");
    assert_eq!(out.returned_id(), Some(new_id));
    assert!(!gs.zones[&ZoneId(1)].contains(old_id));
    assert!(gs.zones[&ZoneId(1)].contains(new_id));
    assert_eq!(gs.permanents[&new_id].controller, p1);
    "s24:blink_shared_bf".to_owned()
}

fn s25_delayed_blink_unconditioned_next_end_step_and_occupied_skip() -> String {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let (o1, o_block) = (ObjectId(80), ObjectId(81));
    let mut gs = GameState::new_game(FormatRules::Standard, vec![p1, p2]).expect("init");
    let _ = gs.permanents.insert(o1, perm(80, 1, 1, 2, 2));
    let _ = gs.permanents.insert(o_block, perm(81, 2, 2, 1, 1));
    let mut sched = BlinkScheduler::new();
    let _ = sched
        .execute_blink(&mut gs, TargetBlink::end_step(o1), None, None)
        .expect("pend");
    let mut next_id = 81; // collides with o_block; scheduler must skip to 82.
    let out = sched
        .flush_end_step_blinks(&mut gs, p2, &mut next_id)
        .expect("flush");
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].returned_id(), Some(ObjectId(82)));
    assert_eq!(next_id, 83);
    "s25:blink_id_skip".to_owned()
}

fn s26_manifest_sorcery_stays_exiled_and_occupied_error() -> String {
    let p1 = PlayerId(1);
    let mut gs = GameState::new_game(FormatRules::Standard, vec![p1, PlayerId(2)]).expect("init");
    let _ = gs.zones.insert(
        ZoneId(2),
        ZoneContents::new(ZoneId(2), ZoneKind::Exile, None),
    );
    let m = manifest_card(
        &mut gs,
        ObjectId(90),
        ManifestCardSpec {
            card_def_id: CardDefId::new("wrath"),
            owner: p1,
            controller: p1,
            kind: ManifestCardKind::Sorcery,
        },
    )
    .expect("manifest");
    assert_eq!(
        manifest_card(&mut gs, ObjectId(90), m.spec.clone()),
        Err(ManifestError::ObjectIdOccupied {
            object_id: ObjectId(90),
        })
    );
    let out = run_manifest_then_blink(&mut gs, &m, ObjectId(91)).expect("blink");
    assert!(matches!(
        out,
        ManifestBlinkOutcome::StayedExiledNonPermanent { .. }
    ));
    assert!(gs.zones[&ZoneId(2)].contains(ObjectId(90)));
    assert!(!gs.permanents.contains_key(&ObjectId(91)));
    "s26:manifest_sorcery".to_owned()
}

fn s27_exiled_counter_ledger_zero_and_saturation() -> String {
    let p1 = PlayerId(1);
    let oid = ObjectId(100);
    let mut led = ExiledCardCounterLedger::new();
    assert_eq!(led.add_counter(oid, ExiledCardCounterKind::Hit, 0), 0);
    assert_eq!(led.tracked_card_count(), 0);
    assert_eq!(
        led.add_counter(oid, ExiledCardCounterKind::Cage, u32::MAX),
        u32::MAX
    );
    assert_eq!(
        led.add_counter(oid, ExiledCardCounterKind::Cage, 10),
        u32::MAX
    );
    assert_eq!(led.add_counter(oid, ExiledCardCounterKind::Hit, 5), 5);
    assert_eq!(led.total_for(oid), u32::MAX);
    let _ = led.register_suspended(oid, p1, CardDefId::new("s"), 0);
    assert!(!led.has_counter_kind(oid, &ExiledCardCounterKind::Time));
    "s27:exiled_ledger_sat".to_owned()
}

fn s28_coin_flip_seeded_fallback_determinism() -> String {
    let p1 = PlayerId(1);
    let mut a = CoinFlipQueue::new(4242);
    let mut b = CoinFlipQueue::new(4242);
    let seq_a: Vec<_> = (0..8).map(|_| a.flip_uncalled(p1).result).collect();
    let seq_b: Vec<_> = (0..8).map(|_| b.flip_uncalled(p1).result).collect();
    assert_eq!(seq_a, seq_b);
    assert!(a.heads_total() + a.tails_total() == 8);
    "s28:coin_determinism".to_owned()
}

fn s29_battle_registry_unknown_id_errors() -> String {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let bid = ObjectId(777);
    let mut reg = BattleRegistry::new();
    assert_eq!(
        reg.change_protector(bid, p2),
        Err(BattleLifecycleError::UnknownBattle(bid))
    );
    assert_eq!(
        reg.apply_combat_damage(bid, p1, 1),
        Err(BattleLifecycleError::UnknownBattle(bid))
    );
    assert_eq!(
        reg.apply_noncombat_damage(bid, 1),
        Err(BattleLifecycleError::UnknownBattle(bid))
    );
    assert_eq!(
        reg.cast_transformed_backside(bid),
        Err(BattleLifecycleError::UnknownBattle(bid))
    );
    "s29:battle_unknown".to_owned()
}

fn s30_ordered_library_bottom_mismatch_diagnostic() -> String {
    let p1 = PlayerId(1);
    let mut lib = OrderedLibraryHarness::new();
    lib.init_top_to_bottom(p1, ["X", "Y", "Z"]);
    let err = lib
        .assert_bottom_order(p1, &["Y", "Q"])
        .expect_err("bottom mismatch");
    assert_eq!(err.edge, "bottom");
    assert_eq!(err.first_diff_index, Some(1));
    assert!(lib.assert_bottom_order(p1, &["Y", "Z"]).is_ok());
    "s30:lib_bottom_diag".to_owned()
}

fn s31_blitz_unknown_and_speed_reset_turn_trigger() -> String {
    let p1 = PlayerId(1);
    let mut bt = BlitzTracker::new();
    assert_eq!(
        bt.record_permanent_dies(ObjectId(55)),
        Err(BlitzError::UnknownBlitzedPermanent(ObjectId(55)))
    );
    assert_eq!(
        bt.record_left_battlefield_non_death(ObjectId(55)),
        Err(BlitzError::UnknownBlitzedPermanent(ObjectId(55)))
    );
    let mut st = SpeedTracker::new();
    let _ = st.start_your_engines(p1);
    let _ = st.record_opponent_life_loss(p1, 1, 1).expect("inc 1");
    st.reset_turn_trigger(p1);
    let second = st.record_opponent_life_loss(p1, 1, 1).expect("inc 2");
    assert!(second.incremented);
    assert_eq!(second.current, 3);
    "s31:blitz_speed_edge".to_owned()
}

fn s32_json_roundtrip_across_g150_g151_state() -> String {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut br = BattleRegistry::new();
    let _ = br
        .register_siege(ObjectId(1), p1, p2, 5, "F", "B")
        .expect("reg");
    let br2: BattleRegistry =
        serde_json::from_str(&serde_json::to_string(&br).expect("ser")).expect("de");
    assert_eq!(br, br2);

    let mut q = CoinFlipQueue::new(9);
    let _ = q.enqueue_face(CoinFace::Heads);
    let q2: CoinFlipQueue =
        serde_json::from_str(&serde_json::to_string(&q).expect("ser")).expect("de");
    assert_eq!(q, q2);

    let mut led = ExiledCardCounterLedger::new();
    let _ = led.register_suspended(ObjectId(2), p1, CardDefId::new("susp"), 3);
    let led2: ExiledCardCounterLedger =
        serde_json::from_str(&serde_json::to_string(&led).expect("ser")).expect("de");
    assert_eq!(led, led2);

    let mut pq = ResolveChoiceQueue::new();
    pq.enqueue(["a", "b"]);
    let pq2: ResolveChoiceQueue =
        serde_json::from_str(&serde_json::to_string(&pq).expect("ser")).expect("de");
    assert_eq!(pq, pq2);
    "s32:json_roundtrip".to_owned()
}

#[test]
fn g210_1_g150_g151_comprehensive_rules_matrix() {
    let outcomes = vec![
        s01_battle_registry_siege_lifecycle_and_errors(),
        s02_battle_registry_zero_defense_starts_defeated(),
        s03_blitz_tracker_end_step_death_and_bounce(),
        s04_speed_tracker_once_per_turn_and_max_speed(),
        s05_planar_deck_walk_chaos_and_cost_escalation(),
        s06_planar_die_empty_deck_failure_is_atomic(),
        s07_ordered_library_harness_top_bottom_and_shuffle(),
        s08_batched_rollback_scope_nested_commit_and_abort(),
        s09_immediate_blink_syncs_per_player_bf_and_resets_state(),
        s10_delayed_end_step_blink_exile_and_return_zone_sync(),
        s11_blink_token_ceases_and_error_guards(),
        s12_manifest_blink_permanent_and_nonpermanent_zone_sync(),
        s13_exiled_card_counter_ledger_suspend_upkeep(),
        s14_emblem_effect_registry_immutability_and_queries(),
        s15_coin_flip_queue_scripted_triggers_and_stats(),
        s16_range_of_influence_circular_distance_and_elimination(),
        s17_push_pod_triggers_apnap_range_and_suborder(),
        s18_eliminate_player_and_cleanup_stack_preserves_lifo(),
        s19_target_selection_all_legality_checks_and_rollback(),
        s20_target_controller_filters_you_and_opponent(),
        s21_resolve_player_choice_scripted_errors_and_ai_tiebreak(),
        s22_resolve_choice_empty_options_and_zero_min(),
        s23_emblem_static_and_triggered_isolation_across_players(),
        s24_blink_shared_battlefield_fallback_layout(),
        s25_delayed_blink_unconditioned_next_end_step_and_occupied_skip(),
        s26_manifest_sorcery_stays_exiled_and_occupied_error(),
        s27_exiled_counter_ledger_zero_and_saturation(),
        s28_coin_flip_seeded_fallback_determinism(),
        s29_battle_registry_unknown_id_errors(),
        s30_ordered_library_bottom_mismatch_diagnostic(),
        s31_blitz_unknown_and_speed_reset_turn_trigger(),
        s32_json_roundtrip_across_g150_g151_state(),
    ];
    assert_eq!(outcomes.len(), 32);
    let transcript = outcomes.join("|");
    let digest = fnv1a_64(transcript.as_bytes());
    const EXPECTED_DIGEST: u64 = 0x62d7_69e7_daff_cef4;
    assert_eq!(
        digest, EXPECTED_DIGEST,
        "G210.1 digest drift: transcript={transcript}"
    );
    println!("G210_1_DIGEST=0x{digest:016x} SCENARIOS={}", outcomes.len());
}
