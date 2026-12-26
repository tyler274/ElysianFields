//! Authoritative 4-6p Commander pod server with turn clocks, reconnect grace,
//! spectator redaction, and multi-pod directory hosting.

#![forbid(unsafe_code)]

pub mod clock;
pub mod error;
pub mod host;
pub mod pod;
pub mod report;

pub use clock::{
    ClockConfig, ClockEvent, DEFAULT_CHESS_RESERVE_MS, DEFAULT_EXTENSION_BONUS_MS,
    DEFAULT_MAX_TIMEOUT_STRIKES, DEFAULT_OVERTIME_INCREMENT_MS, DEFAULT_ROPE_WARN_MS,
    DEFAULT_TURN_PRIORITY_MS, PodClock, SeatClockState, TimeoutEliminationReason,
};
pub use error::PodServerError;
pub use host::{DirectorySnapshot, PodDirectoryHost};
pub use pod::{
    ActionResult, DEFAULT_POD_SEED, DEFAULT_RECONNECT_GRACE_MS, LoggedPodEvent, MAX_POD_SEATS,
    MIN_POD_SEATS, PodAction, PodCatchUpResponse, PodConfig, PodDealRecord, PodDealTerms, PodEvent,
    PodServer, PodSummary, PodView, PodVoteRecord, PublicSeatSummary, RESUME_TOKEN_HEX_LEN,
    ReconnectRequest, SeatConnection, derive_pod_resume_token, fnv1a_64_bytes,
};
pub use report::{
    MultiplayerPodServerReport, ReconnectChecks, SecurityAndBridgeChecks, TimeoutChecks,
    run_multiplayer_pod_server_showcase, run_multiplayer_pod_server_showcase_json,
};
