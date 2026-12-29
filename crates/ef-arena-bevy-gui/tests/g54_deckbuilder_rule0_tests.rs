//! End-to-end integration tests verifying the wired MTG Arena Deckbuilder screen
//! and Lobby Admin Rule-0 Editor panel across Bevy UI and live EFNT TCP.

use std::time::{Duration, Instant};

use bevy::app::App;
use bevy::ecs::query::With;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::{
    ArenaGuiLaunchConfig, ArenaGuiSessionResource, ArenaScreenMarker, build_headless_arena_app,
};
use ef_arena_deckbuilder_ui::{DeckPaneSection, DeckbuilderInput, FormatId as DbFormatId};
use ef_arena_gui_state::{ArenaScreen, ArenaUiInput, ToastSeverity};
use ef_commander_tcp_net::LiveTcpClient;

fn collect_all_ui_text(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    let mut query = world.query::<&Text>();
    query.iter(world).map(|t| t.0.clone()).collect()
}

fn step_until(app: &mut App, timeout: Duration, pred: impl Fn(&ArenaGuiSessionResource) -> bool) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        app.update();
        if pred(app.world().resource::<ArenaGuiSessionResource>()) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("timed out waiting for arena GUI state condition");
}

#[test]
fn deckbuilder_screen_navigation_editing_mtga_and_toasts() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.update();

    // Main Menu offers Deckbuilder button.
    let menu_text = collect_all_ui_text(&mut app);
    assert!(
        menu_text.iter().any(|t| t.contains("Deckbuilder")),
        "Main Menu should render Deckbuilder button"
    );

    // Open Deckbuilder and verify screen marker + toast rendering.
    {
        let mut res = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        res.process_input(ArenaUiInput::OpenDeckbuilder);
        res.push_toast_notice(
            "DB_TEST",
            "Deckbuilder toast visible".to_owned(),
            ToastSeverity::Info,
        );
    }
    app.update();

    let screen_markers: Vec<ArenaScreen> = {
        let world = app.world_mut();
        let mut q = world.query::<&ArenaScreenMarker>();
        q.iter(world).map(|m| m.0).collect()
    };
    assert_eq!(screen_markers, vec![ArenaScreen::Deckbuilder]);

    let db_text = collect_all_ui_text(&mut app);
    assert!(
        db_text.iter().any(|t| t.contains("MTG Arena Deckbuilder")),
        "expected Deckbuilder header"
    );
    assert!(
        db_text.iter().any(|t| t.contains("Mana Curve")),
        "expected Mana Curve section"
    );
    assert!(
        db_text
            .iter()
            .any(|t| t.contains("Deckbuilder toast visible")),
        "expected toast overlay on Deckbuilder screen"
    );

    // Switch format, load & import sample MTGA Commander decklist, and save.
    {
        let mut res = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        res.apply_deckbuilder_input(DeckbuilderInput::SelectFormat {
            format: DbFormatId::Commander,
        });
        let sample = res.mtga_import_buffer.clone();
        res.apply_deckbuilder_input(DeckbuilderInput::ImportMtgaText { text: sample });
        res.apply_deckbuilder_input(DeckbuilderInput::SaveCurrentDeck);
    }
    app.update();

    let (total_cards, saved_count, has_export) = {
        let res = app.world().resource::<ArenaGuiSessionResource>();
        (
            res.deckbuilder.analytics.total_cards,
            res.deckbuilder.saved_decks.decks.len(),
            !res.mtga_export_preview.trim().is_empty(),
        )
    };
    assert_eq!(total_cards, 100);
    assert!(saved_count >= 1);
    assert!(has_export);

    // Adding a second copy of Mana Crypt creates a clickable diagnostic issue.
    {
        let mut res = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        res.apply_deckbuilder_input(DeckbuilderInput::AddCard {
            section: DeckPaneSection::Mainboard,
            card_name: "Mana Crypt".to_owned(),
            quantity: 1,
        });
        assert!(!res.deckbuilder.legality.is_legal);
        let issue_id = res.deckbuilder.legality.issues[0].id;
        res.apply_deckbuilder_input(DeckbuilderInput::ClickDiagnosticIssue { issue_id });
    }
    app.update();

    // Closing Deckbuilder returns cleanly to MainMenu.
    {
        let mut res = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        res.process_input(ArenaUiInput::CloseDeckbuilder);
    }
    app.update();
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::MainMenu
    );
}

