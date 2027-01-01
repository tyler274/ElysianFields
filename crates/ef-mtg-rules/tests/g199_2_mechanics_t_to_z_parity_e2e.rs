//! Wave G199.2 clean-room CR parity suite: T-Z mechanics sweep.
//!
//! Exercises 32 deterministic scenarios across 4 clusters (completing the alphabetical
//! CR parity sweep alongside N/O/P/Q-S suites):
//! 1. Trample, Transform / Daybound-Nightbound / Disturb, Time (Vanishing / Fading / Echo),
//!    and Transmute (CR 702.19, 712, 702.145, 702.146, 702.63, 702.32, 702.30, 702.53).
//! 2. Undying / Persist (incl. Mutate LTB), Unearth / Encore, Vigilance / Ward /
//!    Uncounterable (CR 702.93, 702.79, 702.84, 702.141, 702.21).
//! 3. Wither / Infect / Deathtouch / Indestructible & Toxic / Poison / Proliferate
//!    (CR 702.80, 702.90, 702.2, 704.5f, 704.5h, 702.164, 701.27) -- includes regression
//!    coverage for Wither/Infect + Deathtouch killing non-indestructible creatures with > 0 toughness.
//! 4. Multiplayer Politics & Zones: Monarch / Initiative / Undercity / Venture / Goad /
//!    CR 724.4 / 725.4 player-leave handoff (CR 309, 701.46, 724, 725, 701.38).

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_mtg_rules::combat::KeywordAbility;
use ef_mtg_rules::dfc::{DfcFace, DfcFaceSpec, DfcState, transform_permanent};
use ef_mtg_rules::g155_attachments_daynight_xspells::DayNightController;
use ef_mtg_rules::g158_morph_mutate_classes_split::{WardOutcome, resolve_ward};
use ef_mtg_rules::g159_mutate_copy_mana_combat::{
    DamageSourceKind, WaveGAttacker, WaveGBlocker, resolve_wave_g_strike,
};
use ef_mtg_rules::g163_monarch_emblems_companion_kicker::MultiplayerPoliticsState;
use ef_mtg_rules::g166_banding_splice_delirium_counters::{
    PermanentCounterLedger, PlayerCounterLedger, apply_toxic_combat_damage, proliferate_subset,
};
use ef_mtg_rules::g167_devotion_dredge_cycling_regen::{
    AlternateHandError, GraveyardBlitzKind, GraveyardBlitzState, activate_transmute,
};
use ef_mtg_rules::g168_mutate_daynight_dungeons_costs::{
    ClassicDungeon, DisturbError, DisturbPermanent, DungeonBranch, DungeonProgressState,
    enter_daybound_or_nightbound,
};
use ef_mtg_rules::g172_vehicles_time_layers_split::{
    EchoState, FadingState, UpkeepSurvival, VanishingState,
};
use ef_mtg_rules::g177_ring_counterspell_mutate_freeze::{
    MutateComponentRecord, MutateLtbContext, MutateLtbEffectKind, resolve_mutate_ltb_cr727_3c,
};
use ef_mtg_rules::ids::{CardDefId, ObjectId, PlayerId};
use ef_mtg_rules::mana::{Color, ManaCost, ManaPool, ManaSymbol, ManaUnit};
use ef_mtg_rules::random_and_choices::DayNightState;
use ef_mtg_rules::state::{CounterKind, PermanentState, TapState};
use ef_mtg_rules::zones::ZoneKind;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

type ScenarioFn = fn() -> String;

fn mk_attacker(
    power: i32,
    damage_kind: DamageSourceKind,
    keywords: &[KeywordAbility],
) -> WaveGAttacker {
    WaveGAttacker {
        power,
        keywords: keywords.iter().copied().collect(),
        double_strike: false,
        damage_kind,
    }
}

fn mk_blocker(toughness: i32, marked_damage: u32, indestructible: bool) -> WaveGBlocker {
    WaveGBlocker {
        toughness,
        marked_damage,
        indestructible,
    }
}

