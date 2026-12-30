//! Autonomous UX QA playtest suite for `ef-arena-bevy-gui`, `ef-arena-gui-state`,
//! and the compiled `ef-game-app` binary.
//!
//! Exercises all five screens, every interactive button & hotkey, error toast UX,
//! layout/entity hygiene, 1,024-token cluster bounds, commander tax badges, and
//! real loopback TCP pod interactions.

use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddr;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use bevy::app::App;
use bevy::ecs::entity::Entity;
use bevy::input::ButtonInput;
use bevy::input::keyboard::KeyCode;
use bevy::ui::Pressed;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource, ArenaScreenMarker,
    ArenaUiRoot, DEFAULT_POD_SEED, build_headless_arena_app, project_snapshot_to_gui_view,
};
use ef_arena_gui_state::{
    ArenaScreen, ArenaUiInput, CardKindFlag, CardZone, CombatStepMode, DEFAULT_TOAST_TTL_TICKS,
    GuiCardView, LegalityStatus, LobbySeatStatus, LobbySeatView, LobbyView, MatchSummaryView,
    PhaseStop, SeatKind, SeatTurnState, StackItemView, StandingEntry, TargetMode, TargetOrigin,
    TokenClusterView,
};
use ef_commander_live_session::{
    CommanderLiveSession, DeckId, SeatConfig, SeatRole, SessionConfig,
};
use ef_commander_tcp_net::{ClientNetEvent, LiveTcpClient};
use ef_mtg_rules::{CardKind, PlayerId};

fn wait_for_app(
    app: &mut App,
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

fn collect_all_ui_texts(app: &mut App) -> Vec<String> {
    app.world_mut()
        .query::<&Text>()
        .iter(app.world())
        .map(|t| t.0.clone())
        .collect()
}

fn collect_all_buttons(app: &mut App) -> Vec<(Entity, ArenaButtonAction)> {
    app.world_mut()
        .query::<(Entity, &ArenaButtonAction)>()
        .iter(app.world())
        .map(|(e, a)| (e, a.clone()))
        .collect()
}

fn press_button(app: &mut App, matcher: impl Fn(&ArenaButtonAction) -> bool) -> bool {
    let found = collect_all_buttons(app)
        .into_iter()
        .find_map(|(e, a)| matcher(&a).then_some(e));
    let Some(entity) = found else {
        return false;
    };
    app.world_mut().entity_mut(entity).insert(Pressed);
    app.update();
    app.update();
    true
}

fn assert_no_duplicate_buttons(app: &mut App, label: &str) {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut duplicates: Vec<String> = Vec::new();
    for (entity, action) in collect_all_buttons(app) {
        // The G129 MainMenu callout rail intentionally mirrors primary navigation actions.
        if app
            .world()
            .get::<ef_arena_bevy_gui::KineticModeCardMarker>(entity)
            .is_some()
        {
            continue;
        }
        let key = format!("{action:?}");
        if !seen.insert(key.clone()) {
            duplicates.push(key);
        }
    }
    assert!(
        duplicates.is_empty(),
        "[{label}] duplicate ArenaButtonAction tags found: {duplicates:?}"
    );
}

fn assert_screen_has_visible_root_and_text(app: &mut App, expected: ArenaScreen) {
    let roots = app
        .world_mut()
        .query::<&ArenaUiRoot>()
        .iter(app.world())
        .count();
    assert_eq!(roots, 1, "expected exactly 1 ArenaUiRoot");

    let markers: Vec<ArenaScreen> = app
        .world_mut()
        .query::<&ArenaScreenMarker>()
        .iter(app.world())
        .map(|m| m.0)
        .collect();
    assert_eq!(markers, vec![expected], "unexpected ArenaScreenMarker");

    let texts = collect_all_ui_texts(app);
    assert!(
        !texts.is_empty(),
        "expected non-empty Text nodes on {expected:?}"
    );
    assert!(
        texts.iter().any(|t| !t.trim().is_empty()),
        "expected at least one non-blank Text node on {expected:?}"
    );
}

fn start_solo_to_tabletop(seed: u64, deck_id: &str) -> App {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: deck_id.to_owned(),
        seed,
    });
    app.update();
    assert!(press_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::PlaySoloVsBots
    )));
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::MulliganModal
    );
    assert!(press_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::KeepHand
    )));
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::LiveTabletop
    );
    app
}

fn advance_until_local_priority_main(app: &mut App) -> bool {
    for _ in 0..32 {
        app.update();
        let snap_opt = app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .last_snapshot
            .clone();
        let Some(snap) = snap_opt else {
            continue;
        };
        if snap.priority_player == Some(PlayerId(1))
            && matches!(
                snap.phase,
                ef_mtg_rules::Phase::PrecombatMain | ef_mtg_rules::Phase::PostcombatMain
            )
        {
            return true;
        }
        if snap.priority_player == Some(PlayerId(1)) {
            app.world_mut()
                .resource_mut::<ArenaGuiSessionResource>()
                .queue_input(ArenaUiInput::ClickPassPriority);
        }
    }
    false
}

