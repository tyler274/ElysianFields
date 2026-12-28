//! Authoritative 4-client + server pod transports for Commander and PvPvE Betrayal.

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy_replicon::prelude::*;
use bevy_replicon::server::ServerPlugin;
use bevy_replicon::shared::backend::client_messages::ClientMessages;
use bevy_replicon::shared::backend::connected_client::ConnectedClient;
use bevy_replicon::shared::backend::server_messages::ServerMessages;
use ef_commander_lobby::{
    CommanderRoom, EmoteId, PowerBracket, ResumeTokenStore, RoomEvent, Rule0Agreement,
    SeatZoneSnapshot, build_reconnect_catchup,
};
use ef_match_controller::fnv1a_64;
use ef_mtg_politics::RedactedZoneView;
use ef_mtg_rules::{
    CardDefId, CardKind, ColorIdentity, CommanderStatus, FormatRules, GameAction, GameEngine,
    ManaCost, ObjectId, ObjectMetadata, PlayerId, SpellTiming, SummoningSickness,
    TargetRequirement, ZoneKind,
};
use ef_net_commander::{
    AuthoritativeServerState, CommanderNetCommand, PublicTableState, SeatPrivateSnapshot,
    build_headless_net_app, register_shared_protocol,
};
use ef_net_session_sync::{
    AuthoritativeSyncCoordinator, DEFAULT_SYNC_SPECTATOR_DELAY_TICKS, DeltaOp, SeatZoneState,
    SyncEnvelopeKind, SyncPacket,
};
use ef_pvpve_betrayal_engine::{
    BetrayalEvent, BetrayalPlan, DEFAULT_AHA_ANNOUNCEMENT_CUE, DEFAULT_BASE_BOSS_HP,
    DEFAULT_INITIAL_TEAM_VAULT, DEFAULT_SEAT_STARTING_GOLD, MAX_LOOT_HEIST_PCT, MIN_LOOT_HEIST_PCT,
    PvPvERaidSession, RaidPhase, arm_betrayal_plan, derive_secret_token, settle_raid,
    trigger_raccoon_betrayal,
};
use ef_roguelike_pvpve::{
    BetrayalLobbyRule, BetrayalMode, DEFAULT_EXTRACTION_STASH_TARGET, PvPvERaidState,
    RaccoonAction, RedactedAllegianceView,
};
use serde::{Deserialize, Serialize};

use crate::codec::{
    FramedPacket, POD_SEAT_COUNT, PacketHeader, PvPvERaidFramePayload, SERVER_SEAT_ID,
    TransportError, TransportPayload, decode_frame, encode_frame,
};
use crate::fault::{FaultConfig, FaultInjector, FaultStats, ReorderReceiver};

/// Canonical 4-player seat identifiers (`PlayerId(1)` through `PlayerId(4)`).
pub const FOUR_SEATS: [PlayerId; POD_SEAT_COUNT] =
    [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];

/// Display names assigned to the 4 deterministic pod seats.
pub const SEAT_NAMES: [&str; POD_SEAT_COUNT] = ["Stelle", "March 7th", "Dan Heng", "Himeko"];

/// Commander names assigned to the 4 deterministic pod seats.
pub const SEAT_COMMANDERS: [&str; POD_SEAT_COUNT] = [
    "Stelle, Trailblazer",
    "March 7th, Preservation",
    "Dan Heng, Hunt",
    "Himeko, Erudition",
];

fn make_card_meta(object_id: u64, owner: PlayerId, name: &str, kind: CardKind) -> ObjectMetadata {
    ObjectMetadata {
        object_id: ObjectId(object_id),
        card_def_id: CardDefId::new(format!("card-{object_id}")),
        name: name.to_owned(),
        owner,
        controller: owner,
        kind,
        timing: SpellTiming::Sorcery,
        mana_cost: ManaCost::default(),
        mana_production: Vec::new(),
        power_toughness: None,
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Standard,
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: Vec::new(),
        color_identity: ColorIdentity::default(),
    }
}

/// Builds a 4-seat [`AuthoritativeServerState`] with distinct hidden hands and libraries.
#[must_use]
pub fn build_four_seat_commander_server(with_pvpve: bool) -> AuthoritativeServerState {
    let mut engine =
        GameEngine::new(FormatRules::Commander, FOUR_SEATS.to_vec()).expect("4-player commander");
    for (idx, seat) in FOUR_SEATS.iter().enumerate() {
        let base = (idx as u64 + 1) * 100;
        engine.register_card_in_zone(
            make_card_meta(
                base + 1,
                *seat,
                &format!("SecretHand_{idx}_A"),
                CardKind::Instant,
            ),
            ZoneKind::Hand,
            Some(*seat),
        );
        engine.register_card_in_zone(
            make_card_meta(
                base + 2,
                *seat,
                &format!("SecretHand_{idx}_B"),
                CardKind::Land,
            ),
            ZoneKind::Hand,
            Some(*seat),
        );
        for lib_offset in 10..13 {
            engine.register_card_in_zone(
                make_card_meta(
                    base + lib_offset,
                    *seat,
                    &format!("SecretLib_{idx}_{lib_offset}"),
                    CardKind::Creature,
                ),
                ZoneKind::Library,
                Some(*seat),
            );
        }
    }

    let pvpve = if with_pvpve {
        Some(PvPvERaidState::new(
            BetrayalLobbyRule::PvPvEBetrayalEnabled {
                extraction_stash_target: DEFAULT_EXTRACTION_STASH_TARGET,
                max_syndicate_size: 2,
            },
            FOUR_SEATS,
            DEFAULT_INITIAL_TEAM_VAULT,
            40,
        ))
    } else {
        None
    };

    let mut server = AuthoritativeServerState::new(engine, pvpve);
    for (idx, seat) in FOUR_SEATS.iter().enumerate() {
        server.register_client(idx as u64 + 1, *seat);
    }
    server
}

/// Builds a headless Bevy `0.20.1` + `bevy_replicon 0.45.11` client app with shared protocol rules.
pub fn build_headless_client_app() -> App {
    let mut client = App::new();
    client.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        RepliconPlugins.set(ServerPlugin::new(PostUpdate)),
    ));
    register_shared_protocol(&mut client);
    client.finish();
    client
}

/// Builds 4 deterministic [`SeatZoneState`] snapshots with unique secret card names per seat.
#[must_use]
pub fn build_four_seat_zone_states() -> Vec<SeatZoneState> {
    (0..POD_SEAT_COUNT)
        .map(|i| {
            let mut seat = SeatZoneState::new(i, SEAT_NAMES[i]);
            seat.command_zone = vec![SEAT_COMMANDERS[i].to_owned()];
            seat.hand = vec![
                format!("SecretHand_{i}_Alpha"),
                format!("PublicSpell_{i}_SolRing"),
            ];
            seat.library = vec![
                format!("SecretLib_{i}_Top"),
                format!("SecretLib_{i}_Next"),
                format!("SecretLib_{i}_Third"),
            ];
            seat.exile_face_down = vec![format!("SecretFaceDown_{i}")];
            seat
        })
        .collect()
}

/// Builds matching [`SeatZoneSnapshot`] records for `ef-commander-lobby` reconnect checks.
fn zone_states_to_lobby_snapshots(states: &[SeatZoneState]) -> Vec<SeatZoneSnapshot> {
    states
        .iter()
        .map(|s| SeatZoneSnapshot {
            player_id: FOUR_SEATS[s.seat_index],
            battlefield: s.battlefield.clone(),
            graveyard: s.graveyard.clone(),
            exile_face_up: s.exile_face_up.clone(),
            command_zone: s.command_zone.clone(),
            stack: s.stack.clone(),
            hand: s.hand.clone(),
            library_order: s.library.clone(),
            exile_face_down: s.exile_face_down.clone(),
        })
        .collect()
}

