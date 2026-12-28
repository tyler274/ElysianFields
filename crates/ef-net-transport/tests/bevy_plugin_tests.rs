#![cfg(feature = "bevy-plugin")]

use bevy::MinimalPlugins;
use bevy::app::{App, PluginGroup, PostUpdate};
use bevy::ecs::message::Messages;
use bevy::state::app::StatesPlugin;
use bevy_replicon::prelude::*;
use bevy_replicon::server::ServerPlugin;
use bevy_replicon::shared::backend::client_messages::ClientMessages;
use bevy_replicon::shared::backend::connected_client::ConnectedClient;
use bevy_replicon::shared::backend::server_messages::ServerMessages;
use ef_net_transport::{
    CHANNEL_REPLICON, EfntFrameDecodeResult, EfntInboundFrame, EfntOutboundFrame,
    EfntRepliconBridgeResource, FramedPacket, NetTransportRepliconBevyPlugin, SERVER_SEAT_ID,
    TransportPayload, decode_frame, encode_frame,
};

fn build_server_app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        RepliconPlugins.set(ServerPlugin::new(PostUpdate)),
        NetTransportRepliconBevyPlugin::server(),
    ));
    app.finish();
    app
}

fn build_client_app(seat_index: usize) -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        RepliconPlugins.set(ServerPlugin::new(PostUpdate)),
        NetTransportRepliconBevyPlugin::client(seat_index),
    ));
    app.finish();
    app
}

#[test]
fn replicon_bridge_frames_server_and_client_messages_and_rejects_corrupt_bytes() {
    let mut server = build_server_app();
    let mut client = build_client_app(0);

    let client_entity = server
        .world_mut()
        .spawn(ConnectedClient { max_size: 1200 })
        .id();
    server
        .world_mut()
        .resource_mut::<EfntRepliconBridgeResource>()
        .register_seat_entity(0, client_entity);

    // Queue a raw client replicon message and pump PostUpdate -> EFNT outbound frame.
    client
        .world_mut()
        .resource_mut::<ClientMessages>()
        .send(0usize, b"hello-replicon-server".to_vec());
    client.update();

    let outbound_frames: Vec<EfntOutboundFrame> = client
        .world_mut()
        .resource_mut::<Messages<EfntOutboundFrame>>()
        .drain()
        .collect();
    assert_eq!(outbound_frames.len(), 1);
    assert_eq!(outbound_frames[0].seat_id, 0);
    assert_eq!(outbound_frames[0].channel_id, CHANNEL_REPLICON);
    assert_eq!(outbound_frames[0].seq, 1);

    // Feed valid frame + corrupt frame into server.
    server.world_mut().write_message(EfntInboundFrame {
        raw_bytes: outbound_frames[0].wire_bytes.clone(),
    });
    server.world_mut().write_message(EfntInboundFrame {
        raw_bytes: b"BAD!".to_vec(),
    });
    server.update();

    let server_res = server.world().resource::<EfntRepliconBridgeResource>();
    assert_eq!(server_res.stats.frames_received, 1);
    assert_eq!(server_res.invalid_frames_rejected, 1);
    assert!(server_res.last_error.is_some());

    let results: Vec<EfntFrameDecodeResult> = server
        .world_mut()
        .resource_mut::<Messages<EfntFrameDecodeResult>>()
        .drain()
        .collect();
    assert!(results.iter().any(|r| matches!(
        r,
        EfntFrameDecodeResult::RepliconDelivered {
            seat_id: 0,
            seq: 1,
            ..
        }
    )));
    assert!(
        results
            .iter()
            .any(|r| matches!(r, EfntFrameDecodeResult::Rejected { .. }))
    );

    let received_on_server: Vec<_> = server
        .world_mut()
        .resource_mut::<ServerMessages>()
        .drain_received(0usize)
        .collect();
    assert_eq!(received_on_server.len(), 1);
    assert_eq!(received_on_server[0].0, client_entity);
    assert_eq!(received_on_server[0].1.as_ref(), b"hello-replicon-server");

    // Verify server -> client framing roundtrip via EFNT packet.
    let srv_pkt = FramedPacket::new(
        SERVER_SEAT_ID,
        1,
        1,
        TransportPayload::RepliconBytes {
            replicon_channel: 0,
            bytes: b"welcome-seat-0".to_vec(),
        },
    )
    .expect("build server frame");
    let wire = encode_frame(&srv_pkt).expect("encode server frame");
    let decoded = decode_frame(&wire).expect("decode server frame");
    assert_eq!(decoded, srv_pkt);

    client
        .world_mut()
        .write_message(EfntInboundFrame { raw_bytes: wire });
    client.update();

    let received_on_client: Vec<_> = client
        .world_mut()
        .resource_mut::<ClientMessages>()
        .drain_received(0usize)
        .collect();
    assert_eq!(received_on_client.len(), 1);
    assert_eq!(received_on_client[0].as_ref(), b"welcome-seat-0");
}

#[test]
fn bridge_reorders_out_of_order_control_frames() {
    let mut server = build_server_app();

    let pkt2 = FramedPacket::new(
        1,
        2,
        0,
        TransportPayload::Ack {
            seat_index: 1,
            acked_seq: 0,
            state_digest: 22,
        },
    )
    .expect("pkt2");
    let pkt1 = FramedPacket::new(
        1,
        1,
        0,
        TransportPayload::Ack {
            seat_index: 1,
            acked_seq: 0,
            state_digest: 11,
        },
    )
    .expect("pkt1");

    // Deliver seq 2 before seq 1 -> buffered until seq 1 arrives.
    server.world_mut().write_message(EfntInboundFrame {
        raw_bytes: encode_frame(&pkt2).expect("encode pkt2"),
    });
    server.update();
    assert_eq!(
        server
            .world()
            .resource::<EfntRepliconBridgeResource>()
            .control_frames_received,
        0
    );

    server.world_mut().write_message(EfntInboundFrame {
        raw_bytes: encode_frame(&pkt1).expect("encode pkt1"),
    });
    server.update();
    assert_eq!(
        server
            .world()
            .resource::<EfntRepliconBridgeResource>()
            .control_frames_received,
        2
    );

    let seqs: Vec<u64> = server
        .world_mut()
        .resource_mut::<Messages<EfntFrameDecodeResult>>()
        .drain()
        .filter_map(|r| match r {
            EfntFrameDecodeResult::ControlOrSync { packet } => Some(packet.header.seq),
            _ => None,
        })
        .collect();
    assert_eq!(seqs, vec![1, 2]);
}
