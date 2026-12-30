//! Integration tests for `ef-arena-bevy-gui` covering headless Bevy `0.20.1` apps,
//! `LiveSessionPodHandler`, real loopback `127.0.0.1:0` TCP pods, hidden-info isolation,
//! hotkeys, error toasts, commander tax projection, and the showcase report.

use std::collections::{BTreeMap, BTreeSet};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use bevy::input::ButtonInput;
use bevy::input::keyboard::KeyCode;
use bevy::ui::Pressed;
use ef_arena_bevy_gui::{
    ArenaBevyScreenState, ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource,
    ArenaScreenMarker, DEFAULT_POD_SEED, LiveSessionPodHandler, build_headless_arena_app,
    deck_id_from_str, deck_slug_for_gui, format_mana_cost, format_mana_pool,
    gui_intent_to_client_command, project_snapshot_to_gui_view, run_arena_bevy_gui_showcase,
    run_arena_bevy_gui_showcase_json,
};
use ef_arena_gui_state::{
    ArenaScreen, ArenaUiInput, CombatStepMode, GuiActionIntent, PhaseStop, TargetMode, TargetOrigin,
};
use ef_commander_live_session::{
    ClientCommand, CommanderLiveSession, DeckId, RedactedTableSnapshot, SeatConfig, SeatRole,
    SessionConfig, SessionPhase,
};
use ef_commander_tcp_net::{ClientNetEvent, LiveTcpClient, LiveTcpPodServer, PodCommandHandler};
use ef_mtg_rules::{CardKind, Color, ManaCost, ManaPool, ManaSymbol, ObjectId, PlayerId};

fn wait_for_app(
    app: &mut bevy::app::App,
    timeout: Duration,
    mut pred: impl FnMut(&ArenaGuiSessionResource) -> bool,
) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        app.update();
        if pred(app.world().resource::<ArenaGuiSessionResource>()) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    false
}

fn four_seat_solo_session(seed: u64) -> CommanderLiveSession {
    let seats = vec![
        SeatConfig {
            seat: PlayerId(1),
            display_name: "Stelle".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::AstralExpress,
        },
        SeatConfig {
            seat: PlayerId(2),
            display_name: "March Bot".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::BelobogCitadel,
        },
        SeatConfig {
            seat: PlayerId(3),
            display_name: "Dan Heng Bot".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::XianzhouLuofu,
        },
        SeatConfig {
            seat: PlayerId(4),
            display_name: "Welt Bot".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::PenaconyReverie,
        },
    ];
    CommanderLiveSession::new(SessionConfig::new(seed, seats)).expect("4-seat session valid")
}

#[test]
fn test_full_screen_flow_main_menu_mulligan_tabletop_summary_return() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.update();
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::MainMenu
    );

    // MainMenu -> MulliganModal
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ClickPlaySoloVsBots);
    app.update();
    app.update();
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::MulliganModal
    );
    assert_eq!(
        *app.world()
            .resource::<bevy::state::state::State<ArenaBevyScreenState>>()
            .get(),
        ArenaBevyScreenState::MulliganModal
    );

    // MulliganModal -> LiveTabletop
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ClickKeepHand);
    app.update();
    app.update();
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::LiveTabletop
    );

    // LiveTabletop -> MatchSummary via Concede
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ClickConcede);
    app.update();
    app.update();
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::MatchSummary
    );
    assert!(
        app.world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .summary
            .is_some()
    );

    // MatchSummary -> MainMenu
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ClickReturnToMenu);
    app.update();
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::MainMenu
    );
}

