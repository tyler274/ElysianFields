#![forbid(unsafe_code)]
//! Wave G162.3 clean-room parity suite covering 64 executed scenarios (16 per subsystem):
//! - Battles & Sieges (CR 310, CR 702.164)
//! - Storm, Cascade, Suspend, Rebound & Miracle (CR 702.40/85/62/88/94)
//! - Ninjutsu, Flanking, Shadow, Horsemanship & Bushido (CR 702.49/25/28/31/45)
//! - Extra turns, turn skipping, Rule of Law & damage prevention shields (CR 500.7/614.10/615)
//!
//! Reuses `ef_core::digest::fnv1a_64_str` for repeat-run determinism checks.

use std::collections::BTreeSet;

use ef_core::digest::fnv1a_64_str;
use ef_mtg_rules::{
    BattleLifecycleError, BattleSbaOutcome, CardDefId, CascadeCard, ExiledCardCounterKind,
    ExiledCardCounterLedger, ExtraTurnScheduler, MiracleDrawOutcome, MiracleTracker, NinjutsuError,
    ObjectId, PlayerId, PreventionShieldLedger, ProtectorReassignOutcome, ReboundTracker,
    RuleOfLawError, RuleOfLawTracker, ShieldTarget, SiegeCoordinator, TurnSpellCastTracker,
    WaveJCombatCreature, activate_ninjutsu, can_block_wave_j_evasion,
    check_battle_permanent_assertion, evaluate_bushido_bonus, evaluate_flanking_triggers,
    resolve_cascade, tick_suspend_with_haste,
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

fn expect_true(label: &str, cond: bool) -> Result<(), String> {
    if cond {
        Ok(())
    } else {
        Err(format!("MISMATCH[{label}]: expected true"))
    }
}

fn expect_err(label: &str, is_err: bool) -> Result<(), String> {
    if is_err {
        Ok(())
    } else {
        Err(format!("MISMATCH[{label}]: expected Err"))
    }
}

const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);
const P3: PlayerId = PlayerId(3);
const P4: PlayerId = PlayerId(4);

// ---------------------------------------------------------------------------
// Category 1: Battles & Sieges (16 scenarios)
// ---------------------------------------------------------------------------

fn b01_enter_siege_valid_opponent_protector() -> Result<String, String> {
    let mut c = SiegeCoordinator::new();
    let e = c
        .enter_siege(ObjectId(101), P1, P2, 5, "Invasion A", "Champion A")
        .map_err(|err| err.to_string())?;
    expect_eq("defense", e.state.defense_counters, 5)?;
    expect_eq("protector", e.state.protector, P2)?;
    expect_true("on_bf", c.is_battle_permanent(ObjectId(101)))?;
    Ok("siege_entered".to_owned())
}

fn b02_reject_controller_as_own_protector() -> Result<String, String> {
    let mut c = SiegeCoordinator::new();
    let err = c.enter_siege(ObjectId(102), P1, P1, 4, "Invasion B", "Flip B");
    expect_err("self_protector", err.is_err())?;
    Ok("self_protector_rejected".to_owned())
}

fn b03_reject_duplicate_battle_id() -> Result<String, String> {
    let mut c = SiegeCoordinator::new();
    let _ = c
        .enter_siege(ObjectId(103), P1, P2, 4, "Inv", "Back")
        .map_err(|e| e.to_string())?;
    let err = c.enter_siege(ObjectId(103), P1, P3, 4, "Inv2", "Back2");
    expect_eq(
        "dup",
        matches!(err, Err(BattleLifecycleError::DuplicateBattle(_))),
        true,
    )?;
    Ok("duplicate_rejected".to_owned())
}

fn b04_protector_cannot_attack_own_battle() -> Result<String, String> {
    let mut c = SiegeCoordinator::new();
    let _ = c
        .enter_siege(ObjectId(104), P1, P2, 5, "Inv", "Back")
        .map_err(|e| e.to_string())?;
    expect_eq("p2_cannot", c.can_attack_battle(ObjectId(104), P2), false)?;
    expect_eq("p1_can", c.can_attack_battle(ObjectId(104), P1), true)?;
    let err = c.deal_combat_damage(ObjectId(104), P2, 2);
    expect_eq(
        "prot_err",
        matches!(err, Err(BattleLifecycleError::ProtectorCannotAttack { .. })),
        true,
    )?;
    Ok("protector_attack_blocked".to_owned())
}

fn b05_third_party_opponent_can_attack_battle() -> Result<String, String> {
    let mut c = SiegeCoordinator::new();
    let _ = c
        .enter_siege(ObjectId(105), P1, P2, 5, "Inv", "Back")
        .map_err(|e| e.to_string())?;
    let (dmg, sba) = c
        .deal_combat_damage(ObjectId(105), P3, 2)
        .map_err(|e| e.to_string())?;
    expect_eq("rem", dmg.remaining_defense, 3)?;
    expect_eq("sba", sba, BattleSbaOutcome::StaysOnBattlefield)?;
    Ok("third_party_damage".to_owned())
}

fn b06_lethal_combat_damage_triggers_exile_and_flip() -> Result<String, String> {
    let mut c = SiegeCoordinator::new();
    let _ = c
        .enter_siege(ObjectId(106), P1, P2, 4, "Siege Front", "Siege Back")
        .map_err(|e| e.to_string())?;
    let (dmg, sba) = c
        .deal_combat_damage(ObjectId(106), P1, 6)
        .map_err(|e| e.to_string())?;
    expect_eq("rem0", dmg.remaining_defense, 0)?;
    expect_true("flip_flag", dmg.triggered_flip_cast)?;
    expect_eq("sba", sba, BattleSbaOutcome::ExileAndCastTransformed)?;
    expect_eq("left_bf", c.is_battle_permanent(ObjectId(106)), false)?;
    Ok("defeat_flip_ready".to_owned())
}

fn b07_cast_transformed_back_face_once() -> Result<String, String> {
    let mut c = SiegeCoordinator::new();
    let _ = c
        .enter_siege(ObjectId(107), P1, P2, 3, "Front", "Awakened Back")
        .map_err(|e| e.to_string())?;
    let _ = c
        .deal_combat_damage(ObjectId(107), P1, 3)
        .map_err(|e| e.to_string())?;
    let out = c
        .cast_transformed(ObjectId(107))
        .map_err(|e| e.to_string())?;
    expect_eq("name", out.back_face_name.as_str(), "Awakened Back")?;
    expect_eq("owner", out.controller, P1)?;
    let err2 = c.cast_transformed(ObjectId(107));
    expect_eq(
        "twice_err",
        matches!(err2, Err(BattleLifecycleError::BackFaceAlreadyCast(_))),
        true,
    )?;
    Ok("back_face_once".to_owned())
}

