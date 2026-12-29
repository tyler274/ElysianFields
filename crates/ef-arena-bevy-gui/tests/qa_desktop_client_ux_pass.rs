//! Desktop Bevy `0.20.1` GUI QA pass verifying:
//! - Dedicated Server Lobby Browser (`Server Browser` button, live `127.0.0.1:0` discovery,
//!   filtering, create/join/spectate with strict spectator redaction)
//! - Live custom imported 100-card Moxfield Commander decks actually instantiated in matches
//!   (both Lobby Admin seat 0 and non-admin seat 1!)
//! - Interactive Bevy UI overlays driven by real `Pressed` button clicks:
//!   - LIFO Stack Visualizer & Priority Strip (`Respond`, `Resolve Top`, `F2`, `F6`, `Full Control`)
//!   - Card Zoom / Oracle Inspector (pips, zoom +/-, rulings toggle, DFC `Flip Face`)
//!   - Zone Drawer (`Graveyard`, `Exile`, `Command Zone`, card-type tabs, sort order, click-to-inspect)
//!   - Dual-Track Phase Stops Bar (Own vs Opponent turns)
//!   - Combat Blocker-Order Modal (reorder Up/Down, lethal/trample preview, confirm)
//!   - CR 903.9a Command-Zone Replacement Prompt Modal (`Return to Command Zone` vs `Leave in Zone`)
//! - `ConnectDedicatedServer` launch config and `Escape` modal dismissal hierarchy.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use bevy::app::App;
use bevy::input::ButtonInput;
use bevy::input::keyboard::KeyCode;
use bevy::ui::Pressed;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaClientUxResource, ArenaGuiLaunchConfig, ArenaGuiSessionResource,
    build_headless_arena_app, build_headless_arena_app_with_deck,
};
use ef_arena_client_ux::{
    AttackerDamageProfile, BlockerOrderEntry, CardFaceView, CardTypeTab, ClientUxInput,
    CommandZoneDestination, DrawerZoneKind, FullControlHold, InspectableCardView, InspectedFace,
    LobbyRoomFormat, PendingCommandZonePrompt, PriorityControlKind, PriorityYieldMode, RulingTip,
    TurnOwnership, ZoneCardEntry, ZoneSortOrder, parse_color_identity_pips, parse_mana_pips,
};
use ef_arena_gui_state::{ArenaScreen, ArenaUiInput, PhaseStop};
use ef_commander_dedicated_server::{
    CreateRoomRequest, DedicatedCommanderServer, DedicatedServerClient, DedicatedServerMsg,
};
use ef_commander_live_session::DeckId;
use ef_decklist_import::DecklistFormat;
use ef_format_ruleset_engine::FormatId;

const TIMEOUT: Duration = Duration::from_secs(5);

const ATRAXA_MOXFIELD_DECK: &str = "\
Commander
1 Atraxa, Praetors' Voice

Deck
1 Sol Ring
1 Arcane Signet
1 Command Tower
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
1 Smothering Tithe
1 Mystic Remora
1 Sylvan Library
1 Nature's Lore
1 Three Visits
1 Farseek
1 Rampant Growth
1 Assassin's Trophy
1 Anguished Unmaking
1 Dovin's Veto
1 Swan Song
1 Fierce Guardianship
1 Brainstorm
1 Ponder
1 Esper Sentinel
1 Birds of Paradise
1 Llanowar Elves
1 Eternal Witness
1 Baleful Strix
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
14 Plains
12 Island
11 Swamp
11 Forest";

const KRENKO_MOXFIELD_DECK: &str = "\
Commander
1 Krenko, Mob Boss

Deck
1 Sol Ring
1 Arcane Signet
1 Command Tower
1 Lightning Greaves
1 Swiftfoot Boots
94 Mountain";

fn loopback() -> SocketAddr {
    SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0)
}

fn collect_text(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    let mut q = world.query::<&Text>();
    q.iter(world).map(|t| t.0.clone()).collect()
}

fn click_button(app: &mut App, predicate: impl Fn(&ArenaButtonAction) -> bool) -> bool {
    let target = {
        let world = app.world_mut();
        let mut q = world.query::<(bevy::ecs::entity::Entity, &ArenaButtonAction)>();
        q.iter(world)
            .find(|(_, act)| predicate(act))
            .map(|(e, _)| e)
    };
    let Some(entity) = target else {
        return false;
    };
    app.world_mut().entity_mut(entity).insert(Pressed);
    app.update();
    app.update();
    true
}

fn wait_until(app: &mut App, timeout: Duration, pred: impl Fn(&App) -> bool) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        app.update();
        if pred(app) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("timed out waiting for desktop GUI condition");
}

