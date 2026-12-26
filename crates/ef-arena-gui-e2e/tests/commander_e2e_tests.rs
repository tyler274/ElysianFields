//! Real loopback TCP 4-player Commander E2E integration tests.

use std::collections::BTreeSet;
use std::time::Duration;

use ef_arena_gui_e2e::{
    HarnessConfig, LoopbackPodHarness, run_arena_gui_e2e_showcase, run_arena_gui_e2e_showcase_json,
};
use ef_arena_gui_state::{ArenaScreen, ArenaUiInput, ToastSeverity};
use ef_commander_live_session::{ClientCommand, CommanderLiveSession, SessionPhase};
use ef_commander_tcp_net::{
    CHANNEL_CONTROL, FRAME_MAGIC, HEADER_LEN, PROTOCOL_VERSION, SERVER_SEAT_ID, WireMessage,
    compute_frame_checksum, encode_raw_frame,
};
use ef_mtg_rules::{
    AbilityEffectKind, ActionTarget, AttackerDeclaration, BlockerDeclaration, CardDefId, CardKind,
    Color, ColorIdentity, CombatStep, CommanderStatus, KeywordAbility, ManaCost, ManaSymbol,
    ObjectId, ObjectMetadata, Phase, PlayerId, PlayerStatus, SpellTiming, SummoningSickness,
    TargetRequirement, ZoneKind,
};

fn make_land(id: u64, owner: PlayerId, name: &str, colors: Vec<Color>) -> ObjectMetadata {
    ObjectMetadata {
        object_id: ObjectId(id),
        card_def_id: CardDefId::new(format!("e2e_land_{id}")),
        name: name.to_owned(),
        owner,
        controller: owner,
        kind: CardKind::Land,
        timing: SpellTiming::Sorcery,
        mana_cost: ManaCost::default(),
        mana_production: colors,
        power_toughness: None,
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Standard,
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: vec!["Land".to_owned()],
        color_identity: ColorIdentity::EMPTY,
    }
}

fn make_instant(
    id: u64,
    owner: PlayerId,
    name: &str,
    cost: ManaCost,
    target_requirement: TargetRequirement,
    effect: AbilityEffectKind,
) -> ObjectMetadata {
    ObjectMetadata {
        object_id: ObjectId(id),
        card_def_id: CardDefId::new(format!("e2e_inst_{id}")),
        name: name.to_owned(),
        owner,
        controller: owner,
        kind: CardKind::Instant,
        timing: SpellTiming::Instant,
        mana_cost: cost,
        mana_production: Vec::new(),
        power_toughness: None,
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Standard,
        target_requirement,
        spell_effect: Some(effect),
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: vec!["Instant".to_owned()],
        color_identity: ColorIdentity::EMPTY,
    }
}

fn make_creature(
    id: u64,
    owner: PlayerId,
    name: &str,
    pt: (i32, i32),
    keywords: &[KeywordAbility],
    commander_status: CommanderStatus,
    sickness: SummoningSickness,
) -> ObjectMetadata {
    ObjectMetadata {
        object_id: ObjectId(id),
        card_def_id: CardDefId::new(format!("e2e_crea_{id}")),
        name: name.to_owned(),
        owner,
        controller: owner,
        kind: CardKind::Creature,
        timing: SpellTiming::Sorcery,
        mana_cost: ManaCost::default(),
        mana_production: Vec::new(),
        power_toughness: Some(pt),
        keywords: keywords.iter().copied().collect(),
        commander_status,
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        abilities: Vec::new(),
        summoning_sickness: sickness,
        types: vec!["Creature".to_owned()],
        color_identity: ColorIdentity::EMPTY,
    }
}

fn find_commander_id(session: &CommanderLiveSession, player: PlayerId) -> ObjectId {
    session
        .engine()
        .state
        .objects
        .iter()
        .find(|(_, m)| m.owner == player && m.commander_status == CommanderStatus::Commander)
        .map(|(&id, _)| id)
        .expect("commander must exist")
}

fn latest_snapshot_across_seats(
    harness: &mut LoopbackPodHarness,
) -> ef_commander_live_session::RedactedTableSnapshot {
    let _ = harness.poll_all();
    harness
        .seats
        .iter()
        .filter_map(|s| s.last_snapshot.as_ref().map(|sn| (s.last_server_seq, sn)))
        .max_by_key(|(seq, _)| *seq)
        .map(|(_, sn)| sn.clone())
        .expect("at least one seat snapshot must exist")
}

fn sync_all_seats_to_latest(harness: &mut LoopbackPodHarness) {
    let _ = harness.poll_all();
    let target_seq = harness
        .seats
        .iter()
        .map(|s| s.last_server_seq)
        .max()
        .unwrap_or(0);
    harness
        .wait_until("all seats synced to latest server sequence", |h| {
            h.seats
                .iter()
                .all(|s| s.disconnected || s.last_server_seq >= target_seq)
        })
        .expect("all seats must catch up to latest sequence");
}

fn pass_priority_round_tcp(harness: &mut LoopbackPodHarness) {
    let initial = latest_snapshot_across_seats(harness);
    let active_count = initial
        .seats
        .iter()
        .filter(|s| s.status == PlayerStatus::Active)
        .count();
    let mut current_holder = initial.priority_player;
    for _ in 0..active_count {
        let Some(holder) = current_holder else {
            break;
        };
        let seat = (holder.0 - 1) as u8;
        let snap = harness
            .send_command_expect_ok(seat, ClientCommand::PassPriority)
            .expect("priority pass over TCP must succeed");
        if matches!(snap.session_phase, SessionPhase::GameOver { .. }) {
            sync_all_seats_to_latest(harness);
            return;
        }
        current_holder = snap.priority_player;
    }
    sync_all_seats_to_latest(harness);
}