fn mk_comps(items: &[(u64, bool)]) -> Vec<MutateComponentRecord> {
    items
        .iter()
        .map(|&(id, is_token)| MutateComponentRecord {
            object_id: ObjectId(id),
            is_token,
        })
        .collect()
}

fn mk_ctx(plus_one: u32, minus_one: u32, had_flying: bool) -> MutateLtbContext {
    MutateLtbContext {
        plus_one_counters: plus_one,
        minus_one_counters: minus_one,
        had_flying,
        condition_met: true,
    }
}

// ---------------------------------------------------------------------------
// Cluster 1: Trample, Transform / Daybound-Nightbound / Disturb, Time, Transmute
// ---------------------------------------------------------------------------

fn tz01_trample_over_zero_marked_and_damaged_blockers() -> String {
    let atk = mk_attacker(6, DamageSourceKind::Normal, &[KeywordAbility::Trample]);
    let blockers = [mk_blocker(4, 2, false), mk_blocker(3, 0, false)];
    let res = resolve_wave_g_strike(&atk, &blockers, false);
    assert_eq!(res.blocker_marked_damage, vec![2, 3]);
    assert_eq!(res.blockers_destroyed, vec![true, true]);
    assert_eq!(res.player_damage, 1);
    "trample:2_3_p1".to_owned()
}

fn tz02_trample_without_keyword_stops_overflow() -> String {
    let atk = mk_attacker(6, DamageSourceKind::Normal, &[]);
    let blockers = [mk_blocker(2, 0, false)];
    let res = resolve_wave_g_strike(&atk, &blockers, false);
    assert_eq!(res.blocker_marked_damage, vec![6]);
    assert_eq!(res.player_damage, 0);
    "no_trample:p0".to_owned()
}

fn tz03_transform_preserves_identity_counters_tapped_and_front_mv() -> String {
    let front = DfcFaceSpec::creature("Day Form", CardDefId::new("day_f"), 3, 2, 2);
    let back = DfcFaceSpec::creature("Night Form", CardDefId::new("night_f"), 0, 4, 4);
    let mut dfc = DfcState::new(front, back);
    let mut counters = BTreeMap::new();
    let _ = counters.insert(CounterKind::PlusOnePlusOne, 2);
    let mut perm = PermanentState {
        object_id: ObjectId(77),
        card_def_id: CardDefId::new("day_f"),
        controller: PlayerId(1),
        owner: PlayerId(1),
        tapped_state: TapState::Tapped,
        counters,
        power: 2,
        toughness: 2,
        marked_damage: 1,
        is_creature: true,
    };
    let out = transform_permanent(&mut perm, &mut dfc, &[ObjectId(88)]);
    assert_eq!(out.object_id, ObjectId(77));
    assert_eq!(out.from_face, DfcFace::Front);
    assert_eq!(out.to_face, DfcFace::Back);
    assert_eq!(out.preserved_tapped_state, TapState::Tapped);
    assert_eq!(out.preserved_attachments, vec![ObjectId(88)]);
    assert_eq!(perm.effective_power(), 6);
    assert_eq!(perm.effective_toughness(), 6);
    assert_eq!(dfc.effective_mana_value(), 3);
    "transform:6x6_mv3".to_owned()
}

fn tz04_daybound_initializes_day_and_nightbound_initializes_night() -> String {
    let mut day_ctrl = DayNightController::new();
    assert_eq!(day_ctrl.state(), DayNightState::Neither);
    assert_eq!(
        enter_daybound_or_nightbound(&mut day_ctrl, ObjectId(1), false),
        DayNightState::Day
    );
    // Subsequent Nightbound entry does not flip already-established Day.
    assert_eq!(
        enter_daybound_or_nightbound(&mut day_ctrl, ObjectId(2), true),
        DayNightState::Day
    );

    let mut night_ctrl = DayNightController::new();
    assert_eq!(
        enter_daybound_or_nightbound(&mut night_ctrl, ObjectId(3), true),
        DayNightState::Night
    );
    "daynight:init_ok".to_owned()
}

