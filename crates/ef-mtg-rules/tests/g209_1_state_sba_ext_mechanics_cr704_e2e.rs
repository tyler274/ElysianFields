#![forbid(unsafe_code)]
//! Wave G209.1: Clean-room Comprehensive Rules audit suite covering CR 704
//! State-Based Actions (704.5a/b/c/d/f/g/h/j/m/n/q, 704.6c, 903.10a),
//! CR 800.4a elimination cleanup, CR 608.2h LKI, CR 728 rollback checkpoints,
//! and extended mechanics (`extended_mechanics.rs`: CR 310 Battles,
//! CR 702.152 Blitz, CR 702.126 exiled-card counters, CR 701.15 Blink).

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::g173_triggers_copies_casting_sba::{
    CreatureSbaVerdict, assign_trample_deathtouch_damage, evaluate_creature_sba,
};
use ef_mtg_rules::mana::{Color, ManaCost, ManaError, ManaSpendFilter, ManaSymbol, ManaUnit};
use ef_mtg_rules::planeswalker::BattleError;
use ef_mtg_rules::stack::{StackItem, StackItemKind};
use ef_mtg_rules::state::{
    AbilitySnapshot, CounterMutationError, LkiRegistry, MAX_LKI_ENTRIES,
    RollbackError as StateRollbackError, RollbackJournal,
};
use ef_mtg_rules::zones::{
    AttachmentError, AttachmentKind, AttachmentUnattachReason, ZoneContents, ZoneKind,
};
use ef_mtg_rules::{
    BattleCardState, CardDefId, CounterKind, DestroyReason, ExiledCounterMap, FormatRules,
    GameState, LegendEntry, LibraryDrawState, LossReason, ObjectId, PermanentState, PlayerId,
    PlayerStatus, SbaAction, TapState, TokenCeaseSba, ZoneId,
};

fn make_perm(
    id: u64,
    owner: u32,
    controller: u32,
    power: i32,
    toughness: i32,
    is_creature: bool,
) -> PermanentState {
    PermanentState {
        object_id: ObjectId(id),
        card_def_id: CardDefId::new(format!("card_{id}")),
        controller: PlayerId(controller),
        owner: PlayerId(owner),
        tapped_state: TapState::Untapped,
        counters: BTreeMap::new(),
        power,
        toughness,
        marked_damage: 0,
        is_creature,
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

fn s01_format_starting_life_and_commander_flags() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let cmdr = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("cmdr");
    let std_g = GameState::new_game(FormatRules::Standard, vec![p1, p2]).expect("std");
    let duel = GameState::new_game(FormatRules::HsrStoryDuel, vec![p1, p2]).expect("duel");
    assert_eq!(cmdr.players[&p1].life, 40);
    assert_eq!(std_g.players[&p1].life, 20);
    assert_eq!(duel.players[&p1].life, 40);
    assert!(FormatRules::Commander.uses_commander_rules());
    assert!(FormatRules::HsrStoryDuel.uses_commander_rules());
    assert!(!FormatRules::Standard.uses_commander_rules());
    "s01:life_40_20_40".to_owned()
}

fn s02_cr704_5a_zero_and_negative_life_vs_one_life() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let mut gs = GameState::new_game(FormatRules::Standard, vec![p1, p2, p3]).expect("init");
    gs.players.get_mut(&p1).expect("p1").life = 1;
    gs.players.get_mut(&p2).expect("p2").life = 0;
    gs.players.get_mut(&p3).expect("p3").life = -7;
    let sbas = gs.check_state_based_actions();
    assert_eq!(
        sbas,
        vec![
            SbaAction::PlayerLoses {
                player: p2,
                reason: LossReason::ZeroOrLessLife,
            },
            SbaAction::PlayerLoses {
                player: p3,
                reason: LossReason::ZeroOrLessLife,
            },
        ]
    );
    "s02:cr704_5a:p2_p3".to_owned()
}

fn s03_cr704_5b_empty_library_draw_loss() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut gs = GameState::new_game(FormatRules::Standard, vec![p1, p2]).expect("init");
    assert!(gs.check_state_based_actions().is_empty());
    gs.players.get_mut(&p2).expect("p2").library_draw_state = LibraryDrawState::DrewFromEmpty;
    assert_eq!(
        gs.check_state_based_actions(),
        vec![SbaAction::PlayerLoses {
            player: p2,
            reason: LossReason::EmptyLibraryDraw,
        }]
    );
    "s03:cr704_5b:p2".to_owned()
}

fn s04_cr704_5c_poison_threshold_nine_ten_fifteen() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let mut gs = GameState::new_game(FormatRules::Commander, vec![p1, p2, p3]).expect("init");
    gs.players.get_mut(&p1).expect("p1").poison_counters = 9;
    gs.players.get_mut(&p2).expect("p2").poison_counters = 10;
    gs.players.get_mut(&p3).expect("p3").poison_counters = 15;
    assert_eq!(
        gs.check_state_based_actions(),
        vec![
            SbaAction::PlayerLoses {
                player: p2,
                reason: LossReason::LethalPoison,
            },
            SbaAction::PlayerLoses {
                player: p3,
                reason: LossReason::LethalPoison,
            },
        ]
    );
    "s04:cr704_5c:9ok_10_15".to_owned()
}

fn s05_cr903_10a_commander_damage_per_commander_and_format_gate() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let c1 = ObjectId(70);
    let c2 = ObjectId(71);
    let mut cmdr = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("init");
    let _ = cmdr
        .commander_tracker
        .record_commander_combat_damage(p1, c1, 20);
    let _ = cmdr
        .commander_tracker
        .record_commander_combat_damage(p1, c2, 19);
    assert!(cmdr.check_state_based_actions().is_empty());

    let _ = cmdr
        .commander_tracker
        .record_commander_combat_damage(p1, c2, 2);
    assert_eq!(
        cmdr.check_state_based_actions(),
        vec![SbaAction::PlayerLoses {
            player: p1,
            reason: LossReason::LethalCommanderDamage(c2),
        }]
    );

    // Standard format must ignore 21+ commander damage.
    let mut std_g = GameState::new_game(FormatRules::Standard, vec![p1, p2]).expect("init");
    let _ = std_g
        .commander_tracker
        .record_commander_combat_damage(p1, c1, 25);
    assert!(std_g.check_state_based_actions().is_empty());
    assert!(std_g.check_all_player_loss_sbas().is_empty());
    "s05:cr903_10a:cmdr_only".to_owned()
}

fn s06_cr704_5_already_lost_player_skipped_on_recheck() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut gs = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("init");
    let p1_state = gs.players.get_mut(&p1).expect("p1");
    p1_state.life = 0;
    p1_state.poison_counters = 12;
    p1_state.library_draw_state = LibraryDrawState::DrewFromEmpty;
    p1_state.status = PlayerStatus::Lost(LossReason::Conceded);
    assert!(gs.check_state_based_actions().is_empty());
    assert!(gs.check_all_player_loss_sbas().is_empty());
    "s06:already_lost_skip".to_owned()
}

