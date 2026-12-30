//! End-to-end 4-player + Spectator Commander multiplayer QA gauntlet.
//!
//! Exercises the full integrated stack together:
//! - `ef-decklist-import` (Moxfield `.txt`, Archidekt `.txt` `[Commander{top}]`, MTGA `.txt`, EDHREC `.txt`)
//! - `ef-commander-deck-compiler` (strict offline catalog resolution, legality, `CommanderLiveSession` loading)
//! - `ef-commander-dedicated-server` (real `127.0.0.1:0` TCP server, 4 players + 1 spectator,
//!   lobby discovery, password gating, Rule-0 admin authority, London mulligans, turn progression,
//!   F6/F2 auto-yield, chess clock tick, strict spectator redaction, mid-game disconnect/reconnect
//!   with full-state catchup, and deterministic `.efreplay` JSONL verification)
//! - `ef-arena-client-ux` (`LobbyBrowserState`, `TargetingOverlay`, `StackInspectorState`,
//!   `ZoneDrawerState`, `CardInspectorPanel`, `BlockerOrderModal`, `CommandZonePromptModal`, `PhaseStopsBar`)
//! - `ef-commander-rules-bridge` (CR 601 hybrid/twobrid/Phyrexian/X + commander tax, atomic rollback,
//!   APNAP 4-player triggers, counterspell war + CR 608.2b fizzle, CR 903.9a move vs stay,
//!   multi-blocker deathtouch+trample ordering, 21 commander damage SBA elimination + CR 800.4a cleanup)

use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use ef_arena_client_ux::{
    ArenaClientUxState, AttackerDamageProfile, BlockerOrderEntry, CardTypeTab, ClientUxAction,
    ClientUxInput, CommandZoneDecision as UxCzDecision, CommandZoneDestination, DrawerZoneKind,
    FullControlHold, LobbyRoomFormat, PendingCommandZonePrompt, PriorityYieldMode,
    RoomLifecycleStatus, RoomPrivacy, RoomSummaryView, SpectatorPolicy, TargetAnchor,
    TargetingConstraints, TurnOwnership, UiPoint, ZoneCardEntry, ZoneSortOrder,
};
use ef_arena_gui_state::{
    CombatStepMode, GuiTableView, LocalPlayerView, OpponentPanelView, PhaseStop, SeatTurnState,
    StackItemView as GuiStackItemView,
};
use ef_commander_deck_compiler::{
    CardCatalogResolver, CompilerDeckInput, CompilerOptions, DeckCardInput, UnknownCardPolicy,
    compile_commander_deck, load_payload_into_session,
};
use ef_commander_dedicated_server::{
    AutoYieldMode, CreateRoomRequest, DedicatedCommanderServer, DedicatedServerClient,
    DedicatedServerConfig, DedicatedServerMsg, RoomStatus, RoomSummary, SpectatorTableSnapshot,
    verify_efreplay_jsonl,
};
use ef_commander_live_session::{
    ClientCommand, CommanderLiveSession, DeckId, RedactedTableSnapshot, SeatConfig, SeatRole,
    SessionConfig, SessionPhase,
};
use ef_commander_rules_bridge::{
    AttachmentBonus, AttackerDecl, BlockerOrder, BridgeSbaEvent, CastSpellSpec, CombatKeyword,
    CommandZoneDecision, CommanderRulesBridge, CostModifier, ManaCost, PHYREXIAN_LIFE_COST,
    PermanentRecord, QueuedTrigger, StackEffect, StackPopOutcome, TargetRef,
};
use ef_decklist_import::{DecklistFormat, ImportedDecklist, import_decklist};
use ef_format_ruleset_engine::{FormatId, LobbyRulesetOverride};
use ef_mtg_mechanics::{AttachmentKind, AttachmentState, HostKind};
use ef_mtg_rules::{
    AbilityId, CardDefId, Color, EndingStep, LossReason, ManaUnit, Phase, PlayerId, PlayerStatus,
    TapState, ZoneKind,
};
use serde_json::Value;

const TEST_TIMEOUT: Duration = Duration::from_secs(5);

const MOXFIELD_ATRAXA_100: &str = "\
Name: Atraxa Control Pod
ABOUT: Moxfield plain-text 100-card Commander list

COMMANDER:
1 Atraxa, Praetors' Voice

DECK:
1 Sol Ring
1 Arcane Signet
1 Command Tower
1 Exotic Orchard
1 City of Brass
1 Mana Confluence
1 Ancient Tomb
1 Reliquary Tower
1 Rhystic Study
1 Swords to Plowshares
1 Path to Exile
1 Counterspell
1 Cyclonic Rift
1 Cultivate
1 Kodama's Reach
1 Beast Within
1 Lightning Greaves
1 Swiftfoot Boots
1 Demonic Tutor
1 Vampiric Tutor
1 Wrath of God
1 Farewell
1 Toxic Deluge
1 Damnation
1 Assassin's Trophy
1 Anguished Unmaking
1 Dovin's Veto
1 Swan Song
1 Fierce Guardianship
1 Force of Will
1 Force of Negation
1 Mana Drain
1 Negate
1 Arcane Denial
1 Brainstorm
1 Ponder
1 Mystical Tutor
1 Heroic Intervention
1 Generous Gift
1 Teferi's Protection
1 Skullclamp
1 Sensei's Divining Top
1 Fellwar Stone
1 Thought Vessel
1 Mind Stone
1 Chromatic Lantern
1 Hallowed Fountain
1 Watery Grave
1 Temple Garden
1 Godless Shrine
1 Overgrown Tomb
1 Breeding Pool
1 Flooded Strand
1 Polluted Delta
1 Windswept Heath
1 Marsh Flats
1 Verdant Catacombs
1 Misty Rainforest
1 Spara's Headquarters
1 Raffine's Tower
1 Indatha Triome
1 Zagoth Triome
10 Plains
10 Island
9 Swamp
8 Forest
";

const ARCHIDEKT_UR_DRAGON_100: &str = "\
1x The Ur-Dragon (CMM) 361 [Commander{top}] #Dragon
1x Sol Ring (CMM) 410 [Ramp]
1x Arcane Signet (CMM) 366 [Ramp]
1x Fellwar Stone (CMM) 382 [Ramp]
1x Thought Vessel (CMM) 414 [Ramp]
1x Mind Stone (CMM) 397 [Ramp]
1x Chromatic Lantern (CMM) 373 [Ramp]
1x Talisman of Progress (NCC) 380 [Ramp]
1x Talisman of Dominance (NCC) 375 [Ramp]
1x Talisman of Indulgence (NCC) 377 [Ramp]
1x Talisman of Impulse (NCC) 376 [Ramp]
1x Talisman of Unity (NCC) 382 [Ramp]
1x Command Tower (CMM) 417 [Land]
1x Exotic Orchard (CMM) 421 [Land]
1x City of Brass (2X2) 321 [Land]
1x Mana Confluence (JOU) 163 [Land]
1x Ancient Tomb (ZNE) 21 [Land]
1x Reliquary Tower (CMM) 432 [Land]
1x Hallowed Fountain (RNA) 251 [Land]
1x Watery Grave (GRN) 259 [Land]
1x Blood Crypt (RNA) 245 [Land]
1x Stomping Ground (RNA) 259 [Land]
1x Temple Garden (GRN) 258 [Land]
1x Godless Shrine (RNA) 248 [Land]
1x Steam Vents (GRN) 257 [Land]
1x Overgrown Tomb (GRN) 253 [Land]
1x Sacred Foundry (GRN) 254 [Land]
1x Breeding Pool (RNA) 246 [Land]
1x Flooded Strand (MH3) 220 [Land]
1x Polluted Delta (MH3) 224 [Land]
1x Bloodstained Mire (MH3) 216 [Land]
1x Wooded Foothills (MH3) 236 [Land]
1x Windswept Heath (MH3) 235 [Land]
1x Marsh Flats (MH2) 248 [Land]
1x Scalding Tarn (MH2) 254 [Land]
1x Verdant Catacombs (MH2) 260 [Land]
1x Arid Mesa (MH2) 244 [Land]
1x Misty Rainforest (MH2) 250 [Land]
1x Jetmir's Garden (SNC) 250 [Land]
1x Ketria Triome (IKO) 250 [Land]
1x Raugrin Triome (IKO) 251 [Land]
1x Savai Triome (IKO) 253 [Land]
1x Cultivate (CMM) 277 [Ramp]
1x Kodama's Reach (CMM) 295 [Ramp]
1x Nature's Lore (CMM) 307 [Ramp]
1x Three Visits (CMM) 324 [Ramp]
1x Farseek (NCC) 290 [Ramp]
1x Rampant Growth (CMM) 316 [Ramp]
1x Skyshroud Claim (CMM) 321 [Ramp]
1x Swords to Plowshares (CMM) 63 [Removal]
1x Path to Exile (CMM) 49 [Removal]
1x Counterspell (CMM) 81 [Interaction]
1x Blasphemous Act (CMM) 204 [Wipe]
1x Chaos Warp (CMM) 211 [Removal]
1x Deflecting Swat (CMM) 214 [Interaction]
1x Lightning Greaves (CMM) 394 [Protection]
1x Swiftfoot Boots (CMM) 412 [Protection]
1x The Great Henge (CMM) 294 [Draw]
1x Heroic Intervention (CMM) 293 [Protection]
9x Plains (UNF) 235 [Land]
8x Island (UNF) 236 [Land]
8x Swamp (UNF) 237 [Land]
8x Mountain (UNF) 238 [Land]
8x Forest (UNF) 239 [Land]
";