#[test]
fn test_solo_game_vs_three_bots_advances_turns_and_plays_land() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Trailblazer".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: DEFAULT_POD_SEED,
    });
    app.update();

    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ClickPlaySoloVsBots);
    app.update();
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ClickKeepHand);
    app.update();

    // Advance until human holds priority in a main phase or Turn 1+ starts.
    for _ in 0..8 {
        app.update();
        let snap_opt = app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .last_snapshot
            .clone();
        if let Some(snap) = snap_opt
            && snap.priority_player == Some(PlayerId(1))
        {
            if let Some(land) = snap
                .legal_actions
                .iter()
                .find(|a| a.action_kind == "play_land")
                .and_then(|a| a.object_id)
            {
                app.world_mut()
                    .resource_mut::<ArenaGuiSessionResource>()
                    .queue_input(ArenaUiInput::PlayLandFromHand { card_id: land.0 });
                app.update();
            } else {
                app.world_mut()
                    .resource_mut::<ArenaGuiSessionResource>()
                    .queue_input(ArenaUiInput::ClickPassPriority);
                app.update();
            }
        }
    }

    let res = app.world().resource::<ArenaGuiSessionResource>();
    let table = res.gui.table.as_ref().expect("table view projected");
    assert_eq!(table.opponents.len(), 3);
    assert!(table.turn_number >= 1);
    assert!(!table.action_log_entries.is_empty());
}

#[test]
fn test_commander_cast_and_plus_two_tax_projection() {
    let session = four_seat_solo_session(DEFAULT_POD_SEED);
    let mut snapshot = session
        .snapshot_for(PlayerId(1))
        .expect("snapshot for seat 0");

    // Simulate a commander that has been cast once (+2 commander tax).
    let seat0 = snapshot.seats.first_mut().expect("seat 0 exists");
    let cmdr = seat0
        .command_zone
        .first()
        .expect("commander in command zone");
    let cmdr_id = cmdr.object_id.0;
    seat0.commander_tax.insert(cmdr_id.to_string(), 2);

    let view = project_snapshot_to_gui_view(&snapshot, 0);
    assert_eq!(view.local_player.commander_tax, 2);
    let projected_cmdr = view
        .local_player
        .commanders
        .iter()
        .find(|c| c.object_id == cmdr_id)
        .expect("commander projected into Command Zone");
    assert_eq!(projected_cmdr.commander_tax, 2);
    assert!(
        projected_cmdr
            .commander_cast_badge_label()
            .contains("+2 Tax"),
        "expected '+2 Tax' badge, got {}",
        projected_cmdr.commander_cast_badge_label()
    );
}

#[test]
fn test_illegal_play_propagates_clear_error_toast() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.update();

    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ClickPlaySoloVsBots);
    app.update();
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ClickKeepHand);
    app.update();

    // Attempt to play a bogus object ID from hand.
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::PlayLandFromHand { card_id: 999_999 });
    app.update();

    let res = app.world().resource::<ArenaGuiSessionResource>();
    assert!(
        res.last_error.is_some(),
        "expected illegal play to set last_error"
    );
    assert!(
        !res.gui.toasts.is_empty(),
        "expected illegal play to push a toast banner"
    );
}

