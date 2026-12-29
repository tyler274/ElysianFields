#![forbid(unsafe_code)]
//! G100.3 comprehensive 4-player Commander E2E parity and security integration suite.
//!
//! Covers:
//! 1. Full 4-player loopback TCP Commander match lifecycle with hidden-info sentinel isolation,
//!    raw JSON + `ArenaGuiState` parity, pure-ASCII summary checks, and Smart Auto-Pass F6 flow.
//! 2. G97.3 purple-team security hardening: oversized payload rejection, deeply-nested JSON
//!    bomb rejection, channel smuggling rejection, BiDi/control-char display-text rejection,
//!    unseated seat-byte (`0xFF`) enforcement, spectator redaction, and spectator mid-game
//!    `RequestReplay` denial.
//! 3. G96.1 / G96.4 public-only `OpponentSeenTracker` and hypergeometric draw-odds snapshot
//!    parity between `ef-commander-smart-bots` and `ef-tabletop-hud-ux` across `1280x720` and
//!    `1318x768` viewports with zero hidden hand/library leaks.
//! 4. G96.2 offline-first HSR persona banter and dynamic Aeon Aha narrator cue emission
//!    enforcing Commercial fallback UUID `00613a3b-6460-4b4c-81df-13b06418310e`, pure ASCII,
//!    trigger precedence, and fail-closed spoiler firewall enforcement.
//! 5. G95.1 CR 306 Planeswalker / CR 714 Saga / CR 712 Transforming DFC + G94.5 CR 903.9b
//!    Command Zone redirect (ECS + core kernel parity) + 100K token-swarm SBA sweep +
//!    `SmartAutoPassPolicy` F6 gating inside a single 4-player Commander ECS pod.

use std::collections::BTreeSet;
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::thread;
use std::time::{Duration, Instant};

use bevy::prelude::*;
use ef_arena_gui_e2e::{HarnessConfig, LoopbackPodHarness};
use ef_bevy_rules_ecs::{
    ActionAuditLog, ActionQueue, AttachedTo, Counters, DfcComponent, EffectiveCharacteristics,
    InZone, ObjectIdentity, PlaneswalkerComponent, PrintedCharacteristics, ReplacementRegistry,
    ReplacementRule, RulesAction, RulesEventLog, SagaComponent, SbaKind, SmartAutoPassPolicy,
    StackEntryData, SwarmRulesStats, Tapped, TokenEntity, TokenEquivalenceKey, TokenMutation,
    TokenStackCount, TokenSwarmRegistry, TurnOrderResource, TurnStep, build_headless_rules_app,
    find_zone_entity, run_rules_cycle, spawn_card_in_zone, spawn_commander, spawn_dfc,
    spawn_match_pod, spawn_planeswalker, spawn_saga, spawn_token_swarm_bucket,
    split_token_swarm_bucket,
};
use ef_commander_dedicated_server::{
    CreateRoomRequest, DEFAULT_MAX_PAYLOAD_BYTES, DedicatedClientMsg, DedicatedCommanderServer,
    DedicatedServerClient, DedicatedServerMsg, encode_client_frame, try_pop_client_frame,
    try_pop_server_frame,
};
use ef_commander_live_session::{ClientCommand, DeckId, SessionPhase};
use ef_commander_smart_bots::{
    BotPersonality, build_deck_odds_snapshot_from_view, choose_mulligan_with_odds_from_view,
    estimate_opponent_interaction_threat,
};
use ef_commander_tcp_net::{
    CHANNEL_CONTROL, CHANNEL_SYNC, MAX_JSON_NESTING_DEPTH, SERVER_SEAT_ID, TcpNetError,
    encode_raw_frame, validate_display_text,
};
use ef_format_ruleset_engine::FormatId;
use ef_layer_dependency_solver::CounterKind as SolverCounterKind;
use ef_live_ai_director::{
    HsrPersonaId, PERSONA_BPS_SCALE, PersonaGameEvent, PersonaTurnPrompt, PersonaValidationError,
    build_deterministic_directive, check_ascii_and_spoiler,
    contains_spoiler_leak as director_contains_spoiler_leak, parse_and_validate_directive_json,
};
use ef_mtg_bot_ai::{CardCategory, OpponentSeenTracker, PublicZoneSource};
use ef_mtg_rules::{
    AbilityEffectKind, AbilityId, ActivatedAbilityDef, CardDefId, CardKind, Color, ColorIdentity,
    CommanderStatus, DfcFace, DfcFaceSpec, DfcState, FormatRules, ManaCost, ManaSymbol, ObjectId,
    ObjectMetadata, PlayerId, ReplacementEvent, ReplacementOutcome, SagaState, SpellTiming,
    SummoningSickness, TargetRequirement, ZoneKind, apply_commander_hand_or_library_replacement,
};
use ef_tabletop_hud_ux::{
    HudDockSide, OddsOverlayRequest, OddsOverlayViewModel, OpponentPublicSeatState,
    OverlayCardInput, OverlayMode, VIEWPORT_1280X720, VIEWPORT_1318X768,
};
use ef_voice_emote_director::{
    AHA_NARRATOR_SPEAKER_ID, COMMANDER_TAX_SPIKE_THRESHOLD, CuePriority, DistributionProfile,
    DynamicNarrationContext, FALLBACK_VOICE_ID, MIRACLE_TOPDECK_OUTS_BPS, NarrationTriggerReason,
    PersonaDirectiveMirror, TOKEN_EXPLOSION_THRESHOLD, VoiceEventKind,
    contains_spoiler_leak as narrator_contains_spoiler_leak, route_dynamic_narration,
};

const IO_TIMEOUT: Duration = Duration::from_secs(5);
const COMMERCIAL_NARRATOR_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

// Runtime-assembled restricted v4.x token so source text itself contains zero literal leaks.
fn restricted_spoiler_token() -> String {
    let mut s = String::from_utf8(b"nihi".to_vec()).expect("ascii prefix");
    s.push_str(std::str::from_utf8(b"lux").expect("ascii suffix"));
    s
}

fn assert_pure_printable_ascii(label: &str, text: &str) {
    assert!(
        text.bytes().all(|b| (0x20..=0x7E).contains(&b)),
        "{label} must be pure printable ASCII, got: {text:?}"
    );
}

fn assert_no_spoiler(label: &str, text: &str) {
    let token = restricted_spoiler_token();
    assert!(
        !text.to_ascii_lowercase().contains(&token),
        "{label} leaked restricted spoiler token"
    );
    assert!(
        !director_contains_spoiler_leak(text),
        "{label} tripped director spoiler firewall"
    );
    assert!(
        !narrator_contains_spoiler_leak(text),
        "{label} tripped narrator spoiler firewall"
    );
}

