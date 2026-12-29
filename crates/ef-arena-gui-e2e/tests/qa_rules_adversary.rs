//! Autonomous adversarial MTG Judge & QA playtester suite for the 4-player Commander engine.
//!
//! Drives real multi-turn loopback TCP matches (plus a spawned `ef-game-app --serve-pod` process)
//! to verify rules enforcement, hidden-information redaction, rejection toast quality, and
//! edge-case exploits across mulligans, mana/lands, commander tax, priority/stack, combat,
//! concession, post-game lockouts, and full 4-bot multi-deck stress games.

use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use ef_arena_gui_e2e::{HarnessConfig, LoopbackPodHarness};
use ef_arena_gui_state::ToastSeverity;
use ef_commander_live_session::{
    ClientCommand, CommanderLiveSession, DeckId, RedactedTableSnapshot, SeatConfig, SeatRole,
    SessionConfig, SessionPhase,
};
use ef_commander_tcp_net::{ClientNetEvent, LiveTcpClient};
use ef_mtg_rules::{
    AbilityEffectKind, ActionTarget, AttackerDeclaration, BeginningStep, BlockerDeclaration,
    CardDefId, CardKind, Color, ColorIdentity, CombatStep, CommanderStatus, KeywordAbility,
    LossReason, ManaCost, ManaSymbol, ObjectId, ObjectMetadata, Phase, PlayerId, PlayerStatus,
    SpellTiming, SummoningSickness, TargetRequirement, ZoneKind,
};

fn make_land(id: u64, owner: PlayerId, name: &str, colors: Vec<Color>) -> ObjectMetadata {
    ObjectMetadata {
        object_id: ObjectId(id),
        card_def_id: CardDefId::new(format!("qa_land_{id}")),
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
        types: vec!["Basic".to_owned(), "Land".to_owned()],
        color_identity: ColorIdentity::EMPTY,
    }
}

fn make_mana_dork(
    id: u64,
    owner: PlayerId,
    name: &str,
    colors: Vec<Color>,
    keywords: &[KeywordAbility],
    sickness: SummoningSickness,
) -> ObjectMetadata {
    ObjectMetadata {
        object_id: ObjectId(id),
        card_def_id: CardDefId::new(format!("qa_dork_{id}")),
        name: name.to_owned(),
        owner,
        controller: owner,
        kind: CardKind::Creature,
        timing: SpellTiming::Sorcery,
        mana_cost: ManaCost::new(vec![ManaSymbol::Generic(1)]),
        mana_production: colors,
        power_toughness: Some((1, 1)),
        keywords: keywords.iter().copied().collect(),
        commander_status: CommanderStatus::Standard,
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        abilities: Vec::new(),
        summoning_sickness: sickness,
        types: vec!["Creature".to_owned()],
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
        card_def_id: CardDefId::new(format!("qa_crea_{id}")),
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

fn make_spell(
    id: u64,
    owner: PlayerId,
    name: &str,
    kind: CardKind,
    cost: ManaCost,
    target_requirement: TargetRequirement,
    effect: AbilityEffectKind,
) -> ObjectMetadata {
    let timing = if kind == CardKind::Instant {
        SpellTiming::Instant
    } else {
        SpellTiming::Sorcery
    };
    ObjectMetadata {
        object_id: ObjectId(id),
        card_def_id: CardDefId::new(format!("qa_spell_{id}")),
        name: name.to_owned(),
        owner,
        controller: owner,
        kind,
        timing,
        mana_cost: cost,
        mana_production: Vec::new(),
        power_toughness: None,
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Standard,
        target_requirement,
        spell_effect: Some(effect),
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: vec![format!("{kind:?}")],
        color_identity: ColorIdentity::EMPTY,
    }
}

fn cost(generic: u32, colored: &[Color]) -> ManaCost {
    let mut symbols = Vec::new();
    if generic > 0 {
        symbols.push(ManaSymbol::Generic(generic));
    }
    for &c in colored {
        symbols.push(ManaSymbol::Colored(c));
    }
    ManaCost::new(symbols)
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

fn latest_snapshot_across_seats(harness: &mut LoopbackPodHarness) -> RedactedTableSnapshot {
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
    for _ in 0..24 {
        let current = latest_snapshot_across_seats(harness).phase;
        if current == target {
            sync_all_seats_to_latest(harness);
            return;
        }
        pass_priority_round_tcp(harness);
    }
    panic!("did not reach target phase {target:?}");
}

fn seat_total_card_count(session: &CommanderLiveSession, player: PlayerId) -> usize {
    let mut count = 0usize;
    for zone in session.engine().state.game.zones.values() {
        for &obj_id in zone.objects() {
            if session
                .engine()
                .state
                .objects
                .get(&obj_id)
                .is_some_and(|m| m.owner == player)
            {
                count += 1;
            }
        }
    }
    count
}

fn assert_all_cards_conserved(session: &CommanderLiveSession) {
    for pid in session.seat_ids() {
        let total = seat_total_card_count(session, pid);
        let is_alive = session
            .engine()
            .state
            .game
            .players
            .get(&pid)
            .is_some_and(|p| p.status == PlayerStatus::Active);
        if is_alive {
            assert_eq!(
                total, 100,
                "card conservation violated for active player {pid}: expected 100, found {total}"
            );
        } else {
            // Under CR 800.4a, owned permanents/stack items leave the game on elimination.
            assert!(
                total <= 100,
                "card conservation violated for eliminated player {pid}: expected <=100, found {total}"
            );
        }
    }
}

fn free_loopback_port() -> u16 {
    let listener = TcpListener::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0))
        .expect("bind ephemeral port");
    listener.local_addr().expect("local addr").port()
}

fn find_game_app_binary() -> Option<PathBuf> {
    if let Ok(explicit) = std::env::var("EF_GAME_APP_BIN") {
        let p = PathBuf::from(explicit);
        if p.is_file() {
            return Some(p);
        }
    }
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace_parent = manifest_dir.parent()?.parent()?.parent()?;
    let candidate = workspace_parent
        .join("target-g52-app")
        .join("debug")
        .join("ef-game-app");
    if candidate.is_file() {
        return Some(candidate);
    }
    None
}

// ============================================================================
// 1. LONDON MULLIGAN ABUSE MATRIX
// ============================================================================

#[test]
fn qa_mulligan_abuse_matrix() {
    let mut harness = LoopbackPodHarness::start_with_setup(
        HarnessConfig::four_humans(2001),
        Some(Box::new(|session| {
            // Put a known card in seat 1's library so we can try to bottom it illegally.
            let lib_card = make_land(810_001, PlayerId(1), "HiddenLibLand", vec![Color::White]);
            session.engine_mut().register_card_in_zone(
                lib_card,
                ZoneKind::Library,
                Some(PlayerId(1)),
            );
        })),
    )
    .unwrap();

    // Gameplay commands MUST be rejected during Mulligan phase.
    for bad_cmd in [
        ClientCommand::PassPriority,
        ClientCommand::PlayLand {
            object_id: ObjectId(1),
        },
        ClientCommand::DeclareAttackers {
            declarations: Vec::new(),
        },
        ClientCommand::DeclareBlockers {
            declarations: Vec::new(),
        },
    ] {
        let err = harness.send_command_expect_reject(0, bad_cmd).unwrap();
        assert!(
            err.to_lowercase().contains("mulligan") || err.contains("ActiveGame"),
            "unexpected rejection during mulligan: {err}"
        );
    }

    // First mulligan is free (bottom 0).
    let s0_m1 = harness
        .send_command_expect_ok(0, ClientCommand::Mulligan)
        .unwrap();
    let p1_m1 = s0_m1
        .seats
        .iter()
        .find(|s| s.player == PlayerId(1))
        .unwrap();
    assert_eq!(p1_m1.mulligans_taken, 1);
    assert_eq!(p1_m1.awaiting_bottom_count, 0);

    // Second mulligan requires bottom 1.
    let s0_m2 = harness
        .send_command_expect_ok(0, ClientCommand::Mulligan)
        .unwrap();
    let p1_m2 = s0_m2
        .seats
        .iter()
        .find(|s| s.player == PlayerId(1))
        .unwrap();
    assert_eq!(p1_m2.mulligans_taken, 2);
    assert_eq!(p1_m2.awaiting_bottom_count, 1);

    // Third mulligan requires bottom 2.
    let s0_m3 = harness
        .send_command_expect_ok(0, ClientCommand::Mulligan)
        .unwrap();
    let p1_m3 = s0_m3
        .seats
        .iter()
        .find(|s| s.player == PlayerId(1))
        .unwrap();
    assert_eq!(p1_m3.mulligans_taken, 3);
    assert_eq!(p1_m3.awaiting_bottom_count, 2);

    // Wrong bottom counts: 0, 1, 3.
    for ids in [
        Vec::new(),
        vec![s0_m3.viewer_hand[0].object_id],
        vec![
            s0_m3.viewer_hand[0].object_id,
            s0_m3.viewer_hand[1].object_id,
            s0_m3.viewer_hand[2].object_id,
        ],
    ] {
        let err = harness
            .send_command_expect_reject(
                0,
                ClientCommand::KeepHand {
                    bottom_card_ids: ids,
                },
            )
            .unwrap();
        assert!(err.contains("2"), "expected bottom count 2 in toast: {err}");
    }

    // Duplicate card ID in bottom selection ([c0, c0] when 2 distinct required).
    let dup = vec![
        s0_m3.viewer_hand[0].object_id,
        s0_m3.viewer_hand[0].object_id,
    ];
    let dup_err = harness
        .send_command_expect_reject(
            0,
            ClientCommand::KeepHand {
                bottom_card_ids: dup,
            },
        )
        .unwrap();
    assert!(
        dup_err.to_lowercase().contains("distinct"),
        "expected distinct requirement in toast: {dup_err}"
    );

    // Bottoming opponent's hand card, own library card, commander, and bogus ID.
    let opp_card = harness
        .seat(1)
        .unwrap()
        .last_snapshot
        .as_ref()
        .unwrap()
        .viewer_hand[0]
        .object_id;
    let cmd_id = s0_m3
        .seats
        .iter()
        .find(|s| s.player == PlayerId(1))
        .unwrap()
        .command_zone[0]
        .object_id;
    let valid_one = s0_m3.viewer_hand[0].object_id;
    for bad_id in [opp_card, ObjectId(810_001), cmd_id, ObjectId(999_999)] {
        let err = harness
            .send_command_expect_reject(
                0,
                ClientCommand::KeepHand {
                    bottom_card_ids: vec![valid_one, bad_id],
                },
            )
            .unwrap();
        assert!(
            err.to_lowercase().contains("hand") || err.contains("2"),
            "expected hand validation toast for {bad_id}: {err}"
        );
    }

    // Legal keep with 2 distinct cards from hand leaves 5 cards.
    let legal_bottom = vec![
        s0_m3.viewer_hand[0].object_id,
        s0_m3.viewer_hand[1].object_id,
    ];
    let kept = harness
        .send_command_expect_ok(
            0,
            ClientCommand::KeepHand {
                bottom_card_ids: legal_bottom,
            },
        )
        .unwrap();
    assert_eq!(kept.viewer_hand.len(), 5);

    // Mulligan after already keeping -> rejected.
    let err_mull_after = harness
        .send_command_expect_reject(0, ClientCommand::Mulligan)
        .unwrap();
    assert!(
        err_mull_after.to_lowercase().contains("already kept"),
        "unexpected mull-after-keep toast: {err_mull_after}"
    );

    // Double keep -> rejected.
    let err_double_keep = harness
        .send_command_expect_reject(
            0,
            ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            },
        )
        .unwrap();
    assert!(
        err_double_keep.to_lowercase().contains("already kept"),
        "unexpected double-keep toast: {err_double_keep}"
    );

    // Seat 1 mulligans 9 times -> awaiting_bottom_count capped at 7, can keep with 7 bottomed (0 in hand).
    let mut last_s1 = harness.seat(1).unwrap().last_snapshot.clone().unwrap();
    for _ in 0..9 {
        last_s1 = harness
            .send_command_expect_ok(1, ClientCommand::Mulligan)
            .unwrap();
    }
    let p2 = last_s1
        .seats
        .iter()
        .find(|s| s.player == PlayerId(2))
        .unwrap();
    assert_eq!(p2.awaiting_bottom_count, 7);
    let all_seven: Vec<ObjectId> = last_s1.viewer_hand.iter().map(|c| c.object_id).collect();
    assert_eq!(all_seven.len(), 7);
    let s1_kept = harness
        .send_command_expect_ok(
            1,
            ClientCommand::KeepHand {
                bottom_card_ids: all_seven,
            },
        )
        .unwrap();
    assert_eq!(s1_kept.viewer_hand.len(), 0);

    // Keep remaining seats to enter ActiveGame, then reject Mulligan/KeepHand in ActiveGame.
    for seat in [2u8, 3u8] {
        let _ = harness
            .send_command_expect_ok(
                seat,
                ClientCommand::KeepHand {
                    bottom_card_ids: Vec::new(),
                },
            )
            .unwrap();
    }
    let active = harness.wait_for_active_game(0).unwrap();
    assert_eq!(active.session_phase, SessionPhase::ActiveGame);

    let err_mull_active = harness
        .send_command_expect_reject(0, ClientCommand::Mulligan)
        .unwrap();
    assert!(err_mull_active.to_lowercase().contains("mulligan"));
    let err_keep_active = harness
        .send_command_expect_reject(
            0,
            ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            },
        )
        .unwrap();
    assert!(err_keep_active.to_lowercase().contains("mulligan"));

    // Verify zero leaks across all mulligan frames.
    assert!(
        harness
            .audit_wire_redaction()
            .unwrap()
            .zero_hidden_info_leaks
    );
    harness.shutdown();
}