fn b08_cannot_cast_back_face_before_defeat() -> Result<String, String> {
    let mut c = SiegeCoordinator::new();
    let _ = c
        .enter_siege(ObjectId(108), P1, P2, 5, "Front", "Back")
        .map_err(|e| e.to_string())?;
    let err = c.cast_transformed(ObjectId(108));
    expect_eq(
        "not_defeated",
        matches!(err, Err(BattleLifecycleError::NotDefeated { .. })),
        true,
    )?;
    Ok("premature_flip_blocked".to_owned())
}

fn b09_noncombat_spell_damage_defeats_battle() -> Result<String, String> {
    let mut c = SiegeCoordinator::new();
    let _ = c
        .enter_siege(ObjectId(109), P1, P2, 3, "Front", "Back")
        .map_err(|e| e.to_string())?;
    let out = c
        .registry
        .apply_noncombat_damage(ObjectId(109), 3)
        .map_err(|e| e.to_string())?;
    expect_true("flip", out.triggered_flip_cast)?;
    let sba = c.evaluate_sba(ObjectId(109), true);
    expect_eq("sba", sba, BattleSbaOutcome::ExileAndCastTransformed)?;
    Ok("noncombat_defeat".to_owned())
}

fn b10_protector_leaves_reassigns_to_remaining_opponent() -> Result<String, String> {
    let mut c = SiegeCoordinator::new();
    let _ = c
        .enter_siege(ObjectId(110), P1, P2, 4, "Front", "Back")
        .map_err(|e| e.to_string())?;
    let out = c
        .handle_player_left(ObjectId(110), P2, &[P1, P3, P4])
        .map_err(|e| e.to_string())?;
    expect_eq(
        "reassigned",
        out,
        ProtectorReassignOutcome::Reassigned {
            previous: P2,
            new_protector: P3,
        },
    )?;
    expect_true("still_on_bf", c.is_battle_permanent(ObjectId(110)))?;
    Ok("protector_reassigned".to_owned())
}

fn b11_protector_leaves_no_opponent_goes_to_graveyard() -> Result<String, String> {
    let mut c = SiegeCoordinator::new();
    let _ = c
        .enter_siege(ObjectId(111), P1, P2, 4, "Front", "Back")
        .map_err(|e| e.to_string())?;
    let out = c
        .handle_player_left(ObjectId(111), P2, &[P1])
        .map_err(|e| e.to_string())?;
    expect_eq(
        "gy",
        out,
        ProtectorReassignOutcome::NoEligibleOpponentPutIntoGraveyard,
    )?;
    expect_eq("off_bf", c.is_battle_permanent(ObjectId(111)), false)?;
    Ok("no_opponent_gy".to_owned())
}

fn b12_non_protector_leaving_keeps_protector() -> Result<String, String> {
    let mut c = SiegeCoordinator::new();
    let _ = c
        .enter_siege(ObjectId(112), P1, P2, 4, "Front", "Back")
        .map_err(|e| e.to_string())?;
    let out = c
        .handle_player_left(ObjectId(112), P3, &[P1, P2, P4])
        .map_err(|e| e.to_string())?;
    expect_eq("unchanged", out, ProtectorReassignOutcome::Unchanged(P2))?;
    Ok("protector_unchanged".to_owned())
}

fn b13_zero_defense_without_protector_goes_to_graveyard() -> Result<String, String> {
    let mut c = SiegeCoordinator::new();
    let _ = c
        .enter_siege(ObjectId(113), P1, P2, 2, "Front", "Back")
        .map_err(|e| e.to_string())?;
    let _ = c
        .deal_combat_damage(ObjectId(113), P1, 2)
        .map_err(|e| e.to_string())?;
    let sba = c.evaluate_sba(ObjectId(113), false);
    expect_eq("gy", sba, BattleSbaOutcome::PutIntoGraveyardNoProtector)?;
    expect_true("in_gy", c.graveyard_battles.contains(&ObjectId(113)))?;
    Ok("zero_def_no_prot_gy".to_owned())
}

fn b14_assert_battle_permanent_helper() -> Result<String, String> {
    let mut c = SiegeCoordinator::new();
    let _ = c
        .enter_siege(ObjectId(114), P1, P2, 5, "Front", "Back")
        .map_err(|e| e.to_string())?;
    check_battle_permanent_assertion(&c, ObjectId(114), true)?;
    check_battle_permanent_assertion(&c, ObjectId(999), false)?;
    let mismatch = check_battle_permanent_assertion(&c, ObjectId(114), false);
    expect_err("mismatch_diag", mismatch.is_err())?;
    Ok("assert_battle_ok".to_owned())
}

fn b15_damage_after_exile_rejected() -> Result<String, String> {
    let mut c = SiegeCoordinator::new();
    let _ = c
        .enter_siege(ObjectId(115), P1, P2, 2, "Front", "Back")
        .map_err(|e| e.to_string())?;
    let _ = c
        .deal_combat_damage(ObjectId(115), P1, 2)
        .map_err(|e| e.to_string())?;
    let err = c.deal_combat_damage(ObjectId(115), P1, 1);
    expect_eq(
        "already_exiled",
        matches!(err, Err(BattleLifecycleError::AlreadyExiled(_))),
        true,
    )?;
    Ok("post_exile_damage_rejected".to_owned())
}

fn b16_siege_coordinator_serde_roundtrip() -> Result<String, String> {
    let mut c = SiegeCoordinator::new();
    let _ = c
        .enter_siege(ObjectId(116), P1, P2, 5, "Front", "Back")
        .map_err(|e| e.to_string())?;
    let json = serde_json::to_string(&c).map_err(|e| e.to_string())?;
    let back: SiegeCoordinator = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    expect_eq("rt", back, c)?;
    Ok("battle_serde_ok".to_owned())
}

// ---------------------------------------------------------------------------
// Category 2: Storm, Cascade, Suspend, Rebound & Miracle (16 scenarios)
// ---------------------------------------------------------------------------