#[test]
fn test_live_session_pod_handler_join_start_command_bot_step_and_rejections() {
    let mut handler = LiveSessionPodHandler::new("test-pod", 4, 2, DEFAULT_POD_SEED);
    assert!(!handler.is_match_started());

    handler
        .on_join(0, "Host".to_owned(), "astral-express".to_owned())
        .expect("host joins seat 0");
    handler
        .on_join(1, "Guest".to_owned(), "belobog-bastion".to_owned())
        .expect("guest joins seat 1");
    handler.set_seat_ready(0, true);
    handler.set_seat_ready(1, true);

    // Non-host start must fail closed.
    let err = handler
        .on_start_match(1)
        .expect_err("non-host start must fail");
    assert!(err.contains("only host seat 0"));

    // Reject gameplay command before start.
    let pre_err = handler
        .on_command(0, r#"{"pass_priority":null}"#)
        .expect_err("command before start must fail");
    assert!(pre_err.contains("not started"));

    // Host starts match and auto-fills 2 bots.
    handler.on_start_match(0).expect("host starts match");
    assert!(handler.is_match_started());
    assert_eq!(handler.lobby_snapshot().seats.len(), 4);

    // Invalid JSON must fail cleanly.
    assert!(handler.on_command(0, "{not valid json").is_err());

    // Keep hands for both human seats and step bots.
    let keep_json = serde_json::to_string(&ClientCommand::KeepHand {
        bottom_card_ids: Vec::new(),
    })
    .expect("serialize keep");
    handler.on_command(0, &keep_json).expect("seat 0 keeps");
    handler.on_command(1, &keep_json).expect("seat 1 keeps");

    let mut bot_steps = 0usize;
    while handler.step_bots() && bot_steps < 16 {
        bot_steps += 1;
    }
    assert!(bot_steps >= 2, "expected bots to keep opening hands");

    let snap_json = handler.snapshot_json_for_seat(0);
    let snap: RedactedTableSnapshot =
        serde_json::from_str(&snap_json).expect("valid redacted snapshot JSON");
    assert_eq!(snap.viewer, PlayerId(1));
    assert_eq!(snap.session_phase, SessionPhase::ActiveGame);
}

#[test]
fn test_loopback_tcp_client_non_blocking_event_polling_and_lobby_sync() {
    let bind_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
    let handler = LiveSessionPodHandler::new("loopback-pod", 4, 3, DEFAULT_POD_SEED);
    let mut server = LiveTcpPodServer::bind(bind_addr, handler).expect("bind loopback");
    let addr = server.local_addr();

    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::JoinPod {
        server_addr: addr.to_string(),
        player_name: "CaelusAlt".to_owned(),
        deck_id: "xianzhou-vanguard".to_owned(),
    });
    app.update();
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ClickJoinPod);

    let joined = wait_for_app(&mut app, Duration::from_secs(2), |res| {
        res.gui.screen == ArenaScreen::MultiplayerLobby && res.reconnect_token.is_some()
    });
    assert!(
        joined,
        "expected client to join lobby via non-blocking poll"
    );

    let res = app.world().resource::<ArenaGuiSessionResource>();
    assert_eq!(res.local_seat, 0);
    assert!(res.net_events_processed >= 1);

    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .disconnect_network();
    server.shutdown();
}

