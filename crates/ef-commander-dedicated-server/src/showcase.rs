//! Runnable loopback showcase exercising multi-room hosting, Rule-0 sync,
//! strict spectator redaction, reconnect catchup, auto-yield, and `.efreplay` verification.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use ef_commander_live_session::{ClientCommand, DeckId, SessionPhase};
use ef_commander_tcp_net::TcpNetError;
use ef_format_ruleset_engine::{FormatId, LobbyRulesetOverride};
use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

use crate::client::DedicatedServerClient;
use crate::protocol::{AutoYieldMode, CreateRoomRequest, DedicatedServerMsg};
use crate::replay::verify_efreplay_jsonl;
use crate::server::DedicatedCommanderServer;

const SHOWCASE_TIMEOUT: Duration = Duration::from_secs(4);

/// Summary emitted by [`showcase_dedicated_server`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DedicatedServerShowcaseReport {
    /// Number of concurrent rooms visible in the lobby browser.
    pub rooms_created: usize,
    /// Active Rule-0 hash propagated across all room participants.
    pub rule0_effective_hash: u64,
    /// Number of players seated in the showcased pod (humans + bots).
    pub pod_seats: usize,
    /// Whether the spectator snapshot excluded every hidden hand card ID.
    pub spectator_redaction_verified: bool,
    /// Whether seat 1 disconnected mid-game and reconnected with catchup snapshot.
    pub reconnect_catchup_verified: bool,
    /// Number of commands recorded in the exported `.efreplay` transcript.
    pub replay_commands_recorded: usize,
    /// Whether independent replay re-execution matched every intermediate and final digest.
    pub replay_verified: bool,
    /// Final authoritative FNV-1a replay digest.
    pub final_digest: u64,
}

fn wait_for<F, T>(client: &mut DedicatedServerClient, pred: F) -> Result<T, TcpNetError>
where
    F: Fn(DedicatedServerMsg) -> Option<T>,
{
    let deadline = Instant::now() + SHOWCASE_TIMEOUT;
    while Instant::now() < deadline {
        if let Some(msg) = client.recv_timeout(Duration::from_millis(50))
            && let Some(val) = pred(msg)
        {
            return Ok(val);
        }
    }
    Err(TcpNetError::Protocol(
        "timed out waiting for expected dedicated-server message".to_string(),
    ))
}