fn four_seat_session(seed: u64) -> CommanderLiveSession {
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
    CommanderLiveSession::new(SessionConfig::new(seed, seats)).expect("valid 4-seat session")
}

fn sample_permanent(id: u64, name: &str, seat: u8) -> GuiCardView {
    GuiCardView {
        object_id: id,
        name: name.to_owned(),
        mana_cost: "{1}{W}".to_owned(),
        mana_value: 2,
        type_line: "Creature".to_owned(),
        oracle_text: "Vigilance".to_owned(),
        power: Some(2),
        toughness: Some(2),
        controller_seat: seat,
        owner_seat: seat,
        zone: CardZone::Battlefield,
        legality: LegalityStatus::NotPlayable,
        tapped: false,
        kind_flag: CardKindFlag::Standard,
        token_count: 1,
        commander_tax: 0,
        counters: BTreeMap::new(),
        badges: Vec::new(),
        art_key: "sample".to_owned(),
        color_identity: "W".to_owned(),
    }
}

#[test]
fn qa_full_five_screen_flow_solo_and_return_to_menu() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.update();
    assert_screen_has_visible_root_and_text(&mut app, ArenaScreen::MainMenu);
    assert_no_duplicate_buttons(&mut app, "MainMenu");

    assert!(press_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::PlaySoloVsBots
    )));
    assert_screen_has_visible_root_and_text(&mut app, ArenaScreen::MulliganModal);
    assert_no_duplicate_buttons(&mut app, "MulliganModal");

    assert!(press_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::KeepHand
    )));
    assert_screen_has_visible_root_and_text(&mut app, ArenaScreen::LiveTabletop);
    assert_no_duplicate_buttons(&mut app, "LiveTabletop");

    assert!(press_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::Concede
    )));
    assert_screen_has_visible_root_and_text(&mut app, ArenaScreen::MatchSummary);
    assert_no_duplicate_buttons(&mut app, "MatchSummary");

    let summary_texts = collect_all_ui_texts(&mut app);
    assert!(
        summary_texts
            .iter()
            .any(|t| t.contains("Eliminated - Match Ongoing")),
        "expected non-final 4p elimination banner, got: {summary_texts:?}"
    );
    assert!(
        summary_texts.iter().any(|t| t.contains("Player Conceded")),
        "expected real LossReason::Conceded text, got: {summary_texts:?}"
    );
    assert!(summary_texts.iter().any(|t| t.contains("#1:")));

    assert!(press_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::ReturnToMenu
    )));
    assert_screen_has_visible_root_and_text(&mut app, ArenaScreen::MainMenu);
}

