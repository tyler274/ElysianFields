//! Opt-in Bevy `0.20.1` + `bevy_replicon 0.45.11` EFNT frame bridge plugin.
//!
//! Wires `bevy_replicon` `ServerMessages` / `ClientMessages` directly through
//! length-prefixed `EFNT` [`FramedPacket`] encoding/decoding, strict fail-closed
//! checksum/header validation, [`ReorderReceiver`] sequencing, and optional
//! [`FaultInjector`] chaos simulation.

use bevy::app::{App, Plugin, PostUpdate, PreUpdate};
use bevy::ecs::entity::Entity;
use bevy::ecs::message::{Message, MessageReader, MessageWriter};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Res, ResMut};
use bevy_replicon::client::ClientSystems;
use bevy_replicon::server::ServerSystems;
use bevy_replicon::shared::backend::client_messages::ClientMessages;
use bevy_replicon::shared::backend::server_messages::ServerMessages;

use crate::codec::{
    FramedPacket, POD_SEAT_COUNT, SERVER_SEAT_ID, TransportError, TransportPayload, decode_frame,
    encode_frame,
};
use crate::fault::{FaultConfig, FaultInjector, ReorderReceiver};
use crate::pod::RepliconBridgeStats;

/// Default maximum inbound EFNT frames processed per simulation tick.
pub const DEFAULT_MAX_FRAMES_PER_TICK: usize = 256;

/// Role fulfilled by an app mounting [`NetTransportRepliconBevyPlugin`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EfntTransportRole {
    /// Authoritative pod server framing `ServerMessages` and dispatching `ClientMessages`.
    Server,
    /// Client seat (`0..4`) framing `ClientMessages` and ingesting `ServerMessages`.
    Client {
        /// Zero-based pod seat index (`0..POD_SEAT_COUNT`).
        seat_index: usize,
    },
}

/// Ordered schedule sets registered by [`NetTransportRepliconBevyPlugin`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EfntTransportSystemSet {
    /// Decode inbound `EFNT` wire frames and inject `bevy_replicon` payloads.
    ReceiveFrames,
    /// Drain pending `bevy_replicon` payloads and emit `EFNT` wire frames.
    SendFrames,
}

/// Configuration resource governing [`NetTransportRepliconBevyPlugin`].
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct EfntBridgeConfig {
    /// Server or client seat role.
    pub role: EfntTransportRole,
    /// Deterministic fault profile applied to outbound wire frames (`FaultConfig::clean()` default).
    pub fault_config: FaultConfig,
    /// Seed for the outbound [`FaultInjector`].
    pub fault_seed: u64,
    /// Hard cap on inbound frames decoded per tick.
    pub max_frames_per_tick: usize,
}

impl EfntBridgeConfig {
    /// Default authoritative server configuration with lossless clean transport.
    #[must_use]
    pub const fn server() -> Self {
        Self {
            role: EfntTransportRole::Server,
            fault_config: FaultConfig::clean(),
            fault_seed: 0,
            max_frames_per_tick: DEFAULT_MAX_FRAMES_PER_TICK,
        }
    }

    /// Default client seat configuration with lossless clean transport.
    #[must_use]
    pub const fn client(seat_index: usize) -> Self {
        Self {
            role: EfntTransportRole::Client { seat_index },
            fault_config: FaultConfig::clean(),
            fault_seed: seat_index as u64,
            max_frames_per_tick: DEFAULT_MAX_FRAMES_PER_TICK,
        }
    }
}

/// Raw length-prefixed `EFNT` wire frame pushed into the bridge from a socket or loopback.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct EfntInboundFrame {
    /// Exact encoded wire frame bytes (`EFNT` header + JSON payload).
    pub raw_bytes: Vec<u8>,
}

/// Encoded `EFNT` wire frame emitted by the bridge for transmission by an external transport.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct EfntOutboundFrame {
    /// Target/origin pod seat (`0..=3`) or [`SERVER_SEAT_ID`] (`0xFF`).
    pub seat_id: u8,
    /// Wire channel ID (`CHANNEL_*`).
    pub channel_id: u8,
    /// Monotonic sequence number stamped into the header.
    pub seq: u64,
    /// Encoded wire bytes ready for socket send.
    pub wire_bytes: Vec<u8>,
}