fn s01_storm_zero_prior_spells() -> Result<String, String> {
    let mut t = TurnSpellCastTracker::new();
    let prior = t.record_spell_cast(P1);
    let out = t.resolve_storm(ObjectId(201), prior, 5000);
    expect_eq("copies", out.copies_created, 0)?;
    expect_eq("ids", out.copy_ids.len(), 0)?;
    Ok("storm_0".to_owned())
}

fn s02_storm_counts_all_players_spells() -> Result<String, String> {
    let mut t = TurnSpellCastTracker::new();
    let _ = t.record_spell_cast(P1);
    let _ = t.record_spell_cast(P2);
    let _ = t.record_spell_cast(P3);
    let prior = t.record_spell_cast(P1);
    let out = t.resolve_storm(ObjectId(202), prior, 5000);
    expect_eq("copies", out.copies_created, 3)?;
    expect_eq(
        "ids",
        out.copy_ids,
        vec![ObjectId(5000), ObjectId(5001), ObjectId(5002)],
    )?;
    Ok("storm_3".to_owned())
}

fn s03_storm_resets_each_turn() -> Result<String, String> {
    let mut t = TurnSpellCastTracker::new();
    let _ = t.record_spell_cast(P1);
    let _ = t.record_spell_cast(P2);
    t.reset_turn();
    expect_eq("total0", t.total_spells_this_turn, 0)?;
    let prior = t.record_spell_cast(P1);
    expect_eq("prior0", prior, 0)?;
    Ok("storm_reset".to_owned())
}

fn s04_storm_per_player_breakdown() -> Result<String, String> {
    let mut t = TurnSpellCastTracker::new();
    let _ = t.record_spell_cast(P1);
    let _ = t.record_spell_cast(P1);
    let _ = t.record_spell_cast(P2);
    expect_eq("p1", t.per_player.get(&P1).copied(), Some(2))?;
    expect_eq("p2", t.per_player.get(&P2).copied(), Some(1))?;
    Ok("storm_per_player".to_owned())
}

fn s05_cascade_skips_lands_and_high_mv() -> Result<String, String> {
    let lib = vec![
        CascadeCard {
            object_id: ObjectId(1),
            mana_value: 0,
            is_land: true,
            name: "Forest".to_owned(),
        },
        CascadeCard {
            object_id: ObjectId(2),
            mana_value: 4,
            is_land: false,
            name: "Big".to_owned(),
        },
        CascadeCard {
            object_id: ObjectId(3),
            mana_value: 2,
            is_land: false,
            name: "Hit".to_owned(),
        },
        CascadeCard {
            object_id: ObjectId(4),
            mana_value: 1,
            is_land: false,
            name: "Rest".to_owned(),
        },
    ];
    let out = resolve_cascade(4, &lib, 1);
    expect_eq("hit", out.hit_card, Some(ObjectId(3)))?;
    expect_true("free", out.may_cast_free)?;
    expect_eq("exiled_len", out.exiled_in_order.len(), 3)?;
    expect_eq("rem_lib", out.remaining_library, vec![ObjectId(4)])?;
    expect_eq("bottom_len", out.bottom_cards.len(), 2)?;
    Ok("cascade_hit".to_owned())
}

fn s06_cascade_miss_exiles_whole_library_to_bottom() -> Result<String, String> {
    let lib = vec![
        CascadeCard {
            object_id: ObjectId(10),
            mana_value: 0,
            is_land: true,
            name: "Island".to_owned(),
        },
        CascadeCard {
            object_id: ObjectId(11),
            mana_value: 5,
            is_land: false,
            name: "Expensive".to_owned(),
        },
    ];
    let out = resolve_cascade(3, &lib, 0);
    expect_eq("no_hit", out.hit_card, None)?;
    expect_eq("no_free", out.may_cast_free, false)?;
    expect_eq("rem_empty", out.remaining_library.len(), 0)?;
    expect_eq("bottom_all", out.bottom_cards.len(), 2)?;
    Ok("cascade_miss".to_owned())
}

fn s07_cascade_zero_mv_nonland_hits_off_mv1() -> Result<String, String> {
    let lib = vec![CascadeCard {
        object_id: ObjectId(20),
        mana_value: 0,
        is_land: false,
        name: "ZeroSpell".to_owned(),
    }];
    let out = resolve_cascade(1, &lib, 7);
    expect_eq("hit0", out.hit_card, Some(ObjectId(20)))?;
    Ok("cascade_mv0_hit".to_owned())
}

fn s08_cascade_bottom_order_deterministic() -> Result<String, String> {
    let lib = vec![
        CascadeCard {
            object_id: ObjectId(30),
            mana_value: 6,
            is_land: false,
            name: "A".to_owned(),
        },
        CascadeCard {
            object_id: ObjectId(31),
            mana_value: 6,
            is_land: false,
            name: "B".to_owned(),
        },
        CascadeCard {
            object_id: ObjectId(32),
            mana_value: 6,
            is_land: false,
            name: "C".to_owned(),
        },
    ];
    let out1 = resolve_cascade(3, &lib, 2);
    let out2 = resolve_cascade(3, &lib, 2);
    expect_eq("det", &out1.bottom_cards, &out2.bottom_cards)?;
    expect_eq("rotated", out1.bottom_cards[0], ObjectId(32))?;
    Ok("cascade_deterministic".to_owned())
}

fn s09_suspend_ticks_and_does_not_fire_early() -> Result<String, String> {
    let mut ledger = ExiledCardCounterLedger::new();
    let _ = ledger.register_suspended(ObjectId(40), P1, CardDefId::new("card_400"), 2);
    let creatures = BTreeSet::from([ObjectId(40)]);
    let out = tick_suspend_with_haste(&mut ledger, P1, &creatures);
    expect_eq(
        "rem",
        ledger.count(ObjectId(40), &ExiledCardCounterKind::Time),
        1,
    )?;
    expect_eq("no_cast", out.tick.free_cast_triggers.len(), 0)?;
    expect_eq("no_haste", out.haste_grants.len(), 0)?;
    Ok("suspend_tick_1".to_owned())
}

fn s10_suspend_last_counter_triggers_free_cast_and_haste() -> Result<String, String> {
    let mut ledger = ExiledCardCounterLedger::new();
    let _ = ledger.register_suspended(ObjectId(41), P1, CardDefId::new("card_401"), 1);
    let creatures = BTreeSet::from([ObjectId(41)]);
    let out = tick_suspend_with_haste(&mut ledger, P1, &creatures);
    expect_eq("cast_len", out.tick.free_cast_triggers.len(), 1)?;
    expect_eq("haste", out.haste_grants, vec![ObjectId(41)])?;
    Ok("suspend_haste_fire".to_owned())
}