// ============================================================================
// 2. MANA & LAND ABUSE MATRIX
// ============================================================================

#[test]
fn qa_mana_and_land_abuse_matrix() {
    let mut harness = LoopbackPodHarness::start_with_setup(
        HarnessConfig::four_humans(2002),
        Some(Box::new(|session| {
            let p1_l1 = make_land(820_001, PlayerId(1), "QaPlainsA", vec![Color::White]);
            let p1_l2 = make_land(820_002, PlayerId(1), "QaPlainsB", vec![Color::White]);
            let p2_l1 = make_land(820_003, PlayerId(2), "QaMountainOpp", vec![Color::Red]);
            let p2_bf_land = make_land(820_004, PlayerId(2), "QaOppFieldIsland", vec![Color::Blue]);
            let p1_sick_dork = make_mana_dork(
                820_005,
                PlayerId(1),
                "QaSickDork",
                vec![Color::Green],
                &[],
                SummoningSickness::Sick,
            );
            let p1_haste_dork = make_mana_dork(
                820_006,
                PlayerId(1),
                "QaHasteDork",
                vec![Color::Green],
                &[KeywordAbility::Haste],
                SummoningSickness::Sick,
            );
            let p1_bolt = make_spell(
                820_007,
                PlayerId(1),
                "QaExpensiveSpell",
                CardKind::Sorcery,
                cost(2, &[Color::White]),
                TargetRequirement::None,
                AbilityEffectKind::GainLife(3),
            );
            let p1_cheap_inst = make_spell(
                820_008,
                PlayerId(1),
                "QaCheapInstant",
                CardKind::Instant,
                cost(0, &[Color::White]),
                TargetRequirement::None,
                AbilityEffectKind::GainLife(1),
            );

            session
                .engine_mut()
                .register_card_in_zone(p1_l1, ZoneKind::Hand, Some(PlayerId(1)));
            session
                .engine_mut()
                .register_card_in_zone(p1_l2, ZoneKind::Hand, Some(PlayerId(1)));
            session
                .engine_mut()
                .register_card_in_zone(p2_l1, ZoneKind::Hand, Some(PlayerId(2)));
            session
                .engine_mut()
                .register_card_in_zone(p2_bf_land, ZoneKind::Battlefield, None);
            session
                .engine_mut()
                .register_card_in_zone(p1_sick_dork, ZoneKind::Battlefield, None);
            session
                .engine_mut()
                .register_card_in_zone(p1_haste_dork, ZoneKind::Battlefield, None);
            session
                .engine_mut()
                .register_card_in_zone(p1_bolt, ZoneKind::Hand, Some(PlayerId(1)));
            session.engine_mut().register_card_in_zone(
                p1_cheap_inst,
                ZoneKind::Hand,
                Some(PlayerId(1)),
            );
        })),
    )
    .unwrap();
    harness.keep_all_human_hands().unwrap();

    // Playing opponent's land -> rejected.
    let _ = harness
        .send_command_expect_reject(
            0,
            ClientCommand::PlayLand {
                object_id: ObjectId(820_003),
            },
        )
        .unwrap();

    // Playing a non-land card via PlayLand -> rejected.
    let _ = harness
        .send_command_expect_reject(
            0,
            ClientCommand::PlayLand {
                object_id: ObjectId(820_007),
            },
        )
        .unwrap();

    // Seat 1 plays land on opponent's (seat 0's) turn -> rejected.
    let _ = harness
        .send_command_expect_reject(
            1,
            ClientCommand::PlayLand {
                object_id: ObjectId(820_003),
            },
        )
        .unwrap();

    // Tapping opponent's land -> rejected (CR 108.4).
    let tap_opp_err = harness
        .send_command_expect_reject(
            0,
            ClientCommand::TapForMana {
                object_id: ObjectId(820_004),
                color: Color::Blue,
            },
        )
        .unwrap();
    assert!(
        tap_opp_err.contains("CR 108.4") || tap_opp_err.to_lowercase().contains("control"),
        "unexpected tap-opponent-land toast: {tap_opp_err}"
    );

    // Tapping summoning-sick mana dork without Haste -> rejected (CR 302.6).
    let dork_err = harness
        .send_command_expect_reject(
            0,
            ClientCommand::TapForMana {
                object_id: ObjectId(820_005),
                color: Color::Green,
            },
        )
        .unwrap();
    assert!(
        dork_err.contains("CR 302.6"),
        "unexpected dork toast: {dork_err}"
    );

    // Tapping summoning-sick mana dork WITH Haste -> allowed!
    let _ = harness
        .send_command_expect_ok(
            0,
            ClientCommand::TapForMana {
                object_id: ObjectId(820_006),
                color: Color::Green,
            },
        )
        .unwrap();

    // Play first land legally.
    let _ = harness
        .send_command_expect_ok(
            0,
            ClientCommand::PlayLand {
                object_id: ObjectId(820_001),
            },
        )
        .unwrap();

    // Play second land same turn (PrecombatMain) -> rejected (CR 305.2).
    let land2_err = harness
        .send_command_expect_reject(
            0,
            ClientCommand::PlayLand {
                object_id: ObjectId(820_002),
            },
        )
        .unwrap();
    assert!(
        land2_err.contains("CR 305.2") && land2_err.to_lowercase().contains("already played"),
        "unexpected 2nd land toast: {land2_err}"
    );
    assert!(
        harness
            .seat(0)
            .unwrap()
            .gui
            .toasts
            .iter()
            .any(|t| t.severity == ToastSeverity::RulesViolation)
    );

    // Tap land for wrong color (Plains for Blue) -> rejected (note misleading toast wording if CR 601.2c!).
    let wrong_color_err = harness
        .send_command_expect_reject(
            0,
            ClientCommand::TapForMana {
                object_id: ObjectId(820_001),
                color: Color::Blue,
            },
        )
        .unwrap();
    println!("[QA DIAGNOSTIC] Tap Plains for Blue toast: {wrong_color_err}");

    // Cast expensive spell without enough mana (only 1 G in pool, need 2W) -> rejected.
    let no_mana_err = harness
        .send_command_expect_reject(
            0,
            ClientCommand::CastSpell {
                object_id: ObjectId(820_007),
                targets: Vec::new(),
            },
        )
        .unwrap();
    assert!(
        no_mana_err.contains("CR 601.2f"),
        "unexpected mana toast: {no_mana_err}"
    );

    // AutoTapAndCast when still short mana -> rejected AND must NOT tap QaPlainsA!
    let auto_short_err = harness
        .send_command_expect_reject(
            0,
            ClientCommand::AutoTapAndCast {
                object_id: ObjectId(820_007),
                targets: Vec::new(),
                from_command_zone: false,
            },
        )
        .unwrap();
    assert!(auto_short_err.contains("CR 601.2f"));
    let snap_after_fail = harness.seat(0).unwrap().last_snapshot.clone().unwrap();
    let p1 = snap_after_fail
        .seats
        .iter()
        .find(|s| s.player == PlayerId(1))
        .unwrap();
    let plains = p1
        .battlefield
        .iter()
        .find(|c| c.object_id == ObjectId(820_001))
        .unwrap();
    assert!(
        !plains.tapped,
        "AutoTapAndCast must not leave lands tapped on failed cast"
    );

    // Tap QaPlainsA legally for White, then tapping it again -> rejected (AlreadyTapped).
    let _ = harness
        .send_command_expect_ok(
            0,
            ClientCommand::TapForMana {
                object_id: ObjectId(820_001),
                color: Color::White,
            },
        )
        .unwrap();
    let retap_err = harness
        .send_command_expect_reject(
            0,
            ClientCommand::TapForMana {
                object_id: ObjectId(820_001),
                color: Color::White,
            },
        )
        .unwrap();
    assert!(
        retap_err.to_lowercase().contains("already tapped"),
        "unexpected retap toast: {retap_err}"
    );

    // Advance to BeginningOfCombat WITHOUT spending the floating White mana -> pool MUST empty!
    advance_to_phase_tcp(&mut harness, Phase::Combat(CombatStep::BeginningOfCombat));
    let float_expired_err = harness
        .send_command_expect_reject(
            0,
            ClientCommand::CastSpell {
                object_id: ObjectId(820_008),
                targets: Vec::new(),
            },
        )
        .unwrap();
    assert!(
        float_expired_err.contains("CR 601.2f"),
        "floating mana should have emptied on step end, got: {float_expired_err}"
    );

    // Play land during combat -> rejected.
    let combat_land_err = harness
        .send_command_expect_reject(
            0,
            ClientCommand::PlayLand {
                object_id: ObjectId(820_002),
            },
        )
        .unwrap();
    assert!(combat_land_err.contains("CR 307.1"));

    // Play 2nd land during PostcombatMain -> STILL rejected (CR 305.2).
    advance_to_phase_tcp(&mut harness, Phase::PostcombatMain);
    let post_land_err = harness
        .send_command_expect_reject(
            0,
            ClientCommand::PlayLand {
                object_id: ObjectId(820_002),
            },
        )
        .unwrap();
    assert!(post_land_err.contains("CR 305.2"));

    harness.shutdown();
}