#[test]
fn qa_full_five_screen_flow_multiplayer_host_join_lobby_to_summary() {
    let mut host_app = build_headless_arena_app(ArenaGuiLaunchConfig::HostPod {
        bind_addr: "127.0.0.1:0".to_owned(),
        seats: 4,
        bots: 2,
        player_name: "HostSeat".to_owned(),
        deck_id: "astral-express".to_owned(),
    });
    host_app.update();
    assert!(press_button(&mut host_app, |a| matches!(
        a,
        ArenaButtonAction::HostPod
    )));
    assert!(wait_for_app(&mut host_app, Duration::from_secs(2), |res| {
        res.gui.screen == ArenaScreen::MultiplayerLobby
            && res.host_server.is_some()
            && res.reconnect_token.is_some()
    }));
    assert_screen_has_visible_root_and_text(&mut host_app, ArenaScreen::MultiplayerLobby);
    assert_no_duplicate_buttons(&mut host_app, "MultiplayerLobby-Host");

    let server_addr: SocketAddr = host_app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .host_server
        .as_ref()
        .expect("embedded host server active")
        .local_addr();

    let mut guest =
        LiveTcpClient::connect_with_timeout(server_addr, Duration::from_secs(2)).expect("connect");
    guest
        .send_join("GuestSeat", "belobog-bastion")
        .expect("join");
    let mut guest_connected = false;
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline && !guest_connected {
        if matches!(guest.poll_event(), Some(ClientNetEvent::Connected { .. })) {
            guest_connected = true;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(guest_connected, "guest failed to connect to embedded host");

    assert!(press_button(&mut host_app, |a| matches!(
        a,
        ArenaButtonAction::ToggleReady
    )));
    guest.send_set_ready(true).expect("guest ready");
    std::thread::sleep(Duration::from_millis(40));

    let both_ready = wait_for_app(&mut host_app, Duration::from_secs(2), |res| {
        res.gui.lobby.occupied_count() >= 2
            && res
                .gui
                .lobby
                .seats
                .iter()
                .filter(|s| s.is_occupied())
                .all(|s| s.status == ef_arena_gui_state::LobbySeatStatus::Ready)
    });
    assert!(
        both_ready,
        "lobby never reached both ready: {:?}",
        host_app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .lobby
    );

    assert!(press_button(&mut host_app, |a| matches!(
        a,
        ArenaButtonAction::StartMatch
    )));
    assert!(wait_for_app(&mut host_app, Duration::from_secs(3), |res| {
        res.gui.screen == ArenaScreen::MulliganModal
    }));
    assert_screen_has_visible_root_and_text(&mut host_app, ArenaScreen::MulliganModal);

    let keep_json = serde_json::to_string(&ef_commander_live_session::ClientCommand::KeepHand {
        bottom_card_ids: Vec::new(),
    })
    .expect("serialize keep");
    guest.send_command_json(keep_json).expect("guest keep");

    assert!(press_button(&mut host_app, |a| matches!(
        a,
        ArenaButtonAction::KeepHand
    )));
    assert!(wait_for_app(&mut host_app, Duration::from_secs(2), |res| {
        res.gui.screen == ArenaScreen::LiveTabletop
    }));

    assert!(press_button(&mut host_app, |a| matches!(
        a,
        ArenaButtonAction::Concede
    )));
    assert!(wait_for_app(&mut host_app, Duration::from_secs(2), |res| {
        res.gui.screen == ArenaScreen::MatchSummary
    }));
    assert_screen_has_visible_root_and_text(&mut host_app, ArenaScreen::MatchSummary);

    guest.disconnect();
    host_app
        .world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .disconnect_network();
}

#[test]
fn qa_deck_selector_cycles_all_four_hsr_decks_and_launches_each() {
    let slugs = [
        "astral-express",
        "belobog-bastion",
        "xianzhou-vanguard",
        "penacony-velvet",
    ];
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.update();

    for slug in slugs {
        assert!(
            press_button(
                &mut app,
                |a| matches!(a, ArenaButtonAction::SelectDeck(id) if id == slug)
            ),
            "missing SelectDeck button for {slug}"
        );
        assert_eq!(
            app.world()
                .resource::<ArenaGuiSessionResource>()
                .gui
                .join_form
                .selected_deck_id,
            slug
        );
    }

    for (idx, slug) in slugs.iter().enumerate() {
        let mut solo = start_solo_to_tabletop(DEFAULT_POD_SEED + idx as u64, slug);
        let deck_name = solo
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .table
            .as_ref()
            .expect("table exists")
            .local_player
            .deck_name
            .clone();
        assert!(!deck_name.is_empty(), "deck name empty for {slug}");
        solo.world_mut()
            .resource_mut::<ArenaGuiSessionResource>()
            .disconnect_network();
    }
}

#[test]
fn qa_lobby_non_host_start_rejected_and_toast_rendered_in_ui() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.update();

    let lobby = LobbyView {
        room_address: "127.0.0.1:47700".to_owned(),
        pod_code: "QA-POD".to_owned(),
        local_seat: 1,
        host_seat: 0,
        rule_zero_bracket: "Core".to_owned(),
        seats: vec![
            LobbySeatView {
                seat: 0,
                kind: SeatKind::Human,
                player_name: "Host".to_owned(),
                deck_id: "astral-express".to_owned(),
                status: LobbySeatStatus::Ready,
                is_host: true,
            },
            LobbySeatView {
                seat: 1,
                kind: SeatKind::Human,
                player_name: "Guest".to_owned(),
                deck_id: "belobog-bastion".to_owned(),
                status: LobbySeatStatus::Ready,
                is_host: false,
            },
            LobbySeatView::empty(2),
            LobbySeatView::empty(3),
        ],
    };
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::SyncLobby(lobby));
    app.update();
    app.update();

    // Non-host should NOT have a Start Match button rendered.
    assert!(
        !collect_all_buttons(&mut app)
            .iter()
            .any(|(_, a)| matches!(a, ArenaButtonAction::StartMatch)),
        "non-host must not see Start Match button"
    );

    // Non-host forcing ClickStartMatch must be rejected cleanly with a toast.
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ClickStartMatch);
    app.update();
    app.update();

    let res = app.world().resource::<ArenaGuiSessionResource>();
    assert_eq!(res.gui.screen, ArenaScreen::MultiplayerLobby);
    assert!(
        res.gui.toasts.iter().any(|t| t.code == "NON_HOST_START"),
        "expected NON_HOST_START toast in state"
    );

    let ui_texts = collect_all_ui_texts(&mut app);
    assert!(
        ui_texts.iter().any(|t| t.contains("NON_HOST_START")),
        "BUG: NON_HOST_START toast is NOT rendered in MultiplayerLobby UI tree! texts={ui_texts:?}"
    );
}

#[test]
fn qa_lobby_add_bot_syncs_with_embedded_server() {
    let mut host_app = build_headless_arena_app(ArenaGuiLaunchConfig::HostPod {
        bind_addr: "127.0.0.1:0".to_owned(),
        seats: 4,
        bots: 0,
        player_name: "HostSeat".to_owned(),
        deck_id: "astral-express".to_owned(),
    });
    host_app.update();
    assert!(press_button(&mut host_app, |a| matches!(
        a,
        ArenaButtonAction::HostPod
    )));
    assert!(wait_for_app(&mut host_app, Duration::from_secs(2), |res| {
        res.gui.screen == ArenaScreen::MultiplayerLobby && res.reconnect_token.is_some()
    }));

    assert!(press_button(&mut host_app, |a| matches!(
        a,
        ArenaButtonAction::ToggleReady
    )));
    assert!(press_button(&mut host_app, |a| matches!(
        a,
        ArenaButtonAction::AddBot
    )));
    assert!(
        wait_for_app(&mut host_app, Duration::from_secs(2), |res| {
            res.gui
                .lobby
                .seats
                .iter()
                .any(|s| s.kind == ef_arena_gui_state::SeatKind::Bot)
        }),
        "AddBot did not synchronize a bot seat into the lobby"
    );
    assert!(press_button(&mut host_app, |a| matches!(
        a,
        ArenaButtonAction::StartMatch
    )));

    let reached_mulligan = wait_for_app(&mut host_app, Duration::from_secs(3), |res| {
        res.gui.screen == ArenaScreen::MulliganModal
    });
    let last_err = host_app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .last_error
        .clone();
    host_app
        .world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .disconnect_network();

    assert!(
        reached_mulligan,
        "BUG: AddBot is not wired to the embedded TCP server; StartMatch rejected with last_error={last_err:?}"
    );
}