fn s11_suspend_noncreature_no_haste_grant() -> Result<String, String> {
    let mut ledger = ExiledCardCounterLedger::new();
    let _ = ledger.register_suspended(ObjectId(42), P1, CardDefId::new("card_402"), 1);
    let creatures = BTreeSet::new();
    let out = tick_suspend_with_haste(&mut ledger, P1, &creatures);
    expect_eq("cast_len", out.tick.free_cast_triggers.len(), 1)?;
    expect_eq("no_haste", out.haste_grants.len(), 0)?;
    Ok("suspend_sorcery".to_owned())
}

fn s12_rebound_from_hand_casts_on_next_upkeep() -> Result<String, String> {
    let mut r = ReboundTracker::new();
    let exiled = r.resolve_rebound_spell(ObjectId(50), P1, CardDefId::new("card_500"), true);
    expect_true("exiled", exiled)?;
    expect_eq("p2_none", r.claim_upkeep_rebounds(P2).len(), 0)?;
    let ready = r.claim_upkeep_rebounds(P1);
    expect_eq("p1_one", ready.len(), 1)?;
    expect_eq("cleared", r.pending_count(), 0)?;
    Ok("rebound_hand".to_owned())
}

fn s13_rebound_not_from_hand_goes_to_graveyard() -> Result<String, String> {
    let mut r = ReboundTracker::new();
    let exiled = r.resolve_rebound_spell(ObjectId(51), P1, CardDefId::new("card_501"), false);
    expect_eq("not_exiled", exiled, false)?;
    expect_eq("pending0", r.pending_count(), 0)?;
    Ok("rebound_nonhand".to_owned())
}

fn s14_miracle_first_draw_triggers() -> Result<String, String> {
    let mut m = MiracleTracker::new();
    let out = m.record_draw(P1, ObjectId(60), true);
    expect_eq(
        "miracle",
        out,
        MiracleDrawOutcome::MiracleTriggered {
            object_id: ObjectId(60),
        },
    )?;
    expect_true("can_cast", m.can_cast_for_miracle(ObjectId(60)))?;
    expect_true("consumed", m.consume_miracle(ObjectId(60)))?;
    expect_eq("gone", m.can_cast_for_miracle(ObjectId(60)), false)?;
    Ok("miracle_first".to_owned())
}

fn s15_miracle_second_draw_does_not_trigger() -> Result<String, String> {
    let mut m = MiracleTracker::new();
    let _ = m.record_draw(P1, ObjectId(61), false);
    let out = m.record_draw(P1, ObjectId(62), true);
    expect_eq("normal", out, MiracleDrawOutcome::NormalDraw)?;
    expect_eq("no_cast", m.can_cast_for_miracle(ObjectId(62)), false)?;
    Ok("miracle_second_no".to_owned())
}

fn s16_miracle_resets_for_next_turn() -> Result<String, String> {
    let mut m = MiracleTracker::new();
    let _ = m.record_draw(P1, ObjectId(63), false);
    m.reset_turn();
    let out = m.record_draw(P1, ObjectId(64), true);
    expect_eq(
        "next_turn_miracle",
        out,
        MiracleDrawOutcome::MiracleTriggered {
            object_id: ObjectId(64),
        },
    )?;
    Ok("miracle_reset".to_owned())
}

// ---------------------------------------------------------------------------
// Category 3: Ninjutsu, Flanking, Shadow, Horsemanship & Bushido (16 scenarios)
// ---------------------------------------------------------------------------

fn c01_ninjutsu_swaps_unblocked_attacker() -> Result<String, String> {
    let mut atk = WaveJCombatCreature::new(ObjectId(301), P1, 1, 1);
    atk.attacking = true;
    atk.tapped = true;
    let mut ninja = WaveJCombatCreature::new(ObjectId(302), P1, 2, 2);
    let out = activate_ninjutsu(P1, &mut atk, &mut ninja, P2).map_err(|e| e.to_string())?;
    expect_eq("bounced", out.bounced_attacker, ObjectId(301))?;
    expect_eq("entered", out.entering_ninja, ObjectId(302))?;
    expect_true("tapped_atk", ninja.tapped && ninja.attacking)?;
    expect_eq("old_done", atk.attacking, false)?;
    Ok("ninjutsu_ok".to_owned())
}

fn c02_ninjutsu_rejects_blocked_attacker() -> Result<String, String> {
    let mut atk = WaveJCombatCreature::new(ObjectId(303), P1, 1, 1);
    atk.attacking = true;
    atk.blocked = true;
    let mut ninja = WaveJCombatCreature::new(ObjectId(304), P1, 2, 2);
    let err = activate_ninjutsu(P1, &mut atk, &mut ninja, P2);
    expect_eq(
        "blocked",
        matches!(err, Err(NinjutsuError::AttackerIsBlocked(_))),
        true,
    )?;
    Ok("ninjutsu_blocked_err".to_owned())
}

fn c03_ninjutsu_rejects_non_attacking() -> Result<String, String> {
    let mut atk = WaveJCombatCreature::new(ObjectId(305), P1, 1, 1);
    let mut ninja = WaveJCombatCreature::new(ObjectId(306), P1, 2, 2);
    let err = activate_ninjutsu(P1, &mut atk, &mut ninja, P2);
    expect_eq(
        "not_atk",
        matches!(err, Err(NinjutsuError::NotAttacking(_))),
        true,
    )?;
    Ok("ninjutsu_not_atk".to_owned())
}

fn c04_ninjutsu_rejects_wrong_controller() -> Result<String, String> {
    let mut atk = WaveJCombatCreature::new(ObjectId(307), P2, 1, 1);
    atk.attacking = true;
    let mut ninja = WaveJCombatCreature::new(ObjectId(308), P1, 2, 2);
    let err = activate_ninjutsu(P1, &mut atk, &mut ninja, P3);
    expect_eq(
        "wrong_ctrl",
        matches!(err, Err(NinjutsuError::WrongController { .. })),
        true,
    )?;
    Ok("ninjutsu_wrong_ctrl".to_owned())
}