fn advance_to_phase_tcp(harness: &mut LoopbackPodHarness, target: Phase) {
    for _ in 0..16 {
        let current = latest_snapshot_across_seats(harness).phase;
        if current == target {
            sync_all_seats_to_latest(harness);
            return;
        }
        pass_priority_round_tcp(harness);
    }
    panic!("did not reach target phase {target:?}");
}

#[test]
fn mulligan_free_first_and_london_bottom_n_enforced_over_tcp() {
    let mut harness = LoopbackPodHarness::start(HarnessConfig::four_humans(101)).unwrap();

    // First Commander mulligan is free (bottom 0).
    let snap = harness
        .send_command_expect_ok(0, ClientCommand::Mulligan)
        .unwrap();
    let s0 = snap.seats.iter().find(|s| s.player == PlayerId(1)).unwrap();
    assert_eq!(s0.mulligans_taken, 1);
    assert_eq!(s0.awaiting_bottom_count, 0);
    assert_eq!(snap.viewer_hand.len(), 7);

    // Second mulligan is a London Mulligan requiring bottom 1.
    let snap2 = harness
        .send_command_expect_ok(0, ClientCommand::Mulligan)
        .unwrap();
    let s0 = snap2
        .seats
        .iter()
        .find(|s| s.player == PlayerId(1))
        .unwrap();
    assert_eq!(s0.mulligans_taken, 2);
    assert_eq!(s0.awaiting_bottom_count, 1);
    assert_eq!(snap2.viewer_hand.len(), 7);

    // Keeping with 0 bottom cards MUST be rejected with a toast.
    let err = harness
        .send_command_expect_reject(
            0,
            ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            },
        )
        .unwrap();
    assert!(err.to_lowercase().contains("bottom") || err.contains("1"));
    assert!(
        harness
            .seat(0)
            .unwrap()
            .gui
            .toasts
            .iter()
            .any(|t| t.severity == ToastSeverity::RulesViolation)
    );

    // Keeping with 2 bottom cards MUST also be rejected.
    let two_cards = vec![
        snap2.viewer_hand[0].object_id,
        snap2.viewer_hand[1].object_id,
    ];
    let _ = harness
        .send_command_expect_reject(
            0,
            ClientCommand::KeepHand {
                bottom_card_ids: two_cards,
            },
        )
        .unwrap();

    // Keeping with exactly 1 card from hand succeeds and leaves 6 cards in hand.
    let one_card = vec![snap2.viewer_hand[0].object_id];
    let lib_before = snap2.viewer_library_count;
    let kept = harness
        .send_command_expect_ok(
            0,
            ClientCommand::KeepHand {
                bottom_card_ids: one_card,
            },
        )
        .unwrap();
    assert_eq!(kept.viewer_hand.len(), 6);
    assert_eq!(kept.viewer_library_count, lib_before + 1);
    harness.shutdown();
}

#[test]
fn mulligan_gui_state_transitions_to_live_tabletop() {
    let mut harness = LoopbackPodHarness::start(HarnessConfig::four_humans(102)).unwrap();
    for s in &harness.seats {
        assert_eq!(s.gui.screen, ArenaScreen::MulliganModal);
        assert!(s.gui.mulligan.free_first_mulligan_available);
        assert_eq!(s.gui.mulligan.hand.len(), 7);
    }

    let _ = harness
        .send_command_expect_ok(1, ClientCommand::Mulligan)
        .unwrap();
    assert!(
        !harness
            .seat(1)
            .unwrap()
            .gui
            .mulligan
            .free_first_mulligan_available
    );
    assert_eq!(harness.seat(1).unwrap().gui.mulligan.mulligan_count, 1);

    harness.keep_all_human_hands().unwrap();
    for s in &harness.seats {
        assert_eq!(s.gui.screen, ArenaScreen::LiveTabletop);
        assert!(s.gui.table.is_some());
    }
    harness.shutdown();
}

#[test]
fn land_drop_limit_rejected_over_tcp_with_toast() {
    let l1 = ObjectId(801_001);
    let l2 = ObjectId(801_002);
    let mut harness = LoopbackPodHarness::start_with_setup(
        HarnessConfig::four_humans(103),
        Some(Box::new(move |session| {
            session.engine_mut().register_card_in_zone(
                make_land(l1.0, PlayerId(1), "Test Plains A", vec![Color::White]),
                ZoneKind::Hand,
                Some(PlayerId(1)),
            );
            session.engine_mut().register_card_in_zone(
                make_land(l2.0, PlayerId(1), "Test Plains B", vec![Color::White]),
                ZoneKind::Hand,
                Some(PlayerId(1)),
            );
        })),
    )
    .unwrap();
    harness.keep_all_human_hands().unwrap();

    let _ = harness
        .send_command_expect_ok(0, ClientCommand::PlayLand { object_id: l1 })
        .unwrap();
    let err = harness
        .send_command_expect_reject(0, ClientCommand::PlayLand { object_id: l2 })
        .unwrap();
    assert!(
        err.contains("CR 305.2"),
        "expected CR 305.2 toast, got: {err}"
    );
    assert_eq!(harness.seat(0).unwrap().gui.toasts.len(), 1);
    harness.shutdown();
}