fn tz05_disturb_requires_graveyard_and_exiles_on_ltb() -> String {
    assert_eq!(
        DisturbPermanent::cast_from_graveyard(ObjectId(1), ZoneKind::Hand).unwrap_err(),
        DisturbError::NotInGraveyard {
            origin: ZoneKind::Hand
        }
    );
    assert_eq!(
        DisturbPermanent::cast_from_graveyard(ObjectId(1), ZoneKind::Battlefield).unwrap_err(),
        DisturbError::AlreadyOnBattlefield {
            object_id: ObjectId(1)
        }
    );
    let dp = DisturbPermanent::cast_from_graveyard(ObjectId(1), ZoneKind::Graveyard).unwrap();
    assert_eq!(dp.face, DfcFace::Back);
    assert_eq!(dp.route_destination(ZoneKind::Graveyard), ZoneKind::Exile);
    assert_eq!(dp.route_destination(ZoneKind::Hand), ZoneKind::Hand);
    "disturb:exile_ok".to_owned()
}

fn tz06_vanishing_zero_stays_and_vanishing_last_counter_sacrifices() -> String {
    let mut v0 = VanishingState::new(0);
    assert_eq!(v0.tick_upkeep(), UpkeepSurvival::Stayed);
    assert!(v0.on_battlefield);

    let mut v2 = VanishingState::new(2);
    assert_eq!(v2.tick_upkeep(), UpkeepSurvival::Stayed);
    assert_eq!(v2.time_counters, 1);
    assert_eq!(v2.tick_upkeep(), UpkeepSurvival::Sacrificed);
    assert!(!v2.on_battlefield);
    "vanishing:ok".to_owned()
}

fn tz07_fading_sacrifices_one_upkeep_after_last_counter_removed() -> String {
    let mut f = FadingState::new(1);
    assert_eq!(f.tick_upkeep(), UpkeepSurvival::Stayed);
    assert_eq!(f.fade_counters, 0);
    assert!(f.on_battlefield);
    assert_eq!(f.tick_upkeep(), UpkeepSurvival::Sacrificed);
    assert!(!f.on_battlefield);
    "fading:ok".to_owned()
}

fn tz08_echo_pays_once_or_sacrifices() -> String {
    let mut paid = EchoState::entered();
    assert_eq!(paid.resolve_upkeep(true), UpkeepSurvival::Stayed);
    assert_eq!(paid.resolve_upkeep(false), UpkeepSurvival::Stayed);

    let mut unpaid = EchoState::entered();
    assert_eq!(unpaid.resolve_upkeep(false), UpkeepSurvival::Sacrificed);
    assert!(!unpaid.on_battlefield);
    "echo:ok".to_owned()
}

fn tz09_transmute_enforces_sorcery_speed_exact_mv_and_mana() -> String {
    let cost = ManaCost {
        symbols: vec![
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(Color::Blue),
            ManaSymbol::Colored(Color::Blue),
        ],
    };
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colored(Color::Blue), 3);
    assert_eq!(
        activate_transmute(ObjectId(1), 2, ObjectId(2), 2, &cost, false, &mut pool).unwrap_err(),
        AlternateHandError::TransmuteRequiresSorcerySpeed
    );
    assert_eq!(
        activate_transmute(ObjectId(1), 2, ObjectId(2), 3, &cost, true, &mut pool).unwrap_err(),
        AlternateHandError::TransmuteManaValueMismatch {
            expected_mv: 2,
            found_mv: 3
        }
    );
    let ok = activate_transmute(ObjectId(1), 2, ObjectId(2), 2, &cost, true, &mut pool).unwrap();
    assert_eq!(ok.mana_value, 2);
    assert_eq!(pool.total(), 0);
    "transmute:ok".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 2: Undying / Persist, Unearth / Encore, Vigilance / Ward
// ---------------------------------------------------------------------------

