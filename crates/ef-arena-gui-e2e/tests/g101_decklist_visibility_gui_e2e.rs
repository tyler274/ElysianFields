#![forbid(unsafe_code)]
//! Purple-team GUI and loopback wire E2E verification for toggleable `DecklistVisibility`
//! (`Closed` default vs `Open`) across Singleplayer Play Modes, Multiplayer Lobby Rule-0,
//! and the collapsible `[Odds]` side-rail.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use bevy::app::App;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::ruleset_bridge::decklist_visibility_badge;
use ef_arena_bevy_gui::{
    ArenaGuiLaunchConfig, ArenaGuiSessionResource, OddsPersonaHudResource, build_headless_arena_app,
};
use ef_arena_gui_state::{ArenaScreen, ArenaUiInput};
use ef_commander_dedicated_server::{
    CreateRoomRequest, DedicatedCommanderServer, DedicatedServerClient, DedicatedServerMsg,
    SeatDecklistView,
};
use ef_commander_live_session::DeckId;
use ef_format_ruleset_engine::{DecklistVisibility, FormatId, LobbyRulesetOverride, Rule0DiffKind};
use ef_mtg_bot_ai::probability::{
    CardCategory, DecklistVisibilityMode, OpenDecklistCard, OpponentSeenTracker, PublicZoneSource,
};
use ef_mtg_deckbuilder::{DeckEntry, DeckList};
use ef_mtg_rules::PlayerId;
use ef_tabletop_hud_ux::OverlayMode;

const IO_TIMEOUT: Duration = Duration::from_secs(5);

fn loopback() -> SocketAddr {
    "127.0.0.1:0".parse().expect("loopback address")
}