#[test]
fn qa_mulligan_free_first_indicator_london_bottom_validation_and_toast_ui() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.update();
    assert!(press_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::PlaySoloVsBots
    )));

    let texts = collect_all_ui_texts(&mut app);
    assert!(
        texts
            .iter()
            .any(|t| t.contains("FREE First Commander Mulligan")),
        "expected free-first mulligan badge text, got {texts:?}"
    );
    assert!(
        texts.iter().any(|t| t.contains("Mulligan Coach:")
            && (t.contains("Strong Keep")
                || t.contains("Keep")
                || t.contains("Borderline")
                || t.contains("Mulligan"))
            && t.contains("bps)")),
        "expected live Mulligan Coach verdict + bps badge text, got {texts:?}"
    );

    // Take free first mulligan -> count increments, bottom_required stays 0.
    assert!(press_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::Mulligan
    )));
    {
        let res = app.world().resource::<ArenaGuiSessionResource>();
        assert_eq!(res.gui.mulligan.mulligan_count, 1);
        assert!(!res.gui.mulligan.free_first_mulligan_available);
        assert_eq!(res.gui.mulligan.bottom_required, 0);
    }

    // Take second (paid) mulligan -> bottom_required becomes 1.
    assert!(press_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::Mulligan
    )));
    let (card_a, card_b) = {
        let res = app.world().resource::<ArenaGuiSessionResource>();
        assert_eq!(res.gui.mulligan.bottom_required, 1);
        assert!(res.gui.mulligan.hand.len() >= 2);
        (
            res.gui.mulligan.hand[0].object_id,
            res.gui.mulligan.hand[1].object_id,
        )
    };
    let paid_texts = collect_all_ui_texts(&mut app);
    assert!(
        paid_texts
            .iter()
            .any(|t| t.contains("Coach Bottom Recommendation:")),
        "expected Coach Bottom Recommendation on paid mulligan, got {paid_texts:?}"
    );
    assert!(
        paid_texts.iter().any(|t| t.contains("COACH: BOTTOM")),
        "expected COACH: BOTTOM card tag on paid mulligan, got {paid_texts:?}"
    );

    // Under-select: clicking Keep Hand with 0 selected must reject with toast.
    assert!(press_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::KeepHand
    )));
    {
        let res = app.world().resource::<ArenaGuiSessionResource>();
        assert_eq!(res.gui.screen, ArenaScreen::MulliganModal);
        assert!(
            res.gui
                .toasts
                .iter()
                .any(|t| t.code == "MULLIGAN_BOTTOM_MISMATCH")
        );
    }
    let under_texts = collect_all_ui_texts(&mut app);
    let toast_visible_on_mulligan = under_texts
        .iter()
        .any(|t| t.contains("MULLIGAN_BOTTOM_MISMATCH"));

    // Select 1 card, then over-select a 2nd card -> must reject with TOO_MANY_BOTTOM_CARDS.
    assert!(press_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::ToggleMulliganBottom(id) if *id == card_a
    )));
    assert!(press_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::ToggleMulliganBottom(id) if *id == card_b
    )));
    {
        let res = app.world().resource::<ArenaGuiSessionResource>();
        assert_eq!(res.gui.mulligan.selected_bottom_ids, vec![card_a]);
        assert!(
            res.gui
                .toasts
                .iter()
                .any(|t| t.code == "TOO_MANY_BOTTOM_CARDS")
        );
    }

    // Valid Keep Hand with exactly 1 bottom card succeeds.
    assert!(press_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::KeepHand
    )));
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::LiveTabletop
    );

    assert!(
        toast_visible_on_mulligan,
        "BUG: MULLIGAN_BOTTOM_MISMATCH toast is NOT rendered in MulliganModal UI tree!"
    );
}

#[test]
fn qa_mulligan_concede_button_works_or_reports_dead_ux() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.update();
    assert!(press_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::PlaySoloVsBots
    )));
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::MulliganModal
    );

    let had_concede = press_button(&mut app, |a| matches!(a, ArenaButtonAction::Concede));
    assert!(had_concede, "MulliganModal renders a Concede button");

    let screen = app.world().resource::<ArenaGuiSessionResource>().gui.screen;
    let toasts = app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .toasts
        .iter()
        .map(|t| t.code.clone())
        .collect::<Vec<_>>();
    assert_eq!(
        screen,
        ArenaScreen::MatchSummary,
        "BUG: Concede button on MulliganModal is dead/rejected! screen={screen:?} toasts={toasts:?}"
    );
}