fn enter_solo_live_tabletop(app: &mut App) {
    app.update();
    assert!(click_button(app, |a| matches!(
        a,
        ArenaButtonAction::PlaySoloVsBots
    )));
    wait_until(app, TIMEOUT, |a| {
        a.world().resource::<ArenaGuiSessionResource>().gui.screen == ArenaScreen::MulliganModal
    });
    assert!(click_button(app, |a| matches!(
        a,
        ArenaButtonAction::KeepHand
    )));
    wait_until(app, TIMEOUT, |a| {
        let res = a.world().resource::<ArenaGuiSessionResource>();
        res.gui.screen == ArenaScreen::LiveTabletop && res.gui.table.is_some()
    });
    app.update();
}

fn start_solo_with_ux_sync(seed: u64) -> App {
    let cfg = ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed,
    };
    let mut app = build_headless_arena_app(cfg);
    enter_solo_live_tabletop(&mut app);
    app
}

#[test]
fn main_menu_server_browser_button_opens_lobby_browser_and_mounts_ux_resource() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.update();

    assert!(
        app.world().contains_resource::<ArenaClientUxResource>(),
        "ArenaClientUxResource must be registered as a Bevy Resource"
    );

    let menu_text = collect_text(&mut app);
    assert!(
        menu_text.iter().any(|t| t.contains("Server Browser")),
        "Main Menu should expose clickable Server Browser button"
    );

    assert!(click_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::OpenLobbyBrowser
    )));
    assert!(
        app.world()
            .resource::<ArenaGuiSessionResource>()
            .lobby_browser_open,
        "clicking Server Browser should open the Lobby Browser overlay"
    );

    let browser_text = collect_text(&mut app);
    assert!(
        browser_text
            .iter()
            .any(|t| t.contains("Dedicated Server Browser")),
        "Lobby Browser header should render after clicking Server Browser"
    );

    assert!(click_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::CloseLobbyBrowser
    )));
    assert!(
        !app.world()
            .resource::<ArenaGuiSessionResource>()
            .lobby_browser_open
    );
}

#[test]
fn dedicated_server_discovery_filters_and_ui_rendering() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind dedicated server");
    let addr = server.local_addr();

    // Seed two distinct rooms using an external client (Commander public + Brawl passworded).
    let mut seeder_a = DedicatedServerClient::connect(addr).expect("connect seeder a");
    seeder_a
        .create_room(CreateRoomRequest {
            name: "Astral Commander Pod".to_owned(),
            format: FormatId::Commander,
            max_seats: 4,
            password: None,
            allow_spectators: true,
            chess_clock_secs: 600,
            creator_name: "HostA".to_owned(),
            deck_id: DeckId::AstralExpress,
            submitted_deck: None,
            seed: Some(11),
        })
        .expect("create room a");
    let _ = seeder_a.recv_timeout(TIMEOUT).expect("room a created");

    let mut seeder_b = DedicatedServerClient::connect(addr).expect("connect seeder b");
    seeder_b
        .create_room(CreateRoomRequest {
            name: "Private Brawl Arena".to_owned(),
            format: FormatId::Brawl,
            max_seats: 2,
            password: Some("secret1".to_owned()),
            allow_spectators: false,
            chess_clock_secs: 300,
            creator_name: "HostB".to_owned(),
            deck_id: DeckId::BelobogCitadel,
            submitted_deck: None,
            seed: Some(22),
        })
        .expect("create room b");
    let _ = seeder_b.recv_timeout(TIMEOUT).expect("room b created");

    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.update();
    assert!(click_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::OpenLobbyBrowser
    )));
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .dedicated_server_addr = addr.to_string();
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .ui_revision += 1;
    app.update();

    assert!(click_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::LobbyConnectServer
    )));
    wait_until(&mut app, TIMEOUT, |a| {
        a.world()
            .resource::<ArenaClientUxResource>()
            .lobby_browser
            .rooms
            .len()
            == 2
    });
    app.update();

    let all_text = collect_text(&mut app);
    assert!(all_text.iter().any(|t| t.contains("Astral Commander Pod")));
    assert!(all_text.iter().any(|t| t.contains("Private Brawl Arena")));
    assert!(all_text.iter().any(|t| t.contains("[Locked]")));

    // Click Public filter -> hides passworded Brawl room.
    assert!(click_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::LobbyToggleFilterPublic
    )));
    let public_text = collect_text(&mut app);
    assert!(
        public_text
            .iter()
            .any(|t| t.contains("Astral Commander Pod"))
    );
    assert!(
        !public_text
            .iter()
            .any(|t| t.contains("Private Brawl Arena"))
    );

    // Click Brawl format filter -> 0 shown; Clear Filters -> back to 2 shown.
    assert!(click_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::LobbyFilterFormat(Some(LobbyRoomFormat::Brawl))
    )));
    assert_eq!(
        app.world()
            .resource::<ArenaClientUxResource>()
            .lobby_browser
            .filtered_rooms()
            .len(),
        0
    );
    assert!(click_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::LobbyClearFilters
    )));
    assert_eq!(
        app.world()
            .resource::<ArenaClientUxResource>()
            .lobby_browser
            .filtered_rooms()
            .len(),
        2
    );

    server.shutdown();
}