fn tz10_undying_returns_without_plus_counter_and_stays_dead_with_it() -> String {
    let comps = mk_comps(&[(1, false), (2, false)]);
    let r1 = resolve_mutate_ltb_cr727_3c(&comps, MutateLtbEffectKind::Undying, mk_ctx(0, 0, false));
    assert_eq!(r1.destination, ZoneKind::Battlefield);
    assert_eq!(r1.added_plus_one_counters, 1);
    assert_eq!(r1.separate_component_count, 2);

    let single = mk_comps(&[(1, false)]);
    let r2 =
        resolve_mutate_ltb_cr727_3c(&single, MutateLtbEffectKind::Undying, mk_ctx(1, 0, false));
    assert_eq!(r2.destination, ZoneKind::Graveyard);
    assert_eq!(r2.added_plus_one_counters, 0);
    "undying:ok".to_owned()
}

fn tz11_persist_returns_without_minus_counter_and_stays_dead_with_it() -> String {
    let single = mk_comps(&[(1, false)]);
    let r1 =
        resolve_mutate_ltb_cr727_3c(&single, MutateLtbEffectKind::Persist, mk_ctx(0, 0, false));
    assert_eq!(r1.destination, ZoneKind::Battlefield);
    assert_eq!(r1.added_minus_one_counters, 1);

    let r2 =
        resolve_mutate_ltb_cr727_3c(&single, MutateLtbEffectKind::Persist, mk_ctx(0, 1, false));
    assert_eq!(r2.destination, ZoneKind::Graveyard);
    assert_eq!(r2.added_minus_one_counters, 0);
    "persist:ok".to_owned()
}

fn tz12_undying_and_persist_ignore_tokens_on_return() -> String {
    let mixed = mk_comps(&[(1, true), (2, false)]);
    let r_u =
        resolve_mutate_ltb_cr727_3c(&mixed, MutateLtbEffectKind::Undying, mk_ctx(0, 0, false));
    assert_eq!(r_u.components_moved, vec![ObjectId(2)]);
    let r_p =
        resolve_mutate_ltb_cr727_3c(&mixed, MutateLtbEffectKind::Persist, mk_ctx(0, 0, false));
    assert_eq!(r_p.components_moved, vec![ObjectId(2)]);
    "ltb_nontoken:ok".to_owned()
}

fn tz13_unearth_and_encore_grant_haste() -> String {
    let u = GraveyardBlitzState::new(ObjectId(5), GraveyardBlitzKind::Unearth, PlayerId(1));
    assert!(u.has_haste);
    let e = GraveyardBlitzState::new(ObjectId(6), GraveyardBlitzKind::Encore, PlayerId(1));
    assert!(e.has_haste);
    assert_eq!(u.kind, GraveyardBlitzKind::Unearth);
    assert_eq!(e.kind, GraveyardBlitzKind::Encore);
    "unearth_encore:ok".to_owned()
}

fn tz14_ward_counters_unless_paid_and_respects_uncounterable() -> String {
    assert_eq!(resolve_ward(false, false), WardOutcome::CounteredUnpaid);
    assert_eq!(resolve_ward(true, false), WardOutcome::ResolvedPaid);
    assert_eq!(
        resolve_ward(false, true),
        WardOutcome::BypassedUncounterable
    );
    "ward:ok".to_owned()
}