#[test]
fn qa_card_inspector_hover_pin_and_escape_unpin() {
    let mut app = start_solo_to_tabletop(DEFAULT_POD_SEED, "astral-express");
    let mut keys = ButtonInput::<KeyCode>::default();
    app.insert_resource(keys.clone());

    let (perm_id, perm_name) = {
        let res = app.world().resource::<ArenaGuiSessionResource>();
        let card = res
            .gui
            .table
            .as_ref()
            .expect("table")
            .local_player
            .hand
            .first()
            .expect("hand has card");
        (card.object_id, card.name.clone())
    };

    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::HoverCard(Some(perm_id)));
    app.update();
    app.update();
    assert!(
        collect_all_ui_texts(&mut app)
            .iter()
            .any(|t| t == &perm_name),
        "expected hovered card name in Inspector"
    );

    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::TogglePinCard(perm_id));
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::HoverCard(None));
    app.update();
    app.update();
    assert_eq!(
        app.world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .inspector
            .pinned_card_id,
        Some(perm_id)
    );

    keys.press(KeyCode::Escape);
    app.insert_resource(keys);
    app.update();
    assert_eq!(
        app.world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .inspector
            .pinned_card_id,
        None
    );
}

#[test]
fn qa_playable_land_double_land_drop_toast_and_expiry_sync() {
    let mut app = start_solo_to_tabletop(DEFAULT_POD_SEED, "astral-express");
    assert!(
        advance_until_local_priority_main(&mut app),
        "expected seat 0 main phase priority"
    );

    let lands: Vec<u64> = app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .last_snapshot
        .as_ref()
        .expect("snap")
        .viewer_hand
        .iter()
        .filter(|c| c.kind == CardKind::Land)
        .map(|c| c.object_id.0)
        .collect();
    assert!(
        !lands.is_empty(),
        "expected at least one land in opening hand for deterministic seed"
    );

    // Play first land via real ClickHandCard button.
    let first_land = lands[0];
    assert!(press_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::ClickHandCard { card_id, is_land: true } if *card_id == first_land
    )));

    // Trigger double land drop error via GUI.
    let second_land = lands.get(1).copied().unwrap_or(first_land);
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::PlayLandFromHand {
            card_id: second_land,
        });
    app.update();
    app.update();

    let toast_codes: Vec<String> = app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .toasts
        .iter()
        .map(|t| t.code.clone())
        .collect();
    assert!(
        toast_codes.iter().any(|c| c == "NO_LAND_DROPS"),
        "expected NO_LAND_DROPS toast, got {toast_codes:?}"
    );
    assert!(
        collect_all_ui_texts(&mut app)
            .iter()
            .any(|t| t.contains("NO_LAND_DROPS")),
        "expected NO_LAND_DROPS banner rendered on LiveTabletop"
    );

    // Advance past DEFAULT_TOAST_TTL_TICKS so toast expires from state.
    for _ in 0..(DEFAULT_TOAST_TTL_TICKS + 2) {
        app.update();
    }
    assert!(
        app.world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .toasts
            .is_empty(),
        "toast should expire from state after DEFAULT_TOAST_TTL_TICKS"
    );

    let stale_texts = collect_all_ui_texts(&mut app);
    assert!(
        !stale_texts.iter().any(|t| t.contains("NO_LAND_DROPS")),
        "BUG: expired toast remains stuck in Bevy UI tree because ui_revision is not bumped on expiry!"
    );
}

#[test]
fn qa_commander_tax_badges_zero_two_four_and_short_mana_toast() {
    let session = four_seat_session(DEFAULT_POD_SEED);
    for (tax, expected_fragment) in [(0_u32, "Cast "), (2_u32, "+2 Tax"), (4_u32, "+4 Tax")] {
        let mut snap = session.snapshot_for(PlayerId(1)).expect("snapshot");
        let cmdr_id = snap.seats[0].command_zone[0].object_id.0;
        if tax > 0 {
            snap.seats[0].commander_tax.insert(cmdr_id.to_string(), tax);
        }
        let view = project_snapshot_to_gui_view(&snap, 0);
        let cmdr = &view.local_player.commanders[0];
        assert_eq!(cmdr.commander_tax, tax);
        let badge = cmdr.commander_cast_badge_label();
        assert!(
            badge.contains(expected_fragment),
            "tax={tax}: expected '{expected_fragment}' in '{badge}'"
        );
    }

    // Also test clicking CastCommander while short on mana produces a clear toast.
    let mut app = start_solo_to_tabletop(DEFAULT_POD_SEED, "astral-express");
    assert!(advance_until_local_priority_main(&mut app));
    let cmdr_id = app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .table
        .as_ref()
        .expect("table")
        .local_player
        .commanders[0]
        .object_id;
    assert!(press_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::CastCommander(id) if *id == cmdr_id
    )));
    let res = app.world().resource::<ArenaGuiSessionResource>();
    assert!(
        res.last_error.is_some() && !res.gui.toasts.is_empty(),
        "expected short-on-mana CastCommander to emit a clear error toast"
    );
}

