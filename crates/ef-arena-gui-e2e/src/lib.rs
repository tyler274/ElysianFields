//! End-to-end 4-player loopback TCP Commander rules, hidden-info redaction, reconnect,
//! and headless Arena GUI interaction verification suite.

#![forbid(unsafe_code)]

pub mod adapter;
pub mod complex_board_e2e_qa;
pub mod e2e_step_and_assertion_bounds;
pub mod error;
pub mod harness;
pub mod projection;
pub mod showcase;

pub use adapter::{
    GroundTruthZones, SessionAuditHandle, SessionPodAdapter, SetupHook, deck_wire_id,
    parse_deck_id, player_to_wire_seat, wire_seat_to_player,
};
pub use complex_board_e2e_qa::{
    COMPLEX_BOARD_E2E_SEED, CanonicalSeatParityRow, ComplexBoardE2eQaReport,
    extract_canonical_seat_rows, run_complex_board_e2e_qa, seat_has_interactive_legal_action,
};
pub use e2e_step_and_assertion_bounds::{
    DEFAULT_E2E_STEP_CAP, E2E_BOUNDS_KANI_HARNESS_COUNT, E2eAssertionAccounting,
    E2eAssertionOutcome, E2eBoundsError, MAX_E2E_STEPS, MIN_E2E_STEPS, advance_e2e_step_pure,
    clamp_e2e_step_cap_pure,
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