fn wait_for<T, F>(client: &mut DedicatedServerClient, mut pred: F) -> T
where
    F: FnMut(DedicatedServerMsg) -> Option<T>,
{
    let deadline = Instant::now() + IO_TIMEOUT;
    loop {
        if let Some(msg) = client.poll_event()
            && let Some(hit) = pred(msg)
        {
            return hit;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for expected DedicatedServerMsg"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn collect_all_ui_text(app: &mut App) -> Vec<String> {
    let mut out = Vec::new();
    let world = app.world_mut();
    let mut query = world.query::<&Text>();
    for text in query.iter(world) {
        out.push(text.0.clone());
    }
    out
}

fn secret_seat0_deck() -> DeckList {
    DeckList {
        name: Some("G101 Secret Brew 4417".to_owned()),
        commander: vec![DeckEntry::new(1, "Urza, Lord High Artificer")],
        companion: Vec::new(),
        deck: vec![
            DeckEntry::new(1, "Sol Ring"),
            DeckEntry::new(1, "Counterspell"),
            DeckEntry::new(1, "Brainstorm"),
            DeckEntry::new(96, "Island"),
        ],
        sideboard: Vec::new(),
        maybeboard: Vec::new(),
    }
}

#[test]
fn singleplayer_toggle_closed_open_closed_gates_odds_rail_and_tracker() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral_express".to_owned(),
        seed: 101_002,
    });
    app.update();

    // Default visibility must be Closed on both session and HUD resources.
    assert_eq!(
        app.world()
            .resource::<ArenaGuiSessionResource>()
            .decklist_visibility,
        DecklistVisibility::Closed
    );
    assert_eq!(
        app.world()
            .resource::<OddsPersonaHudResource>()
            .decklist_visibility,
        DecklistVisibility::Closed
    );

    // Main Menu Play Modes surface renders the Closed toggle badge.
    let menu_texts = collect_all_ui_text(&mut app);
    assert!(
        menu_texts
            .iter()
            .any(|t| t.contains("Solo Decklists: CLOSED")),
        "expected Solo Decklists: CLOSED on Main Menu, got: {menu_texts:?}"
    );

    // Start solo match under Closed and expand [Odds] rail to OpponentSeen.
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.process_input(ArenaUiInput::ClickPlaySoloVsBots);
        session.process_input(ArenaUiInput::ClickKeepHand);
    }
    app.update();
    app.update();

    {
        let mut odds = app.world_mut().resource_mut::<OddsPersonaHudResource>();
        odds.set_overlay_mode(OverlayMode::OpponentSeen);
        app.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .ui_revision += 1;
    }
    app.update();

    // Identify bot 1's actual blueprint card names so we can assert zero unplayed leaks.
    let bot_deck_bp = ef_commander_live_session::deck_by_id(DeckId::BelobogCitadel);
    let already_public_names: std::collections::BTreeSet<String> = {
        let odds = app.world().resource::<OddsPersonaHudResource>();
        odds.opponent_tracker
            .seen_cards(PlayerId(1))
            .into_iter()
            .map(|r| r.card_name.to_ascii_lowercase())
            .collect()
    };
    let hidden_bot_card = bot_deck_bp
        .main_deck
        .iter()
        .find(|c| {
            !already_public_names.contains(&c.name.to_ascii_lowercase())
                && c.name != bot_deck_bp.commander.name
                && c.name != "Plains"
                && c.name != "Mountain"
        })
        .expect("at least one unplayed non-basic bot card")
        .name
        .clone();

    // Under Closed: header must state HIDDEN, tracker must stay Closed, zero unplayed leaks.
    let closed_texts = collect_all_ui_text(&mut app);
    assert!(
        closed_texts
            .iter()
            .any(|t| t == "Decklists: HIDDEN (Public Zones Only)"),
        "expected HIDDEN header under Closed mode"
    );
    assert!(
        !closed_texts.iter().any(|t| t.contains(&hidden_bot_card)),
        "Closed [Odds] rail leaked unplayed bot card '{hidden_bot_card}'"
    );
    {
        let session = app.world().resource::<ArenaGuiSessionResource>();
        assert!(session.solo_bot_decklists.is_empty());
        let odds = app.world().resource::<OddsPersonaHudResource>();
        assert_eq!(
            odds.opponent_tracker.visibility(),
            DecklistVisibilityMode::Closed
        );
        assert_eq!(odds.open_opponent_decklist_count(), 0);
        assert!(odds.opponent_open_decklist_rows(1).is_empty());
        assert_eq!(odds.remaining_unplayed_copies(1, &hidden_bot_card), None);
        let vm_json = serde_json::to_string(&odds.odds_view_model).expect("serialize vm");
        assert!(
            !vm_json.contains(&hidden_bot_card),
            "Closed backing OddsOverlayViewModel leaked '{hidden_bot_card}'"
        );
    }

    // Toggle Closed -> Open in Singleplayer.
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        let next = session.toggle_decklist_visibility();
        assert_eq!(next, DecklistVisibility::Open);
    }
    app.update();

    let open_texts = collect_all_ui_text(&mut app);
    assert!(
        open_texts.iter().any(|t| t == "Decklists: OPEN"),
        "expected Decklists: OPEN header after toggling Open"
    );
    assert!(
        open_texts.iter().any(|t| t.contains(&hidden_bot_card)),
        "expected Open [Odds] rail to show validated bot card '{hidden_bot_card}'"
    );

    let initial_rem = app
        .world()
        .resource::<OddsPersonaHudResource>()
        .remaining_unplayed_copies(1, &hidden_bot_card)
        .expect("remaining count in Open mode");
    assert!(initial_rem >= 1);

    // Observing the same object transition across public zones decrements exactly once.
    {
        let mut odds = app.world_mut().resource_mut::<OddsPersonaHudResource>();
        odds.record_public_opponent_card(
            1,
            Some(990_101),
            &hidden_bot_card,
            PublicZoneSource::Stack,
            CardCategory::Threat,
        );
        odds.record_public_opponent_card(
            1,
            Some(990_101),
            &hidden_bot_card,
            PublicZoneSource::Battlefield,
            CardCategory::Threat,
        );
        assert_eq!(
            odds.remaining_unplayed_copies(1, &hidden_bot_card),
            Some(initial_rem.saturating_sub(1))
        );
    }

    // Toggle Open -> Closed: must purge cached bot decklists and stop showing hidden cards.
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        let next = session.toggle_decklist_visibility();
        assert_eq!(next, DecklistVisibility::Closed);
    }
    app.update();

    let reclosed_texts = collect_all_ui_text(&mut app);
    assert!(
        reclosed_texts
            .iter()
            .any(|t| t == "Decklists: HIDDEN (Public Zones Only)"),
        "expected HIDDEN header after toggling back to Closed"
    );
    {
        let session = app.world().resource::<ArenaGuiSessionResource>();
        assert!(session.solo_bot_decklists.is_empty());
        let odds = app.world().resource::<OddsPersonaHudResource>();
        assert_eq!(odds.open_opponent_decklist_count(), 0);
        assert!(odds.opponent_open_decklist_rows(1).is_empty());
        assert_eq!(odds.remaining_unplayed_copies(1, &hidden_bot_card), None);
    }
    // Check specifically that no `rem x` open-decklist row remains in ECS text.
    assert!(
        !reclosed_texts
            .iter()
            .any(|t| t.trim_start().starts_with("rem x")),
        "expected zero open-decklist remaining rows after returning to Closed"
    );
}

