#![forbid(unsafe_code)]
//! Zero-leak 3-tier game-information separation and `VisibilityFilter` replication
//! for 4-player Commander + spectators on `bevy_replicon 0.45.11`.
//!
//! # Security Architecture
//! - **Tier 1 (Public)**: `PublicBattlefieldPermanent`, `PublicStackEntry`, `PublicSeatSummary`,
//!   `PublicTurnPhase`, `PublicGraveyardEntry`, `PublicExileEntry`, `PublicCardBackCount`.
//! - **Tier 2 (Private, gated by [`SeatVisibilityFilter`])**: `PrivateHandCard`,
//!   `PrivateScryBuffer`, `PrivateFaceDownSecret`, `PrivateAllianceWhisper`.
//!   Every Tier-2 component carries `#[require(SeatVisibilityFilter)]` (default deny-all mask `0`)
//!   and is registered with `replicate_filtered::<T, With<SeatVisibilityFilter>>()`.
//! - **Tier 3 (Server-Only Secrets)**: `AuthoritativeLibraryDeck`, `HiddenRngSeed`,
//!   `ReconnectSecretToken`. Never registered for replication and actively stripped if `Replicated`
//!   is accidentally attached.

pub mod delta_fow_and_escrow_sync;
pub mod error;
pub mod plugin;
pub mod privacy_autopass_ante_sync;
pub mod tiers;
pub mod validation;
pub mod wire_audit;

pub use delta_fow_and_escrow_sync::{
    AuthoritativeSeatDelta, DeltaSyncError, DeltaSyncGuard, EscrowReplicationStatus,
    REPLICON_POD_SEATS, ReplicatedPodDeltaBundle, ReplicatedSeatDelta, accept_monotonic_delta_tick,
    build_replicated_pod_delta_bundle, project_seat_delta_for_recipient,
    should_replicate_hidden_zone, should_replicate_private_decklist,
};
pub use error::SyncError;
pub use plugin::{
    CommanderRepliconProtocolPlugin, CommanderRepliconSyncPlugin, build_sync_client_app,
    build_sync_server_app, connect_and_authorize_seat, connect_and_authorize_spectator,
};
pub use privacy_autopass_ante_sync::{
    DecklistSyncInput, HiddenDealSyncInput, PRIVACY_AUTOPASS_ANTE_KANI_HARNESS_COUNT,
    PrivacyAutoPassAnteProtocolPlugin, PrivacyAutoPassAnteSyncPlugin, PrivateHiddenDealTerms,
    PrivateOwnerDecklist, PublicAutoPassStatus, PublicEscrowDealSummary,
    PublicLobbyDeckPrivacyStatus, PublicOpenDecklist, PublicRevealedCommanders,
    PublicStarterDeckProtection, ReplicatedAutoPassState, advance_priority_and_sync,
    build_privacy_sync_client_app, build_privacy_sync_server_app, can_wire_expose_deal_terms,
    can_wire_expose_decklist_card, init_autopass_status_entities,
    model_decklist_wire_projection_holds, model_hidden_deal_wire_projection_holds,
    seat_to_player_id, spawn_hidden_deal_redacted, spawn_projected_decklist_entities,
    spawn_starter_deck_protection_status,
};
pub use tiers::{
    AuthoritativeLibraryDeck, ClientSeat, DEFAULT_SPECTATOR_BUFFER_CAPACITY,
    DEFAULT_SPECTATOR_DELAY_TICKS, HiddenRngSeed, PrivateAllianceWhisper, PrivateFaceDownSecret,
    PrivateHandCard, PrivateScryBuffer, PublicBattlefieldPermanent, PublicCardBackCount,
    PublicExileEntry, PublicGraveyardEntry, PublicSeatSummary, PublicSnapshotFrame,
    PublicStackEntry, PublicTurnPhase, ReconnectSecretToken, SeatVisibilityFilter, SpectatorClient,
    SpectatorDelayBuffer, project_redacted_snapshot_to_public, spawn_private_alliance_whisper,
    spawn_private_face_down_secret, spawn_private_hand_card, spawn_private_scry_buffer,
};
pub use validation::{
    CommanderNetAction, DEFAULT_AUDIT_LOG_CAPACITY, EntityTierLookup, NetMessageFirewall,
    NetTargetRef, PhaseWindow, SecurityAuditEvent, SecurityAuditLog, SecurityViolationKind,
    TurnAuthorityState, ValidatedActionQueue, audit_tier2_filter_guard, audit_tier3_isolation,
    validate_client_action,
};
pub use wire_audit::{
    SecretCanary, ServerWireCapture, WireAuditReport, assert_zero_byte_leak, audit_wire_matrix,
    find_canary_leak,
};