fn s07_cr704_5_simultaneous_loss_preserves_first_reason_on_apply() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let c1 = ObjectId(80);
    let mut gs = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("init");
    let p1_state = gs.players.get_mut(&p1).expect("p1");
    p1_state.life = -2;
    p1_state.library_draw_state = LibraryDrawState::DrewFromEmpty;
    p1_state.poison_counters = 10;
    let _ = gs
        .commander_tracker
        .record_commander_combat_damage(p1, c1, 21);

    let all = gs.check_all_player_loss_sbas();
    assert_eq!(all.len(), 4);
    gs.apply_sba(&all);
    // First recorded loss reason must NOT be overwritten by later simultaneous actions.
    assert_eq!(
        gs.players[&p1].status,
        PlayerStatus::Lost(LossReason::ZeroOrLessLife)
    );
    assert!(gs.turn_order.is_eliminated(p1));
    "s07:first_loss_preserved".to_owned()
}

fn s08_cr704_5d_tokens_evaporate_including_duplicates_and_command_stack() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut gs = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("init");

    let mut bf = ZoneContents::new(ZoneId(1), ZoneKind::Battlefield, None);
    let mut stack = ZoneContents::new(ZoneId(2), ZoneKind::Stack, None);
    let mut cmd = ZoneContents::new(ZoneId(3), ZoneKind::Command, None);
    let mut gy = ZoneContents::new(ZoneId(4), ZoneKind::Graveyard, Some(p1));

    let t_bf = ObjectId(10);
    let t_stack = ObjectId(11);
    let t_cmd = ObjectId(12);
    let t_dup = ObjectId(13);
    let nontok = ObjectId(14);
    bf.push_top(t_bf);
    stack.push_top(t_stack);
    cmd.push_top(t_cmd);
    gy.push_top(t_dup);
    gy.push_top(nontok);
    gy.push_top(t_dup);

    let _ = gs.zones.insert(ZoneId(1), bf);
    let _ = gs.zones.insert(ZoneId(2), stack);
    let _ = gs.zones.insert(ZoneId(3), cmd);
    let _ = gs.zones.insert(ZoneId(4), gy);

    let tokens = BTreeSet::from([t_bf, t_stack, t_cmd, t_dup]);
    let mut sbas = gs.check_token_cease_to_exist_sbas(&tokens);
    assert_eq!(sbas.len(), 4);
    sbas.push(TokenCeaseSba {
        object_id: t_bf,
        zone_id: ZoneId(1),
        zone_kind: ZoneKind::Battlefield,
    });
    gs.apply_token_cease_to_exist_sbas(&sbas);

    assert!(gs.zones[&ZoneId(1)].contains(t_bf));
    assert!(gs.zones[&ZoneId(2)].is_empty());
    assert!(gs.zones[&ZoneId(3)].is_empty());
    assert_eq!(gs.zones[&ZoneId(4)].objects(), &[nontok]);
    "s08:cr704_5d:dup_stack_cmd".to_owned()
}

fn s09_cr704_5f_zero_and_negative_toughness_and_noncreature_skip() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut gs = GameState::new_game(FormatRules::Standard, vec![p1, p2]).expect("init");
    let mut c_zero = make_perm(1, 1, 1, 2, 2, true);
    let _ = c_zero.counters.insert(CounterKind::MinusOneMinusOne, 2);
    let mut c_neg = make_perm(2, 1, 1, 2, 2, true);
    let _ = c_neg
        .counters
        .insert(CounterKind::MinusOneMinusOne, u32::MAX);
    let non_creature = make_perm(3, 1, 1, 0, 0, false);

    let _ = gs.permanents.insert(ObjectId(1), c_zero);
    let _ = gs.permanents.insert(ObjectId(2), c_neg);
    let _ = gs.permanents.insert(ObjectId(3), non_creature);

    assert_eq!(
        gs.check_state_based_actions(),
        vec![
            SbaAction::DestroyPermanent {
                object_id: ObjectId(1),
                reason: DestroyReason::ZeroOrLessToughness,
            },
            SbaAction::DestroyPermanent {
                object_id: ObjectId(2),
                reason: DestroyReason::ZeroOrLessToughness,
            },
        ]
    );
    "s09:cr704_5f:zero_neg_skip".to_owned()
}

fn s10_cr704_5g_lethal_damage_boundaries_and_overflow_safety() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut gs = GameState::new_game(FormatRules::Standard, vec![p1, p2]).expect("init");

    let mut c_survives = make_perm(1, 1, 1, 2, 2, true);
    let _ = c_survives.counters.insert(CounterKind::PlusOnePlusOne, 2);
    let _ = c_survives.counters.insert(CounterKind::MinusOneMinusOne, 1);
    c_survives.marked_damage = 2; // effective toughness is 3

    let mut c_lethal = make_perm(2, 1, 1, 2, 2, true);
    let _ = c_lethal.counters.insert(CounterKind::PlusOnePlusOne, 1);
    let _ = c_lethal.counters.insert(CounterKind::MinusOneMinusOne, 1);
    c_lethal.marked_damage = 2; // effective toughness is 2

    let mut c_huge = make_perm(3, 1, 1, 1, i32::MAX, true);
    c_huge.marked_damage = u32::MAX;

    let mut non_creature = make_perm(4, 1, 1, 1, 1, false);
    non_creature.marked_damage = 99;

    for p in [c_survives, c_lethal, c_huge, non_creature] {
        let _ = gs.permanents.insert(p.object_id, p);
    }

    assert_eq!(
        gs.check_state_based_actions(),
        vec![
            SbaAction::DestroyPermanent {
                object_id: ObjectId(2),
                reason: DestroyReason::LethalDamage,
            },
            SbaAction::DestroyPermanent {
                object_id: ObjectId(3),
                reason: DestroyReason::LethalDamage,
            },
        ]
    );
    "s10:cr704_5g:bounds".to_owned()
}

fn s11_cr704_5h_deathtouch_indestructible_and_trample_split() -> String {
    assert_eq!(
        evaluate_creature_sba(5, 1, false, true),
        CreatureSbaVerdict::DestroyedByDamage
    );
    assert_eq!(
        evaluate_creature_sba(5, 0, false, true),
        CreatureSbaVerdict::Survives
    );
    assert_eq!(
        evaluate_creature_sba(5, 1, true, true),
        CreatureSbaVerdict::Survives
    );
    assert_eq!(
        evaluate_creature_sba(5, 10, true, false),
        CreatureSbaVerdict::Survives
    );
    // CR 704.5f: zero toughness overrides indestructible.
    assert_eq!(
        evaluate_creature_sba(0, 0, true, false),
        CreatureSbaVerdict::ZeroToughnessGraveyard
    );
    assert_eq!(assign_trample_deathtouch_damage(5, 6, true, true), (1, 4));
    assert_eq!(assign_trample_deathtouch_damage(5, 3, false, true), (3, 2));
    assert_eq!(assign_trample_deathtouch_damage(5, 3, true, false), (5, 0));
    "s11:cr704_5h:dt_ind_trample".to_owned()
}