// ============================================================================
// 3. COMMANDER TAX & COMMAND ZONE ABUSE
// ============================================================================

#[test]
fn qa_commander_tax_and_command_zone_abuse() {
    let cmd_box = std::sync::Arc::new(std::sync::Mutex::new((ObjectId(0), ObjectId(0))));
    let cmd_box_hook = std::sync::Arc::clone(&cmd_box);

    let mut harness = LoopbackPodHarness::start_with_setup(
        HarnessConfig::four_humans(2003),
        Some(Box::new(move |session| {
            let p1_cmd = find_commander_id(session, PlayerId(1));
            let p2_cmd = find_commander_id(session, PlayerId(2));
            *cmd_box_hook.lock().unwrap() = (p1_cmd, p2_cmd);

            // Normalize seat 1's commander cost to 1W for exact tax math.
            if let Some(meta) = session.engine_mut().state.objects.get_mut(&p1_cmd) {
                meta.mana_cost = cost(1, &[Color::White]);
            }

            // Provide 6 mana lands + 2 instant kill spells (cost 0W? free so we isolate tax checks).
            for idx in 0..6u64 {
                let color = if idx == 0 { Color::White } else { Color::Blue };
                let land = make_land(
                    830_000 + idx,
                    PlayerId(1),
                    &format!("TaxLand{idx}"),
                    vec![color],
                );
                session
                    .engine_mut()
                    .register_card_in_zone(land, ZoneKind::Battlefield, None);
            }
            for idx in 0..2u64 {
                let kill = make_spell(
                    830_100 + idx,
                    PlayerId(1),
                    &format!("TaxKill{idx}"),
                    CardKind::Instant,
                    ManaCost::default(),
                    TargetRequirement::Creature,
                    AbilityEffectKind::DestroyTarget,
                );
                session
                    .engine_mut()
                    .register_card_in_zone(kill, ZoneKind::Hand, Some(PlayerId(1)));
            }
            // Non-commander spell in hand for misuse test.
            let hand_spell = make_spell(
                830_200,
                PlayerId(1),
                "HandNotCmd",
                CardKind::Instant,
                ManaCost::default(),
                TargetRequirement::None,
                AbilityEffectKind::GainLife(1),
            );
            session.engine_mut().register_card_in_zone(
                hand_spell,
                ZoneKind::Hand,
                Some(PlayerId(1)),
            );
            // Non-combat commander damage test: check commander_tracker unchanged.
            let burn = make_spell(
                830_201,
                PlayerId(1),
                "NonCombatCmdCheck",
                CardKind::Instant,
                ManaCost::default(),
                TargetRequirement::Opponent,
                AbilityEffectKind::DealDamage(5),
            );
            session
                .engine_mut()
                .register_card_in_zone(burn, ZoneKind::Hand, Some(PlayerId(1)));
        })),
    )
    .unwrap();
    harness.keep_all_human_hands().unwrap();

    let (p1_cmd, p2_cmd) = *cmd_box.lock().unwrap();

    // Casting another player's commander from command zone -> rejected (NotController).
    let steal_err = harness
        .send_command_expect_reject(
            0,
            ClientCommand::CastCommander {
                object_id: p2_cmd,
                targets: Vec::new(),
            },
        )
        .unwrap();
    assert!(
        steal_err.contains("CR 108.4") || steal_err.to_lowercase().contains("control"),
        "unexpected steal-commander toast: {steal_err}"
    );

    // Casting own commander via CastSpell (from_command_zone = false) -> rejected.
    let _ = harness
        .send_command_expect_reject(
            0,
            ClientCommand::CastSpell {
                object_id: p1_cmd,
                targets: Vec::new(),
            },
        )
        .unwrap();

    // Casting hand card via CastCommander (from_command_zone = true) -> rejected.
    let _ = harness
        .send_command_expect_reject(
            0,
            ClientCommand::CastCommander {
                object_id: ObjectId(830_200),
                targets: Vec::new(),
            },
        )
        .unwrap();

    // First cast at +0 tax (tap 1W + 1U = 2 mana).
    let _ = harness
        .send_command_expect_ok(
            0,
            ClientCommand::TapForMana {
                object_id: ObjectId(830_000),
                color: Color::White,
            },
        )
        .unwrap();
    let _ = harness
        .send_command_expect_ok(
            0,
            ClientCommand::TapForMana {
                object_id: ObjectId(830_001),
                color: Color::Blue,
            },
        )
        .unwrap();
    let _ = harness
        .send_command_expect_ok(
            0,
            ClientCommand::CastCommander {
                object_id: p1_cmd,
                targets: Vec::new(),
            },
        )
        .unwrap();
    pass_priority_round_tcp(&mut harness); // resolves onto battlefield

    // Kill commander #1 -> returns to command zone with +2 tax.
    let _ = harness
        .send_command_expect_ok(
            0,
            ClientCommand::CastSpell {
                object_id: ObjectId(830_100),
                targets: vec![ActionTarget::Permanent(p1_cmd)],
            },
        )
        .unwrap();
    pass_priority_round_tcp(&mut harness);

    // Advance to next own turn so lands untap cleanly.
    for _ in 0..4 {
        advance_to_phase_tcp(&mut harness, Phase::Ending(ef_mtg_rules::EndingStep::End));
        pass_priority_round_tcp(&mut harness);
        let snap = latest_snapshot_across_seats(&mut harness);
        if snap.active_player == PlayerId(1) {
            break;
        }
    }
    advance_to_phase_tcp(&mut harness, Phase::PrecombatMain);

    let snap_tax2 = latest_snapshot_across_seats(&mut harness);
    let p1_view = snap_tax2
        .seats
        .iter()
        .find(|s| s.player == PlayerId(1))
        .unwrap();
    assert_eq!(
        p1_view.commander_tax.get(&p1_cmd.0.to_string()).copied(),
        Some(2)
    );
    assert!(p1_view.command_zone.iter().any(|c| c.object_id == p1_cmd));

    // Attempt recast with ONLY base cost (1W + 1U) -> MUST reject with exact CR 903.8 +2 tax!
    let _ = harness
        .send_command_expect_ok(
            0,
            ClientCommand::TapForMana {
                object_id: ObjectId(830_000),
                color: Color::White,
            },
        )
        .unwrap();
    let _ = harness
        .send_command_expect_ok(
            0,
            ClientCommand::TapForMana {
                object_id: ObjectId(830_001),
                color: Color::Blue,
            },
        )
        .unwrap();
    let tax2_err = harness
        .send_command_expect_reject(
            0,
            ClientCommand::CastCommander {
                object_id: p1_cmd,
                targets: Vec::new(),
            },
        )
        .unwrap();
    assert!(
        tax2_err.contains("CR 903.8") && tax2_err.contains("+2"),
        "expected exact CR 903.8 +2 tax error, got: {tax2_err}"
    );

    // Pay +2 tax and recast legally.
    let _ = harness
        .send_command_expect_ok(
            0,
            ClientCommand::TapForMana {
                object_id: ObjectId(830_002),
                color: Color::Blue,
            },
        )
        .unwrap();
    let _ = harness
        .send_command_expect_ok(
            0,
            ClientCommand::TapForMana {
                object_id: ObjectId(830_003),
                color: Color::Blue,
            },
        )
        .unwrap();
    let _ = harness
        .send_command_expect_ok(
            0,
            ClientCommand::CastCommander {
                object_id: p1_cmd,
                targets: Vec::new(),
            },
        )
        .unwrap();
    pass_priority_round_tcp(&mut harness);

    // Kill commander #2 -> returns to command zone with +4 tax.
    let _ = harness
        .send_command_expect_ok(
            0,
            ClientCommand::CastSpell {
                object_id: ObjectId(830_101),
                targets: vec![ActionTarget::Permanent(p1_cmd)],
            },
        )
        .unwrap();
    pass_priority_round_tcp(&mut harness);

    // Advance to next own turn.
    for _ in 0..4 {
        advance_to_phase_tcp(&mut harness, Phase::Ending(ef_mtg_rules::EndingStep::End));
        pass_priority_round_tcp(&mut harness);
        let snap = latest_snapshot_across_seats(&mut harness);
        if snap.active_player == PlayerId(1) {
            break;
        }
    }
    advance_to_phase_tcp(&mut harness, Phase::PrecombatMain);

    let snap_tax4 = latest_snapshot_across_seats(&mut harness);
    let p1_view4 = snap_tax4
        .seats
        .iter()
        .find(|s| s.player == PlayerId(1))
        .unwrap();
    assert_eq!(
        p1_view4.commander_tax.get(&p1_cmd.0.to_string()).copied(),
        Some(4)
    );

    // Tap base + 2 (4 mana total, short of +4 tax total 6) -> MUST reject with CR 903.8 +4!
    for idx in 0..4u64 {
        let color = if idx == 0 { Color::White } else { Color::Blue };
        let _ = harness
            .send_command_expect_ok(
                0,
                ClientCommand::TapForMana {
                    object_id: ObjectId(830_000 + idx),
                    color,
                },
            )
            .unwrap();
    }
    let tax4_err = harness
        .send_command_expect_reject(
            0,
            ClientCommand::CastCommander {
                object_id: p1_cmd,
                targets: Vec::new(),
            },
        )
        .unwrap();
    assert!(
        tax4_err.contains("CR 903.8") && tax4_err.contains("+4"),
        "expected exact CR 903.8 +4 tax error, got: {tax4_err}"
    );

    // Pay final +2 generic and recast at +4 tax.
    for idx in 4..6u64 {
        let _ = harness
            .send_command_expect_ok(
                0,
                ClientCommand::TapForMana {
                    object_id: ObjectId(830_000 + idx),
                    color: Color::Blue,
                },
            )
            .unwrap();
    }
    let _ = harness
        .send_command_expect_ok(
            0,
            ClientCommand::CastCommander {
                object_id: p1_cmd,
                targets: Vec::new(),
            },
        )
        .unwrap();
    pass_priority_round_tcp(&mut harness);

    let after_recast4 = latest_snapshot_across_seats(&mut harness);
    assert!(
        after_recast4
            .seats
            .iter()
            .find(|s| s.player == PlayerId(1))
            .unwrap()
            .battlefield
            .iter()
            .any(|c| c.object_id == p1_cmd),
        "commander should be back on battlefield after paying +4 tax"
    );

    // Non-combat spell damage must NOT add to commander combat damage matrix.
    let _ = harness
        .send_command_expect_ok(
            0,
            ClientCommand::CastSpell {
                object_id: ObjectId(830_201),
                targets: vec![ActionTarget::Player(PlayerId(2))],
            },
        )
        .unwrap();
    pass_priority_round_tcp(&mut harness);
    let snap_burn = latest_snapshot_across_seats(&mut harness);
    assert_eq!(
        snap_burn
            .seats
            .iter()
            .find(|s| s.player == PlayerId(2))
            .unwrap()
            .life,
        35
    );
    assert!(snap_burn.commander_damage_entries.is_empty());

    harness.shutdown();
}