fn c05_shadow_attacker_blocked_only_by_shadow() -> Result<String, String> {
    let mut atk = WaveJCombatCreature::new(ObjectId(310), P1, 2, 2);
    atk.shadow = true;
    let normal = WaveJCombatCreature::new(ObjectId(311), P2, 2, 2);
    let mut shadow_blk = WaveJCombatCreature::new(ObjectId(312), P2, 2, 2);
    shadow_blk.shadow = true;
    expect_eq("no_normal", can_block_wave_j_evasion(&atk, &normal), false)?;
    expect_eq(
        "yes_shadow",
        can_block_wave_j_evasion(&atk, &shadow_blk),
        true,
    )?;
    Ok("shadow_atk".to_owned())
}

fn c06_shadow_blocker_cannot_block_normal() -> Result<String, String> {
    let atk = WaveJCombatCreature::new(ObjectId(313), P1, 2, 2);
    let mut shadow_blk = WaveJCombatCreature::new(ObjectId(314), P2, 2, 2);
    shadow_blk.shadow = true;
    expect_eq(
        "no_block",
        can_block_wave_j_evasion(&atk, &shadow_blk),
        false,
    )?;
    Ok("shadow_blk_restricted".to_owned())
}

fn c07_horsemanship_attacker_needs_horsemanship_blocker() -> Result<String, String> {
    let mut atk = WaveJCombatCreature::new(ObjectId(315), P1, 3, 3);
    atk.horsemanship = true;
    let normal = WaveJCombatCreature::new(ObjectId(316), P2, 3, 3);
    let mut horse_blk = WaveJCombatCreature::new(ObjectId(317), P2, 3, 3);
    horse_blk.horsemanship = true;
    expect_eq("no_normal", can_block_wave_j_evasion(&atk, &normal), false)?;
    expect_eq(
        "yes_horse",
        can_block_wave_j_evasion(&atk, &horse_blk),
        true,
    )?;
    Ok("horsemanship_atk".to_owned())
}

fn c08_horsemanship_blocker_can_block_normal() -> Result<String, String> {
    let atk = WaveJCombatCreature::new(ObjectId(318), P1, 2, 2);
    let mut horse_blk = WaveJCombatCreature::new(ObjectId(319), P2, 2, 2);
    horse_blk.horsemanship = true;
    expect_eq("yes", can_block_wave_j_evasion(&atk, &horse_blk), true)?;
    Ok("horsemanship_blk_normal".to_owned())
}

fn c09_shadow_plus_horsemanship_requires_both() -> Result<String, String> {
    let mut atk = WaveJCombatCreature::new(ObjectId(320), P1, 2, 2);
    atk.shadow = true;
    atk.horsemanship = true;
    let mut only_shadow = WaveJCombatCreature::new(ObjectId(321), P2, 2, 2);
    only_shadow.shadow = true;
    let mut both = WaveJCombatCreature::new(ObjectId(322), P2, 2, 2);
    both.shadow = true;
    both.horsemanship = true;
    expect_eq(
        "no_partial",
        can_block_wave_j_evasion(&atk, &only_shadow),
        false,
    )?;
    expect_eq("yes_both", can_block_wave_j_evasion(&atk, &both), true)?;
    Ok("combined_evasion".to_owned())
}

fn c10_flanking_penalizes_non_flanking_blocker() -> Result<String, String> {
    let mut atk = WaveJCombatCreature::new(ObjectId(330), P1, 2, 2);
    atk.flanking_count = 1;
    let blk = WaveJCombatCreature::new(ObjectId(331), P2, 2, 2);
    let pens = evaluate_flanking_triggers(&atk, &[blk]);
    expect_eq("len1", pens.len(), 1)?;
    expect_eq("dp", pens[0].delta_power, -1)?;
    expect_eq("dt", pens[0].delta_toughness, -1)?;
    Ok("flanking_1".to_owned())
}

fn c11_flanking_skips_flanking_blocker() -> Result<String, String> {
    let mut atk = WaveJCombatCreature::new(ObjectId(332), P1, 2, 2);
    atk.flanking_count = 1;
    let mut blk = WaveJCombatCreature::new(ObjectId(333), P2, 2, 2);
    blk.flanking_count = 1;
    let pens = evaluate_flanking_triggers(&atk, &[blk]);
    expect_eq("empty", pens.len(), 0)?;
    Ok("flanking_mutual".to_owned())
}

fn c12_multiple_flanking_instances_stack() -> Result<String, String> {
    let mut atk = WaveJCombatCreature::new(ObjectId(334), P1, 2, 2);
    atk.flanking_count = 2;
    let blk = WaveJCombatCreature::new(ObjectId(335), P2, 3, 3);
    let pens = evaluate_flanking_triggers(&atk, &[blk]);
    expect_eq("dp", pens[0].delta_power, -2)?;
    expect_eq("dt", pens[0].delta_toughness, -2)?;
    Ok("flanking_stacks".to_owned())
}

fn c13_bushido_bonus_when_blocked() -> Result<String, String> {
    let mut cr = WaveJCombatCreature::new(ObjectId(340), P1, 2, 2);
    cr.bushido_value = 3;
    expect_eq("bonus", evaluate_bushido_bonus(&cr, true), (3, 3))?;
    Ok("bushido_blocked".to_owned())
}

fn c14_bushido_no_bonus_when_unblocked() -> Result<String, String> {
    let mut cr = WaveJCombatCreature::new(ObjectId(341), P1, 2, 2);
    cr.bushido_value = 3;
    expect_eq("none", evaluate_bushido_bonus(&cr, false), (0, 0))?;
    Ok("bushido_unblocked".to_owned())
}

fn c15_vanilla_creature_no_flanking_or_bushido() -> Result<String, String> {
    let atk = WaveJCombatCreature::new(ObjectId(342), P1, 2, 2);
    let blk = WaveJCombatCreature::new(ObjectId(343), P2, 2, 2);
    expect_eq("flank", evaluate_flanking_triggers(&atk, &[blk]).len(), 0)?;
    expect_eq("bush", evaluate_bushido_bonus(&atk, true), (0, 0))?;
    Ok("vanilla_combat".to_owned())
}

fn c16_wave_j_creature_serde_roundtrip() -> Result<String, String> {
    let mut cr = WaveJCombatCreature::new(ObjectId(344), P1, 3, 4);
    cr.shadow = true;
    cr.horsemanship = true;
    cr.flanking_count = 1;
    cr.bushido_value = 2;
    let json = serde_json::to_string(&cr).map_err(|e| e.to_string())?;
    let back: WaveJCombatCreature = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    expect_eq("rt", back, cr)?;
    Ok("combat_serde_ok".to_owned())
}