#[test]
fn multiplayer_rule0_toggle_redacts_closed_enforces_bans_and_opens_odds_rail() {
    let custom_deck = secret_seat0_deck();
    let secret_tokens = [
        "G101 Secret Brew 4417",
        "Urza, Lord High Artificer",
        "Sol Ring",
        "Counterspell",
        "Brainstorm",
    ];

    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind dedicated server");
    let addr = server.local_addr();

    // Seat 0 (Admin) uses direct DedicatedServerClient.
    let mut host = DedicatedServerClient::connect_with_timeout(addr, IO_TIMEOUT).expect("host");
    host.create_room(CreateRoomRequest {
        name: "G101 Visibility Pod".to_owned(),
        format: FormatId::Commander,
        max_seats: 2,
        password: None,
        allow_spectators: true,
        chess_clock_secs: 0,
        creator_name: "Host".to_owned(),
        deck_id: DeckId::AstralExpress,
        submitted_deck: Some(custom_deck.clone()),
        seed: Some(101_003),
    })
    .expect("create room");
    let (room_id, _) = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::RoomCreated { room_id, lobby, .. } => Some((room_id, lobby)),
        _ => None,
    });

    // Seat 1 (Peer) runs inside a real headless Bevy Arena GUI App.
    let mut peer_app = build_headless_arena_app(ArenaGuiLaunchConfig::ConnectDedicatedServer {
        server_addr: addr.to_string(),
        player_name: "Guest".to_owned(),
        deck_id: "xianzhou_luofu".to_owned(),
    });
    peer_app.update();

    {
        let session = peer_app.world().resource::<ArenaGuiSessionResource>();
        let client = session.dedicated_client.as_ref().expect("dedicated client");
        let mut guard = client.lock().expect("lock");
        guard
            .join_room(room_id.clone(), "Guest", None, DeckId::XianzhouLuofu, None)
            .expect("join room");
    }

    // Pump peer app until LobbyUpdated / JoinedRoom arrives.
    let deadline = Instant::now() + IO_TIMEOUT;
    while peer_app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .dedicated_lobby
        .is_none()
    {
        peer_app.update();
        assert!(Instant::now() < deadline, "peer did not receive JoinedRoom");
        std::thread::sleep(Duration::from_millis(5));
    }

    // Request SeatDecklists under default Closed policy.
    peer_app
        .world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .request_dedicated_seat_decklists();
    let deadline = Instant::now() + IO_TIMEOUT;
    while peer_app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .seat_decklists
        .is_empty()
    {
        peer_app.update();
        assert!(
            Instant::now() < deadline,
            "peer did not receive SeatDecklists"
        );
        std::thread::sleep(Duration::from_millis(5));
    }

    // Render Multiplayer Lobby + Rule-0 panel and verify Closed badge and redaction.
    {
        let mut session = peer_app
            .world_mut()
            .resource_mut::<ArenaGuiSessionResource>();
        session.local_seat = 1;
        session.lobby_browser_open = true;
        session.gui.screen = ArenaScreen::MultiplayerLobby;
        session.rule0_panel_open = true;
        session.ui_revision += 1;
    }
    peer_app.update();

    // Non-admin Seat 1 cannot see Seat 0's secret card names or custom deck name in lobby/session.
    {
        let session = peer_app.world().resource::<ArenaGuiSessionResource>();
        let lobby = session.dedicated_lobby.as_ref().expect("lobby");
        assert_eq!(
            lobby.effective_ruleset.decklist_visibility,
            DecklistVisibility::Closed
        );
        assert!(lobby.seats[0].deck_validated);
        assert_eq!(lobby.seats[0].deck_card_count, 100);
        assert!(lobby.seats[0].decklist_redacted);
        assert!(lobby.seats[0].custom_deck_name.is_none());

        assert!(session.seat_decklists[0].decklist_redacted);
        assert!(session.seat_decklists[0].custom_deck_name.is_none());
        assert!(session.seat_decklists[0].visible_decklist.is_none());
        let json = serde_json::to_string(&session.seat_decklists[0]).expect("serialize");
        for tok in secret_tokens {
            assert!(
                !json.contains(tok),
                "Closed SeatDecklistView leaked '{tok}'"
            );
        }
    }

    // Non-admin attempt to flip DecklistVisibility::Open must be rejected fail-closed.
    {
        let mut session = peer_app
            .world_mut()
            .resource_mut::<ArenaGuiSessionResource>();
        session.send_dedicated_decklist_visibility(DecklistVisibility::Open);
    }
    let deadline = Instant::now() + IO_TIMEOUT;
    loop {
        peer_app.update();
        let err = peer_app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .last_error
            .clone();
        if let Some(msg) = err
            && !msg.is_empty()
        {
            break;
        }
        assert!(Instant::now() < deadline, "expected non-admin rejection");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        peer_app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .decklist_visibility,
        DecklistVisibility::Closed
    );

    // Admin Seat 0 house-bans Sol Ring while keeping Decklists Closed: validation updates
    // immediately (Seat 0 becomes invalid) while Seat 0's card names stay strictly redacted!
    host.update_rule0(LobbyRulesetOverride {
        house_banned_cards: ["Sol Ring".to_owned()].into_iter().collect(),
        decklist_visibility: Some(DecklistVisibility::Closed),
        ..LobbyRulesetOverride::default()
    })
    .expect("house ban under closed");
    let deadline = Instant::now() + IO_TIMEOUT;
    loop {
        peer_app.update();
        let invalid = peer_app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .dedicated_lobby
            .as_ref()
            .is_some_and(|l| !l.seats[0].deck_validated);
        if invalid {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "peer did not observe house-ban validation update"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    {
        let lobby = peer_app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .dedicated_lobby
            .as_ref()
            .expect("lobby");
        assert!(lobby.seats[0].decklist_redacted);
        assert!(lobby.seats[0].custom_deck_name.is_none());
        assert_eq!(
            decklist_visibility_badge(lobby.effective_ruleset.decklist_visibility),
            "Decklists: CLOSED"
        );
    }

    // Verify Seat 1's rendered UI does not leak any secret token from Seat 0.
    let closed_lobby_texts = collect_all_ui_text(&mut peer_app);
    assert!(
        closed_lobby_texts
            .iter()
            .any(|t| t.contains("Decklists: CLOSED")),
        "expected Decklists: CLOSED badge in Rule-0 panel"
    );
    for tok in secret_tokens {
        // "Sol Ring" is expected as a house-ban Rule-0 pill/diff, never as Seat 0's deck card.
        if tok == "Sol Ring" {
            continue;
        }
        assert!(
            !closed_lobby_texts.iter().any(|t| t.contains(tok)),
            "Closed lobby UI leaked secret token '{tok}'"
        );
    }

    // Admin Seat 0 switches DecklistVisibility to Open (preserving house ban cleared so valid).
    host.update_rule0(LobbyRulesetOverride {
        decklist_visibility: Some(DecklistVisibility::Open),
        ..LobbyRulesetOverride::default()
    })
    .expect("rule0 open");
    let deadline = Instant::now() + IO_TIMEOUT;
    loop {
        peer_app.update();
        let is_open = peer_app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .decklist_visibility
            == DecklistVisibility::Open;
        if is_open {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "peer did not receive Open LobbyUpdated"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    {
        let session = peer_app.world().resource::<ArenaGuiSessionResource>();
        assert!(
            session
                .active_ruleset
                .rule0_diffs
                .iter()
                .any(|d| d.kind == Rule0DiffKind::DecklistVisibilityChanged
                    && d.summary == "Decklists: OPEN"),
            "expected Decklists: OPEN diff badge in active_ruleset"
        );
    }

    // Request updated SeatDecklists in Open mode and inspect Seat 1's [Odds] rail.
    peer_app
        .world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .request_dedicated_seat_decklists();
    let deadline = Instant::now() + IO_TIMEOUT;
    loop {
        peer_app.update();
        let got_open = peer_app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .seat_decklists
            .first()
            .is_some_and(|e| e.visible_decklist.is_some());
        if got_open {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "peer did not receive Open SeatDecklists"
        );
        std::thread::sleep(Duration::from_millis(5));
    }

    // Populate a minimal LiveTabletop view for Seat 1 and open [Odds] rail to OpponentSeen.
    {
        let mut session = peer_app
            .world_mut()
            .resource_mut::<ArenaGuiSessionResource>();
        let table = ef_arena_gui_state::GuiTableView {
            turn_number: 1,
            active_seat: 1,
            priority_seat: 1,
            current_phase: ef_arena_gui_state::PhaseStop::Main1,
            combat_mode: ef_arena_gui_state::CombatStepMode::None,
            local_player: ef_arena_gui_state::LocalPlayerView {
                seat: 1,
                player_name: "Guest".to_owned(),
                deck_name: "Xianzhou Luofu".to_owned(),
                life: 40,
                poison: 0,
                commander_tax: 0,
                commander_damage_taken: BTreeMap::new(),
                mana_pool_summary: String::new(),
                available_mana: 0,
                land_drops_remaining: 1,
                library_count: 92,
                graveyard_count: 0,
                exile_count: 0,
                hand: Vec::new(),
                battlefield: Vec::new(),
                commanders: Vec::new(),
                graveyard_preview: Vec::new(),
                exile_preview: Vec::new(),
                turn_state: ef_arena_gui_state::SeatTurnState::ActiveWithPriority,
            },
            opponents: vec![ef_arena_gui_state::OpponentPanelView {
                seat: 0,
                player_name: "Host".to_owned(),
                deck_name: "hidden decklist".to_owned(),
                life: 40,
                poison: 0,
                commander_tax: 0,
                commander_damage_taken: BTreeMap::new(),
                hand_count: 7,
                library_count: 92,
                graveyard_count: 0,
                exile_count: 0,
                battlefield: Vec::new(),
                commanders: Vec::new(),
                turn_state: ef_arena_gui_state::SeatTurnState::Idle,
            }],
            stack: Vec::new(),
            token_clusters: Vec::new(),
            legal_attacker_ids: Vec::new(),
            legal_blocker_ids: Vec::new(),
            legal_target_ids: Vec::new(),
            auto_tap_preview_ids: Vec::new(),
            action_log_entries: Vec::new(),
            winner_seat: None,
        };
        session.gui.table = Some(table);
        session.gui.screen = ArenaScreen::LiveTabletop;
        session.ui_revision += 1;
        let mut odds = peer_app
            .world_mut()
            .resource_mut::<OddsPersonaHudResource>();
        odds.set_overlay_mode(OverlayMode::OpponentSeen);
    }
    peer_app.update();
    peer_app.update();

    let open_rail_texts = collect_all_ui_text(&mut peer_app);
    assert!(
        open_rail_texts.iter().any(|t| t == "Decklists: OPEN"),
        "expected Decklists: OPEN header in Seat 1 [Odds] rail"
    );
    assert!(
        open_rail_texts
            .iter()
            .any(|t| t.contains("Urza, Lord High Artificer")),
        "expected validated commander in Seat 1 Open [Odds] rail"
    );
    assert!(
        open_rail_texts
            .iter()
            .any(|t| t.contains("rem x1 Brainstorm")),
        "expected remaining unplayed copy breakdown in Seat 1 Open [Odds] rail"
    );
    assert_eq!(
        peer_app
            .world()
            .resource::<OddsPersonaHudResource>()
            .remaining_unplayed_copies(0, "Brainstorm"),
        Some(1)
    );

    // Admin switches back to Closed: Seat 1 must immediately purge Seat 0's secret cards.
    host.update_rule0(LobbyRulesetOverride {
        decklist_visibility: Some(DecklistVisibility::Closed),
        ..LobbyRulesetOverride::default()
    })
    .expect("rule0 re-close");
    let deadline = Instant::now() + IO_TIMEOUT;
    loop {
        peer_app.update();
        let is_closed = peer_app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .decklist_visibility
            == DecklistVisibility::Closed;
        if is_closed {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "peer did not receive Closed LobbyUpdated"
        );
        std::thread::sleep(Duration::from_millis(5));
    }

    let reclosed_texts = collect_all_ui_text(&mut peer_app);
    assert!(
        reclosed_texts
            .iter()
            .any(|t| t == "Decklists: HIDDEN (Public Zones Only)"),
        "expected HIDDEN header after re-closing"
    );
    for tok in secret_tokens {
        assert!(
            !reclosed_texts.iter().any(|t| t.contains(tok)),
            "re-closed Seat 1 [Odds] rail leaked '{tok}'"
        );
    }

    peer_app
        .world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .disconnect_dedicated_server();
    host.disconnect();
    server.shutdown();
}

#[test]
fn client_side_fail_closed_guard_strips_forged_closed_seat_decklists() {
    let secret = secret_seat0_deck();
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Guest".to_owned(),
        deck_id: "xianzhou_luofu".to_owned(),
        seed: 101_004,
    });
    app.update();

    let forged = vec![SeatDecklistView {
        seat: 0,
        player_name: "Host".to_owned(),
        deck_validated: true,
        deck_card_count: 100,
        custom_deck_name: Some("G101 Secret Brew 4417".to_owned()),
        decklist_redacted: false,
        visible_decklist: Some(secret.clone()),
    }];

    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.local_seat = 1;
        session.apply_seat_decklists(DecklistVisibility::Closed, forged.clone());
        assert!(session.seat_decklists[0].decklist_redacted);
        assert!(session.seat_decklists[0].custom_deck_name.is_none());
        assert!(session.seat_decklists[0].visible_decklist.is_none());
    }

    {
        let mut odds = app.world_mut().resource_mut::<OddsPersonaHudResource>();
        odds.sync_seat_decklists(1, DecklistVisibility::Closed, &forged);
        assert_eq!(odds.open_opponent_decklist_count(), 0);
        assert!(odds.opponent_open_decklist_rows(0).is_empty());
        assert_eq!(odds.remaining_unplayed_copies(0, "Brainstorm"), None);
        assert!(
            odds.seat_decklist_meta
                .get(&0)
                .is_some_and(|m| m.decklist_redacted && m.custom_deck_name.is_none())
        );

        let mut direct_map = BTreeMap::new();
        direct_map.insert(
            0u8,
            vec![OpenDecklistCard {
                card_name: "Brainstorm".to_owned(),
                total_copies: 1,
                category: CardCategory::Interaction,
            }],
        );
        odds.sync_open_opponent_decklists(DecklistVisibility::Closed, direct_map);
        assert_eq!(odds.open_opponent_decklist_count(), 0);
        assert_eq!(odds.remaining_unplayed_copies(0, "Brainstorm"), None);
    }

    // Confirm OpponentSeenTracker::from_open_decklist itself also rejects Closed payloads.
    let closed_tracker = OpponentSeenTracker::from_open_decklist(
        DecklistVisibilityMode::Closed,
        PlayerId(0),
        &[OpenDecklistCard {
            card_name: "Brainstorm".to_owned(),
            total_copies: 1,
            category: CardCategory::Interaction,
        }],
    );
    assert_eq!(closed_tracker.open_remaining_decklist(PlayerId(0)), None);
    assert_eq!(
        closed_tracker.remaining_unplayed_copies(PlayerId(0), "Brainstorm"),
        None
    );
}