fn s12_cr704_5j_legend_rule_three_way_and_stale_controller() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let mut gs = GameState::new_game(FormatRules::Commander, vec![p1, p2, p3]).expect("init");
    let mut bf = ZoneContents::new(ZoneId(1), ZoneKind::Battlefield, None);
    let _ = gs.zones.insert(
        ZoneId(11),
        ZoneContents::new(ZoneId(11), ZoneKind::Graveyard, Some(p1)),
    );
    let _ = gs.zones.insert(
        ZoneId(12),
        ZoneContents::new(ZoneId(12), ZoneKind::Graveyard, Some(p2)),
    );
    let _ = gs.zones.insert(
        ZoneId(13),
        ZoneContents::new(ZoneId(13), ZoneKind::Graveyard, Some(p3)),
    );

    for (id, owner) in [(10, 1), (20, 2), (30, 3)] {
        let _ = gs
            .permanents
            .insert(ObjectId(id), make_perm(id, owner, 1, 3, 3, true));
        bf.push_top(ObjectId(id));
    }
    let _ = gs.zones.insert(ZoneId(1), bf);

    let entries = vec![
        LegendEntry {
            object_id: ObjectId(10),
            controller: p1,
            name: "Legend Alpha".to_owned(),
            is_legendary: true,
        },
        LegendEntry {
            object_id: ObjectId(20),
            controller: p2, // stale controller; authoritative is p1
            name: "Legend Alpha".to_owned(),
            is_legendary: true,
        },
        LegendEntry {
            object_id: ObjectId(30),
            controller: p3, // stale controller; authoritative is p1
            name: "Legend Alpha".to_owned(),
            is_legendary: true,
        },
        LegendEntry {
            object_id: ObjectId(10), // duplicate entry
            controller: p1,
            name: "Legend Alpha".to_owned(),
            is_legendary: true,
        },
    ];
    let conflicts = gs.check_legend_rule_sbas(&entries);
    assert_eq!(conflicts.len(), 1);
    assert_eq!(
        conflicts[0].permanents,
        vec![ObjectId(10), ObjectId(20), ObjectId(30)]
    );
    assert_eq!(gs.apply_legend_rule_sba(&conflicts[0], ObjectId(999)), None);
    let moved = gs
        .apply_legend_rule_sba(&conflicts[0], ObjectId(20))
        .expect("keep 20");
    assert_eq!(moved, vec![ObjectId(10), ObjectId(30)]);
    assert!(gs.zones[&ZoneId(11)].contains(ObjectId(10)));
    assert!(gs.zones[&ZoneId(12)].is_empty());
    assert!(gs.zones[&ZoneId(13)].contains(ObjectId(30)));
    "s12:cr704_5j:3way".to_owned()
}

fn s13_cr704_5j_cleanup_attacking_and_blitzed_markers() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut gs = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("init");
    let _ = gs
        .permanents
        .insert(ObjectId(1), make_perm(1, 1, 1, 2, 2, true));
    let _ = gs
        .permanents
        .insert(ObjectId(2), make_perm(2, 1, 1, 2, 2, true));
    gs.mark_attacking(ObjectId(2));
    gs.mark_blitzed(ObjectId(2), p1);

    let entries = vec![
        LegendEntry {
            object_id: ObjectId(1),
            controller: p1,
            name: "Legend Beta".to_owned(),
            is_legendary: true,
        },
        LegendEntry {
            object_id: ObjectId(2),
            controller: p1,
            name: "Legend Beta".to_owned(),
            is_legendary: true,
        },
    ];
    let conflicts = gs.check_legend_rule_sbas(&entries);
    let moved = gs.apply_legend_rule_sba(&conflicts[0], ObjectId(1));
    assert_eq!(moved, Some(vec![ObjectId(2)]));
    assert!(!gs.is_attacking(ObjectId(2)));
    assert!(!gs.is_blitzed(ObjectId(2)));
    "s13:cr704_5j:markers".to_owned()
}

fn s14_cr704_5m_aura_illegal_attachments_matrix() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut gs = GameState::new_game(FormatRules::Standard, vec![p1, p2]).expect("init");
    let a_miss_host = ObjectId(1);
    let a_prot = ObjectId(2);
    let a_phased = ObjectId(3);
    let a_miss_self = ObjectId(4);
    let h_ok = ObjectId(10);
    let h_gone = ObjectId(11);
    let h_phased = ObjectId(12);

    assert_eq!(
        gs.attachments
            .attach(a_miss_host, a_miss_host, AttachmentKind::Aura),
        Err(AttachmentError::SelfAttachment {
            object_id: a_miss_host,
        })
    );
    gs.attachments
        .attach(a_miss_host, h_gone, AttachmentKind::Aura)
        .expect("attach");
    gs.attachments
        .attach(a_prot, h_ok, AttachmentKind::Aura)
        .expect("attach");
    gs.attachments
        .attach(a_phased, h_phased, AttachmentKind::Aura)
        .expect("attach");
    gs.attachments
        .attach(a_miss_self, h_ok, AttachmentKind::Aura)
        .expect("attach");

    let present_att = BTreeSet::from([a_miss_host, a_prot, a_phased]);
    let valid_hosts = BTreeSet::from([h_ok, h_phased]);
    let creature_hosts = BTreeSet::from([h_ok, h_phased]);
    let phased_hosts = BTreeSet::from([h_phased]);
    let protected = BTreeSet::from([a_prot]);

    let sbas = gs.attachments.check_illegal_attachments(
        &present_att,
        &valid_hosts,
        &creature_hosts,
        &phased_hosts,
        &protected,
    );
    assert_eq!(sbas.len(), 4);
    let by_id: BTreeMap<_, _> = sbas.iter().map(|s| (s.attachment_id, s)).collect();
    assert_eq!(
        by_id[&a_miss_host].reason,
        AttachmentUnattachReason::MissingHost
    );
    assert!(by_id[&a_miss_host].move_aura_to_graveyard);
    assert_eq!(
        by_id[&a_prot].reason,
        AttachmentUnattachReason::HostHasProtection
    );
    assert!(by_id[&a_prot].move_aura_to_graveyard);
    assert_eq!(
        by_id[&a_phased].reason,
        AttachmentUnattachReason::HostPhasedOut
    );
    assert!(!by_id[&a_phased].move_aura_to_graveyard);
    assert_eq!(
        by_id[&a_miss_self].reason,
        AttachmentUnattachReason::MissingAttachment
    );
    assert!(!by_id[&a_miss_self].move_aura_to_graveyard);

    let to_gy = gs.attachments.apply_unattach_sbas(&sbas);
    assert_eq!(to_gy, vec![a_miss_host, a_prot]);
    assert!(gs.attachments.is_empty());
    "s14:cr704_5m:aura_matrix".to_owned()
}