// ---------------------------------------------------------------------------
// Category 4: Extra Turns, Turn Skipping, Rule of Law & Shields (16 scenarios)
// ---------------------------------------------------------------------------

fn t01_extra_turn_lifo_order() -> Result<String, String> {
    let mut s = ExtraTurnScheduler::new();
    expect_true("add_p2", s.schedule_extra_turn(P2))?;
    expect_true("add_p3", s.schedule_extra_turn(P3))?;
    let order = [P1, P2, P3, P4];
    let n1 = s.advance_turn(&order, 1);
    let n2 = s.advance_turn(&order, 1);
    expect_eq("first", n1.next_player, P3)?;
    expect_true("extra1", n1.was_extra_turn)?;
    expect_eq("second", n2.next_player, P2)?;
    expect_true("extra2", n2.was_extra_turn)?;
    Ok("extra_lifo".to_owned())
}

fn t02_normal_turn_when_no_extra() -> Result<String, String> {
    let mut s = ExtraTurnScheduler::new();
    let order = [P1, P2, P3, P4];
    let n = s.advance_turn(&order, 1);
    expect_eq("p2", n.next_player, P2)?;
    expect_eq("not_extra", n.was_extra_turn, false)?;
    Ok("normal_turn".to_owned())
}

fn t03_skip_next_normal_turn() -> Result<String, String> {
    let mut s = ExtraTurnScheduler::new();
    s.skip_next_turns(P2, 1);
    let order = [P1, P2, P3, P4];
    let n = s.advance_turn(&order, 1);
    expect_eq("p3", n.next_player, P3)?;
    expect_eq("skipped", n.skipped_players, vec![P2])?;
    Ok("skip_normal".to_owned())
}

fn t04_skip_replaces_extra_turn() -> Result<String, String> {
    let mut s = ExtraTurnScheduler::new();
    let _ = s.schedule_extra_turn(P2);
    s.skip_next_turns(P2, 1);
    let order = [P1, P2, P3, P4];
    let n = s.advance_turn(&order, 2);
    expect_eq("p3", n.next_player, P3)?;
    expect_eq("skipped_p2", n.skipped_players, vec![P2])?;
    expect_eq("pending0", s.pending_extra_turns(), 0)?;
    Ok("skip_extra".to_owned())
}

fn t05_eliminated_player_removed_from_extra_turns() -> Result<String, String> {
    let mut s = ExtraTurnScheduler::new();
    let _ = s.schedule_extra_turn(P2);
    let _ = s.schedule_extra_turn(P3);
    s.remove_player(P3);
    expect_eq("pending1", s.pending_extra_turns(), 1)?;
    let n = s.advance_turn(&[P1, P2, P4], 0);
    expect_eq("p2", n.next_player, P2)?;
    Ok("elim_removed".to_owned())
}

fn t06_rule_of_law_allows_one_spell() -> Result<String, String> {
    let mut rol = RuleOfLawTracker::default();
    let count = rol.record_spell_cast(P1).map_err(|e| e.to_string())?;
    expect_eq("count1", count, 1)?;
    let err = rol.record_spell_cast(P1);
    expect_eq(
        "capped",
        matches!(err, Err(RuleOfLawError::SpellCapReached { .. })),
        true,
    )?;
    Ok("rol_cap1".to_owned())
}

fn t07_rule_of_law_is_per_player() -> Result<String, String> {
    let mut rol = RuleOfLawTracker::default();
    let _ = rol.record_spell_cast(P1).map_err(|e| e.to_string())?;
    expect_true("p2_ok", rol.can_cast_spell(P2).is_ok())?;
    Ok("rol_per_player".to_owned())
}

fn t08_rule_of_law_resets_each_turn() -> Result<String, String> {
    let mut rol = RuleOfLawTracker::default();
    let _ = rol.record_spell_cast(P1).map_err(|e| e.to_string())?;
    rol.reset_turn();
    expect_true("reset_ok", rol.can_cast_spell(P1).is_ok())?;
    Ok("rol_reset".to_owned())
}

fn t09_rule_of_law_none_is_unlimited() -> Result<String, String> {
    let mut rol = RuleOfLawTracker::new(None);
    for _ in 0..5 {
        let _ = rol.record_spell_cast(P1).map_err(|e| e.to_string())?;
    }
    Ok("rol_unlimited".to_owned())
}

fn t10_prevention_shield_absorbs_full_damage() -> Result<String, String> {
    let mut l = PreventionShieldLedger::new();
    let id = l.add_prevention_shield(ShieldTarget::Player(P1), 5, true);
    let out = l.apply_damage(ShieldTarget::Player(P1), 3);
    expect_eq("prevented", out.prevented_damage, 3)?;
    expect_eq("final", out.final_damage, 0)?;
    expect_eq("active", l.active_count(), 1)?;
    expect_eq("not_consumed", out.consumed_shields.contains(&id), false)?;
    Ok("shield_partial".to_owned())
}

fn t11_prevention_shield_consumed_when_depleted() -> Result<String, String> {
    let mut l = PreventionShieldLedger::new();
    let id = l.add_prevention_shield(ShieldTarget::Player(P1), 3, true);
    let out = l.apply_damage(ShieldTarget::Player(P1), 5);
    expect_eq("prevented", out.prevented_damage, 3)?;
    expect_eq("final", out.final_damage, 2)?;
    expect_eq("consumed", out.consumed_shields, vec![id])?;
    expect_eq("empty", l.active_count(), 0)?;
    Ok("shield_depleted".to_owned())
}

fn t12_multiple_shields_consume_fifo() -> Result<String, String> {
    let mut l = PreventionShieldLedger::new();
    let id1 = l.add_prevention_shield(ShieldTarget::Player(P1), 2, true);
    let id2 = l.add_prevention_shield(ShieldTarget::Player(P1), 4, true);
    let out = l.apply_damage(ShieldTarget::Player(P1), 5);
    expect_eq("prevented", out.prevented_damage, 5)?;
    expect_eq("final", out.final_damage, 0)?;
    expect_eq("consumed", out.consumed_shields, vec![id1])?;
    expect_eq("rem_id2", l.active_count(), 1)?;
    let out2 = l.apply_damage(ShieldTarget::Player(P1), 3);
    expect_eq("prev2", out2.prevented_damage, 1)?;
    expect_eq("final2", out2.final_damage, 2)?;
    expect_eq("cons2", out2.consumed_shields, vec![id2])?;
    Ok("shield_fifo".to_owned())
}