/// Outcome emitted when an inbound `EFNT` frame is decoded or rejected fail-closed.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub enum EfntFrameDecodeResult {
    /// Valid `bevy_replicon` bytes delivered into `ServerMessages` or `ClientMessages`.
    RepliconDelivered {
        /// Origin/target seat ID.
        seat_id: u8,
        /// Sequence number from the validated header.
        seq: u64,
        /// `bevy_replicon` logical channel identifier.
        replicon_channel: usize,
        /// Payload byte length.
        byte_len: usize,
    },
    /// Valid non-replicon `EFNT` packet surfaced to game/lobby systems.
    ControlOrSync {
        /// Decoded validated packet.
        packet: Box<FramedPacket>,
    },
    /// Invalid or corrupt frame rejected fail-closed.
    Rejected {
        /// Typed diagnostic reason.
        reason: String,
    },
}

/// Runtime state and counters for [`NetTransportRepliconBevyPlugin`].
#[derive(Resource, Debug, Clone)]
pub struct EfntRepliconBridgeResource {
    /// Cumulative frame and byte counters.
    pub stats: RepliconBridgeStats,
    /// Ordered duplicate-suppressing receiver.
    pub receiver: ReorderReceiver,
    /// Optional deterministic fault injector for outbound frames.
    pub injector: FaultInjector,
    /// Mapping from pod seat index (`0..4`) to authoritative `bevy_replicon` client entity.
    pub seat_entities: [Option<Entity>; POD_SEAT_COUNT],
    /// Count of corrupt/invalid inbound frames rejected fail-closed.
    pub invalid_frames_rejected: u64,
    /// Count of non-replicon control/sync/pvpve frames surfaced.
    pub control_frames_received: u64,
    /// Last decode or encode error observed by the bridge.
    pub last_error: Option<String>,
}

impl EfntRepliconBridgeResource {
    /// Creates a new bridge resource configured from `config`.
    #[must_use]
    pub const fn new(config: &EfntBridgeConfig) -> Self {
        Self {
            stats: RepliconBridgeStats {
                frames_sent: 0,
                frames_received: 0,
                bytes_encoded: 0,
                bytes_decoded: 0,
                next_seq: 1,
            },
            receiver: ReorderReceiver::new(),
            injector: FaultInjector::new(config.fault_seed, config.fault_config),
            seat_entities: [None; POD_SEAT_COUNT],
            invalid_frames_rejected: 0,
            control_frames_received: 0,
            last_error: None,
        }
    }

    /// Associates a pod seat index (`0..4`) with its `bevy_replicon` `ConnectedClient` entity.
    pub fn register_seat_entity(&mut self, seat_index: usize, entity: Entity) {
        if let Some(slot) = self.seat_entities.get_mut(seat_index) {
            *slot = Some(entity);
        }
    }

    /// Clears the entity registered for `seat_index`.
    pub fn unregister_seat_entity(&mut self, seat_index: usize) {
        if let Some(slot) = self.seat_entities.get_mut(seat_index) {
            *slot = None;
        }
    }

    /// Resolves the registered `Entity` for `seat_id` (returns `None` for out-of-range or server).
    #[must_use]
    pub fn entity_for_seat(&self, seat_id: u8) -> Option<Entity> {
        self.seat_entities
            .get(usize::from(seat_id))
            .copied()
            .flatten()
    }

    /// Resolves the pod seat index matching a `bevy_replicon` `ConnectedClient` entity.
    #[must_use]
    pub fn seat_for_entity(&self, entity: Entity) -> Option<u8> {
        self.seat_entities
            .iter()
            .position(|slot| *slot == Some(entity))
            .and_then(|idx| u8::try_from(idx).ok())
    }

    const fn alloc_seq(&mut self) -> u64 {
        let seq = self.stats.next_seq;
        self.stats.next_seq = self.stats.next_seq.saturating_add(1);
        seq
    }
}

/// Bevy `0.20.1` plugin bridging `bevy_replicon 0.45.11` message queues over `EFNT` frames.
#[derive(Debug, Clone, Copy)]
pub struct NetTransportRepliconBevyPlugin {
    /// Bridge role and fault/throughput configuration.
    pub config: EfntBridgeConfig,
}