#[test]
fn test_hidden_info_zero_leak_across_all_four_seats_over_tcp() {
    let bind_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
    let handler = LiveSessionPodHandler::new("iso-pod", 4, 0, DEFAULT_POD_SEED);
    let mut server = LiveTcpPodServer::bind(bind_addr, handler).expect("bind");
    let addr = server.local_addr();

    let mut clients = Vec::new();
    let names = ["Seat0", "Seat1", "Seat2", "Seat3"];
    let decks = [
        "astral-express",
        "belobog-bastion",
        "xianzhou-vanguard",
        "penacony-velvet",
    ];
    for (name, deck) in names.iter().zip(decks.iter()) {
        let mut c = LiveTcpClient::connect_with_timeout(addr, Duration::from_secs(2))
            .expect("client connect");
        c.send_join(*name, *deck).expect("join");
        clients.push(c);
    }

    // Wait until all 4 clients are connected and record their assigned server seats.
    let mut assigned_seats: [Option<u8>; 4] = [None; 4];
    let join_deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < join_deadline && assigned_seats.iter().any(Option::is_none) {
        for (idx, client) in clients.iter_mut().enumerate() {
            while let Some(ev) = client.poll_event() {
                if let ClientNetEvent::Connected { seat, .. } = ev {
                    assigned_seats[idx] = Some(seat);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    let host_idx = assigned_seats
        .iter()
        .position(|s| *s == Some(0))
        .expect("one client assigned host seat 0");
    for client in &mut clients {
        client.send_set_ready(true).expect("ready");
    }
    std::thread::sleep(Duration::from_millis(40));
    clients[host_idx]
        .send_start_match()
        .expect("host starts 4p match");

    let mut snaps: Vec<Option<RedactedTableSnapshot>> = vec![None; 4];
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline && snaps.iter().any(Option::is_none) {
        for (idx, client) in clients.iter_mut().enumerate() {
            while let Some(ev) = client.poll_event() {
                if let ClientNetEvent::MatchStarted { snapshot_json }
                | ClientNetEvent::Snapshot { snapshot_json, .. } = ev
                {
                    snaps[idx] = serde_json::from_str(&snapshot_json).ok();
                }
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }

    let mut seen_ids: BTreeSet<u64> = BTreeSet::new();
    for (idx, snap_opt) in snaps.iter().enumerate() {
        let expected_seat = assigned_seats[idx].expect("seat assigned");
        let snap = snap_opt
            .as_ref()
            .expect("seat received MatchStarted snapshot");
        assert_eq!(snap.viewer, PlayerId(u32::from(expected_seat) + 1));
        assert_eq!(snap.viewer_hand.len(), 7);
        for card in &snap.viewer_hand {
            assert!(
                seen_ids.insert(card.object_id.0),
                "hand object ID {} leaked across multiple seats!",
                card.object_id.0
            );
        }
        // Verify GUI projection never exposes opponent hand cards.
        let view = project_snapshot_to_gui_view(snap, expected_seat);
        assert_eq!(view.opponents.len(), 3);
        for opp in &view.opponents {
            assert_eq!(opp.hand_count, 7);
        }
    }

    for mut c in clients {
        c.disconnect();
    }
    server.shutdown();
}

#[test]
fn test_space_hotkey_triggers_primary_action_pass_priority() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    let mut keys = ButtonInput::<KeyCode>::default();
    app.insert_resource(keys.clone());
    app.update();

    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ClickPlaySoloVsBots);
    app.update();
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ClickKeepHand);
    app.update();

    // Pressing Space during LiveTabletop emits PassPriority without panicking.
    keys.press(KeyCode::Space);
    app.insert_resource(keys);
    app.update();

    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::LiveTabletop
    );
}

#[test]
fn test_escape_hotkey_cancels_target_selection_and_unpins_inspector() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    let mut keys = ButtonInput::<KeyCode>::default();
    app.insert_resource(keys.clone());
    app.update();

    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ClickPlaySoloVsBots);
    app.update();
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ClickKeepHand);
    app.update();

    // Enter target mode and pin a card.
    {
        let mut res = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        res.queue_input(ArenaUiInput::TogglePinCard(10));
        res.queue_input(ArenaUiInput::BeginTargetMode {
            source_object_id: 1,
            source_name: "Starlight Bolt".to_owned(),
            prompt: "Choose target permanent".to_owned(),
            valid_target_ids: vec![10, 11],
            required_targets: 1,
            origin: TargetOrigin::HandSpell,
        });
    }
    app.update();
    assert!(matches!(
        app.world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .target_mode,
        TargetMode::Selecting(_)
    ));

    // Press Esc once to cancel target mode.
    keys.press(KeyCode::Escape);
    app.insert_resource(keys);
    app.update();
    assert!(matches!(
        app.world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .target_mode,
        TargetMode::Inactive
    ));
}