fn tz15_vigilance_and_lifelink_apply_on_wither_strike() -> String {
    let w = mk_attacker(
        4,
        DamageSourceKind::Wither,
        &[KeywordAbility::Lifelink, KeywordAbility::Vigilance],
    );
    let blockers = [mk_blocker(3, 0, false)];
    let res = resolve_wave_g_strike(&w, &blockers, false);
    assert_eq!(res.blocker_minus_counters, vec![4]);
    assert_eq!(res.controller_life_gain, 4);
    assert!(res.blockers_destroyed[0]);
    "wither_lifelink:4".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 3: Wither / Infect / Deathtouch / Indestructible & Toxic / Poison
// ---------------------------------------------------------------------------

fn tz16_wither_deathtouch_kills_non_indestructible_high_toughness_blocker() -> String {
    // CR 704.5h regression: 1/1 Wither+Deathtouch deals 1 (-1/-1) damage to a 0/4;
    // toughness drops to 3 (> 0), but nonzero Deathtouch damage still destroys it!
    let atk = mk_attacker(1, DamageSourceKind::Wither, &[KeywordAbility::Deathtouch]);
    let blockers = [mk_blocker(4, 0, false)];
    let res = resolve_wave_g_strike(&atk, &blockers, false);
    assert_eq!(res.blocker_minus_counters, vec![1]);
    assert_eq!(res.blockers_destroyed, vec![true]);
    "wither_dt:killed".to_owned()
}

fn tz17_infect_deathtouch_kills_non_indestructible_but_spares_indestructible() -> String {
    let atk = mk_attacker(2, DamageSourceKind::Infect, &[KeywordAbility::Deathtouch]);
    let b_normal = [mk_blocker(5, 0, false)];
    let res_n = resolve_wave_g_strike(&atk, &b_normal, false);
    assert_eq!(res_n.blocker_minus_counters, vec![2]);
    assert_eq!(res_n.blockers_destroyed, vec![true]);

    let b_ind = [mk_blocker(5, 0, true)];
    let res_i = resolve_wave_g_strike(&atk, &b_ind, false);
    assert_eq!(res_i.blocker_minus_counters, vec![2]);
    assert_eq!(res_i.blockers_destroyed, vec![false]);
    "infect_dt:ind_ok".to_owned()
}

fn tz18_wither_zero_toughness_kills_indestructible_creature() -> String {
    // CR 704.5f: Wither/Infect reducing toughness to <= 0 kills even Indestructible!
    let atk = mk_attacker(3, DamageSourceKind::Wither, &[]);
    let blockers = [mk_blocker(3, 0, true)];
    let res = resolve_wave_g_strike(&atk, &blockers, false);
    assert_eq!(res.blocker_minus_counters, vec![3]);
    assert_eq!(res.blockers_destroyed, vec![true]);
    "wither_zero:ind_dead".to_owned()
}

fn tz19_infect_deathtouch_trample_assigns_one_and_poisons_player() -> String {
    let atk = mk_attacker(
        5,
        DamageSourceKind::Infect,
        &[KeywordAbility::Deathtouch, KeywordAbility::Trample],
    );
    let blockers = [mk_blocker(6, 0, false)];
    let res = resolve_wave_g_strike(&atk, &blockers, false);
    assert_eq!(res.blocker_minus_counters, vec![1]);
    assert_eq!(res.blockers_destroyed, vec![true]);
    assert_eq!(res.player_damage, 0);
    assert_eq!(res.poison_counters, 4);
    "infect_dt_trample:p4".to_owned()
}

fn tz20_infect_zero_damage_does_not_trigger_deathtouch() -> String {
    let atk = mk_attacker(0, DamageSourceKind::Infect, &[KeywordAbility::Deathtouch]);
    let blockers = [mk_blocker(2, 0, false)];
    let res = resolve_wave_g_strike(&atk, &blockers, false);
    assert_eq!(res.blocker_minus_counters, vec![0]);
    assert_eq!(res.blockers_destroyed, vec![false]);
    "infect_zero:safe".to_owned()
}

fn tz21_toxic_stacks_additively_independent_of_power() -> String {
    let mut ledger = PlayerCounterLedger::default();
    assert_eq!(apply_toxic_combat_damage(&mut ledger, &[1, 2, 3]), 6);
    assert_eq!(ledger.poison, 6);
    assert_eq!(apply_toxic_combat_damage(&mut ledger, &[]), 0);
    assert_eq!(ledger.poison, 6);
    "toxic:6".to_owned()
}

fn tz22_proliferate_subset_increments_only_chosen_and_deduplicates() -> String {
    let mut players = BTreeMap::new();
    let _ = players.insert(
        PlayerId(1),
        PlayerCounterLedger {
            poison: 2,
            energy: 1,
            ..PlayerCounterLedger::default()
        },
    );
    let _ = players.insert(
        PlayerId(2),
        PlayerCounterLedger {
            poison: 5,
            ..PlayerCounterLedger::default()
        },
    );
    let mut perms = BTreeMap::new();
    let _ = perms.insert(
        ObjectId(10),
        PermanentCounterLedger {
            oil: 1,
            ..PermanentCounterLedger::new(false)
        },
    );
    let out = proliferate_subset(
        &mut players,
        &[PlayerId(1), PlayerId(1)],
        &mut perms,
        &[ObjectId(10), ObjectId(10)],
    );
    assert_eq!(out.player_counters_added, 2);
    assert_eq!(out.permanent_counters_added, 1);
    assert_eq!(players[&PlayerId(1)].poison, 3);
    assert_eq!(players[&PlayerId(1)].energy, 2);
    assert_eq!(players[&PlayerId(2)].poison, 5);
    assert_eq!(perms[&ObjectId(10)].oil, 2);
    "prolif:subset_ok".to_owned()
}

fn tz23_normal_deathtouch_preserves_marked_damage_on_indestructible() -> String {
    let normal = mk_attacker(5, DamageSourceKind::Normal, &[KeywordAbility::Deathtouch]);
    let blockers = [mk_blocker(3, 0, true)];
    let res = resolve_wave_g_strike(&normal, &blockers, false);
    // Without Trample, all 5 damage is assigned to the lone blocker (CR 510.1c).
    assert_eq!(res.blocker_marked_damage, vec![5]);
    assert_eq!(res.blocker_minus_counters, vec![0]);
    assert_eq!(res.blockers_destroyed, vec![false]);
    "normal_dt:ind_safe".to_owned()
}

// ---------------------------------------------------------------------------
// Cluster 4: Multiplayer Politics, Monarch, Initiative, Venture, Goad
// ---------------------------------------------------------------------------

fn tz24_monarch_steal_on_combat_damage_and_end_step_draw() -> String {
    let mut pol = MultiplayerPoliticsState::new();
    let alive = [PlayerId(1), PlayerId(2), PlayerId(3)];
    pol.monarch.become_monarch(PlayerId(1));
    assert_eq!(pol.end_step_monarch_draw(PlayerId(1)), 1);
    assert_eq!(pol.end_step_monarch_draw(PlayerId(2)), 0);

    let steal = pol.on_combat_damage_to_player(PlayerId(2), PlayerId(1), &alive);
    assert!(steal.monarch_transferred);
    assert_eq!(steal.new_monarch, Some(PlayerId(2)));
    assert_eq!(pol.end_step_monarch_draw(PlayerId(2)), 1);
    assert_eq!(pol.end_step_monarch_draw(PlayerId(1)), 0);
    "monarch:steal_ok".to_owned()
}

fn tz25_monarch_combat_damage_ignores_eliminated_attacker_or_defender() -> String {
    let mut pol = MultiplayerPoliticsState::new();
    let alive = [PlayerId(1), PlayerId(3)];
    pol.monarch.become_monarch(PlayerId(1));
    let ignored = pol.on_combat_damage_to_player(PlayerId(2), PlayerId(1), &alive);
    assert!(!ignored.monarch_transferred);
    assert_eq!(ignored.new_monarch, Some(PlayerId(1)));
    "monarch:dead_ignored".to_owned()
}

fn tz26_initiative_steal_enters_first_undercity_room() -> String {
    let mut pol = MultiplayerPoliticsState::new();
    let alive = [PlayerId(1), PlayerId(2)];
    let _ = pol.initiative.take_initiative(PlayerId(1));
    let steal = pol.on_combat_damage_to_player(PlayerId(2), PlayerId(1), &alive);
    assert!(steal.initiative_room_entered.is_some());
    assert_eq!(steal.new_initiative_holder, Some(PlayerId(2)));
    "initiative:steal_ok".to_owned()
}

fn tz27_player_left_reassigns_monarch_initiative_and_clears_goad() -> String {
    let mut pol = MultiplayerPoliticsState::new();
    let order = [PlayerId(1), PlayerId(2), PlayerId(3)];
    pol.monarch.become_monarch(PlayerId(1));
    let _ = pol.initiative.take_initiative(PlayerId(1));
    pol.goad.goad_creature(ObjectId(55), PlayerId(1));

    let out = pol.on_player_left_game(PlayerId(1), PlayerId(2), &order);
    assert_eq!(out.new_monarch, Some(PlayerId(2)));
    assert_eq!(out.new_initiative_holder, Some(PlayerId(2)));
    assert!(out.goads_cleared);
    assert!(!pol.goad.is_goaded(ObjectId(55)));
    "leave:handoff_ok".to_owned()
}

fn tz28_player_left_when_active_falls_back_to_next_in_turn_order() -> String {
    let mut pol = MultiplayerPoliticsState::new();
    let order = [PlayerId(1), PlayerId(2), PlayerId(3)];
    pol.monarch.become_monarch(PlayerId(2));
    let out = pol.on_player_left_game(PlayerId(2), PlayerId(2), &order);
    assert_eq!(out.new_monarch, Some(PlayerId(3)));
    "leave:next_seat".to_owned()
}

fn tz29_goad_forces_non_goader_in_multiplayer_and_falls_back_in_1v1() -> String {
    let mut pol = MultiplayerPoliticsState::new();
    pol.goad.goad_creature(ObjectId(40), PlayerId(2));

    let mp = pol.evaluate_goad_attack(ObjectId(40), &[PlayerId(2), PlayerId(3)]);
    assert!(mp.must_attack);
    assert!(mp.forced_non_goader);
    assert!(!mp.fallback_to_goader);
    assert_eq!(mp.legal_defenders, vec![PlayerId(3)]);

    let duel = pol.evaluate_goad_attack(ObjectId(40), &[PlayerId(2)]);
    assert!(duel.must_attack);
    assert!(!duel.forced_non_goader);
    assert!(duel.fallback_to_goader);
    assert_eq!(duel.legal_defenders, vec![PlayerId(2)]);
    "goad:mp_1v1_ok".to_owned()
}

fn tz30_venture_lost_mine_full_completion_increments_counter() -> String {
    let mut d = DungeonProgressState::new();
    let r1 = d.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Left);
    assert_eq!(r1.room_entered, Some("Cave Entrance"));
    let r2 = d.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Left);
    assert_eq!(r2.room_entered, Some("Goblin Lair"));
    let r3 = d.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Left);
    assert_eq!(r3.room_entered, Some("Storeroom"));
    let r4 = d.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Left);
    assert_eq!(r4.room_entered, Some("Temple of Dumathoin"));
    let r5 = d.venture(ClassicDungeon::LostMineOfPhandelver, DungeonBranch::Left);
    assert!(r5.completed);
    assert_eq!(r5.completed_total, 1);
    assert!(d.active_dungeon.is_none());
    "venture:lmop_done".to_owned()
}