#[test]
fn commander_cast_death_return_and_plus_two_tax_enforced() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let bolt_id = ObjectId(802_099);
    let (tx, rx) = std::sync::mpsc::channel();
    let mut harness = LoopbackPodHarness::start_with_setup(
        HarnessConfig::four_humans(104),
        Some(Box::new(move |session| {
            let cmd = find_commander_id(session, p1);
            let _ = tx.send(cmd);
            // Give P1 exactly 4 mana sources (base cost of Himeko is {2}{W}{U}).
            session.engine_mut().register_card_in_zone(
                make_land(802_001, p1, "Tax Plains 1", vec![Color::White]),
                ZoneKind::Battlefield,
                None,
            );
            session.engine_mut().register_card_in_zone(
                make_land(802_002, p1, "Tax Island 1", vec![Color::Blue]),
                ZoneKind::Battlefield,
                None,
            );
            session.engine_mut().register_card_in_zone(
                make_land(802_003, p1, "Tax Plains 2", vec![Color::White]),
                ZoneKind::Battlefield,
                None,
            );
            session.engine_mut().register_card_in_zone(
                make_land(802_004, p1, "Tax Island 2", vec![Color::Blue]),
                ZoneKind::Battlefield,
                None,
            );
            // Give P2 a red land and a lethal removal instant targeting commander.
            session.engine_mut().register_card_in_zone(
                make_land(802_010, p2, "Removal Mountain", vec![Color::Red]),
                ZoneKind::Battlefield,
                None,
            );
            session.engine_mut().register_card_in_zone(
                make_instant(
                    bolt_id.0,
                    p2,
                    "Destroy Beacon",
                    ManaCost::new(vec![ManaSymbol::Colored(Color::Red)]),
                    TargetRequirement::AnyPermanent,
                    AbilityEffectKind::DestroyTarget,
                ),
                ZoneKind::Hand,
                Some(p2),
            );
        })),
    )
    .unwrap();
    let cmd_id = rx.recv().unwrap();

    harness.keep_all_human_hands().unwrap();

    // First cast from command zone succeeds for base cost {2}{W}{U}.
    let _ = harness
        .send_command_expect_ok(
            0,
            ClientCommand::AutoTapAndCast {
                object_id: cmd_id,
                targets: Vec::new(),
                from_command_zone: true,
            },
        )
        .unwrap();
    pass_priority_round_tcp(&mut harness);

    // Confirm commander is now on P1's battlefield and tax is +2.
    let snap_after_cast = harness.seat(0).unwrap().last_snapshot.as_ref().unwrap();
    let s0 = snap_after_cast
        .seats
        .iter()
        .find(|s| s.player == p1)
        .unwrap();
    assert!(s0.battlefield.iter().any(|c| c.object_id == cmd_id));
    assert_eq!(
        s0.commander_tax.get(&cmd_id.0.to_string()).copied(),
        Some(2)
    );

    // Pass priority from P1 -> P2 casts removal on commander -> returns to Command Zone (CR 903.9a).
    let _ = harness
        .send_command_expect_ok(0, ClientCommand::PassPriority)
        .unwrap();
    let _ = harness
        .send_command_expect_ok(
            1,
            ClientCommand::AutoTapAndCast {
                object_id: bolt_id,
                targets: vec![ActionTarget::Permanent(cmd_id)],
                from_command_zone: false,
            },
        )
        .unwrap();
    pass_priority_round_tcp(&mut harness);

    let snap_after_death = harness.seat(0).unwrap().last_snapshot.as_ref().unwrap();
    let s0_dead = snap_after_death
        .seats
        .iter()
        .find(|s| s.player == p1)
        .unwrap();
    assert!(s0_dead.command_zone.iter().any(|c| c.object_id == cmd_id));
    assert_eq!(
        s0_dead.commander_tax.get(&cmd_id.0.to_string()).copied(),
        Some(2)
    );

    // Fresh turn where P1 has 4 untapped lands (enough for base cost, SHORT of +2 tax!).
    harness.shutdown();

    let (tx2, rx2) = std::sync::mpsc::channel();
    let mut harness2 = LoopbackPodHarness::start_with_setup(
        HarnessConfig::four_humans(105),
        Some(Box::new(move |session| {
            let cmd = find_commander_id(session, p1);
            let _ = tx2.send(cmd);
            // Pre-charge 1 prior cast (+2 tax) directly in commander tracker, with 4 lands on board.
            session
                .engine_mut()
                .state
                .game
                .commander_tracker
                .record_cast_from_command_zone(cmd);
            for (i, c) in [Color::White, Color::Blue, Color::White, Color::Blue]
                .into_iter()
                .enumerate()
            {
                session.engine_mut().register_card_in_zone(
                    make_land(803_001 + i as u64, p1, "Tax Check Land", vec![c]),
                    ZoneKind::Battlefield,
                    None,
                );
            }
        })),
    )
    .unwrap();
    let cmd2 = rx2.recv().unwrap();
    harness2.keep_all_human_hands().unwrap();

    // Only 4 mana available for {2}{W}{U} + {2} tax -> MUST reject with CR 903.8!
    let err = harness2
        .send_command_expect_reject(
            0,
            ClientCommand::AutoTapAndCast {
                object_id: cmd2,
                targets: Vec::new(),
                from_command_zone: true,
            },
        )
        .unwrap();
    assert!(
        err.contains("CR 903.8") || err.to_lowercase().contains("tax"),
        "expected commander tax error, got: {err}"
    );
    assert_eq!(
        harness2
            .seat(0)
            .unwrap()
            .gui
            .table
            .as_ref()
            .unwrap()
            .local_player
            .commander_tax,
        2
    );
    harness2.shutdown();
}