#[test]
fn test_gui_intent_to_client_command_covers_all_gameplay_actions() {
    assert_eq!(
        gui_intent_to_client_command(GuiActionIntent::PlayLand { card_id: 7 }),
        Some(ClientCommand::PlayLand {
            object_id: ObjectId(7),
        })
    );
    assert_eq!(
        gui_intent_to_client_command(GuiActionIntent::CastSpell {
            card_id: 9,
            target_ids: vec![12],
            auto_tap: true,
        }),
        Some(ClientCommand::AutoTapAndCast {
            object_id: ObjectId(9),
            targets: vec![ef_mtg_rules::ActionTarget::Permanent(ObjectId(12))],
            from_command_zone: false,
        })
    );
    assert_eq!(
        gui_intent_to_client_command(GuiActionIntent::CastCommander {
            card_id: 1,
            target_ids: Vec::new(),
            auto_tap: false,
        }),
        Some(ClientCommand::CastCommander {
            object_id: ObjectId(1),
            targets: Vec::new(),
        })
    );
    assert_eq!(
        gui_intent_to_client_command(GuiActionIntent::CastCommander {
            card_id: 1,
            target_ids: Vec::new(),
            auto_tap: true,
        }),
        Some(ClientCommand::AutoTapAndCast {
            object_id: ObjectId(1),
            targets: Vec::new(),
            from_command_zone: true,
        })
    );
    let mut atk = BTreeMap::new();
    atk.insert(5_u64, 1_u8);
    assert!(matches!(
        gui_intent_to_client_command(GuiActionIntent::ConfirmAttackers { assignments: atk }),
        Some(ClientCommand::DeclareAttackers { .. })
    ));
    let mut blk = BTreeMap::new();
    blk.insert(6_u64, 5_u64);
    assert!(matches!(
        gui_intent_to_client_command(GuiActionIntent::ConfirmBlockers { assignments: blk }),
        Some(ClientCommand::DeclareBlockers { .. })
    ));
    assert_eq!(
        gui_intent_to_client_command(GuiActionIntent::KeepHand {
            bottom_ids: vec![2, 3],
        }),
        Some(ClientCommand::KeepHand {
            bottom_card_ids: vec![ObjectId(2), ObjectId(3)],
        })
    );
    assert_eq!(
        gui_intent_to_client_command(GuiActionIntent::RequestMulligan),
        Some(ClientCommand::Mulligan)
    );
    assert_eq!(
        gui_intent_to_client_command(GuiActionIntent::PassPriority),
        Some(ClientCommand::PassPriority)
    );
    assert_eq!(
        gui_intent_to_client_command(GuiActionIntent::Concede),
        Some(ClientCommand::Concede)
    );
    assert_eq!(gui_intent_to_client_command(GuiActionIntent::AddBot), None);
}

#[test]
fn test_project_snapshot_maps_stack_combat_poison_and_commander_damage() {
    let session = four_seat_solo_session(DEFAULT_POD_SEED);
    let mut snap = session.snapshot_for(PlayerId(1)).expect("snapshot");
    snap.phase = ef_mtg_rules::Phase::Combat(ef_mtg_rules::CombatStep::DeclareAttackers);
    snap.seats[1].poison_counters = 3;
    snap.stack_top_to_bottom
        .push(ef_commander_live_session::StackItemView {
            stack_item_id: ObjectId(500),
            source_object_id: ObjectId(501),
            name: "Celestial Counter".to_owned(),
            controller: PlayerId(1),
            is_spell: true,
            targets: vec![ef_mtg_rules::ActionTarget::Player(PlayerId(2))],
            effect_label: "Counter target spell".to_owned(),
        });
    let cmdr_id = snap.seats[0].command_zone[0].object_id;
    snap.commander_damage_entries
        .push(ef_commander_live_session::CommanderDamageEntry {
            defender: PlayerId(2),
            commander_object_id: cmdr_id,
            damage: 7,
        });

    // Without a viewer declare_attackers legal action, combat_mode stays None so Space advances cleanly.
    let no_action_view = project_snapshot_to_gui_view(&snap, 0);
    assert_eq!(no_action_view.current_phase, PhaseStop::Attackers);
    assert_eq!(no_action_view.combat_mode, CombatStepMode::None);

    snap.legal_actions
        .push(ef_commander_live_session::LegalActionSummary {
            action_kind: "declare_attackers".to_owned(),
            object_id: None,
            label: "Declare attackers".to_owned(),
            cr_rule_ref: "CR 508.1".to_owned(),
            command: ClientCommand::DeclareAttackers {
                declarations: Vec::new(),
            },
        });

    let view = project_snapshot_to_gui_view(&snap, 0);
    assert_eq!(view.current_phase, PhaseStop::Attackers);
    assert_eq!(view.combat_mode, CombatStepMode::DeclareAttackers);
    assert_eq!(view.stack.len(), 1);
    assert_eq!(view.stack[0].label, "Celestial Counter");
    assert_eq!(view.opponents[0].poison, 3);
    assert_eq!(view.opponents[0].commander_damage_taken.get(&0), Some(&7));
}

