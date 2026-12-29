#![forbid(unsafe_code)]
//! G95.6 4-player Commander loopback TCP + Arena GUI E2E QA suite.
//!
//! Covers:
//! 1. Strict sentinel-string hidden-info separation across all 4 seats (unlogged hand names,
//!    object IDs, and ordered library top/mid/bot sentinels) on raw TCP JSON and `ArenaGuiState`.
//! 2. Mid-turn Seat 2 disconnect while Seats 0/1/3 advance priority & LIFO stack, wrong-token
//!    rejection, reconnect catchup asserting exact `replay_digest`, exact stack match, zero
//!    duplicate/dropped log entries, and intact hidden-info boundaries.
//! 3. 4-client Rule-0 custom ruleset lobby sync toggling banlist + starting life + color identity,
//!    verifying non-admin rejection and convergence on the exact same `effective_ruleset_hash`
//!    and `MatchStarted` `replay_digest`.
//! 4. Smart Auto-Pass multiplayer priority verification: zero-move seat exposes only
//!    `PassPriority`, while opponents holding an instant or an activated ability retain priority
//!    with their exact legal actions intact.

use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ef_arena_bevy_gui::ruleset_bridge::apply_config_to_effective_ruleset;
use ef_arena_bevy_gui::{LiveSessionPodHandler, SharedLiveSessionPodHandler};
use ef_arena_gui_e2e::{HarnessConfig, LoopbackPodHarness};
use ef_commander_live_session::{
    ClientCommand, LobbyRulesetConfig, RedactedTableSnapshot, SessionPhase,
};
use ef_commander_tcp_net::{ClientNetEvent, LiveTcpClient, LiveTcpPodServer};
use ef_mtg_rules::{
    AbilityEffectKind, AbilityId, ActionTarget, ActivatedAbilityDef, CardDefId, CardKind, Color,
    ColorIdentity, CommanderStatus, ManaCost, ManaSymbol, ObjectId, ObjectMetadata, PlayerId,
    SpellTiming, SummoningSickness, TargetRequirement, ZoneKind,
};

const IO_TIMEOUT: Duration = Duration::from_secs(5);