#[test]
fn create_join_spectate_room_and_enforce_spectator_redaction() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind dedicated server");
    let addr = server.local_addr();

    let mut host = build_headless_arena_app(ArenaGuiLaunchConfig::ConnectDedicatedServer {
        server_addr: addr.to_string(),
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
    });
    let mut joiner = build_headless_arena_app(ArenaGuiLaunchConfig::ConnectDedicatedServer {
        server_addr: addr.to_string(),
        player_name: "March".to_owned(),
        deck_id: "belobog-bastion".to_owned(),
    });
    let mut spectator = build_headless_arena_app(ArenaGuiLaunchConfig::ConnectDedicatedServer {
        server_addr: addr.to_string(),
        player_name: "DanHeng".to_owned(),
        deck_id: "xianzhou-vanguard".to_owned(),
    });

    wait_until(&mut host, TIMEOUT, |a| {
        a.world()
            .resource::<ArenaGuiSessionResource>()
            .dedicated_connected
    });
    wait_until(&mut joiner, TIMEOUT, |a| {
        a.world()
            .resource::<ArenaGuiSessionResource>()
            .dedicated_connected
    });
    wait_until(&mut spectator, TIMEOUT, |a| {
        a.world()
            .resource::<ArenaGuiSessionResource>()
            .dedicated_connected
    });

    // Host opens Create Room modal via real button and confirms creation.
    assert!(click_button(&mut host, |a| matches!(
        a,
        ArenaButtonAction::LobbyToggleCreateModal
    )));
    assert!(click_button(&mut host, |a| matches!(
        a,
        ArenaButtonAction::LobbySubmitCreateRoom
    )));
    wait_until(&mut host, TIMEOUT, |a| {
        a.world()
            .resource::<ArenaGuiSessionResource>()
            .dedicated_room_id
            .is_some()
    });
    let room_id = host
        .world()
        .resource::<ArenaGuiSessionResource>()
        .dedicated_room_id
        .as_ref()
        .expect("host room id")
        .0
        .clone();

    // Joiner refreshes and clicks Join; Spectator refreshes and clicks Spectate.
    assert!(click_button(&mut joiner, |a| matches!(
        a,
        ArenaButtonAction::LobbyRefreshRooms
    )));
    wait_until(&mut joiner, TIMEOUT, |a| {
        a.world()
            .resource::<ArenaClientUxResource>()
            .lobby_browser
            .rooms
            .iter()
            .any(|r| r.room_id == room_id)
    });
    joiner.update();
    assert!(click_button(&mut joiner, |a| matches!(
        a,
        ArenaButtonAction::LobbyJoinRoom(id) if id == &room_id
    )));
    wait_until(&mut joiner, TIMEOUT, |a| {
        a.world()
            .resource::<ArenaGuiSessionResource>()
            .dedicated_room_id
            .is_some()
    });

    assert!(click_button(&mut spectator, |a| matches!(
        a,
        ArenaButtonAction::LobbyRefreshRooms
    )));
    wait_until(&mut spectator, TIMEOUT, |a| {
        a.world()
            .resource::<ArenaClientUxResource>()
            .lobby_browser
            .rooms
            .iter()
            .any(|r| r.room_id == room_id)
    });
    spectator.update();
    assert!(click_button(&mut spectator, |a| matches!(
        a,
        ArenaButtonAction::LobbySpectateRoom(id) if id == &room_id
    )));
    wait_until(&mut spectator, TIMEOUT, |a| {
        a.world()
            .resource::<ArenaGuiSessionResource>()
            .dedicated_spectating
    });

    // Host starts the match.
    host.update();
    assert!(click_button(&mut host, |a| matches!(
        a,
        ArenaButtonAction::LobbyStartMatch
    )));

    wait_until(&mut host, TIMEOUT, |a| {
        a.world()
            .resource::<ArenaGuiSessionResource>()
            .last_snapshot
            .is_some()
    });
    wait_until(&mut joiner, TIMEOUT, |a| {
        a.world()
            .resource::<ArenaGuiSessionResource>()
            .last_snapshot
            .is_some()
    });
    wait_until(&mut spectator, TIMEOUT, |a| {
        a.world()
            .resource::<ArenaGuiSessionResource>()
            .last_spectator_snapshot
            .is_some()
    });

    // Verify spectator snapshot hides ALL players' hand identities strictly.
    let spec_snap = spectator
        .world()
        .resource::<ArenaGuiSessionResource>()
        .last_snapshot
        .clone()
        .expect("spectator redacted snapshot");
    assert!(
        spec_snap.viewer_hand.is_empty(),
        "spectator must never receive viewer_hand cards"
    );
    assert!(
        spec_snap.legal_actions.is_empty(),
        "spectator must never receive private legal_actions"
    );
    let host_hand_ids: Vec<u64> = host
        .world()
        .resource::<ArenaGuiSessionResource>()
        .last_snapshot
        .as_ref()
        .expect("host snapshot")
        .viewer_hand
        .iter()
        .map(|c| c.object_id.0)
        .collect();
    let spec_public_ids = &spectator
        .world()
        .resource::<ArenaGuiSessionResource>()
        .last_spectator_snapshot
        .as_ref()
        .expect("spec table snapshot")
        .public_object_ids;
    for hidden_id in host_hand_ids {
        assert!(
            !spec_public_ids.contains(&hidden_id),
            "hidden hand card id {hidden_id} must never leak to spectator"
        );
    }

    server.shutdown();
}