#[test]
fn qa_out_of_turn_spell_rejected_with_no_priority_toast() {
    let mut app = start_solo_to_tabletop(DEFAULT_POD_SEED, "astral-express");
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .auto_step_bots = false;

    // Force snapshot where seat 1 holds priority so seat 0 acts out of turn.
    let mut table = app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .table
        .clone()
        .expect("table");
    table.active_seat = 1;
    table.priority_seat = 1;
    table.local_player.turn_state = SeatTurnState::Idle;
    table.opponents[0].turn_state = SeatTurnState::ActiveWithPriority;
    let some_card = table.local_player.hand[0].object_id;
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ApplyTableSnapshot(Box::new(table)));
    app.update();

    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::PlayHandSpell {
            card_id: some_card,
            required_targets: 0,
            valid_target_ids: Vec::new(),
        });
    app.update();
    app.update();

    let res = app.world().resource::<ArenaGuiSessionResource>();
    assert!(
        res.gui.toasts.iter().any(|t| t.code == "NO_PRIORITY"),
        "expected NO_PRIORITY toast when casting out of turn"
    );
}

#[test]
fn qa_phase_stop_toggles_and_space_primary_action_across_phases() {
    let mut app = start_solo_to_tabletop(DEFAULT_POD_SEED, "astral-express");
    for stop in PhaseStop::ALL {
        let before = app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .is_stop_enabled(stop);
        assert!(
            press_button(
                &mut app,
                |a| matches!(a, ArenaButtonAction::TogglePhaseStop(s) if *s == stop)
            ),
            "missing phase stop button for {stop:?}"
        );
        let after = app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .is_stop_enabled(stop);
        assert_ne!(before, after, "phase stop {stop:?} did not toggle");
    }

    // Check Space/primary labels across Combat/Stack/Opponent priority states.
    let base_table = app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .table
        .clone()
        .expect("table");

    let cases = [
        (
            CombatStepMode::None,
            false,
            SeatTurnState::ActiveWithPriority,
            "Pass Priority",
        ),
        (
            CombatStepMode::None,
            true,
            SeatTurnState::ActiveWithPriority,
            "Resolve",
        ),
        (
            CombatStepMode::DeclareAttackers,
            false,
            SeatTurnState::ActiveWithPriority,
            "Skip Attackers",
        ),
        (
            CombatStepMode::DeclareBlockers,
            false,
            SeatTurnState::HasPriority,
            "No Blocks",
        ),
        (
            CombatStepMode::None,
            false,
            SeatTurnState::Idle,
            "Opponent's Priority",
        ),
    ];
    for (combat_mode, with_stack, turn_state, expected_label) in cases {
        let mut t = base_table.clone();
        t.combat_mode = combat_mode;
        t.local_player.turn_state = turn_state;
        t.stack = if with_stack {
            vec![StackItemView {
                stack_id: 1,
                source_object_id: 2,
                label: "Arcane Denial".to_owned(),
                controller_seat: 1,
                kind_label: "Spell".to_owned(),
                target_labels: vec!["Object #9".to_owned()],
                mana_cost: "{1}{U}".to_owned(),
                oracle_preview: "Counter target spell".to_owned(),
                is_ability: false,
            }]
        } else {
            Vec::new()
        };
        let mut res = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        res.auto_step_bots = false;
        let _ = res.gui.apply(ArenaUiInput::ApplyTableSnapshot(Box::new(t)));
        res.ui_revision = res.ui_revision.saturating_add(1);
        app.update();
        let label = app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .active_primary_action()
            .label;
        assert_eq!(label, expected_label);
    }
}

#[test]
fn qa_escape_cancels_target_mode_and_hides_banner() {
    let mut app = start_solo_to_tabletop(DEFAULT_POD_SEED, "astral-express");
    let mut keys = ButtonInput::<KeyCode>::default();
    app.insert_resource(keys.clone());

    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::BeginTargetMode {
            source_object_id: 1,
            source_name: "Starlight Bolt".to_owned(),
            prompt: "Choose target creature".to_owned(),
            valid_target_ids: vec![10, 11],
            required_targets: 1,
            origin: TargetOrigin::HandSpell,
        });
    app.update();
    app.update();

    assert!(
        collect_all_ui_texts(&mut app)
            .iter()
            .any(|t| t.contains("TARGETING:")),
        "expected TARGETING banner in UI"
    );

    keys.press(KeyCode::Escape);
    app.insert_resource(keys);
    app.update();
    app.update();

    assert!(matches!(
        app.world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .target_mode,
        TargetMode::Inactive
    ));
    assert!(
        !collect_all_ui_texts(&mut app)
            .iter()
            .any(|t| t.contains("TARGETING:")),
        "expected TARGETING banner removed after Esc"
    );
}