/// Statistics tracked by [`RepliconFramedBridge`] while framing `bevy_replicon` messages.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepliconBridgeStats {
    /// Framed `bevy_replicon` packets encoded and sent.
    pub frames_sent: u64,
    /// Framed `bevy_replicon` packets decoded and delivered.
    pub frames_received: u64,
    /// Total wire bytes encoded across framed `bevy_replicon` packets.
    pub bytes_encoded: u64,
    /// Total wire bytes verified and decoded.
    pub bytes_decoded: u64,
    /// Next server sequence counter emitted by the bridge.
    pub next_seq: u64,
}

/// Pumps real `bevy_replicon` `ClientMessages` and `ServerMessages` through [`encode_frame`] / [`decode_frame`].
pub struct RepliconFramedBridge {
    stats: RepliconBridgeStats,
    client_entities: [Option<Entity>; POD_SEAT_COUNT],
}

impl Default for RepliconFramedBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl RepliconFramedBridge {
    /// Creates an empty bridge with zero connected client entities.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            stats: RepliconBridgeStats {
                frames_sent: 0,
                frames_received: 0,
                bytes_encoded: 0,
                bytes_decoded: 0,
                next_seq: 1,
            },
            client_entities: [None; POD_SEAT_COUNT],
        }
    }

    /// Returns cumulative framing counters for `bevy_replicon` message exchanges.
    #[must_use]
    pub const fn stats(&self) -> RepliconBridgeStats {
        self.stats
    }

    /// Starts the `bevy_replicon` server and connects a client app over the framed codec.
    pub fn connect_client(
        &mut self,
        server_app: &mut App,
        client_app: &mut App,
        seat_index: usize,
    ) -> Result<(), TransportError> {
        server_app
            .world_mut()
            .resource_mut::<NextState<ServerState>>()
            .as_mut()
            .set_if_different(ServerState::Running);

        let client_entity = server_app
            .world_mut()
            .spawn(ConnectedClient { max_size: 1200 })
            .id();
        self.client_entities[seat_index] = Some(client_entity);

        client_app
            .world_mut()
            .resource_mut::<NextState<ClientState>>()
            .as_mut()
            .set_if_different(ClientState::Connected);

        // Perform the Bevy Replicon handshake strictly via length-prefixed framed packets.
        client_app.update();
        self.exchange_with_client(server_app, client_app, seat_index)?;
        server_app.update();
        self.exchange_with_client(server_app, client_app, seat_index)?;
        client_app.update();
        Ok(())
    }

    /// Exchanges all pending `bevy_replicon` messages between `server_app` and one client through the codec.
    pub fn exchange_with_client(
        &mut self,
        server_app: &mut App,
        client_app: &mut App,
        seat_index: usize,
    ) -> Result<usize, TransportError> {
        let Some(client_entity) = self.client_entities[seat_index] else {
            return Ok(0);
        };
        let seat_u8 = u8::try_from(seat_index).unwrap_or(0);
        let mut exchanged = 0usize;

        let outbound_from_client: Vec<_> = client_app
            .world_mut()
            .resource_mut::<ClientMessages>()
            .drain_sent()
            .collect();
        for (channel_id, msg_bytes) in outbound_from_client {
            let seq = self.alloc_seq();
            let pkt = FramedPacket::new(
                seat_u8,
                seq,
                0,
                TransportPayload::RepliconBytes {
                    replicon_channel: channel_id,
                    bytes: msg_bytes.to_vec(),
                },
            )?;
            let wire = encode_frame(&pkt)?;
            self.stats.frames_sent = self.stats.frames_sent.saturating_add(1);
            self.stats.bytes_encoded = self.stats.bytes_encoded.saturating_add(wire.len() as u64);

            let decoded = decode_frame(&wire)?;
            self.stats.frames_received = self.stats.frames_received.saturating_add(1);
            self.stats.bytes_decoded = self.stats.bytes_decoded.saturating_add(wire.len() as u64);
            if let TransportPayload::RepliconBytes {
                replicon_channel,
                bytes,
            } = decoded.payload
            {
                server_app
                    .world_mut()
                    .resource_mut::<ServerMessages>()
                    .insert_received(client_entity, replicon_channel, bytes);
                exchanged += 1;
            }
        }

        let mut outbound_from_server = Vec::new();
        server_app
            .world_mut()
            .resource_mut::<ServerMessages>()
            .retain_sent(|(entity, channel_id, msg_bytes)| {
                if *entity == client_entity {
                    outbound_from_server.push((*channel_id, msg_bytes.to_vec()));
                    false
                } else {
                    true
                }
            });

        for (channel_id, msg_bytes) in outbound_from_server {
            let seq = self.alloc_seq();
            let pkt = FramedPacket::new(
                SERVER_SEAT_ID,
                seq,
                0,
                TransportPayload::RepliconBytes {
                    replicon_channel: channel_id,
                    bytes: msg_bytes,
                },
            )?;
            let wire = encode_frame(&pkt)?;
            self.stats.frames_sent = self.stats.frames_sent.saturating_add(1);
            self.stats.bytes_encoded = self.stats.bytes_encoded.saturating_add(wire.len() as u64);

            let decoded = decode_frame(&wire)?;
            self.stats.frames_received = self.stats.frames_received.saturating_add(1);
            self.stats.bytes_decoded = self.stats.bytes_decoded.saturating_add(wire.len() as u64);
            if let TransportPayload::RepliconBytes {
                replicon_channel,
                bytes,
            } = decoded.payload
            {
                client_app
                    .world_mut()
                    .resource_mut::<ClientMessages>()
                    .insert_received(replicon_channel, bytes);
                exchanged += 1;
            }
        }

        Ok(exchanged)
    }

    /// Exchanges messages between `server_app` and all connected client apps.
    pub fn exchange_all(
        &mut self,
        server_app: &mut App,
        clients: &mut [App; POD_SEAT_COUNT],
    ) -> Result<usize, TransportError> {
        let mut total = 0usize;
        for (seat_idx, client_app) in clients.iter_mut().enumerate() {
            total += self.exchange_with_client(server_app, client_app, seat_idx)?;
        }
        Ok(total)
    }

    /// Disconnects a seat from `server_app`.
    pub fn disconnect_client(
        &mut self,
        server_app: &mut App,
        client_app: &mut App,
        seat_index: usize,
    ) {
        let Some(client_entity) = self.client_entities[seat_index].take() else {
            return;
        };
        client_app
            .world_mut()
            .resource_mut::<NextState<ClientState>>()
            .as_mut()
            .set_if_different(ClientState::Disconnected);
        server_app.world_mut().despawn(client_entity);
        server_app.update();
        client_app.update();
    }

    const fn alloc_seq(&mut self) -> u64 {
        let seq = self.stats.next_seq;
        self.stats.next_seq = self.stats.next_seq.saturating_add(1);
        seq
    }
}