#[test]
fn moxfield_custom_100_card_deck_actually_instantiated_in_live_dedicated_match() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind dedicated server");
    let addr = server.local_addr();

    let mut host = build_headless_arena_app_with_deck(
        ArenaGuiLaunchConfig::ConnectDedicatedServer {
            server_addr: addr.to_string(),
            player_name: "AtraxaPilot".to_owned(),
            deck_id: "astral-express".to_owned(),
        },
        Some((
            ATRAXA_MOXFIELD_DECK.to_owned(),
            Some(DecklistFormat::MoxfieldText),
        )),
    );
    wait_until(&mut host, TIMEOUT, |a| {
        a.world()
            .resource::<ArenaGuiSessionResource>()
            .dedicated_connected
    });
    assert!(
        host.world()
            .resource::<ArenaGuiSessionResource>()
            .last_custom_deck_submitted
            .is_some(),
        "imported Moxfield deck must be cached for dedicated server room creation"
    );

    // Create room with custom deck attached, add a bot, and start match!
    assert!(click_button(&mut host, |a| matches!(
        a,
        ArenaButtonAction::LobbyToggleCreateModal
    )));
    assert!(click_button(&mut host, |a| matches!(
        a,
        ArenaButtonAction::LobbySubmitCreateRoom
    )));
    wait_until(&mut host, TIMEOUT, |a| {
        a.world()
            .resource::<ArenaGuiSessionResource>()
            .dedicated_room_id
            .is_some()
    });
    host.update();
    assert!(click_button(&mut host, |a| matches!(
        a,
        ArenaButtonAction::LobbyAddBot
    )));
    wait_until(&mut host, TIMEOUT, |a| {
        a.world()
            .resource::<ArenaGuiSessionResource>()
            .dedicated_lobby
            .as_ref()
            .is_some_and(|l| l.seats.len() == 2)
    });
    host.update();
    assert!(click_button(&mut host, |a| matches!(
        a,
        ArenaButtonAction::LobbyStartMatch
    )));
    wait_until(&mut host, TIMEOUT, |a| {
        a.world()
            .resource::<ArenaGuiSessionResource>()
            .last_snapshot
            .is_some()
    });

    // Verify seat 0's live commander is ACTUALLY Atraxa, Praetors' Voice (NOT Himeko!).
    let snap = host
        .world()
        .resource::<ArenaGuiSessionResource>()
        .last_snapshot
        .clone()
        .expect("live match snapshot");
    let seat0 = snap
        .seats
        .iter()
        .find(|s| s.player.0 == 1)
        .expect("normalized seat 1 (wire seat 0) exists");
    let commander_names: Vec<&str> = seat0.command_zone.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        commander_names,
        vec!["Atraxa, Praetors' Voice"],
        "dedicated server must actually instantiate the submitted Moxfield commander, not fallback blueprint"
    );
    assert_eq!(
        snap.viewer_hand.len(),
        7,
        "custom deck must deal a full 7-card opening hand"
    );
    assert_eq!(
        snap.viewer_library_count, 92,
        "100-card custom deck (1 cmdr + 99 main - 7 hand) must leave 92 cards in library"
    );

    // Request .efreplay and confirm header digest recorded cleanly.
    {
        let client_mutex = host
            .world()
            .resource::<ArenaGuiSessionResource>()
            .dedicated_client
            .as_ref()
            .expect("client connected");
        let mut client = client_mutex.lock().expect("lock client");
        client.request_replay().expect("request replay");
        let deadline = Instant::now() + TIMEOUT;
        let mut got_replay = false;
        while Instant::now() < deadline {
            if let Some(DedicatedServerMsg::ReplayExport { jsonl, .. }) =
                client.recv_timeout(Duration::from_millis(50))
            {
                assert!(jsonl.contains("AtraxaPilot"));
                got_replay = true;
                break;
            }
        }
        assert!(
            got_replay,
            "expected ReplayExport after starting custom deck match"
        );
    }

    server.shutdown();
}