fn s15_cr704_5n_equipment_detaches_without_graveyard() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut gs = GameState::new_game(FormatRules::Standard, vec![p1, p2]).expect("init");
    let e_non_cr = ObjectId(20);
    let e_prot = ObjectId(21);
    let e_gone_host = ObjectId(22);
    let h_artifact = ObjectId(30);
    let h_creature = ObjectId(31);
    let h_missing = ObjectId(32);

    gs.attachments
        .attach(e_non_cr, h_artifact, AttachmentKind::Equipment)
        .expect("attach");
    gs.attachments
        .attach(e_prot, h_creature, AttachmentKind::Equipment)
        .expect("attach");
    gs.attachments
        .attach(e_gone_host, h_missing, AttachmentKind::Equipment)
        .expect("attach");

    let sbas = gs.attachments.check_illegal_attachments(
        &BTreeSet::from([e_non_cr, e_prot, e_gone_host]),
        &BTreeSet::from([h_artifact, h_creature]),
        &BTreeSet::from([h_creature]),
        &BTreeSet::new(),
        &BTreeSet::from([e_prot]),
    );
    assert_eq!(sbas.len(), 3);
    assert!(sbas.iter().all(|s| !s.move_aura_to_graveyard));
    let by_id: BTreeMap<_, _> = sbas.iter().map(|s| (s.attachment_id, s.reason)).collect();
    assert_eq!(by_id[&e_non_cr], AttachmentUnattachReason::HostNotCreature);
    assert_eq!(by_id[&e_prot], AttachmentUnattachReason::HostHasProtection);
    assert_eq!(by_id[&e_gone_host], AttachmentUnattachReason::MissingHost);

    let to_gy = gs.attachments.apply_unattach_sbas(&sbas);
    assert!(to_gy.is_empty());
    assert!(gs.attachments.is_empty());
    "s15:cr704_5n:equip_stay".to_owned()
}

fn s16_cr704_5q_annihilation_equal_plus_minus_and_zero_pruning() -> String {
    let mut p_eq = make_perm(1, 1, 1, 2, 2, true);
    let _ = p_eq.counters.insert(CounterKind::PlusOnePlusOne, 4);
    let _ = p_eq.counters.insert(CounterKind::MinusOneMinusOne, 4);
    let out_eq = p_eq.annihilate_plus_minus_sba();
    assert_eq!(out_eq.annihilated_pairs, 4);
    assert_eq!(out_eq.remaining_plus_one, 0);
    assert_eq!(out_eq.remaining_minus_one, 0);
    assert!(p_eq.counters.is_empty());

    let mut p_plus = make_perm(2, 1, 1, 2, 2, true);
    let _ = p_plus.counters.insert(CounterKind::PlusOnePlusOne, 5);
    let _ = p_plus.counters.insert(CounterKind::MinusOneMinusOne, 2);
    let out_plus = p_plus.annihilate_plus_minus_sba();
    assert_eq!(out_plus.annihilated_pairs, 2);
    assert_eq!(p_plus.counter_count_of_kind(CounterKind::PlusOnePlusOne), 3);
    assert!(!p_plus.counters.contains_key(&CounterKind::MinusOneMinusOne));

    let mut p_minus = make_perm(3, 1, 1, 2, 2, true);
    let _ = p_minus.counters.insert(CounterKind::PlusOnePlusOne, 1);
    let _ = p_minus.counters.insert(CounterKind::MinusOneMinusOne, 6);
    let out_minus = p_minus.annihilate_plus_minus_sba();
    assert_eq!(out_minus.annihilated_pairs, 1);
    assert!(!p_minus.counters.contains_key(&CounterKind::PlusOnePlusOne));
    assert_eq!(
        p_minus.counter_count_of_kind(CounterKind::MinusOneMinusOne),
        5
    );
    "s16:cr704_5q:annihilate".to_owned()
}

fn s17_permanent_checked_counter_mutations_overflow_underflow() -> String {
    let mut perm = make_perm(1, 1, 1, 2, 2, true);
    assert_eq!(perm.add_counters_checked(CounterKind::Charge, 0), Ok(0));
    assert!(perm.counters.is_empty());
    assert_eq!(
        perm.add_counters_checked(CounterKind::Charge, u32::MAX),
        Ok(u32::MAX)
    );
    assert_eq!(
        perm.add_counters_checked(CounterKind::Charge, 1),
        Err(CounterMutationError::Overflow {
            kind: CounterKind::Charge,
            current: u32::MAX,
            delta: 1,
        })
    );
    assert_eq!(perm.counter_count_of_kind(CounterKind::Charge), u32::MAX);
    assert_eq!(
        perm.remove_counters_checked(CounterKind::Loyalty, 1),
        Err(CounterMutationError::Underflow {
            kind: CounterKind::Loyalty,
            current: 0,
            delta: 1,
        })
    );
    assert_eq!(
        perm.remove_counters_checked(CounterKind::Charge, u32::MAX),
        Ok(0)
    );
    assert!(perm.counters.is_empty());
    "s17:checked_counters".to_owned()
}

fn s18_destroy_sba_clears_markers_moves_to_owner_gy_preserves_attachments() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut gs = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("init");
    let mut bf = ZoneContents::new(ZoneId(1), ZoneKind::Battlefield, None);
    let gy1 = ZoneContents::new(ZoneId(11), ZoneKind::Graveyard, Some(p1));
    let _ = gs.zones.insert(ZoneId(11), gy1);

    let victim = ObjectId(40);
    let aura = ObjectId(41);
    let mut perm = make_perm(40, 1, 2, 2, 2, true); // owned by p1, controlled by p2
    perm.marked_damage = 2;
    bf.push_top(victim);
    bf.push_top(aura);
    let _ = gs.zones.insert(ZoneId(1), bf);
    let _ = gs.permanents.insert(victim, perm);
    let _ = gs.permanents.insert(aura, make_perm(41, 2, 2, 0, 0, false));
    gs.mark_attacking(victim);
    gs.mark_blitzed(victim, p2);
    gs.attachments
        .attach(aura, victim, AttachmentKind::Aura)
        .expect("attach");

    let sbas = gs.check_state_based_actions();
    gs.apply_sba(&sbas);

    assert!(!gs.permanents.contains_key(&victim));
    assert!(!gs.zones[&ZoneId(1)].contains(victim));
    assert!(gs.zones[&ZoneId(11)].contains(victim));
    assert!(!gs.is_attacking(victim));
    assert!(!gs.is_blitzed(victim));
    // Aura link stays intact so subsequent CR 704.5m detects MissingHost.
    assert!(gs.attachments.is_attached_to(aura, victim));
    "s18:destroy_cleanup".to_owned()
}