// ============================================================================
// 4. PRIORITY & LIFO STACK ABUSE
// ============================================================================

#[test]
fn qa_priority_and_lifo_stack_abuse() {
    let mut harness = LoopbackPodHarness::start_with_setup(
        HarnessConfig::four_humans(2004),
        Some(Box::new(|session| {
            // Seat 1 spells
            session.engine_mut().register_card_in_zone(
                make_spell(
                    840_001,
                    PlayerId(1),
                    "SorceryOne",
                    CardKind::Sorcery,
                    ManaCost::default(),
                    TargetRequirement::None,
                    AbilityEffectKind::GainLife(1),
                ),
                ZoneKind::Hand,
                Some(PlayerId(1)),
            );
            session.engine_mut().register_card_in_zone(
                make_spell(
                    840_002,
                    PlayerId(1),
                    "InstantOne",
                    CardKind::Instant,
                    ManaCost::default(),
                    TargetRequirement::None,
                    AbilityEffectKind::GainLife(10),
                ),
                ZoneKind::Hand,
                Some(PlayerId(1)),
            );
            session.engine_mut().register_card_in_zone(
                make_spell(
                    840_003,
                    PlayerId(1),
                    "OppTargetBurn",
                    CardKind::Instant,
                    ManaCost::default(),
                    TargetRequirement::Opponent,
                    AbilityEffectKind::DealDamage(3),
                ),
                ZoneKind::Hand,
                Some(PlayerId(1)),
            );
            session.engine_mut().register_card_in_zone(
                make_spell(
                    840_004,
                    PlayerId(1),
                    "KillCreature",
                    CardKind::Instant,
                    ManaCost::default(),
                    TargetRequirement::Creature,
                    AbilityEffectKind::DestroyTarget,
                ),
                ZoneKind::Hand,
                Some(PlayerId(1)),
            );
            // Seat 2 spells
            session.engine_mut().register_card_in_zone(
                make_spell(
                    840_011,
                    PlayerId(2),
                    "OppSorcery",
                    CardKind::Sorcery,
                    ManaCost::default(),
                    TargetRequirement::None,
                    AbilityEffectKind::GainLife(2),
                ),
                ZoneKind::Hand,
                Some(PlayerId(2)),
            );
            session.engine_mut().register_card_in_zone(
                make_creature(
                    840_012,
                    PlayerId(2),
                    "OppCreature",
                    (2, 2),
                    &[],
                    CommanderStatus::Standard,
                    SummoningSickness::Ready,
                ),
                ZoneKind::Hand,
                Some(PlayerId(2)),
            );
            session.engine_mut().register_card_in_zone(
                make_spell(
                    840_013,
                    PlayerId(2),
                    "OppInstantDmg",
                    CardKind::Instant,
                    ManaCost::default(),
                    TargetRequirement::Opponent,
                    AbilityEffectKind::DealDamage(4),
                ),
                ZoneKind::Hand,
                Some(PlayerId(2)),
            );
            // Seat 3 instant
            session.engine_mut().register_card_in_zone(
                make_spell(
                    840_021,
                    PlayerId(3),
                    "S3InstantHeal",
                    CardKind::Instant,
                    ManaCost::default(),
                    TargetRequirement::None,
                    AbilityEffectKind::GainLife(7),
                ),
                ZoneKind::Hand,
                Some(PlayerId(3)),
            );
            // Non-creature permanent (land) on battlefield for invalid Creature target test.
            session.engine_mut().register_card_in_zone(
                make_land(840_030, PlayerId(2), "NotACreatureLand", vec![Color::Red]),
                ZoneKind::Battlefield,
                None,
            );
        })),
    )
    .unwrap();
    harness.keep_all_human_hands().unwrap();

    // Seat 1 tries to pass priority out of turn -> rejected.
    let err_pass = harness
        .send_command_expect_reject(1, ClientCommand::PassPriority)
        .unwrap();
    assert!(err_pass.contains("CR 117.1"));

    // Seat 1 tries to cast instant without priority -> rejected.
    let err_inst_no_prio = harness
        .send_command_expect_reject(
            1,
            ClientCommand::CastSpell {
                object_id: ObjectId(840_013),
                targets: vec![ActionTarget::Player(PlayerId(1))],
            },
        )
        .unwrap();
    assert!(err_inst_no_prio.contains("CR 117.1"));

    // Invalid target checks: self for Opponent, land for Creature, empty targets, extra target.
    for bad_targets in [
        vec![ActionTarget::Player(PlayerId(1))],
        Vec::new(),
        vec![
            ActionTarget::Player(PlayerId(2)),
            ActionTarget::Player(PlayerId(3)),
        ],
    ] {
        let err = harness
            .send_command_expect_reject(
                0,
                ClientCommand::CastSpell {
                    object_id: ObjectId(840_003),
                    targets: bad_targets,
                },
            )
            .unwrap();
        assert!(
            err.contains("CR 601.2c"),
            "expected invalid target toast: {err}"
        );
    }
    let land_target_err = harness
        .send_command_expect_reject(
            0,
            ClientCommand::CastSpell {
                object_id: ObjectId(840_004),
                targets: vec![ActionTarget::Permanent(ObjectId(840_030))],
            },
        )
        .unwrap();
    assert!(land_target_err.contains("CR 601.2c"));

    // 3-deep LIFO stack:
    // Bottom: Seat 0 casts InstantOne (+10 life to P1)
    let _ = harness
        .send_command_expect_ok(
            0,
            ClientCommand::CastSpell {
                object_id: ObjectId(840_002),
                targets: Vec::new(),
            },
        )
        .unwrap();
    // Seat 0 tries casting a sorcery on top of a non-empty stack -> rejected (CR 307.1)!
    let sorc_stack_err = harness
        .send_command_expect_reject(
            0,
            ClientCommand::CastSpell {
                object_id: ObjectId(840_001),
                targets: Vec::new(),
            },
        )
        .unwrap();
    assert!(sorc_stack_err.contains("CR 307.1"));

    let _ = harness
        .send_command_expect_ok(0, ClientCommand::PassPriority)
        .unwrap();

    // Seat 1 now holds priority: sorcery & creature MUST be rejected!
    let opp_sorc_err = harness
        .send_command_expect_reject(
            1,
            ClientCommand::CastSpell {
                object_id: ObjectId(840_011),
                targets: Vec::new(),
            },
        )
        .unwrap();
    assert!(opp_sorc_err.contains("CR 307.1"));
    let opp_crea_err = harness
        .send_command_expect_reject(
            1,
            ClientCommand::CastSpell {
                object_id: ObjectId(840_012),
                targets: Vec::new(),
            },
        )
        .unwrap();
    assert!(opp_crea_err.contains("CR 307.1"));

    // Middle: Seat 1 responds with OppInstantDmg (4 dmg to P1).
    let _ = harness
        .send_command_expect_ok(
            1,
            ClientCommand::CastSpell {
                object_id: ObjectId(840_013),
                targets: vec![ActionTarget::Player(PlayerId(1))],
            },
        )
        .unwrap();
    let _ = harness
        .send_command_expect_ok(1, ClientCommand::PassPriority)
        .unwrap();

    // Top: Seat 2 responds with S3InstantHeal (+7 life to P3).
    let snap_stack = harness
        .send_command_expect_ok(
            2,
            ClientCommand::CastSpell {
                object_id: ObjectId(840_021),
                targets: Vec::new(),
            },
        )
        .unwrap();
    assert_eq!(snap_stack.stack_top_to_bottom.len(), 3);
    assert_eq!(snap_stack.stack_top_to_bottom[0].name, "S3InstantHeal");
    assert_eq!(snap_stack.stack_top_to_bottom[1].name, "OppInstantDmg");
    assert_eq!(snap_stack.stack_top_to_bottom[2].name, "InstantOne");

    // Resolve #1 (TOP = S3InstantHeal -> P3 becomes 47, P1 still 40).
    pass_priority_round_tcp(&mut harness);
    let r1 = latest_snapshot_across_seats(&mut harness);
    assert_eq!(r1.stack_top_to_bottom.len(), 2);
    assert_eq!(
        r1.seats
            .iter()
            .find(|s| s.player == PlayerId(3))
            .unwrap()
            .life,
        47
    );
    assert_eq!(
        r1.seats
            .iter()
            .find(|s| s.player == PlayerId(1))
            .unwrap()
            .life,
        40
    );

    // Resolve #2 (MIDDLE = OppInstantDmg -> P1 drops to 36).
    pass_priority_round_tcp(&mut harness);
    let r2 = latest_snapshot_across_seats(&mut harness);
    assert_eq!(r2.stack_top_to_bottom.len(), 1);
    assert_eq!(
        r2.seats
            .iter()
            .find(|s| s.player == PlayerId(1))
            .unwrap()
            .life,
        36
    );

    // Resolve #3 (BOTTOM = InstantOne -> P1 rises to 46).
    pass_priority_round_tcp(&mut harness);
    let r3 = latest_snapshot_across_seats(&mut harness);
    assert!(r3.stack_top_to_bottom.is_empty());
    assert_eq!(
        r3.seats
            .iter()
            .find(|s| s.player == PlayerId(1))
            .unwrap()
            .life,
        46
    );

    harness.shutdown();
}