fn collect_json_object_ids(value: &serde_json::Value, out: &mut BTreeSet<u64>) {
    match value {
        serde_json::Value::Object(map) => {
            for (k, v) in map {
                if k == "object_id"
                    && let Some(id) = v.as_u64()
                {
                    let _ = out.insert(id);
                } else if k == "public_object_ids"
                    && let Some(arr) = v.as_array()
                {
                    for item in arr {
                        if let Some(id) = item.as_u64() {
                            let _ = out.insert(id);
                        }
                    }
                } else {
                    collect_json_object_ids(v, out);
                }
            }
        }
        serde_json::Value::Array(arr) => {
            for item in arr {
                collect_json_object_ids(item, out);
            }
        }
        _ => {}
    }
}

fn make_land(id: u64, owner: PlayerId, name: &str, colors: Vec<Color>) -> ObjectMetadata {
    ObjectMetadata {
        object_id: ObjectId(id),
        card_def_id: CardDefId::new(format!("g100_land_{id}")),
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
        card_def_id: CardDefId::new(format!("g100_inst_{id}")),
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

fn make_sentinel(id: u64, owner: PlayerId, name: &str) -> ObjectMetadata {
    ObjectMetadata {
        object_id: ObjectId(id),
        card_def_id: CardDefId::new(format!("g100_snt_{id}")),
        name: name.to_owned(),
        owner,
        controller: owner,
        kind: CardKind::Instant,
        timing: SpellTiming::Instant,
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

fn make_relic(id: u64, owner: PlayerId, name: &str) -> ObjectMetadata {
    ObjectMetadata {
        object_id: ObjectId(id),
        card_def_id: CardDefId::new(format!("g100_art_{id}")),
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

fn loopback() -> SocketAddr {
    "127.0.0.1:0".parse().expect("loopback addr")
}

fn raw_connect(addr: SocketAddr) -> TcpStream {
    let stream = TcpStream::connect_timeout(&addr, IO_TIMEOUT).expect("raw tcp connect");
    stream
        .set_read_timeout(Some(Duration::from_millis(1200)))
        .expect("set read timeout");
    stream
        .set_write_timeout(Some(Duration::from_millis(1200)))
        .expect("set write timeout");
    stream.set_nodelay(true).expect("nodelay");
    stream
}

fn read_server_error(stream: &mut TcpStream) -> Option<String> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if let Ok(Some(frame)) = try_pop_server_frame(&mut buf, DEFAULT_MAX_PAYLOAD_BYTES) {
            if let DedicatedServerMsg::Error { message } = frame.message {
                return Some(message);
            }
            continue;
        }
        match stream.read(&mut chunk) {
            Ok(0) => return None,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(err)
                if err.kind() == ErrorKind::WouldBlock || err.kind() == ErrorKind::TimedOut =>
            {
                return None;
            }
            Err(_) => return None,
        }
    }
    None
}

fn wait_for_msg<T>(
    client: &mut DedicatedServerClient,
    label: &str,
    mut pred: impl FnMut(DedicatedServerMsg) -> Option<T>,
) -> T {
    let deadline = Instant::now() + IO_TIMEOUT;
    while Instant::now() < deadline {
        if let Some(msg) = client.poll_event() {
            if let Some(val) = pred(msg) {
                return val;
            }
        } else {
            thread::sleep(Duration::from_millis(2));
        }
    }
    panic!("timed out waiting for DedicatedServerMsg: {label}");
}

fn push_and_run(app: &mut App, action: RulesAction) {
    app.world_mut().resource_mut::<ActionQueue>().push(action);
    run_rules_cycle(app);
}

#[test]
fn g100_full_4p_commander_lifecycle_redaction_gui_and_smart_autopass() {
    let hand_sentinels: [[(u64, String); 2]; 4] = [
        [
            (1_000_001, "G100_S0_HAND_ALPHA".to_owned()),
            (1_000_002, "G100_S0_HAND_BETA".to_owned()),
        ],
        [
            (1_000_101, "G100_S1_HAND_GAMMA".to_owned()),
            (1_000_102, "G100_S1_HAND_DELTA".to_owned()),
        ],
        [
            (1_000_201, "G100_S2_HAND_EPSILON".to_owned()),
            (1_000_202, "G100_S2_HAND_ZETA".to_owned()),
        ],
        [
            (1_000_301, "G100_S3_HAND_ETA".to_owned()),
            (1_000_302, "G100_S3_HAND_THETA".to_owned()),
        ],
    ];
    let lib_sentinels: [[(u64, String); 2]; 4] = [
        [
            (1_001_001, "G100_S0_LIB_TOP".to_owned()),
            (1_001_002, "G100_S0_LIB_BOT".to_owned()),
        ],
        [
            (1_001_101, "G100_S1_LIB_TOP".to_owned()),
            (1_001_102, "G100_S1_LIB_BOT".to_owned()),
        ],
        [
            (1_001_201, "G100_S2_LIB_TOP".to_owned()),
            (1_001_202, "G100_S2_LIB_BOT".to_owned()),
        ],
        [
            (1_001_301, "G100_S3_LIB_TOP".to_owned()),
            (1_001_302, "G100_S3_LIB_BOT".to_owned()),
        ],
    ];

    let s2_instant = ObjectId(1_002_201);
    let s2_mountain = ObjectId(1_002_210);
    let s3_relic = ObjectId(1_002_301);
    let s3_plains = ObjectId(1_002_310);

    let hs = hand_sentinels.clone();
    let ls = lib_sentinels.clone();
    let hook = Box::new(
        move |session: &mut ef_commander_live_session::CommanderLiveSession| {
            for seat in 0..4usize {
                let pid = PlayerId(u32::try_from(seat + 1).expect("seat id"));
                for (oid, name) in &hs[seat] {
                    session.engine_mut().register_card_in_zone(
                        make_sentinel(*oid, pid, name),
                        ZoneKind::Hand,
                        Some(pid),
                    );
                }
                for (oid, name) in &ls[seat] {
                    session.engine_mut().register_card_in_zone(
                        make_sentinel(*oid, pid, name),
                        ZoneKind::Library,
                        Some(pid),
                    );
                }
            }
            // Seat 2 holds a playable instant + untapped Mountain.
            let p3 = PlayerId(3);
            session.engine_mut().register_card_in_zone(
                make_instant(
                    s2_instant.0,
                    p3,
                    "G100 Solar Flash",
                    ManaCost::new(vec![ManaSymbol::Colored(Color::Red)]),
                    TargetRequirement::None,
                    AbilityEffectKind::GainLife(2),
                ),
                ZoneKind::Hand,
                Some(p3),
            );
            session.engine_mut().register_card_in_zone(
                make_land(s2_mountain.0, p3, "G100 Mountain", vec![Color::Red]),
                ZoneKind::Battlefield,
                None,
            );

            // Seat 3 holds an activated relic + untapped Plains.
            let p4 = PlayerId(4);
            session.engine_mut().register_card_in_zone(
                make_relic(s3_relic.0, p4, "G100 Starlight Relic"),
                ZoneKind::Battlefield,
                None,
            );
            session.engine_mut().register_card_in_zone(
                make_land(s3_plains.0, p4, "G100 Plains", vec![Color::White]),
                ZoneKind::Battlefield,
                None,
            );
        },
    );

    let mut harness =
        LoopbackPodHarness::start_with_setup(HarnessConfig::four_humans(0x6100_0001), Some(hook))
            .expect("start 4p loopback pod");
    harness.keep_all_human_hands().expect("keep all hands");
    for seat in 0..4u8 {
        let snap = harness.wait_for_active_game(seat).expect("active game");
        assert_eq!(snap.session_phase, SessionPhase::ActiveGame);
    }

    // Seat 0 passes priority -> Seat 1 has zero non-pass legal moves (Smart Auto-Pass F6).
    let _ = harness
        .send_command_expect_ok(0, ClientCommand::PassPriority)
        .expect("seat 0 pass");
    harness
        .wait_until("seat 1 holds priority", |h| {
            h.seat(1).is_ok_and(|s| {
                s.last_snapshot
                    .as_ref()
                    .is_some_and(|sn| sn.priority_player == Some(PlayerId(2)))
            })
        })
        .expect("seat 1 prio");
    let s1_non_pass: Vec<_> = harness
        .seat(1)
        .expect("seat 1")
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
        "seat 1 should be Smart Auto-Pass F6 eligible, got {s1_non_pass:?}"
    );

    // Seat 1 passes -> Seat 2 retains priority with its instant / Mountain.
    let _ = harness
        .send_command_expect_ok(1, ClientCommand::PassPriority)
        .expect("seat 1 pass");
    harness
        .wait_until("seat 2 holds priority", |h| {
            h.seat(2).is_ok_and(|s| {
                s.last_snapshot
                    .as_ref()
                    .is_some_and(|sn| sn.priority_player == Some(PlayerId(3)))
            })
        })
        .expect("seat 2 prio");
    let s2_snap = harness
        .seat(2)
        .expect("seat 2")
        .last_snapshot
        .as_ref()
        .expect("snap");
    assert!(s2_snap.legal_actions.iter().any(|a| {
        matches!(
            a.command,
            ClientCommand::CastSpell { object_id, .. }
                | ClientCommand::AutoTapAndCast { object_id, .. }
                if object_id == s2_instant
        ) || matches!(
            a.command,
            ClientCommand::TapForMana { object_id, .. } if object_id == s2_mountain
        )
    }));

    // Seat 2 passes -> Seat 3 retains priority with its activated relic / Plains.
    let _ = harness
        .send_command_expect_ok(2, ClientCommand::PassPriority)
        .expect("seat 2 pass");
    harness
        .wait_until("seat 3 holds priority", |h| {
            h.seat(3).is_ok_and(|s| {
                s.last_snapshot
                    .as_ref()
                    .is_some_and(|sn| sn.priority_player == Some(PlayerId(4)))
            })
        })
        .expect("seat 3 prio");
    let s3_snap = harness
        .seat(3)
        .expect("seat 3")
        .last_snapshot
        .as_ref()
        .expect("snap");
    assert!(s3_snap.legal_actions.iter().any(|a| {
        matches!(a.command, ClientCommand::ActivateAbility { source, .. } if source == s3_relic)
            || matches!(
                a.command,
                ClientCommand::TapForMana { object_id, .. } if object_id == s3_plains
            )
    }));

    // Strict wire redaction + sentinel isolation across BOTH raw JSON and ArenaGuiState.
    let audit = harness.audit_wire_redaction().expect("wire audit");
    assert!(audit.zero_hidden_info_leaks);
    assert!(audit.snapshots_audited >= 4);
    assert_eq!(audit.seats_audited, 4);

    let truth = harness.ground_truth().expect("ground truth");

    for viewer in 0..4usize {
        let sc = harness.seat(viewer as u8).expect("viewer seat");
        let latest = sc.last_snapshot.as_ref().expect("latest snap");
        let own_hand_names: BTreeSet<&str> =
            latest.viewer_hand.iter().map(|c| c.name.as_str()).collect();
        let own_hand_ids: BTreeSet<u64> =
            latest.viewer_hand.iter().map(|c| c.object_id.0).collect();

        for (own_id, own_name) in &hand_sentinels[viewer] {
            assert!(
                latest
                    .viewer_hand
                    .iter()
                    .any(|c| c.object_id.0 == *own_id && c.name == *own_name),
                "viewer {viewer} must see own hand sentinel {own_name}"
            );
        }
        for raw in &sc.raw_snapshots {
            assert_no_spoiler("raw_snapshot", raw);
            let val: serde_json::Value = serde_json::from_str(raw).expect("parse raw json");
            if let Some(obj) = val.as_object() {
                for key in ["library", "library_order", "deck_order"] {
                    assert!(!obj.contains_key(key), "exposed forbidden key `{key}`");
                }
            }
            let mut leaked_ids = BTreeSet::new();
            collect_json_object_ids(&val, &mut leaked_ids);

            for (owner, cards) in hand_sentinels.iter().enumerate() {
                if owner == viewer {
                    continue;
                }
                for (sid, sname) in cards {
                    assert!(!raw.contains(sname), "wire leaked opponent hand {sname}");
                    assert!(
                        !leaked_ids.contains(sid),
                        "wire leaked opponent hand id {sid}"
                    );
                }
            }
            // Any library sentinel still in ANY player's library (including viewer's own!) MUST NEVER
            // appear on the wire; a card legitimately drawn into the viewer's own hand on Turn 1
            // is permitted ONLY for its owning viewer.
            for (owner, libs) in lib_sentinels.iter().enumerate() {
                let owner_pid = PlayerId(u32::try_from(owner + 1).expect("owner pid"));
                let owner_lib = truth.library_order.get(&owner_pid);
                for (sid, sname) in libs {
                    let still_in_library =
                        owner_lib.is_some_and(|order| order.contains(&ObjectId(*sid)));
                    let drawn_by_self = owner == viewer
                        && own_hand_ids.contains(sid)
                        && own_hand_names.contains(sname.as_str());
                    if still_in_library || !drawn_by_self {
                        assert!(
                            !raw.contains(sname),
                            "wire leaked library card {sname} (owner={owner}, viewer={viewer}, still_in_lib={still_in_library})"
                        );
                        assert!(
                            !leaked_ids.contains(sid),
                            "wire leaked library id {sid} (owner={owner}, viewer={viewer}, still_in_lib={still_in_library})"
                        );
                    }
                }
            }
        }
        let table = sc.gui.table.as_ref().expect("gui table projected");
        let gui_json = serde_json::to_string(table).expect("serialize gui table");
        assert_no_spoiler("gui_table", &gui_json);
        for (owner, cards) in hand_sentinels.iter().enumerate() {
            if owner == viewer {
                continue;
            }
            for (sid, sname) in cards {
                assert!(
                    !gui_json.contains(sname),
                    "gui leaked opponent hand {sname}"
                );
                assert!(
                    !gui_json.contains(&sid.to_string()),
                    "gui leaked opponent hand id {sid}"
                );
            }
        }
    }

    let summary_ascii = format!(
        "seats={} snapshots={} max_bytes={} leaks={}",
        audit.seats_audited,
        audit.snapshots_audited,
        audit.max_snapshot_bytes,
        !audit.zero_hidden_info_leaks
    );
    assert_pure_printable_ascii("e2e_audit_summary", &summary_ascii);
    assert_no_spoiler("e2e_audit_summary", &summary_ascii);

    harness.shutdown();
}

#[test]
fn g100_purple_team_g97_3_protocol_and_spectator_replay_denial() {
    // 1. Oversized payload rejected before allocation/deserialization.
    let oversized = vec![b'a'; DEFAULT_MAX_PAYLOAD_BYTES + 1];
    assert!(matches!(
        encode_raw_frame(
            SERVER_SEAT_ID,
            CHANNEL_CONTROL,
            1,
            0,
            &oversized,
            DEFAULT_MAX_PAYLOAD_BYTES
        ),
        Err(TcpNetError::PayloadTooLarge { .. })
    ));

    // 2. Deeply-nested JSON bomb rejected.
    let bomb = format!(
        "{}{}",
        "{".repeat(MAX_JSON_NESTING_DEPTH + 4),
        "}".repeat(MAX_JSON_NESTING_DEPTH + 4)
    );
    let mut bomb_buf = encode_raw_frame(
        SERVER_SEAT_ID,
        CHANNEL_CONTROL,
        1,
        0,
        bomb.as_bytes(),
        DEFAULT_MAX_PAYLOAD_BYTES,
    )
    .expect("encode bomb frame");
    assert!(matches!(
        try_pop_client_frame(&mut bomb_buf, DEFAULT_MAX_PAYLOAD_BYTES),
        Err(TcpNetError::JsonNestingTooDeep { .. })
    ));

    // 3. Channel smuggling rejected.
    let list_json = serde_json::to_vec(&DedicatedClientMsg::ListRooms).expect("serialize");
    let mut smuggled = encode_raw_frame(
        SERVER_SEAT_ID,
        CHANNEL_SYNC,
        1,
        0,
        &list_json,
        DEFAULT_MAX_PAYLOAD_BYTES,
    )
    .expect("encode smuggled frame");
    assert!(matches!(
        try_pop_client_frame(&mut smuggled, DEFAULT_MAX_PAYLOAD_BYTES),
        Err(TcpNetError::ChannelMismatch {
            expected: CHANNEL_CONTROL,
            got: CHANNEL_SYNC
        })
    ));

    // 4. BiDi / control-char spoofing rejected.
    assert!(validate_display_text("Stelle\u{202E}Admin", "player_name", 64).is_err());
    assert!(validate_display_text("Valid\nName", "player_name", 64).is_err());
    assert!(validate_display_text("Stelle", "player_name", 64).is_ok());

    // 5. Live DedicatedCommanderServer: spectator redaction, mid-game replay denial, 0xFF seat enforcement.
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind dedicated server");
    let addr = server.local_addr();

    let mut host = DedicatedServerClient::connect_with_timeout(addr, IO_TIMEOUT).expect("host");
    host.create_room(CreateRoomRequest {
        name: "G100 Parity Pod".to_owned(),
        format: FormatId::Commander,
        max_seats: 4,
        password: None,
        allow_spectators: true,
        chess_clock_secs: 0,
        creator_name: "Stelle".to_owned(),
        deck_id: DeckId::AstralExpress,
        submitted_deck: None,
        seed: Some(0x6100_9703),
    })
    .expect("create room");
    let room_id = wait_for_msg(&mut host, "room created", |m| match m {
        DedicatedServerMsg::RoomCreated { room_id, .. } => Some(room_id),
        _ => None,
    });
    for (seat_idx, bot_name, deck) in [
        (1u8, "March", DeckId::BelobogCitadel),
        (2u8, "Dan Heng", DeckId::XianzhouLuofu),
        (3u8, "Himeko", DeckId::PenaconyReverie),
    ] {
        host.set_bot_seat(seat_idx, true, Some(bot_name.to_owned()), Some(deck))
            .expect("set bot seat");
    }

    let mut spec = DedicatedServerClient::connect_with_timeout(addr, IO_TIMEOUT).expect("spec");
    spec.spectate_room(room_id, "Observer").expect("spectate");
    wait_for_msg(&mut spec, "spectating room", |m| match m {
        DedicatedServerMsg::SpectatingRoom { .. } => Some(()),
        _ => None,
    });

    host.start_match().expect("start match");
    let host_hand_ids: Vec<u64> = wait_for_msg(&mut host, "host match started", |m| match m {
        DedicatedServerMsg::MatchStarted { snapshot, .. } => {
            Some(snapshot.viewer_hand.iter().map(|c| c.object_id.0).collect())
        }
        _ => None,
    });
    assert!(!host_hand_ids.is_empty());

    let spec_snap = wait_for_msg(&mut spec, "spectator match started", |m| match m {
        DedicatedServerMsg::SpectatorMatchStarted { snapshot, .. } => Some(snapshot),
        _ => None,
    });
    let spec_json = serde_json::to_string(&spec_snap).expect("serialize spectator snapshot");
    let spec_val: serde_json::Value = serde_json::from_str(&spec_json).expect("parse spec json");
    let mut spec_object_ids = BTreeSet::new();
    collect_json_object_ids(&spec_val, &mut spec_object_ids);
    assert_no_spoiler("spectator_snapshot", &spec_json);
    for hid in &host_hand_ids {
        assert!(
            !spec_snap.public_object_ids.contains(hid),
            "spectator public_object_ids leaked host hand id {hid}"
        );
        assert!(
            !spec_object_ids.contains(hid),
            "spectator JSON object_id field leaked host hand id {hid}"
        );
    }

    // Mid-game spectator RequestReplay MUST be denied.
    spec.request_replay().expect("spec request replay");
    let replay_err = wait_for_msg(&mut spec, "spectator replay denied", |m| match m {
        DedicatedServerMsg::Error { message } => Some(message),
        DedicatedServerMsg::ReplayExport { .. } => {
            panic!("spectator must never receive mid-game replay export")
        }
        _ => None,
    });
    assert_pure_printable_ascii("spectator_replay_err", &replay_err);
    assert!(replay_err.contains("spectators cannot export replays"));

    // Spectator gameplay command MUST be rejected.
    spec.submit_command(ClientCommand::PassPriority)
        .expect("spec submit cmd");
    wait_for_msg(&mut spec, "spectator cmd rejected", |m| match m {
        DedicatedServerMsg::CommandRejected { .. } => Some(()),
        _ => None,
    });

    // Unseated raw client spoofing seat byte 0 (instead of SERVER_SEAT_ID = 0xFF) MUST fail closed.
    let mut raw = raw_connect(addr);
    let spoofed = encode_client_frame(
        0,
        1,
        0,
        &DedicatedClientMsg::ListRooms,
        DEFAULT_MAX_PAYLOAD_BYTES,
    )
    .expect("encode spoofed frame");
    raw.write_all(&spoofed).expect("write spoofed frame");
    let spoof_err = read_server_error(&mut raw).expect("spoofed seat error");
    assert_pure_printable_ascii("spoof_err", &spoof_err);
    assert!(spoof_err.contains("0xFF"));

    host.disconnect();
    spec.disconnect();
    server.shutdown();
}

#[test]
fn g100_odds_rail_g96_1_g96_4_public_only_tracker_and_hud_parity() {
    let mut harness =
        LoopbackPodHarness::start(HarnessConfig::four_humans(0x6100_9640)).expect("start 4p pod");
    harness.keep_all_human_hands().expect("keep hands");
    let viewer_snap = harness.wait_for_active_game(0).expect("viewer active snap");
    let truth = harness.ground_truth().expect("ground truth");

    let viewer = PlayerId(1);
    let deck_catalog: Vec<(String, u32, Vec<CardCategory>)> = vec![
        (
            "Astral Express Land".to_owned(),
            36,
            vec![CardCategory::Land],
        ),
        (
            "Starlight Removal".to_owned(),
            12,
            vec![CardCategory::Removal, CardCategory::Interaction],
        ),
        ("Trailblaze Ramp".to_owned(), 10, vec![CardCategory::Ramp]),
        ("Nameless Threat".to_owned(), 20, vec![CardCategory::Threat]),
        ("Express Miracle Out".to_owned(), 4, vec![CardCategory::Out]),
    ];

    // G96.1: Bot-AI odds snapshot and mulligan evaluation strictly from redacted view.
    let bot_snapshot =
        build_deck_odds_snapshot_from_view(viewer, &viewer_snap, deck_catalog.clone());
    assert!(bot_snapshot.remaining_library > 0);
    let mull_report = choose_mulligan_with_odds_from_view(
        viewer,
        &viewer_snap,
        BotPersonality::BronyaTempoMidrange,
        36,
        14,
    );
    assert_pure_printable_ascii("mulligan_rationale", &mull_report.rationale);
    assert_no_spoiler("mulligan_rationale", &mull_report.rationale);

    let mut tracker = OpponentSeenTracker::default();
    let threat_est = estimate_opponent_interaction_threat(viewer, &viewer_snap, Some(&tracker));
    assert_eq!(threat_est.opponents.len(), 3);

    // Record strictly public zones into the tracker matching what HUD receives.
    for seat in &viewer_snap.seats {
        if seat.player == viewer {
            continue;
        }
        for card in &seat.battlefield {
            tracker.record_public_object(
                seat.player,
                card.object_id,
                &card.name,
                PublicZoneSource::Battlefield,
                CardCategory::Threat,
            );
        }
        for card in &seat.graveyard {
            tracker.record_public_object(
                seat.player,
                card.object_id,
                &card.name,
                PublicZoneSource::Graveyard,
                CardCategory::Interaction,
            );
        }
        for card in &seat.command_zone {
            tracker.record_public_object(
                seat.player,
                card.object_id,
                &card.name,
                PublicZoneSource::Exile,
                CardCategory::Threat,
            );
        }
    }

    // Zero hidden-hand/library leak check against authoritative GroundTruthZones.
    for opp_pid in [PlayerId(2), PlayerId(3), PlayerId(4)] {
        let seen_names: BTreeSet<String> = tracker
            .seen_cards(opp_pid)
            .into_iter()
            .map(|r| r.card_name)
            .collect();
        let opp_idx = opp_pid.0 as usize - 1;
        if let Some(hidden_hand) = truth.hand_names.get(&opp_pid) {
            let public_names: BTreeSet<String> = viewer_snap.seats[opp_idx]
                .battlefield
                .iter()
                .chain(viewer_snap.seats[opp_idx].graveyard.iter())
                .chain(viewer_snap.seats[opp_idx].command_zone.iter())
                .map(|c| c.name.clone())
                .collect();
            for name in hidden_hand {
                if !public_names.contains(name) {
                    assert!(
                        !seen_names.contains(name),
                        "OpponentSeenTracker leaked hidden hand card `{name}` for {opp_pid}"
                    );
                }
            }
        }
    }

    // G96.4: Build HUD OddsOverlayViewModel with identical remaining library counts and assert parity.
    let overlay_entries: Vec<OverlayCardInput> = deck_catalog
        .iter()
        .map(|(name, copies, cats)| OverlayCardInput::new(name.clone(), 2, *copies, cats.clone()))
        .collect();
    let opponent_public_seats: Vec<OpponentPublicSeatState> = viewer_snap
        .seats
        .iter()
        .filter(|s| s.player != viewer)
        .map(|s| OpponentPublicSeatState::new(s.player, &s.display_name, s.hand_count as u32, 0))
        .collect();
    let rem_lib_total: u32 = deck_catalog.iter().map(|(_, c, _)| *c).sum();

    for viewport in [VIEWPORT_1280X720, VIEWPORT_1318X768] {
        for mode in OverlayMode::ALL {
            let vm = OddsOverlayViewModel::build(&OddsOverlayRequest {
                mode,
                dock_side: HudDockSide::Right,
                viewport,
                remaining_library: rem_lib_total,
                deck_entries: &overlay_entries,
                opponent_seats: &opponent_public_seats,
                opponent_tracker: &tracker,
            });
            assert!(vm.layout.panel.all_sub_rects_disjoint_and_inside());
            assert_eq!(vm.my_deck_odds.snapshot.remaining_library, rem_lib_total);
            assert_eq!(vm.opponent_seen.seats.len(), 3);
            for line in vm.render_ascii_lines() {
                assert_pure_printable_ascii("odds_overlay_ascii", &line);
                assert_no_spoiler("odds_overlay_ascii", &line);
            }
        }
    }

    // Direct numeric parity between collapsed pill and MyDeckOdds snapshot.
    let vm_collapsed = OddsOverlayViewModel::build(&OddsOverlayRequest {
        mode: OverlayMode::Collapsed,
        dock_side: HudDockSide::Right,
        viewport: VIEWPORT_1280X720,
        remaining_library: rem_lib_total,
        deck_entries: &overlay_entries,
        opponent_seats: &opponent_public_seats,
        opponent_tracker: &tracker,
    });
    let vm_deck = vm_collapsed.with_mode(OverlayMode::MyDeckOdds);
    assert_eq!(
        vm_collapsed.collapsed_pill.remaining_library,
        vm_deck.my_deck_odds.snapshot.remaining_library
    );
    assert_eq!(
        vm_collapsed.collapsed_pill.land_draw_one_bps,
        vm_deck
            .my_deck_odds
            .snapshot
            .category_odds(CardCategory::Land)
            .map_or(0, |o| o.draw_one_bps)
    );

    harness.shutdown();
}

#[test]
fn g100_hsr_persona_and_aeon_aha_narrator_commercial_gate_g96_2() {
    assert_eq!(FALLBACK_VOICE_ID, COMMERCIAL_NARRATOR_UUID);

    // Every HSR persona across all events produces pure-ASCII, spoiler-free directives
    // and enforces Commercial fallback UUID 00613a3b-6460-4b4c-81df-13b06418310e.
    for persona in HsrPersonaId::ALL {
        for event in PersonaGameEvent::ALL {
            let prompt = PersonaTurnPrompt {
                character: persona,
                turn_number: 6,
                board_summary: "Four players active, stack clear, open mana visible.".to_owned(),
                outs_bps: 650, // < 8.00% miracle window
                recent_event: event,
                commander_tax: 6,
                token_count: TOKEN_EXPLOSION_THRESHOLD,
                seed: 0x6100_9620,
            };
            let directive = build_deterministic_directive(&prompt);
            assert!(directive.stem_intensity_hint <= PERSONA_BPS_SCALE);
            check_ascii_and_spoiler("banter_line", &directive.banter_line)
                .expect("banter ascii+spoiler");
            assert_pure_printable_ascii("persona_banter", &directive.banter_line);
            assert_no_spoiler("persona_banter", &directive.banter_line);

            let mirror = PersonaDirectiveMirror {
                speaker_id: persona.slug().to_owned(),
                banter_line: directive.banter_line,
                emotion_tag: directive.emotion_tag,
                omnivoice_cue: directive.omnivoice_cue,
                qwen_tts_style: directive.qwen_tts_style,
                stem_intensity_hint: directive.stem_intensity_hint,
                used_fallback: true,
            };

            let commercial_cue = route_dynamic_narration(&DynamicNarrationContext {
                base_event: VoiceEventKind::CommanderCast,
                topdeck_out_bps: None,
                token_count: 1,
                commander_tax: 0,
                pvpve_betrayal: false,
                distribution_profile: DistributionProfile::Commercial,
                persona_directive: Some(mirror),
                seed: 42,
            });
            assert_eq!(commercial_cue.voice_id, COMMERCIAL_NARRATOR_UUID);
            assert_eq!(commercial_cue.fallback_voice_id, COMMERCIAL_NARRATOR_UUID);
            assert!(!commercial_cue.non_commercial_only);
            assert_pure_printable_ascii("commercial_cue_line", &commercial_cue.line);
            assert_no_spoiler("commercial_cue_line", &commercial_cue.line);
        }
    }

    // Trigger precedence: PvPvE betrayal > 100K swarm > <8% topdeck > tax >= +6.
    let betrayal = route_dynamic_narration(&DynamicNarrationContext {
        base_event: VoiceEventKind::CommanderCast,
        topdeck_out_bps: Some(MIRACLE_TOPDECK_OUTS_BPS - 100),
        token_count: TOKEN_EXPLOSION_THRESHOLD,
        commander_tax: COMMANDER_TAX_SPIKE_THRESHOLD,
        pvpve_betrayal: true,
        distribution_profile: DistributionProfile::Commercial,
        persona_directive: None,
        seed: 1,
    });
    assert_eq!(
        betrayal.trigger_reason,
        NarrationTriggerReason::PvpveBetrayal
    );
    assert_eq!(betrayal.speaker_id, AHA_NARRATOR_SPEAKER_ID);
    assert_eq!(betrayal.voice_id, COMMERCIAL_NARRATOR_UUID);
    assert_eq!(betrayal.priority, CuePriority::Dramatic);

    let swarm = route_dynamic_narration(&DynamicNarrationContext {
        base_event: VoiceEventKind::CommanderCast,
        topdeck_out_bps: Some(MIRACLE_TOPDECK_OUTS_BPS - 100),
        token_count: TOKEN_EXPLOSION_THRESHOLD,
        commander_tax: COMMANDER_TAX_SPIKE_THRESHOLD,
        pvpve_betrayal: false,
        distribution_profile: DistributionProfile::Commercial,
        persona_directive: None,
        seed: 2,
    });
    assert_eq!(
        swarm.trigger_reason,
        NarrationTriggerReason::TokenExplosion100k
    );
    assert_eq!(swarm.priority, CuePriority::Critical);

    let miracle = route_dynamic_narration(&DynamicNarrationContext {
        base_event: VoiceEventKind::CommanderCast,
        topdeck_out_bps: Some(MIRACLE_TOPDECK_OUTS_BPS - 1),
        token_count: 10,
        commander_tax: 2,
        pvpve_betrayal: false,
        distribution_profile: DistributionProfile::Commercial,
        persona_directive: None,
        seed: 3,
    });
    assert_eq!(
        miracle.trigger_reason,
        NarrationTriggerReason::TopdeckMiracleUnder8Pct
    );

    let tax_spike = route_dynamic_narration(&DynamicNarrationContext {
        base_event: VoiceEventKind::CommanderCast,
        topdeck_out_bps: None,
        token_count: 4,
        commander_tax: COMMANDER_TAX_SPIKE_THRESHOLD,
        pvpve_betrayal: false,
        distribution_profile: DistributionProfile::NonCommercial,
        persona_directive: None,
        seed: 4,
    });
    assert_eq!(
        tax_spike.trigger_reason,
        NarrationTriggerReason::CommanderTaxSpike
    );

    // Fail-closed spoiler firewall rejects injected restricted v4.x token in BOTH crates.
    let spoiler = restricted_spoiler_token();
    let poisoned_json = format!(
        r#"{{"banter_line":"Behold {spoiler}","emotion_tag":"smug","omnivoice_cue":"[chuckle]","qwen_tts_style":"wry","tactical_bias":"balanced","stem_intensity_hint":5000}}"#
    );
    assert!(matches!(
        parse_and_validate_directive_json(&poisoned_json),
        Err(PersonaValidationError::SpoilerLeak { .. })
    ));

    let poisoned_mirror = PersonaDirectiveMirror {
        speaker_id: "aventurine".to_owned(),
        banter_line: format!("Calling {spoiler} to the table."),
        emotion_tag: "smug".to_owned(),
        omnivoice_cue: "[chuckle]".to_owned(),
        qwen_tts_style: "wry".to_owned(),
        stem_intensity_hint: 6_000,
        used_fallback: false,
    };
    let sanitized = route_dynamic_narration(&DynamicNarrationContext {
        base_event: VoiceEventKind::CommanderCast,
        topdeck_out_bps: None,
        token_count: 1,
        commander_tax: 0,
        pvpve_betrayal: false,
        distribution_profile: DistributionProfile::NonCommercial,
        persona_directive: Some(poisoned_mirror),
        seed: 5,
    });
    assert_eq!(sanitized.speaker_id, AHA_NARRATOR_SPEAKER_ID);
    assert_eq!(sanitized.voice_id, COMMERCIAL_NARRATOR_UUID);
    assert!(sanitized.fallback_applied);
    assert_no_spoiler("sanitized_cue", &sanitized.line);
}

#[test]
fn g100_rules_ecs_g95_1_g94_5_pw_saga_dfc_redirect_swarm_and_autopass() {
    let mut app = build_headless_rules_app(false);
    let players = [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let seats = spawn_match_pod(
        app.world_mut(),
        &players,
        FormatRules::Commander,
        TurnStep::PrecombatMain,
    )
    .expect("spawn 4p pod");

    let p1_cmd = find_zone_entity(
        app.world_mut(),
        ZoneKind::Command,
        Some(seats[&PlayerId(1)]),
    )
    .unwrap();
    let p1_gy = find_zone_entity(
        app.world_mut(),
        ZoneKind::Graveyard,
        Some(seats[&PlayerId(1)]),
    )
    .unwrap();
    let p2_hand =
        find_zone_entity(app.world_mut(), ZoneKind::Hand, Some(seats[&PlayerId(2)])).unwrap();
    let stack_zone = find_zone_entity(app.world_mut(), ZoneKind::Stack, None).unwrap();

    // 1. G95.1 CR 712 Transforming DFC (Firefly -> SAM) preserves identity/counters/attachments.
    let firefly_face = DfcFaceSpec::creature(
        "Firefly, Dreamer of Glamoth",
        CardDefId::new("g100_firefly_front"),
        3,
        2,
        3,
    )
    .legendary();
    let sam_face = DfcFaceSpec::creature(
        "SAM, Molten Knight",
        CardDefId::new("g100_sam_back"),
        0,
        6,
        5,
    )
    .legendary()
    .with_ability("flying");
    let firefly = spawn_dfc(
        app.world_mut(),
        ObjectId(2_001),
        DfcState::new(firefly_face, sam_face),
        PlayerId(1),
        ZoneKind::Battlefield,
        0,
    )
    .unwrap();
    let frame = spawn_card_in_zone(
        app.world_mut(),
        ObjectId(2_002),
        PrintedCharacteristics::artifact("Glamoth Frame", 2).with_subtype("Equipment"),
        PlayerId(1),
        ZoneKind::Battlefield,
        1,
    )
    .unwrap();
    push_and_run(
        &mut app,
        RulesAction::Attach {
            attachment: ObjectId(2_002),
            target: ObjectId(2_001),
        },
    );
    push_and_run(
        &mut app,
        RulesAction::AddCounters {
            target: ObjectId(2_001),
            kind: SolverCounterKind::PlusOnePlusOne,
            amount: 2,
        },
    );
    let _ = app.world_mut().entity_mut(firefly).insert(Tapped);
    let id_before = *app.world().get::<ObjectIdentity>(firefly).unwrap();
    push_and_run(
        &mut app,
        RulesAction::TransformPermanent {
            object_id: ObjectId(2_001),
        },
    );
    assert_eq!(
        *app.world().get::<ObjectIdentity>(firefly).unwrap(),
        id_before
    );
    assert!(app.world().get::<Tapped>(firefly).is_some());
    assert_eq!(app.world().get::<AttachedTo>(frame).unwrap().0, firefly);
    assert_eq!(
        app.world()
            .get::<DfcComponent>(firefly)
            .unwrap()
            .0
            .current_face,
        DfcFace::Back
    );
    let eff = app
        .world()
        .get::<EffectiveCharacteristics>(firefly)
        .unwrap();
    assert_eq!(eff.name, "SAM, Molten Knight");
    assert_eq!(eff.mana_value, 3); // CR 712.8e keeps front face mana value

    // 2. G95.1 CR 306 Planeswalker (Kafka): guards + lethal combat damage -> CR 704.5i SBA.
    let kafka = spawn_planeswalker(
        app.world_mut(),
        ObjectId(2_101),
        PrintedCharacteristics::planeswalker("Kafka, Whisper of Fate", 4),
        PlayerId(1),
        ZoneKind::Battlefield,
        2,
        3,
    )
    .unwrap();
    push_and_run(
        &mut app,
        RulesAction::ActivateLoyalty {
            player: PlayerId(2),
            object_id: ObjectId(2_101),
            delta: 1,
        },
    );
    assert_eq!(app.world().resource::<ActionAuditLog>().rollbacks, 1);
    push_and_run(
        &mut app,
        RulesAction::ActivateLoyalty {
            player: PlayerId(1),
            object_id: ObjectId(2_101),
            delta: 1,
        },
    );
    assert_eq!(
        app.world()
            .get::<PlaneswalkerComponent>(kafka)
            .unwrap()
            .0
            .loyalty_counters,
        4
    );
    assert_eq!(
        app.world()
            .get::<Counters>(kafka)
            .unwrap()
            .named
            .get("loyalty")
            .copied(),
        Some(4)
    );
    push_and_run(
        &mut app,
        RulesAction::DealDamage {
            source: None,
            target_player: None,
            target_permanent: Some(ObjectId(2_101)),
            amount: 4,
            is_combat: true,
            is_commander: false,
        },
    );
    assert_eq!(app.world().get::<InZone>(kafka).unwrap().0, p1_gy);
    assert!(
        app.world()
            .resource::<RulesEventLog>()
            .sbas_applied
            .iter()
            .any(|e| e.entity == kafka && e.kind == SbaKind::PlaneswalkerZeroLoyalty)
    );

    // 3. G95.1 CR 714 Saga: advancing Draw -> PrecombatMain triggers Chapter I.
    app.world_mut()
        .resource_mut::<TurnOrderResource>()
        .current_step = TurnStep::Draw;
    let saga_state = SagaState::new(
        2,
        [
            (1, "I - Chronicle of Okhema"),
            (2, "II - Rekindled Coreflame"),
        ],
    );
    let saga = spawn_saga(
        app.world_mut(),
        ObjectId(2_201),
        PrintedCharacteristics::saga("Song of Amphoreus", 3),
        PlayerId(1),
        ZoneKind::Battlefield,
        3,
        saga_state,
    )
    .unwrap();
    push_and_run(&mut app, RulesAction::AdvanceStep);
    assert_eq!(
        app.world()
            .get::<SagaComponent>(saga)
            .unwrap()
            .0
            .lore_counters,
        1
    );
    let stack_labels: Vec<String> = app
        .world_mut()
        .query::<(&InZone, &StackEntryData)>()
        .iter(app.world())
        .filter(|(iz, _)| iz.0 == stack_zone)
        .map(|(_, d)| d.label.clone())
        .collect();
    assert!(stack_labels.contains(&"I - Chronicle of Okhema".to_owned()));

    // 4. G94.5 CR 903.9b Command Zone redirect (ECS + core kernel parity).
    let cmd1 = spawn_commander(
        app.world_mut(),
        ObjectId(2_301),
        PrintedCharacteristics::creature("Stelle, Astral Captain", 3, 3, 3).legendary(),
        PlayerId(1),
    )
    .unwrap();
    let cmd2 = spawn_commander(
        app.world_mut(),
        ObjectId(2_302),
        PrintedCharacteristics::creature("March, Six-Phased", 3, 2, 4).legendary(),
        PlayerId(2),
    )
    .unwrap();
    app.world_mut().resource_mut::<ReplacementRegistry>().rules = vec![
        ReplacementRule::CommanderRedirectToCommandZone,
        ReplacementRule::CommanderRedirectHandOrLibrary {
            owner: Some(PlayerId(1)),
            owner_opts_in: true,
        },
    ];
    push_and_run(
        &mut app,
        RulesAction::MoveZone {
            object_id: ObjectId(2_301),
            to_zone: ZoneKind::Hand,
            owner: Some(PlayerId(1)),
        },
    );
    assert_eq!(app.world().get::<InZone>(cmd1).unwrap().0, p1_cmd);
    push_and_run(
        &mut app,
        RulesAction::MoveZone {
            object_id: ObjectId(2_302),
            to_zone: ZoneKind::Hand,
            owner: Some(PlayerId(2)),
        },
    );
    assert_eq!(app.world().get::<InZone>(cmd2).unwrap().0, p2_hand);

    // Core kernel parity check for CR 903.9b replacement helper.
    let hand_event = ReplacementEvent::ZoneChange {
        object_id: ObjectId(2_301),
        commander_status: CommanderStatus::Commander,
        from: ZoneKind::Battlefield,
        to: ZoneKind::Hand,
    };
    assert!(matches!(
        apply_commander_hand_or_library_replacement(hand_event, true, 77),
        ReplacementOutcome::Replaced { .. }
    ));
    assert!(matches!(
        apply_commander_hand_or_library_replacement(hand_event, false, 77),
        ReplacementOutcome::Unchanged(_)
    ));

    // 5. G94.5 100,000-token swarm SBA sweep in O(buckets).
    let insect_key = TokenEquivalenceKey::new_token(0x2001, PlayerId(1).0, PlayerId(1).0);
    let sap_key = TokenEquivalenceKey::new_token(0x2002, PlayerId(1).0, PlayerId(1).0);
    let (insect_ent, insect_bucket) = spawn_token_swarm_bucket(
        app.world_mut(),
        ObjectId(2_401),
        PrintedCharacteristics::creature("Insect Token", 0, 1, 1),
        PlayerId(1),
        insect_key,
        97_500,
    )
    .unwrap();
    let _ = spawn_token_swarm_bucket(
        app.world_mut(),
        ObjectId(2_402),
        PrintedCharacteristics::creature("Saproling Token", 0, 1, 1),
        PlayerId(1),
        sap_key,
        2_500,
    )
    .unwrap();
    let _ = split_token_swarm_bucket(
        app.world_mut(),
        insect_bucket,
        37,
        TokenMutation::AddDamage(3),
    )
    .unwrap();
    let _ = split_token_swarm_bucket(
        app.world_mut(),
        insect_bucket,
        1_250,
        TokenMutation::AddMinusOneCounters(1),
    )
    .unwrap();
    assert_eq!(
        app.world()
            .resource::<TokenSwarmRegistry>()
            .total_token_count(),
        100_000
    );
    push_and_run(
        &mut app,
        RulesAction::MoveZone {
            object_id: ObjectId(2_402),
            to_zone: ZoneKind::Hand,
            owner: Some(PlayerId(1)),
        },
    );
    let surviving = 100_000_u64 - 37 - 1_250 - 2_500;
    assert_eq!(
        app.world_mut()
            .query_filtered::<Entity, With<TokenEntity>>()
            .iter(app.world())
            .count(),
        1
    );
    assert_eq!(
        app.world().get::<TokenStackCount>(insect_ent).unwrap().0,
        surviving
    );
    let stats = app.world().resource::<SwarmRulesStats>().clone();
    assert_eq!(stats.total_tokens, surviving);
    assert_eq!(stats.sba_tokens_destroyed, 3_787);

    // 6. SmartAutoPassPolicy F6 gating matrix.
    let mut policy = SmartAutoPassPolicy::default();
    assert!(policy.should_auto_pass(PlayerId(2), TurnStep::PrecombatMain, 0, false));
    assert!(!policy.should_auto_pass(PlayerId(2), TurnStep::PrecombatMain, 1, false));
    assert!(!policy.should_auto_pass(PlayerId(2), TurnStep::PrecombatMain, 0, true));
    let _ = policy.full_control_seats.insert(PlayerId(2));
    assert!(!policy.should_auto_pass(PlayerId(2), TurnStep::PrecombatMain, 0, false));
    let _ = policy.stop_steps.insert(TurnStep::Upkeep);
    assert!(!policy.should_auto_pass(PlayerId(3), TurnStep::Upkeep, 0, false));
    assert!(policy.should_auto_pass(PlayerId(3), TurnStep::PrecombatMain, 0, false));
}
