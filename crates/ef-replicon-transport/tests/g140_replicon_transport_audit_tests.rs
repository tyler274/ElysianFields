#![forbid(unsafe_code)]
//! Regression tests for client label sanitization, duplicate WebSocket
//! `Connected` handling, and auth/seat-binding hardening in `ef-replicon-transport`.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use bevy::prelude::*;
use bevy_replicon::prelude::*;
use ef_replicon_transport::auth::{MAX_CLIENT_LABEL_BYTES, sanitize_client_label};
use ef_replicon_transport::{
    AuthError, AuthPolicy, AuthTable, EfRepliconTcpServerPlugin, TcpServerConfig, TcpServerHandle,
    TransportError, WebSocketFrameTransport, WsConnId, WsInboundFrame,
};

#[test]
fn sanitize_client_label_strips_controls_bidi_and_truncates_utf8_safely() {
    let hostile = "  Stelle\r\n\u{202E}\u{200B}\u{FEFF}\x1b[31m  ";
    let clean = sanitize_client_label(hostile);
    assert_eq!(clean, "Stelle[31m");

    let long_utf8 = "e\u{0301}".repeat(200);
    let capped = sanitize_client_label(&long_utf8);
    assert!(capped.len() <= MAX_CLIENT_LABEL_BYTES);
    assert!(std::str::from_utf8(capped.as_bytes()).is_ok());

    let mut app = App::new();
    let entity = app.world_mut().spawn_empty().id();
    let mut table = AuthTable::new(4, AuthPolicy::OpenUnique);
    let binding = table
        .bind_client("tok-alpha", Some(0), hostile.to_owned(), entity)
        .expect("bind succeeds");
    assert_eq!(binding.label, "Stelle[31m");
}

#[test]
fn auth_table_rejects_duplicate_token_even_when_seat_disconnected() {
    let mut app = App::new();
    let e1 = app.world_mut().spawn_empty().id();
    let e2 = app.world_mut().spawn_empty().id();
    let mut table = AuthTable::new(4, AuthPolicy::OpenUnique);

    let b1 = table
        .bind_client("tok-secret", None, "Alice".to_owned(), e1)
        .expect("initial bind");
    let _ = table.disconnect_entity(e1);

    let err = table
        .bind_client("tok-secret", None, "Impostor".to_owned(), e2)
        .expect_err("reusing disconnected binding token must fail");
    assert_eq!(err, AuthError::DuplicateActiveToken { seat: b1.seat });

    // Active-session hijack via reconnect token is rejected.
    let re = table
        .reconnect_client(b1.reconnect_token.as_str(), e2)
        .expect("valid reconnect");
    assert_eq!(re.seat, b1.seat);
    let hijack = table.reconnect_client(b1.reconnect_token.as_str(), e1);
    assert_eq!(hijack, Err(AuthError::SeatStillConnected { seat: b1.seat }));
}

struct ScriptedWsTransport {
    inbound: Arc<Mutex<VecDeque<WsInboundFrame>>>,
}

impl WebSocketFrameTransport for ScriptedWsTransport {
    fn poll_inbound(&mut self) -> Result<Vec<WsInboundFrame>, TransportError> {
        let mut g = self.inbound.lock().unwrap_or_else(|e| e.into_inner());
        Ok(g.drain(..).collect())
    }

    fn send_frame(&mut self, _conn_id: WsConnId, _payload: Vec<u8>) -> Result<(), TransportError> {
        Ok(())
    }

    fn close_conn(&mut self, _conn_id: WsConnId, _reason: &str) -> Result<(), TransportError> {
        Ok(())
    }

    fn is_open(&self, _conn_id: WsConnId) -> bool {
        true
    }
}

#[test]
fn server_ignores_duplicate_ws_connected_without_orphaning_connection() {
    let inbound = Arc::new(Mutex::new(VecDeque::from([
        WsInboundFrame::Connected {
            conn_id: WsConnId(7),
        },
        WsInboundFrame::Connected {
            conn_id: WsConnId(7),
        },
    ])));

    let mut cfg = TcpServerConfig::new("127.0.0.1:0".parse().expect("valid addr"));
    cfg.max_connections = 1;

    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        bevy::state::app::StatesPlugin,
        RepliconPlugins.build().disable::<ClientPlugin>(),
        EfRepliconTcpServerPlugin::with_config(cfg),
    ));
    app.world_mut()
        .resource_mut::<TcpServerHandle>()
        .attach_ws_transport(Box::new(ScriptedWsTransport {
            inbound: Arc::clone(&inbound),
        }));

    app.update();
    assert!(app.world().resource::<TcpServerHandle>().is_running());
    // Duplicate Connected must not increment auth_rejects (which max_connections would emit).
    assert_eq!(
        app.world()
            .resource::<ef_replicon_transport::TransportStats>()
            .auth_rejects,
        0
    );
}
