//! Headless Bevy `0.20.1` showcase exercising Solo, Host/Join Lobby, Mulligan, and Live Gameplay.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use ef_arena_gui_state::{ArenaScreen, ArenaUiInput};
use ef_commander_live_session::{RedactedTableSnapshot, fnv1a_64};
use ef_commander_tcp_net::{LiveTcpClient, LiveTcpPodServer};
use serde::{Deserialize, Serialize};

use crate::adapter::{DEFAULT_POD_SEED, LiveSessionPodHandler, deck_slug_for_gui};
use crate::error::ArenaGuiError;
use crate::plugin::{ArenaGuiLaunchConfig, ArenaGuiSessionResource, build_headless_arena_app};

/// Structured summary emitted by [`run_arena_bevy_gui_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArenaBevyGuiShowcaseReport {
    /// True iff solo flow reached MainMenu -> MulliganModal -> LiveTabletop cleanly.
    pub solo_flow_verified: bool,
    /// True iff a real loopback Host + Join lobby completed and started a match.
    pub multiplayer_lobby_verified: bool,
    /// True iff zero opponent hand identities leaked across per-seat snapshots.
    pub hidden_info_isolated: bool,
    /// Turn number reached during the solo gameplay showcase.
    pub solo_turn_reached: u32,
    /// Number of network events polled without blocking during the showcase.
    pub network_events_polled: u64,
    /// Total Bevy ECS `Update` ticks executed.
    pub total_ticks: u64,
    /// Deterministic FNV-1a 64-bit digest over showcase invariant metrics.
    pub outcome_digest: u64,
}

fn tick_until(
    app: &mut bevy::app::App,
    timeout: Duration,
    mut pred: impl FnMut(&ArenaGuiSessionResource) -> bool,
) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        app.update();
        let res = app.world().resource::<ArenaGuiSessionResource>();
        if pred(res) {
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Runs a headless Bevy `0.20.1` showcase through Solo, Host/Join Lobby, Mulligan, and Live Play.
pub fn run_arena_bevy_gui_showcase() -> Result<ArenaBevyGuiShowcaseReport, ArenaGuiError> {
    // 1. Solo vs 3 Bots flow inside headless Bevy App.
    let mut solo_app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: deck_slug_for_gui(ef_commander_live_session::DeckId::AstralExpress).to_owned(),
        seed: DEFAULT_POD_SEED,
    });
    solo_app.update();
    assert_eq!(
        solo_app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .gui
            .screen,
        ArenaScreen::MainMenu
    );

    solo_app
        .world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ClickPlaySoloVsBots);
    solo_app.update();

    let after_launch = solo_app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .screen;
    assert_eq!(after_launch, ArenaScreen::MulliganModal);

    // Keep opening 7-card hand and advance into Live Tabletop.
    solo_app
        .world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ClickKeepHand);
    solo_app.update();
    solo_app.update();

    let (solo_screen, solo_turn, solo_ticks) = {
        let res = solo_app.world().resource::<ArenaGuiSessionResource>();
        (
            res.gui.screen,
            res.gui.table.as_ref().map_or(0, |t| t.turn_number),
            res.ticks,
        )
    };
    let solo_flow_verified = solo_screen == ArenaScreen::LiveTabletop && solo_turn >= 1;

    // 2. Real loopback 127.0.0.1:0 Host + Join Lobby + Start Match + zero-leak check.
    let bind_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
    let handler = LiveSessionPodHandler::new("showcase-pod", 4, 2, DEFAULT_POD_SEED);
    let mut server = LiveTcpPodServer::bind(bind_addr, handler)?;
    let addr = server.local_addr();

    let mut host_app = build_headless_arena_app(ArenaGuiLaunchConfig::JoinPod {
        server_addr: addr.to_string(),
        player_name: "HostPlayer".to_owned(),
        deck_id: "astral-express".to_owned(),
    });
    host_app.update();
    host_app
        .world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ClickJoinPod);
    tick_until(&mut host_app, Duration::from_secs(2), |res| {
        res.gui.screen == ArenaScreen::MultiplayerLobby
    });

    let mut peer_client = LiveTcpClient::connect_with_timeout(addr, Duration::from_secs(2))?;
    peer_client.send_join("PeerPlayer", "belobog-bastion")?;
    std::thread::sleep(Duration::from_millis(30));

    // Toggle ready and start match from host.
    host_app
        .world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .queue_input(ArenaUiInput::ToggleLobbyReady);
    host_app.update();
    let _ = peer_client.send_set_ready(true);
    std::thread::sleep(Duration::from_millis(20));

    let _ = host_app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .send_start_match();

    tick_until(&mut host_app, Duration::from_secs(2), |res| {
        res.gui.screen == ArenaScreen::MulliganModal && res.last_snapshot.is_some()
    });

    // Verify peer received its own strictly redacted snapshot without host hand IDs.
    let mut peer_snapshot: Option<RedactedTableSnapshot> = None;
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if let Some(
            ef_commander_tcp_net::ClientNetEvent::MatchStarted { snapshot_json }
            | ef_commander_tcp_net::ClientNetEvent::Snapshot { snapshot_json, .. },
        ) = peer_client.poll_event()
        {
            peer_snapshot = serde_json::from_str(&snapshot_json).ok();
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }

    let (mp_verified, host_net_events, host_ticks, hidden_info_isolated) = {
        let res = host_app.world().resource::<ArenaGuiSessionResource>();
        let host_snap = res.last_snapshot.as_ref();
        let isolated = match (host_snap, peer_snapshot.as_ref()) {
            (Some(hs), Some(ps)) => {
                let host_ids: std::collections::BTreeSet<u64> =
                    hs.viewer_hand.iter().map(|c| c.object_id.0).collect();
                let peer_ids: std::collections::BTreeSet<u64> =
                    ps.viewer_hand.iter().map(|c| c.object_id.0).collect();
                host_ids.is_disjoint(&peer_ids)
                    && hs.viewer != ps.viewer
                    && !host_ids.is_empty()
                    && !peer_ids.is_empty()
            }
            _ => false,
        };
        (
            res.gui.screen == ArenaScreen::MulliganModal && peer_snapshot.is_some(),
            res.net_events_processed,
            res.ticks,
            isolated,
        )
    };

    peer_client.disconnect();
    host_app
        .world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .disconnect_network();
    server.shutdown();

    let digest_input = format!(
        "solo={solo_flow_verified}|mp={mp_verified}|iso={hidden_info_isolated}|turn={solo_turn}"
    );
    Ok(ArenaBevyGuiShowcaseReport {
        solo_flow_verified,
        multiplayer_lobby_verified: mp_verified,
        hidden_info_isolated,
        solo_turn_reached: solo_turn,
        network_events_polled: host_net_events,
        total_ticks: solo_ticks.saturating_add(host_ticks),
        outcome_digest: fnv1a_64(digest_input.as_bytes()),
    })
}

/// Runs [`run_arena_bevy_gui_showcase`] and returns its pretty-printed JSON payload.
pub fn run_arena_bevy_gui_showcase_json() -> Result<String, ArenaGuiError> {
    let report = run_arena_bevy_gui_showcase()?;
    Ok(serde_json::to_string_pretty(&report)?)
}