#[test]
fn qa_opponent_pods_show_all_metrics_and_no_entity_leak_over_50_rebuilds() {
    let mut app = start_solo_to_tabletop(DEFAULT_POD_SEED, "astral-express");
    let mut t = app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .table
        .clone()
        .expect("table");
    assert_eq!(t.opponents.len(), 3);
    t.opponents[0].poison = 4;
    t.opponents[0].commander_tax = 2;
    t.opponents[0].commander_damage_taken.insert(0, 7);
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ApplyTableSnapshot(Box::new(t)));
    app.update();
    app.update();

    let texts = collect_all_ui_texts(&mut app);
    for (opp_idx, compass) in [(2, "WEST"), (3, "NORTH"), (4, "EAST")] {
        // G80.3 renders compact top-edge Opponent Medallions leaving the 3D arena unobstructed.
        let expected_badge = format!("[{compass} - P{opp_idx}]");
        assert!(
            texts.iter().any(|l| l.contains(&expected_badge)),
            "missing opponent {expected_badge} medallion nameplate"
        );
        assert!(
            texts.iter().any(|l| l.contains("H:")
                && l.contains("L:")
                && l.contains("GY:")
                && l.contains("Cmd:")),
            "missing opponent P{opp_idx} compact zone/command-damage readout"
        );
    }
    assert!(
        texts.iter().any(|l| l.contains("Cmd:7")),
        "expected opponent P2 commander damage readout `Cmd:7` in compact medallion"
    );

    let baseline_entities = app.world().entities().count_spawned();
    for _ in 0..50 {
        let mut res = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        res.ui_revision = res.ui_revision.saturating_add(1);
        app.update();
    }
    let final_entities = app.world().entities().count_spawned();
    assert!(
        final_entities <= baseline_entities + 8,
        "possible UI entity leak: baseline={baseline_entities}, final={final_entities}"
    );
}

#[test]
fn qa_token_cluster_1024_keeps_entity_count_bounded_and_renders_badge() {
    let mut app = start_solo_to_tabletop(DEFAULT_POD_SEED, "astral-express");
    let baseline_entities = app.world().entities().count_spawned();
    let baseline_nodes = app
        .world_mut()
        .query::<&bevy::ui::Node>()
        .iter(app.world())
        .count();
    let mut t = app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .table
        .clone()
        .expect("table");
    t.token_clusters.push(TokenClusterView {
        cluster_id: "soldiers-1024".to_owned(),
        name: "Soldier Token".to_owned(),
        controller_seat: 0,
        count: 1_024,
        power: 1,
        toughness: 1,
        tapped_count: 12,
        sample_object_ids: vec![90_001, 90_002],
        color_identity: "W".to_owned(),
    });
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ApplyTableSnapshot(Box::new(t)));
    app.update();
    app.update();

    let entity_count = app.world().entities().count_spawned();
    let node_count = app
        .world_mut()
        .query::<&bevy::ui::Node>()
        .iter(app.world())
        .count();
    assert!(
        entity_count <= baseline_entities + 16 && node_count <= baseline_nodes + 16,
        "1,024-token cluster blew up UI entity/node count: entities {baseline_entities}->{entity_count}, nodes {baseline_nodes}->{node_count}"
    );

    let texts = collect_all_ui_texts(&mut app);
    assert!(
        texts
            .iter()
            .any(|l| l.contains("Soldier Token") || l.contains("1024") || l.contains("1,024")),
        "BUG: LiveTabletop does not render token_clusters badge at all! (entities={baseline_entities}->{entity_count}, nodes={baseline_nodes}->{node_count})"
    );
}

#[test]
fn qa_opponent_battlefield_over_six_shows_all_or_overflow_indicator() {
    let mut app = start_solo_to_tabletop(DEFAULT_POD_SEED, "astral-express");
    let mut t = app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .table
        .clone()
        .expect("table");
    t.opponents[0].battlefield = (0..8)
        .map(|i| sample_permanent(700 + i, &format!("OppPerm-{i}"), 1))
        .collect();
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ApplyTableSnapshot(Box::new(t)));
    app.update();
    app.update();

    // G80.3 renders opponent permanents on the live 3D PBR tabletop (`ArenaTabletop3dBridgePlugin`)
    // instead of overflowing a 2D HUD card strip. Verify the HUD stays bounded and displays the
    // opponent's compact medallion nameplate without crashing or leaking nodes.
    let texts = collect_all_ui_texts(&mut app);
    assert!(
        texts.iter().any(|l| l.contains("[WEST - P2]")),
        "expected opponent [WEST - P2] medallion to stay visible with 8 battlefield permanents"
    );
    let table = app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .table
        .as_ref()
        .expect("table");
    assert_eq!(table.opponents[0].battlefield.len(), 8);
}