impl Default for NetTransportRepliconBevyPlugin {
    fn default() -> Self {
        Self::server()
    }
}

impl NetTransportRepliconBevyPlugin {
    /// Constructs a plugin configured as the authoritative pod server.
    #[must_use]
    pub const fn server() -> Self {
        Self {
            config: EfntBridgeConfig::server(),
        }
    }

    /// Constructs a plugin configured as client `seat_index` (`0..4`).
    #[must_use]
    pub const fn client(seat_index: usize) -> Self {
        Self {
            config: EfntBridgeConfig::client(seat_index),
        }
    }

    /// Constructs a plugin from an explicit [`EfntBridgeConfig`].
    #[must_use]
    pub const fn with_config(config: EfntBridgeConfig) -> Self {
        Self { config }
    }
}

impl Plugin for NetTransportRepliconBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<EfntBridgeConfig>() {
            app.insert_resource(self.config);
        }
        if !app
            .world()
            .contains_resource::<EfntRepliconBridgeResource>()
        {
            app.insert_resource(EfntRepliconBridgeResource::new(&self.config));
        }

        app.add_message::<EfntInboundFrame>()
            .add_message::<EfntOutboundFrame>()
            .add_message::<EfntFrameDecodeResult>();

        match self.config.role {
            EfntTransportRole::Server => {
                app.add_systems(
                    PreUpdate,
                    receive_efnt_frames
                        .in_set(EfntTransportSystemSet::ReceiveFrames)
                        .in_set(ServerSystems::ReceivePackets),
                )
                .add_systems(
                    PostUpdate,
                    send_efnt_frames
                        .in_set(EfntTransportSystemSet::SendFrames)
                        .in_set(ServerSystems::SendPackets),
                );
            }
            EfntTransportRole::Client { .. } => {
                app.add_systems(
                    PreUpdate,
                    receive_efnt_frames
                        .in_set(EfntTransportSystemSet::ReceiveFrames)
                        .in_set(ClientSystems::ReceivePackets),
                )
                .add_systems(
                    PostUpdate,
                    send_efnt_frames
                        .in_set(EfntTransportSystemSet::SendFrames)
                        .in_set(ClientSystems::SendPackets),
                );
            }
        }
    }
}

fn receive_efnt_frames(
    config: Res<EfntBridgeConfig>,
    mut bridge: ResMut<EfntRepliconBridgeResource>,
    mut inbound: MessageReader<EfntInboundFrame>,
    mut results: MessageWriter<EfntFrameDecodeResult>,
    mut server_messages: Option<ResMut<ServerMessages>>,
    mut client_messages: Option<ResMut<ClientMessages>>,
) {
    let cap = config.max_frames_per_tick.max(1);
    for frame in inbound.read().take(cap) {
        let packet = match decode_frame(&frame.raw_bytes) {
            Ok(pkt) => {
                bridge.stats.frames_received = bridge.stats.frames_received.saturating_add(1);
                bridge.stats.bytes_decoded = bridge
                    .stats
                    .bytes_decoded
                    .saturating_add(frame.raw_bytes.len() as u64);
                pkt
            }
            Err(err) => {
                bridge.invalid_frames_rejected = bridge.invalid_frames_rejected.saturating_add(1);
                bridge.last_error = Some(err.to_string());
                results.write(EfntFrameDecodeResult::Rejected {
                    reason: err.to_string(),
                });
                continue;
            }
        };

        let _ = bridge.receiver.ingest_packet(packet);
    }

    for ready in bridge.receiver.drain_ready() {
        let seat_id = ready.header.seat_id;
        let seq = ready.header.seq;
        match ready.payload {
            TransportPayload::RepliconBytes {
                replicon_channel,
                bytes,
            } => {
                let byte_len = bytes.len();
                match config.role {
                    EfntTransportRole::Server => {
                        if let (Some(entity), Some(srv_msgs)) =
                            (bridge.entity_for_seat(seat_id), server_messages.as_mut())
                        {
                            srv_msgs.insert_received(entity, replicon_channel, bytes);
                            results.write(EfntFrameDecodeResult::RepliconDelivered {
                                seat_id,
                                seq,
                                replicon_channel,
                                byte_len,
                            });
                        } else {
                            let reason =
                                format!("unregistered server entity for EFNT seat_id={seat_id}");
                            bridge.last_error = Some(reason.clone());
                            results.write(EfntFrameDecodeResult::Rejected { reason });
                        }
                    }
                    EfntTransportRole::Client { .. } => {
                        if let Some(cli_msgs) = client_messages.as_mut() {
                            cli_msgs.insert_received(replicon_channel, bytes);
                            results.write(EfntFrameDecodeResult::RepliconDelivered {
                                seat_id,
                                seq,
                                replicon_channel,
                                byte_len,
                            });
                        } else {
                            let reason =
                                "ClientMessages resource missing on client bridge".to_owned();
                            bridge.last_error = Some(reason.clone());
                            results.write(EfntFrameDecodeResult::Rejected { reason });
                        }
                    }
                }
            }
            _ => {
                bridge.control_frames_received = bridge.control_frames_received.saturating_add(1);
                results.write(EfntFrameDecodeResult::ControlOrSync {
                    packet: Box::new(ready),
                });
            }
        }
    }
}

