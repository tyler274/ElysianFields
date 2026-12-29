//! Authoritative 4-6p Commander pod server with turn clocks, reconnect grace,
//! spectator redaction, and multi-pod directory hosting.

#![forbid(unsafe_code)]

pub mod clock;
pub mod error;
pub mod host;
pub mod pod;
pub mod pod_isolation_and_replay;
#[cfg(feature = "bevy-replicon-plugin")]
pub mod replicon_plugin;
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
pub use pod_isolation_and_replay::{
    AnteVote, POD_ANTE_SEAT_COUNT, POD_ISOLATION_KANI_HARNESS_COUNT, PodAnteConsensusReport,
    PodIsolationError, PodReplayCursor, PodScopedEnvelope, PodSeatBinding, PodSeatDeckSnapshot,
    RECONNECT_REPLAY_WINDOW_SIZE, RedactedPodSeatSnapshot, ReplayCursorDecision, ct_eq_bytes,
    evaluate_four_seat_ante_consensus, evaluate_replay_cursor, redact_pod_seat_snapshot,
    validate_pod_command_scope, verify_unique_pod_registry,
};
#[cfg(feature = "bevy-replicon-plugin")]
pub use replicon_plugin::{
    MultiplayerPodRepliconPlugin, MultiplayerPodRepliconProtocolPlugin,
    MultiplayerPodRepliconState, PodLifecycleSnapshot, PodPrivateDealWhisper, PodPrivateSeatHand,
    PodPublicClockStatus, PodServerResumeToken, audit_pod_tier2_filter_guard,
    audit_pod_tier3_resume_tokens, build_pod_server_replicon_app, pod_seat_filter_or_deny_all,
    spawn_pod_lifecycle_entities, spawn_pod_private_hand, spawn_pod_private_hand_deny_all,
};
pub use report::{
    MultiplayerPodServerReport, ReconnectChecks, SecurityAndBridgeChecks, TimeoutChecks,
    run_multiplayer_pod_server_showcase, run_multiplayer_pod_server_showcase_json,
};
