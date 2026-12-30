#![forbid(unsafe_code)]
//! Wave G150.2 clean-room parity suite covering 54 executed scenarios across:
//! - Temporary exile-and-return blink (12 scenarios, CR 701.15 / CR 400.7 / CR 111.8)
//! - Manifest / face-down blink (10 scenarios, CR 701.34 / CR 708)
//! - Counters on exiled cards & Suspend upkeep (10 scenarios, CR 702.62 / CR 702.126)
//! - Command-zone emblem effect registry (11 scenarios, CR 114)
//! - Deterministic coin-flip queue & triggers (11 scenarios, CR 705)
//!
//! Includes explicit negative mismatch diagnostic tests verifying deliberate
//! assertion mismatches fail loudly with structured error strings.

use std::collections::BTreeMap;

use ef_mtg_rules::zones::AttachmentKind;
use ef_mtg_rules::{
    BattleCardState, BlinkError, BlinkScheduler, BlinkTiming, BlitzedMarker, CardDefId, CoinFace,
    CoinFlipQueue, CoinFlipTrigger, CoinFlipTriggerKind, CounterKind, EmblemEffectError,
    EmblemEffectKind, EmblemEffectRegistry, EmblemTriggerEvent, ExiledCardCounterKind,
    ExiledCardCounterLedger, FormatRules, GameState, MANIFEST_FACE_DOWN_DEF, MAX_PENDING_BLINKS,
    ManifestBlinkOutcome, ManifestCardKind, ManifestCardSpec, ManifestError, ObjectId,
    PermanentState, PlayerId, TapState, TargetBlink, execute_target_blink, manifest_card,
    run_manifest_then_blink,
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
    digest: Vec<(String, String, String)>,
}

fn new_two_player_game() -> (GameState, PlayerId, PlayerId) {
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    let gs = GameState::new_game(FormatRules::Standard, vec![p0, p1]).expect("valid 2p game");
    (gs, p0, p1)
}