fn tz31_venture_tomb_of_annihilation_right_branch_shortcut() -> String {
    let mut d = DungeonProgressState::new();
    let r1 = d.venture(ClassicDungeon::TombOfAnnihilation, DungeonBranch::Right);
    assert_eq!(r1.room_entered, Some("Trapped Entry"));
    let r2 = d.venture(ClassicDungeon::TombOfAnnihilation, DungeonBranch::Right);
    assert_eq!(r2.room_entered, Some("Oubliette"));
    let r3 = d.venture(ClassicDungeon::TombOfAnnihilation, DungeonBranch::Right);
    assert_eq!(r3.room_entered, Some("Cradle of the Death God"));
    let r4 = d.venture(ClassicDungeon::TombOfAnnihilation, DungeonBranch::Right);
    assert!(r4.completed);
    assert_eq!(r4.completed_total, 1);
    "venture:toa_fast".to_owned()
}

fn tz32_trample_deathtouch_wither_multiblocker_combo() -> String {
    let atk = mk_attacker(
        4,
        DamageSourceKind::Wither,
        &[KeywordAbility::Deathtouch, KeywordAbility::Trample],
    );
    let blockers = [mk_blocker(5, 0, false), mk_blocker(5, 0, true)];
    let res = resolve_wave_g_strike(&atk, &blockers, false);
    assert_eq!(res.blocker_minus_counters, vec![1, 1]);
    assert_eq!(res.blockers_destroyed, vec![true, false]);
    assert_eq!(res.player_damage, 2);
    "combo:w_dt_tr".to_owned()
}