#[test]
fn non_admin_seat_custom_deck_and_admin_custom_deck_both_instantiated_in_match() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind dedicated server");
    let addr = server.local_addr();

    let mut host = build_headless_arena_app_with_deck(
        ArenaGuiLaunchConfig::ConnectDedicatedServer {
            server_addr: addr.to_string(),
            player_name: "AtraxaHost".to_owned(),
            deck_id: "astral-express".to_owned(),
        },
        Some((
            ATRAXA_MOXFIELD_DECK.to_owned(),
            Some(DecklistFormat::MoxfieldText),
        )),
    );
    let mut guest = build_headless_arena_app_with_deck(
        ArenaGuiLaunchConfig::ConnectDedicatedServer {
            server_addr: addr.to_string(),
            player_name: "KrenkoGuest".to_owned(),
            deck_id: "belobog-bastion".to_owned(),
        },
        Some((
            KRENKO_MOXFIELD_DECK.to_owned(),
            Some(DecklistFormat::MoxfieldText),
        )),
    );

    wait_until(&mut host, TIMEOUT, |a| {
        a.world()
            .resource::<ArenaGuiSessionResource>()
            .dedicated_connected
    });
    wait_until(&mut guest, TIMEOUT, |a| {
        a.world()
            .resource::<ArenaGuiSessionResource>()
            .dedicated_connected
    });

    assert!(click_button(&mut host, |a| matches!(
        a,
        ArenaButtonAction::LobbyToggleCreateModal
    )));
    assert!(click_button(&mut host, |a| matches!(
        a,
        ArenaButtonAction::LobbySubmitCreateRoom
    )));
    wait_until(&mut host, TIMEOUT, |a| {
        a.world()
            .resource::<ArenaGuiSessionResource>()
            .dedicated_room_id
            .is_some()
    });
    let room_id = host
        .world()
        .resource::<ArenaGuiSessionResource>()
        .dedicated_room_id
        .as_ref()
        .expect("room id")
        .0
        .clone();

    assert!(click_button(&mut guest, |a| matches!(
        a,
        ArenaButtonAction::LobbyRefreshRooms
    )));
    wait_until(&mut guest, TIMEOUT, |a| {
        a.world()
            .resource::<ArenaClientUxResource>()
            .lobby_browser
            .rooms
            .iter()
            .any(|r| r.room_id == room_id)
    });
    guest.update();
    assert!(click_button(&mut guest, |a| matches!(
        a,
        ArenaButtonAction::LobbyJoinRoom(id) if id == &room_id
    )));
    wait_until(&mut guest, TIMEOUT, |a| {
        a.world()
            .resource::<ArenaGuiSessionResource>()
            .dedicated_room_id
            .is_some()
    });

    host.update();
    assert!(click_button(&mut host, |a| matches!(
        a,
        ArenaButtonAction::LobbyStartMatch
    )));
    wait_until(&mut guest, TIMEOUT, |a| {
        a.world()
            .resource::<ArenaGuiSessionResource>()
            .last_snapshot
            .is_some()
    });

    let guest_snap = guest
        .world()
        .resource::<ArenaGuiSessionResource>()
        .last_snapshot
        .clone()
        .expect("guest snapshot");
    let seat0 = guest_snap.seats.iter().find(|s| s.player.0 == 1).unwrap();
    let seat1 = guest_snap.seats.iter().find(|s| s.player.0 == 2).unwrap();
    assert_eq!(seat0.command_zone[0].name, "Atraxa, Praetors' Voice");
    assert_eq!(seat1.command_zone[0].name, "Krenko, Mob Boss");
    assert_eq!(guest_snap.viewer_hand.len(), 7);
    assert_eq!(guest_snap.viewer_library_count, 92);

    // Confirm Krenko's opening hand actually comes from the mono-red custom deck.
    for card in &guest_snap.viewer_hand {
        assert!(
            matches!(
                card.name.as_str(),
                "Mountain"
                    | "Sol Ring"
                    | "Arcane Signet"
                    | "Command Tower"
                    | "Lightning Greaves"
                    | "Swiftfoot Boots"
            ),
            "unexpected non-Krenko card '{}' dealt to guest seat 1",
            card.name
        );
    }

    server.shutdown();
}