// ============================================================================
// 5. COMBAT ABUSE MATRIX (INCL. 21 COMMANDER DAMAGE ELIMINATION)
// ============================================================================

#[test]
fn qa_combat_abuse_matrix() {
    let cmd_box = std::sync::Arc::new(std::sync::Mutex::new(ObjectId(0)));
    let cmd_box_hook = std::sync::Arc::clone(&cmd_box);

    let mut harness = LoopbackPodHarness::start_with_setup(
        HarnessConfig::four_humans(2005),
        Some(Box::new(move |session| {
            let p1_cmd = find_commander_id(session, PlayerId(1));
            *cmd_box_hook.lock().unwrap() = p1_cmd;
            // Place P1 commander directly on battlefield ready with 20 power to test 20 vs 21 lethal!
            let _ = session
                .engine_mut()
                .state
                .game
                .zones
                .values_mut()
                .find(|z| z.kind() == ZoneKind::Command)
                .map(|z| z.remove(p1_cmd));
            if let Some(meta) = session.engine_mut().state.objects.get_mut(&p1_cmd) {
                meta.power_toughness = Some((20, 20));
                meta.summoning_sickness = SummoningSickness::Ready;
                meta.keywords.clear();
            }
            let cmd_meta = session.engine().state.objects[&p1_cmd].clone();
            session
                .engine_mut()
                .register_card_in_zone(cmd_meta, ZoneKind::Battlefield, None);

            // P1 attackers: sick, haste, defender, flyer, menace, vigilance.
            for m in [
                make_creature(
                    850_001,
                    PlayerId(1),
                    "SickBear",
                    (2, 2),
                    &[],
                    CommanderStatus::Standard,
                    SummoningSickness::Sick,
                ),
                make_creature(
                    850_002,
                    PlayerId(1),
                    "HasteWolf",
                    (2, 2),
                    &[KeywordAbility::Haste],
                    CommanderStatus::Standard,
                    SummoningSickness::Sick,
                ),
                make_creature(
                    850_003,
                    PlayerId(1),
                    "WallGuard",
                    (0, 5),
                    &[KeywordAbility::Defender],
                    CommanderStatus::Standard,
                    SummoningSickness::Ready,
                ),
                make_creature(
                    850_004,
                    PlayerId(1),
                    "SkyDrake",
                    (2, 2),
                    &[KeywordAbility::Flying, KeywordAbility::Vigilance],
                    CommanderStatus::Standard,
                    SummoningSickness::Ready,
                ),
                make_creature(
                    850_005,
                    PlayerId(1),
                    "MenaceRaider",
                    (2, 2),
                    &[KeywordAbility::Menace],
                    CommanderStatus::Standard,
                    SummoningSickness::Ready,
                ),
                // P2 blockers
                make_creature(
                    850_011,
                    PlayerId(2),
                    "GroundChump",
                    (1, 1),
                    &[],
                    CommanderStatus::Standard,
                    SummoningSickness::Ready,
                ),
                make_creature(
                    850_012,
                    PlayerId(2),
                    "ReachArcher",
                    (1, 3),
                    &[KeywordAbility::Reach],
                    CommanderStatus::Standard,
                    SummoningSickness::Ready,
                ),
                make_creature(
                    850_013,
                    PlayerId(2),
                    "TappedGuy",
                    (1, 1),
                    &[],
                    CommanderStatus::Standard,
                    SummoningSickness::Ready,
                ),
                // P3 blocker (wrong defender for attacker aimed at P2!)
                make_creature(
                    850_021,
                    PlayerId(3),
                    "WrongSeatBlocker",
                    (2, 2),
                    &[],
                    CommanderStatus::Standard,
                    SummoningSickness::Ready,
                ),
            ] {
                session
                    .engine_mut()
                    .register_card_in_zone(m, ZoneKind::Battlefield, None);
            }
            if let Some(perm) = session
                .engine_mut()
                .state
                .game
                .permanents
                .get_mut(&ObjectId(850_013))
            {
                perm.tapped_state = ef_mtg_rules::TapState::Tapped;
            }
            // Raise P2 life to 80 so lethal check strictly verifies 21+ commander damage while life > 0.
            if let Some(p2) = session
                .engine_mut()
                .state
                .game
                .players
                .get_mut(&PlayerId(2))
            {
                p2.life = 80;
            }
        })),
    )
    .unwrap();
    harness.keep_all_human_hands().unwrap();
    let p1_cmd = *cmd_box.lock().unwrap();

    // Declare blockers out of phase -> rejected.
    let err_blk_phase = harness
        .send_command_expect_reject(
            1,
            ClientCommand::DeclareBlockers {
                declarations: Vec::new(),
            },
        )
        .unwrap();
    assert!(err_blk_phase.contains("CR 307.1"));

    advance_to_phase_tcp(&mut harness, Phase::Combat(CombatStep::DeclareAttackers));

    // Summoning-sick attacker without Haste -> rejected.
    let err_sick = harness
        .send_command_expect_reject(
            0,
            ClientCommand::DeclareAttackers {
                declarations: vec![AttackerDeclaration {
                    attacker: ObjectId(850_001),
                    defender: PlayerId(2),
                }],
            },
        )
        .unwrap();
    assert!(err_sick.contains("CR 302.6"));

    // Defender attacker -> rejected.
    let err_def = harness
        .send_command_expect_reject(
            0,
            ClientCommand::DeclareAttackers {
                declarations: vec![AttackerDeclaration {
                    attacker: ObjectId(850_003),
                    defender: PlayerId(2),
                }],
            },
        )
        .unwrap();
    assert!(err_def.contains("CR 508.1c"));

    // Attack self -> rejected.
    let _ = harness
        .send_command_expect_reject(
            0,
            ClientCommand::DeclareAttackers {
                declarations: vec![AttackerDeclaration {
                    attacker: ObjectId(850_002),
                    defender: PlayerId(1),
                }],
            },
        )
        .unwrap();

    // Attack with opponent's creature -> rejected.
    let _ = harness
        .send_command_expect_reject(
            0,
            ClientCommand::DeclareAttackers {
                declarations: vec![AttackerDeclaration {
                    attacker: ObjectId(850_011),
                    defender: PlayerId(2),
                }],
            },
        )
        .unwrap();

    // Duplicate attacker -> rejected.
    let _ = harness
        .send_command_expect_reject(
            0,
            ClientCommand::DeclareAttackers {
                declarations: vec![
                    AttackerDeclaration {
                        attacker: ObjectId(850_002),
                        defender: PlayerId(2),
                    },
                    AttackerDeclaration {
                        attacker: ObjectId(850_002),
                        defender: PlayerId(3),
                    },
                ],
            },
        )
        .unwrap();

    // Legal attack: Commander (20 dmg) + HasteWolf + SkyDrake (Flying+Vigilance) + MenaceRaider all at P2.
    // Give P2 extra life beforehand (test sets P2 life to 60 in setup) so 20 vs 21+ commander damage
    // is isolated strictly from 0-life SBA.
    let _ = harness
        .send_command_expect_ok(
            0,
            ClientCommand::DeclareAttackers {
                declarations: vec![
                    AttackerDeclaration {
                        attacker: p1_cmd,
                        defender: PlayerId(2),
                    },
                    AttackerDeclaration {
                        attacker: ObjectId(850_002),
                        defender: PlayerId(2),
                    },
                    AttackerDeclaration {
                        attacker: ObjectId(850_004),
                        defender: PlayerId(2),
                    },
                    AttackerDeclaration {
                        attacker: ObjectId(850_005),
                        defender: PlayerId(2),
                    },
                ],
            },
        )
        .unwrap();

    // Verify Vigilance attacker stayed untapped while non-Vigilance HasteWolf tapped!
    let snap_atk = latest_snapshot_across_seats(&mut harness);
    let p1_bf = &snap_atk
        .seats
        .iter()
        .find(|s| s.player == PlayerId(1))
        .unwrap()
        .battlefield;
    assert!(
        !p1_bf
            .iter()
            .find(|c| c.object_id == ObjectId(850_004))
            .unwrap()
            .tapped
    );
    assert!(
        p1_bf
            .iter()
            .find(|c| c.object_id == ObjectId(850_002))
            .unwrap()
            .tapped
    );

    advance_to_phase_tcp(&mut harness, Phase::Combat(CombatStep::DeclareBlockers));

    // P2 blocks flying with ground creature -> rejected (CR 509.1b).
    let err_fly = harness
        .send_command_expect_reject(
            1,
            ClientCommand::DeclareBlockers {
                declarations: vec![BlockerDeclaration {
                    blocker: ObjectId(850_011),
                    attacker: ObjectId(850_004),
                }],
            },
        )
        .unwrap();
    assert!(err_fly.contains("CR 509.1b"));

    // P2 blocks menace with 1 blocker -> rejected (CR 702.111b).
    let err_menace = harness
        .send_command_expect_reject(
            1,
            ClientCommand::DeclareBlockers {
                declarations: vec![BlockerDeclaration {
                    blocker: ObjectId(850_011),
                    attacker: ObjectId(850_005),
                }],
            },
        )
        .unwrap();
    assert!(err_menace.contains("CR 702.111b"));

    // P2 blocks with tapped creature -> rejected.
    let _ = harness
        .send_command_expect_reject(
            1,
            ClientCommand::DeclareBlockers {
                declarations: vec![BlockerDeclaration {
                    blocker: ObjectId(850_013),
                    attacker: ObjectId(850_002),
                }],
            },
        )
        .unwrap();

    // P3 tries to block attacker directed at P2 -> rejected.
    let _ = harness
        .send_command_expect_reject(
            2,
            ClientCommand::DeclareBlockers {
                declarations: vec![BlockerDeclaration {
                    blocker: ObjectId(850_021),
                    attacker: ObjectId(850_002),
                }],
            },
        )
        .unwrap();

    // Legal blocks: Reach blocks Flying, GroundChump chumps HasteWolf (leaves Commander unblocked for 20 dmg!).
    let _ = harness
        .send_command_expect_ok(
            1,
            ClientCommand::DeclareBlockers {
                declarations: vec![BlockerDeclaration {
                    blocker: ObjectId(850_012),
                    attacker: ObjectId(850_004),
                }],
            },
        )
        .unwrap();

    advance_to_phase_tcp(&mut harness, Phase::Combat(CombatStep::CombatDamage));
    let after_20 = latest_snapshot_across_seats(&mut harness);
    let p2_after_20 = after_20
        .seats
        .iter()
        .find(|s| s.player == PlayerId(2))
        .unwrap();
    // 20 commander damage MUST NOT kill P2!
    assert_eq!(p2_after_20.status, PlayerStatus::Active);
    assert_eq!(
        after_20
            .commander_damage_matrix
            .get(&format!("2:{}", p1_cmd.0))
            .copied(),
        Some(20)
    );

    // Advance back to P1's next turn and swing with Commander again for lethal (>=21).
    for _ in 0..4 {
        advance_to_phase_tcp(&mut harness, Phase::Ending(ef_mtg_rules::EndingStep::End));
        pass_priority_round_tcp(&mut harness);
        if latest_snapshot_across_seats(&mut harness).active_player == PlayerId(1) {
            break;
        }
    }
    advance_to_phase_tcp(&mut harness, Phase::Combat(CombatStep::DeclareAttackers));
    let _ = harness
        .send_command_expect_ok(
            0,
            ClientCommand::DeclareAttackers {
                declarations: vec![AttackerDeclaration {
                    attacker: p1_cmd,
                    defender: PlayerId(2),
                }],
            },
        )
        .unwrap();
    advance_to_phase_tcp(&mut harness, Phase::Combat(CombatStep::CombatDamage));

    let after_lethal = latest_snapshot_across_seats(&mut harness);
    let p2_dead = after_lethal
        .seats
        .iter()
        .find(|s| s.player == PlayerId(2))
        .unwrap();
    assert_eq!(
        p2_dead.status,
        PlayerStatus::Lost(LossReason::LethalCommanderDamage(p1_cmd))
    );
    assert_eq!(
        after_lethal
            .seats
            .iter()
            .find(|s| s.player == PlayerId(3))
            .unwrap()
            .status,
        PlayerStatus::Active
    );
    assert_eq!(
        after_lethal
            .seats
            .iter()
            .find(|s| s.player == PlayerId(4))
            .unwrap()
            .status,
        PlayerStatus::Active
    );
    assert_eq!(after_lethal.session_phase, SessionPhase::ActiveGame);

    harness.shutdown();
}