const MTGA_KENRITH_100: &str = "\
Commander
1 Kenrith, the Returned King (ELD) 303

Deck
1 Sol Ring (CMM) 410
1 Arcane Signet (CMM) 366
1 Mana Vault (2X2) 308
1 Chrome Mox (2XM) 240
1 Mox Diamond (STH) 138
1 Lotus Petal (TMP) 294
1 Fellwar Stone (CMM) 382
1 Thought Vessel (CMM) 414
1 Mind Stone (CMM) 397
1 Chromatic Lantern (CMM) 373
1 Talisman of Hierarchy (NCC) 383
1 Talisman of Creativity (NCC) 379
1 Talisman of Resilience (NCC) 381
1 Talisman of Conviction (NCC) 378
1 Talisman of Curiosity (NCC) 374
1 Command Tower (CMM) 417
1 Exotic Orchard (CMM) 421
1 City of Brass (2X2) 321
1 Mana Confluence (JOU) 163
1 Ancient Tomb (ZNE) 21
1 Reliquary Tower (CMM) 432
1 Urborg, Tomb of Yawgmoth (TSR) 287
1 Cabal Coffers (MH2) 301
1 Boseiju, Who Endures (NEO) 266
1 Otawara, Soaring City (NEO) 271
1 Spara's Headquarters (SNC) 257
1 Raffine's Tower (SNC) 254
1 Xander's Lounge (SNC) 260
1 Ziatora's Proving Ground (SNC) 261
1 Jetmir's Garden (SNC) 250
1 Indatha Triome (IKO) 248
1 Ketria Triome (IKO) 250
1 Raugrin Triome (IKO) 251
1 Savai Triome (IKO) 253
1 Zagoth Triome (IKO) 259
1 Rhystic Study (WOT) 25
1 Swords to Plowshares (CMM) 63
1 Counterspell (CMM) 81
1 Cyclonic Rift (CMM) 84
1 Force of Will (DMR) 50
1 Mana Drain (2X2) 57
1 Swan Song (CMM) 124
1 Demonic Tutor (CMM) 150
1 Vampiric Tutor (DMR) 108
1 Deadly Rollick (CMM) 147
1 Dark Ritual (STA) 26
1 Wrath of God (CMM) 70
1 Farewell (NEO) 13
1 Blasphemous Act (CMM) 204
1 Toxic Deluge (CMM) 192
1 Cultivate (CMM) 277
1 Beast Within (CMM) 274
1 Lightning Bolt (CLB) 401
1 Chaos Warp (CMM) 211
1 Lightning Greaves (CMM) 394
1 Swiftfoot Boots (CMM) 412
1 Skullclamp (CMM) 406
1 Sensei's Divining Top (2X2) 314
1 Phyrexian Altar (2X2) 311
1 Ashnod's Altar (CMM) 368
8 Plains (ELD) 250
8 Island (ELD) 254
8 Swamp (ELD) 258
7 Mountain (ELD) 262
8 Forest (ELD) 266
";

const EDHREC_KRENKO_100: &str = "\
Commander
1 Krenko, Mob Boss

Artifacts (13)
1 Sol Ring
1 Arcane Signet
1 Mana Vault
1 Chrome Mox
1 Mox Diamond
1 Lotus Petal
1 Fellwar Stone
1 Thought Vessel
1 Mind Stone
1 Chromatic Lantern
1 Lightning Greaves
1 Swiftfoot Boots
1 Skullclamp
1 Sensei's Divining Top
1 Phyrexian Altar
1 Ashnod's Altar

Instants (4)
1 Deflecting Swat
1 Chaos Warp
1 Lightning Bolt

Sorceries (1)
1 Blasphemous Act

Lands (79)
1 Command Tower
1 Exotic Orchard
1 City of Brass
1 Mana Confluence
1 Ancient Tomb
1 Reliquary Tower
1 Arid Mesa
1 Bloodstained Mire
1 Wooded Foothills
1 Scalding Tarn
69 Mountain
";

fn loopback() -> SocketAddr {
    SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0)
}

fn imported_to_compiler_input(name: &str, imported: &ImportedDecklist) -> CompilerDeckInput {
    let mut input = CompilerDeckInput::new(imported.deck_name.as_deref().unwrap_or(name));
    input.commanders = imported
        .commanders
        .iter()
        .map(|e| {
            DeckCardInput::new(e.quantity, e.raw_name.clone())
                .with_printing(e.set_code.clone(), e.collector_number.clone())
        })
        .collect();
    input.companions = imported
        .companions
        .iter()
        .map(|e| {
            DeckCardInput::new(e.quantity, e.raw_name.clone())
                .with_printing(e.set_code.clone(), e.collector_number.clone())
        })
        .collect();
    input.mainboard = imported
        .mainboard
        .iter()
        .map(|e| {
            DeckCardInput::new(e.quantity, e.raw_name.clone())
                .with_printing(e.set_code.clone(), e.collector_number.clone())
        })
        .collect();
    input.sideboard = imported
        .sideboard
        .iter()
        .map(|e| {
            DeckCardInput::new(e.quantity, e.raw_name.clone())
                .with_printing(e.set_code.clone(), e.collector_number.clone())
        })
        .collect();
    input.format = Some(FormatId::Commander);
    input
}

fn wait_for<F, T>(client: &mut DedicatedServerClient, pred: F) -> T
where
    F: Fn(DedicatedServerMsg) -> Option<T>,
{
    let deadline = Instant::now() + TEST_TIMEOUT;
    let mut seen = Vec::new();
    while Instant::now() < deadline {
        if let Some(msg) = client.recv_timeout(Duration::from_millis(40)) {
            if let Some(val) = pred(msg.clone()) {
                return val;
            }
            seen.push(format!("{msg:?}"));
        }
    }
    panic!("timed out waiting for expected message; seen: {seen:?}");
}

type PlayerSnapEnvelope = (
    u64,
    RedactedTableSnapshot,
    Vec<(u8, u64)>,
    Vec<(u8, AutoYieldMode)>,
);

fn drain_latest_player_snap(client: &mut DedicatedServerClient) -> Option<PlayerSnapEnvelope> {
    let mut latest = None;
    for msg in client.drain_events() {
        match msg {
            DedicatedServerMsg::MatchStarted { seq, snapshot, .. } => {
                latest = Some((seq, snapshot, Vec::new(), Vec::new()));
            }
            DedicatedServerMsg::PlayerSnapshot {
                seq,
                snapshot,
                clocks_ms,
                auto_yields,
                ..
            } => {
                latest = Some((seq, snapshot, clocks_ms, auto_yields));
            }
            _ => {}
        }
    }
    latest
}

fn room_summary_to_ux(r: &RoomSummary) -> RoomSummaryView {
    RoomSummaryView {
        room_id: r.room_id.0.clone(),
        name: r.name.clone(),
        host_name: format!("Seat {}", r.admin_seat.unwrap_or(0)),
        format: match r.format {
            FormatId::Brawl => LobbyRoomFormat::Brawl,
            FormatId::Oathbreaker => LobbyRoomFormat::Oathbreaker,
            FormatId::TinyLeaders => LobbyRoomFormat::TinyLeaders,
            FormatId::PauperCommander => LobbyRoomFormat::PauperCommander,
            FormatId::HsrPlanarCommander => LobbyRoomFormat::PlanarCommander,
            FormatId::Standard => LobbyRoomFormat::Standard,
            FormatId::Modern => LobbyRoomFormat::Modern,
            _ => LobbyRoomFormat::Commander,
        },
        rule_zero_preset: if r.rule0_summary.is_empty() {
            "Standard".to_string()
        } else {
            r.rule0_summary.join(", ")
        },
        seated_count: r.occupied_seats as u8,
        max_seats: r.max_seats,
        spectator_count: r.spectator_count as u16,
        spectator_policy: if r.allow_spectators {
            SpectatorPolicy::Allowed
        } else {
            SpectatorPolicy::Disabled
        },
        privacy: if r.has_password {
            RoomPrivacy::PasswordProtected
        } else {
            RoomPrivacy::Public
        },
        chess_clock_secs: r.chess_clock_secs as u32,
        status: match r.status {
            RoomStatus::Lobby => RoomLifecycleStatus::Waiting,
            RoomStatus::InProgress => RoomLifecycleStatus::InProgress,
            RoomStatus::GameOver => RoomLifecycleStatus::Finished,
        },
        latency_ms: 1,
    }
}

fn collect_all_object_ids(value: &Value, out: &mut BTreeSet<u64>) {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                if (k == "object_id" || k == "source_object_id")
                    && let Some(id) = v.as_u64()
                {
                    let _ = out.insert(id);
                }
                collect_all_object_ids(v, out);
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_all_object_ids(item, out);
            }
        }
        _ => {}
    }
}

