//! Multi-room dedicated Commander TCP server and matching client built on `std::net`
//! and `EFNT` framing with lobby admin authority, strict spectator redaction,
//! reconnect catchup, chess-clock turn timers, priority auto-yields, and deterministic
//! `.efreplay` JSONL recording.

#![forbid(unsafe_code)]

pub mod admission_gate;
pub mod ante;
pub mod client;
pub mod cloud_pod_lifecycle;
pub mod protocol;
pub mod redaction;
pub mod replay;
#[cfg(feature = "bevy-replicon-plugin")]
pub mod replicon_plugin;
pub mod room;
pub mod server;
pub mod showcase;

pub use admission_gate::{
    ADMISSION_POD_SEATS, ALL_FOUR_SEATS_MASK, AdmissionGateError, AdmissionSeatSubmission,
    AdmissionViewerRole, AnteConsensusOutcome, AntiReplaySeqWindow, MAX_SEQ_WINDOW,
    PodAdmissionSnapshot, ProjectedAdmissionSeat, SeqRejectReason, can_expose_admission_decklist,
    check_and_advance_seq_window, check_unique_four_seats, compute_admission_banlist_hash,
    resolve_ante_consensus, validate_pod_admission,
};
pub use ante::{
    AnteCardProvenance, AnteEnforcementKind, AnteEscrowState, AnteSeatStatus, AnteSettlementLedger,
    AnteStakeItem, AnteTransferEntry, MAX_ANTE_CARDS_PER_SEAT, MIN_LEGAL_STARTER_DECK_FLOOR,
    NormalizedStakeStats, RoomAnteState,
};
pub use client::DedicatedServerClient;
pub use cloud_pod_lifecycle::{
    CloudPodLifecycleConfig, CloudPodLifecycleManager, DEFAULT_DRAIN_DEADLINE_TICKS,
    DEFAULT_IDLE_EVICT_TICKS, DEFAULT_RECONNECT_GRACE_TICKS, MAX_POD_SLOTS, ManagedPodSlot,
    POD_SEAT_COUNT, PodHandoffEntry, PodHandoffManifest, PodLifecycleError, PodLifecyclePhase,
    can_admit_pod, is_pod_idle_evictable, is_valid_phase_transition, is_within_reconnect_grace,
};
pub use ef_mtg_deckbuilder::DecklistVisibility;
pub use protocol::{
    AutoYieldMode, CreateRoomRequest, DEFAULT_MAX_PAYLOAD_BYTES, DedicatedClientMsg,
    DedicatedServerMsg, RoomId, RoomLobbySnapshot, RoomSeatView, RoomStatus, RoomSummary,
    SeatDecklistView, SpectatorCardView, SpectatorSeatView, SpectatorTableSnapshot, SpectatorView,
    decode_client_frame, decode_server_frame, encode_client_frame, encode_server_frame,
    try_pop_client_frame, try_pop_server_frame,
};
pub use redaction::{
    blueprint_to_deck_list, build_spectator_snapshot, deck_list_total_cards,
    project_seat_decklist_view,
};
pub use replay::{
    REPLAY_FORMAT_VERSION, RecordedCommandInput, ReplayCommandRecord, ReplayError, ReplayFooter,
    ReplayHeader, ReplayLine, ReplayRecorder, ReplayVerificationReport, verify_efreplay_jsonl,
};
#[cfg(feature = "bevy-replicon-plugin")]
pub use replicon_plugin::{
    DedicatedRoomSummary, DedicatedServerAdminSecret, DedicatedServerProtocolPlugin,
    DedicatedServerRepliconConfig, DedicatedServerRepliconPlugin, DedicatedServerRepliconState,
    audit_dedicated_tier3_admin_secrets, bind_transport_clients_to_seats,
    build_dedicated_server_replicon_app, deny_all_visibility_filter, tick_dedicated_server_state,
};
pub use server::{
    DEFAULT_MAX_CONNECTIONS, DEFAULT_MAX_ROOMS, DEFAULT_UNAUTH_IDLE_TIMEOUT,
    DedicatedCommanderServer, DedicatedServerConfig,
};
pub use showcase::{
    DedicatedServerShowcaseReport, showcase_dedicated_server, showcase_dedicated_server_json,
};