#[test]
fn apnap_priority_rejects_out_of_turn_spell_and_pass() {
    let inst_id = ObjectId(804_001);
    let mut harness = LoopbackPodHarness::start_with_setup(
        HarnessConfig::four_humans(106),
        Some(Box::new(move |session| {
            session.engine_mut().register_card_in_zone(
                make_land(804_010, PlayerId(2), "Priority Island", vec![Color::Blue]),
                ZoneKind::Battlefield,
                None,
            );
            session.engine_mut().register_card_in_zone(
                make_instant(
                    inst_id.0,
                    PlayerId(2),
                    "Out Of Turn Flash",
                    ManaCost::new(vec![ManaSymbol::Colored(Color::Blue)]),
                    TargetRequirement::Opponent,
                    AbilityEffectKind::DealDamage(2),
                ),
                ZoneKind::Hand,
                Some(PlayerId(2)),
            );
        })),
    )
    .unwrap();
    harness.keep_all_human_hands().unwrap();

    // Seat 1 cannot pass priority or cast an instant while Seat 0 holds priority.
    let err_pass = harness
        .send_command_expect_reject(1, ClientCommand::PassPriority)
        .unwrap();
    assert!(err_pass.contains("CR 117.1"), "got: {err_pass}");

    let err_cast = harness
        .send_command_expect_reject(
            1,
            ClientCommand::AutoTapAndCast {
                object_id: inst_id,
                targets: vec![ActionTarget::Player(PlayerId(1))],
                from_command_zone: false,
            },
        )
        .unwrap();
    assert!(err_cast.contains("CR 117.1"), "got: {err_cast}");

    // Seat 0 passes -> Seat 1 now holds priority in APNAP order and CAN cast the instant.
    let after_pass = harness
        .send_command_expect_ok(0, ClientCommand::PassPriority)
        .unwrap();
    assert_eq!(after_pass.priority_player, Some(PlayerId(2)));
    let _ = harness
        .send_command_expect_ok(
            1,
            ClientCommand::AutoTapAndCast {
                object_id: inst_id,
                targets: vec![ActionTarget::Player(PlayerId(1))],
                from_command_zone: false,
            },
        )
        .unwrap();
    harness.shutdown();
}

#[test]
fn lifo_stack_resolution_order_over_tcp() {
    let spell_a = ObjectId(805_001);
    let spell_b = ObjectId(805_002);
    let mut harness = LoopbackPodHarness::start_with_setup(
        HarnessConfig::four_humans(107),
        Some(Box::new(move |session| {
            session.engine_mut().register_card_in_zone(
                make_land(805_010, PlayerId(1), "LIFO Mountain", vec![Color::Red]),
                ZoneKind::Battlefield,
                None,
            );
            session.engine_mut().register_card_in_zone(
                make_instant(
                    spell_a.0,
                    PlayerId(1),
                    "Bottom Bolt A",
                    ManaCost::new(vec![ManaSymbol::Colored(Color::Red)]),
                    TargetRequirement::Opponent,
                    AbilityEffectKind::DealDamage(5),
                ),
                ZoneKind::Hand,
                Some(PlayerId(1)),
            );
            session.engine_mut().register_card_in_zone(
                make_land(805_020, PlayerId(2), "LIFO Plains", vec![Color::White]),
                ZoneKind::Battlefield,
                None,
            );
            session.engine_mut().register_card_in_zone(
                make_instant(
                    spell_b.0,
                    PlayerId(2),
                    "Top Heal B",
                    ManaCost::new(vec![ManaSymbol::Colored(Color::White)]),
                    TargetRequirement::None,
                    AbilityEffectKind::GainLife(3),
                ),
                ZoneKind::Hand,
                Some(PlayerId(2)),
            );
        })),
    )
    .unwrap();
    harness.keep_all_human_hands().unwrap();

    // Seat 0 casts Spell A (bottom of stack).
    let _ = harness
        .send_command_expect_ok(
            0,
            ClientCommand::AutoTapAndCast {
                object_id: spell_a,
                targets: vec![ActionTarget::Player(PlayerId(2))],
                from_command_zone: false,
            },
        )
        .unwrap();
    // Seat 0 passes priority so Seat 1 responds with Spell B (top of stack).
    let _ = harness
        .send_command_expect_ok(0, ClientCommand::PassPriority)
        .unwrap();
    let after_b = harness
        .send_command_expect_ok(
            1,
            ClientCommand::AutoTapAndCast {
                object_id: spell_b,
                targets: Vec::new(),
                from_command_zone: false,
            },
        )
        .unwrap();

    assert_eq!(after_b.stack_top_to_bottom.len(), 2);
    assert_eq!(after_b.stack_top_to_bottom[0].name, "Top Heal B");
    assert_eq!(after_b.stack_top_to_bottom[1].name, "Bottom Bolt A");
    let gui_stack = &harness.seat(1).unwrap().gui.table.as_ref().unwrap().stack;
    assert_eq!(gui_stack[0].label, "Top Heal B");
    assert_eq!(gui_stack[1].label, "Bottom Bolt A");

    // First round of passes resolves TOP item (Top Heal B: Seat 1 life 40 -> 43; Bolt A still on stack!).
    pass_priority_round_tcp(&mut harness);
    let mid = harness.seat(1).unwrap().last_snapshot.as_ref().unwrap();
    let p2_mid = mid.seats.iter().find(|s| s.player == PlayerId(2)).unwrap();
    assert_eq!(p2_mid.life, 43);
    assert_eq!(mid.stack_top_to_bottom.len(), 1);
    assert_eq!(mid.stack_top_to_bottom[0].name, "Bottom Bolt A");

    // Second round resolves Bottom Bolt A (Seat 1 life 43 -> 38).
    pass_priority_round_tcp(&mut harness);
    let final_snap = harness.seat(1).unwrap().last_snapshot.as_ref().unwrap();
    let p2_end = final_snap
        .seats
        .iter()
        .find(|s| s.player == PlayerId(2))
        .unwrap();
    assert_eq!(p2_end.life, 38);
    assert!(final_snap.stack_top_to_bottom.is_empty());
    harness.shutdown();
}

