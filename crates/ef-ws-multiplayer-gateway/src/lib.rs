//! Pure-Rust RFC 6455 WebSocket-to-TCP multiplayer gateway and hardened static
//! WASM web bundle server enabling browser clients and native desktop clients
//! to play together in the same `DedicatedCommanderServer` room.

#![forbid(unsafe_code)]

pub mod ai_inference_proxy;
pub mod crypto;
pub mod error;
pub mod gateway;
pub mod http;
pub mod mechanics_relay;
pub mod privacy_and_replay_guard;
#[cfg(feature = "bevy-replicon-plugin")]
pub mod replicon_plugin;
pub mod showcase;
pub mod ws;

pub use ai_inference_proxy::{
    AiBackendAvailability, AiBackendKind, AiProxyDecision, AiProxyError, AiProxyRequest,
    DEFAULT_MAX_AI_REQUESTS_PER_WINDOW, DEFAULT_MAX_AI_TOKENS_PER_WINDOW, MAX_AI_PROMPT_BYTES,
    PROXY_SPOILER_BOOK_5A_INDEX, PROXY_SPOILER_MARKER, SeatAiBudgetState,
    contains_secret_like_material, process_ai_proxy_exchange, scrub_proxy_spoiler,
    select_ai_backend, try_consume_ai_budget_pure,
};
pub use crypto::{WS_GUID, base64_encode, compute_websocket_accept, sha1_digest};
pub use error::GatewayError;
pub use gateway::{
    DEFAULT_IO_TIMEOUT, DEFAULT_MAX_WS_CLIENTS, DEFAULT_POLL_INTERVAL, WsGatewayConfig,
    WsMultiplayerGateway,
};
pub use http::{
    COEP_HEADER, COOP_HEADER, DEFAULT_DOWNLOADS_BASE_URL, DownloadArtifact, DownloadsManifest,
    GATEWAY_CSP_HEADER, HttpRequest, HttpResponse, MAX_HTTP_HEADER_BYTES, NOSNIFF_HEADER,
    ResolvedStaticFile, StaticResolveError, build_downloads_html, build_downloads_manifest,
    build_downloads_manifest_json, build_health_json, build_ready_json, content_type_for_extension,
    parse_http_request, resolve_static_file, security_headers, validate_download_base_url,
};
pub use mechanics_relay::{
    RelayedMechanicsFrame, RelayedPodProjection, project_mechanics_for_recipient,
    verify_reconnect_frame_parity,
};
pub use privacy_and_replay_guard::{
    DEFAULT_MAX_FORWARD_SEQ_JUMP, DecklistVisibility, GATEWAY_FALLBACK_NARRATOR_UUID,
    GATEWAY_REPLAY_WINDOW_SIZE, GatewayDecklistFrame, GatewayDialogueVoiceMeta,
    GatewayVoiceProfile, RedactedGatewayDecklistFrame, SeatReplayWindow, SeatSeqDecision,
    can_view_decklist_payload, ct_eq_bytes, gateway_privacy_digest_hex, is_valid_uuid_syntax,
    redact_gateway_decklist_frame, sanitize_relayed_voice_meta,
};
#[cfg(feature = "bevy-replicon-plugin")]
pub use replicon_plugin::{
    BoundedWsGatewayTransport, WsGatewayRepliconAdapter, WsGatewayRepliconConfig,
    WsGatewayRepliconMetrics, WsGatewayRepliconPlugin, build_ws_gateway_replicon_app,
    sync_ws_gateway_metrics,
};
pub use showcase::{
    WsGatewayShowcaseReport, showcase_ws_multiplayer_gateway, showcase_ws_multiplayer_gateway_json,
};
pub use ws::{
    MAX_CONTROL_PAYLOAD_BYTES, MAX_WS_FRAME_BYTES, WS_CLOSE_GOING_AWAY, WS_CLOSE_MESSAGE_TOO_BIG,
    WS_CLOSE_NORMAL, WS_CLOSE_PROTOCOL_ERROR, WsFrame, WsFrameError, WsOpcode, WsOriginPolicy,
    WsUpgradeError, encode_close_payload, encode_ws_frame, normalize_origin, try_pop_ws_frame,
    validate_ws_upgrade, validate_ws_upgrade_with_policy, write_ws_frame,
};