fn s19_cr800_4a_player_loss_cleans_owned_markers_stack_and_returns_stolen() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let mut gs = GameState::new_game(FormatRules::Commander, vec![p1, p2, p3]).expect("init");
    let mut bf = ZoneContents::new(ZoneId(1), ZoneKind::Battlefield, None);
    let mut stack_zone = ZoneContents::new(ZoneId(2), ZoneKind::Stack, None);

    let owned_atk = ObjectId(50);
    let owned_battle = ObjectId(51);
    let stolen_from_p2 = ObjectId(52);
    let spell_id = ObjectId(53);
    let p2_spell = ObjectId(54);

    let _ = gs
        .permanents
        .insert(owned_atk, make_perm(50, 1, 1, 2, 2, true));
    let _ = gs
        .permanents
        .insert(owned_battle, make_perm(51, 1, 1, 0, 0, false));
    let _ = gs
        .permanents
        .insert(stolen_from_p2, make_perm(52, 2, 1, 3, 3, true));
    for id in [owned_atk, owned_battle, stolen_from_p2] {
        bf.push_top(id);
    }
    stack_zone.push_top(spell_id);
    stack_zone.push_top(p2_spell);
    let _ = gs.zones.insert(ZoneId(1), bf);
    let _ = gs.zones.insert(ZoneId(2), stack_zone);

    gs.mark_attacking(owned_atk);
    gs.mark_blitzed(owned_atk, p1);
    gs.register_battle(BattleCardState::new_siege(owned_battle, p1, p2, 4).expect("siege"));
    gs.stack.push(StackItem {
        id: ObjectId(1),
        kind: StackItemKind::Spell {
            object_id: spell_id,
            card_def_id: CardDefId::new("bolt"),
            controller: p1,
        },
    });
    gs.stack.push(StackItem {
        id: ObjectId(2),
        kind: StackItemKind::Spell {
            object_id: p2_spell,
            card_def_id: CardDefId::new("counter"),
            controller: p2,
        },
    });

    gs.players.get_mut(&p1).expect("p1").life = 0;
    let sbas = gs.check_state_based_actions();
    gs.apply_sba(&sbas);

    assert!(!gs.permanents.contains_key(&owned_atk));
    assert!(!gs.permanents.contains_key(&owned_battle));
    assert!(!gs.is_attacking(owned_atk));
    assert!(!gs.is_blitzed(owned_atk));
    assert_eq!(gs.battle_defense(owned_battle), None);
    assert_eq!(gs.permanents[&stolen_from_p2].controller, p2);
    assert!(!gs.zones[&ZoneId(1)].contains(owned_atk));
    assert!(!gs.zones[&ZoneId(1)].contains(owned_battle));
    assert!(gs.zones[&ZoneId(1)].contains(stolen_from_p2));
    assert_eq!(gs.zones[&ZoneId(2)].objects(), &[p2_spell]);
    assert_eq!(gs.stack.len(), 1);
    "s19:cr800_4a:full_cleanup".to_owned()
}

fn s20_cr310_battle_siege_invariants_and_change_protector() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let bid = ObjectId(60);
    assert_eq!(
        BattleCardState::new_siege(bid, p1, p1, 4),
        Err(BattleError::ProtectorMatchesController {
            controller: p1,
            protector: p1,
        })
    );
    let mut b = BattleCardState::new_siege(bid, p1, p2, 4).expect("valid");
    assert_eq!(b.controller(), p1);
    assert_eq!(b.protector(), p2);
    assert_eq!(b.defense(), 4);
    assert!(!b.defeated());
    assert!(!b.back_face_ready_to_cast());
    assert_eq!(
        b.change_protector(p1),
        Err(BattleError::ProtectorMatchesController {
            controller: p1,
            protector: p1,
        })
    );
    assert_eq!(b.change_protector(p3), Ok(()));
    assert_eq!(b.protector(), p3);
    assert_eq!(b.as_inner().protector, p3);

    // Zero starting defense begins defeated and ready to cast transformed.
    let b0 = BattleCardState::new_siege(ObjectId(61), p1, p2, 0).expect("zero def");
    assert!(b0.defeated());
    assert!(b0.back_face_ready_to_cast());
    "s20:cr310:siege_invariants".to_owned()
}

fn s21_cr310_battle_damage_once_trigger_and_exile_zone_sync() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let bid = ObjectId(62);
    let mut gs = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("init");
    let mut bf = ZoneContents::new(ZoneId(1), ZoneKind::Battlefield, None);
    bf.push_top(bid);
    let _ = gs.zones.insert(ZoneId(1), bf);
    let _ = gs.zones.insert(
        ZoneId(20),
        ZoneContents::new(ZoneId(20), ZoneKind::Exile, None),
    );
    let _ = gs.permanents.insert(bid, make_perm(62, 1, 1, 0, 0, false));
    gs.register_battle(BattleCardState::new_siege(bid, p1, p2, 3).expect("siege"));
    gs.mark_attacking(bid);
    gs.mark_blitzed(bid, p1);

    let o1 = gs.damage_battle(bid, 2).expect("hit 1");
    assert_eq!(o1.previous_defense, 3);
    assert_eq!(o1.remaining_defense, 1);
    assert!(!o1.triggered_flip_cast);
    assert!(gs.exile_defeated_battle(bid).is_none());

    let o2 = gs.damage_battle(bid, 5).expect("hit 2");
    assert_eq!(o2.previous_defense, 1);
    assert_eq!(o2.remaining_defense, 0);
    assert!(o2.triggered_flip_cast);

    // Subsequent damage when already at 0 does not re-trigger flip cast.
    let o3 = gs.damage_battle(bid, 2).expect("hit 3");
    assert_eq!(o3.remaining_defense, 0);
    assert!(!o3.triggered_flip_cast);

    let exiled = gs.exile_defeated_battle(bid).expect("exile");
    assert!(exiled.defeated());
    assert!(!gs.permanents.contains_key(&bid));
    assert!(!gs.zones[&ZoneId(1)].contains(bid));
    assert!(gs.zones[&ZoneId(20)].contains(bid));
    assert!(!gs.is_attacking(bid));
    assert!(!gs.is_blitzed(bid));
    assert_eq!(gs.damage_battle(bid, 1), None);
    assert_eq!(gs.battle_protector(bid), None);

    // When an owner-specific Exile zone exists, defeated battle routes there over shared Exile.
    let bid_owned = ObjectId(63);
    let _ = gs.zones.insert(
        ZoneId(21),
        ZoneContents::new(ZoneId(21), ZoneKind::Exile, Some(p1)),
    );
    gs.zones
        .get_mut(&ZoneId(1))
        .expect("bf")
        .push_top(bid_owned);
    let _ = gs
        .permanents
        .insert(bid_owned, make_perm(63, 1, 2, 0, 0, false));
    gs.register_battle(BattleCardState::new_siege(bid_owned, p2, p1, 0).expect("siege 0"));
    let _ = gs.exile_defeated_battle(bid_owned).expect("exile owned");
    assert!(!gs.zones[&ZoneId(1)].contains(bid_owned));
    assert!(!gs.zones[&ZoneId(20)].contains(bid_owned));
    assert!(gs.zones[&ZoneId(21)].contains(bid_owned));
    "s21:cr310:exile_sync".to_owned()
}

