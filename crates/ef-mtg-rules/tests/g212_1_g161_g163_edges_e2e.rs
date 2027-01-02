//! Wave G212.1 clean-room edge-case suite for `g161_planeswalkers_triggers_mana_crew`,
//! `g162_battles_storm_evasion_turns`, and `g163_monarch_emblems_companion_kicker`.
//!
//! Executes 32 deterministic scenarios with an inline FNV-1a state digest.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::FormatRules;
use ef_mtg_rules::commander::{CardDef, CommanderLegality, CommanderPairingKind};
use ef_mtg_rules::g150_blink_emblem_coin::{
    EmblemEffectKind, EmblemEffectRegistry, EmblemTriggerEvent, ExiledCardCounterLedger,
};
use ef_mtg_rules::g161_planeswalkers_triggers_mana_crew::{
    AttachmentSbaSnapshot, ChainVeilPlaneswalker, CrewCandidate, ExtendedManaPool,
    InterveningIfTriggerSpec, LandDropTracker, LkiPermanentSnapshot, LkiTriggerEvent,
    LkiTriggerKind, LondonMulliganState, ManaPersistence, ManaSpendRestriction, MountState,
    SpellCategory, VehicleState, build_lki_trigger, check_single_planeswalker_sba,
    evaluate_wave_i_attachment_sbas, resolve_next_apnap_trigger,
    resolve_planeswalker_combat_damage, stack_intervening_if_apnap,
};
use ef_mtg_rules::g162_battles_storm_evasion_turns::{
    BattleSbaOutcome, CascadeCard, ExtraTurnScheduler, MiracleDrawOutcome, MiracleTracker,
    PreventionShieldLedger, ProtectorReassignOutcome, ReboundTracker, RuleOfLawTracker,
    ShieldTarget, SiegeCoordinator, TurnSpellCastTracker, WaveJCombatCreature, activate_ninjutsu,
    can_block_wave_j_evasion, check_battle_permanent_assertion, evaluate_bushido_bonus,
    evaluate_flanking_triggers, resolve_cascade, tick_suspend_with_haste,
};
use ef_mtg_rules::g163_monarch_emblems_companion_kicker::{
    AdditionalCostChoice, AdditionalCostSpec, COMPANION_SPECIAL_ACTION_COST, CompanionError,
    CompanionSideboardState, MultiplayerPoliticsState, PairedCommanderSession,
    evaluate_layer6_layer7_ordered, fire_emblem_triggers, grant_wave_k_emblem,
    resolve_additional_costs, survive_board_wipe_with_emblems,
};
use ef_mtg_rules::ids::{AbilityId, CardDefId, ObjectId, PlayerId};
use ef_mtg_rules::layers::{
    BaseCharacteristics, ContinuousEffect, EffectModification, Layer, PtSublayer,
};
use ef_mtg_rules::mana::{Color, ColorIdentity, ManaCost, ManaPool, ManaSymbol, ManaUnit};
use ef_mtg_rules::planeswalker::LoyaltyActivationContext;
use ef_mtg_rules::stack::Stack;
use ef_mtg_rules::state::GameState;
use ef_mtg_rules::triggers::{
    InterveningIfCondition, InterveningIfResolution, PendingTrigger, TriggerTiming, TurnWatchers,
};
use ef_mtg_rules::turn::{Phase, TurnOrder};
use ef_mtg_rules::zones::{AttachmentKind, AttachmentRegistry, ZoneKind};

fn fnv1a_step(hash: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *hash ^= u64::from(b);
        *hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
}

fn fnv_u64(hash: &mut u64, v: u64) {
    fnv1a_step(hash, &v.to_le_bytes());
}

fn fnv_tag(hash: &mut u64, tag: &str) {
    fnv1a_step(hash, tag.as_bytes());
    fnv1a_step(hash, &[0xff]);
}