// ============================================================================
// 6. TARGETED RULES EXPLOIT PROBES (ASSERTING CORRECT MTG RULES)
// ============================================================================

#[test]
fn qa_probe_land_cannot_attack() {
    let mut harness = LoopbackPodHarness::start_with_setup(
        HarnessConfig::four_humans(2101),
        Some(Box::new(|session| {
            session.engine_mut().register_card_in_zone(
                make_land(860_001, PlayerId(1), "AttackingPlains", vec![Color::White]),
                ZoneKind::Battlefield,
                None,
            );
        })),
    )
    .unwrap();
    harness.keep_all_human_hands().unwrap();
    advance_to_phase_tcp(&mut harness, Phase::Combat(CombatStep::DeclareAttackers));

    let res = harness.send_command_expect_reject(
        0,
        ClientCommand::DeclareAttackers {
            declarations: vec![AttackerDeclaration {
                attacker: ObjectId(860_001),
                defender: PlayerId(2),
            }],
        },
    );
    harness.shutdown();
    assert!(
        res.is_ok(),
        "RULES BUG (CR 508.1a): Basic Land was ALLOWED to be declared as an attacker! err={res:?}"
    );
}

#[test]
fn qa_probe_land_cannot_block_immortally() {
    let mut harness = LoopbackPodHarness::start_with_setup(
        HarnessConfig::four_humans(2102),
        Some(Box::new(|session| {
            session.engine_mut().register_card_in_zone(
                make_creature(
                    861_001,
                    PlayerId(1),
                    "GiantBeater",
                    (10, 10),
                    &[],
                    CommanderStatus::Standard,
                    SummoningSickness::Ready,
                ),
                ZoneKind::Battlefield,
                None,
            );
            session.engine_mut().register_card_in_zone(
                make_land(
                    861_002,
                    PlayerId(2),
                    "ImmortalBlockerPlains",
                    vec![Color::White],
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
                    attacker: ObjectId(861_001),
                    defender: PlayerId(2),
                }],
            },
        )
        .unwrap();
    advance_to_phase_tcp(&mut harness, Phase::Combat(CombatStep::DeclareBlockers));

    let blk_result = harness.send_command_expect_reject(
        1,
        ClientCommand::DeclareBlockers {
            declarations: vec![BlockerDeclaration {
                blocker: ObjectId(861_002),
                attacker: ObjectId(861_001),
            }],
        },
    );
    if blk_result.is_err() {
        // Land was illegally allowed to block -- check if it even dies after taking 10 dmg!
        advance_to_phase_tcp(&mut harness, Phase::Combat(CombatStep::CombatDamage));
        let snap = latest_snapshot_across_seats(&mut harness);
        let p2_life = snap
            .seats
            .iter()
            .find(|s| s.player == PlayerId(2))
            .unwrap()
            .life;
        let land_survived = snap
            .seats
            .iter()
            .find(|s| s.player == PlayerId(2))
            .unwrap()
            .battlefield
            .iter()
            .any(|c| c.object_id == ObjectId(861_002));
        harness.shutdown();
        panic!(
            "RULES BUG (CR 509.1a): Basic Land blocked a 10/10 creature! p2_life={p2_life}, land_survived={land_survived}"
        );
    }
    harness.shutdown();
}

#[test]
fn qa_probe_double_declare_blockers_same_blocker_reuse() {
    let mut harness = LoopbackPodHarness::start_with_setup(
        HarnessConfig::four_humans(2103),
        Some(Box::new(|session| {
            for id in [862_001u64, 862_002u64] {
                session.engine_mut().register_card_in_zone(
                    make_creature(
                        id,
                        PlayerId(1),
                        &format!("Atk{id}"),
                        (3, 3),
                        &[],
                        CommanderStatus::Standard,
                        SummoningSickness::Ready,
                    ),
                    ZoneKind::Battlefield,
                    None,
                );
            }
            session.engine_mut().register_card_in_zone(
                make_creature(
                    862_010,
                    PlayerId(2),
                    "SingleBlocker",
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
                declarations: vec![
                    AttackerDeclaration {
                        attacker: ObjectId(862_001),
                        defender: PlayerId(2),
                    },
                    AttackerDeclaration {
                        attacker: ObjectId(862_002),
                        defender: PlayerId(2),
                    },
                ],
            },
        )
        .unwrap();
    advance_to_phase_tcp(&mut harness, Phase::Combat(CombatStep::DeclareBlockers));

    // First DeclareBlockers: SingleBlocker blocks Atk 1.
    let _ = harness
        .send_command_expect_ok(
            1,
            ClientCommand::DeclareBlockers {
                declarations: vec![BlockerDeclaration {
                    blocker: ObjectId(862_010),
                    attacker: ObjectId(862_001),
                }],
            },
        )
        .unwrap();

    // Second DeclareBlockers: REUSE SingleBlocker to block Atk 2!
    let second = harness.send_command_expect_reject(
        1,
        ClientCommand::DeclareBlockers {
            declarations: vec![BlockerDeclaration {
                blocker: ObjectId(862_010),
                attacker: ObjectId(862_002),
            }],
        },
    );
    harness.shutdown();
    assert!(
        second.is_ok(),
        "RULES BUG (CR 509.1a): Defender called DeclareBlockers twice and reused the SAME blocker on TWO attackers! err={second:?}"
    );
}

#[test]
fn qa_probe_double_declare_attackers_redeclare_exploit() {
    let mut harness = LoopbackPodHarness::start_with_setup(
        HarnessConfig::four_humans(2104),
        Some(Box::new(|session| {
            session.engine_mut().register_card_in_zone(
                make_creature(
                    863_001,
                    PlayerId(1),
                    "TapVictim",
                    (4, 4),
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
                    attacker: ObjectId(863_001),
                    defender: PlayerId(2),
                }],
            },
        )
        .unwrap();

    // Second DeclareAttackers with empty list erases attackers after TapVictim already tapped!
    let second = harness.send_command_expect_reject(
        0,
        ClientCommand::DeclareAttackers {
            declarations: Vec::new(),
        },
    );
    let snap = latest_snapshot_across_seats(&mut harness);
    let tapped = snap
        .seats
        .iter()
        .find(|s| s.player == PlayerId(1))
        .unwrap()
        .battlefield
        .iter()
        .find(|c| c.object_id == ObjectId(863_001))
        .unwrap()
        .tapped;
    let attacker_count = snap.combat.attackers.len();
    harness.shutdown();
    assert!(
        second.is_ok(),
        "RULES BUG (CR 508.1): Active player called DeclareAttackers twice! attacker_count={attacker_count}, TapVictim.tapped={tapped}"
    );
}

#[test]
fn qa_probe_sba_eliminated_player_priority_deadlock() {
    let mut harness = LoopbackPodHarness::start_with_setup(
        HarnessConfig::four_humans(2105),
        Some(Box::new(|session| {
            if let Some(p2) = session
                .engine_mut()
                .state
                .game
                .players
                .get_mut(&PlayerId(2))
            {
                p2.life = 3;
            }
            // Seat 2 (Player 2) has a lethal burn spell targeting self (Wait: use AnyPlayer) to die while holding priority!
            session.engine_mut().register_card_in_zone(
                make_spell(
                    864_001,
                    PlayerId(2),
                    "SelfLethalInstant",
                    CardKind::Instant,
                    ManaCost::default(),
                    TargetRequirement::AnyPlayer,
                    AbilityEffectKind::DealDamage(5),
                ),
                ZoneKind::Hand,
                Some(PlayerId(2)),
            );
            // Actually even simpler: P1 casts a lethal instant targeting P2 and resolves it while P2 passes.
            session.engine_mut().register_card_in_zone(
                make_spell(
                    864_002,
                    PlayerId(1),
                    "FinishP2",
                    CardKind::Instant,
                    ManaCost::default(),
                    TargetRequirement::AnyPlayer,
                    AbilityEffectKind::DealDamage(5),
                ),
                ZoneKind::Hand,
                Some(PlayerId(1)),
            );
            // Put a P2 creature on battlefield to also verify CR 800.4a cleanup!
            session.engine_mut().register_card_in_zone(
                make_creature(
                    864_010,
                    PlayerId(2),
                    "P2GhostCreature",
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

    // P1 passes priority to P2 so P2 holds priority on P1's turn.
    let _ = harness
        .send_command_expect_ok(0, ClientCommand::PassPriority)
        .unwrap();
    let _ = harness
        .send_command_expect_ok(
            1,
            ClientCommand::CastSpell {
                object_id: ObjectId(864_001),
                targets: vec![ActionTarget::Player(PlayerId(2))],
            },
        )
        .unwrap();
    // All pass -> resolves while P2 is dead; check P2's permanents & priority holder!
    let _ = harness
        .send_command_expect_ok(1, ClientCommand::PassPriority)
        .unwrap();
    let _ = harness
        .send_command_expect_ok(2, ClientCommand::PassPriority)
        .unwrap();
    let _ = harness
        .send_command_expect_ok(3, ClientCommand::PassPriority)
        .unwrap();
    let _ = harness
        .send_command_expect_ok(0, ClientCommand::PassPriority)
        .unwrap();

    let snap = latest_snapshot_across_seats(&mut harness);
    let p2 = snap.seats.iter().find(|s| s.player == PlayerId(2)).unwrap();
    assert_eq!(p2.status, PlayerStatus::Lost(LossReason::ZeroOrLessLife));
    let ghost_left = p2
        .battlefield
        .iter()
        .any(|c| c.object_id == ObjectId(864_010));
    harness.shutdown();
    assert!(
        !ghost_left,
        "RULES BUG (CR 800.4a): Eliminated player P2 (0 life SBA) STILL has permanents on the battlefield (P2GhostCreature)!"
    );
}

#[test]
fn qa_probe_turn1_starting_player_draw_cr_103_8a() {
    let mut harness = LoopbackPodHarness::start(HarnessConfig::four_humans(2106)).unwrap();
    harness.keep_all_human_hands().unwrap();
    let snap = latest_snapshot_across_seats(&mut harness);
    let p1 = snap.seats.iter().find(|s| s.player == PlayerId(1)).unwrap();
    let hand_count = p1.hand_count;
    let phase = snap.phase;
    harness.shutdown();
    assert_eq!(
        hand_count, 8,
        "RULES DEVIATION (CR 103.8a / CR 903.11): In 4-player Commander the starting player draws on Turn 1 (expected 8 cards in hand, got {hand_count} at phase {phase:?})"
    );
}

#[test]
fn qa_probe_non_defender_declare_blockers_bypass() {
    let mut harness = LoopbackPodHarness::start_with_setup(
        HarnessConfig::four_humans(2107),
        Some(Box::new(|session| {
            session.engine_mut().register_card_in_zone(
                make_creature(
                    865_001,
                    PlayerId(1),
                    "P1Attacker",
                    (3, 3),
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
                    attacker: ObjectId(865_001),
                    defender: PlayerId(2),
                }],
            },
        )
        .unwrap();
    advance_to_phase_tcp(&mut harness, Phase::Combat(CombatStep::DeclareBlockers));

    // P3 (NOT being attacked and NOT holding priority) tries to call DeclareBlockers!
    let res = harness.send_command_expect_reject(
        2,
        ClientCommand::DeclareBlockers {
            declarations: Vec::new(),
        },
    );
    harness.shutdown();
    assert!(
        res.is_ok(),
        "RULES BUG (CR 509.1): Non-defending player P3 out of priority was allowed to submit DeclareBlockers! err={res:?}"
    );
}

#[test]
fn qa_probe_active_player_sba_death_mid_combat_resets_phase() {
    let mut harness = LoopbackPodHarness::start_with_setup(
        HarnessConfig::four_humans(2108),
        Some(Box::new(|session| {
            if let Some(p1) = session
                .engine_mut()
                .state
                .game
                .players
                .get_mut(&PlayerId(1))
            {
                p1.life = 2;
            }
            session.engine_mut().register_card_in_zone(
                make_creature(
                    866_001,
                    PlayerId(1),
                    "P1Attacker",
                    (3, 3),
                    &[],
                    CommanderStatus::Standard,
                    SummoningSickness::Ready,
                ),
                ZoneKind::Battlefield,
                None,
            );
            session.engine_mut().register_card_in_zone(
                make_spell(
                    866_002,
                    PlayerId(1),
                    "SelfBurnMidCombat",
                    CardKind::Instant,
                    ManaCost::default(),
                    TargetRequirement::AnyPlayer,
                    AbilityEffectKind::DealDamage(5),
                ),
                ZoneKind::Hand,
                Some(PlayerId(1)),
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
                    attacker: ObjectId(866_001),
                    defender: PlayerId(2),
                }],
            },
        )
        .unwrap();
    let _ = harness
        .send_command_expect_ok(
            0,
            ClientCommand::CastSpell {
                object_id: ObjectId(866_002),
                targets: vec![ActionTarget::Player(PlayerId(1))],
            },
        )
        .unwrap();
    pass_priority_round_tcp(&mut harness);

    let snap = latest_snapshot_across_seats(&mut harness);
    let active_after = snap.active_player;
    let phase_after = snap.phase;
    let stale_attackers = snap.combat.attackers.len();
    harness.shutdown();
    assert!(
        stale_attackers == 0 && phase_after != Phase::Combat(CombatStep::DeclareAttackers),
        "RULES BUG (CR 800.4a / turn rollover): Active player P1 died mid-combat; next active is {active_after:?}, but phase stayed {phase_after:?} with stale_attackers={stale_attackers}"
    );
}

// ============================================================================
// 7. DEEP WIRE HIDDEN-INFO REDACTION AUDIT
// ============================================================================

#[test]
fn qa_wire_hidden_info_redaction_deep_audit() {
    let mut harness = LoopbackPodHarness::start_with_setup(
        HarnessConfig::four_humans(2201),
        Some(Box::new(|session| {
            // Put uniquely named secret cards in each seat's hand and library.
            for seat in 1..=4u32 {
                let pid = PlayerId(seat);
                let hand_secret = make_spell(
                    870_000 + u64::from(seat),
                    pid,
                    &format!("TOPSECRET_HAND_SEAT_{seat}_ZZQ"),
                    CardKind::Instant,
                    ManaCost::default(),
                    TargetRequirement::None,
                    AbilityEffectKind::DrawCards(1),
                );
                let lib_secret = make_spell(
                    870_100 + u64::from(seat),
                    pid,
                    &format!("TOPSECRET_LIB_SEAT_{seat}_XXY"),
                    CardKind::Sorcery,
                    ManaCost::default(),
                    TargetRequirement::None,
                    AbilityEffectKind::GainLife(1),
                );
                session
                    .engine_mut()
                    .register_card_in_zone(hand_secret, ZoneKind::Hand, Some(pid));
                session.engine_mut().register_card_in_zone(
                    lib_secret,
                    ZoneKind::Library,
                    Some(pid),
                );
            }
        })),
    )
    .unwrap();

    // Free mulligan for seat 0, paid London mulligan for seat 1.
    let _ = harness
        .send_command_expect_ok(0, ClientCommand::Mulligan)
        .unwrap();
    let _ = harness
        .send_command_expect_ok(1, ClientCommand::Mulligan)
        .unwrap();
    let s1_m2 = harness
        .send_command_expect_ok(1, ClientCommand::Mulligan)
        .unwrap();
    let s1_bottom = vec![s1_m2.viewer_hand[0].object_id];
    let _ = harness
        .send_command_expect_ok(
            0,
            ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            },
        )
        .unwrap();
    let _ = harness
        .send_command_expect_ok(
            1,
            ClientCommand::KeepHand {
                bottom_card_ids: s1_bottom,
            },
        )
        .unwrap();
    for seat in [2u8, 3u8] {
        let _ = harness
            .send_command_expect_ok(
                seat,
                ClientCommand::KeepHand {
                    bottom_card_ids: Vec::new(),
                },
            )
            .unwrap();
    }
    let _ = harness.wait_for_active_game(0).unwrap();

    // Advance into Turn 2 so draw step triggers, then disconnect/reconnect seat 2.
    advance_to_phase_tcp(&mut harness, Phase::Ending(ef_mtg_rules::EndingStep::End));
    pass_priority_round_tcp(&mut harness);
    advance_to_phase_tcp(&mut harness, Phase::Beginning(BeginningStep::Draw));
    let _ = harness
        .disconnect_and_reconnect_seat(2, "wrong-secret-token")
        .unwrap();

    // Run standard harness redaction audit.
    let report = harness.audit_wire_redaction().unwrap();
    assert!(report.zero_hidden_info_leaks);
    assert!(report.snapshots_audited >= 20);

    // Extra deep sniff across EVERY historical raw JSON frame for secret tokens & library order!
    for sc in &harness.seats {
        let viewer_num = sc.player_id.0;
        for (frame_idx, raw) in sc.raw_snapshots.iter().enumerate() {
            let val: serde_json::Value = serde_json::from_str(raw).unwrap();
            let parsed: RedactedTableSnapshot = serde_json::from_value(val).unwrap();
            assert_eq!(parsed.viewer, sc.player_id);

            let public_names: BTreeSet<&str> = parsed
                .seats
                .iter()
                .flat_map(|s| {
                    s.battlefield
                        .iter()
                        .chain(&s.graveyard)
                        .chain(&s.command_zone)
                })
                .chain(&parsed.exile_zone)
                .map(|c| c.name.as_str())
                .collect();

            for other in 1..=4u32 {
                if other == viewer_num {
                    // Own secret library card must NOT appear anywhere in raw JSON unless drawn into hand or public.
                    let own_lib_tok = format!("TOPSECRET_LIB_SEAT_{other}_XXY");
                    let in_own_hand = parsed.viewer_hand.iter().any(|c| c.name == own_lib_tok);
                    if !in_own_hand && !public_names.contains(own_lib_tok.as_str()) {
                        assert!(
                            !raw.contains(&own_lib_tok),
                            "seat {} frame #{frame_idx} leaked OWN library card `{own_lib_tok}`!",
                            sc.seat
                        );
                    }
                    continue;
                }
                let other_hand_tok = format!("TOPSECRET_HAND_SEAT_{other}_ZZQ");
                let other_lib_tok = format!("TOPSECRET_LIB_SEAT_{other}_XXY");
                if !public_names.contains(other_hand_tok.as_str()) {
                    assert!(
                        !raw.contains(&other_hand_tok),
                        "seat {} frame #{frame_idx} leaked opponent {other} hand `{other_hand_tok}`!",
                        sc.seat
                    );
                }
                if !public_names.contains(other_lib_tok.as_str()) {
                    assert!(
                        !raw.contains(&other_lib_tok),
                        "seat {} frame #{frame_idx} leaked opponent {other} library `{other_lib_tok}`!",
                        sc.seat
                    );
                }
            }
        }
    }

    harness.shutdown();
}

// ============================================================================
// 8. CONCEDE & POST-GAME ABUSE
// ============================================================================

#[test]
fn qa_concede_and_post_game_abuse() {
    let mut harness = LoopbackPodHarness::start_with_setup(
        HarnessConfig::four_humans(2301),
        Some(Box::new(|session| {
            // Give seat 2 (Player 2) a battlefield creature to verify CR 800.4a removal on concede.
            session.engine_mut().register_card_in_zone(
                make_creature(
                    880_001,
                    PlayerId(2),
                    "DepartingKnight",
                    (3, 3),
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

    // Seat 0, 1, 2 keep; Seat 3 concedes DURING Mulligan -> transitions cleanly to ActiveGame!
    for seat in [0u8, 1u8, 2u8] {
        let _ = harness
            .send_command_expect_ok(
                seat,
                ClientCommand::KeepHand {
                    bottom_card_ids: Vec::new(),
                },
            )
            .unwrap();
    }
    let after_mull_concede = harness
        .send_command_expect_ok(3, ClientCommand::Concede)
        .unwrap();
    assert_eq!(after_mull_concede.session_phase, SessionPhase::ActiveGame);

    // Conceded seat 3 tries to concede again and send game commands -> ALL rejected as eliminated!
    for cmd in [
        ClientCommand::Concede,
        ClientCommand::PassPriority,
        ClientCommand::Mulligan,
        ClientCommand::KeepHand {
            bottom_card_ids: Vec::new(),
        },
        ClientCommand::PlayLand {
            object_id: ObjectId(1),
        },
        ClientCommand::DeclareAttackers {
            declarations: Vec::new(),
        },
        ClientCommand::DeclareBlockers {
            declarations: Vec::new(),
        },
    ] {
        let err = harness.send_command_expect_reject(3, cmd).unwrap();
        assert!(
            err.to_lowercase().contains("eliminated"),
            "expected eliminated rejection for seat 3, got: {err}"
        );
    }

    // Seat 1 concedes during ActiveGame -> DepartingKnight MUST leave battlefield (CR 800.4a).
    let after_s1_concede = harness
        .send_command_expect_ok(1, ClientCommand::Concede)
        .unwrap();
    assert!(
        !after_s1_concede
            .seats
            .iter()
            .find(|s| s.player == PlayerId(2))
            .unwrap()
            .battlefield
            .iter()
            .any(|c| c.object_id == ObjectId(880_001)),
        "conceded seat's permanent must leave the battlefield (CR 800.4a)"
    );

    // Seat 2 concedes -> Seat 0 MUST win immediately!
    let final_snap = harness
        .send_command_expect_ok(2, ClientCommand::Concede)
        .unwrap();
    assert_eq!(
        final_snap.session_phase,
        SessionPhase::GameOver {
            winner: Some(PlayerId(1))
        }
    );
    assert_eq!(final_snap.winner, Some(PlayerId(1)));

    // Post-game: winner & losers CANNOT submit game actions -> GameAlreadyOver.
    for seat in [0u8, 1u8] {
        let err = harness
            .send_command_expect_reject(seat, ClientCommand::PassPriority)
            .unwrap();
        assert!(
            err.to_lowercase().contains("already over"),
            "expected GameAlreadyOver toast for seat {seat}, got: {err}"
        );
    }

    // Empty emote rejected; valid emote allowed even post-game.
    let empty_err = harness
        .send_command_expect_reject(
            0,
            ClientCommand::ChatEmote {
                emote_id: "   ".to_owned(),
                message: "gg".to_owned(),
            },
        )
        .unwrap();
    assert!(empty_err.to_lowercase().contains("empty"));
    let emote_ok = harness
        .send_command_expect_ok(
            0,
            ClientCommand::ChatEmote {
                emote_id: "gg".to_owned(),
                message: "Well played!".to_owned(),
            },
        )
        .unwrap();
    assert!(
        emote_ok
            .recent_emotes
            .iter()
            .any(|e| e.message == "Well played!")
    );

    harness.shutdown();
}

// ============================================================================
// 9. FULL 4-BOT MULTI-DECK STRESS PLAYTEST (ALL 4 DECKS)
// ============================================================================

#[test]
fn qa_four_full_bot_games_all_decks() {
    let base_decks = [
        DeckId::AstralExpress,
        DeckId::BelobogCitadel,
        DeckId::XianzhouLuofu,
        DeckId::PenaconyReverie,
    ];

    for game_idx in 0..4usize {
        let seats: Vec<SeatConfig> = (0..4usize)
            .map(|slot| SeatConfig {
                seat: PlayerId(slot as u32 + 1),
                display_name: format!("Bot-{slot}"),
                role: SeatRole::Bot,
                deck: base_decks[(slot + game_idx) % 4],
            })
            .collect();
        let seed = 9000 + game_idx as u64 * 17;
        let mut session = CommanderLiveSession::new(SessionConfig::new(seed, seats)).unwrap();
        assert_all_cards_conserved(&session);

        let steps = session.run_bots_until_human_or_end(25_000).unwrap();
        assert!(
            session.is_game_over(),
            "game #{game_idx} (seed={seed}, lead deck={:?}) did not finish within 25_000 bot steps (turn={}, phase={:?}, steps={steps})",
            base_decks[game_idx],
            session.turn_number(),
            session.phase()
        );
        let winner = session.winner();
        assert!(
            winner.is_some(),
            "game #{game_idx} ended without a valid winner"
        );
        assert!(
            matches!(session.session_phase(), SessionPhase::GameOver { winner: w } if w == winner)
        );
        assert_all_cards_conserved(&session);
        println!(
            "[QA STRESS] game #{game_idx} lead={:?} seed={seed} finished in {steps} steps, {} turns, winner={winner:?}",
            base_decks[game_idx],
            session.turn_number()
        );
    }
}

// ============================================================================
// 10. REAL SPAWNED `ef-game-app --serve-pod` LIVE TCP SMOKE
// ============================================================================

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn qa_real_serve_pod_binary_live_tcp_rules_check() {
    let Some(bin) = find_game_app_binary() else {
        println!("[QA SKIP] ef-game-app binary not present at expected target-g52-app path");
        return;
    };

    let port = free_loopback_port();
    let bind_str = format!("127.0.0.1:{port}");
    let child = Command::new(&bin)
        .args(["--serve-pod", &bind_str, "--seats", "4", "--bots", "3"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn ef-game-app --serve-pod");
    let _guard = ChildGuard(child);

    let addr: SocketAddr = bind_str.parse().unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut client = loop {
        match LiveTcpClient::connect_with_timeout(addr, Duration::from_secs(1)) {
            Ok(c) => break c,
            Err(_) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(err) => panic!("failed to connect to spawned --serve-pod at {addr}: {err}"),
        }
    };

    client.send_join("QaJudge", "astral_express").unwrap();
    let mut connected_seat = None;
    let wait_end = Instant::now() + Duration::from_secs(5);
    while Instant::now() < wait_end && connected_seat.is_none() {
        if let Some(ev) = client.poll_event()
            && let ClientNetEvent::Connected { seat, .. } = ev
        {
            connected_seat = Some(seat);
        } else {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    let seat = connected_seat.expect("Connected event from spawned --serve-pod");
    client.send_set_ready(true).unwrap();
    std::thread::sleep(Duration::from_millis(50));
    client.send_start_match().unwrap();

    let mut last_snap: Option<RedactedTableSnapshot> = None;
    let mut got_reject = false;
    let mut sent_keep = false;
    let mut sent_illegal_pass_during_mull = false;
    let mut sent_illegal_land = false;
    let mut raw_frames = 0usize;

    let match_deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < match_deadline && !(got_reject && sent_keep && raw_frames >= 2) {
        for ev in client.drain_events() {
            match ev {
                ClientNetEvent::MatchStarted { snapshot_json }
                | ClientNetEvent::Snapshot { snapshot_json, .. } => {
                    raw_frames += 1;
                    let val: serde_json::Value = serde_json::from_str(&snapshot_json).unwrap();
                    assert!(val.get("library").is_none());
                    assert!(val.get("library_order").is_none());
                    let snap: RedactedTableSnapshot = serde_json::from_value(val).unwrap();
                    // Note: ef-arena-bevy-gui maps wire seat 0 -> PlayerId(0), whereas
                    // ef-arena-gui-e2e maps wire seat 0 -> PlayerId(1).
                    assert!(
                        snap.viewer == PlayerId(seat as u32)
                            || snap.viewer == PlayerId(seat as u32 + 1),
                        "unexpected viewer PlayerId {:?} for wire seat {seat}",
                        snap.viewer
                    );
                    if snap.viewer == PlayerId(seat as u32) {
                        println!(
                            "[QA DIAGNOSTIC] --serve-pod uses 0-indexed viewer {:?} (conflicts with ef-arena-gui-e2e 1-indexed PlayerId(seat+1) and session init log sentinel PlayerId(0))",
                            snap.viewer
                        );
                    }
                    if snap.session_phase == SessionPhase::Mulligan
                        && !sent_illegal_pass_during_mull
                    {
                        sent_illegal_pass_during_mull = true;
                        let cmd = serde_json::to_string(&ClientCommand::PassPriority).unwrap();
                        client.send_command_json(cmd).unwrap();
                    }
                    if snap.session_phase == SessionPhase::Mulligan && !sent_keep && got_reject {
                        sent_keep = true;
                        let cmd = serde_json::to_string(&ClientCommand::KeepHand {
                            bottom_card_ids: Vec::new(),
                        })
                        .unwrap();
                        client.send_command_json(cmd).unwrap();
                    }
                    if snap.session_phase == SessionPhase::ActiveGame && !sent_illegal_land {
                        sent_illegal_land = true;
                        let cmd = serde_json::to_string(&ClientCommand::PlayLand {
                            object_id: ObjectId(999_999),
                        })
                        .unwrap();
                        client.send_command_json(cmd).unwrap();
                    }
                    last_snap = Some(snap);
                }
                ClientNetEvent::CommandRejected { reason } => {
                    println!("[QA SERVE-POD REJECT] {reason}");
                    got_reject = true;
                }
                _ => {}
            }
        }
        if got_reject
            && !sent_keep
            && last_snap
                .as_ref()
                .is_some_and(|s| s.session_phase == SessionPhase::Mulligan)
        {
            sent_keep = true;
            let cmd = serde_json::to_string(&ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            })
            .unwrap();
            client.send_command_json(cmd).unwrap();
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    client.disconnect();
    assert!(last_snap.is_some(), "expected snapshot from --serve-pod");
    assert!(got_reject, "expected live rules rejection from --serve-pod");
    assert!(sent_keep, "expected Mulligan KeepHand flow on --serve-pod");
}