fn s22_cr702_152_blitz_marker_ordering_and_unmark() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut gs = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("init");
    gs.mark_blitzed(ObjectId(90), p1);
    gs.mark_blitzed(ObjectId(15), p1);
    gs.mark_blitzed(ObjectId(45), p2);
    assert_eq!(
        gs.blitzed_due_for_end_step_sacrifice(p1),
        vec![ObjectId(15), ObjectId(90)]
    );
    assert_eq!(
        gs.blitzed_due_for_end_step_sacrifice(p2),
        vec![ObjectId(45)]
    );
    let m = gs.unmark_blitzed(ObjectId(15)).expect("marker");
    assert!(m.sacrifice_at_end_step);
    assert!(m.draw_on_death);
    assert_eq!(m.controller, p1);
    assert!(gs.unmark_blitzed(ObjectId(15)).is_none());
    "s22:cr702_152:blitz".to_owned()
}

fn s23_cr702_126_exiled_counter_map_saturation_and_pruning() -> String {
    let mut map = ExiledCounterMap::new();
    let a = ObjectId(1);
    let b = ObjectId(2);
    assert!(map.is_empty());
    assert_eq!(map.add_counter(a, CounterKind::Stun, 0), 0);
    assert!(map.is_empty());
    assert_eq!(map.tracked_card_count(), 0);
    assert_eq!(map.remove_counter(a, CounterKind::Stun, 5), 0);

    assert_eq!(map.add_counter(a, CounterKind::Stun, u32::MAX), u32::MAX);
    assert_eq!(map.add_counter(a, CounterKind::Charge, 10), 10);
    assert_eq!(map.total_for(a), u32::MAX);
    assert_eq!(map.add_counter(b, CounterKind::Lore, 3), 3);
    assert_eq!(map.tracked_card_count(), 2);

    assert_eq!(map.remove_counter(a, CounterKind::Poison, 1), 0);
    assert_eq!(map.remove_counter(a, CounterKind::Charge, 10), 0);
    assert_eq!(map.count(a, CounterKind::Charge), 0);
    assert_eq!(map.tracked_card_count(), 2);
    map.clear_card(a);
    assert_eq!(map.total_for(a), 0);
    assert_eq!(map.tracked_card_count(), 1);
    assert_eq!(map.remove_counter(b, CounterKind::Lore, 9), 0);
    assert!(map.is_empty());
    "s23:cr702_126:exiled_map".to_owned()
}

fn s24_cr701_15_blink_syncs_battlefield_zone_and_resets_battle_and_attachment() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let old_id = ObjectId(70);
    let new_id = ObjectId(71);
    let host = ObjectId(72);
    let equip = ObjectId(73);
    let mut gs = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("init");
    let mut bf = ZoneContents::new(ZoneId(1), ZoneKind::Battlefield, None);
    for id in [old_id, host, equip] {
        bf.push_top(id);
    }
    let _ = gs.zones.insert(ZoneId(1), bf);

    let mut old_perm = make_perm(70, 1, 2, 3, 4, true);
    old_perm.tapped_state = TapState::Tapped;
    old_perm.marked_damage = 2;
    let _ = old_perm.counters.insert(CounterKind::PlusOnePlusOne, 2);
    let _ = gs.permanents.insert(old_id, old_perm);
    let _ = gs.permanents.insert(host, make_perm(72, 1, 1, 2, 2, true));
    let _ = gs
        .permanents
        .insert(equip, make_perm(73, 1, 1, 0, 0, false));
    gs.register_battle(BattleCardState::new_siege(old_id, p2, p1, 4).expect("siege"));
    gs.mark_attacking(old_id);
    gs.mark_blitzed(old_id, p2);
    gs.attachments
        .attach(equip, old_id, AttachmentKind::Equipment)
        .expect("equip on old");

    assert!(gs.blink_permanent(ObjectId(999), ObjectId(1000)).is_none());
    assert!(gs.blink_permanent(old_id, old_id).is_none());
    assert!(gs.blink_permanent(old_id, host).is_none());

    let out = gs.blink_permanent(old_id, new_id).expect("blink");
    assert_eq!(out.old_id, old_id);
    assert_eq!(out.new_id, new_id);
    assert_eq!(out.owner, p1);
    assert!(out.previous_blitzed);
    assert!(out.previous_battle);
    assert_eq!(out.detached_attachments, vec![equip]);
    assert!(!gs.zones[&ZoneId(1)].contains(old_id));
    assert!(gs.zones[&ZoneId(1)].contains(new_id));
    assert!(!gs.permanents.contains_key(&old_id));
    assert_eq!(gs.permanents[&new_id].controller, p1);
    assert_eq!(gs.permanents[&new_id].tapped_state, TapState::Untapped);
    assert_eq!(gs.permanents[&new_id].marked_damage, 0);
    assert!(gs.permanents[&new_id].counters.is_empty());
    assert_eq!(gs.battle_defense(old_id), None);
    assert_eq!(gs.attachments.host_of(equip), None);

    // Blinking an attached Aura/Equipment detaches its own attachment link too.
    let equip_new = ObjectId(74);
    gs.attachments
        .attach(equip, new_id, AttachmentKind::Equipment)
        .expect("reattach");
    let _ = gs.blink_permanent(equip, equip_new).expect("blink equip");
    assert_eq!(gs.attachments.host_of(equip), None);
    assert!(gs.zones[&ZoneId(1)].contains(equip_new));

    // Per-player battlefield layout: stolen permanent owned by p1 in p2's zone blinks into p1's.
    let mut pgs = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("init");
    let bf_p1 = ZoneContents::new(ZoneId(101), ZoneKind::Battlefield, Some(p1));
    let mut bf_p2 = ZoneContents::new(ZoneId(102), ZoneKind::Battlefield, Some(p2));
    let stolen_old = ObjectId(80);
    let stolen_new = ObjectId(81);
    bf_p2.push_top(stolen_old);
    let _ = pgs.zones.insert(ZoneId(101), bf_p1);
    let _ = pgs.zones.insert(ZoneId(102), bf_p2);
    let _ = pgs
        .permanents
        .insert(stolen_old, make_perm(80, 1, 2, 2, 2, true));
    let _ = pgs
        .blink_permanent(stolen_old, stolen_new)
        .expect("blink stolen");
    assert!(!pgs.zones[&ZoneId(102)].contains(stolen_old));
    assert!(!pgs.zones[&ZoneId(102)].contains(stolen_new));
    assert!(pgs.zones[&ZoneId(101)].contains(stolen_new));
    assert_eq!(pgs.permanents[&stolen_new].controller, p1);
    "s24:cr701_15:blink_zone".to_owned()
}