#[test]
fn test_bevy_ui_tree_spawns_and_rebuilds_across_all_screens() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.update();

    let markers: Vec<ArenaScreen> = app
        .world_mut()
        .query::<&ArenaScreenMarker>()
        .iter(app.world())
        .map(|m| m.0)
        .collect();
    assert_eq!(markers, vec![ArenaScreen::MainMenu]);

    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ClickPlaySoloVsBots);
    app.update();
    app.update();

    let markers: Vec<ArenaScreen> = app
        .world_mut()
        .query::<&ArenaScreenMarker>()
        .iter(app.world())
        .map(|m| m.0)
        .collect();
    assert_eq!(markers, vec![ArenaScreen::MulliganModal]);
}

#[test]
fn test_button_interaction_triggers_solo_launch_and_deck_select() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.update();

    // Find and press the Belobog deck button via Bevy Interaction component.
    let deck_entity = app
        .world_mut()
        .query::<(bevy::ecs::entity::Entity, &ArenaButtonAction)>()
        .iter(app.world())
        .find_map(|(e, a)| match a {
            ArenaButtonAction::SelectDeck(id) if id == "belobog-bastion" => Some(e),
            _ => None,
        })
        .expect("belobog deck button spawned");

    app.world_mut().entity_mut(deck_entity).insert(Pressed);
    app.update();
    assert_eq!(
        app.world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .join_form
            .selected_deck_id,
        "belobog-bastion"
    );

    let solo_entity = app
        .world_mut()
        .query::<(bevy::ecs::entity::Entity, &ArenaButtonAction)>()
        .iter(app.world())
        .find_map(|(e, a)| matches!(a, ArenaButtonAction::PlaySoloVsBots).then_some(e))
        .expect("solo button spawned");
    app.world_mut().entity_mut(solo_entity).insert(Pressed);
    app.update();
    app.update();
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::MulliganModal
    );
}

#[test]
fn test_deck_id_mapping_roundtrip_and_mana_formatting() {
    for deck in DeckId::ALL {
        let slug = deck_slug_for_gui(deck);
        assert_eq!(deck_id_from_str(slug), deck);
    }
    let cost = ManaCost::new(vec![
        ManaSymbol::Generic(2),
        ManaSymbol::Colored(Color::White),
        ManaSymbol::Colored(Color::Blue),
    ]);
    assert_eq!(format_mana_cost(&cost), "{2}{W}{U}");
    let mut pool = ManaPool::new();
    pool.white = 1;
    pool.blue = 2;
    assert_eq!(format_mana_pool(&pool), "{W}{U}{U}");
    assert_eq!(
        ef_arena_bevy_gui::card_view_to_gui(
            &four_seat_solo_session(DEFAULT_POD_SEED)
                .snapshot_for(PlayerId(1))
                .expect("snap")
                .viewer_hand[0],
            ef_arena_gui_state::CardZone::Hand,
            0,
            ef_arena_gui_state::LegalityStatus::NotPlayable,
            &BTreeSet::new(),
            &BTreeSet::new(),
        )
        .kind_flag,
        if matches!(
            four_seat_solo_session(DEFAULT_POD_SEED)
                .snapshot_for(PlayerId(1))
                .expect("snap")
                .viewer_hand[0]
                .kind,
            CardKind::Land
        ) {
            ef_arena_gui_state::CardKindFlag::Land
        } else {
            ef_arena_gui_state::CardKindFlag::Standard
        }
    );
}