fn assert_spectator_strictly_redacted(
    spec: &SpectatorTableSnapshot,
    player_snaps: &[&RedactedTableSnapshot],
) {
    let json = serde_json::to_value(spec).expect("spectator snapshot serializes");
    assert!(
        json.get("viewer_hand").is_none(),
        "spectator wire payload leaked viewer_hand"
    );
    assert!(
        json.get("legal_actions").is_none(),
        "spectator wire payload leaked legal_actions"
    );
    assert!(
        json.get("library").is_none(),
        "spectator wire payload leaked library"
    );
    assert!(
        json.get("viewer_library").is_none(),
        "spectator wire payload leaked viewer_library"
    );

    let mut exposed_ids = BTreeSet::new();
    collect_all_object_ids(&json, &mut exposed_ids);

    for seat_snap in player_snaps {
        for hidden_card in &seat_snap.viewer_hand {
            assert!(
                !exposed_ids.contains(&hidden_card.object_id.0),
                "hidden hand card {} (id {}) leaked in spectator JSON!",
                hidden_card.name,
                hidden_card.object_id.0
            );
            assert!(
                !spec.public_object_ids.contains(&hidden_card.object_id.0),
                "hidden hand card {} (id {}) appeared in public_object_ids!",
                hidden_card.name,
                hidden_card.object_id.0
            );
        }
    }
}

#[test]
fn qa_four_format_decklist_import_and_compile_to_live_session() {
    let raw_lists = [
        (
            "Atraxa Control",
            MOXFIELD_ATRAXA_100,
            DecklistFormat::MoxfieldText,
        ),
        (
            "Ur-Dragon Tribal",
            ARCHIDEKT_UR_DRAGON_100,
            DecklistFormat::ArchidektText,
        ),
        (
            "Kenrith Goodstuff",
            MTGA_KENRITH_100,
            DecklistFormat::MtgaText,
        ),
        (
            "Krenko Goblins",
            EDHREC_KRENKO_100,
            DecklistFormat::EdhrecText,
        ),
    ];

    let resolver = CardCatalogResolver::default_offline();
    let options = CompilerOptions {
        unknown_card_policy: UnknownCardPolicy::Strict,
        ..CompilerOptions::default()
    };

    let mut payloads = Vec::new();
    for (label, raw, expected_format) in raw_lists {
        let imported =
            import_decklist(raw, None).unwrap_or_else(|e| panic!("failed to import {label}: {e}"));
        assert_eq!(
            imported.source_format, expected_format,
            "auto-detection mismatch for {label}"
        );
        assert_eq!(
            imported.commanders.len(),
            1,
            "{label} should have exactly 1 commander"
        );
        assert_eq!(
            imported.total_cards(),
            100,
            "{label} should total 100 cards, got {}",
            imported.total_cards()
        );

        let input = imported_to_compiler_input(label, &imported);
        let compiled = compile_commander_deck(&input, &resolver, &options)
            .unwrap_or_else(|e| panic!("failed to compile {label}: {e:?}"));
        assert!(compiled.legality.is_legal, "{label} must be legal");
        assert_eq!(
            compiled.commanders.len() + compiled.mainboard.len(),
            100,
            "{label} compiled card count must equal 100"
        );
        payloads.push(compiled.to_deck_payload());
    }

    // Load all 4 compiled decks into a 4-seat live session and verify opening hands & command zones.
    let seat_cfgs = [0u32, 1, 2, 3]
        .into_iter()
        .map(|i| SeatConfig {
            seat: PlayerId(i),
            display_name: format!("Player {i}"),
            role: SeatRole::Human,
            deck: DeckId::ALL[i as usize],
        })
        .collect();
    let mut session =
        CommanderLiveSession::new(SessionConfig::new(2_026_056, seat_cfgs)).expect("init session");
    for (seat_idx, payload) in payloads.iter().enumerate() {
        load_payload_into_session(
            payload,
            &mut session,
            PlayerId(seat_idx as u32),
            2_026_056 + seat_idx as u64,
        )
        .unwrap_or_else(|e| panic!("failed loading seat {seat_idx}: {e:?}"));
    }
    for seat_idx in 0u32..4 {
        let snap = session.snapshot_for(PlayerId(seat_idx)).expect("snapshot");
        assert_eq!(snap.viewer_hand.len(), 7, "seat {seat_idx} starts with 7");
        assert_eq!(
            snap.seats[seat_idx as usize].command_zone.len(),
            1,
            "seat {seat_idx} has 1 commander in command zone"
        );
    }
}