fn insert_perm(
    gs: &mut GameState,
    id: u64,
    def: &str,
    owner: PlayerId,
    controller: PlayerId,
    pt: (i32, i32),
    is_creature: bool,
) -> ObjectId {
    let oid = ObjectId(id);
    let perm = PermanentState {
        object_id: oid,
        card_def_id: CardDefId::new(def),
        controller,
        owner,
        tapped_state: TapState::Untapped,
        counters: BTreeMap::new(),
        power: pt.0,
        toughness: pt.1,
        marked_damage: 0,
        is_creature,
    };
    let _ = gs.permanents.insert(oid, perm);
    oid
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

// ---------------------------------------------------------------------------
// 1. Temporary Exile-and-Return Blink (12 scenarios)
// ---------------------------------------------------------------------------

fn blink_01_immediate_fresh_id() -> Result<String, String> {
    let (mut gs, p0, _) = new_two_player_game();
    let old_id = insert_perm(&mut gs, 10, "mulldrifter", p0, p0, (2, 2), true);
    let out = execute_target_blink(&mut gs, TargetBlink::immediate(old_id), Some(ObjectId(11)))
        .map_err(|e| e.to_string())?;
    expect_eq("timing", out.timing, BlinkTiming::Immediate)?;
    expect_eq("returned_id", out.returned_id(), Some(ObjectId(11)))?;
    expect_true("old_removed", !gs.permanents.contains_key(&old_id))?;
    expect_true("new_present", gs.permanents.contains_key(&ObjectId(11)))?;
    expect_true("ltb", out.ltb_triggered)?;
    expect_true("etb", out.etb_triggered)?;
    Ok("fresh_id=11".to_owned())
}

fn blink_02_strips_counters() -> Result<String, String> {
    let (mut gs, p0, _) = new_two_player_game();
    let old_id = insert_perm(&mut gs, 20, "hydroid", p0, p0, (1, 1), true);
    let perm = gs.permanents.get_mut(&old_id).expect("present");
    let _ = perm.counters.insert(CounterKind::PlusOnePlusOne, 4);
    let _ = perm.counters.insert(CounterKind::Stun, 2);
    let out = execute_target_blink(&mut gs, TargetBlink::immediate(old_id), Some(ObjectId(21)))
        .map_err(|e| e.to_string())?;
    expect_eq(
        "prev_plus_one",
        out.lki
            .previous_counters
            .get(&CounterKind::PlusOnePlusOne)
            .copied(),
        Some(4),
    )?;
    let ret = gs.permanents.get(&ObjectId(21)).expect("returned");
    expect_true("counters_empty", ret.counters.is_empty())?;
    Ok("stripped=6".to_owned())
}

fn blink_03_clears_marked_damage() -> Result<String, String> {
    let (mut gs, p0, _) = new_two_player_game();
    let old_id = insert_perm(&mut gs, 30, "wall", p0, p0, (0, 6), true);
    gs.permanents
        .get_mut(&old_id)
        .expect("present")
        .marked_damage = 5;
    let out = execute_target_blink(&mut gs, TargetBlink::immediate(old_id), Some(ObjectId(31)))
        .map_err(|e| e.to_string())?;
    expect_eq("lki_damage", out.lki.previous_marked_damage, 5)?;
    expect_eq(
        "returned_damage",
        gs.permanents.get(&ObjectId(31)).expect("ret").marked_damage,
        0,
    )?;
    Ok("dmg=5->0".to_owned())
}

fn blink_04_untaps_tapped_permanent() -> Result<String, String> {
    let (mut gs, p0, _) = new_two_player_game();
    let old_id = insert_perm(&mut gs, 40, "looter", p0, p0, (1, 3), true);
    gs.permanents
        .get_mut(&old_id)
        .expect("present")
        .tapped_state = TapState::Tapped;
    let out = execute_target_blink(&mut gs, TargetBlink::immediate(old_id), Some(ObjectId(41)))
        .map_err(|e| e.to_string())?;
    expect_eq(
        "lki_tapped",
        out.lki.previous_tapped_state,
        TapState::Tapped,
    )?;
    expect_eq(
        "returned_untapped",
        gs.permanents.get(&ObjectId(41)).expect("ret").tapped_state,
        TapState::Untapped,
    )?;
    Ok("untapped".to_owned())
}

fn blink_05_detaches_auras_and_equipment() -> Result<String, String> {
    let (mut gs, p0, _) = new_two_player_game();
    let old_id = insert_perm(&mut gs, 50, "knight", p0, p0, (2, 2), true);
    let aura = insert_perm(&mut gs, 51, "rancor", p0, p0, (0, 0), false);
    let equip = insert_perm(&mut gs, 52, "sword", p0, p0, (0, 0), false);
    gs.attachments
        .attach(aura, old_id, AttachmentKind::Aura)
        .expect("attach aura");
    gs.attachments
        .attach(equip, old_id, AttachmentKind::Equipment)
        .expect("attach equipment");
    let out = execute_target_blink(&mut gs, TargetBlink::immediate(old_id), Some(ObjectId(53)))
        .map_err(|e| e.to_string())?;
    expect_eq("detached_count", out.lki.detached_attachments.len(), 2)?;
    expect_true(
        "none_attached_old",
        gs.attachments.attachments_on(old_id).is_empty(),
    )?;
    expect_true(
        "none_attached_new",
        gs.attachments.attachments_on(ObjectId(53)).is_empty(),
    )?;
    Ok("detached=2".to_owned())
}

fn blink_06_returns_under_owner_control() -> Result<String, String> {
    let (mut gs, p0, p1) = new_two_player_game();
    let old_id = insert_perm(&mut gs, 60, "stolen_titan", p0, p1, (6, 6), true);
    let out = execute_target_blink(&mut gs, TargetBlink::immediate(old_id), Some(ObjectId(61)))
        .map_err(|e| e.to_string())?;
    expect_eq("prev_ctrl", out.lki.previous_controller, p1)?;
    let ret = gs.permanents.get(&ObjectId(61)).expect("ret");
    expect_eq("new_ctrl", ret.controller, p0)?;
    expect_eq("owner", ret.owner, p0)?;
    Ok("ctrl=p1->p0".to_owned())
}

fn blink_07_clears_blitz_battle_attacking() -> Result<String, String> {
    let (mut gs, p0, p1) = new_two_player_game();
    let old_id = insert_perm(&mut gs, 70, "siege_blitz", p0, p0, (4, 3), true);
    let _ = gs.attacking_objects.insert(old_id);
    let _ = gs.blitzed.insert(old_id, BlitzedMarker::new(p0));
    let battle = BattleCardState::new_siege(old_id, p0, p1, 4).expect("valid siege");
    let _ = gs.battles.insert(old_id, battle);
    let out = execute_target_blink(&mut gs, TargetBlink::immediate(old_id), Some(ObjectId(71)))
        .map_err(|e| e.to_string())?;
    expect_true("prev_attacking", out.lki.previous_markers.attacking)?;
    expect_true("prev_blitzed", out.lki.previous_markers.blitzed)?;
    expect_true("prev_battle", out.lki.previous_markers.battle)?;
    expect_true("no_attack_old", !gs.attacking_objects.contains(&old_id))?;
    expect_true("no_blitz_old", !gs.blitzed.contains_key(&old_id))?;
    expect_true("no_battle_old", !gs.battles.contains_key(&old_id))?;
    Ok("cleared_flags=3".to_owned())
}

fn blink_08_delayed_end_step_holds_then_returns() -> Result<String, String> {
    let (mut gs, p0, p1) = new_two_player_game();
    let old_id = insert_perm(&mut gs, 80, "flickerwisp_target", p0, p0, (3, 2), true);
    let mut sched = BlinkScheduler::new();
    let exile = sched
        .execute_blink(&mut gs, TargetBlink::end_step(old_id), None, Some(p0))
        .map_err(|e| e.to_string())?;
    expect_true("pending_flag", exile.is_pending_end_step())?;
    expect_eq("returned_none", exile.returned_id(), None)?;
    expect_true("off_board", !gs.permanents.contains_key(&old_id))?;
    expect_eq("sched_len", sched.pending_len(), 1)?;

    // Wrong player's end step does not flush.
    let mut next_id = 81u64;
    let wrong = sched
        .flush_end_step_blinks(&mut gs, p1, &mut next_id)
        .map_err(|e| e.to_string())?;
    expect_true("wrong_step_empty", wrong.is_empty())?;
    expect_eq("still_pending", sched.pending_len(), 1)?;

    // Matching end step returns with fresh ID and ETB trigger.
    let flushed = sched
        .flush_end_step_blinks(&mut gs, p0, &mut next_id)
        .map_err(|e| e.to_string())?;
    expect_eq("flushed_len", flushed.len(), 1)?;
    expect_eq("flushed_id", flushed[0].returned_id(), Some(ObjectId(81)))?;
    expect_true("flushed_etb", flushed[0].etb_triggered)?;
    expect_true("on_board", gs.permanents.contains_key(&ObjectId(81)))?;
    expect_true("sched_empty", sched.is_empty())?;
    Ok("delayed_returned=81".to_owned())
}

fn blink_09_delayed_multiple_fifo_return() -> Result<String, String> {
    let (mut gs, p0, _) = new_two_player_game();
    let a = insert_perm(&mut gs, 90, "card_a", p0, p0, (1, 1), true);
    let b = insert_perm(&mut gs, 91, "card_b", p0, p0, (2, 2), true);
    let mut sched = BlinkScheduler::new();
    let _ = sched
        .execute_blink(&mut gs, TargetBlink::end_step(a), None, None)
        .map_err(|e| e.to_string())?;
    let _ = sched
        .execute_blink(&mut gs, TargetBlink::end_step(b), None, None)
        .map_err(|e| e.to_string())?;
    let mut next_id = 200u64;
    let flushed = sched
        .flush_end_step_blinks(&mut gs, p0, &mut next_id)
        .map_err(|e| e.to_string())?;
    expect_eq("len", flushed.len(), 2)?;
    expect_eq("first_old", flushed[0].lki.old_id, a)?;
    expect_eq("second_old", flushed[1].lki.old_id, b)?;
    expect_eq("first_new", flushed[0].returned_id(), Some(ObjectId(200)))?;
    expect_eq("second_new", flushed[1].returned_id(), Some(ObjectId(201)))?;
    Ok("fifo=200,201".to_owned())
}

fn blink_10_token_ceases_on_blink() -> Result<String, String> {
    let (mut gs, p0, _) = new_two_player_game();
    let tok = insert_perm(&mut gs, 100, "treasure_token", p0, p0, (1, 1), true);
    let out = execute_target_blink(&mut gs, TargetBlink::immediate(tok).as_token(), None)
        .map_err(|e| e.to_string())?;
    expect_true("ceased", out.ceased_as_token())?;
    expect_eq("returned_none", out.returned_id(), None)?;
    expect_true("etb_false", !out.etb_triggered)?;
    expect_true("gone", !gs.permanents.contains_key(&tok))?;
    Ok("token_ceased".to_owned())
}

fn blink_11_rejects_missing_and_colliding_ids() -> Result<String, String> {
    let (mut gs, p0, _) = new_two_player_game();
    let existing = insert_perm(&mut gs, 110, "bear", p0, p0, (2, 2), true);
    let blocker = insert_perm(&mut gs, 111, "elf", p0, p0, (1, 1), true);
    let err_missing = execute_target_blink(&mut gs, TargetBlink::immediate(ObjectId(999)), None);
    expect_eq(
        "missing_err",
        err_missing.unwrap_err(),
        BlinkError::TargetNotOnBattlefield {
            target_id: ObjectId(999),
        },
    )?;
    let err_same = execute_target_blink(&mut gs, TargetBlink::immediate(existing), Some(existing));
    expect_eq(
        "same_err",
        err_same.unwrap_err(),
        BlinkError::FreshIdEqualsOldId {
            old_id: existing,
            fresh_id: existing,
        },
    )?;
    let err_occ = execute_target_blink(&mut gs, TargetBlink::immediate(existing), Some(blocker));
    expect_eq(
        "occupied_err",
        err_occ.unwrap_err(),
        BlinkError::FreshIdOccupied { fresh_id: blocker },
    )?;
    Ok("errors=3".to_owned())
}

fn blink_12_scheduler_capacity_enforced() -> Result<String, String> {
    let (mut gs, p0, _) = new_two_player_game();
    let mut sched = BlinkScheduler::new();
    for i in 0..MAX_PENDING_BLINKS {
        let oid = insert_perm(&mut gs, 1000 + i as u64, "mote", p0, p0, (1, 1), true);
        let _ = sched
            .execute_blink(&mut gs, TargetBlink::end_step(oid), None, Some(p0))
            .map_err(|e| e.to_string())?;
    }
    let overflow = insert_perm(&mut gs, 5000, "extra", p0, p0, (1, 1), true);
    let err = sched
        .execute_blink(&mut gs, TargetBlink::end_step(overflow), None, Some(p0))
        .unwrap_err();
    expect_eq(
        "overflow_err",
        err,
        BlinkError::SchedulerFull {
            max: MAX_PENDING_BLINKS,
        },
    )?;
    expect_true(
        "overflow_still_on_board",
        gs.permanents.contains_key(&overflow),
    )?;
    Ok(format!("cap={MAX_PENDING_BLINKS}"))
}

// ---------------------------------------------------------------------------
// 2. Manifest / Face-Down Blink (10 scenarios)
// ---------------------------------------------------------------------------

fn manifest_01_creates_face_down_2_2() -> Result<String, String> {
    let (mut gs, p0, _) = new_two_player_game();
    let man = manifest_card(
        &mut gs,
        ObjectId(300),
        ManifestCardSpec {
            card_def_id: CardDefId::new("phyrexian_dreadnought"),
            owner: p0,
            controller: p0,
            kind: ManifestCardKind::Permanent {
                power: 12,
                toughness: 12,
                is_creature: true,
            },
        },
    )
    .map_err(|e| e.to_string())?;
    let p = gs.permanents.get(&man.face_down_id).expect("manifested");
    expect_eq("def", p.card_def_id.as_str(), MANIFEST_FACE_DOWN_DEF)?;
    expect_eq("pt", (p.power, p.toughness), (2, 2))?;
    expect_true("is_creature", p.is_creature)?;
    expect_true("face_down", man.is_face_down)?;
    Ok("face_down=2/2".to_owned())
}

fn manifest_02_creature_returns_face_up_full_stats() -> Result<String, String> {
    let (mut gs, p0, _) = new_two_player_game();
    let man = manifest_card(
        &mut gs,
        ObjectId(301),
        ManifestCardSpec {
            card_def_id: CardDefId::new("dreadnought"),
            owner: p0,
            controller: p0,
            kind: ManifestCardKind::Permanent {
                power: 12,
                toughness: 12,
                is_creature: true,
            },
        },
    )
    .map_err(|e| e.to_string())?;
    let out = run_manifest_then_blink(&mut gs, &man, ObjectId(302)).map_err(|e| e.to_string())?;
    match out {
        ManifestBlinkOutcome::ReturnedFaceUp {
            new_id,
            power,
            toughness,
            etb_triggered,
            ..
        } => {
            expect_eq("new_id", new_id, ObjectId(302))?;
            expect_eq("pt", (power, toughness), (12, 12))?;
            expect_true("etb", etb_triggered)?;
        }
        other => return Err(format!("unexpected outcome: {other:?}")),
    }
    let ret = gs.permanents.get(&ObjectId(302)).expect("returned");
    expect_eq("card_def", ret.card_def_id.as_str(), "dreadnought")?;
    expect_eq("board_pt", (ret.power, ret.toughness), (12, 12))?;
    Ok("restored=12/12".to_owned())
}

fn manifest_03_instant_stays_exiled() -> Result<String, String> {
    let (mut gs, p0, _) = new_two_player_game();
    let man = manifest_card(
        &mut gs,
        ObjectId(310),
        ManifestCardSpec {
            card_def_id: CardDefId::new("counterspell"),
            owner: p0,
            controller: p0,
            kind: ManifestCardKind::Instant,
        },
    )
    .map_err(|e| e.to_string())?;
    let out = run_manifest_then_blink(&mut gs, &man, ObjectId(311)).map_err(|e| e.to_string())?;
    match out {
        ManifestBlinkOutcome::StayedExiledNonPermanent {
            card_def_id,
            etb_triggered,
            ..
        } => {
            expect_eq("def", card_def_id.as_str(), "counterspell")?;
            expect_true("no_etb", !etb_triggered)?;
        }
        other => return Err(format!("unexpected outcome: {other:?}")),
    }
    expect_true("old_gone", !gs.permanents.contains_key(&ObjectId(310)))?;
    expect_true("new_absent", !gs.permanents.contains_key(&ObjectId(311)))?;
    Ok("instant_exiled".to_owned())
}

fn manifest_04_sorcery_stays_exiled() -> Result<String, String> {
    let (mut gs, p0, _) = new_two_player_game();
    let man = manifest_card(
        &mut gs,
        ObjectId(320),
        ManifestCardSpec {
            card_def_id: CardDefId::new("wrath_of_god"),
            owner: p0,
            controller: p0,
            kind: ManifestCardKind::Sorcery,
        },
    )
    .map_err(|e| e.to_string())?;
    let out = run_manifest_then_blink(&mut gs, &man, ObjectId(321)).map_err(|e| e.to_string())?;
    expect_true(
        "stayed_exiled",
        matches!(out, ManifestBlinkOutcome::StayedExiledNonPermanent { .. }),
    )?;
    expect_true("board_empty", gs.permanents.is_empty())?;
    Ok("sorcery_exiled".to_owned())
}

fn manifest_05_non_creature_permanent_returns_as_non_creature() -> Result<String, String> {
    let (mut gs, p0, _) = new_two_player_game();
    let man = manifest_card(
        &mut gs,
        ObjectId(330),
        ManifestCardSpec {
            card_def_id: CardDefId::new("sol_ring"),
            owner: p0,
            controller: p0,
            kind: ManifestCardKind::Permanent {
                power: 0,
                toughness: 0,
                is_creature: false,
            },
        },
    )
    .map_err(|e| e.to_string())?;
    let _ = run_manifest_then_blink(&mut gs, &man, ObjectId(331)).map_err(|e| e.to_string())?;
    let ret = gs.permanents.get(&ObjectId(331)).expect("sol_ring");
    expect_true("non_creature", !ret.is_creature)?;
    expect_eq("def", ret.card_def_id.as_str(), "sol_ring")?;
    Ok("artifact_face_up".to_owned())
}

fn manifest_06_strips_counters_and_damage() -> Result<String, String> {
    let (mut gs, p0, _) = new_two_player_game();
    let man = manifest_card(
        &mut gs,
        ObjectId(340),
        ManifestCardSpec {
            card_def_id: CardDefId::new("tarmogoyf"),
            owner: p0,
            controller: p0,
            kind: ManifestCardKind::Permanent {
                power: 0,
                toughness: 1,
                is_creature: true,
            },
        },
    )
    .map_err(|e| e.to_string())?;
    let p = gs.permanents.get_mut(&ObjectId(340)).expect("present");
    let _ = p.counters.insert(CounterKind::PlusOnePlusOne, 3);
    p.marked_damage = 1;
    p.tapped_state = TapState::Tapped;
    let out = run_manifest_then_blink(&mut gs, &man, ObjectId(341)).map_err(|e| e.to_string())?;
    match out {
        ManifestBlinkOutcome::ReturnedFaceUp {
            stripped_counters, ..
        } => {
            expect_eq(
                "stripped",
                stripped_counters.get(&CounterKind::PlusOnePlusOne).copied(),
                Some(3),
            )?;
        }
        other => return Err(format!("unexpected outcome: {other:?}")),
    }
    let ret = gs.permanents.get(&ObjectId(341)).expect("ret");
    expect_true("no_counters", ret.counters.is_empty())?;
    expect_eq("damage_zero", ret.marked_damage, 0)?;
    expect_eq("untapped", ret.tapped_state, TapState::Untapped)?;
    Ok("stripped_reset".to_owned())
}

fn manifest_07_detaches_aura_on_instant_exile() -> Result<String, String> {
    let (mut gs, p0, _) = new_two_player_game();
    let man = manifest_card(
        &mut gs,
        ObjectId(350),
        ManifestCardSpec {
            card_def_id: CardDefId::new("opt"),
            owner: p0,
            controller: p0,
            kind: ManifestCardKind::Instant,
        },
    )
    .map_err(|e| e.to_string())?;
    let aura = insert_perm(&mut gs, 351, "pacifism", p0, p0, (0, 0), false);
    gs.attachments
        .attach(aura, ObjectId(350), AttachmentKind::Aura)
        .expect("attach aura");
    let out = run_manifest_then_blink(&mut gs, &man, ObjectId(352)).map_err(|e| e.to_string())?;
    match out {
        ManifestBlinkOutcome::StayedExiledNonPermanent {
            detached_attachments,
            ..
        } => {
            expect_eq("detached", detached_attachments, vec![aura])?;
        }
        other => return Err(format!("unexpected outcome: {other:?}")),
    }
    expect_true(
        "unattached",
        gs.attachments.attachments_on(ObjectId(350)).is_empty(),
    )?;
    Ok("aura_detached".to_owned())
}

fn manifest_08_stolen_manifest_returns_to_owner() -> Result<String, String> {
    let (mut gs, p0, p1) = new_two_player_game();
    let man = manifest_card(
        &mut gs,
        ObjectId(360),
        ManifestCardSpec {
            card_def_id: CardDefId::new("primeval_titan"),
            owner: p0,
            controller: p1,
            kind: ManifestCardKind::Permanent {
                power: 6,
                toughness: 6,
                is_creature: true,
            },
        },
    )
    .map_err(|e| e.to_string())?;
    let _ = run_manifest_then_blink(&mut gs, &man, ObjectId(361)).map_err(|e| e.to_string())?;
    let ret = gs.permanents.get(&ObjectId(361)).expect("ret");
    expect_eq("owner_ctrl", ret.controller, p0)?;
    Ok("owner=p0".to_owned())
}

fn manifest_09_rejects_occupied_face_down_and_fresh_ids() -> Result<String, String> {
    let (mut gs, p0, _) = new_two_player_game();
    let _ = insert_perm(&mut gs, 370, "existing", p0, p0, (1, 1), true);
    let err_occ = manifest_card(
        &mut gs,
        ObjectId(370),
        ManifestCardSpec {
            card_def_id: CardDefId::new("x"),
            owner: p0,
            controller: p0,
            kind: ManifestCardKind::Instant,
        },
    )
    .unwrap_err();
    expect_eq(
        "occ_err",
        err_occ,
        ManifestError::ObjectIdOccupied {
            object_id: ObjectId(370),
        },
    )?;

    let man = manifest_card(
        &mut gs,
        ObjectId(371),
        ManifestCardSpec {
            card_def_id: CardDefId::new("elf"),
            owner: p0,
            controller: p0,
            kind: ManifestCardKind::Permanent {
                power: 1,
                toughness: 1,
                is_creature: true,
            },
        },
    )
    .map_err(|e| e.to_string())?;
    let err_same = run_manifest_then_blink(&mut gs, &man, ObjectId(371)).unwrap_err();
    expect_eq(
        "same_err",
        err_same,
        ManifestError::FreshIdEqualsOldId {
            old_id: ObjectId(371),
            fresh_id: ObjectId(371),
        },
    )?;
    Ok("errors=2".to_owned())
}

fn manifest_10_missing_manifest_rejected() -> Result<String, String> {
    let (mut gs, p0, _) = new_two_player_game();
    let man = manifest_card(
        &mut gs,
        ObjectId(380),
        ManifestCardSpec {
            card_def_id: CardDefId::new("angel"),
            owner: p0,
            controller: p0,
            kind: ManifestCardKind::Permanent {
                power: 4,
                toughness: 4,
                is_creature: true,
            },
        },
    )
    .map_err(|e| e.to_string())?;
    let _ = gs.permanents.remove(&ObjectId(380));
    let err = run_manifest_then_blink(&mut gs, &man, ObjectId(381)).unwrap_err();
    expect_eq(
        "missing_err",
        err,
        ManifestError::NotOnBattlefield {
            object_id: ObjectId(380),
        },
    )?;
    Ok("missing_rejected".to_owned())
}

// ---------------------------------------------------------------------------
// 3. Counters on Exiled Cards & Suspend (10 scenarios)
// ---------------------------------------------------------------------------

fn exile_01_suspend_register_and_tick() -> Result<String, String> {
    let mut ledger = ExiledCardCounterLedger::new();
    let p0 = PlayerId(0);
    let oid = ObjectId(400);
    let n = ledger.register_suspended(oid, p0, CardDefId::new("ancestral_vision"), 2);
    expect_eq("initial_time", n, 2)?;
    let t1 = ledger.tick_suspend_upkeep(p0);
    expect_eq("t1_ticked", t1.ticked_cards, vec![oid])?;
    expect_true("t1_no_free_cast", t1.free_cast_triggers.is_empty())?;
    expect_eq(
        "after_t1",
        ledger.count(oid, &ExiledCardCounterKind::Time),
        1,
    )?;
    let t2 = ledger.tick_suspend_upkeep(p0);
    expect_eq("t2_free_cast_len", t2.free_cast_triggers.len(), 1)?;
    expect_eq(
        "t2_def",
        t2.free_cast_triggers[0].card_def_id.as_str(),
        "ancestral_vision",
    )?;
    expect_eq(
        "after_t2",
        ledger.count(oid, &ExiledCardCounterKind::Time),
        0,
    )?;
    Ok("suspend_fired".to_owned())
}

fn exile_02_suspend_only_ticks_owner_upkeep() -> Result<String, String> {
    let mut ledger = ExiledCardCounterLedger::new();
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    let oid = ObjectId(401);
    let _ = ledger.register_suspended(oid, p0, CardDefId::new("rift_bolt"), 1);
    let opp = ledger.tick_suspend_upkeep(p1);
    expect_true("opp_no_tick", opp.ticked_cards.is_empty())?;
    expect_eq(
        "unchanged",
        ledger.count(oid, &ExiledCardCounterKind::Time),
        1,
    )?;
    let own = ledger.tick_suspend_upkeep(p0);
    expect_eq("own_fired", own.free_cast_triggers.len(), 1)?;
    Ok("owner_gated".to_owned())
}

fn exile_03_suspend_does_not_double_fire() -> Result<String, String> {
    let mut ledger = ExiledCardCounterLedger::new();
    let p0 = PlayerId(0);
    let oid = ObjectId(402);
    let _ = ledger.register_suspended(oid, p0, CardDefId::new("lotus_bloom"), 1);
    let first = ledger.tick_suspend_upkeep(p0);
    let second = ledger.tick_suspend_upkeep(p0);
    expect_eq("first", first.free_cast_triggers.len(), 1)?;
    expect_true("second_empty", second.free_cast_triggers.is_empty())?;
    Ok("single_fire".to_owned())
}

fn exile_04_silver_counters_karn_style() -> Result<String, String> {
    let mut ledger = ExiledCardCounterLedger::new();
    let oid = ObjectId(410);
    let _ = ledger.add_counter_for_owner(
        oid,
        PlayerId(0),
        CardDefId::new("mox_opal"),
        ExiledCardCounterKind::Silver,
        1,
    );
    expect_true(
        "has_silver",
        ledger.has_counter_kind(oid, &ExiledCardCounterKind::Silver),
    )?;
    expect_eq(
        "cards_with_silver",
        ledger.cards_with_counter(&ExiledCardCounterKind::Silver),
        vec![oid],
    )?;
    Ok("silver=1".to_owned())
}

fn exile_05_hit_counters() -> Result<String, String> {
    let mut ledger = ExiledCardCounterLedger::new();
    let oid = ObjectId(420);
    let _ = ledger.add_counter(oid, ExiledCardCounterKind::Hit, 2);
    expect_eq("hit", ledger.count(oid, &ExiledCardCounterKind::Hit), 2)?;
    let _ = ledger.remove_counter(oid, &ExiledCardCounterKind::Hit, 1);
    expect_eq(
        "hit_after",
        ledger.count(oid, &ExiledCardCounterKind::Hit),
        1,
    )?;
    Ok("hit=2->1".to_owned())
}

fn exile_06_cage_counters() -> Result<String, String> {
    let mut ledger = ExiledCardCounterLedger::new();
    let oid = ObjectId(430);
    let _ = ledger.add_counter(oid, ExiledCardCounterKind::Cage, 1);
    expect_true(
        "has_cage",
        ledger.has_counter_kind(oid, &ExiledCardCounterKind::Cage),
    )?;
    expect_eq("total", ledger.total_for(oid), 1)?;
    Ok("cage=1".to_owned())
}

fn exile_07_custom_and_mixed_counters() -> Result<String, String> {
    let mut ledger = ExiledCardCounterLedger::new();
    let oid = ObjectId(440);
    let kind = ExiledCardCounterKind::Custom("void".to_owned());
    let _ = ledger.add_counter(oid, ExiledCardCounterKind::Time, 3);
    let _ = ledger.add_counter(oid, ExiledCardCounterKind::Silver, 1);
    let _ = ledger.add_counter(oid, kind.clone(), 2);
    expect_eq("total", ledger.total_for(oid), 6)?;
    expect_eq("void_count", ledger.count(oid, &kind), 2)?;
    Ok("mixed=6".to_owned())
}

fn exile_08_remove_prunes_zero_and_saturates() -> Result<String, String> {
    let mut ledger = ExiledCardCounterLedger::new();
    let oid = ObjectId(450);
    let _ = ledger.add_counter(oid, ExiledCardCounterKind::Hit, 2);
    let rem = ledger.remove_counter(oid, &ExiledCardCounterKind::Hit, 10);
    expect_eq("rem", rem, 0)?;
    expect_true(
        "pruned",
        ledger
            .cards_with_counter(&ExiledCardCounterKind::Hit)
            .is_empty(),
    )?;
    Ok("pruned_saturating".to_owned())
}

fn exile_09_clear_card_removes_all() -> Result<String, String> {
    let mut ledger = ExiledCardCounterLedger::new();
    let oid = ObjectId(460);
    let _ = ledger.add_counter(oid, ExiledCardCounterKind::Cage, 3);
    ledger.clear_card(oid);
    expect_eq("tracked", ledger.tracked_card_count(), 0)?;
    expect_eq("total", ledger.total_for(oid), 0)?;
    Ok("cleared".to_owned())
}

fn exile_10_deterministic_canonical_summary_and_serde() -> Result<String, String> {
    let mut ledger = ExiledCardCounterLedger::new();
    let _ = ledger.register_suspended(ObjectId(471), PlayerId(0), CardDefId::new("a"), 3);
    let _ = ledger.add_counter(ObjectId(470), ExiledCardCounterKind::Silver, 1);
    let json = serde_json::to_string(&ledger).map_err(|e| e.to_string())?;
    let roundtrip: ExiledCardCounterLedger =
        serde_json::from_str(&json).map_err(|e| e.to_string())?;
    expect_eq(
        "summary",
        roundtrip.canonical_summary(),
        ledger.canonical_summary(),
    )?;
    Ok(roundtrip.canonical_summary())
}

// ---------------------------------------------------------------------------
// 4. Command-Zone Emblems (11 scenarios)
// ---------------------------------------------------------------------------

fn emblem_01_resides_in_command_zone() -> Result<String, String> {
    let mut reg = EmblemEffectRegistry::new();
    reg.push_effect(
        ObjectId(500),
        PlayerId(0),
        "elspeth",
        "creatures get +2/+2",
        EmblemEffectKind::StaticPowerToughnessBonus {
            power: 2,
            toughness: 2,
        },
    )
    .map_err(|e| e.to_string())?;
    expect_eq("len", reg.len(), 1)?;
    expect_true(
        "in_cmd_zone",
        reg.as_base().for_controller(PlayerId(0))[0].in_command_zone,
    )?;
    Ok("cmd_zone=true".to_owned())
}

fn emblem_02_cannot_be_destroyed() -> Result<String, String> {
    let mut reg = EmblemEffectRegistry::new();
    reg.push_effect(
        ObjectId(501),
        PlayerId(0),
        "gideon",
        "indestructible",
        EmblemEffectKind::StaticKeywordGrant {
            keyword: "indestructible".to_owned(),
        },
    )
    .map_err(|e| e.to_string())?;
    let err = reg.attempt_destroy(ObjectId(501)).unwrap_err();
    expect_eq(
        "destroy_err",
        err,
        EmblemEffectError::ImmutableCommandZoneObject {
            emblem_id: ObjectId(501),
            action: "destroyed",
        },
    )?;
    expect_eq("still_present", reg.len(), 1)?;
    Ok("destroy_blocked".to_owned())
}

fn emblem_03_cannot_be_exiled() -> Result<String, String> {
    let mut reg = EmblemEffectRegistry::new();
    reg.push_effect(
        ObjectId(502),
        PlayerId(0),
        "koth",
        "mountains tap for damage",
        EmblemEffectKind::TriggeredDamage {
            on_event: EmblemTriggerEvent::UpkeepOf {
                player: PlayerId(0),
            },
            amount: 1,
        },
    )
    .map_err(|e| e.to_string())?;
    let err = reg.attempt_exile(ObjectId(502)).unwrap_err();
    expect_eq(
        "exile_err",
        err,
        EmblemEffectError::ImmutableCommandZoneObject {
            emblem_id: ObjectId(502),
            action: "exiled",
        },
    )?;
    expect_eq("still_present", reg.len(), 1)?;
    Ok("exile_blocked".to_owned())
}

fn emblem_04_cannot_be_bounced() -> Result<String, String> {
    let mut reg = EmblemEffectRegistry::new();
    reg.push_effect(
        ObjectId(503),
        PlayerId(0),
        "teferi",
        "draw card trigger",
        EmblemEffectKind::TriggeredDraw {
            on_event: EmblemTriggerEvent::CardDrawnBy {
                player: PlayerId(0),
            },
            count: 1,
        },
    )
    .map_err(|e| e.to_string())?;
    let err = reg.attempt_bounce(ObjectId(503)).unwrap_err();
    expect_eq(
        "bounce_err",
        err,
        EmblemEffectError::ImmutableCommandZoneObject {
            emblem_id: ObjectId(503),
            action: "bounced",
        },
    )?;
    expect_eq("still_present", reg.len(), 1)?;
    Ok("bounce_blocked".to_owned())
}

fn emblem_05_cumulative_pt_bonus() -> Result<String, String> {
    let mut reg = EmblemEffectRegistry::new();
    reg.push_effect(
        ObjectId(510),
        PlayerId(0),
        "elspeth",
        "+2/+2",
        EmblemEffectKind::StaticPowerToughnessBonus {
            power: 2,
            toughness: 2,
        },
    )
    .map_err(|e| e.to_string())?;
    reg.push_effect(
        ObjectId(511),
        PlayerId(0),
        "ajani",
        "+1/+3",
        EmblemEffectKind::StaticPowerToughnessBonus {
            power: 1,
            toughness: 3,
        },
    )
    .map_err(|e| e.to_string())?;
    expect_eq("p0_bonus", reg.passive_pt_bonus(PlayerId(0)), (3, 5))?;
    expect_eq("p1_bonus", reg.passive_pt_bonus(PlayerId(1)), (0, 0))?;
    Ok("bonus=+3/+5".to_owned())
}

fn emblem_06_cost_reduction_query() -> Result<String, String> {
    let mut reg = EmblemEffectRegistry::new();
    reg.push_effect(
        ObjectId(520),
        PlayerId(0),
        "jace",
        "spells cost 1 less",
        EmblemEffectKind::StaticCostReduction { generic: 1 },
    )
    .map_err(|e| e.to_string())?;
    reg.push_effect(
        ObjectId(521),
        PlayerId(0),
        "ugin",
        "spells cost 2 less",
        EmblemEffectKind::StaticCostReduction { generic: 2 },
    )
    .map_err(|e| e.to_string())?;
    expect_eq("reduction", reg.passive_cost_reduction(PlayerId(0)), 3)?;
    Ok("reduction=3".to_owned())
}

fn emblem_07_keyword_grant_query() -> Result<String, String> {
    let mut reg = EmblemEffectRegistry::new();
    reg.push_effect(
        ObjectId(530),
        PlayerId(0),
        "domri",
        "trample",
        EmblemEffectKind::StaticKeywordGrant {
            keyword: "trample".to_owned(),
        },
    )
    .map_err(|e| e.to_string())?;
    reg.push_effect(
        ObjectId(531),
        PlayerId(0),
        "elspeth",
        "indestructible",
        EmblemEffectKind::StaticKeywordGrant {
            keyword: "indestructible".to_owned(),
        },
    )
    .map_err(|e| e.to_string())?;
    expect_eq(
        "keywords",
        reg.passive_granted_keywords(PlayerId(0)),
        vec!["trample".to_owned(), "indestructible".to_owned()],
    )?;
    Ok("kw=2".to_owned())
}

fn emblem_08_triggered_draw_matches_exact_event() -> Result<String, String> {
    let mut reg = EmblemEffectRegistry::new();
    reg.push_effect(
        ObjectId(540),
        PlayerId(0),
        "tamiyo",
        "draw on spell cast",
        EmblemEffectKind::TriggeredDraw {
            on_event: EmblemTriggerEvent::SpellCastBy {
                player: PlayerId(0),
            },
            count: 1,
        },
    )
    .map_err(|e| e.to_string())?;
    let hit = reg.matching_triggers(&EmblemTriggerEvent::SpellCastBy {
        player: PlayerId(0),
    });
    let miss = reg.matching_triggers(&EmblemTriggerEvent::SpellCastBy {
        player: PlayerId(1),
    });
    expect_eq("hit_len", hit.len(), 1)?;
    expect_true("miss_empty", miss.is_empty())?;
    Ok("spell_draw_hit".to_owned())
}

fn emblem_09_triggered_token_creation() -> Result<String, String> {
    let mut reg = EmblemEffectRegistry::new();
    reg.push_effect(
        ObjectId(550),
        PlayerId(0),
        "sorin",
        "end step vampire token",
        EmblemEffectKind::TriggeredCreateToken {
            on_event: EmblemTriggerEvent::EndStepOf {
                player: PlayerId(0),
            },
            token_label: "vampire".to_owned(),
            power: 1,
            toughness: 1,
        },
    )
    .map_err(|e| e.to_string())?;
    let matches = reg.matching_triggers(&EmblemTriggerEvent::EndStepOf {
        player: PlayerId(0),
    });
    expect_eq("matches_len", matches.len(), 1)?;
    expect_eq("controller", matches[0].controller, PlayerId(0))?;
    Ok("token_trigger".to_owned())
}

fn emblem_10_triggered_life_gain_and_damage_order() -> Result<String, String> {
    let mut reg = EmblemEffectRegistry::new();
    let ev = EmblemTriggerEvent::AttackDeclaredBy {
        player: PlayerId(0),
    };
    reg.push_effect(
        ObjectId(560),
        PlayerId(0),
        "first",
        "gain 2 life",
        EmblemEffectKind::TriggeredLifeGain {
            on_event: ev.clone(),
            amount: 2,
        },
    )
    .map_err(|e| e.to_string())?;
    reg.push_effect(
        ObjectId(561),
        PlayerId(0),
        "second",
        "deal 3 damage",
        EmblemEffectKind::TriggeredDamage {
            on_event: ev.clone(),
            amount: 3,
        },
    )
    .map_err(|e| e.to_string())?;
    let matches = reg.matching_triggers(&ev);
    expect_eq("len", matches.len(), 2)?;
    expect_eq("order_0", matches[0].source_card.as_str(), "first")?;
    expect_eq("order_1", matches[1].source_card.as_str(), "second")?;
    Ok("ordered=first,second".to_owned())
}

fn emblem_11_multi_player_isolation() -> Result<String, String> {
    let mut reg = EmblemEffectRegistry::new();
    reg.push_effect(
        ObjectId(570),
        PlayerId(0),
        "p0_card",
        "draw",
        EmblemEffectKind::TriggeredDraw {
            on_event: EmblemTriggerEvent::UpkeepOf {
                player: PlayerId(0),
            },
            count: 1,
        },
    )
    .map_err(|e| e.to_string())?;
    reg.push_effect(
        ObjectId(571),
        PlayerId(1),
        "p1_card",
        "draw",
        EmblemEffectKind::TriggeredDraw {
            on_event: EmblemTriggerEvent::UpkeepOf {
                player: PlayerId(1),
            },
            count: 2,
        },
    )
    .map_err(|e| e.to_string())?;
    expect_eq("p0_count", reg.effects_for_controller(PlayerId(0)).len(), 1)?;
    expect_eq("p1_count", reg.effects_for_controller(PlayerId(1)).len(), 1)?;
    Ok("isolated".to_owned())
}

// ---------------------------------------------------------------------------
// 5. Deterministic Coin-Flip Queue (11 scenarios)
// ---------------------------------------------------------------------------

fn coin_01_scripted_heads_win() -> Result<String, String> {
    let mut q = CoinFlipQueue::new(42);
    expect_true("enqueue", q.enqueue_face(CoinFace::Heads))?;
    let out = q.flip_with_call(PlayerId(0), CoinFace::Heads);
    expect_eq("result", out.result, CoinFace::Heads)?;
    expect_true("won", out.won)?;
    expect_true("scripted", out.from_scripted_queue)?;
    Ok("heads_win".to_owned())
}

fn coin_02_scripted_tails_loss() -> Result<String, String> {
    let mut q = CoinFlipQueue::new(42);
    let _ = q.enqueue_face(CoinFace::Tails);
    let out = q.flip_with_call(PlayerId(0), CoinFace::Heads);
    expect_eq("result", out.result, CoinFace::Tails)?;
    expect_true("lost", !out.won)?;
    Ok("tails_loss".to_owned())
}

fn coin_03_calling_tails_correctly_wins() -> Result<String, String> {
    let mut q = CoinFlipQueue::new(42);
    let _ = q.enqueue_face(CoinFace::Tails);
    let out = q.flip_with_call(PlayerId(0), CoinFace::Tails);
    expect_true("won", out.won)?;
    expect_eq("called", out.called, Some(CoinFace::Tails))?;
    Ok("called_tails_win".to_owned())
}

fn coin_04_fifo_batch_ordering() -> Result<String, String> {
    let mut q = CoinFlipQueue::new(1);
    let seq = [
        CoinFace::Heads,
        CoinFace::Tails,
        CoinFace::Tails,
        CoinFace::Heads,
    ];
    expect_eq("added", q.enqueue_faces(seq), 4)?;
    let got: Vec<CoinFace> = (0..4)
        .map(|_| q.flip_uncalled(PlayerId(0)).result)
        .collect();
    expect_eq("fifo", got.as_slice(), &seq)?;
    expect_eq("remaining", q.queued_len(), 0)?;
    Ok("fifo=4".to_owned())
}

fn coin_05_uncalled_heads_wins_tails_loses() -> Result<String, String> {
    let mut q = CoinFlipQueue::new(1);
    let _ = q.enqueue_faces([CoinFace::Heads, CoinFace::Tails]);
    let a = q.flip_uncalled(PlayerId(0));
    let b = q.flip_uncalled(PlayerId(0));
    expect_true("a_won", a.won)?;
    expect_true("b_lost", !b.won)?;
    Ok("uncalled_ok".to_owned())
}

fn coin_06_win_trigger_fires() -> Result<String, String> {
    let mut q = CoinFlipQueue::new(7);
    let _ = q.register_trigger(CoinFlipTrigger {
        label: "zndrsplt_draw".to_owned(),
        watch_player: Some(PlayerId(0)),
        kind: CoinFlipTriggerKind::OnWin,
    });
    let _ = q.enqueue_faces([CoinFace::Heads, CoinFace::Tails]);
    let win = q.flip_with_call(PlayerId(0), CoinFace::Heads);
    let loss = q.flip_with_call(PlayerId(0), CoinFace::Heads);
    expect_eq(
        "win_trig",
        win.fired_triggers,
        vec!["zndrsplt_draw".to_owned()],
    )?;
    expect_true("loss_no_trig", loss.fired_triggers.is_empty())?;
    Ok("win_trig_ok".to_owned())
}

fn coin_07_lose_trigger_fires() -> Result<String, String> {
    let mut q = CoinFlipQueue::new(7);
    let _ = q.register_trigger(CoinFlipTrigger {
        label: "chance_penalty".to_owned(),
        watch_player: Some(PlayerId(0)),
        kind: CoinFlipTriggerKind::OnLose,
    });
    let _ = q.enqueue_face(CoinFace::Tails);
    let out = q.flip_with_call(PlayerId(0), CoinFace::Heads);
    expect_eq(
        "lose_trig",
        out.fired_triggers,
        vec!["chance_penalty".to_owned()],
    )?;
    Ok("lose_trig_ok".to_owned())
}

fn coin_08_face_triggers_ignore_call_outcome() -> Result<String, String> {
    let mut q = CoinFlipQueue::new(9);
    let _ = q.register_trigger(CoinFlipTrigger {
        label: "on_tails_global".to_owned(),
        watch_player: None,
        kind: CoinFlipTriggerKind::OnTails,
    });
    let _ = q.enqueue_face(CoinFace::Tails);
    // Player wins by calling Tails, yet OnTails still fires.
    let out = q.flip_with_call(PlayerId(1), CoinFace::Tails);
    expect_true("won", out.won)?;
    expect_eq(
        "on_tails",
        out.fired_triggers,
        vec!["on_tails_global".to_owned()],
    )?;
    Ok("face_trig_ok".to_owned())
}

fn coin_09_player_scoped_trigger_filters_other_players() -> Result<String, String> {
    let mut q = CoinFlipQueue::new(9);
    let _ = q.register_trigger(CoinFlipTrigger {
        label: "p0_heads".to_owned(),
        watch_player: Some(PlayerId(0)),
        kind: CoinFlipTriggerKind::OnHeads,
    });
    let _ = q.enqueue_faces([CoinFace::Heads, CoinFace::Heads]);
    let p1 = q.flip_uncalled(PlayerId(1));
    let p0 = q.flip_uncalled(PlayerId(0));
    expect_true("p1_filtered", p1.fired_triggers.is_empty())?;
    expect_eq("p0_fired", p0.fired_triggers, vec!["p0_heads".to_owned()])?;
    Ok("scoped_ok".to_owned())
}

fn coin_10_seeded_prng_fallback_is_deterministic() -> Result<String, String> {
    let mut a = CoinFlipQueue::new(0xDEAD_BEEF_CAFE_BABE);
    let mut b = CoinFlipQueue::new(0xDEAD_BEEF_CAFE_BABE);
    let seq_a: Vec<(CoinFace, bool)> = (0..8)
        .map(|_| {
            let r = a.flip_with_call(PlayerId(0), CoinFace::Heads);
            expect_true("not_scripted", !r.from_scripted_queue).expect("fallback");
            (r.result, r.won)
        })
        .collect();
    let seq_b: Vec<(CoinFace, bool)> = (0..8)
        .map(|_| {
            let r = b.flip_with_call(PlayerId(0), CoinFace::Heads);
            (r.result, r.won)
        })
        .collect();
    expect_eq("deterministic", seq_a, seq_b)?;
    Ok("prng_det=8".to_owned())
}

fn coin_11_counters_and_serde_roundtrip() -> Result<String, String> {
    let mut q = CoinFlipQueue::new(123);
    let _ = q.enqueue_faces([CoinFace::Heads, CoinFace::Tails, CoinFace::Heads]);
    let _ = q.flip_with_call(PlayerId(0), CoinFace::Heads);
    let _ = q.flip_with_call(PlayerId(0), CoinFace::Heads);
    let _ = q.flip_with_call(PlayerId(0), CoinFace::Tails);
    let json = serde_json::to_string(&q).map_err(|e| e.to_string())?;
    let rt: CoinFlipQueue = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    expect_eq("flips", rt.flips_total(), 3)?;
    expect_eq("wins", rt.wins_total(), 1)?;
    expect_eq("losses", rt.losses_total(), 2)?;
    expect_eq("heads", rt.heads_total(), 2)?;
    expect_eq("tails", rt.tails_total(), 1)?;
    Ok("stats=3/1/2/2/1".to_owned())
}

fn all_parity_cases() -> Vec<ParityCase> {
    vec![
        // Blink (12)
        ParityCase {
            id: "blink-01",
            category: "blink",
            run: blink_01_immediate_fresh_id,
        },
        ParityCase {
            id: "blink-02",
            category: "blink",
            run: blink_02_strips_counters,
        },
        ParityCase {
            id: "blink-03",
            category: "blink",
            run: blink_03_clears_marked_damage,
        },
        ParityCase {
            id: "blink-04",
            category: "blink",
            run: blink_04_untaps_tapped_permanent,
        },
        ParityCase {
            id: "blink-05",
            category: "blink",
            run: blink_05_detaches_auras_and_equipment,
        },
        ParityCase {
            id: "blink-06",
            category: "blink",
            run: blink_06_returns_under_owner_control,
        },
        ParityCase {
            id: "blink-07",
            category: "blink",
            run: blink_07_clears_blitz_battle_attacking,
        },
        ParityCase {
            id: "blink-08",
            category: "blink",
            run: blink_08_delayed_end_step_holds_then_returns,
        },
        ParityCase {
            id: "blink-09",
            category: "blink",
            run: blink_09_delayed_multiple_fifo_return,
        },
        ParityCase {
            id: "blink-10",
            category: "blink",
            run: blink_10_token_ceases_on_blink,
        },
        ParityCase {
            id: "blink-11",
            category: "blink",
            run: blink_11_rejects_missing_and_colliding_ids,
        },
        ParityCase {
            id: "blink-12",
            category: "blink",
            run: blink_12_scheduler_capacity_enforced,
        },
        // Manifest-blink (10)
        ParityCase {
            id: "manifest-01",
            category: "manifest",
            run: manifest_01_creates_face_down_2_2,
        },
        ParityCase {
            id: "manifest-02",
            category: "manifest",
            run: manifest_02_creature_returns_face_up_full_stats,
        },
        ParityCase {
            id: "manifest-03",
            category: "manifest",
            run: manifest_03_instant_stays_exiled,
        },
        ParityCase {
            id: "manifest-04",
            category: "manifest",
            run: manifest_04_sorcery_stays_exiled,
        },
        ParityCase {
            id: "manifest-05",
            category: "manifest",
            run: manifest_05_non_creature_permanent_returns_as_non_creature,
        },
        ParityCase {
            id: "manifest-06",
            category: "manifest",
            run: manifest_06_strips_counters_and_damage,
        },
        ParityCase {
            id: "manifest-07",
            category: "manifest",
            run: manifest_07_detaches_aura_on_instant_exile,
        },
        ParityCase {
            id: "manifest-08",
            category: "manifest",
            run: manifest_08_stolen_manifest_returns_to_owner,
        },
        ParityCase {
            id: "manifest-09",
            category: "manifest",
            run: manifest_09_rejects_occupied_face_down_and_fresh_ids,
        },
        ParityCase {
            id: "manifest-10",
            category: "manifest",
            run: manifest_10_missing_manifest_rejected,
        },
        // Exiled-card counters (10)
        ParityCase {
            id: "exile-01",
            category: "exile_counters",
            run: exile_01_suspend_register_and_tick,
        },
        ParityCase {
            id: "exile-02",
            category: "exile_counters",
            run: exile_02_suspend_only_ticks_owner_upkeep,
        },
        ParityCase {
            id: "exile-03",
            category: "exile_counters",
            run: exile_03_suspend_does_not_double_fire,
        },
        ParityCase {
            id: "exile-04",
            category: "exile_counters",
            run: exile_04_silver_counters_karn_style,
        },
        ParityCase {
            id: "exile-05",
            category: "exile_counters",
            run: exile_05_hit_counters,
        },
        ParityCase {
            id: "exile-06",
            category: "exile_counters",
            run: exile_06_cage_counters,
        },
        ParityCase {
            id: "exile-07",
            category: "exile_counters",
            run: exile_07_custom_and_mixed_counters,
        },
        ParityCase {
            id: "exile-08",
            category: "exile_counters",
            run: exile_08_remove_prunes_zero_and_saturates,
        },
        ParityCase {
            id: "exile-09",
            category: "exile_counters",
            run: exile_09_clear_card_removes_all,
        },
        ParityCase {
            id: "exile-10",
            category: "exile_counters",
            run: exile_10_deterministic_canonical_summary_and_serde,
        },
        // Emblems (11)
        ParityCase {
            id: "emblem-01",
            category: "emblem",
            run: emblem_01_resides_in_command_zone,
        },
        ParityCase {
            id: "emblem-02",
            category: "emblem",
            run: emblem_02_cannot_be_destroyed,
        },
        ParityCase {
            id: "emblem-03",
            category: "emblem",
            run: emblem_03_cannot_be_exiled,
        },
        ParityCase {
            id: "emblem-04",
            category: "emblem",
            run: emblem_04_cannot_be_bounced,
        },
        ParityCase {
            id: "emblem-05",
            category: "emblem",
            run: emblem_05_cumulative_pt_bonus,
        },
        ParityCase {
            id: "emblem-06",
            category: "emblem",
            run: emblem_06_cost_reduction_query,
        },
        ParityCase {
            id: "emblem-07",
            category: "emblem",
            run: emblem_07_keyword_grant_query,
        },
        ParityCase {
            id: "emblem-08",
            category: "emblem",
            run: emblem_08_triggered_draw_matches_exact_event,
        },
        ParityCase {
            id: "emblem-09",
            category: "emblem",
            run: emblem_09_triggered_token_creation,
        },
        ParityCase {
            id: "emblem-10",
            category: "emblem",
            run: emblem_10_triggered_life_gain_and_damage_order,
        },
        ParityCase {
            id: "emblem-11",
            category: "emblem",
            run: emblem_11_multi_player_isolation,
        },
        // Coin flips (11)
        ParityCase {
            id: "coin-01",
            category: "coin",
            run: coin_01_scripted_heads_win,
        },
        ParityCase {
            id: "coin-02",
            category: "coin",
            run: coin_02_scripted_tails_loss,
        },
        ParityCase {
            id: "coin-03",
            category: "coin",
            run: coin_03_calling_tails_correctly_wins,
        },
        ParityCase {
            id: "coin-04",
            category: "coin",
            run: coin_04_fifo_batch_ordering,
        },
        ParityCase {
            id: "coin-05",
            category: "coin",
            run: coin_05_uncalled_heads_wins_tails_loses,
        },
        ParityCase {
            id: "coin-06",
            category: "coin",
            run: coin_06_win_trigger_fires,
        },
        ParityCase {
            id: "coin-07",
            category: "coin",
            run: coin_07_lose_trigger_fires,
        },
        ParityCase {
            id: "coin-08",
            category: "coin",
            run: coin_08_face_triggers_ignore_call_outcome,
        },
        ParityCase {
            id: "coin-09",
            category: "coin",
            run: coin_09_player_scoped_trigger_filters_other_players,
        },
        ParityCase {
            id: "coin-10",
            category: "coin",
            run: coin_10_seeded_prng_fallback_is_deterministic,
        },
        ParityCase {
            id: "coin-11",
            category: "coin",
            run: coin_11_counters_and_serde_roundtrip,
        },
    ]
}

fn execute_suite() -> ParitySummary {
    let cases = all_parity_cases();
    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut failures = Vec::new();
    let mut digest = Vec::with_capacity(cases.len());

    for case in &cases {
        match (case.run)() {
            Ok(detail) => {
                passed += 1;
                digest.push((case.id.to_owned(), case.category.to_owned(), detail));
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
        digest,
    }
}

#[test]
fn g150_mechanics_a_54_parity_scenarios_pass_deterministically() {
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
        "parity digest must be deterministic"
    );
}

#[test]
fn g150_mechanics_a_negative_mismatch_diagnostics_fail_loudly() {
    // 1. Wrong blink ID mismatch is caught.
    let e1 = expect_eq("blink_new_id", ObjectId(11), ObjectId(99)).unwrap_err();
    assert!(e1.contains("MISMATCH[blink_new_id]"));
    assert!(e1.contains("expected=ObjectId(99)"));
    assert!(e1.contains("actual=ObjectId(11)"));

    // 2. Wrong manifest non-permanent expectation is caught.
    let (mut gs, p0, _) = new_two_player_game();
    let man = manifest_card(
        &mut gs,
        ObjectId(900),
        ManifestCardSpec {
            card_def_id: CardDefId::new("bolt"),
            owner: p0,
            controller: p0,
            kind: ManifestCardKind::Instant,
        },
    )
    .expect("manifest");
    let out = run_manifest_then_blink(&mut gs, &man, ObjectId(901)).expect("blink");
    let e2 = expect_true(
        "instant_should_not_return_face_up",
        matches!(out, ManifestBlinkOutcome::ReturnedFaceUp { .. }),
    )
    .unwrap_err();
    assert!(e2.contains("MISMATCH[instant_should_not_return_face_up]"));

    // 3. Wrong coin-flip face mismatch is caught.
    let mut q = CoinFlipQueue::new(1);
    let _ = q.enqueue_face(CoinFace::Tails);
    let flip = q.flip_with_call(PlayerId(0), CoinFace::Heads);
    let e3 = expect_eq("coin_result", flip.result, CoinFace::Heads).unwrap_err();
    assert!(e3.contains("MISMATCH[coin_result]"));
    assert!(e3.contains("expected=Heads"));
    assert!(e3.contains("actual=Tails"));

    // 4. Emblem destroy mismatch is caught.
    let mut reg = EmblemEffectRegistry::new();
    let destroy = reg.attempt_destroy(ObjectId(501));
    let e4 = expect_true("emblem_destroyed", destroy.is_ok()).unwrap_err();
    assert!(e4.contains("MISMATCH[emblem_destroyed]"));
}