fn t13_redirection_shield_diverts_damage() -> Result<String, String> {
    let mut l = PreventionShieldLedger::new();
    let _ = l.add_redirection_shield(
        ShieldTarget::Player(P1),
        4,
        ShieldTarget::Permanent(ObjectId(901)),
        true,
    );
    let out = l.apply_damage(ShieldTarget::Player(P1), 3);
    expect_eq("final", out.final_damage, 0)?;
    expect_eq(
        "redir",
        out.redirected,
        vec![(ShieldTarget::Permanent(ObjectId(901)), 3)],
    )?;
    Ok("shield_redirect".to_owned())
}

fn t14_shield_ignores_other_targets() -> Result<String, String> {
    let mut l = PreventionShieldLedger::new();
    let _ = l.add_prevention_shield(ShieldTarget::Player(P1), 5, true);
    let out = l.apply_damage(ShieldTarget::Player(P2), 4);
    expect_eq("final", out.final_damage, 4)?;
    expect_eq("prev0", out.prevented_damage, 0)?;
    expect_eq("kept", l.active_count(), 1)?;
    Ok("shield_target_scoped".to_owned())
}

fn t15_eot_cleanup_preserves_persistent_shields() -> Result<String, String> {
    let mut l = PreventionShieldLedger::new();
    let _ = l.add_prevention_shield(ShieldTarget::Player(P1), 3, true);
    let _ = l.add_prevention_shield(ShieldTarget::Player(P1), 2, false);
    l.clear_eot_shields();
    expect_eq("one_left", l.active_count(), 1)?;
    let out = l.apply_damage(ShieldTarget::Player(P1), 4);
    expect_eq("prev2", out.prevented_damage, 2)?;
    expect_eq("final2", out.final_damage, 2)?;
    Ok("shield_eot".to_owned())
}