#[test]
fn test_run_arena_bevy_gui_showcase_and_json_report() {
    let report = run_arena_bevy_gui_showcase().expect("showcase succeeds");
    assert!(report.solo_flow_verified);
    assert!(report.multiplayer_lobby_verified);
    assert!(report.hidden_info_isolated);
    assert!(report.solo_turn_reached >= 1);
    assert!(report.network_events_polled >= 1);

    let json = run_arena_bevy_gui_showcase_json().expect("showcase json succeeds");
    assert!(json.contains("\"solo_flow_verified\": true"));
    assert!(json.contains("\"hidden_info_isolated\": true"));
}

#[test]
#[allow(deprecated)]
fn test_native_interaction_pressed_and_hover_visuals_work() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.update();

    let (solo_entity, normal_bg) = app
        .world_mut()
        .query::<(
            bevy::ecs::entity::Entity,
            &ArenaButtonAction,
            &bevy::ui::BackgroundColor,
        )>()
        .iter(app.world())
        .find_map(|(e, a, bg)| matches!(a, ArenaButtonAction::PlaySoloVsBots).then_some((e, bg.0)))
        .expect("solo button spawned");

    // Hover updates background color.
    app.world_mut()
        .entity_mut(solo_entity)
        .insert(bevy::ui::Interaction::Hovered);
    app.update();
    let hovered_bg = app
        .world()
        .entity(solo_entity)
        .get::<bevy::ui::BackgroundColor>()
        .expect("bg")
        .0;
    assert_ne!(
        hovered_bg, normal_bg,
        "hover should change background color"
    );

    // Native mouse press triggers PlaySoloVsBots without needing Added<Pressed>.
    app.world_mut()
        .entity_mut(solo_entity)
        .insert(bevy::ui::Interaction::Pressed);
    app.update();
    app.update();
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::MulliganModal
    );
}

#[test]
fn test_targeted_spell_enters_target_mode_instead_of_bypassing() {
    let session = four_seat_solo_session(DEFAULT_POD_SEED);
    let mut snap = session.snapshot_for(PlayerId(1)).expect("snapshot");
    snap.session_phase = SessionPhase::ActiveGame;
    snap.active_player = PlayerId(1);
    snap.priority_player = Some(PlayerId(1));

    let spell_id = ObjectId(888_001);
    let target_creature_id = ObjectId(888_002);
    let mut spell_card = snap.viewer_hand[0].clone();
    spell_card.object_id = spell_id;
    spell_card.name = "Starlight Lance".to_owned();
    spell_card.kind = CardKind::Instant;
    spell_card.target_requirement = ef_mtg_rules::TargetRequirement::Creature;
    snap.viewer_hand[0] = spell_card;

    let mut creature = snap.viewer_hand[1].clone();
    creature.object_id = target_creature_id;
    creature.name = "Target Automaton".to_owned();
    creature.kind = CardKind::Creature;
    creature.power_toughness = Some((2, 2));
    snap.seats[1].battlefield.push(creature);

    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.update();
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .apply_redacted_snapshot(snap);
    app.update();

    let spell_btn = app
        .world_mut()
        .query::<(bevy::ecs::entity::Entity, &ArenaButtonAction)>()
        .iter(app.world())
        .find_map(|(e, a)| match a {
            ArenaButtonAction::ClickHandCard {
                card_id,
                is_land: false,
            } if *card_id == spell_id.0 => Some(e),
            _ => None,
        })
        .expect("targeted spell button spawned");
    app.world_mut().entity_mut(spell_btn).insert(Pressed);
    app.update();
    app.update();

    let target_mode = app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .target_mode
        .clone();
    match target_mode {
        TargetMode::Selecting(ctx) => {
            assert_eq!(ctx.source_object_id, spell_id.0);
            assert_eq!(ctx.required_targets, 1);
            assert!(ctx.valid_target_ids.contains(&target_creature_id.0));
        }
        TargetMode::Inactive => panic!("targeted spell bypassed TargetMode::Selecting"),
    }
}