fn send_efnt_frames(
    config: Res<EfntBridgeConfig>,
    mut bridge: ResMut<EfntRepliconBridgeResource>,
    mut outbound: MessageWriter<EfntOutboundFrame>,
    server_messages: Option<ResMut<ServerMessages>>,
    client_messages: Option<ResMut<ClientMessages>>,
) {
    match config.role {
        EfntTransportRole::Server => {
            let Some(mut srv_msgs) = server_messages else {
                return;
            };
            let mut drained = Vec::new();
            srv_msgs.retain_sent(|(entity, channel_id, msg_bytes)| {
                drained.push((*entity, *channel_id, msg_bytes.to_vec()));
                false
            });
            for (entity, replicon_channel, bytes) in drained {
                let seat_id = bridge.seat_for_entity(entity).unwrap_or(SERVER_SEAT_ID);
                emit_replicon_frame(&mut bridge, &mut outbound, seat_id, replicon_channel, bytes);
            }
        }
        EfntTransportRole::Client { seat_index } => {
            let Some(mut cli_msgs) = client_messages else {
                return;
            };
            let seat_id = u8::try_from(seat_index).unwrap_or(0);
            let drained: Vec<_> = cli_msgs.drain_sent().collect();
            for (replicon_channel, msg_bytes) in drained {
                emit_replicon_frame(
                    &mut bridge,
                    &mut outbound,
                    seat_id,
                    replicon_channel,
                    msg_bytes.to_vec(),
                );
            }
        }
    }
}

fn emit_replicon_frame(
    bridge: &mut EfntRepliconBridgeResource,
    outbound: &mut MessageWriter<EfntOutboundFrame>,
    seat_id: u8,
    replicon_channel: usize,
    bytes: Vec<u8>,
) {
    let seq = bridge.alloc_seq();
    let ack = bridge.receiver.highest_contiguous_ack();
    let packet_result: Result<FramedPacket, TransportError> = FramedPacket::new(
        seat_id,
        seq,
        ack,
        TransportPayload::RepliconBytes {
            replicon_channel,
            bytes,
        },
    );
    let packet = match packet_result {
        Ok(pkt) => pkt,
        Err(err) => {
            bridge.last_error = Some(err.to_string());
            return;
        }
    };
    let channel_id = packet.header.channel_id;
    let wire_bytes = match encode_frame(&packet) {
        Ok(w) => w,
        Err(err) => {
            bridge.last_error = Some(err.to_string());
            return;
        }
    };
    bridge.stats.frames_sent = bridge.stats.frames_sent.saturating_add(1);
    bridge.stats.bytes_encoded = bridge
        .stats
        .bytes_encoded
        .saturating_add(wire_bytes.len() as u64);

    for delivered in bridge.injector.inject(wire_bytes) {
        outbound.write(EfntOutboundFrame {
            seat_id,
            channel_id,
            seq,
            wire_bytes: delivered,
        });
    }
}