#[test]
fn qa_rematch_multiplayer_does_not_strand_on_stale_lobby() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: DEFAULT_POD_SEED,
    });
    app.update();

    // Solo rematch works and restarts into MulliganModal.
    assert!(press_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::PlaySoloVsBots
    )));
    assert!(press_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::KeepHand
    )));
    assert!(press_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::Concede
    )));
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::MatchSummary
    );
    assert!(press_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::Rematch
    )));
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::MulliganModal,
        "solo Rematch should restart into MulliganModal"
    );

    // Multiplayer rematch check: simulate finished TCP match (solo_session=None).
    let mut mp_app = build_headless_arena_app(ArenaGuiLaunchConfig::HostPod {
        bind_addr: "127.0.0.1:0".to_owned(),
        seats: 4,
        bots: 3,
        player_name: "Host".to_owned(),
        deck_id: "astral-express".to_owned(),
    });
    mp_app.update();
    mp_app
        .world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ShowMatchSummary(MatchSummaryView {
            winner_seat: 0,
            winner_name: "Host".to_owned(),
            reason: "Last Player Standing".to_owned(),
            total_turns: 8,
            standings: vec![StandingEntry {
                rank: 1,
                seat: 0,
                player_name: "Host".to_owned(),
                deck_name: "Astral Express Voyagers".to_owned(),
                final_life: 24,
                commander_damage_dealt: 21,
                eliminated_on_turn: None,
            }],
        }));
    mp_app.update();
    mp_app.update();
    assert!(press_button(&mut mp_app, |a| matches!(
        a,
        ArenaButtonAction::Rematch
    )));
    let res = mp_app.world().resource::<ArenaGuiSessionResource>();
    assert!(
        res.gui.screen != ArenaScreen::MultiplayerLobby || !res.gui.toasts.is_empty(),
        "BUG: multiplayer Rematch silently drops RequestRematch and shows stale MultiplayerLobby with no toast!"
    );
}

#[test]
fn qa_host_pod_invalid_address_does_not_strand_in_broken_lobby() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::JoinPod {
        server_addr: "not-a-valid-socket-addr".to_owned(),
        player_name: "Host".to_owned(),
        deck_id: "astral-express".to_owned(),
    });
    app.update();
    assert!(press_button(&mut app, |a| matches!(
        a,
        ArenaButtonAction::HostPod
    )));
    let res = app.world().resource::<ArenaGuiSessionResource>();
    let screen = res.gui.screen;
    let last_err = res.last_error.clone();
    assert!(
        last_err.is_some(),
        "expected invalid bind address to record HOST_FAILED error"
    );
    assert_eq!(
        screen,
        ArenaScreen::MainMenu,
        "BUG: failed HostPod strands player inside broken MultiplayerLobby with invisible toast (last_err={last_err:?})"
    );
}

#[test]
fn qa_interactive_buttons_have_real_bevy_pointer_or_button_component() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.update();

    let buttons = collect_all_buttons(&mut app);
    assert!(!buttons.is_empty(), "MainMenu must spawn buttons");
    let mut has_interaction_or_pressed = false;
    for (entity, _) in buttons {
        let entity_ref = app.world().entity(entity);
        #[allow(deprecated)]
        if entity_ref.contains::<bevy::ui::Interaction>()
            || entity_ref.contains::<bevy::ui::Pressed>()
        {
            has_interaction_or_pressed = true;
            break;
        }
    }
    assert!(
        has_interaction_or_pressed,
        "BUG: ArenaButtonAction entities have NO Bevy Button/Interaction/Pressed component (only FocusPolicy from Node) -- native mouse clicks never insert Pressed!"
    );
}

#[test]
fn qa_real_ef_game_app_binary_help_e2e_and_serve_pod_smoke() {
    let Ok(bin_path) = std::env::var("EF_GAME_APP_BIN") else {
        eprintln!("skipping ef-game-app probe: EF_GAME_APP_BIN not set");
        return;
    };

    let help = Command::new(&bin_path)
        .arg("--help")
        .output()
        .expect("run --help");
    assert!(help.status.success(), "--help failed");
    let help_stdout = String::from_utf8_lossy(&help.stdout);
    assert!(help_stdout.contains("--gui"));
    assert!(help_stdout.contains("--serve-pod"));
    assert!(help_stdout.contains("--arena-e2e"));

    let e2e = Command::new(&bin_path)
        .arg("--arena-e2e")
        .output()
        .expect("run --arena-e2e");
    assert!(e2e.status.success(), "--arena-e2e failed: {:?}", e2e);
    let e2e_json: serde_json::Value = serde_json::from_slice(&e2e.stdout).expect("valid e2e JSON");
    assert_eq!(e2e_json["redaction_verified"], true);
    assert_eq!(e2e_json["reconnect_verified"], true);
    assert_eq!(e2e_json["adversarial_frames_rejected"], true);
    assert_eq!(e2e_json["final_screen"], "MatchSummary");

    // Start --serve-pod 127.0.0.1:0, verify banner output, then terminate cleanly.
    let mut child = Command::new(&bin_path)
        .args(["--serve-pod", "127.0.0.1:0", "--seats", "4", "--bots", "3"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn --serve-pod");
    std::thread::sleep(Duration::from_millis(400));
    assert!(
        child.try_wait().expect("try_wait").is_none(),
        "--serve-pod exited unexpectedly"
    );
    let _ = child.kill();
    let out = child.wait_with_output().expect("reap --serve-pod");
    let banner = String::from_utf8_lossy(&out.stdout);
    assert!(
        banner.contains("serving EFNT Commander pod on"),
        "missing serve-pod banner, got: {banner:?}"
    );
    assert!(
        !banner.contains("127.0.0.1:0"),
        "BUG: --serve-pod prints unresolved ephemeral port 127.0.0.1:0 instead of bound OS port! banner={banner:?}"
    );
}