#[test]
fn g212_1_thirty_two_deterministic_scenarios() {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let p4 = PlayerId(4);
    let order4 = vec![p1, p2, p3, p4];

    // S01: Chain Veil extra loyalty activation and turn reset (CR 606.3)
    let mut pw = ChainVeilPlaneswalker::new(4);
    pw.grant_extra_activations(1);
    let ctx = LoyaltyActivationContext {
        object_id: ObjectId(101),
        controller: p1,
        actor: p1,
        active_player: p1,
        phase: Phase::PrecombatMain,
        stack_empty: true,
    };
    assert_eq!(
        pw.activate_with_allowance(ctx, 1)
            .expect("first")
            .new_loyalty,
        5
    );
    assert_eq!(
        pw.activate_with_allowance(ctx, -2)
            .expect("second")
            .new_loyalty,
        3
    );
    assert!(pw.activate_with_allowance(ctx, 1).is_err());
    pw.reset_turn_activations();
    assert_eq!(pw.remaining_activations(), 1);
    fnv_tag(&mut h, "s01");
    fnv_u64(&mut h, u64::from(pw.inner.loyalty_counters));

    // S02: Failed negative loyalty activation preserves remaining activation flag
    assert!(pw.activate_with_allowance(ctx, -5).is_err());
    assert_eq!(pw.remaining_activations(), 1);
    fnv_tag(&mut h, "s02");
    fnv_u64(&mut h, u64::from(pw.remaining_activations()));

    // S03: Planeswalker combat damage triggers CR 704.5i zero-loyalty SBA
    let dmg = resolve_planeswalker_combat_damage(&mut pw, ObjectId(101), 4);
    assert!(dmg.triggers_zero_loyalty_sba);
    assert!(check_single_planeswalker_sba(ObjectId(101), p1, &pw).is_some());
    fnv_tag(&mut h, "s03");
    fnv_u64(&mut h, u64::from(dmg.remaining_loyalty));

    // S04: LKI dies trigger keeps pre-departure controller; rejects exile for Dies (CR 603.10a)
    let dies_ev = LkiTriggerEvent {
        snapshot: LkiPermanentSnapshot {
            object_id: ObjectId(201),
            owner: p2,
            controller: p1,
            power: 3,
            toughness: 3,
            counter_total: 2,
            left_from: ZoneKind::Battlefield,
            entered_zone: ZoneKind::Graveyard,
        },
        kind: LkiTriggerKind::Dies,
        ability_id: AbilityId(10),
        order_hint: 0,
    };
    let trig = build_lki_trigger(&dies_ev).expect("dies trigger");
    assert_eq!(trig.controller, p1);
    let mut exile_ev = dies_ev;
    exile_ev.snapshot.entered_zone = ZoneKind::Exile;
    assert!(build_lki_trigger(&exile_ev).is_none());
    exile_ev.kind = LkiTriggerKind::LeavesBattlefield;
    assert!(build_lki_trigger(&exile_ev).is_some());
    fnv_tag(&mut h, "s04");
    fnv_u64(&mut h, u64::from(trig.controller.0));

    // S05: Simultaneous APNAP intervening-if triggers keyed by controller (CR 603.4)
    let mut stack = Stack::new();
    let state = GameState::new_game(FormatRules::Commander, order4.clone()).expect("game state");
    let mut watchers = TurnWatchers::default();
    watchers.players_attacked_this_turn.insert(p1);
    let turn_order = TurnOrder::new(order4.clone()).expect("turn order");
    let mut next_id = 500_u64;
    let specs = vec![
        InterveningIfTriggerSpec {
            pending: PendingTrigger {
                source: ObjectId(300),
                controller: p1,
                ability_id: AbilityId(77),
                timing: TriggerTiming::Dies,
                order_hint: 0,
            },
            condition: Some(InterveningIfCondition::Raid { player: p1 }),
        },
        InterveningIfTriggerSpec {
            pending: PendingTrigger {
                source: ObjectId(300),
                controller: p2,
                ability_id: AbilityId(77),
                timing: TriggerTiming::Dies,
                order_hint: 0,
            },
            condition: Some(InterveningIfCondition::Raid { player: p2 }),
        },
    ];
    let (_entries, conds) = stack_intervening_if_apnap(
        &mut stack,
        &turn_order,
        p1,
        specs,
        &state,
        &watchers,
        &mut next_id,
    );
    let res1 = resolve_next_apnap_trigger(&mut stack, &conds, &state, &watchers).expect("p1");
    assert_eq!(res1.controller, p1);
    assert_eq!(res1.resolution, InterveningIfResolution::Resolve);
    assert!(resolve_next_apnap_trigger(&mut stack, &conds, &state, &watchers).is_none());
    fnv_tag(&mut h, "s05");
    fnv_u64(&mut h, u64::from(res1.controller.0));

    // S06: Intervening-if re-check fizzles on resolution when condition turns false
    let specs2 = vec![
        InterveningIfTriggerSpec {
            pending: PendingTrigger {
                source: ObjectId(301),
                controller: p1,
                ability_id: AbilityId(88),
                timing: TriggerTiming::Dies,
                order_hint: 0,
            },
            condition: Some(InterveningIfCondition::Raid { player: p1 }),
        },
        InterveningIfTriggerSpec {
            pending: PendingTrigger {
                source: ObjectId(301),
                controller: p2,
                ability_id: AbilityId(88),
                timing: TriggerTiming::Dies,
                order_hint: 0,
            },
            condition: Some(InterveningIfCondition::Raid { player: p2 }),
        },
    ];
    watchers.players_attacked_this_turn.insert(p2);
    let (_e2, conds2) = stack_intervening_if_apnap(
        &mut stack,
        &turn_order,
        p1,
        specs2,
        &state,
        &watchers,
        &mut next_id,
    );
    watchers.players_attacked_this_turn.remove(&p2);
    let top_p2 = resolve_next_apnap_trigger(&mut stack, &conds2, &state, &watchers).expect("p2");
    assert_eq!(top_p2.controller, p2);
    assert_eq!(
        top_p2.resolution,
        InterveningIfResolution::FizzledOnResolution
    );
    let bot_p1 = resolve_next_apnap_trigger(&mut stack, &conds2, &state, &watchers).expect("p1");
    assert_eq!(bot_p1.controller, p1);
    assert_eq!(bot_p1.resolution, InterveningIfResolution::Resolve);
    fnv_tag(&mut h, "s06");
    fnv_u64(&mut h, 2);

    // S07: ExtendedManaPool spends matching restricted mana before unrestricted (CR 106.6)
    let mut ep = ExtendedManaPool::new();
    ep.add(
        ManaUnit::Colored(Color::Green),
        1,
        ManaSpendRestriction::CreaturesOnly,
        ManaPersistence::EmptiesAtStepEnd,
    );
    ep.add(
        ManaUnit::Colored(Color::Green),
        1,
        ManaSpendRestriction::Unrestricted,
        ManaPersistence::PersistsAcrossSteps,
    );
    ep.spend_for_spell(
        &ManaCost::new(vec![ManaSymbol::Colored(Color::Green)]),
        &[SpellCategory::Creature],
    )
    .expect("pay");
    assert_eq!(ep.total(), 1);
    ep.on_step_end();
    assert_eq!(ep.amount_of(ManaUnit::Colored(Color::Green)), 1);
    fnv_tag(&mut h, "s07");
    fnv_u64(&mut h, u64::from(ep.total()));

    // S08: ConvertsToColorlessAtStepEnd retains mana as colorless
    let mut ep2 = ExtendedManaPool::new();
    ep2.add(
        ManaUnit::Colored(Color::Blue),
        2,
        ManaSpendRestriction::Unrestricted,
        ManaPersistence::ConvertsToColorlessAtStepEnd,
    );
    ep2.add(
        ManaUnit::Colored(Color::Red),
        1,
        ManaSpendRestriction::Unrestricted,
        ManaPersistence::EmptiesAtStepEnd,
    );
    ep2.on_step_end();
    assert_eq!(ep2.amount_of(ManaUnit::Colorless), 2);
    assert_eq!(ep2.amount_of(ManaUnit::Colored(Color::Red)), 0);
    fnv_tag(&mut h, "s08");
    fnv_u64(&mut h, u64::from(ep2.amount_of(ManaUnit::Colorless)));

    // S09: Spend restriction blocks wrong spell category atomically
    let mut ep3 = ExtendedManaPool::new();
    ep3.add(
        ManaUnit::Colored(Color::Red),
        1,
        ManaSpendRestriction::ArtifactsOnly,
        ManaPersistence::EmptiesAtStepEnd,
    );
    assert!(
        ep3.spend_for_spell(
            &ManaCost::new(vec![ManaSymbol::Colored(Color::Red)]),
            &[SpellCategory::Creature],
        )
        .is_err()
    );
    assert_eq!(ep3.total(), 1);
    fnv_tag(&mut h, "s09");
    fnv_u64(&mut h, u64::from(ep3.total()));

    // S10: London Mulligan bottom count, order, and keep lock (CR 103.5)
    let lib: Vec<ObjectId> = (1..=12).map(ObjectId).collect();
    let mut mull = LondonMulliganState::start(lib);
    assert_eq!(mull.hand.len(), 7);
    assert_eq!(mull.mulligan().expect("mull1"), 1);
    assert!(mull.keep_and_bottom(&[]).is_err());
    assert!(mull.keep_and_bottom(&[9]).is_err());
    mull.keep_and_bottom(&[0]).expect("bottom 1");
    assert_eq!(mull.hand.len(), 6);
    assert!(mull.mulligan().is_err());
    fnv_tag(&mut h, "s10");
    fnv_u64(&mut h, mull.hand.len() as u64);

    // S11: Extra land drops and sorcery-speed guard (CR 305.2)
    let mut lands = LandDropTracker::new();
    assert!(lands.try_play_land(false, true).is_err());
    lands.grant_extra(2);
    assert_eq!(lands.try_play_land(true, true).expect("l1"), 2);
    assert_eq!(lands.try_play_land(true, true).expect("l2"), 1);
    assert_eq!(lands.try_play_land(true, true).expect("l3"), 0);
    assert!(lands.try_play_land(true, true).is_err());
    lands.reset_for_new_turn();
    assert_eq!(lands.remaining(), 1);
    fnv_tag(&mut h, "s11");
    fnv_u64(&mut h, u64::from(lands.remaining()));

    // S12: Crew allows summoning-sick creatures and ignores negative power (CR 702.122, 107.1b)
    let mut veh = VehicleState::new(ObjectId(400), 3);
    let neg_c = CrewCandidate {
        object_id: ObjectId(401),
        power: -2,
        tapped: false,
        is_creature: true,
        summoning_sick: true,
    };
    let big_c = CrewCandidate {
        object_id: ObjectId(402),
        power: 3,
        tapped: false,
        is_creature: true,
        summoning_sick: true,
    };
    assert!(veh.crew(&[neg_c]).is_err());
    assert_eq!(veh.crew(&[neg_c, big_c]).expect("crewed").len(), 2);
    assert!(veh.crewed_this_turn);
    veh.clear_end_of_turn();
    assert!(!veh.crewed_this_turn);
    fnv_tag(&mut h, "s12");
    fnv_u64(&mut h, u64::from(veh.crew_value));

    // S13: Saddle enforces sorcery speed and rejects duplicate/tapped candidates (CR 702.171)
    let mut mount = MountState::new(ObjectId(410), 2);
    assert!(mount.saddle(&[big_c], true, false).is_err());
    assert!(mount.saddle(&[big_c, big_c], true, true).is_err());
    assert!(mount.saddle(&[big_c], true, true).is_ok());
    assert!(mount.saddled_this_turn);
    fnv_tag(&mut h, "s13");
    fnv_u64(&mut h, u64::from(mount.saddled_this_turn));

    // S14: Animated Equipment detaches onto battlefield while Aura goes to graveyard (CR 301.5c, 704.5m)
    let mut att = AttachmentRegistry::new();
    let host = ObjectId(500);
    let equip = ObjectId(501);
    let aura = ObjectId(502);
    att.attach(equip, host, AttachmentKind::Equipment)
        .expect("equip");
    att.attach(aura, host, AttachmentKind::Aura).expect("aura");
    let mut snap = AttachmentSbaSnapshot::default();
    snap.present_attachments.extend([equip, aura]);
    snap.valid_hosts.insert(host);
    snap.creature_hosts.insert(host);
    snap.animated_equipment.insert(equip);
    snap.protected_attachments.insert(aura);
    let sba_out = evaluate_wave_i_attachment_sbas(&mut att, &snap);
    assert_eq!(sba_out.detached_equipment, vec![equip]);
    assert_eq!(sba_out.auras_to_graveyard, vec![aura]);
    fnv_tag(&mut h, "s14");
    fnv_u64(
        &mut h,
        (sba_out.detached_equipment.len() + sba_out.auras_to_graveyard.len()) as u64,
    );

    // S15: Siege Battle rejects protector attack and flips at 0 defense (CR 310.8a, 310.11b)
    let mut siege = SiegeCoordinator::new();
    let battle_id = ObjectId(600);
    siege
        .enter_siege(battle_id, p1, p2, 4, "Siege Front", "Siege Back")
        .expect("enter");
    assert!(!siege.can_attack_battle(battle_id, p2));
    assert!(siege.deal_combat_damage(battle_id, p2, 1).is_err());
    let (_d, sba) = siege.deal_combat_damage(battle_id, p1, 4).expect("defeat");
    assert_eq!(sba, BattleSbaOutcome::ExileAndCastTransformed);
    assert!(check_battle_permanent_assertion(&siege, battle_id, false).is_ok());
    assert!(siege.cast_transformed(battle_id).is_ok());
    fnv_tag(&mut h, "s15");
    fnv_u64(&mut h, battle_id.0);

    // S16: Siege Battle protector departure reassigns or sends to graveyard (CR 310.10)
    let b2 = ObjectId(601);
    siege
        .enter_siege(b2, p1, p2, 3, "B2 Front", "B2 Back")
        .expect("enter2");
    assert_eq!(
        siege
            .handle_player_left(b2, p2, &[p1, p3])
            .expect("reassign"),
        ProtectorReassignOutcome::Reassigned {
            previous: p2,
            new_protector: p3,
        }
    );
    assert_eq!(
        siege.handle_player_left(b2, p3, &[p1]).expect("none left"),
        ProtectorReassignOutcome::NoEligibleOpponentPutIntoGraveyard
    );
    fnv_tag(&mut h, "s16");
    fnv_u64(&mut h, b2.0);

    // S17: Storm counts all players' prior spells this turn (CR 702.40a)
    let mut storm = TurnSpellCastTracker::new();
    assert_eq!(storm.record_spell_cast(p1), 0);
    assert_eq!(storm.record_spell_cast(p2), 1);
    let prior = storm.record_spell_cast(p1);
    let outcome = storm.resolve_storm(ObjectId(700), prior, 800);
    assert_eq!(outcome.copies_created, 2);
    storm.reset_turn();
    assert_eq!(storm.total_spells_this_turn, 0);
    fnv_tag(&mut h, "s17");
    fnv_u64(&mut h, u64::from(outcome.copies_created));

    // S18: Cascade skips lands and equal-MV cards, hits strictly lower MV (CR 702.85a)
    let lib_c = vec![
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
            name: "Four".to_owned(),
        },
        CascadeCard {
            object_id: ObjectId(3),
            mana_value: 2,
            is_land: false,
            name: "Two".to_owned(),
        },
        CascadeCard {
            object_id: ObjectId(4),
            mana_value: 1,
            is_land: false,
            name: "One".to_owned(),
        },
    ];
    let casc = resolve_cascade(4, &lib_c, 1);
    assert_eq!(casc.hit_card, Some(ObjectId(3)));
    assert_eq!(casc.bottom_cards.len(), 2);
    assert_eq!(casc.remaining_library, vec![ObjectId(4)]);
    fnv_tag(&mut h, "s18");
    fnv_u64(&mut h, casc.hit_card.expect("hit").0);

    // S19: Suspend tick grants haste for creature cards on last time counter (CR 702.62a)
    let mut ledger = ExiledCardCounterLedger::new();
    let _ = ledger.register_suspended(ObjectId(710), p1, CardDefId("sus-1".to_owned()), 1);
    let mut creatures = BTreeSet::new();
    creatures.insert(ObjectId(710));
    let sus = tick_suspend_with_haste(&mut ledger, p1, &creatures);
    assert_eq!(sus.haste_grants, vec![ObjectId(710)]);
    fnv_tag(&mut h, "s19");
    fnv_u64(&mut h, sus.haste_grants.len() as u64);

    // S20: Rebound exiles only if cast from hand (CR 702.88a)
    let mut reb = ReboundTracker::new();
    assert!(!reb.resolve_rebound_spell(ObjectId(720), p1, CardDefId("reb-1".to_owned()), false));
    assert!(reb.resolve_rebound_spell(ObjectId(721), p1, CardDefId("reb-2".to_owned()), true));
    assert_eq!(reb.claim_upkeep_rebounds(p2).len(), 0);
    assert_eq!(reb.claim_upkeep_rebounds(p1).len(), 1);
    assert_eq!(reb.pending_count(), 0);
    fnv_tag(&mut h, "s20");
    fnv_u64(&mut h, 1);

    // S21: Miracle triggers only on first draw each turn (CR 702.94a)
    let mut mir = MiracleTracker::new();
    assert_eq!(
        mir.record_draw(p1, ObjectId(730), true),
        MiracleDrawOutcome::MiracleTriggered {
            object_id: ObjectId(730),
        }
    );
    assert_eq!(
        mir.record_draw(p1, ObjectId(731), true),
        MiracleDrawOutcome::NormalDraw
    );
    assert!(mir.can_cast_for_miracle(ObjectId(730)));
    assert!(mir.consume_miracle(ObjectId(730)));
    mir.reset_turn();
    fnv_tag(&mut h, "s21");
    fnv_u64(&mut h, 1);

    // S22: Ninjutsu swaps only unblocked attackers (CR 702.49a)
    let mut atk = WaveJCombatCreature::new(ObjectId(740), p1, 1, 1);
    atk.attacking = true;
    atk.blocked = true;
    let mut ninja = WaveJCombatCreature::new(ObjectId(741), p1, 3, 2);
    assert!(activate_ninjutsu(p1, &mut atk, &mut ninja, p2).is_err());
    atk.blocked = false;
    let swap = activate_ninjutsu(p1, &mut atk, &mut ninja, p2).expect("swap");
    assert!(swap.enters_tapped_and_attacking && ninja.tapped && ninja.attacking && !atk.attacking);
    fnv_tag(&mut h, "s22");
    fnv_u64(&mut h, swap.entering_ninja.0);

    // S23: Shadow & Horsemanship blocking matrix (CR 702.28a, 702.31a)
    let mut sh = WaveJCombatCreature::new(ObjectId(750), p1, 2, 2);
    sh.shadow = true;
    let mut hm = WaveJCombatCreature::new(ObjectId(751), p2, 2, 2);
    hm.horsemanship = true;
    let van = WaveJCombatCreature::new(ObjectId(752), p2, 2, 2);
    assert!(!can_block_wave_j_evasion(&sh, &van));
    assert!(!can_block_wave_j_evasion(&hm, &van));
    assert!(can_block_wave_j_evasion(&van, &hm));
    fnv_tag(&mut h, "s23");
    fnv_u64(&mut h, 1);

    // S24: Flanking stacks and Bushido grants +N/+N only while engaged (CR 702.25a, 702.45a)
    let mut flk = WaveJCombatCreature::new(ObjectId(760), p1, 2, 2);
    flk.flanking_count = 2;
    flk.bushido_value = 3;
    let pens = evaluate_flanking_triggers(&flk, &[van]);
    assert_eq!(pens.len(), 1);
    assert_eq!((pens[0].delta_power, pens[0].delta_toughness), (-2, -2));
    assert_eq!(evaluate_bushido_bonus(&flk, true), (3, 3));
    assert_eq!(evaluate_bushido_bonus(&flk, false), (0, 0));
    fnv_tag(&mut h, "s24");
    fnv_u64(&mut h, u64::from(pens[0].delta_power.unsigned_abs()));

    // S25: Extra turns execute LIFO and skip replacements consume turns (CR 500.7, 614.10)
    let mut sched = ExtraTurnScheduler::new();
    assert!(sched.schedule_extra_turn(p2));
    assert!(sched.schedule_extra_turn(p3));
    sched.skip_next_turns(p3, 1);
    let next = sched.advance_turn(&order4, 0);
    assert_eq!(next.next_player, p2);
    assert_eq!(next.skipped_players, vec![p3]);
    fnv_tag(&mut h, "s25");
    fnv_u64(&mut h, u64::from(next.next_player.0));

    // S26: Rule of Law enforces per-player spell cap and resets at turn end
    let mut rol = RuleOfLawTracker::default();
    assert_eq!(rol.record_spell_cast(p1).expect("p1"), 1);
    assert!(rol.record_spell_cast(p1).is_err());
    assert_eq!(rol.record_spell_cast(p2).expect("p2"), 1);
    rol.reset_turn();
    assert!(rol.can_cast_spell(p1).is_ok());
    fnv_tag(&mut h, "s26");
    fnv_u64(&mut h, 1);

    // S27: FIFO prevention and redirection shields conserve total damage (CR 615)
    let mut shields = PreventionShieldLedger::new();
    let _s1 = shields.add_prevention_shield(ShieldTarget::Player(p1), 2, true);
    let _s2 = shields.add_redirection_shield(
        ShieldTarget::Player(p1),
        3,
        ShieldTarget::Player(p2),
        false,
    );
    let dmg_out = shields.apply_damage(ShieldTarget::Player(p1), 7);
    assert_eq!((dmg_out.prevented_damage, dmg_out.final_damage), (2, 2));
    assert_eq!(dmg_out.redirected, vec![(ShieldTarget::Player(p2), 3)]);
    assert_eq!(shields.active_count(), 0);
    fnv_tag(&mut h, "s27");
    fnv_u64(&mut h, u64::from(dmg_out.final_damage));

    // S28: Monarch + Initiative reject self-damage transfer and steal on combat damage (CR 724/725)
    let mut pol = MultiplayerPoliticsState::new();
    pol.monarch.become_monarch(p1);
    let _ = pol.initiative.take_initiative(p1);
    let self_hit = pol.on_combat_damage_to_player(p1, p1, &order4);
    assert!(!self_hit.monarch_transferred && self_hit.initiative_room_entered.is_none());
    let steal = pol.on_combat_damage_to_player(p2, p1, &order4);
    assert!(steal.monarch_transferred && steal.new_monarch == Some(p2));
    assert_eq!(pol.end_step_monarch_draw(p2), 1);
    fnv_tag(&mut h, "s28");
    fnv_u64(&mut h, u64::from(steal.new_monarch.expect("monarch").0));

    // S29: Monarch/Initiative departure reassigns and clears goads (CR 724.4, 725.4)
    let dep = pol.on_player_left_game(p2, p3, &[p1, p2, p3, p4]);
    assert_eq!(dep.new_monarch, Some(p3));
    assert_eq!(dep.new_initiative_holder, Some(p3));
    assert!(dep.goads_cleared);
    let goad_req = pol.evaluate_goad_attack(ObjectId(800), &[p1, p3]);
    assert!(!goad_req.must_attack);
    fnv_tag(&mut h, "s29");
    fnv_u64(&mut h, u64::from(dep.new_monarch.expect("monarch").0));

    // S30: Emblems survive board wipes and reject removal; Layer 7b/7c ordered (CR 114.2, 613)
    let mut emblems = EmblemEffectRegistry::new();
    grant_wave_k_emblem(
        &mut emblems,
        ObjectId(810),
        p1,
        "Test Emblem Source",
        "Whenever you cast a spell, draw a card.",
        EmblemEffectKind::TriggeredDraw {
            on_event: EmblemTriggerEvent::SpellCastBy { player: p1 },
            count: 1,
        },
    )
    .expect("grant");
    let wipe = survive_board_wipe_with_emblems(&mut emblems, &[ObjectId(811)], &[ObjectId(810)]);
    assert_eq!(wipe.surviving_emblem_count, 1);
    assert_eq!(wipe.rejected_emblem_removals, vec![ObjectId(810)]);
    assert_eq!(
        fire_emblem_triggers(&emblems, &EmblemTriggerEvent::SpellCastBy { player: p1 }).len(),
        1
    );
    let base = BaseCharacteristics {
        object_id: ObjectId(812),
        name: "Bear".to_owned(),
        controller: p1,
        types: vec!["Creature".to_owned()],
        colors: ColorIdentity::from_color(Color::Green),
        keywords: BTreeSet::new(),
        power: 2,
        toughness: 2,
        counters: BTreeMap::new(),
        text_tags: Vec::new(),
    };
    let effs = vec![
        ContinuousEffect {
            id: 1,
            source: ObjectId(813),
            timestamp: 10,
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            target: ObjectId(812),
            effect: EffectModification::SetBasePt {
                power: 1,
                toughness: 1,
            },
        },
        ContinuousEffect {
            id: 2,
            source: ObjectId(814),
            timestamp: 20,
            layer: Layer::PowerToughness(PtSublayer::ModifyPt),
            target: ObjectId(812),
            effect: EffectModification::ModifyPt {
                power_delta: 2,
                toughness_delta: 2,
            },
        },
    ];
    let trace = evaluate_layer6_layer7_ordered(&base, &effs, &[], false);
    assert_eq!((trace.effective.power, trace.effective.toughness), (3, 3));
    assert_eq!(trace.layer7b_ids, vec![1]);
    assert_eq!(trace.layer7c_ids, vec![2]);
    fnv_tag(&mut h, "s30");
    fnv_u64(&mut h, u64::from(trace.effective.power.unsigned_abs()));

    // S31: Companion special action costs {3} once per game; Partner IDs must differ (CR 702.139, 903.8)
    let mut comp = CompanionSideboardState::new_in_sideboard(ObjectId(820));
    assert!(matches!(
        comp.check_cast_allowed(),
        Err(CompanionError::CannotCastDirectlyFromSideboard { .. })
    ));
    let mut pool = ManaPool::default();
    pool.add(
        ManaUnit::Colored(Color::Blue),
        COMPANION_SPECIAL_ACTION_COST,
    );
    assert_eq!(
        comp.pay_to_put_into_hand(&mut pool, true, true)
            .expect("put in hand"),
        ZoneKind::Hand
    );
    assert!(comp.check_cast_allowed().is_ok());
    assert!(comp.pay_to_put_into_hand(&mut pool, true, true).is_err());
    let c1 = CardDef {
        id: CardDefId("cmdr-1".to_owned()),
        name: "Alpha".to_owned(),
        color_identity: ColorIdentity::from_color(Color::White),
        is_legendary: true,
        is_basic_land: false,
        can_be_commander: true,
        commander_legality: CommanderLegality::default(),
        power_toughness: Some((2, 2)),
    };
    let c2 = CardDef {
        id: CardDefId("cmdr-2".to_owned()),
        name: "Beta".to_owned(),
        color_identity: ColorIdentity::from_color(Color::Blue),
        is_legendary: true,
        is_basic_land: false,
        can_be_commander: true,
        commander_legality: CommanderLegality::default(),
        power_toughness: Some((2, 2)),
    };
    assert!(
        PairedCommanderSession::try_new(
            ObjectId(900),
            &c1,
            &CommanderPairingKind::PartnerAny,
            ObjectId(900),
            &c2,
            &CommanderPairingKind::PartnerAny,
        )
        .is_err()
    );
    let mut pair = PairedCommanderSession::try_new(
        ObjectId(900),
        &c1,
        &CommanderPairingKind::PartnerAny,
        ObjectId(901),
        &c2,
        &CommanderPairingKind::PartnerAny,
    )
    .expect("pair");
    assert_eq!(pair.record_independent_cast(ObjectId(900)), 2);
    assert_eq!(pair.current_tax(ObjectId(901)), 0);
    fnv_tag(&mut h, "s31");
    fnv_u64(&mut h, u64::from(pair.current_tax(ObjectId(900))));

    // S32: Additional costs (Kicker + Multikicker + Buyback + Squad + Spree validation)
    let spec = AdditionalCostSpec {
        base_cost: ManaCost::new(vec![ManaSymbol::Colored(Color::Red)]),
        kicker_cost: Some(ManaCost::new(vec![ManaSymbol::Generic(1)])),
        multikicker_cost: Some(ManaCost::new(vec![ManaSymbol::Colored(Color::Red)])),
        entwine_cost: None,
        escalate_cost: None,
        spree_mode_costs: vec![ManaCost::new(vec![ManaSymbol::Generic(2)])],
        buyback_cost: Some(ManaCost::new(vec![ManaSymbol::Generic(1)])),
        squad_cost: Some(ManaCost::new(vec![ManaSymbol::Generic(1)])),
    };
    let mut mpool = ManaPool::default();
    mpool.add(ManaUnit::Colored(Color::Red), 10);
    let choice = AdditionalCostChoice {
        kicked: true,
        multikicker_count: 2,
        entwined: false,
        escalate_modes_chosen: 0,
        spree_modes_chosen: vec![0],
        buyback_paid: true,
        squad_count: 2,
    };
    let add_res = resolve_additional_costs(&spec, &choice, &mut mpool).expect("paid");
    assert_eq!(add_res.resolution_destination, ZoneKind::Hand);
    assert_eq!(add_res.squad_token_copies, 2);
    assert!(add_res.is_kicked);
    assert_eq!(add_res.total_mana_value, 9);
    let mut dup_choice = choice;
    dup_choice.spree_modes_chosen = vec![0, 0];
    assert!(resolve_additional_costs(&spec, &dup_choice, &mut mpool).is_err());
    fnv_tag(&mut h, "s32");
    fnv_u64(&mut h, u64::from(add_res.total_mana_value));

    println!("G212_1_DIGEST=0x{h:016x} SCENARIOS=32");
    assert_eq!(h, 0xce80_7cf3_3620_de36);
}