#[test]
fn summoning_sickness_rejects_attack_without_haste() {
    let sick_crea = ObjectId(806_001);
    let haste_crea = ObjectId(806_002);
    let mut harness = LoopbackPodHarness::start_with_setup(
        HarnessConfig::four_humans(108),
        Some(Box::new(move |session| {
            session.engine_mut().register_card_in_zone(
                make_creature(
                    sick_crea.0,
                    PlayerId(1),
                    "Sick Recruit",
                    (3, 3),
                    &[],
                    CommanderStatus::Standard,
                    SummoningSickness::Sick,
                ),
                ZoneKind::Battlefield,
                None,
            );
            session.engine_mut().register_card_in_zone(
                make_creature(
                    haste_crea.0,
                    PlayerId(1),
                    "Haste Striker",
                    (2, 2),
                    &[KeywordAbility::Haste],
                    CommanderStatus::Standard,
                    SummoningSickness::Sick,
                ),
                ZoneKind::Battlefield,
                None,
            );
        })),
    )
    .unwrap();
    harness.keep_all_human_hands().unwrap();
    advance_to_phase_tcp(&mut harness, Phase::Combat(CombatStep::DeclareAttackers));

    let err = harness
        .send_command_expect_reject(
            0,
            ClientCommand::DeclareAttackers {
                declarations: vec![AttackerDeclaration {
                    attacker: sick_crea,
                    defender: PlayerId(2),
                }],
            },
        )
        .unwrap();
    assert!(
        err.to_lowercase().contains("summoning") || err.contains("CR 302.6"),
        "got: {err}"
    );

    let ok = harness
        .send_command_expect_ok(
            0,
            ClientCommand::DeclareAttackers {
                declarations: vec![AttackerDeclaration {
                    attacker: haste_crea,
                    defender: PlayerId(2),
                }],
            },
        )
        .unwrap();
    assert_eq!(ok.combat.attackers.len(), 1);
    harness.shutdown();
}

#[test]
fn flying_and_reach_blocking_validation_over_tcp() {
    let flyer = ObjectId(807_001);
    let ground = ObjectId(807_002);
    let reach = ObjectId(807_003);
    let mut harness = LoopbackPodHarness::start_with_setup(
        HarnessConfig::four_humans(109),
        Some(Box::new(move |session| {
            session.engine_mut().register_card_in_zone(
                make_creature(
                    flyer.0,
                    PlayerId(1),
                    "Sky Skiff",
                    (3, 3),
                    &[KeywordAbility::Flying],
                    CommanderStatus::Standard,
                    SummoningSickness::Ready,
                ),
                ZoneKind::Battlefield,
                None,
            );
            session.engine_mut().register_card_in_zone(
                make_creature(
                    ground.0,
                    PlayerId(2),
                    "Ground Guard",
                    (2, 4),
                    &[],
                    CommanderStatus::Standard,
                    SummoningSickness::Ready,
                ),
                ZoneKind::Battlefield,
                None,
            );
            session.engine_mut().register_card_in_zone(
                make_creature(
                    reach.0,
                    PlayerId(2),
                    "Archer Sentinel",
                    (2, 4),
                    &[KeywordAbility::Reach],
                    CommanderStatus::Standard,
                    SummoningSickness::Ready,
                ),
                ZoneKind::Battlefield,
                None,
            );
        })),
    )
    .unwrap();
    harness.keep_all_human_hands().unwrap();
    advance_to_phase_tcp(&mut harness, Phase::Combat(CombatStep::DeclareAttackers));

    let _ = harness
        .send_command_expect_ok(
            0,
            ClientCommand::DeclareAttackers {
                declarations: vec![AttackerDeclaration {
                    attacker: flyer,
                    defender: PlayerId(2),
                }],
            },
        )
        .unwrap();
    advance_to_phase_tcp(&mut harness, Phase::Combat(CombatStep::DeclareBlockers));
    let _ = harness
        .send_command_expect_ok(0, ClientCommand::PassPriority)
        .unwrap();

    // Ground blocker rejected against flying attacker.
    let err = harness
        .send_command_expect_reject(
            1,
            ClientCommand::DeclareBlockers {
                declarations: vec![BlockerDeclaration {
                    blocker: ground,
                    attacker: flyer,
                }],
            },
        )
        .unwrap();
    assert!(
        err.to_lowercase().contains("flying") || err.contains("CR 702.9"),
        "got: {err}"
    );

    // Reach blocker accepted.
    let ok = harness
        .send_command_expect_ok(
            1,
            ClientCommand::DeclareBlockers {
                declarations: vec![BlockerDeclaration {
                    blocker: reach,
                    attacker: flyer,
                }],
            },
        )
        .unwrap();
    assert_eq!(ok.combat.blockers.len(), 1);
    harness.shutdown();
}

#[test]
fn menace_requires_two_blockers_over_tcp() {
    let menace = ObjectId(808_001);
    let b1 = ObjectId(808_002);
    let b2 = ObjectId(808_003);
    let mut harness = LoopbackPodHarness::start_with_setup(
        HarnessConfig::four_humans(110),
        Some(Box::new(move |session| {
            session.engine_mut().register_card_in_zone(
                make_creature(
                    menace.0,
                    PlayerId(1),
                    "Menace Vanguard",
                    (4, 4),
                    &[KeywordAbility::Menace],
                    CommanderStatus::Standard,
                    SummoningSickness::Ready,
                ),
                ZoneKind::Battlefield,
                None,
            );
            session.engine_mut().register_card_in_zone(
                make_creature(
                    b1.0,
                    PlayerId(2),
                    "Blocker One",
                    (2, 2),
                    &[],
                    CommanderStatus::Standard,
                    SummoningSickness::Ready,
                ),
                ZoneKind::Battlefield,
                None,
            );
            session.engine_mut().register_card_in_zone(
                make_creature(
                    b2.0,
                    PlayerId(2),
                    "Blocker Two",
                    (2, 2),
                    &[],
                    CommanderStatus::Standard,
                    SummoningSickness::Ready,
                ),
                ZoneKind::Battlefield,
                None,
            );
        })),
    )
    .unwrap();
    harness.keep_all_human_hands().unwrap();
    advance_to_phase_tcp(&mut harness, Phase::Combat(CombatStep::DeclareAttackers));

    let _ = harness
        .send_command_expect_ok(
            0,
            ClientCommand::DeclareAttackers {
                declarations: vec![AttackerDeclaration {
                    attacker: menace,
                    defender: PlayerId(2),
                }],
            },
        )
        .unwrap();
    advance_to_phase_tcp(&mut harness, Phase::Combat(CombatStep::DeclareBlockers));
    let _ = harness
        .send_command_expect_ok(0, ClientCommand::PassPriority)
        .unwrap();

    // 1 blocker against Menace rejected.
    let err = harness
        .send_command_expect_reject(
            1,
            ClientCommand::DeclareBlockers {
                declarations: vec![BlockerDeclaration {
                    blocker: b1,
                    attacker: menace,
                }],
            },
        )
        .unwrap();
    assert!(
        err.to_lowercase().contains("menace") || err.contains("CR 702.111"),
        "got: {err}"
    );

    // 2 blockers against Menace accepted.
    let ok = harness
        .send_command_expect_ok(
            1,
            ClientCommand::DeclareBlockers {
                declarations: vec![
                    BlockerDeclaration {
                        blocker: b1,
                        attacker: menace,
                    },
                    BlockerDeclaration {
                        blocker: b2,
                        attacker: menace,
                    },
                ],
            },
        )
        .unwrap();
    assert_eq!(ok.combat.blockers.len(), 2);
    harness.shutdown();
}