/// Client-side state tracked for one virtual pod participant.
#[derive(Debug, Clone)]
pub struct VirtualClientState {
    /// Zero-based seat index (`0..4`).
    pub seat_index: usize,
    /// Authenticated player ID.
    pub player_id: PlayerId,
    /// Display name.
    pub display_name: String,
    /// Reliable ordered receiver handling duplicates and out-of-order frames.
    pub receiver: ReorderReceiver,
    /// Latest authoritative state digest confirmed by this client.
    pub last_applied_digest: u64,
    /// Latest sequence number applied in order.
    pub last_applied_seq: u64,
    /// Total redacted delta ops applied.
    pub applied_delta_ops: u64,
    /// Last public table state replicated to this client.
    pub observed_public_table: Option<PublicTableState>,
    /// Last redacted PvPvE raid frame observed by this client.
    pub observed_raid_frame: Option<PvPvERaidFramePayload>,
    /// Last observed `SeatPrivateSnapshot`.
    pub observed_snapshot: Option<SeatPrivateSnapshot>,
    /// Client's own secret hand (never populated with opponents' cards).
    pub own_hand: Vec<String>,
    /// Whether this virtual client is currently connected to the pod.
    pub connected: bool,
    /// Deterministic lobby resume token issued for reconnect validation.
    pub resume_token: Option<String>,
    /// History of applied wire sequence numbers (checked for strict monotonicity).
    pub applied_seq_history: Vec<u64>,
}

impl VirtualClientState {
    /// Creates a new connected virtual client for `seat_index`.
    #[must_use]
    pub fn new(seat_index: usize) -> Self {
        Self {
            seat_index,
            player_id: FOUR_SEATS[seat_index],
            display_name: SEAT_NAMES[seat_index].to_owned(),
            receiver: ReorderReceiver::new(),
            last_applied_digest: 0,
            last_applied_seq: 0,
            applied_delta_ops: 0,
            observed_public_table: None,
            observed_raid_frame: None,
            observed_snapshot: None,
            own_hand: Vec::new(),
            connected: true,
            resume_token: None,
            applied_seq_history: Vec::new(),
        }
    }

    fn apply_sync_packet(&mut self, seq: u64, pkt: &SyncPacket) {
        if let Some(self_view) = pkt.views.iter().find(|v| v.seat_index == self.seat_index)
            && let Some(hand) = &self_view.own_hand
        {
            self.own_hand.clone_from(hand);
        }
        self.last_applied_digest = pkt.envelope.state_checksum;
        self.last_applied_seq = seq;
        self.applied_delta_ops = self
            .applied_delta_ops
            .saturating_add(pkt.delta_ops.len() as u64);
        self.applied_seq_history.push(seq);
    }

    fn apply_raid_frame(&mut self, seq: u64, frame: PvPvERaidFramePayload) {
        self.last_applied_digest = frame.state_digest;
        self.last_applied_seq = seq;
        self.observed_snapshot = Some(frame.seat_snapshot.clone());
        self.observed_raid_frame = Some(frame);
        self.applied_seq_history.push(seq);
    }

    /// Returns `true` if every applied sequence number is strictly increasing.
    #[must_use]
    pub fn has_strictly_monotonic_seqs(&self) -> bool {
        self.applied_seq_history
            .windows(2)
            .all(|pair| pair[1] > pair[0])
    }
}

/// Verifies zero hidden-zone leakage in a decoded Commander [`SyncPacket`] destined for `viewer_seat`.
pub fn verify_commander_packet_redaction(
    authoritative: &[SeatZoneState],
    viewer_seat: usize,
    pkt: &SyncPacket,
) -> Result<(), TransportError> {
    if pkt.envelope.recipient_seat != Some(viewer_seat) {
        return Err(TransportError::RedactionLeak {
            viewer_seat,
            detail: format!(
                "packet targeted {:?} instead of seat {viewer_seat}",
                pkt.envelope.recipient_seat
            ),
        });
    }
    ef_net_session_sync::verify_redaction(authoritative, Some(viewer_seat), &pkt.views, false)?;
    ef_net_session_sync::verify_delta_redaction(Some(viewer_seat), &pkt.delta_ops)?;

    for seat in authoritative {
        for lib_card in &seat.library {
            if pkt.exposes_card_name(lib_card) {
                return Err(TransportError::RedactionLeak {
                    viewer_seat,
                    detail: format!("library card '{lib_card}' leaked"),
                });
            }
        }
        for fd_card in &seat.exile_face_down {
            if pkt.exposes_card_name(fd_card) {
                return Err(TransportError::RedactionLeak {
                    viewer_seat,
                    detail: format!("face-down exile card '{fd_card}' leaked"),
                });
            }
        }
        if seat.seat_index != viewer_seat {
            for hand_card in &seat.hand {
                if pkt.exposes_card_name(hand_card) {
                    return Err(TransportError::RedactionLeak {
                        viewer_seat,
                        detail: format!(
                            "opponent seat {} hand card '{hand_card}' leaked",
                            seat.seat_index
                        ),
                    });
                }
            }
        }
    }
    Ok(())
}

/// Verifies zero hidden-role, secret-token, or opponent-hand leaks in a PvPvE wire frame.
pub fn verify_pvpve_frame_redaction(
    viewer_seat: usize,
    betrayer_seat: PlayerId,
    is_overt: bool,
    secret_token: &str,
    wire_bytes: &[u8],
    payload: &PvPvERaidFramePayload,
) -> Result<(), TransportError> {
    let Some(&viewer_id) = FOUR_SEATS.get(viewer_seat) else {
        return Err(TransportError::InvalidSeatId {
            got: u8::try_from(viewer_seat).unwrap_or(u8::MAX),
        });
    };
    if payload.viewer != viewer_id || payload.pvpve_view.viewer != viewer_id {
        return Err(TransportError::RedactionLeak {
            viewer_seat,
            detail: "mismatched PvPvE viewer identity".to_owned(),
        });
    }

    // Defense in depth: secret betrayal token must NEVER appear anywhere on the wire.
    if !secret_token.is_empty()
        && wire_bytes
            .windows(secret_token.len())
            .any(|w| w == secret_token.as_bytes())
    {
        return Err(TransportError::RedactionLeak {
            viewer_seat,
            detail: "secret betrayal token appeared in raw wire bytes".to_owned(),
        });
    }

    // Verify MTG hand/library redaction inside the embedded SeatPrivateSnapshot.
    for pview in &payload.seat_snapshot.mtg_view.players {
        if pview.player == viewer_id {
            if !matches!(pview.hand, RedactedZoneView::Public(_)) {
                return Err(TransportError::RedactionLeak {
                    viewer_seat,
                    detail: "viewer cannot observe its own hand".to_owned(),
                });
            }
        } else if !matches!(pview.hand, RedactedZoneView::HiddenCount(_)) {
            return Err(TransportError::RedactionLeak {
                viewer_seat,
                detail: format!("opponent seat {} hand was not redacted", pview.player),
            });
        }
        if !matches!(pview.library, RedactedZoneView::HiddenCount(_)) {
            return Err(TransportError::RedactionLeak {
                viewer_seat,
                detail: format!("seat {} library was not redacted", pview.player),
            });
        }
    }

    // Verify covert Trashy Raccoon role redaction.
    if !is_overt {
        if payload.active_betrayer.is_some() || payload.overt_betrayal_event.is_some() {
            return Err(TransportError::RedactionLeak {
                viewer_seat,
                detail: "covert betrayer leaked in public raid frame fields".to_owned(),
            });
        }
        if viewer_id != betrayer_seat {
            let role_view = payload.pvpve_view.seats.get(&betrayer_seat);
            if !matches!(
                role_view,
                Some(RedactedAllegianceView::LoyalistOrUnproven { .. })
            ) {
                return Err(TransportError::RedactionLeak {
                    viewer_seat,
                    detail: format!(
                        "covert Trashy Raccoon role of {betrayer_seat} leaked to loyalist {viewer_id}"
                    ),
                });
            }
            if let Ok(wire_str) = std::str::from_utf8(wire_bytes)
                && (wire_str.contains("self_covert_raccoon")
                    || wire_str.contains("stolen_gold")
                    || wire_str.contains("contraband_curios"))
            {
                return Err(TransportError::RedactionLeak {
                    viewer_seat,
                    detail: "covert raccoon fields appeared in loyalist raw wire payload"
                        .to_owned(),
                });
            }
        } else if !matches!(
            payload.pvpve_view.seats.get(&betrayer_seat),
            Some(RedactedAllegianceView::SelfCovertRaccoon { .. })
        ) {
            return Err(TransportError::RedactionLeak {
                viewer_seat,
                detail: "covert raccoon seat cannot see its own covert status".to_owned(),
            });
        }
    } else if !matches!(
        payload.pvpve_view.seats.get(&betrayer_seat),
        Some(RedactedAllegianceView::PublicOvertRaccoon { .. })
    ) {
        return Err(TransportError::RedactionLeak {
            viewer_seat,
            detail: "overt betrayal was not projected as PublicOvertRaccoon".to_owned(),
        });
    }

    Ok(())
}