/// Runs a complete real loopback `127.0.0.1:0` showcase of [`DedicatedCommanderServer`].
pub fn showcase_dedicated_server() -> Result<DedicatedServerShowcaseReport, TcpNetError> {
    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
    let mut server = DedicatedCommanderServer::bind(addr)?;
    let bound = server.local_addr();

    let mut host = DedicatedServerClient::connect(bound)?;
    host.create_room(CreateRoomRequest {
        name: "Showcase Pod Alpha".to_string(),
        format: FormatId::Commander,
        max_seats: 4,
        password: None,
        allow_spectators: true,
        chess_clock_secs: 300,
        creator_name: "Host".to_string(),
        deck_id: DeckId::AstralExpress,
        submitted_deck: None,
        seed: Some(2026),
    })?;
    let (room_id, _host_seat, _host_token) = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::RoomCreated {
            room_id,
            seat,
            reconnect_token,
            ..
        } => Some((room_id, seat, reconnect_token)),
        _ => None,
    })?;

    // Secondary room confirms multi-room lobby browser isolation.
    let mut other = DedicatedServerClient::connect(bound)?;
    other.create_room(CreateRoomRequest {
        name: "Showcase Pod Beta".to_string(),
        format: FormatId::Brawl,
        max_seats: 2,
        password: Some("secret".to_string()),
        allow_spectators: false,
        chess_clock_secs: 0,
        creator_name: "BetaHost".to_string(),
        deck_id: DeckId::BelobogCitadel,
        submitted_deck: None,
        seed: Some(99),
    })?;
    wait_for(&mut other, |m| match m {
        DedicatedServerMsg::RoomCreated { .. } => Some(()),
        _ => None,
    })?;

    other.leave_room()?;
    wait_for(&mut other, |m| match m {
        DedicatedServerMsg::LeftRoom { .. } => Some(()),
        _ => None,
    })?;
    other.create_room(CreateRoomRequest {
        name: "Showcase Pod Beta".to_string(),
        format: FormatId::Commander,
        max_seats: 4,
        password: None,
        allow_spectators: true,
        chess_clock_secs: 0,
        creator_name: "BetaHost".to_string(),
        deck_id: DeckId::BelobogCitadel,
        submitted_deck: None,
        seed: Some(100),
    })?;
    wait_for(&mut other, |m| match m {
        DedicatedServerMsg::RoomCreated { .. } => Some(()),
        _ => None,
    })?;

    let mut browser = DedicatedServerClient::connect(bound)?;
    browser.list_rooms()?;
    let rooms_created = wait_for(&mut browser, |m| match m {
        DedicatedServerMsg::RoomList { rooms } => Some(rooms.len()),
        _ => None,
    })?;

    // Guest joins Room Alpha, admin configures 2 bots + Rule-0 starting life 30.
    let mut guest = DedicatedServerClient::connect(bound)?;
    guest.join_room(
        room_id.clone(),
        "Guest".to_string(),
        None,
        DeckId::BelobogCitadel,
        None,
    )?;
    let (guest_seat, guest_token) = wait_for(&mut guest, |m| match m {
        DedicatedServerMsg::JoinedRoom {
            seat,
            reconnect_token,
            ..
        } => Some((seat, reconnect_token)),
        _ => None,
    })?;

    let mut spectator = DedicatedServerClient::connect(bound)?;
    spectator.spectate_room(room_id.clone(), "Observer".to_string())?;
    wait_for(&mut spectator, |m| match m {
        DedicatedServerMsg::SpectatingRoom { .. } => Some(()),
        _ => None,
    })?;

    host.set_bot_seat(
        2,
        true,
        Some("AI Xianzhou".to_string()),
        Some(DeckId::XianzhouLuofu),
    )?;
    host.set_bot_seat(
        3,
        true,
        Some("AI Penacony".to_string()),
        Some(DeckId::PenaconyReverie),
    )?;
    let override_cfg = LobbyRulesetOverride {
        starting_life_override: Some(30),
        custom_label: Some("Quick Pod".to_string()),
        ..LobbyRulesetOverride::none()
    };
    host.update_rule0(override_cfg)?;
    let rule0_effective_hash = wait_for(&mut guest, |m| match m {
        DedicatedServerMsg::Rule0Updated {
            effective_ruleset_hash,
            ..
        } => Some(effective_ruleset_hash),
        _ => None,
    })?;

    // Disable auto-pass-no-moves on both human seats before match start so the
    // server cannot race ahead past human priority windows before replay export.
    host.set_auto_pass_no_moves(false)?;
    wait_for(&mut host, |m| match m {
        DedicatedServerMsg::LobbyUpdated { lobby }
            if lobby
                .seats
                .iter()
                .any(|s| s.seat == 0 && !s.auto_pass_no_moves) =>
        {
            Some(())
        }
        _ => None,
    })?;
    guest.set_auto_pass_no_moves(false)?;
    wait_for(&mut guest, |m| match m {
        DedicatedServerMsg::LobbyUpdated { lobby }
            if lobby
                .seats
                .iter()
                .any(|s| s.seat == guest_seat && !s.auto_pass_no_moves) =>
        {
            Some(())
        }
        _ => None,
    })?;

    host.start_match()?;
    let host_snap = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::MatchStarted { snapshot, .. } => Some(snapshot),
        _ => None,
    })?;
    let guest_snap = wait_for(&mut guest, |m| match m {
        DedicatedServerMsg::MatchStarted { snapshot, .. } => Some(snapshot),
        _ => None,
    })?;
    let spec_snap = wait_for(&mut spectator, |m| match m {
        DedicatedServerMsg::SpectatorMatchStarted { snapshot, .. } => Some(snapshot),
        _ => None,
    })?;

    let spec_json = serde_json::to_string(&spec_snap)?;
    let mut spectator_redaction_verified = true;
    for card in host_snap
        .viewer_hand
        .iter()
        .chain(guest_snap.viewer_hand.iter())
    {
        if spec_snap.public_object_ids.contains(&card.object_id.0)
            || spec_json.contains(&format!("\"object_id\":{}", card.object_id.0))
        {
            spectator_redaction_verified = false;
        }
    }

    let host_pid = PlayerId(0);
    let guest_pid = PlayerId(u32::from(guest_seat));
    let bot2_pid = PlayerId(2);
    let bot3_pid = PlayerId(3);

    // Disconnect guest first, then host keeps opening hand while guest is offline so missed_log is guaranteed non-empty.
    guest.disconnect();
    wait_for(&mut host, |m| match m {
        DedicatedServerMsg::PeerDisconnected { seat, .. } if seat == guest_seat => Some(()),
        _ => None,
    })?;
    host.submit_command(ClientCommand::KeepHand {
        bottom_card_ids: Vec::new(),
    })?;
    // Wait until host and both deterministic bots have finished Mulligan before
    // guest keeps hand so the replay command ordering is invariant across runs.
    wait_for(&mut host, |m| match m {
        DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
            if snapshot
                .seats
                .iter()
                .filter(|s| s.player == host_pid || s.player == bot2_pid || s.player == bot3_pid)
                .all(|s| s.has_kept_hand) =>
        {
            Some(())
        }
        _ => None,
    })?;

    let mut guest_re = DedicatedServerClient::connect(bound)?;
    guest_re.reconnect_room(room_id, guest_seat, guest_token)?;
    let (reconnect_catchup_verified, _re_snap) = wait_for(&mut guest_re, |m| match m {
        DedicatedServerMsg::ReconnectedRoom {
            snapshot,
            missed_log,
            ..
        } => Some((snapshot.is_some() && !missed_log.is_empty(), snapshot)),
        _ => None,
    })?;

    guest_re.submit_command(ClientCommand::KeepHand {
        bottom_card_ids: Vec::new(),
    })?;
    // Wait for the game to enter ActiveGame and stop deterministically on host's priority.
    wait_for(&mut host, |m| match m {
        DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
            if snapshot.session_phase == SessionPhase::ActiveGame
                && snapshot.priority_player == Some(host_pid) =>
        {
            Some(())
        }
        _ => None,
    })?;

    // Trigger server-side PassUntilEndStep auto-yield and wait until priority stops
    // deterministically on the connected human guest seat (auto_pass_no_moves = false).
    host.set_auto_yield(AutoYieldMode::PassUntilEndStep)?;
    wait_for(&mut host, |m| match m {
        DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
            if snapshot.session_phase == SessionPhase::ActiveGame
                && snapshot.priority_player == Some(guest_pid) =>
        {
            Some(())
        }
        _ => None,
    })?;

    host.request_replay()?;
    let (jsonl, replay_commands_recorded, final_digest) = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::ReplayExport {
            jsonl,
            record_count,
            final_digest,
            ..
        } => Some((jsonl, record_count, final_digest)),
        _ => None,
    })?;
    let report = verify_efreplay_jsonl(&jsonl)
        .map_err(|err| TcpNetError::Protocol(format!("replay verification failed: {err}")))?;

    host.disconnect();
    guest_re.disconnect();
    spectator.disconnect();
    browser.disconnect();
    other.disconnect();
    server.shutdown();

    Ok(DedicatedServerShowcaseReport {
        rooms_created,
        rule0_effective_hash,
        pod_seats: host_snap.seats.len(),
        spectator_redaction_verified,
        reconnect_catchup_verified,
        replay_commands_recorded,
        replay_verified: report.verified,
        final_digest,
    })
}

/// Runs [`showcase_dedicated_server`] and serializes the report as pretty JSON.
pub fn showcase_dedicated_server_json() -> Result<String, TcpNetError> {
    let report = showcase_dedicated_server()?;
    Ok(serde_json::to_string_pretty(&report)?)
}