#[test]
fn wave_g199_2_mechanics_t_to_z_parity_digest() {
    let scenarios: &[(&str, ScenarioFn)] = &[
        ("tz01", tz01_trample_over_zero_marked_and_damaged_blockers),
        ("tz02", tz02_trample_without_keyword_stops_overflow),
        (
            "tz03",
            tz03_transform_preserves_identity_counters_tapped_and_front_mv,
        ),
        (
            "tz04",
            tz04_daybound_initializes_day_and_nightbound_initializes_night,
        ),
        ("tz05", tz05_disturb_requires_graveyard_and_exiles_on_ltb),
        (
            "tz06",
            tz06_vanishing_zero_stays_and_vanishing_last_counter_sacrifices,
        ),
        (
            "tz07",
            tz07_fading_sacrifices_one_upkeep_after_last_counter_removed,
        ),
        ("tz08", tz08_echo_pays_once_or_sacrifices),
        (
            "tz09",
            tz09_transmute_enforces_sorcery_speed_exact_mv_and_mana,
        ),
        (
            "tz10",
            tz10_undying_returns_without_plus_counter_and_stays_dead_with_it,
        ),
        (
            "tz11",
            tz11_persist_returns_without_minus_counter_and_stays_dead_with_it,
        ),
        ("tz12", tz12_undying_and_persist_ignore_tokens_on_return),
        ("tz13", tz13_unearth_and_encore_grant_haste),
        (
            "tz14",
            tz14_ward_counters_unless_paid_and_respects_uncounterable,
        ),
        ("tz15", tz15_vigilance_and_lifelink_apply_on_wither_strike),
        (
            "tz16",
            tz16_wither_deathtouch_kills_non_indestructible_high_toughness_blocker,
        ),
        (
            "tz17",
            tz17_infect_deathtouch_kills_non_indestructible_but_spares_indestructible,
        ),
        (
            "tz18",
            tz18_wither_zero_toughness_kills_indestructible_creature,
        ),
        (
            "tz19",
            tz19_infect_deathtouch_trample_assigns_one_and_poisons_player,
        ),
        ("tz20", tz20_infect_zero_damage_does_not_trigger_deathtouch),
        ("tz21", tz21_toxic_stacks_additively_independent_of_power),
        (
            "tz22",
            tz22_proliferate_subset_increments_only_chosen_and_deduplicates,
        ),
        (
            "tz23",
            tz23_normal_deathtouch_preserves_marked_damage_on_indestructible,
        ),
        (
            "tz24",
            tz24_monarch_steal_on_combat_damage_and_end_step_draw,
        ),
        (
            "tz25",
            tz25_monarch_combat_damage_ignores_eliminated_attacker_or_defender,
        ),
        ("tz26", tz26_initiative_steal_enters_first_undercity_room),
        (
            "tz27",
            tz27_player_left_reassigns_monarch_initiative_and_clears_goad,
        ),
        (
            "tz28",
            tz28_player_left_when_active_falls_back_to_next_in_turn_order,
        ),
        (
            "tz29",
            tz29_goad_forces_non_goader_in_multiplayer_and_falls_back_in_1v1,
        ),
        (
            "tz30",
            tz30_venture_lost_mine_full_completion_increments_counter,
        ),
        (
            "tz31",
            tz31_venture_tomb_of_annihilation_right_branch_shortcut,
        ),
        ("tz32", tz32_trample_deathtouch_wither_multiblocker_combo),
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
    assert_eq!(scenarios.len(), 32);
}