/// Computes a deterministic FNV-1a 64-bit digest over a [`PvPvERaidSession`] and its table state.
#[must_use]
pub fn compute_raid_state_digest(session: &PvPvERaidSession, table: &PublicTableState) -> u64 {
    let mut buf = Vec::with_capacity(256);
    buf.extend_from_slice(b"ef-net-transport-raid-v1");
    buf.extend_from_slice(session.session_id.as_bytes());
    buf.extend_from_slice(&session.boss_hp.to_le_bytes());
    buf.extend_from_slice(&session.boss_max_hp.to_le_bytes());
    buf.extend_from_slice(&session.team_vault_gold.to_le_bytes());
    buf.extend_from_slice(&session.bounty_escrow_gold.to_le_bytes());
    buf.push(match session.phase {
        RaidPhase::Lobby => 0,
        RaidPhase::CoOpBossFight => 1,
        RaidPhase::BetrayalRevealed1v3 => 2,
        RaidPhase::SurvivorsWin => 3,
        RaidPhase::ArchRaccoonWins => 4,
        RaidPhase::BossWins => 5,
    });
    buf.extend_from_slice(&table.turn_number.to_le_bytes());
    buf.extend_from_slice(&table.active_player.0.to_le_bytes());
    buf.extend_from_slice(&table.priority_player.0.to_le_bytes());
    for (pid, seat) in &session.seats {
        buf.extend_from_slice(&pid.0.to_le_bytes());
        buf.extend_from_slice(&seat.hp.to_le_bytes());
        buf.push(u8::from(seat.alive));
        buf.push(u8::from(seat.is_betrayer));
        buf.extend_from_slice(&seat.personal_gold.to_le_bytes());
        buf.extend_from_slice(&seat.bounty_value.to_le_bytes());
    }
    fnv1a_64(&buf)
}

/// Authoritative 4-client + server Commander transport harness combining:
/// - Real headless Bevy `0.20.1` + `bevy_replicon 0.45.11` `PublicTableState` replication
/// - `AuthoritativeSyncCoordinator` per-seat redacted delta/checkpoint packets
/// - `CommanderRoom` + `ResumeTokenStore` token-verified reconnect catch-up
/// - Per-seat retransmit buffer + `ReorderReceiver` + optional `FaultInjector`
pub struct CommanderPodTransport {
    /// Headless Bevy + `bevy_replicon` server app.
    pub server_app: App,
    /// Four headless Bevy + `bevy_replicon` client apps.
    pub client_apps: [App; POD_SEAT_COUNT],
    /// Framed transport bridge pumping `bevy_replicon` message bytes.
    pub replicon_bridge: RepliconFramedBridge,
    /// Authoritative delta/checkpoint sync coordinator.
    pub coordinator: AuthoritativeSyncCoordinator,
    /// Mirror of authoritative seat zone states used for redaction verification.
    pub authoritative_seats: Vec<SeatZoneState>,
    /// Lobby room metadata and event log for reconnect ticket checks.
    pub room: CommanderRoom,
    /// Token store verifying reconnect tickets.
    pub token_store: ResumeTokenStore,
    /// Four virtual client receivers and digests.
    pub clients: [VirtualClientState; POD_SEAT_COUNT],
    /// Per-seat outbound sequence counter (strictly monotonic per seat stream).
    per_seat_next_seq: [u64; POD_SEAT_COUNT],
    /// Per-seat retransmit cache mapping `wire_seq -> encoded wire bytes`.
    retransmit_cache: [BTreeMap<u64, Vec<u8>>; POD_SEAT_COUNT],
    /// Per-seat fault injector (optional chaos profile).
    injectors: [FaultInjector; POD_SEAT_COUNT],
    /// Total retransmitted frames emitted after NACK recovery.
    pub retransmits_sent: u64,
    /// Total framed wire bytes transmitted across sync + control packets.
    pub wire_bytes_sent: u64,
    /// Total verified frames delivered to virtual clients.
    pub frames_delivered: u64,
}

impl CommanderPodTransport {
    /// Constructs a fresh 4-player Commander transport pod with the given fault configuration.
    pub fn new(
        room_id: impl Into<String>,
        seed: u64,
        fault_config: FaultConfig,
    ) -> Result<Self, TransportError> {
        let room_id_str = room_id.into();
        let server_state = build_four_seat_commander_server(false);
        let mut server_app = build_headless_net_app(server_state);
        let mut client_apps = [
            build_headless_client_app(),
            build_headless_client_app(),
            build_headless_client_app(),
            build_headless_client_app(),
        ];
        let mut replicon_bridge = RepliconFramedBridge::new();
        for (seat_idx, client_app) in client_apps.iter_mut().enumerate() {
            replicon_bridge.connect_client(&mut server_app, client_app, seat_idx)?;
        }
        server_app.update();
        let _ = replicon_bridge.exchange_all(&mut server_app, &mut client_apps)?;
        for client_app in &mut client_apps {
            client_app.update();
        }

        let authoritative_seats = build_four_seat_zone_states();
        let coordinator = AuthoritativeSyncCoordinator::new(
            room_id_str.clone(),
            authoritative_seats.clone(),
            DEFAULT_SYNC_SPECTATOR_DELAY_TICKS,
            2,
        )?;

        let mut room = CommanderRoom::new(
            room_id_str.clone(),
            FOUR_SEATS[0],
            SEAT_NAMES[0],
            SEAT_COMMANDERS[0],
        );
        for i in 1..POD_SEAT_COUNT {
            room.join(FOUR_SEATS[i], SEAT_NAMES[i], SEAT_COMMANDERS[i])
                .map_err(|err| TransportError::Lobby(err.to_string()))?;
        }
        let agreement = Rule0Agreement {
            power_bracket: PowerBracket::Upgraded3,
            free_first_mulligan: true,
            allow_proxies: false,
            banned_cards_override: vec!["Chaos Orb".to_owned()],
            turn_timer_secs: 30,
            chess_clock_secs: 1800,
        };
        room.propose_rule0(FOUR_SEATS[0], agreement)
            .map_err(|err| TransportError::Lobby(err.to_string()))?;
        for &seat in &FOUR_SEATS[1..] {
            let _ = room
                .vote_rule0(seat, true)
                .map_err(|err| TransportError::Lobby(err.to_string()))?;
        }
        room.advance_to_ready_check()
            .map_err(|err| TransportError::Lobby(err.to_string()))?;
        for &seat in &FOUR_SEATS {
            room.set_ready(seat, true)
                .map_err(|err| TransportError::Lobby(err.to_string()))?;
        }
        room.start_match()
            .map_err(|err| TransportError::Lobby(err.to_string()))?;

        let mut token_store = ResumeTokenStore::new(room_id_str);
        let mut clients = [
            VirtualClientState::new(0),
            VirtualClientState::new(1),
            VirtualClientState::new(2),
            VirtualClientState::new(3),
        ];
        for (idx, client) in clients.iter_mut().enumerate() {
            let ticket = token_store
                .issue_ticket(&room, FOUR_SEATS[idx], seed ^ (idx as u64 + 1))
                .map_err(|err| TransportError::Lobby(err.to_string()))?;
            client.resume_token = Some(ticket.resume_token);
        }

        let injectors = [
            FaultInjector::new(seed ^ 0xA11C_E000, fault_config),
            FaultInjector::new(seed ^ 0xB0B0_1111, fault_config),
            FaultInjector::new(seed ^ 0xCA40_2222, fault_config),
            FaultInjector::new(seed ^ 0xD15E_3333, fault_config),
        ];

        Ok(Self {
            server_app,
            client_apps,
            replicon_bridge,
            coordinator,
            authoritative_seats,
            room,
            token_store,
            clients,
            per_seat_next_seq: [1; POD_SEAT_COUNT],
            retransmit_cache: [
                BTreeMap::new(),
                BTreeMap::new(),
                BTreeMap::new(),
                BTreeMap::new(),
            ],
            injectors,
            retransmits_sent: 0,
            wire_bytes_sent: 0,
            frames_delivered: 0,
        })
    }