#[test]
fn lobby_rule0_admin_broadcasts_over_tcp_and_blocks_non_admin() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::HostPod {
        bind_addr: "127.0.0.1:0".to_owned(),
        seats: 4,
        bots: 0,
        player_name: "Host".to_owned(),
        deck_id: "astral-express".to_owned(),
    });
    app.update();
    {
        let mut res = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        res.process_input(ArenaUiInput::ClickHostMultiplayerPod);
    }
    step_until(&mut app, Duration::from_secs(3), |r| {
        r.gui.screen == ArenaScreen::MultiplayerLobby && r.gui.lobby.occupied_count() == 1
    });

    let server_addr = app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .room_address
        .clone();

    // Connect a second (non-admin) TCP client to observe real-time broadcasts.
    let mut guest = LiveTcpClient::connect(&server_addr).expect("guest connect");
    guest
        .send_join("Guest", "belobog-bastion")
        .expect("guest join");
    step_until(&mut app, Duration::from_secs(3), |r| {
        r.gui.lobby.occupied_count() == 2
    });

    // Non-admin attempt over TCP MUST be rejected by server.
    guest
        .send_update_lobby_ruleset(r#"{"format_id":"sandbox","starting_life":99}"#)
        .expect("send bad update");
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut saw_reject = false;
    while Instant::now() < deadline {
        if let Some(ev) = guest.poll_event()
            && matches!(
                ev,
                ef_commander_tcp_net::ClientNetEvent::CommandRejected { .. }
            )
        {
            saw_reject = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        saw_reject,
        "non-admin Rule-0 update must be rejected over TCP"
    );

    // Host opens Rule-0 panel, selects Tiny Leaders + unbans Mana Crypt + sets 60 life, applies.
    {
        let mut res = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        res.rule0_panel_open = true;
        res.set_rule0_draft_format("commander");
        res.rule0_draft
            .unbanned_cards
            .insert("Mana Crypt".to_owned());
        res.rule0_draft.starting_life = 60;
        res.apply_rule0_draft();
    }
    step_until(&mut app, Duration::from_secs(3), |r| {
        r.active_ruleset.ruleset.starting_life == 60
            && r.active_ruleset.is_explicitly_unbanned("Mana Crypt")
    });

    // Guest client receives RulesetUpdated broadcast in real time.
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut saw_broadcast = false;
    while Instant::now() < deadline {
        if let Some(ev) = guest.poll_event()
            && let ef_commander_tcp_net::ClientNetEvent::RulesetUpdated { ruleset_json } = ev
            && ruleset_json.contains("\"starting_life\":60")
        {
            saw_broadcast = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(saw_broadcast, "guest must receive RulesetUpdated broadcast");

    // Verify rendered Lobby UI displays the active Rule-0 override text and Admin Edit tag.
    app.update();
    let lobby_text = collect_all_ui_text(&mut app);
    assert!(
        lobby_text.iter().any(|t| t.contains("ADMIN EDIT")),
        "host lobby should show ADMIN EDIT"
    );
    assert!(
        lobby_text
            .iter()
            .any(|t| t.contains("Unbanned: Mana Crypt")),
        "host lobby should show active Rule-0 diff badge"
    );

    // Ensure Rule-0 panel renders READ-ONLY for non-admin seats (no Apply Ruleset button).
    {
        let mut res = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        res.gui.lobby.local_seat = 1;
        res.ui_revision = res.ui_revision.saturating_add(1);
    }
    app.update();
    let readonly_text = collect_all_ui_text(&mut app);
    assert!(
        readonly_text.iter().any(|t| t.contains("READ-ONLY")),
        "non-admin lobby should show READ-ONLY view"
    );
    assert!(
        !readonly_text.iter().any(|t| t == "Apply Ruleset"),
        "non-admin lobby must NOT show Apply Ruleset button"
    );

    // Cleanup TCP resources cleanly.
    guest.disconnect();
    let _ = app
        .world_mut()
        .query_filtered::<&ArenaScreenMarker, With<ArenaScreenMarker>>();
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .disconnect_network();
}

#[test]
fn universal_import_export_pills_warnings_and_lobby_rule0() {
    use ef_arena_bevy_gui::build_headless_arena_app_with_deck;
    use ef_arena_deckbuilder_ui::DecklistFormat;

    let moxfield_with_warning_and_banned = "\
Name: Rule Zero Moxfield Test

COMMANDER:
1 Sunday, Harmonious Choir

DECK:
??? ignored malformed line
1 Sol Ring
1 Mana Crypt
1 Swords to Plowshares
1 Counterspell
47 Plains
48 Island
";

    let mut app = build_headless_arena_app_with_deck(
        ArenaGuiLaunchConfig::default(),
        Some((moxfield_with_warning_and_banned.to_owned(), None)),
    );
    app.update();

    {
        let mut res = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        assert_eq!(
            res.deckbuilder.detected_import_format,
            Some(DecklistFormat::MoxfieldText)
        );
        assert!(
            !res.deckbuilder.import_warnings.is_empty(),
            "expected import warning for malformed line"
        );
        assert!(
            res.gui
                .toasts
                .iter()
                .any(|t| t.severity == ToastSeverity::Warning && t.code == "IMPORT_WARNING"),
            "expected Warning toast for import warning"
        );
        res.process_input(ArenaUiInput::OpenDeckbuilder);
        res.apply_deckbuilder_input(DeckbuilderInput::SetExportFormat {
            format: DecklistFormat::ArchidektText,
        });
    }
    app.update();

    let texts = collect_all_ui_text(&mut app);
    for needle in [
        "Detected: moxfield_text",
        "Moxfield",
        "Archidekt",
        "MTGA",
        "MTGO .dek",
        "EDHREC",
        "Cockatrice .cod",
        "CSV",
        "JSON",
        "Warning:",
    ] {
        assert!(
            texts.iter().any(|t| t.contains(needle)),
            "expected Deckbuilder Import/Export panel to render `{needle}`"
        );
    }

    // Use in Lobby fails while Mana Crypt is banned under default Commander rules.
    {
        let mut res = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        let deck_name = res.deckbuilder.deck_name.clone();
        let deck_id = res.active_custom_deck_slug();
        let mtga_text = res
            .deckbuilder
            .export_decklist(DecklistFormat::ArchidektText);
        res.process_input(ArenaUiInput::UseDeckInLobby {
            deck_id: deck_id.clone(),
            deck_name: deck_name.clone(),
            mtga_text: mtga_text.clone(),
        });
        assert!(
            res.gui
                .toasts
                .iter()
                .any(|t| t.code == "DECK_ILLEGAL" && t.severity == ToastSeverity::RulesViolation),
            "expected DECK_ILLEGAL toast before Rule-0 unban"
        );

        // Now apply Lobby Admin Rule-0 unban for Mana Crypt and resubmit the Archidekt deck.
        res.gui.toasts.clear();
        res.rule0_draft
            .unbanned_cards
            .insert("Mana Crypt".to_owned());
        let effective = ef_arena_bevy_gui::ruleset_bridge::apply_config_to_effective_ruleset(
            0,
            0,
            &res.rule0_draft,
        )
        .expect("apply Rule-0 unban");
        res.sync_ruleset_to_gui_and_deckbuilder(effective);
        res.process_input(ArenaUiInput::UseDeckInLobby {
            deck_id,
            deck_name,
            mtga_text,
        });
        assert!(
            res.gui.toasts.iter().any(|t| t.code == "CUSTOM_DECK_OK"),
            "expected Archidekt-exported deck with Mana Crypt to pass after Rule-0 unban"
        );
    }
}