#[test]
fn multi_opponent_combat_and_21_commander_damage_win() {
    let p1 = PlayerId(1);
    let cmd = ObjectId(809_002);
    let side_attacker = ObjectId(809_001);
    let mut harness = LoopbackPodHarness::start_with_setup(
        HarnessConfig::four_humans(111),
        Some(Box::new(move |session| {
            session.engine_mut().register_card_in_zone(
                make_creature(
                    cmd.0,
                    p1,
                    "Lethal Commander",
                    (21, 21),
                    &[],
                    CommanderStatus::Commander,
                    SummoningSickness::Ready,
                ),
                ZoneKind::Battlefield,
                None,
            );
            session.engine_mut().register_card_in_zone(
                make_creature(
                    side_attacker.0,
                    p1,
                    "Flanking Striker",
                    (5, 5),
                    &[],
                    CommanderStatus::Standard,
                    SummoningSickness::Ready,
                ),
                ZoneKind::Battlefield,
                None,
            );
            // Concede P3 and P4 setup later via TCP; keep all 4 alive for multi-opponent declare.
        })),
    )
    .unwrap();
    harness.keep_all_human_hands().unwrap();

    // Attack two different opponents in a single Declare Attackers step.
    advance_to_phase_tcp(&mut harness, Phase::Combat(CombatStep::DeclareAttackers));
    let atk_snap = harness
        .send_command_expect_ok(
            0,
            ClientCommand::DeclareAttackers {
                declarations: vec![
                    AttackerDeclaration {
                        attacker: cmd,
                        defender: PlayerId(2),
                    },
                    AttackerDeclaration {
                        attacker: side_attacker,
                        defender: PlayerId(3),
                    },
                ],
            },
        )
        .unwrap();
    assert_eq!(atk_snap.combat.attackers.len(), 2);

    // Resolve through combat damage with no blockers.
    advance_to_phase_tcp(&mut harness, Phase::Combat(CombatStep::CombatDamage));
    pass_priority_round_tcp(&mut harness);

    let after = harness.seat(0).unwrap().last_snapshot.as_ref().unwrap();
    let p2 = after
        .seats
        .iter()
        .find(|s| s.player == PlayerId(2))
        .unwrap();
    let p3 = after
        .seats
        .iter()
        .find(|s| s.player == PlayerId(3))
        .unwrap();
    assert_eq!(p3.life, 35, "second opponent takes 5 combat damage");
    assert!(
        matches!(p2.status, PlayerStatus::Lost(_)),
        "21 commander damage eliminates seat 1, got {:?}",
        p2.status
    );
    assert!(
        after
            .commander_damage_entries
            .iter()
            .any(|e| e.defender == PlayerId(2) && e.commander_object_id == cmd && e.damage >= 21)
    );

    // Eliminate P3 and P4 over TCP to verify MatchSummary reports 21 Commander Damage win!
    let _ = harness
        .send_command_expect_ok(2, ClientCommand::Concede)
        .unwrap();
    let _ = harness
        .send_command_expect_ok(3, ClientCommand::Concede)
        .unwrap();
    let end = harness.wait_for_game_over(0).unwrap();
    assert_eq!(
        end.session_phase,
        SessionPhase::GameOver { winner: Some(p1) }
    );
    harness
        .wait_until("match summary on seat 0", |h| {
            h.seat(0)
                .is_ok_and(|s| s.gui.screen == ArenaScreen::MatchSummary)
        })
        .unwrap();
    let summary = harness.seat(0).unwrap().gui.summary.as_ref().unwrap();
    assert_eq!(summary.winner_seat, 0);
    assert_eq!(summary.reason, "21 Commander Damage");
    harness.shutdown();
}

#[test]
fn strict_wire_redaction_four_humans_zero_leaks() {
    let mut harness = LoopbackPodHarness::start(HarnessConfig::four_humans(112)).unwrap();
    harness.keep_all_human_hands().unwrap();

    // Advance priority across two rounds so multiple per-seat snapshots fan out over TCP.
    pass_priority_round_tcp(&mut harness);
    pass_priority_round_tcp(&mut harness);

    let report = harness.audit_wire_redaction().unwrap();
    assert!(report.zero_hidden_info_leaks);
    assert_eq!(report.seats_audited, 4);
    assert!(report.snapshots_audited >= 12);
    assert!(report.max_snapshot_bytes < ef_arena_gui_e2e::DEFAULT_E2E_MAX_PAYLOAD_BYTES);
    harness.shutdown();
}

