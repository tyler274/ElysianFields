//! End-to-end 4-player loopback TCP Commander rules, hidden-info redaction, reconnect,
//! and headless Arena GUI interaction verification suite.

#![forbid(unsafe_code)]

pub mod adapter;
pub mod error;
pub mod harness;
pub mod projection;
pub mod showcase;

pub use adapter::{
    GroundTruthZones, SessionAuditHandle, SessionPodAdapter, SetupHook, deck_wire_id,
    parse_deck_id, player_to_wire_seat, wire_seat_to_player,
};
pub use error::E2eError;
pub use harness::{
    DEFAULT_E2E_MAX_PAYLOAD_BYTES, DEFAULT_E2E_TIMEOUT, HarnessConfig, LoopbackPodHarness,
    RedactionAuditReport, SeatClient,
};
pub use projection::{
    apply_lobby_to_gui_state, apply_snapshot_to_gui_state, intent_to_client_command, project_lobby,
    project_match_summary, project_mulligan, project_table_view,
};
pub use showcase::{
    ArenaGuiE2eShowcaseReport, SHOWCASE_SEED, run_arena_gui_e2e_showcase,
    run_arena_gui_e2e_showcase_json,
};