fn t16_scheduler_and_shields_serde_roundtrip() -> Result<String, String> {
    let mut s = ExtraTurnScheduler::new();
    let _ = s.schedule_extra_turn(P2);
    s.skip_next_turns(P3, 2);
    let s_back: ExtraTurnScheduler =
        serde_json::from_str(&serde_json::to_string(&s).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    expect_eq("sched_rt", s_back, s)?;

    let mut l = PreventionShieldLedger::new();
    let _ = l.add_prevention_shield(ShieldTarget::Player(P1), 5, false);
    let l_back: PreventionShieldLedger =
        serde_json::from_str(&serde_json::to_string(&l).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    expect_eq("ledger_rt", l_back, l)?;
    Ok("turn_shield_serde_ok".to_owned())
}

const CASES: &[ParityCase] = &[
    ParityCase {
        id: "B01",
        category: "battles",
        run: b01_enter_siege_valid_opponent_protector,
    },
    ParityCase {
        id: "B02",
        category: "battles",
        run: b02_reject_controller_as_own_protector,
    },
    ParityCase {
        id: "B03",
        category: "battles",
        run: b03_reject_duplicate_battle_id,
    },
    ParityCase {
        id: "B04",
        category: "battles",
        run: b04_protector_cannot_attack_own_battle,
    },
    ParityCase {
        id: "B05",
        category: "battles",
        run: b05_third_party_opponent_can_attack_battle,
    },
    ParityCase {
        id: "B06",
        category: "battles",
        run: b06_lethal_combat_damage_triggers_exile_and_flip,
    },
    ParityCase {
        id: "B07",
        category: "battles",
        run: b07_cast_transformed_back_face_once,
    },
    ParityCase {
        id: "B08",
        category: "battles",
        run: b08_cannot_cast_back_face_before_defeat,
    },
    ParityCase {
        id: "B09",
        category: "battles",
        run: b09_noncombat_spell_damage_defeats_battle,
    },
    ParityCase {
        id: "B10",
        category: "battles",
        run: b10_protector_leaves_reassigns_to_remaining_opponent,
    },
    ParityCase {
        id: "B11",
        category: "battles",
        run: b11_protector_leaves_no_opponent_goes_to_graveyard,
    },
    ParityCase {
        id: "B12",
        category: "battles",
        run: b12_non_protector_leaving_keeps_protector,
    },
    ParityCase {
        id: "B13",
        category: "battles",
        run: b13_zero_defense_without_protector_goes_to_graveyard,
    },
    ParityCase {
        id: "B14",
        category: "battles",
        run: b14_assert_battle_permanent_helper,
    },
    ParityCase {
        id: "B15",
        category: "battles",
        run: b15_damage_after_exile_rejected,
    },
    ParityCase {
        id: "B16",
        category: "battles",
        run: b16_siege_coordinator_serde_roundtrip,
    },
    ParityCase {
        id: "S01",
        category: "stack_kw",
        run: s01_storm_zero_prior_spells,
    },
    ParityCase {
        id: "S02",
        category: "stack_kw",
        run: s02_storm_counts_all_players_spells,
    },
    ParityCase {
        id: "S03",
        category: "stack_kw",
        run: s03_storm_resets_each_turn,
    },
    ParityCase {
        id: "S04",
        category: "stack_kw",
        run: s04_storm_per_player_breakdown,
    },
    ParityCase {
        id: "S05",
        category: "stack_kw",
        run: s05_cascade_skips_lands_and_high_mv,
    },
    ParityCase {
        id: "S06",
        category: "stack_kw",
        run: s06_cascade_miss_exiles_whole_library_to_bottom,
    },
    ParityCase {
        id: "S07",
        category: "stack_kw",
        run: s07_cascade_zero_mv_nonland_hits_off_mv1,
    },
    ParityCase {
        id: "S08",
        category: "stack_kw",
        run: s08_cascade_bottom_order_deterministic,
    },
    ParityCase {
        id: "S09",
        category: "stack_kw",
        run: s09_suspend_ticks_and_does_not_fire_early,
    },
    ParityCase {
        id: "S10",
        category: "stack_kw",
        run: s10_suspend_last_counter_triggers_free_cast_and_haste,
    },
    ParityCase {
        id: "S11",
        category: "stack_kw",
        run: s11_suspend_noncreature_no_haste_grant,
    },
    ParityCase {
        id: "S12",
        category: "stack_kw",
        run: s12_rebound_from_hand_casts_on_next_upkeep,
    },
    ParityCase {
        id: "S13",
        category: "stack_kw",
        run: s13_rebound_not_from_hand_goes_to_graveyard,
    },
    ParityCase {
        id: "S14",
        category: "stack_kw",
        run: s14_miracle_first_draw_triggers,
    },
    ParityCase {
        id: "S15",
        category: "stack_kw",
        run: s15_miracle_second_draw_does_not_trigger,
    },
    ParityCase {
        id: "S16",
        category: "stack_kw",
        run: s16_miracle_resets_for_next_turn,
    },
    ParityCase {
        id: "C01",
        category: "combat_kw",
        run: c01_ninjutsu_swaps_unblocked_attacker,
    },
    ParityCase {
        id: "C02",
        category: "combat_kw",
        run: c02_ninjutsu_rejects_blocked_attacker,
    },
    ParityCase {
        id: "C03",
        category: "combat_kw",
        run: c03_ninjutsu_rejects_non_attacking,
    },
    ParityCase {
        id: "C04",
        category: "combat_kw",
        run: c04_ninjutsu_rejects_wrong_controller,
    },
    ParityCase {
        id: "C05",
        category: "combat_kw",
        run: c05_shadow_attacker_blocked_only_by_shadow,
    },
    ParityCase {
        id: "C06",
        category: "combat_kw",
        run: c06_shadow_blocker_cannot_block_normal,
    },
    ParityCase {
        id: "C07",
        category: "combat_kw",
        run: c07_horsemanship_attacker_needs_horsemanship_blocker,
    },
    ParityCase {
        id: "C08",
        category: "combat_kw",
        run: c08_horsemanship_blocker_can_block_normal,
    },
    ParityCase {
        id: "C09",
        category: "combat_kw",
        run: c09_shadow_plus_horsemanship_requires_both,
    },
    ParityCase {
        id: "C10",
        category: "combat_kw",
        run: c10_flanking_penalizes_non_flanking_blocker,
    },
    ParityCase {
        id: "C11",
        category: "combat_kw",
        run: c11_flanking_skips_flanking_blocker,
    },
    ParityCase {
        id: "C12",
        category: "combat_kw",
        run: c12_multiple_flanking_instances_stack,
    },
    ParityCase {
        id: "C13",
        category: "combat_kw",
        run: c13_bushido_bonus_when_blocked,
    },
    ParityCase {
        id: "C14",
        category: "combat_kw",
        run: c14_bushido_no_bonus_when_unblocked,
    },
    ParityCase {
        id: "C15",
        category: "combat_kw",
        run: c15_vanilla_creature_no_flanking_or_bushido,
    },
    ParityCase {
        id: "C16",
        category: "combat_kw",
        run: c16_wave_j_creature_serde_roundtrip,
    },
    ParityCase {
        id: "T01",
        category: "turns_shields",
        run: t01_extra_turn_lifo_order,
    },
    ParityCase {
        id: "T02",
        category: "turns_shields",
        run: t02_normal_turn_when_no_extra,
    },
    ParityCase {
        id: "T03",
        category: "turns_shields",
        run: t03_skip_next_normal_turn,
    },
    ParityCase {
        id: "T04",
        category: "turns_shields",
        run: t04_skip_replaces_extra_turn,
    },
    ParityCase {
        id: "T05",
        category: "turns_shields",
        run: t05_eliminated_player_removed_from_extra_turns,
    },
    ParityCase {
        id: "T06",
        category: "turns_shields",
        run: t06_rule_of_law_allows_one_spell,
    },
    ParityCase {
        id: "T07",
        category: "turns_shields",
        run: t07_rule_of_law_is_per_player,
    },
    ParityCase {
        id: "T08",
        category: "turns_shields",
        run: t08_rule_of_law_resets_each_turn,
    },
    ParityCase {
        id: "T09",
        category: "turns_shields",
        run: t09_rule_of_law_none_is_unlimited,
    },
    ParityCase {
        id: "T10",
        category: "turns_shields",
        run: t10_prevention_shield_absorbs_full_damage,
    },
    ParityCase {
        id: "T11",
        category: "turns_shields",
        run: t11_prevention_shield_consumed_when_depleted,
    },
    ParityCase {
        id: "T12",
        category: "turns_shields",
        run: t12_multiple_shields_consume_fifo,
    },
    ParityCase {
        id: "T13",
        category: "turns_shields",
        run: t13_redirection_shield_diverts_damage,
    },
    ParityCase {
        id: "T14",
        category: "turns_shields",
        run: t14_shield_ignores_other_targets,
    },
    ParityCase {
        id: "T15",
        category: "turns_shields",
        run: t15_eot_cleanup_preserves_persistent_shields,
    },
    ParityCase {
        id: "T16",
        category: "turns_shields",
        run: t16_scheduler_and_shields_serde_roundtrip,
    },
];

fn run_all() -> ParitySummary {
    let mut passed = 0_usize;
    let mut failed = 0_usize;
    let mut failures = Vec::new();
    let mut transcript = String::new();
    for case in CASES {
        match (case.run)() {
            Ok(note) => {
                passed += 1;
                transcript.push_str(case.category);
                transcript.push(':');
                transcript.push_str(case.id);
                transcript.push('=');
                transcript.push_str(&note);
                transcript.push('\n');
            }
            Err(err) => {
                failed += 1;
                failures.push(format!("{}: {err}", case.id));
            }
        }
    }
    ParitySummary {
        total: CASES.len(),
        passed,
        failed,
        failures,
        digest: fnv1a_64_str(&transcript),
    }
}

#[test]
fn g162_mechanics_j_64_scenarios_deterministic() {
    let r1 = run_all();
    let r2 = run_all();
    assert_eq!(r1.total, 64, "expected exactly 64 executed scenarios");
    assert_eq!(r1.failed, 0, "failures: {:?}", r1.failures);
    assert_eq!(r1.passed, 64);
    assert_eq!(r1.digest, r2.digest, "non-deterministic digest across runs");
    println!(
        "G162_3_STATS total={} passed={} failed={} digest={:016x}",
        r1.total, r1.passed, r1.failed, r1.digest
    );
}

#[test]
fn g162_negative_diagnostic_detects_battle_mismatch() {
    let c = SiegeCoordinator::new();
    let err = check_battle_permanent_assertion(&c, ObjectId(777), true)
        .expect_err("expected explicit mismatch diagnostic");
    assert!(err.contains("BATTLE_ASSERT_MISMATCH"));
}