#[test]
fn strict_wire_redaction_after_mulligan_and_draw() {
    let mut harness = LoopbackPodHarness::start(HarnessConfig::four_humans(113)).unwrap();
    let _ = harness
        .send_command_expect_ok(0, ClientCommand::Mulligan)
        .unwrap();
    let _ = harness
        .send_command_expect_ok(2, ClientCommand::Mulligan)
        .unwrap();
    harness.keep_all_human_hands().unwrap();

    // Advance past Turn 1 into Turn 2 so Seat 1 draws a new hidden card.
    advance_to_phase_tcp(&mut harness, Phase::Ending(ef_mtg_rules::EndingStep::End));
    pass_priority_round_tcp(&mut harness);
    harness
        .wait_until("turn 2 reached", |h| {
            h.seat(1).is_ok_and(|s| {
                s.last_snapshot
                    .as_ref()
                    .is_some_and(|sn| sn.turn_number >= 2)
            })
        })
        .unwrap();

    let report = harness.audit_wire_redaction().unwrap();
    assert!(report.zero_hidden_info_leaks);
    assert!(report.snapshots_audited >= 16);
    harness.shutdown();
}

#[test]
fn mid_game_disconnect_rejects_wrong_token_and_recovers_exact_digest() {
    let l1 = ObjectId(810_001);
    let mut harness = LoopbackPodHarness::start_with_setup(
        HarnessConfig::four_humans(114),
        Some(Box::new(move |session| {
            session.engine_mut().register_card_in_zone(
                make_land(l1.0, PlayerId(1), "Reconnect Plains", vec![Color::White]),
                ZoneKind::Hand,
                Some(PlayerId(1)),
            );
        })),
    )
    .unwrap();
    harness.keep_all_human_hands().unwrap();
    let _ = harness
        .send_command_expect_ok(0, ClientCommand::PlayLand { object_id: l1 })
        .unwrap();
    harness
        .wait_until("seat 2 received land play snapshot", |h| {
            h.seat(2).is_ok_and(|s| {
                s.last_snapshot.as_ref().is_some_and(|sn| {
                    sn.seats
                        .iter()
                        .find(|p| p.player == PlayerId(1))
                        .is_some_and(|p| p.battlefield.iter().any(|c| c.object_id == l1))
                })
            })
        })
        .unwrap();

    let pre_digest = harness
        .seat(2)
        .unwrap()
        .last_snapshot
        .as_ref()
        .unwrap()
        .replay_digest;
    let (bad_err, catchup) = harness
        .disconnect_and_reconnect_seat(2, "0000_invalid_token_ffff")
        .unwrap();
    assert!(
        bad_err.to_lowercase().contains("token") || bad_err.to_lowercase().contains("invalid"),
        "expected token rejection, got: {bad_err}"
    );
    assert_eq!(catchup.replay_digest, pre_digest);
    assert_eq!(catchup.viewer, PlayerId(3));

    harness
        .wait_until("seat 0 observed peer disconnect & reconnect", |h| {
            h.seat(0)
                .is_ok_and(|s| s.peer_disconnects.contains(&2) && s.peer_reconnects.contains(&2))
        })
        .unwrap();
    assert!(
        harness
            .audit_wire_redaction()
            .unwrap()
            .zero_hidden_info_leaks
    );
    harness.shutdown();
}

#[test]
fn adversarial_corrupt_magic_checksum_and_oversize_frames_rejected() {
    let mut cfg = HarnessConfig::four_humans(115);
    cfg.max_payload_bytes = 256 * 1024;
    let mut harness = LoopbackPodHarness::start(cfg).unwrap();
    harness.keep_all_human_hands().unwrap();

    // 1. Corrupt magic frame.
    let err1 = harness
        .send_rogue_raw_bytes(b"NOPE_bad_magic_bytes_padded_to_36_bytes!!")
        .unwrap();
    assert!(matches!(err1, Some(WireMessage::Error { .. })));

    // 2. Checksum-tampered valid frame.
    let mut bad_crc = encode_raw_frame(
        SERVER_SEAT_ID,
        CHANNEL_CONTROL,
        1,
        0,
        br#"{"type":"ping","nonce":7}"#,
        4096,
    )
    .unwrap();
    *bad_crc.last_mut().unwrap() ^= 0xAA;
    let err2 = harness.send_rogue_raw_bytes(&bad_crc).unwrap();
    assert!(matches!(err2, Some(WireMessage::Error { .. })));

    // 3. Oversized payload declaration (> 256 KiB).
    let mut oversize = [0u8; HEADER_LEN];
    oversize[0..4].copy_from_slice(&FRAME_MAGIC);
    oversize[4..6].copy_from_slice(&PROTOCOL_VERSION.to_le_bytes());
    oversize[6] = SERVER_SEAT_ID;
    oversize[7] = CHANNEL_CONTROL;
    oversize[24..28].copy_from_slice(&((512 * 1024) as u32).to_le_bytes());
    let err3 = harness.send_rogue_raw_bytes(&oversize).unwrap();
    assert!(matches!(err3, Some(WireMessage::Error { .. })));

    assert!(harness.rejected_frame_count() >= 3);

    // Legitimate 4 seats finish cleanly!
    for seat in [1u8, 2, 3] {
        let _ = harness
            .send_command_expect_ok(seat, ClientCommand::Concede)
            .unwrap();
    }
    let end = harness.wait_for_game_over(0).unwrap();
    assert_eq!(
        end.session_phase,
        SessionPhase::GameOver {
            winner: Some(PlayerId(1))
        }
    );
    harness.shutdown();
}