fn make_land(id: u64, owner: PlayerId, name: &str, colors: Vec<Color>) -> ObjectMetadata {
    ObjectMetadata {
        object_id: ObjectId(id),
        card_def_id: CardDefId::new(format!("g95_land_{id}")),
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
        card_def_id: CardDefId::new(format!("g95_inst_{id}")),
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

fn make_sentinel_card(id: u64, owner: PlayerId, name: &str) -> ObjectMetadata {
    ObjectMetadata {
        object_id: ObjectId(id),
        card_def_id: CardDefId::new(format!("g95_snt_{id}")),
        name: name.to_owned(),
        owner,
        controller: owner,
        kind: CardKind::Instant,
        timing: SpellTiming::Instant,
        // Uncastable sentinel cost so it stays safely hidden in hand/library.
        mana_cost: ManaCost::new(vec![ManaSymbol::Generic(12)]),
        mana_production: Vec::new(),
        power_toughness: None,
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Standard,
        target_requirement: TargetRequirement::None,
        spell_effect: Some(AbilityEffectKind::GainLife(1)),
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: vec!["Instant".to_owned()],
        color_identity: ColorIdentity::EMPTY,
    }
}

fn make_artifact_with_ability(id: u64, owner: PlayerId, name: &str) -> ObjectMetadata {
    ObjectMetadata {
        object_id: ObjectId(id),
        card_def_id: CardDefId::new(format!("g95_art_{id}")),
        name: name.to_owned(),
        owner,
        controller: owner,
        kind: CardKind::Artifact,
        timing: SpellTiming::Sorcery,
        mana_cost: ManaCost::new(vec![ManaSymbol::Generic(2)]),
        mana_production: Vec::new(),
        power_toughness: None,
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Standard,
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        abilities: vec![ActivatedAbilityDef {
            id: AbilityId(id),
            label: "Gain 1 life".to_owned(),
            cost: ManaCost::new(vec![ManaSymbol::Generic(1)]),
            timing: SpellTiming::Instant,
            target_requirement: TargetRequirement::None,
            effect: AbilityEffectKind::GainLife(1),
        }],
        summoning_sickness: SummoningSickness::Ready,
        types: vec!["Artifact".to_owned()],
        color_identity: ColorIdentity::EMPTY,
    }
}

fn wait_for_event(
    client: &mut LiveTcpClient,
    label: &str,
    mut pred: impl FnMut(&ClientNetEvent) -> bool,
) -> ClientNetEvent {
    let deadline = Instant::now() + IO_TIMEOUT;
    while Instant::now() < deadline {
        if let Some(ev) = client.poll_event() {
            if pred(&ev) {
                return ev;
            }
        } else {
            std::thread::sleep(Duration::from_millis(3));
        }
    }
    panic!("timed out waiting for TCP event: {label}");
}

type HandSentinels = [[(u64, String); 2]; 4];
type LibSentinels = [[(u64, String); 3]; 4];

fn assert_sentinels_isolated(
    harness: &LoopbackPodHarness,
    hand_sentinels: &HandSentinels,
    lib_sentinels: &LibSentinels,
) {
    for viewer_seat in 0..4usize {
        let sc = harness.seat(viewer_seat as u8).expect("viewer seat");
        let latest = sc.last_snapshot.as_ref().expect("latest snapshot");

        // Non-vacuous check: viewer's OWN hand sentinels must be present.
        for (own_id, own_name) in &hand_sentinels[viewer_seat] {
            assert!(
                latest
                    .viewer_hand
                    .iter()
                    .any(|c| c.object_id.0 == *own_id && c.name == *own_name),
                "seat {viewer_seat} missing its own hand sentinel `{own_name}` ({own_id})"
            );
        }

        // Strict zero-leak check across ALL raw JSON snapshots delivered to viewer (NO log exemption!).
        for (snap_idx, raw) in sc.raw_snapshots.iter().enumerate() {
            let val: serde_json::Value = serde_json::from_str(raw).expect("parse raw json");
            if let Some(obj) = val.as_object() {
                for forbidden in ["library", "library_order", "deck_order"] {
                    assert!(
                        !obj.contains_key(forbidden),
                        "seat {viewer_seat} snap #{snap_idx} exposed `{forbidden}`"
                    );
                }
                if let Some(seats_arr) = obj.get("seats").and_then(|v| v.as_array()) {
                    for s_entry in seats_arr {
                        if let Some(s_obj) = s_entry.as_object() {
                            for forbidden in ["hand", "library", "library_order", "deck_order"] {
                                assert!(
                                    !s_obj.contains_key(forbidden),
                                    "seat {viewer_seat} snap #{snap_idx} seat entry exposed `{forbidden}`"
                                );
                            }
                        }
                    }
                }
            }

            // Opponent hand sentinels: ZERO name or ObjectId occurrences!
            for (owner_seat, owner_hands) in hand_sentinels.iter().enumerate() {
                if owner_seat == viewer_seat {
                    continue;
                }
                for (secret_id, secret_name) in owner_hands {
                    assert!(
                        !raw.contains(secret_name),
                        "seat {viewer_seat} raw JSON leaked seat {owner_seat} hand sentinel `{secret_name}`"
                    );
                    assert!(
                        !raw.contains(&secret_id.to_string()),
                        "seat {viewer_seat} raw JSON leaked seat {owner_seat} hand object_id {secret_id}"
                    );
                }
            }

            // Library sentinels: ZERO name or ObjectId occurrences even for the OWNER!
            for (owner_seat, libs) in lib_sentinels.iter().enumerate() {
                for (secret_id, secret_name) in libs {
                    assert!(
                        !raw.contains(secret_name),
                        "seat {viewer_seat} raw JSON leaked seat {owner_seat} library sentinel `{secret_name}`"
                    );
                    assert!(
                        !raw.contains(&secret_id.to_string()),
                        "seat {viewer_seat} raw JSON leaked seat {owner_seat} library object_id {secret_id}"
                    );
                }
            }
        }

        // Also assert ArenaGuiState table view carries zero opponent/library sentinels.
        if let Some(table) = sc.gui.table.as_ref() {
            let gui_json = serde_json::to_string(table).expect("ser gui table");
            for owner_seat in 0..4usize {
                if owner_seat != viewer_seat {
                    for (secret_id, secret_name) in &hand_sentinels[owner_seat] {
                        assert!(
                            !gui_json.contains(secret_name),
                            "seat {viewer_seat} GUI leaked seat {owner_seat} hand `{secret_name}`"
                        );
                        assert!(
                            !gui_json.contains(&secret_id.to_string()),
                            "seat {viewer_seat} GUI leaked seat {owner_seat} id {secret_id}"
                        );
                    }
                }
                for (secret_id, secret_name) in &lib_sentinels[owner_seat] {
                    assert!(
                        !gui_json.contains(secret_name),
                        "seat {viewer_seat} GUI leaked seat {owner_seat} library `{secret_name}`"
                    );
                    assert!(
                        !gui_json.contains(&secret_id.to_string()),
                        "seat {viewer_seat} GUI leaked seat {owner_seat} library id {secret_id}"
                    );
                }
            }
        }
    }
}

fn build_sentinel_tables() -> (HandSentinels, LibSentinels) {
    let hand_sentinels: [[(u64, String); 2]; 4] = std::array::from_fn(|s| {
        [
            (
                950_000 + s as u64 * 100 + 11,
                format!("SNT_TCP_HAND_S{s}_ALPHA_7a1c"),
            ),
            (
                950_000 + s as u64 * 100 + 12,
                format!("SNT_TCP_HAND_S{s}_BETA_9d4e"),
            ),
        ]
    });
    let lib_sentinels: [[(u64, String); 3]; 4] = std::array::from_fn(|s| {
        [
            (
                951_000 + s as u64 * 100 + 21,
                format!("SNT_TCP_LIB_S{s}_TOP_11aa"),
            ),
            (
                951_000 + s as u64 * 100 + 22,
                format!("SNT_TCP_LIB_S{s}_MID_22bb"),
            ),
            (
                951_000 + s as u64 * 100 + 23,
                format!("SNT_TCP_LIB_S{s}_BOT_33cc"),
            ),
        ]
    });
    (hand_sentinels, lib_sentinels)
}

#[test]
fn sentinel_hidden_info_separation_4p_hands_library_order_and_gui_over_tcp() {
    let (hand_sentinels, lib_sentinels) = build_sentinel_tables();
    let hands_clone = hand_sentinels.clone();
    let libs_clone = lib_sentinels.clone();

    let bolt_id = ObjectId(955_001);
    let mut harness = LoopbackPodHarness::start_with_setup(
        HarnessConfig::four_humans(95_001),
        Some(Box::new(move |session| {
            for s in 0..4usize {
                let pid = PlayerId(s as u32 + 1);
                for (id, name) in &hands_clone[s] {
                    session.engine_mut().register_card_in_zone(
                        make_sentinel_card(*id, pid, name),
                        ZoneKind::Hand,
                        Some(pid),
                    );
                }
                let existing_lib: Vec<ObjectId> = session
                    .engine()
                    .state
                    .game
                    .zones
                    .values()
                    .find(|z| z.kind() == ZoneKind::Library && z.owner() == Some(pid))
                    .map(|z| z.objects().to_vec())
                    .unwrap_or_default();
                if let Some(lib_zone) = session
                    .engine_mut()
                    .state
                    .game
                    .zones
                    .values_mut()
                    .find(|z| z.kind() == ZoneKind::Library && z.owner() == Some(pid))
                {
                    while lib_zone.pop_top().is_some() {}
                }
                // Bury library sentinels strictly beneath the real deck (TOP above MID above BOT).
                for (id, name) in libs_clone[s].iter().rev() {
                    session.engine_mut().register_card_in_zone(
                        make_sentinel_card(*id, pid, name),
                        ZoneKind::Library,
                        Some(pid),
                    );
                }
                if let Some(lib_zone) = session
                    .engine_mut()
                    .state
                    .game
                    .zones
                    .values_mut()
                    .find(|z| z.kind() == ZoneKind::Library && z.owner() == Some(pid))
                {
                    for oid in existing_lib {
                        lib_zone.push_top(oid);
                    }
                }
            }
            // Give Seat 0 a public action (Mountain + Bolt) to exercise stack/log broadcast.
            session.engine_mut().register_card_in_zone(
                make_land(
                    955_010,
                    PlayerId(1),
                    "G95 Public Mountain",
                    vec![Color::Red],
                ),
                ZoneKind::Battlefield,
                None,
            );
            session.engine_mut().register_card_in_zone(
                make_instant(
                    bolt_id.0,
                    PlayerId(1),
                    "G95 Public Spark",
                    ManaCost::new(vec![ManaSymbol::Colored(Color::Red)]),
                    TargetRequirement::Opponent,
                    AbilityEffectKind::DealDamage(2),
                ),
                ZoneKind::Hand,
                Some(PlayerId(1)),
            );
        })),
    )
    .expect("start pod");

    harness.keep_all_human_hands().expect("keep hands");
    let _ = harness
        .send_command_expect_ok(
            0,
            ClientCommand::AutoTapAndCast {
                object_id: bolt_id,
                targets: vec![ActionTarget::Player(PlayerId(2))],
                from_command_zone: false,
            },
        )
        .expect("cast spark");

    // Pass priority all the way around to resolve the spell and broadcast updates.
    for seat in [0u8, 1, 2, 3] {
        let _ = harness
            .send_command_expect_ok(seat, ClientCommand::PassPriority)
            .expect("pass");
    }
    harness
        .wait_until("all seats see post-spark state", |h| {
            h.seats.iter().all(|s| {
                s.last_snapshot.as_ref().is_some_and(|sn| {
                    sn.seats
                        .iter()
                        .find(|p| p.player == PlayerId(2))
                        .is_some_and(|p| p.life == 38)
                })
            })
        })
        .expect("sync");

    assert_sentinels_isolated(&harness, &hand_sentinels, &lib_sentinels);
    assert!(
        harness
            .audit_wire_redaction()
            .expect("audit")
            .zero_hidden_info_leaks
    );
    harness.shutdown();
}

#[test]
fn disconnect_seat2_mid_turn_advance_priority_stack_reconnect_exact_digest_and_no_gaps() {
    let (hand_sentinels, lib_sentinels) = build_sentinel_tables();
    let hands_clone = hand_sentinels.clone();
    let libs_clone = lib_sentinels.clone();

    let land_id = ObjectId(956_001);
    let bolt_id = ObjectId(956_002);
    let heal_id = ObjectId(956_003);

    let mut harness = LoopbackPodHarness::start_with_setup(
        HarnessConfig::four_humans(95_002),
        Some(Box::new(move |session| {
            for s in 0..4usize {
                let pid = PlayerId(s as u32 + 1);
                for (id, name) in &hands_clone[s] {
                    session.engine_mut().register_card_in_zone(
                        make_sentinel_card(*id, pid, name),
                        ZoneKind::Hand,
                        Some(pid),
                    );
                }
                let existing_lib: Vec<ObjectId> = session
                    .engine()
                    .state
                    .game
                    .zones
                    .values()
                    .find(|z| z.kind() == ZoneKind::Library && z.owner() == Some(pid))
                    .map(|z| z.objects().to_vec())
                    .unwrap_or_default();
                if let Some(lib_zone) = session
                    .engine_mut()
                    .state
                    .game
                    .zones
                    .values_mut()
                    .find(|z| z.kind() == ZoneKind::Library && z.owner() == Some(pid))
                {
                    while lib_zone.pop_top().is_some() {}
                }
                // Bury library sentinels strictly beneath the real deck (TOP above MID above BOT).
                for (id, name) in libs_clone[s].iter().rev() {
                    session.engine_mut().register_card_in_zone(
                        make_sentinel_card(*id, pid, name),
                        ZoneKind::Library,
                        Some(pid),
                    );
                }
                if let Some(lib_zone) = session
                    .engine_mut()
                    .state
                    .game
                    .zones
                    .values_mut()
                    .find(|z| z.kind() == ZoneKind::Library && z.owner() == Some(pid))
                {
                    for oid in existing_lib {
                        lib_zone.push_top(oid);
                    }
                }
            }
            session.engine_mut().register_card_in_zone(
                make_land(
                    land_id.0,
                    PlayerId(1),
                    "G95 Reconn Mountain",
                    vec![Color::Red],
                ),
                ZoneKind::Hand,
                Some(PlayerId(1)),
            );
            session.engine_mut().register_card_in_zone(
                make_instant(
                    bolt_id.0,
                    PlayerId(1),
                    "G95 Stack Bolt Bottom",
                    ManaCost::new(vec![ManaSymbol::Colored(Color::Red)]),
                    TargetRequirement::Opponent,
                    AbilityEffectKind::DealDamage(4),
                ),
                ZoneKind::Hand,
                Some(PlayerId(1)),
            );
            session.engine_mut().register_card_in_zone(
                make_land(
                    956_010,
                    PlayerId(2),
                    "G95 Reconn Plains",
                    vec![Color::White],
                ),
                ZoneKind::Battlefield,
                None,
            );
            session.engine_mut().register_card_in_zone(
                make_instant(
                    heal_id.0,
                    PlayerId(2),
                    "G95 Stack Heal Top",
                    ManaCost::new(vec![ManaSymbol::Colored(Color::White)]),
                    TargetRequirement::None,
                    AbilityEffectKind::GainLife(3),
                ),
                ZoneKind::Hand,
                Some(PlayerId(2)),
            );
        })),
    )
    .expect("start pod");
    harness.keep_all_human_hands().expect("keep");

    // Seat 0 plays land so initial active turn state is live.
    let _ = harness
        .send_command_expect_ok(0, ClientCommand::PlayLand { object_id: land_id })
        .expect("play land");
    let target_seq = harness.seat(0).expect("s0").last_server_seq;
    harness
        .wait_until("seat 2 synced before disconnect", |h| {
            h.seat(2).is_ok_and(|s| s.last_server_seq >= target_seq)
        })
        .expect("sync");

    // Disconnect Seat 2 manually mid-turn so we can advance stack/priority before reconnecting!
    let token = {
        let sc = harness.seat_mut(2).expect("s2");
        sc.client.disconnect();
        sc.disconnected = true;
        sc.reconnect_token.clone()
    };
    harness
        .wait_until("server registered seat 2 disconnect", |h| {
            h.connected_seat_count() == 3
        })
        .expect("disconnect");

    // While Seat 2 is offline: Seat 0 casts Bolt -> passes -> Seat 1 responds with Heal (stack depth 2!).
    let _ = harness
        .send_command_expect_ok(
            0,
            ClientCommand::AutoTapAndCast {
                object_id: bolt_id,
                targets: vec![ActionTarget::Player(PlayerId(4))],
                from_command_zone: false,
            },
        )
        .expect("cast bolt");
    let _ = harness
        .send_command_expect_ok(0, ClientCommand::PassPriority)
        .expect("p0 pass");
    let mid_stack_snap = harness
        .send_command_expect_ok(
            1,
            ClientCommand::AutoTapAndCast {
                object_id: heal_id,
                targets: Vec::new(),
                from_command_zone: false,
            },
        )
        .expect("p1 cast heal");
    assert_eq!(mid_stack_snap.stack_top_to_bottom.len(), 2);

    let live_seq = harness.seat(1).expect("s1").last_server_seq;
    harness
        .wait_until("seats 0 and 3 synced to mid-stack", |h| {
            h.seat(0).is_ok_and(|s| s.last_server_seq >= live_seq)
                && h.seat(3).is_ok_and(|s| s.last_server_seq >= live_seq)
        })
        .expect("sync");

    let live_digest = harness
        .seat(0)
        .expect("s0")
        .last_snapshot
        .as_ref()
        .expect("snap")
        .replay_digest;
    let live_log_seqs: Vec<u64> = harness
        .seat(0)
        .expect("s0")
        .last_snapshot
        .as_ref()
        .expect("snap")
        .recent_log
        .iter()
        .map(|l| l.sequence)
        .collect();

    // Wrong reconnect token MUST fail closed.
    let addr = harness.server_addr();
    let mut bad = LiveTcpClient::connect(addr).expect("bad connect");
    bad.send_reconnect(2, "forged_g95_token").expect("send bad");
    let bad_ev = wait_for_event(&mut bad, "bad token rejected", |e| {
        matches!(e, ClientNetEvent::Error { .. })
    });
    assert!(matches!(bad_ev, ClientNetEvent::Error { .. }));
    bad.disconnect();

    // Reconnect Seat 2 mid-stack with valid token!
    let mut good = LiveTcpClient::connect(addr).expect("good connect");
    good.send_reconnect(2, &token).expect("send good");
    let catchup_raw = match wait_for_event(&mut good, "seat 2 reconnected", |e| {
        matches!(e, ClientNetEvent::Reconnected { seat: 2, .. })
    }) {
        ClientNetEvent::Reconnected {
            snapshot_json: Some(raw),
            ..
        } => raw,
        other => panic!("unexpected reconnect event: {other:?}"),
    };
    let catchup_snap: RedactedTableSnapshot =
        serde_json::from_str(&catchup_raw).expect("parse catchup");

    // Exact digest match + exact LIFO stack order + zero duplicate/dropped log entries!
    assert_eq!(catchup_snap.replay_digest, live_digest);
    assert_eq!(catchup_snap.stack_top_to_bottom.len(), 2);
    assert_eq!(
        catchup_snap.stack_top_to_bottom[0].name,
        "G95 Stack Heal Top"
    );
    assert_eq!(
        catchup_snap.stack_top_to_bottom[1].name,
        "G95 Stack Bolt Bottom"
    );

    let catchup_log_seqs: Vec<u64> = catchup_snap.recent_log.iter().map(|l| l.sequence).collect();
    assert_eq!(
        catchup_log_seqs, live_log_seqs,
        "reconnected Seat 2 must have zero duplicate or dropped log events"
    );

    // Plug catchup into harness and verify intact sentinel hidden-info boundaries!
    {
        let sc = harness.seat_mut(2).expect("s2");
        sc.client = good;
        sc.disconnected = false;
        sc.raw_snapshots.push(catchup_raw);
        sc.last_snapshot = Some(catchup_snap);
    }
    assert_sentinels_isolated(&harness, &hand_sentinels, &lib_sentinels);

    // Resolve both stack items and assert all 4 seats converge on the same post-stack digest.
    let mut current_holder = harness
        .seats
        .iter()
        .max_by_key(|s| s.last_server_seq)
        .and_then(|s| s.last_snapshot.as_ref())
        .and_then(|sn| sn.priority_player);
    for _ in 0..8 {
        let Some(holder) = current_holder else {
            break;
        };
        let snap = harness
            .send_command_expect_ok((holder.0 - 1) as u8, ClientCommand::PassPriority)
            .expect("pass");
        if snap.stack_top_to_bottom.is_empty() {
            break;
        }
        current_holder = snap.priority_player;
    }
    let final_seq = harness
        .seats
        .iter()
        .map(|s| s.last_server_seq)
        .max()
        .unwrap_or(0);
    harness
        .wait_until("all 4 seats converged post-stack", |h| {
            h.seats.iter().all(|s| s.last_server_seq >= final_seq)
        })
        .expect("converge");
    let end_digest = harness
        .seat(0)
        .expect("s0")
        .last_snapshot
        .as_ref()
        .expect("snap")
        .replay_digest;
    for seat in 0..4u8 {
        assert_eq!(
            harness
                .seat(seat)
                .expect("seat")
                .last_snapshot
                .as_ref()
                .expect("snap")
                .replay_digest,
            end_digest
        );
    }
    harness.shutdown();
}

#[test]
fn four_client_rule0_custom_ruleset_lobby_sync_converges_on_same_digest() {
    let bind: SocketAddr = "127.0.0.1:0".parse().expect("addr");
    let shared = Arc::new(Mutex::new(LiveSessionPodHandler::new(
        "g95-rule0-4p",
        4,
        0,
        95_003,
    )));
    let mut server = LiveTcpPodServer::bind(bind, SharedLiveSessionPodHandler(Arc::clone(&shared)))
        .expect("bind");
    let addr = server.local_addr();

    let mut clients: Vec<LiveTcpClient> = Vec::with_capacity(4);
    for (idx, (name, deck)) in [
        ("Host", "astral-express"),
        ("S1", "belobog-bastion"),
        ("S2", "xianzhou-vanguard"),
        ("S3", "penacony-velvet"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut c = LiveTcpClient::connect(addr).expect("connect");
        c.send_join(name, deck).expect("join");
        let _ = wait_for_event(
            &mut c,
            "welcome",
            |e| matches!(e, ClientNetEvent::Connected { seat, .. } if *seat == idx as u8),
        );
        let _ = wait_for_event(&mut c, "initial ruleset", |e| {
            matches!(e, ClientNetEvent::RulesetUpdated { .. })
        });
        clients.push(c);
    }

    // Host builds custom Rule-0 config toggling banlist + starting life + color identity.
    let mut cfg = LobbyRulesetConfig::default_commander();
    let _ = cfg.house_banned_cards.insert("Sol Ring".to_owned());
    let _ = cfg.unbanned_cards.insert("Mana Crypt".to_owned());
    cfg.starting_life = 30;
    cfg.enforce_color_identity = false;
    let expected_effective = apply_config_to_effective_ruleset(0, 0, &cfg).expect("apply rule0");
    let expected_hash = expected_effective.effective_ruleset_hash;
    let cfg_json = serde_json::to_string(&cfg).expect("ser cfg");

    // Non-host Seat 2 rejected fail-closed.
    clients[2]
        .send_update_lobby_ruleset(cfg_json.clone())
        .expect("non-host update");
    let _ = wait_for_event(&mut clients[2], "non-host reject", |e| {
        matches!(e, ClientNetEvent::CommandRejected { .. })
    });

    // Host applies custom Rule-0 config -> ALL 4 clients converge on exact same hash!
    clients[0]
        .send_update_lobby_ruleset(cfg_json)
        .expect("host update");
    let mut hashes = Vec::with_capacity(4);
    for (idx, c) in clients.iter_mut().enumerate() {
        let ev = wait_for_event(
            c,
            &format!("seat {idx} rule0"),
            |e| matches!(e, ClientNetEvent::RulesetUpdated { ruleset_json } if ruleset_json.contains("\"starting_life\":30")),
        );
        let ClientNetEvent::RulesetUpdated { ruleset_json } = ev else {
            unreachable!()
        };
        let parsed: LobbyRulesetConfig = serde_json::from_str(&ruleset_json).expect("parse cfg");
        assert_eq!(parsed.starting_life, 30);
        assert!(!parsed.enforce_color_identity);
        assert!(parsed.house_banned_cards.contains("Sol Ring"));
        assert!(parsed.unbanned_cards.contains("Mana Crypt"));
        let local_hash = apply_config_to_effective_ruleset(0, 0, &parsed)
            .expect("compute local hash")
            .effective_ruleset_hash;
        hashes.push(local_hash);
    }
    assert!(
        hashes.iter().all(|&h| h == expected_hash),
        "all 4 clients must converge on expected hash {expected_hash}, got {hashes:?}"
    );

    // Start match and assert all 4 clients start with life=30 and identical replay_digest!
    clients[0].send_start_match().expect("start match");
    let mut digests = Vec::with_capacity(4);
    for (idx, c) in clients.iter_mut().enumerate() {
        let ev = wait_for_event(c, &format!("seat {idx} MatchStarted"), |e| {
            matches!(e, ClientNetEvent::MatchStarted { .. })
        });
        let ClientNetEvent::MatchStarted { snapshot_json } = ev else {
            unreachable!()
        };
        let snap: RedactedTableSnapshot = serde_json::from_str(&snapshot_json).expect("snap");
        assert_eq!(snap.session_phase, SessionPhase::Mulligan);
        assert!(snap.seats.iter().all(|s| s.life == 30));
        digests.push(snap.replay_digest);
    }
    assert!(
        digests.windows(2).all(|w| w[0] == w[1]),
        "all 4 MatchStarted digests must match: {digests:?}"
    );

    for mut c in clients {
        c.disconnect();
    }
    server.shutdown();
}

#[test]
fn smart_autopass_multiplayer_instant_and_activated_ability_retain_priority_over_tcp() {
    let instant_id = ObjectId(958_001);
    let artifact_id = ObjectId(958_002);
    let mut harness = LoopbackPodHarness::start_with_setup(
        HarnessConfig::four_humans(95_004),
        Some(Box::new(move |session| {
            // Strip any random lands/castables from Seat 1's opening hand isn't possible until after
            // KeepHand -- instead give Seat 2 an instant + untapped Mountain, and Seat 3 an artifact
            // with an instant-speed activated ability + untapped Plains.
            session.engine_mut().register_card_in_zone(
                make_land(958_010, PlayerId(3), "G95 S2 Mountain", vec![Color::Red]),
                ZoneKind::Battlefield,
                None,
            );
            session.engine_mut().register_card_in_zone(
                make_instant(
                    instant_id.0,
                    PlayerId(3),
                    "G95 S2 Hold Priority Instant",
                    ManaCost::new(vec![ManaSymbol::Colored(Color::Red)]),
                    TargetRequirement::Opponent,
                    AbilityEffectKind::DealDamage(2),
                ),
                ZoneKind::Hand,
                Some(PlayerId(3)),
            );
            session.engine_mut().register_card_in_zone(
                make_land(958_020, PlayerId(4), "G95 S3 Plains", vec![Color::White]),
                ZoneKind::Battlefield,
                None,
            );
            session.engine_mut().register_card_in_zone(
                make_artifact_with_ability(artifact_id.0, PlayerId(4), "G95 S3 Priority Relic"),
                ZoneKind::Battlefield,
                None,
            );
        })),
    )
    .expect("start pod");
    harness.keep_all_human_hands().expect("keep");

    // Seat 0 passes priority -> Seat 1 (no lands/mana on Turn 1, zero non-pass moves!).
    let s1_snap = harness
        .send_command_expect_ok(0, ClientCommand::PassPriority)
        .expect("p0 pass");
    assert_eq!(s1_snap.priority_player, Some(PlayerId(2)));
    // Wait until Seat 1 receives the priority snapshot.
    harness
        .wait_until("seat 1 holds priority", |h| {
            h.seat(1).is_ok_and(|s| {
                s.last_snapshot
                    .as_ref()
                    .is_some_and(|sn| sn.priority_player == Some(PlayerId(2)))
            })
        })
        .expect("s1 prio");
    let s1_non_pass: Vec<_> = harness
        .seat(1)
        .expect("s1")
        .last_snapshot
        .as_ref()
        .expect("snap")
        .legal_actions
        .iter()
        .filter(|a| {
            !matches!(
                a.command,
                ClientCommand::PassPriority | ClientCommand::Concede
            )
        })
        .collect();
    assert!(
        s1_non_pass.is_empty(),
        "Seat 1 with zero mana/moves on Turn 1 should be auto-pass eligible, got: {s1_non_pass:?}"
    );

    // Seat 1 passes -> Seat 2 MUST retain priority with its playable Instant!
    let _ = harness
        .send_command_expect_ok(1, ClientCommand::PassPriority)
        .expect("p1 pass");
    harness
        .wait_until("seat 2 holds priority with instant", |h| {
            h.seat(2).is_ok_and(|s| {
                s.last_snapshot
                    .as_ref()
                    .is_some_and(|sn| sn.priority_player == Some(PlayerId(3)))
            })
        })
        .expect("s2 prio");
    let s2_snap = harness
        .seat(2)
        .expect("s2")
        .last_snapshot
        .as_ref()
        .expect("snap");
    assert_eq!(s2_snap.priority_player, Some(PlayerId(3)));
    let s2_has_instant = s2_snap.legal_actions.iter().any(|a| {
        matches!(
            a.command,
            ClientCommand::CastSpell { object_id, .. }
                | ClientCommand::AutoTapAndCast { object_id, .. }
                if object_id == instant_id
        )
    });
    if !s2_has_instant {
        let tap_opt = s2_snap.legal_actions.iter().find(|a| {
            matches!(
                a.command,
                ClientCommand::TapForMana { object_id, .. } if object_id == ObjectId(958_010)
            )
        });
        assert!(
            tap_opt.is_some(),
            "Seat 2 holding instant + untapped Mountain must have CastSpell or TapForMana; got {:?}",
            s2_snap.legal_actions
        );
        let tap_cmd = tap_opt.unwrap().command.clone();
        let after_tap = harness
            .send_command_expect_ok(2, tap_cmd)
            .expect("seat 2 tap mountain");
        assert!(
            after_tap.legal_actions.iter().any(|a| {
                matches!(
                    a.command,
                    ClientCommand::CastSpell { object_id, .. }
                        | ClientCommand::AutoTapAndCast { object_id, .. }
                        if object_id == instant_id
                )
            }),
            "after tapping Mountain, Seat 2 must have CastSpell/AutoTapAndCast for its instant"
        );
    }

    // Seat 2 passes -> Seat 3 MUST retain priority with its activated ability!
    let _ = harness
        .send_command_expect_ok(2, ClientCommand::PassPriority)
        .expect("p2 pass");
    harness
        .wait_until("seat 3 holds priority with activated ability", |h| {
            h.seat(3).is_ok_and(|s| {
                s.last_snapshot
                    .as_ref()
                    .is_some_and(|sn| sn.priority_player == Some(PlayerId(4)))
            })
        })
        .expect("s3 prio");
    let s3_snap = harness
        .seat(3)
        .expect("s3")
        .last_snapshot
        .as_ref()
        .expect("snap");
    let s3_has_ability = s3_snap.legal_actions.iter().any(|a| {
        matches!(
            a.command,
            ClientCommand::ActivateAbility { source, .. } if source == artifact_id
        )
    });
    // Seat 3 taps its Plains for {W} first if TapForMana is required before ActivateAbility appears.
    if !s3_has_ability {
        let tap_opt = s3_snap.legal_actions.iter().find(|a| {
            matches!(a.command, ClientCommand::TapForMana { object_id, .. } if object_id == ObjectId(958_020))
        });
        assert!(
            tap_opt.is_some(),
            "Seat 3 must have either ActivateAbility or TapForMana to pay for its relic ability; got {:?}",
            s3_snap.legal_actions
        );
        let tap_cmd = tap_opt.unwrap().command.clone();
        let after_tap = harness
            .send_command_expect_ok(3, tap_cmd)
            .expect("seat 3 tap plains");
        assert!(
            after_tap.legal_actions.iter().any(|a| {
                matches!(
                    a.command,
                    ClientCommand::ActivateAbility { source, .. } if source == artifact_id
                )
            }),
            "after tapping Plains, Seat 3 must have ActivateAbility on its relic"
        );
    }

    assert!(
        harness
            .audit_wire_redaction()
            .expect("audit")
            .zero_hidden_info_leaks
    );
    harness.shutdown();
}