    /// Reads the replicated [`PublicTableState`] from client `seat_index`'s `bevy_replicon` world.
    pub fn client_replicated_table(&mut self, seat_index: usize) -> Option<PublicTableState> {
        let mut q = self.client_apps[seat_index]
            .world_mut()
            .query::<&PublicTableState>();
        q.single(self.client_apps[seat_index].world()).ok().cloned()
    }

    /// Advances priority on the authoritative Bevy `bevy_replicon` server and replicates via framed bytes.
    pub fn submit_pass_priority(
        &mut self,
        seat_index: usize,
    ) -> Result<PublicTableState, TransportError> {
        let seat_id = FOUR_SEATS[seat_index];
        let cmd = CommanderNetCommand::SubmitGameAction {
            seat: seat_id,
            action: GameAction::PassPriority,
        };
        // Frame & validate client-to-server command through the codec before server execution.
        let cmd_frame = FramedPacket::new(
            u8::try_from(seat_index).unwrap_or(0),
            0,
            self.clients[seat_index].receiver.highest_contiguous_ack(),
            TransportPayload::Command(cmd),
        )?;
        let cmd_wire = encode_frame(&cmd_frame)?;
        let decoded_cmd = decode_frame(&cmd_wire)?;
        let TransportPayload::Command(verified_cmd) = decoded_cmd.payload else {
            return Err(TransportError::CodecJson(
                "expected Command payload".to_owned(),
            ));
        };

        let _snap = self
            .server_app
            .world_mut()
            .resource_mut::<AuthoritativeServerState>()
            .execute_client_command(seat_index as u64 + 1, verified_cmd)
            .map_err(|err| TransportError::NetCommand(err.to_string()))?;

        self.server_app.update();
        let _ = self
            .replicon_bridge
            .exchange_all(&mut self.server_app, &mut self.client_apps)?;
        for client_app in &mut self.client_apps {
            client_app.update();
        }

        let public_table = self
            .server_app
            .world()
            .resource::<AuthoritativeServerState>()
            .build_public_table_state();
        for (idx, client) in self.clients.iter_mut().enumerate() {
            if client.connected {
                let mut q = self.client_apps[idx]
                    .world_mut()
                    .query::<&PublicTableState>();
                client.observed_public_table =
                    q.single(self.client_apps[idx].world()).ok().cloned();
            }
        }
        Ok(public_table)
    }

    /// Emits a full checkpoint to all connected seats over the framed fault-injected wire.
    pub fn broadcast_checkpoint(&mut self) -> Result<usize, TransportError> {
        let packets = self.coordinator.emit_full_checkpoint()?;
        self.dispatch_sync_packets(packets)
    }

    /// Applies `ops` to the coordinator and mirror state, then emits per-seat redacted delta packets.
    pub fn apply_and_broadcast_delta(
        &mut self,
        tick_advance: u64,
        ops: Vec<DeltaOp>,
    ) -> Result<usize, TransportError> {
        for op in &ops {
            apply_delta_op_to_mirror(&mut self.authoritative_seats, op);
        }
        let packets = self.coordinator.apply_delta(tick_advance, ops)?;
        let _ = self.room.record_event(RoomEvent::EmoteBroadcast {
            sender: FOUR_SEATS[0],
            emote: EmoteId::HelloTrailblazer,
            timestamp_ms: self.coordinator.current_tick(),
        });
        self.dispatch_sync_packets(packets)
    }

    /// Disconnects a seat across the sync coordinator, lobby room, and `bevy_replicon` app.
    pub fn disconnect_seat(&mut self, seat_index: usize) -> Result<u64, TransportError> {
        self.coordinator.disconnect_seat(seat_index)?;
        self.room
            .disconnect(FOUR_SEATS[seat_index])
            .map_err(|err| TransportError::Lobby(err.to_string()))?;
        self.clients[seat_index].connected = false;
        let last_ack = self.clients[seat_index].receiver.highest_contiguous_ack();
        let notice = FramedPacket::new(
            u8::try_from(seat_index).unwrap_or(0),
            0,
            last_ack,
            TransportPayload::DisconnectNotice {
                seat_index,
                last_seq: last_ack,
            },
        )?;
        let wire = encode_frame(&notice)?;
        let _decoded = decode_frame(&wire)?;
        self.wire_bytes_sent = self.wire_bytes_sent.saturating_add(wire.len() as u64);
        self.replicon_bridge.disconnect_client(
            &mut self.server_app,
            &mut self.client_apps[seat_index],
            seat_index,
        );
        Ok(last_ack)
    }