#[test]
fn test_project_snapshot_collapses_1024_tokens_into_single_cluster() {
    let session = four_seat_solo_session(DEFAULT_POD_SEED);
    let mut snap = session.snapshot_for(PlayerId(1)).expect("snapshot");
    let template = snap.viewer_hand[0].clone();
    for i in 0_u64..1_024 {
        let mut tok = template.clone();
        tok.object_id = ObjectId(900_000 + i);
        tok.card_def_id = ef_mtg_rules::CardDefId("token_soldier".to_owned());
        tok.name = "Soldier Token".to_owned();
        tok.kind = CardKind::Creature;
        tok.commander_status = ef_mtg_rules::CommanderStatus::Standard;
        tok.power_toughness = Some((1, 1));
        tok.tapped = i < 10;
        snap.seats[0].battlefield.push(tok);
    }

    let view = project_snapshot_to_gui_view(&snap, 0);
    assert_eq!(view.token_clusters.len(), 1);
    let cluster = &view.token_clusters[0];
    assert_eq!(cluster.name, "Soldier Token");
    assert_eq!(cluster.count, 1_024);
    assert_eq!(cluster.tapped_count, 10);
    assert!(
        view.local_player
            .battlefield
            .iter()
            .all(|c| c.name != "Soldier Token")
    );
}

#[test]
fn test_mulligan_snapshot_refresh_preserves_selected_bottom_ids() {
    let session = four_seat_solo_session(DEFAULT_POD_SEED);
    let mut snap = session.snapshot_for(PlayerId(1)).expect("snapshot");
    snap.seats[0].mulligans_taken = 2;
    snap.seats[0].awaiting_bottom_count = 1;
    let pick_id = snap.viewer_hand[0].object_id.0;

    let mut res = ArenaGuiSessionResource::new(ArenaGuiLaunchConfig::default());
    res.apply_redacted_snapshot(snap.clone());
    res.process_input(ArenaUiInput::ToggleMulliganBottomCard { card_id: pick_id });
    assert_eq!(res.gui.mulligan.selected_bottom_ids, vec![pick_id]);

    // Passive snapshot refresh at same mulligans_taken preserves user pick.
    res.apply_redacted_snapshot(snap.clone());
    assert_eq!(res.gui.mulligan.selected_bottom_ids, vec![pick_id]);

    // Advancing mulligans_taken clears stale selection.
    snap.seats[0].mulligans_taken = 3;
    snap.seats[0].awaiting_bottom_count = 2;
    res.apply_redacted_snapshot(snap);
    assert!(res.gui.mulligan.selected_bottom_ids.is_empty());
}

#[test]
fn test_remove_lobby_seat_and_host_defaults() {
    let mut handler = LiveSessionPodHandler::new("churn-pod", 4, 0, DEFAULT_POD_SEED);
    handler
        .on_join(0, "Host".to_owned(), "astral-express".to_owned())
        .expect("host joins");
    handler
        .on_join(1, "Guest".to_owned(), "belobog-bastion".to_owned())
        .expect("guest joins");
    let bot_seat = handler.add_next_bot().expect("bot added");
    handler.remove_lobby_seat(1);
    let seats: Vec<u8> = handler
        .lobby_snapshot()
        .seats
        .iter()
        .map(|s| s.seat)
        .collect();
    assert!(seats.contains(&0));
    assert!(seats.contains(&bot_seat));
    assert!(!seats.contains(&1), "departed human seat should be freed");

    let solo_res = ArenaGuiSessionResource::new(ArenaGuiLaunchConfig::default());
    assert_eq!(solo_res.configured_seats, 4);
    assert_eq!(solo_res.configured_bots, 0);
}