fn s25_cr608_2h_lki_capture_live_fallback_and_eviction() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut gs = GameState::new_game(FormatRules::Standard, vec![p1, p2]).expect("init");
    let mut lki = LkiRegistry::new();
    assert!(lki.is_empty());

    let mut perm = make_perm(1, 1, 1, 3, 2, true);
    let _ = perm.counters.insert(CounterKind::PlusOnePlusOne, 1);
    let _ = gs.permanents.insert(ObjectId(1), perm.clone());

    let live = lki.get_or_live(&gs, ObjectId(1)).expect("live");
    assert_eq!(live.destination_zone, ZoneKind::Battlefield);
    assert_eq!(live.effective_power, 4);

    let captured = lki
        .capture_from_game_state(&gs, ObjectId(1), ZoneKind::Graveyard)
        .expect("capture");
    assert_eq!(captured.destination_zone, ZoneKind::Graveyard);
    let _ = gs.permanents.remove(&ObjectId(1));
    let fallback = lki.get_or_live(&gs, ObjectId(1)).expect("fallback");
    assert_eq!(fallback.effective_toughness, 3);

    // Re-capturing existing ID updates in place without duplicating queue slot.
    perm.power = 9;
    let _ = lki.capture_departure(&perm, ZoneKind::Exile, 2);
    assert_eq!(lki.len(), 1);
    assert_eq!(
        lki.lookup(ObjectId(1)).expect("updated").effective_power,
        10
    );

    // Capacity bound evicts oldest (ObjectId(1)).
    for i in 2..=(MAX_LKI_ENTRIES as u64 + 1) {
        let _ = lki.capture_departure(&make_perm(i, 1, 1, 1, 1, true), ZoneKind::Graveyard, 1);
    }
    assert_eq!(lki.len(), MAX_LKI_ENTRIES);
    assert!(lki.lookup(ObjectId(1)).is_none());
    assert!(lki.lookup(ObjectId(MAX_LKI_ENTRIES as u64 + 1)).is_some());
    lki.clear();
    assert!(lki.is_empty());
    "s25:cr608_2h:lki_bound".to_owned()
}

fn s26_cr728_rollback_journal_nested_tamper_and_depth_bound() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut gs = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("init");
    let mut journal = RollbackJournal::new();
    assert_eq!(
        journal.rollback_last(&mut gs),
        Err(StateRollbackError::EmptyJournal)
    );

    let id0 = journal.begin(&gs, 111, 10);
    assert_eq!(id0, 0);
    gs.players.get_mut(&p1).expect("p1").life = 35;
    let id1 = journal.begin(&gs, 222, 11);
    assert_eq!(id1, 1);
    gs.players.get_mut(&p1).expect("p1").life = 1;
    assert_eq!(journal.rollback_last(&mut gs), Ok((222, 11)));
    assert_eq!(gs.players[&p1].life, 35);
    assert_eq!(journal.rollback_last(&mut gs), Ok((111, 10)));
    assert_eq!(gs.players[&p1].life, 40);

    // Tampered checkpoint digest fails closed.
    let mut bad = gs.capture_rollback_checkpoint(99, 7, 8);
    bad.state.players.get_mut(&p1).expect("p1").life = 99;
    let err = gs
        .restore_rollback_checkpoint(&bad)
        .expect_err("tamper must fail");
    assert!(matches!(
        err,
        StateRollbackError::DigestMismatch {
            checkpoint_id: 99,
            ..
        }
    ));
    assert_eq!(gs.players[&p1].life, 40);

    // MAX_DEPTH eviction caps retained depth.
    for i in 0..(RollbackJournal::MAX_DEPTH as u64 + 5) {
        let _ = journal.begin(&gs, i, i + 100);
    }
    assert_eq!(journal.depth(), RollbackJournal::MAX_DEPTH);
    assert!(journal.commit().is_some());
    assert_eq!(journal.depth(), RollbackJournal::MAX_DEPTH - 1);
    "s26:cr728:rollback".to_owned()
}

fn s27_ability_snapshot_layer6_timestamps_and_assertions() -> String {
    let mut snap = AbilitySnapshot::new(["  Flying  ", "", "Haste"]);
    assert!(snap.has_ability("flying"));
    assert!(snap.has_ability("HASTE"));
    assert!(!snap.has_ability(""));
    snap.grant("Vigilance");
    assert_eq!(
        snap.effective_abilities(),
        vec!["flying", "haste", "vigilance"]
    );
    snap.remove_all_abilities();
    assert!(!snap.has_ability("flying"));
    assert!(!snap.has_ability("vigilance"));
    snap.grant("Indestructible");
    assert!(snap.has_ability("indestructible"));

    let ok_rep = snap.assert_ability(ObjectId(5), "indestructible", true);
    assert!(ok_rep.matched);
    let bad_rep = snap.assert_ability(ObjectId(5), "flying", true);
    assert!(!bad_rep.matched);
    assert!(bad_rep.detail.contains("mismatch"));
    "s27:ability_snapshot".to_owned()
}

fn s28_mana_spend_policy_and_missing_player_error() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut gs = GameState::new_game(FormatRules::Standard, vec![p1, p2]).expect("init");
    gs.players
        .get_mut(&p1)
        .expect("p1")
        .mana_pool
        .add(ManaUnit::Colored(Color::Blue), 2);
    let cost = ManaCost::new(vec![
        ManaSymbol::Generic(1),
        ManaSymbol::Colored(Color::Blue),
    ]);
    gs.disable_mana_auto_payment();
    assert!(
        gs.spend_player_mana(p1, &cost, ManaSpendFilter::Strict)
            .is_err()
    );
    gs.enable_mana_auto_payment();
    assert!(
        gs.spend_player_mana(p1, &cost, ManaSpendFilter::Strict)
            .is_ok()
    );
    assert!(gs.players[&p1].mana_pool.is_empty());
    let missing = gs.spend_player_mana(PlayerId(99), &cost, ManaSpendFilter::Strict);
    assert_eq!(
        missing,
        Err(ManaError::InsufficientGeneric {
            required: 2,
            available: 0,
        })
    );
    "s28:mana_policy".to_owned()
}