    /// Reconnects a disconnected seat using its last acked seq and resume token.
    ///
    /// Returns `(missed_lobby_events, replayed_delta_ops, converged_digest)`.
    pub fn reconnect_seat(
        &mut self,
        seat_index: usize,
        last_acked_seq: u64,
        resume_token: &str,
    ) -> Result<(usize, usize, u64), TransportError> {
        // Frame and decode the client's ReconnectRequest.
        let req_pkt = FramedPacket::new(
            u8::try_from(seat_index).unwrap_or(0),
            0,
            last_acked_seq,
            TransportPayload::ReconnectRequest {
                seat_index,
                last_acked_seq,
                resume_token: resume_token.to_owned(),
            },
        )?;
        let req_wire = encode_frame(&req_pkt)?;
        let decoded_req = decode_frame(&req_wire)?;
        let TransportPayload::ReconnectRequest {
            seat_index: req_seat,
            last_acked_seq: req_ack,
            resume_token: req_token,
        } = decoded_req.payload
        else {
            return Err(TransportError::ReconnectRejected {
                seat_index,
                reason: "invalid reconnect request payload".to_owned(),
            });
        };

        let expected_token = self.clients[req_seat]
            .resume_token
            .clone()
            .unwrap_or_default();
        if req_token != expected_token {
            return Err(TransportError::ReconnectRejected {
                seat_index: req_seat,
                reason: "resume token mismatch".to_owned(),
            });
        }

        // Validate lobby ticket and pull missed lobby events via ef-commander-lobby.
        let lobby_snapshots = zone_states_to_lobby_snapshots(&self.authoritative_seats);
        let ticket = ef_commander_lobby::ReconnectTicket {
            room_id: self.room.room_id.clone(),
            player_id: FOUR_SEATS[req_seat],
            last_seen_seq: 0,
            resume_token: req_token,
        };
        let lobby_catchup =
            build_reconnect_catchup(&mut self.room, &lobby_snapshots, &ticket, &self.token_store)
                .map_err(|err| TransportError::ReconnectRejected {
                seat_index: req_seat,
                reason: err.to_string(),
            })?;

        // Build authoritative sync catch-up (checkpoint + redacted delta tail).
        let catchup_pkt = self.coordinator.reconnect_seat(req_seat)?;
        assert_eq!(
            catchup_pkt.envelope.kind,
            SyncEnvelopeKind::ReconnectCatchUp
        );
        verify_commander_packet_redaction(&self.authoritative_seats, req_seat, &catchup_pkt)?;

        let wire_seq = self.alloc_seat_seq(req_seat);
        let framed = FramedPacket::new(
            SERVER_SEAT_ID,
            wire_seq,
            req_ack,
            TransportPayload::SyncFrame(catchup_pkt.clone()),
        )?;
        let wire = encode_frame(&framed)?;
        self.wire_bytes_sent = self.wire_bytes_sent.saturating_add(wire.len() as u64);
        let decoded = decode_frame(&wire)?;
        let TransportPayload::SyncFrame(verified_sync) = decoded.payload else {
            return Err(TransportError::ReconnectRejected {
                seat_index: req_seat,
                reason: "expected SyncFrame".to_owned(),
            });
        };
        verify_commander_packet_redaction(&self.authoritative_seats, req_seat, &verified_sync)?;

        // Reset receiver to catch-up sequence and converge state digest.
        let client = &mut self.clients[req_seat];
        client.connected = true;
        client.receiver.reset_to_ack(wire_seq);
        client.apply_sync_packet(wire_seq, &verified_sync);
        self.frames_delivered = self.frames_delivered.saturating_add(1);

        // Reconnect headless bevy_replicon client app for public table sync parity.
        self.replicon_bridge.connect_client(
            &mut self.server_app,
            &mut self.client_apps[req_seat],
            req_seat,
        )?;
        self.server_app.update();
        let _ = self.replicon_bridge.exchange_with_client(
            &mut self.server_app,
            &mut self.client_apps[req_seat],
            req_seat,
        )?;
        self.client_apps[req_seat].update();

        let expected_digest = self.coordinator.authoritative_checksum();
        let actual_digest = self.clients[req_seat].last_applied_digest;
        if actual_digest != expected_digest {
            return Err(TransportError::StateDesync {
                seat_index: req_seat,
                expected: expected_digest,
                actual: actual_digest,
            });
        }

        Ok((
            lobby_catchup.missed_events.len(),
            verified_sync.delta_ops.len(),
            actual_digest,
        ))
    }

    /// Flushes delayed fault-injector frames and runs NACK-driven retransmission until all connected seats converge.
    pub fn recover_all_seats(&mut self) -> Result<u64, TransportError> {
        let mut retransmitted_now = 0u64;
        for seat_idx in 0..POD_SEAT_COUNT {
            if !self.clients[seat_idx].connected {
                continue;
            }
            let delayed_frames = self.injectors[seat_idx].flush();
            for wire in delayed_frames {
                self.deliver_wire_to_seat(seat_idx, &wire)?;
            }

            let target_seq = self.per_seat_next_seq[seat_idx].saturating_sub(1);
            let mut guard = 0u64;
            while self.clients[seat_idx].receiver.highest_contiguous_ack() < target_seq {
                guard += 1;
                if guard > target_seq.saturating_add(16) {
                    return Err(TransportError::SequenceGap {
                        seat_index: seat_idx,
                        expected: self.clients[seat_idx].receiver.next_expected_seq(),
                        actual: target_seq,
                    });
                }
                let missing_from = self.clients[seat_idx].receiver.next_expected_seq();
                // Emit framed NackRequest from client.
                let nack = FramedPacket::new(
                    u8::try_from(seat_idx).unwrap_or(0),
                    0,
                    missing_from.saturating_sub(1),
                    TransportPayload::NackRequest {
                        seat_index: seat_idx,
                        missing_from_seq: missing_from,
                    },
                )?;
                let nack_wire = encode_frame(&nack)?;
                let _decoded_nack = decode_frame(&nack_wire)?;
                self.wire_bytes_sent = self.wire_bytes_sent.saturating_add(nack_wire.len() as u64);

                let Some(retransmit_wire) =
                    self.retransmit_cache[seat_idx].get(&missing_from).cloned()
                else {
                    return Err(TransportError::SequenceGap {
                        seat_index: seat_idx,
                        expected: missing_from,
                        actual: target_seq,
                    });
                };
                self.retransmits_sent = self.retransmits_sent.saturating_add(1);
                retransmitted_now += 1;
                self.deliver_wire_to_seat(seat_idx, &retransmit_wire)?;
            }
        }
        Ok(retransmitted_now)
    }

    /// Verifies that every connected seat has converged to the exact authoritative checksum and strict seq monotonicity.
    pub fn verify_convergence(&self) -> Result<u64, TransportError> {
        let authoritative = self.coordinator.authoritative_checksum();
        for client in &self.clients {
            if !client.connected {
                continue;
            }
            if !client.has_strictly_monotonic_seqs() {
                return Err(TransportError::SequenceGap {
                    seat_index: client.seat_index,
                    expected: client.last_applied_seq,
                    actual: 0,
                });
            }
            if client.last_applied_digest != authoritative {
                return Err(TransportError::StateDesync {
                    seat_index: client.seat_index,
                    expected: authoritative,
                    actual: client.last_applied_digest,
                });
            }
        }
        Ok(authoritative)
    }

    /// Returns cumulative fault-injector statistics across all 4 seat links.
    #[must_use]
    pub fn aggregate_fault_stats(&self) -> FaultStats {
        let mut total = FaultStats::default();
        for inj in &self.injectors {
            let s = inj.stats();
            total.injected_total = total.injected_total.saturating_add(s.injected_total);
            total.delivered_immediate = total
                .delivered_immediate
                .saturating_add(s.delivered_immediate);
            total.dropped = total.dropped.saturating_add(s.dropped);
            total.duplicated = total.duplicated.saturating_add(s.duplicated);
            total.reordered = total.reordered.saturating_add(s.reordered);
            total.flushed_tail = total.flushed_tail.saturating_add(s.flushed_tail);
        }
        total
    }

    /// Returns total duplicate frames suppressed across all 4 virtual client receivers.
    #[must_use]
    pub fn total_duplicates_suppressed(&self) -> u64 {
        self.clients
            .iter()
            .map(|c| c.receiver.duplicates_suppressed)
            .sum()
    }

    /// Returns total out-of-order frames buffered across all 4 virtual client receivers.
    #[must_use]
    pub fn total_out_of_order_buffered(&self) -> u64 {
        self.clients
            .iter()
            .map(|c| c.receiver.out_of_order_buffered)
            .sum()
    }