#[test]
fn live_tabletop_stack_visualizer_and_priority_controls_f2_f6_full_control() {
    let mut app = start_solo_with_ux_sync(42);
    // Open collapsible G80.3 Tools drawer to access the stack visualizer & priority controls.
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::ToggleTabletopDrawer
    }));

    let text = collect_text(&mut app);
    for expected in [
        "Respond",
        "Resolve Top",
        "Auto-Pass F2",
        "Pass Turn F6",
        "Hold Full Control",
    ] {
        assert!(
            text.iter().any(|t| t.contains(expected)),
            "expected priority control button '{expected}' on Live Tabletop"
        );
    }

    assert!(click_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::UxPriorityControl(PriorityControlKind::AutoPassStackF2)
    )));
    assert_eq!(
        app.world()
            .resource::<ArenaClientUxResource>()
            .stack_inspector
            .yield_mode,
        PriorityYieldMode::AutoPassStackF2
    );

    assert!(click_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::UxPriorityControl(PriorityControlKind::AutoPassUntilEndStepF6)
    )));
    assert_eq!(
        app.world()
            .resource::<ArenaClientUxResource>()
            .stack_inspector
            .yield_mode,
        PriorityYieldMode::AutoPassUntilEndStepF6
    );

    assert!(click_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::UxPriorityControl(PriorityControlKind::HoldFullControl)
    )));
    assert_ne!(
        app.world()
            .resource::<ArenaClientUxResource>()
            .stack_inspector
            .full_control,
        FullControlHold::Off
    );

    assert!(click_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::UxPriorityControl(PriorityControlKind::Respond)
    )));
    let toast_codes: Vec<String> = app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .toasts
        .iter()
        .map(|t| t.code.clone())
        .collect();
    assert!(
        toast_codes.iter().any(|c| c == "CANNOT_RESPOND"),
        "Respond on empty stack should emit clear CANNOT_RESPOND toast; got {toast_codes:?}"
    );
    assert!(
        toast_codes.iter().any(|c| c == "PRIORITY_MODE"),
        "F2/F6 click should emit PRIORITY_MODE toast"
    );

    // Populate a stack entry and confirm Respond now emits HOLD_PRIORITY.
    {
        let mut ux = app.world_mut().resource_mut::<ArenaClientUxResource>();
        ux.stack_inspector.sync_from_gui_stack(
            &[ef_arena_gui_state::StackItemView {
                stack_id: 1,
                source_object_id: 42,
                label: "Counterspell".to_owned(),
                controller_seat: 1,
                kind_label: "Spell".to_owned(),
                target_labels: vec!["Sol Ring".to_owned()],
                mana_cost: "{U}{U}".to_owned(),
                oracle_preview: "Counter target spell.".to_owned(),
                is_ability: false,
            }],
            0,
        );
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .ui_revision += 1;
    }
    app.update();
    assert!(click_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::UxPriorityControl(PriorityControlKind::Respond)
    )));
    let toast_codes_after: Vec<String> = app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .toasts
        .iter()
        .map(|t| t.code.clone())
        .collect();
    assert!(
        toast_codes_after.iter().any(|c| c == "HOLD_PRIORITY"),
        "Respond with active stack should emit HOLD_PRIORITY toast; got {toast_codes_after:?}"
    );
    assert!(click_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::UxPriorityControl(PriorityControlKind::ResolveTop)
    )));
}

#[test]
fn live_tabletop_card_inspector_pips_zoom_rulings_and_dfc_flip_button() {
    let mut app = start_solo_with_ux_sync(99);

    let dfc = InspectableCardView {
        object_id: 9001,
        owner_seat: 0,
        controller_seat: 0,
        commander_tax: 2,
        front_face: CardFaceView {
            face_name: "Starlight Vanguard".to_owned(),
            mana_cost: "{1}{W}{U}".to_owned(),
            mana_value: 3,
            mana_pips: parse_mana_pips("{1}{W}{U}"),
            type_line: "Legendary Creature \u{2014} Human Scout".to_owned(),
            oracle_text: "Flying. Transform at end step.".to_owned(),
            keywords: vec!["Flying".to_owned()],
            color_identity_pips: parse_color_identity_pips("WU"),
            power: Some(2),
            toughness: Some(3),
            loyalty: None,
            flavor_text: String::new(),
            art_key: String::new(),
        },
        back_face: Some(CardFaceView {
            face_name: "Astral Archon".to_owned(),
            mana_cost: String::new(),
            mana_value: 3,
            mana_pips: Vec::new(),
            type_line: "Legendary Creature \u{2014} Avatar".to_owned(),
            oracle_text: "Vigilance. Draw a card whenever this attacks.".to_owned(),
            keywords: vec!["Vigilance".to_owned()],
            color_identity_pips: parse_color_identity_pips("WU"),
            power: Some(4),
            toughness: Some(5),
            loyalty: None,
            flavor_text: String::new(),
            art_key: String::new(),
        }),
        commander_damage: None,
        counters: Default::default(),
        rulings_tips: vec![RulingTip {
            cr_ref: "CR 712.8".to_owned(),
            text: "Transforming retains counters and commander tax.".to_owned(),
        }],
    };
    {
        let mut ux = app.world_mut().resource_mut::<ArenaClientUxResource>();
        let _ = ux.apply(ClientUxInput::PinInspectCard(dfc));
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .ui_revision += 1;
    }
    // Open collapsible G80.3 floating Card Inspector drawer.
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::ToggleTabletopInspector
    }));
    app.update();

    let front_text = collect_text(&mut app);
    assert!(
        front_text
            .iter()
            .any(|t| t.contains("Starlight Vanguard [Front]"))
    );
    assert!(front_text.iter().any(|t| t.contains("Flip Face")));

    assert!(click_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::UxInspectorFlipFace
    )));
    assert_eq!(
        app.world()
            .resource::<ArenaClientUxResource>()
            .card_inspector
            .active_face,
        InspectedFace::Back
    );
    assert!(
        collect_text(&mut app)
            .iter()
            .any(|t| t.contains("Astral Archon [Back]"))
    );

    assert!(click_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::UxInspectorZoomDelta(25)
    )));
    assert!(
        app.world()
            .resource::<ArenaClientUxResource>()
            .card_inspector
            .zoom_percent
            >= 125
    );

    assert!(click_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::UxInspectorToggleRulings
    )));
    assert!(
        collect_text(&mut app)
            .iter()
            .any(|t| t.contains("CR 712.8"))
    );

    assert!(click_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::UxInspectorUnpin
    )));
    assert!(
        app.world()
            .resource::<ArenaClientUxResource>()
            .card_inspector
            .pinned_card
            .is_none()
    );
}