fn s29_library_kind_mismatch_error() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut gs = GameState::new_game(FormatRules::Standard, vec![p1, p2]).expect("init");
    let _ = gs.zones.insert(
        ZoneId(50),
        ZoneContents::new(ZoneId(50), ZoneKind::Hand, Some(p1)),
    );
    let err = gs
        .assert_library_order(ZoneId(50), &[])
        .expect_err("hand is not library");
    assert!(err.contains("expected Library"));
    gs.init_library(p1, ZoneId(51), vec![ObjectId(3), ObjectId(1), ObjectId(2)]);
    assert!(
        gs.assert_library_order(ZoneId(51), &[ObjectId(3), ObjectId(1), ObjectId(2)])
            .is_ok()
    );
    "s29:library_kind".to_owned()
}

fn s30_destroy_permanent_missing_id_and_no_graveyard_is_safe() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut gs = GameState::new_game(FormatRules::Standard, vec![p1, p2]).expect("init");
    let _ = gs
        .permanents
        .insert(ObjectId(8), make_perm(8, 1, 1, 1, 1, true));
    gs.apply_sba(&[
        SbaAction::DestroyPermanent {
            object_id: ObjectId(8),
            reason: DestroyReason::ZeroOrLessToughness,
        },
        SbaAction::DestroyPermanent {
            object_id: ObjectId(999),
            reason: DestroyReason::LethalDamage,
        },
    ]);
    assert!(gs.permanents.is_empty());
    "s30:destroy_safe".to_owned()
}

fn s31_cr704_5a_and_cr704_5f_mixed_batch_deterministic_order() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut gs = GameState::new_game(FormatRules::Standard, vec![p1, p2]).expect("init");
    gs.players.get_mut(&p2).expect("p2").life = 0;
    let mut c1 = make_perm(5, 1, 1, 2, 2, true);
    c1.marked_damage = 2;
    let mut c2 = make_perm(2, 2, 2, 1, 0, true);
    c2.marked_damage = 0;
    let _ = gs.permanents.insert(ObjectId(5), c1);
    let _ = gs.permanents.insert(ObjectId(2), c2);

    // Players always precede permanents, and each group is sorted by ID.
    let sbas = gs.check_state_based_actions();
    assert_eq!(
        sbas,
        vec![
            SbaAction::PlayerLoses {
                player: p2,
                reason: LossReason::ZeroOrLessLife,
            },
            SbaAction::DestroyPermanent {
                object_id: ObjectId(2),
                reason: DestroyReason::ZeroOrLessToughness,
            },
            SbaAction::DestroyPermanent {
                object_id: ObjectId(5),
                reason: DestroyReason::LethalDamage,
            },
        ]
    );
    "s31:mixed_sba_order".to_owned()
}

fn s32_snapshot_json_roundtrip_preserves_all_sba_and_ext_fields() -> String {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut gs = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("init");
    gs.players.get_mut(&p1).expect("p1").poison_counters = 4;
    gs.players.get_mut(&p2).expect("p2").library_draw_state = LibraryDrawState::DrewFromEmpty;
    let _ = gs
        .commander_tracker
        .record_commander_combat_damage(p1, ObjectId(77), 14);
    gs.register_battle(BattleCardState::new_siege(ObjectId(88), p1, p2, 6).expect("siege"));
    gs.mark_blitzed(ObjectId(89), p1);
    let _ = gs.add_counter_on_exiled_card(ObjectId(90), CounterKind::Charge, 3);
    gs.attachments
        .attach(ObjectId(91), ObjectId(89), AttachmentKind::Equipment)
        .expect("attach");

    let json = gs.to_snapshot_json().expect("serialize");
    let decoded = GameState::from_snapshot_json(&json).expect("deserialize");
    assert_eq!(decoded, gs);
    assert_eq!(decoded.to_snapshot_json().expect("re-ser"), json);
    "s32:snapshot_roundtrip".to_owned()
}

#[test]
fn g209_1_state_sba_and_extended_mechanics_cr704_matrix() {
    let outcomes = vec![
        s01_format_starting_life_and_commander_flags(),
        s02_cr704_5a_zero_and_negative_life_vs_one_life(),
        s03_cr704_5b_empty_library_draw_loss(),
        s04_cr704_5c_poison_threshold_nine_ten_fifteen(),
        s05_cr903_10a_commander_damage_per_commander_and_format_gate(),
        s06_cr704_5_already_lost_player_skipped_on_recheck(),
        s07_cr704_5_simultaneous_loss_preserves_first_reason_on_apply(),
        s08_cr704_5d_tokens_evaporate_including_duplicates_and_command_stack(),
        s09_cr704_5f_zero_and_negative_toughness_and_noncreature_skip(),
        s10_cr704_5g_lethal_damage_boundaries_and_overflow_safety(),
        s11_cr704_5h_deathtouch_indestructible_and_trample_split(),
        s12_cr704_5j_legend_rule_three_way_and_stale_controller(),
        s13_cr704_5j_cleanup_attacking_and_blitzed_markers(),
        s14_cr704_5m_aura_illegal_attachments_matrix(),
        s15_cr704_5n_equipment_detaches_without_graveyard(),
        s16_cr704_5q_annihilation_equal_plus_minus_and_zero_pruning(),
        s17_permanent_checked_counter_mutations_overflow_underflow(),
        s18_destroy_sba_clears_markers_moves_to_owner_gy_preserves_attachments(),
        s19_cr800_4a_player_loss_cleans_owned_markers_stack_and_returns_stolen(),
        s20_cr310_battle_siege_invariants_and_change_protector(),
        s21_cr310_battle_damage_once_trigger_and_exile_zone_sync(),
        s22_cr702_152_blitz_marker_ordering_and_unmark(),
        s23_cr702_126_exiled_counter_map_saturation_and_pruning(),
        s24_cr701_15_blink_syncs_battlefield_zone_and_resets_battle_and_attachment(),
        s25_cr608_2h_lki_capture_live_fallback_and_eviction(),
        s26_cr728_rollback_journal_nested_tamper_and_depth_bound(),
        s27_ability_snapshot_layer6_timestamps_and_assertions(),
        s28_mana_spend_policy_and_missing_player_error(),
        s29_library_kind_mismatch_error(),
        s30_destroy_permanent_missing_id_and_no_graveyard_is_safe(),
        s31_cr704_5a_and_cr704_5f_mixed_batch_deterministic_order(),
        s32_snapshot_json_roundtrip_preserves_all_sba_and_ext_fields(),
    ];
    assert_eq!(outcomes.len(), 32);
    let transcript = outcomes.join("|");
    let digest = fnv1a_64(transcript.as_bytes());
    const EXPECTED_DIGEST: u64 = 0x2129_9305_2014_a6b0;
    assert_eq!(
        digest, EXPECTED_DIGEST,
        "G209.1 digest drift: transcript={transcript}"
    );
    println!("G209_1_DIGEST=0x{digest:016x} SCENARIOS={}", outcomes.len());
}