    fn dispatch_sync_packets(&mut self, packets: Vec<SyncPacket>) -> Result<usize, TransportError> {
        let mut sent = 0usize;
        for pkt in packets {
            let Some(seat_idx) = pkt.envelope.recipient_seat else {
                continue;
            };
            verify_commander_packet_redaction(&self.authoritative_seats, seat_idx, &pkt)?;
            let wire_seq = self.alloc_seat_seq(seat_idx);
            let ack = self.clients[seat_idx].receiver.highest_contiguous_ack();
            let framed = FramedPacket::new(
                SERVER_SEAT_ID,
                wire_seq,
                ack,
                TransportPayload::SyncFrame(pkt),
            )?;
            let wire = encode_frame(&framed)?;
            self.wire_bytes_sent = self.wire_bytes_sent.saturating_add(wire.len() as u64);
            let _ = self.retransmit_cache[seat_idx].insert(wire_seq, wire.clone());
            sent += 1;

            let arrivals = self.injectors[seat_idx].inject(wire);
            for arrival in arrivals {
                self.deliver_wire_to_seat(seat_idx, &arrival)?;
            }
        }
        Ok(sent)
    }

    fn deliver_wire_to_seat(
        &mut self,
        seat_index: usize,
        wire: &[u8],
    ) -> Result<(), TransportError> {
        let accepted = self.clients[seat_index].receiver.ingest_wire_bytes(wire)?;
        if !accepted {
            return Ok(());
        }
        let ready = self.clients[seat_index].receiver.drain_ready();
        for pkt in ready {
            if let TransportPayload::SyncFrame(sync_pkt) = pkt.payload {
                verify_commander_packet_redaction(
                    &self.authoritative_seats,
                    seat_index,
                    &sync_pkt,
                )?;
                self.clients[seat_index].apply_sync_packet(pkt.header.seq, &sync_pkt);
                self.frames_delivered = self.frames_delivered.saturating_add(1);
            }
        }
        Ok(())
    }

    fn alloc_seat_seq(&mut self, seat_index: usize) -> u64 {
        let seq = self.per_seat_next_seq[seat_index];
        self.per_seat_next_seq[seat_index] = self.per_seat_next_seq[seat_index].saturating_add(1);
        seq
    }
}

fn apply_delta_op_to_mirror(seats: &mut [SeatZoneState], op: &DeltaOp) {
    match op {
        DeltaOp::DrawCard { seat, card } => {
            if let Some(s) = seats.iter_mut().find(|s| s.seat_index == *seat) {
                s.library.retain(|c| c != card);
                s.hand.push(card.clone());
            }
        }
        DeltaOp::CastSpell { seat, card } => {
            if let Some(s) = seats.iter_mut().find(|s| s.seat_index == *seat) {
                s.hand.retain(|c| c != card);
                s.stack.push(card.clone());
            }
        }
        DeltaOp::CastCommander { seat, card } => {
            if let Some(s) = seats.iter_mut().find(|s| s.seat_index == *seat) {
                s.command_zone.retain(|c| c != card);
                s.stack.push(card.clone());
                s.commander_tax = s.commander_tax.saturating_add(2);
            }
        }
        DeltaOp::ResolvePermanent { seat, card } => {
            if let Some(s) = seats.iter_mut().find(|s| s.seat_index == *seat) {
                s.stack.retain(|c| c != card);
                s.battlefield.push(card.clone());
            }
        }
        DeltaOp::DestroyToGraveyard { seat, card } => {
            if let Some(s) = seats.iter_mut().find(|s| s.seat_index == *seat) {
                s.battlefield.retain(|c| c != card);
                s.graveyard.push(card.clone());
            }
        }
        DeltaOp::ExileFaceUp { seat, card } => {
            if let Some(s) = seats.iter_mut().find(|s| s.seat_index == *seat) {
                s.battlefield.retain(|c| c != card);
                s.graveyard.retain(|c| c != card);
                s.exile_face_up.push(card.clone());
            }
        }
        DeltaOp::ExileFaceDown { seat, card } => {
            if let Some(s) = seats.iter_mut().find(|s| s.seat_index == *seat) {
                s.library.retain(|c| c != card);
                s.exile_face_down.push(card.clone());
            }
        }
        DeltaOp::AdjustLife { seat, delta } => {
            if let Some(s) = seats.iter_mut().find(|s| s.seat_index == *seat) {
                s.life = s.life.saturating_add(*delta);
            }
        }
        DeltaOp::AdvanceTurn { .. } => {}
    }
}

/// Authoritative 4-client + server PvPvE Trashy Raccoon betrayal transport harness.
pub struct PvPvEPodTransport {
    /// Authoritative server state holding both 4-seat MTG hands and `PvPvERaidState`.
    pub server: AuthoritativeServerState,
    /// Authoritative `ef-pvpve-betrayal-engine` raid session.
    pub raid: PvPvERaidSession,
    /// Four virtual clients receiving strictly redacted PvPvE frames.
    pub clients: [VirtualClientState; POD_SEAT_COUNT],
    /// Seat designated to execute the covert Trashy Raccoon gambit.
    pub betrayer_seat: PlayerId,
    /// Secret token kept strictly server-side (never transmitted on the wire).
    secret_token: String,
    /// Whether the betrayal has been overtly revealed yet.
    pub is_overt: bool,
    /// Revealed betrayal event once triggered.
    pub overt_event: Option<BetrayalEvent>,
    /// Per-seat outbound sequence counters.
    per_seat_next_seq: [u64; POD_SEAT_COUNT],
    /// Total wire bytes transmitted across all PvPvE frames.
    pub wire_bytes_sent: u64,
    /// Total verified redacted PvPvE frames delivered.
    pub frames_delivered: u64,
}

impl PvPvEPodTransport {
    /// Constructs a 4-seat PvPvE betrayal raid transport and arms a secret Trashy Raccoon plan.
    pub fn new(seed: u64) -> Result<Self, TransportError> {
        let session_id = format!("net-pvpve-{seed:016x}");
        let rule = BetrayalLobbyRule::PvPvEBetrayalEnabled {
            extraction_stash_target: DEFAULT_EXTRACTION_STASH_TARGET,
            max_syndicate_size: 2,
        };
        let mut raid = PvPvERaidSession::new(
            session_id.clone(),
            FOUR_SEATS.to_vec(),
            rule,
            "Stellaron Trash-Lord",
            DEFAULT_BASE_BOSS_HP,
            DEFAULT_SEAT_STARTING_GOLD,
            DEFAULT_INITIAL_TEAM_VAULT,
        )
        .map_err(|err| TransportError::Raid(err.to_string()))?;
        let _ = raid
            .start_boss_fight()
            .map_err(|err| TransportError::Raid(err.to_string()))?;

        let mut server = build_four_seat_commander_server(true);
        let betrayer_idx = usize::try_from(seed % 4).unwrap_or(0);
        let betrayer_seat = FOUR_SEATS[betrayer_idx];
        let heist_span = u64::from(MAX_LOOT_HEIST_PCT - MIN_LOOT_HEIST_PCT + 1);
        let heist_pct =
            MIN_LOOT_HEIST_PCT + u8::try_from((seed.rotate_right(5)) % heist_span).unwrap_or(0);
        let secret_token = derive_secret_token(&session_id, betrayer_seat, seed);
        let plan = BetrayalPlan::new(betrayer_seat, heist_pct, DEFAULT_AHA_ANNOUNCEMENT_CUE)
            .map_err(|err| TransportError::Raid(err.to_string()))?;
        arm_betrayal_plan(&mut raid, plan, secret_token.clone())
            .map_err(|err| TransportError::Raid(err.to_string()))?;

        // Enter covert Trashy Raccoon mode on the server PvPvERaidState.
        let _snap = server
            .execute_client_command(
                betrayer_idx as u64 + 1,
                CommanderNetCommand::SubmitPvPvEAction {
                    seat: betrayer_seat,
                    action: RaccoonAction::EnterCovertRaccoon,
                },
            )
            .map_err(|err| TransportError::NetCommand(err.to_string()))?;

        Ok(Self {
            server,
            raid,
            clients: [
                VirtualClientState::new(0),
                VirtualClientState::new(1),
                VirtualClientState::new(2),
                VirtualClientState::new(3),
            ],
            betrayer_seat,
            secret_token,
            is_overt: false,
            overt_event: None,
            per_seat_next_seq: [1; POD_SEAT_COUNT],
            wire_bytes_sent: 0,
            frames_delivered: 0,
        })
    }