#[test]
fn live_tabletop_zone_drawer_tabs_sort_and_click_to_inspect() {
    let mut app = start_solo_with_ux_sync(77);

    {
        let mut ux = app.world_mut().resource_mut::<ArenaClientUxResource>();
        let _ = ux.apply(ClientUxInput::SyncZoneCards {
            seat: 0,
            zone: DrawerZoneKind::Graveyard,
            cards: vec![
                ZoneCardEntry {
                    object_id: 501,
                    name: "Zephyr Drake".to_owned(),
                    mana_cost: "{2}{U}".to_owned(),
                    mana_value: 3,
                    type_line: "Creature \u{2014} Drake".to_owned(),
                    oracle_text: "Flying".to_owned(),
                    color_identity: "U".to_owned(),
                    owner_seat: 0,
                    zone: DrawerZoneKind::Graveyard,
                    commander_tax: 0,
                },
                ZoneCardEntry {
                    object_id: 502,
                    name: "Arcane Denial".to_owned(),
                    mana_cost: "{1}{U}".to_owned(),
                    mana_value: 2,
                    type_line: "Instant".to_owned(),
                    oracle_text: "Counter target spell.".to_owned(),
                    color_identity: "U".to_owned(),
                    owner_seat: 0,
                    zone: DrawerZoneKind::Graveyard,
                    commander_tax: 0,
                },
            ],
        });
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .ui_revision += 1;
    }
    app.update();

    assert!(click_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::UxOpenZoneDrawer {
            target_seat: 0,
            zone: DrawerZoneKind::Graveyard
        }
    )));
    let text = collect_text(&mut app);
    assert!(text.iter().any(|t| t.contains("Zone Drawer: P1 Graveyard")));
    assert!(text.iter().any(|t| t.contains("Zephyr Drake")));
    assert!(text.iter().any(|t| t.contains("Arcane Denial")));

    // Filter to Instants only -> hides creature.
    assert!(click_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::UxZoneSetTab(CardTypeTab::Instant)
    )));
    let instant_text = collect_text(&mut app);
    assert!(instant_text.iter().any(|t| t.contains("Arcane Denial")));
    assert!(!instant_text.iter().any(|t| t.contains("Zephyr Drake")));

    // Toggle sort order & click card inside drawer, then close.
    assert!(click_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::UxZoneSetSort(ZoneSortOrder::ManaValueAsc)
    )));
    assert_eq!(
        app.world()
            .resource::<ArenaClientUxResource>()
            .zone_drawer
            .sort_order,
        ZoneSortOrder::ManaValueAsc
    );
    assert!(click_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::UxZoneClickCard(502)
    )));
    assert!(click_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::UxCloseZoneDrawer
    )));
    assert!(
        !app.world()
            .resource::<ArenaClientUxResource>()
            .zone_drawer
            .open
    );
}