#[test]
fn qa_full_4p_plus_spectator_tcp_multiplayer_and_ux_gauntlet() {
    // 1. Import & compile 4 distinct 100-card decks across 4 formats.
    let resolver = CardCatalogResolver::default_offline();
    let options = CompilerOptions {
        unknown_card_policy: UnknownCardPolicy::Strict,
        ..CompilerOptions::default()
    };
    let deck_inputs = [
        ("Atraxa", MOXFIELD_ATRAXA_100, DecklistFormat::MoxfieldText),
        (
            "Ur-Dragon",
            ARCHIDEKT_UR_DRAGON_100,
            DecklistFormat::ArchidektText,
        ),
        ("Kenrith", MTGA_KENRITH_100, DecklistFormat::MtgaText),
        ("Krenko", EDHREC_KRENKO_100, DecklistFormat::EdhrecText),
    ];
    let mut compiled_digests = Vec::new();
    for (label, raw, fmt) in deck_inputs {
        let imported = import_decklist(raw, None).expect("import decklist");
        assert_eq!(imported.source_format, fmt);
        assert_eq!(imported.total_cards(), 100);
        let compiled = compile_commander_deck(
            &imported_to_compiler_input(label, &imported),
            &resolver,
            &options,
        )
        .expect("compile decklist");
        compiled_digests.push(compiled.digest);
    }
    assert_eq!(compiled_digests.iter().collect::<BTreeSet<_>>().len(), 4);

    // 2. Start real DedicatedCommanderServer with fast clock tick on 127.0.0.1:0.
    let cfg = DedicatedServerConfig {
        clock_tick_interval: Duration::from_millis(20),
        poll_interval: Duration::from_millis(2),
        ..DedicatedServerConfig::default()
    };
    let mut server =
        DedicatedCommanderServer::bind_with_config(loopback(), cfg).expect("bind server");
    let addr = server.local_addr();

    let mut p0 = DedicatedServerClient::connect(addr).expect("connect p0");
    let mut p1 = DedicatedServerClient::connect(addr).expect("connect p1");
    let mut p2 = DedicatedServerClient::connect(addr).expect("connect p2");
    let mut p3 = DedicatedServerClient::connect(addr).expect("connect p3");
    let mut spec = DedicatedServerClient::connect(addr).expect("connect spectator");

    // 3. Create password-protected 4-seat room with 60s chess clock and spectators allowed.
    let password = "astral-express-secret";
    p0.create_room(CreateRoomRequest {
        name: "G56 Championship Pod".to_string(),
        format: FormatId::Commander,
        max_seats: 4,
        password: Some(password.to_string()),
        allow_spectators: true,
        chess_clock_secs: 60,
        creator_name: "Alice".to_string(),
        deck_id: DeckId::AstralExpress,
        submitted_deck: None,
        seed: Some(56_004),
    })
    .expect("create room");

    let (room_id, _t0) = wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::RoomCreated {
            room_id,
            seat,
            reconnect_token,
            ..
        } => {
            assert_eq!(seat, 0);
            Some((room_id, reconnect_token))
        }
        _ => None,
    });

    // 4. Lobby Browser discovery via real ListRooms + ArenaClientUxState PasswordPromptModal.
    let mut ux_p1 = ArenaClientUxState::new(1);
    let req_acts = ux_p1.apply(ClientUxInput::RefreshLobbyRooms);
    assert!(req_acts.contains(&ClientUxAction::RequestRoomList));

    p1.list_rooms().expect("list rooms");
    let rooms = wait_for(&mut p1, |m| match m {
        DedicatedServerMsg::RoomList { rooms } => Some(rooms),
        _ => None,
    });
    assert_eq!(rooms.len(), 1);
    let ux_rooms: Vec<RoomSummaryView> = rooms.iter().map(room_summary_to_ux).collect();
    ux_p1.apply(ClientUxInput::SyncLobbyRooms(ux_rooms));
    ux_p1.apply(ClientUxInput::SetLobbyFormatFilter(Some(
        LobbyRoomFormat::Commander,
    )));
    ux_p1.apply(ClientUxInput::ToggleLobbySpectatableOnly);
    assert_eq!(ux_p1.lobby_browser.filtered_rooms().len(), 1);

    // Wrong password attempt rejected by server and UX modal.
    ux_p1.apply(ClientUxInput::ClickJoinRoom {
        room_id: room_id.0.clone(),
    });
    assert!(ux_p1.lobby_browser.password_prompt.is_some());
    ux_p1.apply(ClientUxInput::SetPasswordInput("wrong-pass".to_string()));
    let bad_join = ux_p1.apply(ClientUxInput::SubmitRoomPassword);
    assert!(
        bad_join
            .iter()
            .any(|a| matches!(a, ClientUxAction::JoinRoom { .. }))
    );

    p1.join_room(
        room_id.clone(),
        "Bob",
        Some("wrong-pass".to_string()),
        DeckId::BelobogCitadel,
        None,
    )
    .expect("bad join send");
    let rej = wait_for(&mut p1, |m| match m {
        DedicatedServerMsg::Error { message } => Some(message),
        _ => None,
    });
    assert!(rej.to_ascii_lowercase().contains("password"));
    ux_p1.apply(ClientUxInput::RejectRoomPassword {
        room_id: room_id.0.clone(),
        message: rej,
    });
    assert!(ux_p1.lobby_browser.password_prompt.is_some());

    // Correct password joins all remaining 3 players + 1 spectator.
    ux_p1.apply(ClientUxInput::SetPasswordInput(password.to_string()));
    let good_join = ux_p1.apply(ClientUxInput::SubmitRoomPassword);
    assert!(good_join.iter().any(|a| matches!(
        a,
        ClientUxAction::JoinRoom { password: Some(pw), .. } if pw == password
    )));

    let players_meta = [
        ("Bob", DeckId::BelobogCitadel, 1u8),
        ("Carol", DeckId::XianzhouLuofu, 2u8),
        ("Dave", DeckId::PenaconyReverie, 3u8),
    ];
    let mut tokens = [String::new(), String::new(), String::new(), String::new()];
    for (idx, (client, (name, deck, expected_seat))) in [&mut p1, &mut p2, &mut p3]
        .into_iter()
        .zip(players_meta)
        .enumerate()
    {
        client
            .join_room(
                room_id.clone(),
                name,
                Some(password.to_string()),
                deck,
                None,
            )
            .expect("join room");
        let (seat, tok) = wait_for(client, |m| match m {
            DedicatedServerMsg::JoinedRoom {
                seat,
                reconnect_token,
                ..
            } => Some((seat, reconnect_token)),
            _ => None,
        });
        assert_eq!(seat, expected_seat);
        tokens[idx + 1] = tok;
    }

    spec.spectate_room(room_id.clone(), "Observer")
        .expect("spectate");
    let spec_id = wait_for(&mut spec, |m| match m {
        DedicatedServerMsg::SpectatingRoom {
            spectator_id,
            match_started,
            ..
        } => {
            assert!(!match_started);
            Some(spectator_id)
        }
        _ => None,
    });
    assert!(!spec_id.is_empty());

    // 5. Lobby Admin Rule-0 override broadcast & non-admin rejection.
    let mut rule0 = LobbyRulesetOverride::none();
    rule0.starting_life_override = Some(30);
    let _ = rule0.house_banned_cards.insert("Mana Crypt".to_string());

    p1.update_rule0(rule0.clone()).expect("non-admin rule0");
    let non_admin_rej = wait_for(&mut p1, |m| match m {
        DedicatedServerMsg::AdminActionRejected { reason } => Some(reason),
        _ => None,
    });
    assert!(non_admin_rej.to_ascii_lowercase().contains("admin"));

    p0.update_rule0(rule0).expect("admin rule0");
    let expected_hash = wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::Rule0Updated {
            effective_ruleset_hash,
            effective_ruleset,
            ..
        } => {
            assert_eq!(effective_ruleset.ruleset.starting_life, 30);
            Some(effective_ruleset_hash)
        }
        _ => None,
    });
    for peer in [&mut p1, &mut p2, &mut p3, &mut spec] {
        let got_hash = wait_for(peer, |m| match m {
            DedicatedServerMsg::Rule0Updated {
                effective_ruleset_hash,
                effective_ruleset,
                ..
            } => {
                assert_eq!(effective_ruleset.ruleset.starting_life, 30);
                Some(effective_ruleset_hash)
            }
            _ => None,
        });
        assert_eq!(got_hash, expected_hash);
    }

    // 6. Start 4-player match & verify initial Rule-0 life (30) + strict spectator redaction.
    p0.start_match().expect("start match");
    let mut snaps: Vec<RedactedTableSnapshot> = Vec::with_capacity(4);
    for (idx, client) in [&mut p0, &mut p1, &mut p2, &mut p3].into_iter().enumerate() {
        let snap = wait_for(client, |m| match m {
            DedicatedServerMsg::MatchStarted { seat, snapshot, .. } => {
                assert_eq!(seat as usize, idx);
                Some(snapshot)
            }
            _ => None,
        });
        assert_eq!(snap.seats[idx].life, 30);
        assert_eq!(snap.session_phase, SessionPhase::Mulligan);
        snaps.push(snap);
    }
    let spec_start = wait_for(&mut spec, |m| match m {
        DedicatedServerMsg::SpectatorMatchStarted { snapshot, .. } => Some(snapshot),
        _ => None,
    });
    assert_spectator_strictly_redacted(&spec_start, &[&snaps[0], &snaps[1], &snaps[2], &snaps[3]]);

    // Spectator cannot submit game commands.
    spec.submit_command(ClientCommand::PassPriority)
        .expect("spectator send cmd");
    wait_for(&mut spec, |m| match m {
        DedicatedServerMsg::CommandRejected { .. } => Some(()),
        _ => None,
    });

    // 7. London mulligan (CR 103.5c): first mulligan is free (bottom 0); second mulligan bottoms 1.
    p1.submit_command(ClientCommand::Mulligan)
        .expect("p1 free mulligan");
    let p1_after_free = wait_for(&mut p1, |m| match m {
        DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
            if snapshot.seats[1].mulligans_taken == 1 =>
        {
            Some(snapshot)
        }
        _ => None,
    });
    assert_eq!(p1_after_free.seats[1].awaiting_bottom_count, 0);

    p1.submit_command(ClientCommand::Mulligan)
        .expect("p1 second mulligan");
    let p1_after_mull = wait_for(&mut p1, |m| match m {
        DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
            if snapshot.seats[1].mulligans_taken == 2 =>
        {
            Some(snapshot)
        }
        _ => None,
    });
    assert_eq!(p1_after_mull.viewer_hand.len(), 7);
    assert_eq!(p1_after_mull.seats[1].awaiting_bottom_count, 1);
    let bottom_id = p1_after_mull.viewer_hand[0].object_id;
    p1.submit_command(ClientCommand::KeepHand {
        bottom_card_ids: vec![bottom_id],
    })
    .expect("p1 keep with bottom");

    for (idx, client) in [&mut p0, &mut p2, &mut p3].into_iter().enumerate() {
        let _ = idx;
        client
            .submit_command(ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            })
            .expect("keep 7");
    }

    // Wait for ActiveGame across all 4 clients + spectator.
    let mut latest_snaps: [Option<RedactedTableSnapshot>; 4] = [None, None, None, None];
    for (idx, client) in [&mut p0, &mut p1, &mut p2, &mut p3].into_iter().enumerate() {
        let snap = wait_for(client, |m| match m {
            DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
                if snapshot.session_phase == SessionPhase::ActiveGame =>
            {
                Some(snapshot)
            }
            _ => None,
        });
        assert_eq!(snap.seats[1].hand_count, 6);
        latest_snaps[idx] = Some(snap);
    }
    let spec_active = wait_for(&mut spec, |m| match m {
        DedicatedServerMsg::SpectatorSnapshot { snapshot, .. }
            if snapshot.session_phase == SessionPhase::ActiveGame =>
        {
            Some(snapshot)
        }
        _ => None,
    });
    assert_spectator_strictly_redacted(
        &spec_active,
        &[
            latest_snaps[0].as_ref().expect("s0"),
            latest_snaps[1].as_ref().expect("s1"),
            latest_snaps[2].as_ref().expect("s2"),
            latest_snaps[3].as_ref().expect("s3"),
        ],
    );

    // 8. Drive F2 / F6 priority auto-yield & verify chess-clock ticks down on active seat.
    let mut ux_p0 = ArenaClientUxState::new(0);
    let f6_acts = ux_p0.apply(ClientUxInput::PressF6AutoPassEndStep);
    assert!(f6_acts.contains(&ClientUxAction::SetPriorityYieldMode(
        PriorityYieldMode::AutoPassUntilEndStepF6
    )));
    let f2_acts = ux_p0.apply(ClientUxInput::PressF2AutoPassStack);
    assert!(f2_acts.contains(&ClientUxAction::SetPriorityYieldMode(
        PriorityYieldMode::AutoPassStackF2
    )));
    let _ = ux_p0.apply(ClientUxInput::PressCtrlFullControl);
    assert_eq!(
        ux_p0.stack_inspector.full_control,
        FullControlHold::HoldStep
    );
    let _ = ux_p0.apply(ClientUxInput::PressCtrlFullControl);
    assert_eq!(ux_p0.stack_inspector.full_control, FullControlHold::Locked);

    // Verify Seat 1's chess clock (or Seat 0's) ticks down while waiting.
    let clock_baseline = 60_000u64;
    let active_holder = latest_snaps[0]
        .as_ref()
        .and_then(|s| s.priority_player)
        .expect("priority holder");
    std::thread::sleep(Duration::from_millis(160));

    // Set F6 on seat 0, 1, 3 so turns advance rapidly once priority reaches them.
    // First set F2 on seat 1 (tested) and observe it accepted cleanly.
    p1.set_auto_yield(AutoYieldMode::PassUntilStackResolves)
        .expect("set F2");
    let (_, _, clocks_after, yields_after) = wait_for(&mut p1, |m| match m {
        DedicatedServerMsg::PlayerSnapshot {
            seq,
            snapshot,
            clocks_ms,
            auto_yields,
            ..
        } if auto_yields
            .iter()
            .any(|&(s, mode)| s == 1 && mode == AutoYieldMode::PassUntilStackResolves) =>
        {
            Some((seq, snapshot, clocks_ms, auto_yields))
        }
        _ => None,
    });
    assert!(
        yields_after
            .iter()
            .any(|&(s, mode)| s == 1 && mode == AutoYieldMode::PassUntilStackResolves)
    );
    let holder_clock = clocks_after
        .iter()
        .find(|&&(s, _)| u32::from(s) == active_holder.0)
        .map(|&(_, ms)| ms)
        .expect("active seat clock");
    assert!(
        holder_clock < clock_baseline,
        "expected active seat {active_holder:?} clock < {clock_baseline}ms, got {holder_clock}ms"
    );

    // Clear F2 on seat 1 and test F6 auto-yield advancing to Ending(End).
    p1.set_auto_yield(AutoYieldMode::None).expect("clear F2");
    p0.set_auto_yield(AutoYieldMode::PassUntilEndStep)
        .expect("p0 F6");
    p1.set_auto_yield(AutoYieldMode::PassUntilEndStep)
        .expect("p1 F6");
    p2.set_auto_yield(AutoYieldMode::PassUntilEndStep)
        .expect("p2 F6");
    p3.set_auto_yield(AutoYieldMode::PassUntilEndStep)
        .expect("p3 F6");

    let reached_end = wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
            if snapshot.phase == Phase::Ending(EndingStep::End) || snapshot.turn_number > 1 =>
        {
            Some(snapshot)
        }
        _ => None,
    });
    assert!(
        reached_end.phase == Phase::Ending(EndingStep::End) || reached_end.turn_number > 1,
        "F6 auto-yield should advance match to End step or next turn"
    );

    // 9. Mid-game disconnect of Seat 2, invalid token rejected, valid reconnect catches up!
    p0.set_auto_yield(AutoYieldMode::None).expect("p0 manual");
    p1.set_auto_yield(AutoYieldMode::None).expect("p1 manual");
    p2.set_auto_yield(AutoYieldMode::None).expect("p2 manual");
    p3.set_auto_yield(AutoYieldMode::None).expect("p3 manual");
    p0.set_auto_pass_no_moves(false).expect("p0 manual pass");
    p1.set_auto_pass_no_moves(false).expect("p1 manual pass");
    p2.set_auto_pass_no_moves(false).expect("p2 manual pass");
    p3.set_auto_pass_no_moves(false).expect("p3 manual pass");

    // Wait until the server has applied all 4 seats' manual priority settings so no
    // auto-yield or auto-pass updates remain in flight while Seat 2 is offline.
    let (mut pre_seq, mut pre_snap) = wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::PlayerSnapshot {
            seq,
            snapshot,
            auto_yields,
            auto_pass_no_moves,
            ..
        } if auto_yields.len() == 4
            && auto_yields
                .iter()
                .all(|&(_, mode)| mode == AutoYieldMode::None)
            && auto_pass_no_moves.len() == 4
            && auto_pass_no_moves.iter().all(|&(_, enabled)| !enabled) =>
        {
            Some((seq, snapshot))
        }
        _ => None,
    });

    // Ensure a connected seat holds priority before Seat 2 disconnects so we can
    // deterministically advance state once with zero competing TCP PassPriority frames.
    if pre_snap.priority_player == Some(PlayerId(2)) {
        p2.submit_command(ClientCommand::PassPriority)
            .expect("p2 pass before disconnect");
        let (next_seq, next_snap) = wait_for(&mut p0, |m| match m {
            DedicatedServerMsg::PlayerSnapshot { seq, snapshot, .. } if seq > pre_seq => {
                Some((seq, snapshot))
            }
            _ => None,
        });
        assert_ne!(
            next_snap.priority_player,
            Some(PlayerId(2)),
            "expected priority to advance off Seat 2 before disconnect"
        );
        pre_seq = next_seq;
        pre_snap = next_snap;
    }

    let p2_token = tokens[2].clone();
    p2.disconnect();
    let dc_seat = wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::PeerDisconnected { seat, .. } => Some(seat),
        _ => None,
    });
    assert_eq!(dc_seat, 2);

    // Advance state while Seat 2 is offline by sending a single PassPriority from the
    // actual priority holder and waiting for all connected clients + spectator to observe
    // the new authoritative seq before Seat 2 reconnects.
    let holder = pre_snap
        .priority_player
        .expect("priority holder before offline pass");
    match holder.0 {
        0 => p0.submit_command(ClientCommand::PassPriority),
        1 => p1.submit_command(ClientCommand::PassPriority),
        3 => p3.submit_command(ClientCommand::PassPriority),
        other => {
            panic!("expected connected seat to hold priority while Seat 2 offline, got {other}")
        }
    }
    .expect("priority holder pass while Seat 2 offline");

    let (post_seq, post_snap_p0) = wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::PlayerSnapshot { seq, snapshot, .. } if seq > pre_seq => {
            Some((seq, snapshot))
        }
        _ => None,
    });
    let (_, post_snap_p1) = wait_for(&mut p1, |m| match m {
        DedicatedServerMsg::PlayerSnapshot { seq, snapshot, .. } if seq >= post_seq => {
            Some((seq, snapshot))
        }
        _ => None,
    });
    let (_, post_snap_p3) = wait_for(&mut p3, |m| match m {
        DedicatedServerMsg::PlayerSnapshot { seq, snapshot, .. } if seq >= post_seq => {
            Some((seq, snapshot))
        }
        _ => None,
    });
    let post_spec = wait_for(&mut spec, |m| match m {
        DedicatedServerMsg::SpectatorSnapshot { seq, snapshot, .. } if seq >= post_seq => {
            Some(snapshot)
        }
        _ => None,
    });
    assert_ne!(
        post_snap_p0.replay_digest, pre_snap.replay_digest,
        "offline priority pass must advance authoritative replay digest"
    );

    // Wrong reconnect token must fail.
    let mut bad_reconn = DedicatedServerClient::connect(addr).expect("bad reconn");
    bad_reconn
        .reconnect_room(room_id.clone(), 2, "forged-token-0000")
        .expect("send bad reconn");
    let bad_err = wait_for(&mut bad_reconn, |m| match m {
        DedicatedServerMsg::Error { message } => Some(message),
        _ => None,
    });
    assert!(bad_err.to_ascii_lowercase().contains("token"));
    bad_reconn.disconnect();

    // Valid reconnect restores Seat 2 with authoritative catchup & non-empty missed_log.
    let mut p2_re = DedicatedServerClient::connect(addr).expect("p2 reconnect");
    p2_re
        .reconnect_room(room_id.clone(), 2, &p2_token)
        .expect("send valid reconn");
    let (re_snap, missed_log) = wait_for(&mut p2_re, |m| match m {
        DedicatedServerMsg::ReconnectedRoom {
            seat,
            match_started,
            snapshot,
            missed_log,
            ..
        } => {
            assert_eq!(seat, 2);
            assert!(match_started);
            Some((snapshot.expect("full snapshot on reconnect"), missed_log))
        }
        _ => None,
    });
    assert_eq!(
        re_snap.seats[2].hand_count,
        re_snap.viewer_hand.len(),
        "reconnected seat hand matches viewer_hand"
    );
    assert!(
        !missed_log.is_empty(),
        "reconnected seat must receive missed log entries generated while offline"
    );

    wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::PeerReconnected { seat: 2, .. } => Some(()),
        _ => None,
    });

    // Verify all 4 seats + spectator agree on the exact latest authoritative replay_digest!
    p0.request_replay().expect("request replay");
    let (jsonl, record_count, final_digest) = wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::ReplayExport {
            jsonl,
            record_count,
            final_digest,
            ..
        } => Some((jsonl, record_count, final_digest)),
        _ => None,
    });
    assert!(
        record_count >= 5,
        "expected >= 5 recorded commands, got {record_count}"
    );
    assert_eq!(
        re_snap.replay_digest, final_digest,
        "reconnected Seat 2 digest must match authoritative server digest"
    );

    // Confirm ALL 4 clients (p0, p1, p2_re, p3) + spectator agree on the exact final digest,
    // and that the latest spectator snapshot remains strictly redacted against all 4 hands.
    let mut final_snaps: [Option<RedactedTableSnapshot>; 4] = [
        Some(post_snap_p0),
        Some(post_snap_p1),
        Some(re_snap.clone()),
        Some(post_snap_p3),
    ];
    for (idx, client) in [(0usize, &mut p0), (1usize, &mut p1), (3usize, &mut p3)] {
        if let Some((_, snap, _, _)) = drain_latest_player_snap(client) {
            final_snaps[idx] = Some(snap);
        }
        let snap = final_snaps[idx].as_ref().expect("connected seat snapshot");
        assert_eq!(
            snap.replay_digest, final_digest,
            "seat {idx} digest desynced from authoritative server digest"
        );
    }
    let mut latest_spec = post_spec;
    for msg in spec.drain_events() {
        if let DedicatedServerMsg::SpectatorSnapshot { snapshot, .. } = msg {
            latest_spec = snapshot;
        }
    }
    let all_present_snaps: Vec<&RedactedTableSnapshot> =
        final_snaps.iter().filter_map(Option::as_ref).collect();
    assert_spectator_strictly_redacted(&latest_spec, &all_present_snaps);
    assert_eq!(latest_spec.replay_digest, final_digest);

    // 10. Verify deterministic .efreplay JSONL export & tamper detection.
    let report = verify_efreplay_jsonl(&jsonl).expect("verify efreplay");
    assert!(
        report.verified,
        "replay verification failed: {:?}",
        report.error
    );
    assert_eq!(report.commands_replayed, record_count);
    assert_eq!(report.actual_final_digest, final_digest);
    assert_eq!(report.effective_ruleset_hash, expected_hash);

    // Tampering with final_digest in footer must fail verification.
    let tampered = jsonl.replacen(
        &format!("\"final_digest\":{final_digest}"),
        &format!("\"final_digest\":{}", final_digest.wrapping_add(1)),
        1,
    );
    let tampered_report = verify_efreplay_jsonl(&tampered).expect("parse tampered");
    assert!(!tampered_report.verified, "tampered replay must fail check");

    // 11. Verify full ArenaClientUxState overlays against live snapshot data.
    let mut ux = ArenaClientUxState::new(0);
    let table_view = GuiTableView {
        turn_number: re_snap.turn_number,
        active_seat: u8::try_from(re_snap.active_player.0).unwrap_or(0),
        priority_seat: re_snap
            .priority_player
            .map_or(0, |p| u8::try_from(p.0).unwrap_or(0)),
        current_phase: PhaseStop::Main1,
        combat_mode: CombatStepMode::None,
        local_player: LocalPlayerView {
            seat: 0,
            player_name: re_snap.seats[0].display_name.clone(),
            deck_name: "Astral Express".to_string(),
            life: re_snap.seats[0].life,
            poison: re_snap.seats[0].poison_counters as u8,
            commander_tax: re_snap.seats[0].commander_tax.values().sum(),
            commander_damage_taken: Default::default(),
            mana_pool_summary: String::new(),
            available_mana: 0,
            land_drops_remaining: 1,
            library_count: re_snap.seats[0].library_count as u32,
            graveyard_count: re_snap.seats[0].graveyard_count as u32,
            exile_count: 0,
            hand: Vec::new(),
            battlefield: Vec::new(),
            commanders: Vec::new(),
            graveyard_preview: Vec::new(),
            exile_preview: Vec::new(),
            turn_state: SeatTurnState::ActiveWithPriority,
        },
        opponents: re_snap
            .seats
            .iter()
            .skip(1)
            .map(|s| OpponentPanelView {
                seat: u8::try_from(s.player.0).unwrap_or(0),
                player_name: s.display_name.clone(),
                deck_name: format!("{:?}", s.deck_id),
                life: s.life,
                poison: s.poison_counters as u8,
                commander_tax: s.commander_tax.values().sum(),
                commander_damage_taken: Default::default(),
                hand_count: s.hand_count as u32,
                library_count: s.library_count as u32,
                graveyard_count: s.graveyard_count as u32,
                exile_count: 0,
                battlefield: Vec::new(),
                commanders: Vec::new(),
                turn_state: if s.status == PlayerStatus::Active {
                    SeatTurnState::default()
                } else {
                    SeatTurnState::Eliminated
                },
            })
            .collect(),
        stack: vec![GuiStackItemView {
            stack_id: 700,
            source_object_id: 701,
            label: "Counterspell".to_string(),
            controller_seat: 1,
            kind_label: "Spell".to_string(),
            target_labels: vec!["Atraxa, Praetors' Voice".to_string()],
            mana_cost: "{U}{U}".to_string(),
            oracle_preview: "Counter target spell.".to_string(),
            is_ability: false,
        }],
        token_clusters: Vec::new(),
        legal_attacker_ids: Vec::new(),
        legal_blocker_ids: Vec::new(),
        legal_target_ids: Vec::new(),
        auto_tap_preview_ids: Vec::new(),
        action_log_entries: Vec::new(),
        winner_seat: None,
    };
    let _ = ux.apply(ClientUxInput::SyncFromTableView(Box::new(table_view)));
    assert_eq!(ux.stack_inspector.entries.len(), 1);

    // TargetingOverlay multi-target flow.
    ux.apply(ClientUxInput::RegisterAnchor {
        anchor: TargetAnchor::Card { object_id: 10 },
        point: UiPoint::new(100, 100),
    });
    ux.apply(ClientUxInput::RegisterAnchor {
        anchor: TargetAnchor::PlayerSeat { seat: 1 },
        point: UiPoint::new(400, 100),
    });
    ux.apply(ClientUxInput::BeginTargeting {
        source: TargetAnchor::Card { object_id: 10 },
        source_name: "Lightning Bolt".to_string(),
        prompt: "Select target".to_string(),
        legal_targets: vec![TargetAnchor::PlayerSeat { seat: 1 }],
        constraints: TargetingConstraints::single(),
    });
    ux.apply(ClientUxInput::ClickTarget(TargetAnchor::PlayerSeat {
        seat: 1,
    }));
    let target_acts = ux.apply(ClientUxInput::ConfirmTargeting);
    assert!(
        target_acts
            .iter()
            .any(|a| matches!(a, ClientUxAction::ConfirmTargets(_)))
    );

    // ZoneDrawerState: opponent library redacted, local tutor search works.
    ux.apply(ClientUxInput::SyncZoneCards {
        seat: 2,
        zone: DrawerZoneKind::LibraryTutor,
        cards: vec![ZoneCardEntry {
            object_id: 999,
            name: "Secret Card".to_string(),
            mana_cost: "{U}".to_string(),
            mana_value: 1,
            type_line: "Instant".to_string(),
            oracle_text: String::new(),
            color_identity: "U".to_string(),
            owner_seat: 2,
            zone: DrawerZoneKind::LibraryTutor,
            commander_tax: 0,
        }],
    });
    ux.apply(ClientUxInput::OpenZoneDrawer {
        target_seat: 2,
        zone: DrawerZoneKind::LibraryTutor,
    });
    assert!(
        ux.zone_drawer.visible_cards().is_empty(),
        "opponent library must remain redacted in ZoneDrawerState"
    );
    ux.apply(ClientUxInput::BeginTutorSearch {
        library_cards: vec![ZoneCardEntry {
            object_id: 42,
            name: "Sol Ring".to_string(),
            mana_cost: "{1}".to_string(),
            mana_value: 1,
            type_line: "Artifact".to_string(),
            oracle_text: "{T}: Add {C}{C}.".to_string(),
            color_identity: "C".to_string(),
            owner_seat: 0,
            zone: DrawerZoneKind::LibraryTutor,
            commander_tax: 0,
        }],
    });
    ux.apply(ClientUxInput::SetZoneTypeTab(CardTypeTab::Artifact));
    ux.apply(ClientUxInput::SetZoneSortOrder(ZoneSortOrder::ManaValueAsc));
    let tutor_acts = ux.apply(ClientUxInput::ClickZoneCard { object_id: 42 });
    assert!(
        tutor_acts
            .iter()
            .any(|a| matches!(a, ClientUxAction::PickTutorCard { object_id: 42, .. }))
    );

    // BlockerOrderModal: deathtouch + trample (1 dmg per blocker, rest spills to defender).
    ux.apply(ClientUxInput::OpenBlockerOrderModal {
        attacker_id: 500,
        attacker_name: "Ghalta, Apex Predator".to_string(),
        attacker_power: 7,
        defender_seat: 1,
        profile: AttackerDamageProfile::DeathtouchTrample,
        blockers: vec![
            BlockerOrderEntry {
                blocker_id: 501,
                name: "Wall of Roots".to_string(),
                power: 0,
                toughness: 5,
                damage_marked: 0,
                indestructible: false,
            },
            BlockerOrderEntry {
                blocker_id: 502,
                name: "Indestructible Golem".to_string(),
                power: 2,
                toughness: 6,
                damage_marked: 0,
                indestructible: true,
            },
        ],
    });
    let blocker_acts = ux.apply(ClientUxInput::ConfirmBlockerOrder);
    let confirmed = blocker_acts
        .into_iter()
        .find_map(|a| match a {
            ClientUxAction::ConfirmBlockerOrder(c) => Some(c),
            _ => None,
        })
        .expect("confirmed blocker order");
    assert_eq!(confirmed.damage_by_blocker.get(&501), Some(&1));
    assert_eq!(confirmed.damage_by_blocker.get(&502), Some(&1));
    assert_eq!(confirmed.trample_spillover, 5);

    // PhaseStopsBar & CommandZonePromptModal.
    let stop_acts = ux.apply(ClientUxInput::TogglePhaseStop {
        owner: TurnOwnership::OpponentTurn,
        stop: PhaseStop::End,
    });
    assert!(stop_acts.iter().any(|a| matches!(
        a,
        ClientUxAction::PhaseStopChanged {
            owner: TurnOwnership::OpponentTurn,
            stop: PhaseStop::End,
            ..
        }
    )));
    ux.apply(ClientUxInput::EnqueueCommandZonePrompt(
        PendingCommandZonePrompt {
            prompt_id: 1,
            commander_id: 800,
            commander_name: "Atraxa, Praetors' Voice".to_string(),
            owner_seat: 0,
            destination: CommandZoneDestination::Exile,
            current_commander_tax: 0,
            next_commander_tax: 2,
            hint_text: "Exile triggers replacement choice.".to_string(),
        },
    ));
    let cz_acts = ux.apply(ClientUxInput::ChooseCommandZoneAction {
        decision: UxCzDecision::ReturnToCommandZone,
    });
    assert!(cz_acts.iter().any(|a| matches!(
        a,
        ClientUxAction::ResolveCommandZoneChoice {
            prompt_id: 1,
            commander_id: 800,
            decision: UxCzDecision::ReturnToCommandZone,
        }
    )));

    p2_re.disconnect();
    server.shutdown();
}