#[test]
fn adversarial_wrong_protocol_version_and_spoofed_seat_rejected() {
    let mut harness = LoopbackPodHarness::start(HarnessConfig::four_humans(116)).unwrap();
    harness.keep_all_human_hands().unwrap();

    // Unsupported protocol version (99).
    let mut bad_ver = [0u8; HEADER_LEN];
    bad_ver[0..4].copy_from_slice(&FRAME_MAGIC);
    bad_ver[4..6].copy_from_slice(&99u16.to_le_bytes());
    bad_ver[6] = SERVER_SEAT_ID;
    bad_ver[7] = CHANNEL_CONTROL;
    let err1 = harness.send_rogue_raw_bytes(&bad_ver).unwrap();
    assert!(matches!(err1, Some(WireMessage::Error { .. })));

    // Pre-join frame spoofing seat header 2 instead of 0xFF.
    let join_payload = br#"{"type":"join","name":"Spoofer","deck_id":"astral_express"}"#;
    let mut spoof_hdr = ef_commander_tcp_net::FrameHeader {
        protocol_version: PROTOCOL_VERSION,
        seat_id: 2,
        channel_id: CHANNEL_CONTROL,
        seq: 1,
        ack: 0,
        payload_len: join_payload.len() as u32,
        checksum: 0,
    };
    spoof_hdr.checksum = compute_frame_checksum(&spoof_hdr, join_payload);
    let mut spoof_bytes = Vec::with_capacity(HEADER_LEN + join_payload.len());
    spoof_bytes.extend_from_slice(&spoof_hdr.to_bytes());
    spoof_bytes.extend_from_slice(join_payload);
    let err2 = harness.send_rogue_raw_bytes(&spoof_bytes).unwrap();
    assert!(matches!(err2, Some(WireMessage::Error { .. })));

    assert!(harness.rejected_frame_count() >= 2);
    assert_eq!(harness.connected_seat_count(), 4);
    harness.shutdown();
}

#[test]
fn one_human_three_bots_loopback_tcp_match_runs_to_completion() {
    let mut harness = LoopbackPodHarness::start(HarnessConfig::one_human_three_bots(117)).unwrap();
    harness.keep_all_human_hands().unwrap();

    // Bots automatically keep their mulligans and enter ActiveGame.
    let active = harness.wait_for_active_game(0).unwrap();
    assert_eq!(active.seats.len(), 4);
    assert_eq!(
        harness.seat(0).unwrap().gui.screen,
        ArenaScreen::LiveTabletop
    );

    // Conceding over TCP lets the 3 AI bots finish the match against each other cleanly.
    let _ = harness
        .send_command_expect_ok(0, ClientCommand::Concede)
        .unwrap();
    let end = harness
        .wait_until_timeout("bots finish 3-way match", Duration::from_secs(12), |h| {
            h.seat(0).is_ok_and(|s| {
                s.last_snapshot
                    .as_ref()
                    .is_some_and(|sn| matches!(sn.session_phase, SessionPhase::GameOver { .. }))
            })
        })
        .and_then(|()| harness.wait_for_game_over(0))
        .unwrap();

    assert!(matches!(end.session_phase, SessionPhase::GameOver { .. }));
    assert!(
        harness
            .audit_wire_redaction()
            .unwrap()
            .zero_hidden_info_leaks
    );
    harness.shutdown();
}

#[test]
fn gui_intent_roundtrip_and_rematch_readiness() {
    let l1 = ObjectId(812_001);
    let mut harness = LoopbackPodHarness::start_with_setup(
        HarnessConfig::four_humans(118),
        Some(Box::new(move |session| {
            session.engine_mut().register_card_in_zone(
                make_land(l1.0, PlayerId(1), "GUI Land", vec![Color::White]),
                ZoneKind::Hand,
                Some(PlayerId(1)),
            );
        })),
    )
    .unwrap();
    harness.keep_all_human_hands().unwrap();

    // Play land via ArenaGuiState reducer -> EmitIntent -> TCP -> Rules -> Snapshot -> GUI state.
    let _ = harness
        .dispatch_gui_input(0, ArenaUiInput::PlayLandFromHand { card_id: l1.0 })
        .unwrap();
    assert!(
        harness
            .seat(0)
            .unwrap()
            .gui
            .table
            .as_ref()
            .unwrap()
            .local_player
            .battlefield
            .iter()
            .any(|c| c.object_id == l1.0)
    );

    // Space hotkey passes priority over TCP.
    let _ = harness
        .dispatch_gui_input(0, ArenaUiInput::PressSpace)
        .unwrap();
    assert_eq!(
        harness
            .seat(0)
            .unwrap()
            .last_snapshot
            .as_ref()
            .unwrap()
            .priority_player,
        Some(PlayerId(2))
    );

    // Conceding via UI for seats 1..=3 finishes match and lands seat 0 on MatchSummary.
    for seat in [1u8, 2, 3] {
        let _ = harness
            .dispatch_gui_input(seat, ArenaUiInput::ClickConcede)
            .unwrap();
    }
    let _ = harness.wait_for_game_over(0).unwrap();
    harness
        .wait_until("all seats on MatchSummary", |h| {
            h.seats
                .iter()
                .all(|s| s.gui.screen == ArenaScreen::MatchSummary)
        })
        .unwrap();

    // Rematch transitions cleanly back to MultiplayerLobby.
    let _ = harness
        .dispatch_gui_input(0, ArenaUiInput::ClickRematch)
        .unwrap();
    assert_eq!(
        harness.seat(0).unwrap().gui.screen,
        ArenaScreen::MultiplayerLobby
    );
    harness.shutdown();
}

#[test]
fn showcase_report_passes_all_invariants_and_serializes_json() {
    let r1 = run_arena_gui_e2e_showcase();
    let r2 = run_arena_gui_e2e_showcase();
    assert_eq!(r1.outcome_digest, r2.outcome_digest);
    assert_eq!(r1.human_seats, 4);
    assert!(r1.redaction_verified);
    assert!(r1.reconnect_verified);
    assert!(r1.adversarial_frames_rejected);
    assert_eq!(r1.final_screen, ArenaScreen::MatchSummary);
    assert_eq!(r1.winner_seat, Some(0));
    assert!(r1.snapshots_audited >= 8);

    let json = run_arena_gui_e2e_showcase_json();
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed["redaction_verified"], serde_json::Value::Bool(true));
    assert_eq!(parsed["reconnect_verified"], serde_json::Value::Bool(true));
}