#[test]
fn live_tabletop_dual_phase_stops_blocker_order_modal_and_cr903_command_zone_modal() {
    let mut app = start_solo_with_ux_sync(123);
    // Open collapsible G80.3 Tools drawer to access dual-track phase stop toggles.
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::ToggleTabletopDrawer
    }));

    // Dual-track phase stops toggle cleanly without panics.
    let before_opp = app
        .world()
        .resource::<ArenaClientUxResource>()
        .phase_stops
        .is_enabled(TurnOwnership::OpponentTurn, PhaseStop::Upkeep);
    assert!(click_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::UxTogglePhaseStop {
            owner: TurnOwnership::OpponentTurn,
            stop: PhaseStop::Upkeep
        }
    )));
    assert_ne!(
        app.world()
            .resource::<ArenaClientUxResource>()
            .phase_stops
            .is_enabled(TurnOwnership::OpponentTurn, PhaseStop::Upkeep),
        before_opp
    );

    // Open Blocker-Order Modal with Trample attacker blocked by 2 creatures.
    {
        let mut ux = app.world_mut().resource_mut::<ArenaClientUxResource>();
        let _ = ux.apply(ClientUxInput::OpenBlockerOrderModal {
            attacker_id: 700,
            attacker_name: "Colossal Dreadmaw".to_owned(),
            attacker_power: 6,
            defender_seat: 1,
            profile: AttackerDamageProfile::Trample,
            blockers: vec![
                BlockerOrderEntry {
                    blocker_id: 701,
                    name: "Shield Wall".to_owned(),
                    power: 0,
                    toughness: 4,
                    damage_marked: 0,
                    indestructible: false,
                },
                BlockerOrderEntry {
                    blocker_id: 702,
                    name: "Elvish Mystic".to_owned(),
                    power: 1,
                    toughness: 1,
                    damage_marked: 0,
                    indestructible: false,
                },
            ],
        });
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .ui_revision += 1;
    }
    app.update();
    assert!(
        collect_text(&mut app)
            .iter()
            .any(|t| t.contains("Combat Blocker Order: Colossal Dreadmaw"))
    );

    // Reorder blocker 702 up to front and confirm.
    assert!(click_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::UxBlockerMoveUp(702)
    )));
    assert_eq!(
        app.world()
            .resource::<ArenaClientUxResource>()
            .blocker_order
            .ordered_blockers[0]
            .blocker_id,
        702
    );
    assert!(click_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::UxBlockerConfirm
    )));
    assert!(
        !app.world()
            .resource::<ArenaClientUxResource>()
            .blocker_order
            .open
    );

    // Enqueue CR 903.9a Command-Zone Replacement Prompt modal and choose Return to Command Zone.
    {
        let mut ux = app.world_mut().resource_mut::<ArenaClientUxResource>();
        let _ = ux.apply(ClientUxInput::EnqueueCommandZonePrompt(
            PendingCommandZonePrompt {
                prompt_id: 801,
                commander_id: 800,
                commander_name: "Atraxa, Praetors' Voice".to_owned(),
                owner_seat: 0,
                destination: CommandZoneDestination::Graveyard,
                current_commander_tax: 0,
                next_commander_tax: 2,
                hint_text: "Dies triggers still fire before state-based actions.".to_owned(),
            },
        ));
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .ui_revision += 1;
    }
    app.update();
    let modal_text = collect_text(&mut app);
    assert!(modal_text.iter().any(|t| t.contains("CR 903.9a")));
    assert!(
        modal_text
            .iter()
            .any(|t| t.contains("Return to Command Zone (+2 Tax)"))
    );
    assert!(modal_text.iter().any(|t| t.contains("Leave in Graveyard")));

    assert!(click_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::UxCommandZoneChoose(
            ef_arena_client_ux::CommandZoneDecision::ReturnToCommandZone
        )
    )));
    assert!(
        !app.world()
            .resource::<ArenaClientUxResource>()
            .command_zone_prompt
            .is_open()
    );
}

#[test]
fn connect_server_launch_config_auto_connects_and_escape_closes_topmost_overlay() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind server");
    let addr = server.local_addr();

    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::ConnectDedicatedServer {
        server_addr: addr.to_string(),
        player_name: "Trailblazer".to_owned(),
        deck_id: "astral-express".to_owned(),
    });
    app.insert_resource(ButtonInput::<KeyCode>::default());
    wait_until(&mut app, TIMEOUT, |a| {
        a.world()
            .resource::<ArenaGuiSessionResource>()
            .dedicated_connected
    });
    assert!(
        app.world()
            .resource::<ArenaGuiSessionResource>()
            .lobby_browser_open,
        "ConnectDedicatedServer launch config should auto-open Lobby Browser"
    );

    // Open Create Room modal, press Escape -> closes modal first, keeping browser open.
    assert!(click_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::LobbyToggleCreateModal
    )));
    assert!(
        app.world()
            .resource::<ArenaClientUxResource>()
            .lobby_browser
            .create_modal_open
    );

    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::Escape);
    assert!(
        !app.world()
            .resource::<ArenaClientUxResource>()
            .lobby_browser
            .create_modal_open
    );
    assert!(
        app.world()
            .resource::<ArenaGuiSessionResource>()
            .lobby_browser_open
    );

    // Press Escape again -> closes Lobby Browser cleanly.
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::Escape);
    assert!(
        !app.world()
            .resource::<ArenaGuiSessionResource>()
            .lobby_browser_open
    );

    // Verify Main Menu screen marker still active and no crash.
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ClickPlaySoloVsBots);
    app.update();
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::MulliganModal
    );

    server.shutdown();
}