#[test]
fn qa_deep_cr601_cr903_rules_bridge_gauntlet() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let p4 = PlayerId(4);

    let mut bridge = CommanderRulesBridge::new(vec![
        (p1, "Alice".to_owned()),
        (p2, "Bob".to_owned()),
        (p3, "Carol".to_owned()),
        (p4, "Dave".to_owned()),
    ])
    .expect("4-player bridge");

    // 1. Hybrid / twobrid / Phyrexian / X + commander tax cast + atomic rollback on insufficient mana.
    let cmdr_id = bridge.alloc_object_id();
    bridge.register_commander_in_command_zone(p1, cmdr_id);
    let _ = bridge
        .commander_tracker
        .record_cast_from_command_zone(cmdr_id); // prior cast => +2 tax

    // Insufficient mana fails and leaves pool + life completely untouched.
    if let Some(p) = bridge.players.get_mut(&p1) {
        p.mana_pool.add(ManaUnit::Colored(Color::White), 1);
    }
    let pool_before = bridge.players[&p1].mana_pool;
    let life_before = bridge.players[&p1].life;
    let complex_cost = ManaCost::parse("{X}{W/U}{2/W}{B/P}").expect("parse complex cost");
    assert!(
        bridge
            .cast_spell(CastSpellSpec {
                caster: p1,
                card_def_id: CardDefId::new("qa_cmdr"),
                object_id: Some(cmdr_id),
                from_command_zone: true,
                mana_cost: complex_cost.clone(),
                x_value: 2,
                modifiers: vec![CostModifier::GenericReduction {
                    label: "medallion".to_owned(),
                    amount: 1,
                }],
                targets: Vec::new(),
                effect: StackEffect::EnterBattlefieldPermanent {
                    name: "QA Sovereign".to_owned(),
                    is_creature: true,
                    power_toughness: Some((4, 4)),
                    is_commander: true,
                },
            })
            .is_err()
    );
    assert_eq!(bridge.players[&p1].mana_pool, pool_before);
    assert_eq!(bridge.players[&p1].life, life_before);

    // Seed sufficient mana: {X=2} + {tax=2} - {reduction=1} = {3} generic, {W/U} = W, {2/W} = W, {B/P} = 2 life.
    if let Some(p) = bridge.players.get_mut(&p1) {
        p.mana_pool = Default::default();
        p.mana_pool.add(ManaUnit::Colored(Color::White), 2);
        p.mana_pool.add(ManaUnit::Colorless, 3);
    }
    let (_, plan) = bridge
        .cast_spell(CastSpellSpec {
            caster: p1,
            card_def_id: CardDefId::new("qa_cmdr"),
            object_id: Some(cmdr_id),
            from_command_zone: true,
            mana_cost: complex_cost,
            x_value: 2,
            modifiers: vec![CostModifier::GenericReduction {
                label: "medallion".to_owned(),
                amount: 1,
            }],
            targets: Vec::new(),
            effect: StackEffect::EnterBattlefieldPermanent {
                name: "QA Sovereign".to_owned(),
                is_creature: true,
                power_toughness: Some((4, 4)),
                is_commander: true,
            },
        })
        .expect("complex cast succeeds");
    assert_eq!(plan.total_mana_spent, 5);
    assert_eq!(plan.life_paid, PHYREXIAN_LIFE_COST);
    assert_eq!(bridge.commander_tracker.commander_tax(cmdr_id), 4);
    let _ = bridge.resolve_top_of_stack();

    // 2. APNAP 4-player triggers (LIFO: p4 resolves first, then p3, then p2, then active p1).
    let trig_source = bridge.alloc_object_id();
    let pushed = bridge.push_triggers_apnap(vec![
        QueuedTrigger {
            source: trig_source,
            controller: p3,
            ability_id: AbilityId(3),
            timing: "etb".to_owned(),
            order_hint: 0,
            targets: Vec::new(),
            effect: StackEffect::GainLife { amount: 3 },
        },
        QueuedTrigger {
            source: trig_source,
            controller: p1,
            ability_id: AbilityId(1),
            timing: "etb".to_owned(),
            order_hint: 0,
            targets: Vec::new(),
            effect: StackEffect::GainLife { amount: 1 },
        },
        QueuedTrigger {
            source: trig_source,
            controller: p4,
            ability_id: AbilityId(4),
            timing: "etb".to_owned(),
            order_hint: 0,
            targets: Vec::new(),
            effect: StackEffect::GainLife { amount: 4 },
        },
        QueuedTrigger {
            source: trig_source,
            controller: p2,
            ability_id: AbilityId(2),
            timing: "etb".to_owned(),
            order_hint: 0,
            targets: Vec::new(),
            effect: StackEffect::GainLife { amount: 2 },
        },
    ]);
    assert_eq!(pushed.len(), 4);
    let mut resolution_order = Vec::new();
    while !bridge.stack.is_empty() {
        let rep = bridge.resolve_top_of_stack();
        if let StackPopOutcome::Resolved { entry, .. } = rep.outcome {
            resolution_order.push(entry.controller);
        }
    }
    assert_eq!(resolution_order, vec![p4, p3, p2, p1]);

    // 3. Counterspell war + CR 608.2b fizzle.
    // p1 casts ThreatSpell; p2 casts CounterA targeting ThreatSpell; p3 casts CounterB targeting CounterA;
    // p4 casts CounterC targeting CounterA (same target as CounterB).
    // CounterC resolves first, removing CounterA => CounterB fizzles cleanly under CR 608.2b => ThreatSpell resolves!
    for pid in [p1, p2, p3, p4] {
        if let Some(p) = bridge.players.get_mut(&pid) {
            p.mana_pool.add(ManaUnit::Colored(Color::Blue), 4);
        }
    }
    let (threat_id, _) = bridge
        .cast_spell(CastSpellSpec {
            caster: p1,
            card_def_id: CardDefId::new("threat"),
            object_id: None,
            from_command_zone: false,
            mana_cost: ManaCost::parse("{U}").expect("cost"),
            x_value: 0,
            modifiers: Vec::new(),
            targets: Vec::new(),
            effect: StackEffect::GainLife { amount: 5 },
        })
        .expect("cast threat");
    let (counter_a, _) = bridge
        .cast_spell(CastSpellSpec {
            caster: p2,
            card_def_id: CardDefId::new("counter_a"),
            object_id: None,
            from_command_zone: false,
            mana_cost: ManaCost::parse("{U}").expect("cost"),
            x_value: 0,
            modifiers: Vec::new(),
            targets: vec![TargetRef::StackItem(threat_id)],
            effect: StackEffect::CounterSpell,
        })
        .expect("cast counter A");
    let (_, _) = bridge
        .cast_spell(CastSpellSpec {
            caster: p3,
            card_def_id: CardDefId::new("counter_b"),
            object_id: None,
            from_command_zone: false,
            mana_cost: ManaCost::parse("{U}").expect("cost"),
            x_value: 0,
            modifiers: Vec::new(),
            targets: vec![TargetRef::StackItem(counter_a)],
            effect: StackEffect::CounterSpell,
        })
        .expect("cast counter B");
    let (_, _) = bridge
        .cast_spell(CastSpellSpec {
            caster: p4,
            card_def_id: CardDefId::new("counter_c"),
            object_id: None,
            from_command_zone: false,
            mana_cost: ManaCost::parse("{U}").expect("cost"),
            x_value: 0,
            modifiers: Vec::new(),
            targets: vec![TargetRef::StackItem(counter_a)],
            effect: StackEffect::CounterSpell,
        })
        .expect("cast counter C");

    let r_c = bridge.resolve_top_of_stack();
    assert!(matches!(r_c.outcome, StackPopOutcome::Resolved { .. }));
    let r_b = bridge.resolve_top_of_stack();
    assert!(
        matches!(r_b.outcome, StackPopOutcome::Fizzled { .. }),
        "CounterB must fizzle under CR 608.2b after CounterC countered CounterA"
    );
    let p1_life_before_threat = bridge.players[&p1].life;
    let r_threat = bridge.resolve_top_of_stack();
    assert!(matches!(r_threat.outcome, StackPopOutcome::Resolved { .. }));
    assert_eq!(bridge.players[&p1].life, p1_life_before_threat + 5);

    // 4. CR 903.9a command-zone choice: MoveToCommandZone AND StayInZone.
    let c_move = bridge.alloc_object_id();
    let _ = bridge.add_permanent(PermanentRecord {
        object_id: c_move,
        name: "Exiled Cmdr".to_owned(),
        owner: p2,
        controller: p2,
        kind: HostKind::Creature,
        base_power: 3,
        base_toughness: 3,
        marked_damage: 0,
        tapped: TapState::Untapped,
        summoning_sick: false,
        is_commander: true,
        keywords: BTreeSet::new(),
    });
    let ch_move = bridge
        .move_permanent_to_zone(c_move, ZoneKind::Exile)
        .expect("CR 903.9a choice on exile");
    let dest_move = bridge
        .resolve_command_zone_choice(ch_move.choice_id, CommandZoneDecision::MoveToCommandZone)
        .expect("resolve move");
    assert_eq!(dest_move, ZoneKind::Command);
    assert!(bridge.players[&p2].command_zone.contains(&c_move));
    assert!(!bridge.players[&p2].exile.contains(&c_move));

    let c_stay = bridge.alloc_object_id();
    let _ = bridge.add_permanent(PermanentRecord {
        object_id: c_stay,
        name: "Recursion Cmdr".to_owned(),
        owner: p3,
        controller: p3,
        kind: HostKind::Creature,
        base_power: 2,
        base_toughness: 4,
        marked_damage: 0,
        tapped: TapState::Untapped,
        summoning_sick: false,
        is_commander: true,
        keywords: BTreeSet::new(),
    });
    let ch_stay = bridge
        .move_permanent_to_zone(c_stay, ZoneKind::Graveyard)
        .expect("CR 903.9a choice on graveyard");
    let dest_stay = bridge
        .resolve_command_zone_choice(ch_stay.choice_id, CommandZoneDecision::StayInZone)
        .expect("resolve stay");
    assert_eq!(dest_stay, ZoneKind::Graveyard);
    assert!(bridge.players[&p3].graveyard.contains(&c_stay));
    assert!(!bridge.players[&p3].command_zone.contains(&c_stay));

    // 5. Multi-blocker deathtouch + trample damage ordering (1 dmg per blocker, rest spills to defender).
    let dt_trample_atk = bridge.alloc_object_id();
    let _ = bridge.add_permanent(PermanentRecord {
        object_id: dt_trample_atk,
        name: "Venomous Tyrant".to_owned(),
        owner: p1,
        controller: p1,
        kind: HostKind::Creature,
        base_power: 7,
        base_toughness: 7,
        marked_damage: 0,
        tapped: TapState::Untapped,
        summoning_sick: false,
        is_commander: false,
        keywords: [CombatKeyword::Deathtouch, CombatKeyword::Trample]
            .into_iter()
            .collect(),
    });
    let blk1 = bridge.alloc_object_id();
    let blk2 = bridge.alloc_object_id();
    for (id, name, t) in [(blk1, "Wall of Roots", 5), (blk2, "Titan Wall", 6)] {
        let _ = bridge.add_permanent(PermanentRecord {
            object_id: id,
            name: name.to_owned(),
            owner: p2,
            controller: p2,
            kind: HostKind::Creature,
            base_power: 0,
            base_toughness: t,
            marked_damage: 0,
            tapped: TapState::Untapped,
            summoning_sick: false,
            is_commander: false,
            keywords: BTreeSet::new(),
        });
    }
    let p2_life_pre = bridge.players[&p2].life;
    let (combat_res, _, _) = bridge
        .execute_combat(
            p1,
            &[AttackerDecl {
                attacker: dt_trample_atk,
                defender: p2,
            }],
            &[BlockerOrder {
                attacker: dt_trample_atk,
                ordered_blockers: vec![blk1, blk2],
            }],
        )
        .expect("deathtouch + trample combat");
    assert!(combat_res.destroyed_creatures.contains(&blk1));
    assert!(combat_res.destroyed_creatures.contains(&blk2));
    assert_eq!(combat_res.player_life_lost.get(&p2), Some(&5));
    assert_eq!(bridge.players[&p2].life, p2_life_pre - 5);

    // 6. 21 commander damage SBA elimination + CR 800.4a cleanup.
    let lethal_cmdr = bridge.alloc_object_id();
    let _ = bridge.add_permanent(PermanentRecord {
        object_id: lethal_cmdr,
        name: "Voltron Apex".to_owned(),
        owner: p1,
        controller: p1,
        kind: HostKind::Creature,
        base_power: 16,
        base_toughness: 16,
        marked_damage: 0,
        tapped: TapState::Untapped,
        summoning_sick: false,
        is_commander: true,
        keywords: BTreeSet::new(),
    });
    let eq = bridge.alloc_object_id();
    bridge.add_attachment(
        AttachmentState {
            object_id: eq,
            kind: AttachmentKind::Equipment,
            controller: p1,
            attached_to: Some(lethal_cmdr),
            equip_cost: Some(ef_mtg_rules::ManaCost::new(vec![
                ef_mtg_rules::ManaSymbol::Generic(1),
            ])),
        },
        AttachmentBonus {
            power: 5,
            toughness: 5,
            keywords: BTreeSet::new(),
        },
    );
    // Give p4 Monarch, a permanent p4 owns, and a stolen permanent owned by p3.
    bridge.monarch.claim(p4);
    let p4_owned_perm = bridge.alloc_object_id();
    let _ = bridge.add_permanent(PermanentRecord {
        object_id: p4_owned_perm,
        name: "Dave's Relic".to_owned(),
        owner: p4,
        controller: p4,
        kind: HostKind::Other,
        base_power: 0,
        base_toughness: 0,
        marked_damage: 0,
        tapped: TapState::Untapped,
        summoning_sick: false,
        is_commander: false,
        keywords: BTreeSet::new(),
    });
    let p3_stolen_perm = bridge.alloc_object_id();
    let _ = bridge.add_permanent(PermanentRecord {
        object_id: p3_stolen_perm,
        name: "Carol's Stolen Artifact".to_owned(),
        owner: p3,
        controller: p4,
        kind: HostKind::Other,
        base_power: 0,
        base_toughness: 0,
        marked_damage: 0,
        tapped: TapState::Untapped,
        summoning_sick: false,
        is_commander: false,
        keywords: BTreeSet::new(),
    });
    // Put a pending spell from p4 on the stack; CR 800.4a must purge it.
    let _ = bridge
        .cast_spell(CastSpellSpec {
            caster: p4,
            card_def_id: CardDefId::new("daves_spell"),
            object_id: None,
            from_command_zone: false,
            mana_cost: ManaCost::parse("{0}").expect("cost"),
            x_value: 0,
            modifiers: Vec::new(),
            targets: Vec::new(),
            effect: StackEffect::GainLife { amount: 1 },
        })
        .expect("cast p4 spell");

    let (_, _, sba_events) = bridge
        .execute_combat(
            p1,
            &[AttackerDecl {
                attacker: lethal_cmdr,
                defender: p4,
            }],
            &[],
        )
        .expect("lethal commander combat");

    assert_eq!(
        bridge.players[&p4].status,
        PlayerStatus::Lost(LossReason::LethalCommanderDamage(lethal_cmdr))
    );
    assert!(sba_events.iter().any(|e| matches!(
        e,
        BridgeSbaEvent::PlayerEliminated {
            player,
            reason: LossReason::LethalCommanderDamage(cid),
        } if *player == p4 && *cid == lethal_cmdr
    )));
    assert!(sba_events.iter().any(|e| matches!(
        e,
        BridgeSbaEvent::PlayerLeftGameCleanup {
            player,
            removed_owned_permanents,
            returned_permanents,
            removed_stack_items,
        } if *player == p4
            && removed_owned_permanents.contains(&p4_owned_perm)
            && returned_permanents.contains(&p3_stolen_perm)
            && *removed_stack_items == 1
    )));
    assert!(!bridge.permanents.contains_key(&p4_owned_perm));
    assert_eq!(
        bridge.permanents.get(&p3_stolen_perm).map(|p| p.controller),
        Some(p3)
    );
    assert!(bridge.stack.is_empty());
    // CR 724.2: combat damage transfers Monarch to p1 before SBAs eliminate p4.
    assert_eq!(bridge.monarch.holder, Some(p1));
}