#[test]
fn g212_1_review_regressions_m1_m2_l1() {
    use ef_mtg_rules::g161_planeswalkers_triggers_mana_crew::CrewError;

    let p1 = PlayerId(1);
    let p2 = PlayerId(2);

    // M1: Crew & Saddle reject self-tap (CR 702.122a / 702.171a).
    let mut veh = VehicleState::new(ObjectId(950), 2);
    let self_cand = CrewCandidate {
        object_id: ObjectId(950),
        power: 5,
        tapped: false,
        is_creature: true,
        summoning_sick: false,
    };
    assert_eq!(
        veh.crew(&[self_cand]),
        Err(CrewError::SelfTap {
            object_id: ObjectId(950),
        })
    );
    let mut mount = MountState::new(ObjectId(951), 2);
    let mount_self = CrewCandidate {
        object_id: ObjectId(951),
        power: 3,
        tapped: false,
        is_creature: true,
        summoning_sick: false,
    };
    assert_eq!(
        mount.saddle(&[mount_self], true, true),
        Err(CrewError::SelfTap {
            object_id: ObjectId(951),
        })
    );

    // M2: Equal order_hint triggers from the same controller preserve distinct conditions (CR 603.4).
    let mut stack = Stack::new();
    let state = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("state");
    let mut watchers = TurnWatchers::default();
    watchers.players_attacked_this_turn.insert(p1);
    let order = TurnOrder::new(vec![p1, p2]).expect("order");
    let mut next_id = 1000_u64;
    let specs = vec![
        InterveningIfTriggerSpec {
            pending: PendingTrigger {
                source: ObjectId(960),
                controller: p1,
                ability_id: AbilityId(42),
                timing: TriggerTiming::Dies,
                order_hint: 0,
            },
            condition: None,
        },
        InterveningIfTriggerSpec {
            pending: PendingTrigger {
                source: ObjectId(960),
                controller: p1,
                ability_id: AbilityId(42),
                timing: TriggerTiming::Dies,
                order_hint: 0,
            },
            condition: Some(InterveningIfCondition::Raid { player: p1 }),
        },
    ];
    let (_entries, conds) = stack_intervening_if_apnap(
        &mut stack,
        &order,
        p1,
        specs,
        &state,
        &watchers,
        &mut next_id,
    );
    // Flip Raid off before resolving: top trigger (conditional) fizzles; bottom (unconditional) resolves.
    watchers.players_attacked_this_turn.remove(&p1);
    let top = resolve_next_apnap_trigger(&mut stack, &conds, &state, &watchers).expect("top");
    let bot = resolve_next_apnap_trigger(&mut stack, &conds, &state, &watchers).expect("bot");
    assert_eq!(top.resolution, InterveningIfResolution::FizzledOnResolution);
    assert_eq!(bot.resolution, InterveningIfResolution::Resolve);

    // L1: ExtraTurnScheduler::advance_turn does not panic on empty turn_order.
    let mut sched = ExtraTurnScheduler::new();
    let empty_res = sched.advance_turn(&[], 0);
    assert!(!empty_res.was_extra_turn);
    assert!(sched.schedule_extra_turn(p2));
    let extra_res = sched.advance_turn(&[], 0);
    assert!(extra_res.was_extra_turn);
    assert_eq!(extra_res.next_player, p2);
}