    /// Executes covert skimming by the Trashy Raccoon without leaking role or amount to loyalists.
    pub fn covert_skim(&mut self, amount: u32) -> Result<(), TransportError> {
        let client_id = u64::from(self.betrayer_seat.0);
        let _snap = self
            .server
            .execute_client_command(
                client_id,
                CommanderNetCommand::SubmitPvPvEAction {
                    seat: self.betrayer_seat,
                    action: RaccoonAction::SkimSharedLoot { amount },
                },
            )
            .map_err(|err| TransportError::NetCommand(err.to_string()))?;
        Ok(())
    }

    /// Performs a cooperative boss attack by `seat_index`.
    pub fn coop_attack_boss(
        &mut self,
        seat_index: usize,
        damage: u32,
    ) -> Result<(), TransportError> {
        let _ = self
            .raid
            .contribute_to_vault(FOUR_SEATS[seat_index], 10)
            .map_err(|err| TransportError::Raid(err.to_string()))?;
        let _ = self
            .raid
            .attack_boss(FOUR_SEATS[seat_index], damage)
            .map_err(|err| TransportError::Raid(err.to_string()))?;
        Ok(())
    }

    /// Triggers the overt Trashy Raccoon betrayal across both raid engines.
    pub fn reveal_overt_betrayal(&mut self) -> Result<BetrayalEvent, TransportError> {
        let event =
            trigger_raccoon_betrayal(&mut self.raid, self.betrayer_seat, &self.secret_token)
                .map_err(|err| TransportError::Raid(err.to_string()))?;
        let _snap = self
            .server
            .execute_client_command(
                u64::from(self.betrayer_seat.0),
                CommanderNetCommand::SubmitPvPvEAction {
                    seat: self.betrayer_seat,
                    action: RaccoonAction::TriggerOvertBetrayal {
                        mode: BetrayalMode::SoloHeist,
                    },
                },
            )
            .map_err(|err| TransportError::NetCommand(err.to_string()))?;
        self.is_overt = true;
        self.overt_event = Some(event.clone());
        Ok(event)
    }

    /// Finishes the raid in favor of loyal survivors and returns economy conservation flag.
    pub fn conclude_survivors_win(&mut self) -> Result<bool, TransportError> {
        let loyalists: Vec<PlayerId> = FOUR_SEATS
            .into_iter()
            .filter(|&id| id != self.betrayer_seat)
            .collect();
        let _ = self
            .raid
            .attack_seat(loyalists[0], self.betrayer_seat, 20)
            .map_err(|err| TransportError::Raid(err.to_string()))?;
        let _ = self
            .raid
            .attack_seat(loyalists[1], self.betrayer_seat, 25)
            .map_err(|err| TransportError::Raid(err.to_string()))?;
        let remaining = u32::try_from(self.raid.boss_hp.max(1)).unwrap_or(1);
        let _ = self
            .raid
            .attack_boss(loyalists[2], remaining)
            .map_err(|err| TransportError::Raid(err.to_string()))?;
        let payout =
            settle_raid(&self.raid).map_err(|err| TransportError::Raid(err.to_string()))?;
        Ok(payout.economy_conserved)
    }

    /// Computes the current authoritative raid + table state digest.
    #[must_use]
    pub fn authoritative_digest(&self) -> u64 {
        let table = self.server.build_public_table_state();
        compute_raid_state_digest(&self.raid, &table)
    }

    /// Broadcasts a strictly redacted [`PvPvERaidFramePayload`] to every seat over framed wire bytes.
    pub fn broadcast_redacted_frames(&mut self) -> Result<u64, TransportError> {
        let digest = self.authoritative_digest();
        let seat_hp: BTreeMap<PlayerId, i32> =
            self.raid.seats.iter().map(|(&id, s)| (id, s.hp)).collect();
        let seat_alive: BTreeMap<PlayerId, bool> = self
            .raid
            .seats
            .iter()
            .map(|(&id, s)| (id, s.alive))
            .collect();

        for (seat_idx, &viewer_id) in FOUR_SEATS.iter().enumerate() {
            let snap = self.server.build_seat_snapshot(viewer_id);
            let Some(pvpve_view) = snap.pvpve_view.clone() else {
                return Err(TransportError::Raid("missing pvpve view".to_owned()));
            };
            let payload = PvPvERaidFramePayload {
                session_id: self.raid.session_id.clone(),
                viewer: viewer_id,
                phase: self.raid.phase,
                boss_hp: self.raid.boss_hp,
                boss_max_hp: self.raid.boss_max_hp,
                team_vault_gold: self.raid.team_vault_gold,
                bounty_escrow_gold: self.raid.bounty_escrow_gold,
                seat_hp: seat_hp.clone(),
                seat_alive: seat_alive.clone(),
                active_betrayer: self.is_overt.then_some(self.betrayer_seat),
                overt_betrayal_event: self.overt_event.clone(),
                emitted_cues: self.raid.emitted_cues.clone(),
                pvpve_view,
                seat_snapshot: snap,
                state_digest: digest,
            };

            let wire_seq = self.per_seat_next_seq[seat_idx];
            self.per_seat_next_seq[seat_idx] = wire_seq.saturating_add(1);
            let ack = self.clients[seat_idx].receiver.highest_contiguous_ack();
            let framed = FramedPacket::new(
                SERVER_SEAT_ID,
                wire_seq,
                ack,
                TransportPayload::PvPvERaidFrame(Box::new(payload)),
            )?;
            let wire = encode_frame(&framed)?;
            self.wire_bytes_sent = self.wire_bytes_sent.saturating_add(wire.len() as u64);

            // Decode and run strict hidden-role + secret-token + hand-redaction checks.
            let decoded = decode_frame(&wire)?;
            let TransportPayload::PvPvERaidFrame(decoded_payload) = decoded.payload else {
                return Err(TransportError::CodecJson(
                    "expected PvPvERaidFrame payload".to_owned(),
                ));
            };
            verify_pvpve_frame_redaction(
                seat_idx,
                self.betrayer_seat,
                self.is_overt,
                &self.secret_token,
                &wire,
                &decoded_payload,
            )?;

            if self.clients[seat_idx].receiver.ingest_packet(FramedPacket {
                header: decoded.header,
                payload: TransportPayload::PvPvERaidFrame(decoded_payload),
            }) {
                for ready in self.clients[seat_idx].receiver.drain_ready() {
                    if let TransportPayload::PvPvERaidFrame(frame) = ready.payload {
                        self.clients[seat_idx].apply_raid_frame(ready.header.seq, *frame);
                        self.frames_delivered = self.frames_delivered.saturating_add(1);
                    }
                }
            }
        }
        Ok(digest)
    }

    /// Exposes the header helper for verifying packet headers directly in integration tests.
    #[must_use]
    pub fn last_frame_header(&self, seat_index: usize) -> PacketHeader {
        PacketHeader {
            protocol_version: crate::codec::PROTOCOL_VERSION,
            seat_id: SERVER_SEAT_ID,
            channel_id: crate::codec::CHANNEL_PVPVE,
            seq: self.clients[seat_index].last_applied_seq,
            ack: self.clients[seat_index].receiver.highest_contiguous_ack(),
            payload_len: 0,
            checksum: 0,
        }
    }
}
