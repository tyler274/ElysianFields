#![forbid(unsafe_code)]
//! Strict 3-tier ECS entity security model for Commander replication over `bevy_replicon 0.45.11`.
//!
//! - **Tier 1 - Public (`Replicated`)**: Visible to all seated players and delayed spectators.
//! - **Tier 2 - Private (`Replicated` + `SeatVisibilityFilter`)**: Strictly gated per client entity
//!   via `bevy_replicon`'s `VisibilityFilter` AND `replicate_filtered::<T, With<SeatVisibilityFilter>>()`.
//!   Defaults to `seat_mask = 0` (deny all) via `#[require(SeatVisibilityFilter)]` so missing filters
//!   always fail closed.
//! - **Tier 3 - Server-Only Secrets**: NEVER registered for replication and NEVER carry `Replicated`.
//!   Guarded at runtime by `audit_tier3_isolation` before `ServerSystems::Send`.

use std::collections::VecDeque;

use bevy::prelude::*;
use bevy_replicon::prelude::*;
use ef_commander_live_session::{RedactedTableSnapshot, SessionPhase};
use ef_table_chat_whispers::{COMMANDER_SEAT_COUNT, SeatId};
use serde::{Deserialize, Serialize};

use crate::error::SyncError;

/// Maximum number of public snapshot frames retained in [`SpectatorDelayBuffer`].
pub const DEFAULT_SPECTATOR_BUFFER_CAPACITY: usize = 64;

/// Default spectator broadcast delay in server ticks.
pub const DEFAULT_SPECTATOR_DELAY_TICKS: u64 = 3;

// ============================================================================
// Client identity markers (server-side only; NOT replicated to clients)
// ============================================================================

/// Immutable server-side marker binding a `ConnectedClient` entity to an authenticated seat (`0..4`).
///
/// Never insert this on a spectator client entity. Because [`SeatVisibilityFilter`] uses
/// `ClientSeat` as its `ClientComponent`, any client lacking `ClientSeat` (including spectators
/// and unauthenticated connections) is denied visibility to all Tier-2 private entities.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[component(immutable)]
pub struct ClientSeat(pub SeatId);

/// Marker attached to a `ConnectedClient` entity representing a spectator.
///
/// Spectators MUST NEVER carry [`ClientSeat`].
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[component(immutable)]
pub struct SpectatorClient;

// ============================================================================
// Tier 1 - Public (`Replicated`, visible to all seats + delayed spectators)
// ============================================================================

/// Tier-1 replicated permanent on the public battlefield.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicBattlefieldPermanent {
    /// Authoritative game object ID.
    pub object_id: u64,
    /// Card display name (public while face-up on battlefield).
    pub card_name: String,
    /// Controller seat index (`0..4`).
    pub controller: SeatId,
    /// Owner seat index (`0..4`).
    pub owner: SeatId,
    /// Whether this permanent is currently tapped.
    pub tapped: bool,
    /// Optional power/toughness for creatures.
    pub power_toughness: Option<(i32, i32)>,
    /// Number of `+1/+1` counters on this permanent.
    pub plus_one_counters: u32,
}

/// Tier-1 replicated entry on the LIFO stack.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicStackEntry {
    /// Stack item object ID.
    pub stack_item_id: u64,
    /// Source permanent or spell object ID.
    pub source_object_id: u64,
    /// Public spell or ability label.
    pub label: String,
    /// Controller seat index.
    pub controller: SeatId,
    /// Stack depth index (`0` = bottom, highest = resolves next).
    pub stack_index: u32,
    /// Public target descriptions (never references hidden zone identities).
    pub target_labels: Vec<String>,
}

/// Tier-1 replicated public summary for a single seated player.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicSeatSummary {
    /// Seat identifier (`0..4`).
    pub seat: SeatId,
    /// Public display name.
    pub display_name: String,
    /// Current life total.
    pub life: i32,
    /// Current poison counters.
    pub poison_counters: u32,
    /// Whether the seat has been eliminated.
    pub eliminated: bool,
    /// Commander tax accumulated for this seat's primary commander.
    pub commander_tax: u32,
    /// Number of lands played this turn.
    pub land_drops_used: u32,
    /// Public card names in this seat's command zone.
    pub command_zone_names: Vec<String>,
}

/// Tier-1 replicated global turn and phase state.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicTurnPhase {
    /// Overall match lifecycle phase (`Mulligan`, `ActiveGame`, `GameOver`).
    pub session_phase: SessionPhase,
    /// Current 1-based turn number.
    pub turn_number: u32,
    /// Human-readable phase/step tag.
    pub phase_label: String,
    /// Active turn seat.
    pub active_seat: SeatId,
    /// Current priority holder, if any.
    pub priority_seat: Option<SeatId>,
    /// Monotonic server state tick.
    pub state_tick: u64,
}

/// Tier-1 replicated face-up card in a public graveyard.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicGraveyardEntry {
    /// Authoritative game object ID.
    pub object_id: u64,
    /// Owner seat index.
    pub owner: SeatId,
    /// Public card name.
    pub card_name: String,
    /// Graveyard order index (`0` = bottom).
    pub position: u32,
}

/// Tier-1 replicated face-up card in the public exile zone.
///
/// Face-down exiled cards MUST NEVER use this component; use [`PrivateFaceDownSecret`] instead.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicExileEntry {
    /// Authoritative game object ID.
    pub object_id: u64,
    /// Owner seat index.
    pub owner: SeatId,
    /// Public card name.
    pub card_name: String,
}

/// Tier-1 replicated opaque card-back count summary for a seat.
///
/// Exposes *only* the integer counts of hidden hand and library cards to opponents and spectators
/// without leaking any card ID, name, oracle text, or library order.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicCardBackCount {
    /// Seat whose hidden-zone cardinalities are reported.
    pub seat: SeatId,
    /// Count of face-down cards currently in hand.
    pub hand_count: u32,
    /// Count of cards remaining in library.
    pub library_count: u32,
    /// Count of face-down permanents or face-down exiled cards owned by this seat.
    pub face_down_count: u32,
}

// ============================================================================
// Tier 2 - Private (`Replicated`, strictly gated by `SeatVisibilityFilter`)
// ============================================================================

/// Immutable `bevy_replicon` [`VisibilityFilter`] gating Tier-2 entities by seat bitmask.
///
/// Bit `i` (`1 << i`) grants read visibility to seat `i` (`0..4`).
/// - `seat_mask == 0` denies **every** client (fail-closed default).
/// - Bits outside `0..4` are masked off during construction.
/// - Spectators have no [`ClientSeat`] component, so [`Self::is_visible`] always returns `false`.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[component(immutable)]
pub struct SeatVisibilityFilter {
    seat_mask: u8,
}

const VALID_SEAT_BITS_MASK: u8 = (1_u8 << COMMANDER_SEAT_COUNT) - 1;

impl SeatVisibilityFilter {
    /// Deny-all filter: invisible to all 4 seats and all spectators (server-only fail-closed).
    #[must_use]
    pub const fn server_only() -> Self {
        Self { seat_mask: 0 }
    }

    /// Owner-only filter: visible solely to `owner`.
    #[must_use]
    pub const fn owner_only(owner: SeatId) -> Self {
        Self {
            seat_mask: 1_u8 << owner.index(),
        }
    }

    /// Two-seat private whisper filter: visible strictly to `from` and `to`.
    #[must_use]
    pub const fn whisper(from: SeatId, to: SeatId) -> Self {
        Self {
            seat_mask: (1_u8 << from.index()) | (1_u8 << to.index()),
        }
    }

    /// Constructs an alliance filter visible only to the listed distinct seats (minimum 2).
    pub fn alliance(members: &[SeatId]) -> Result<Self, SyncError> {
        let mut mask = 0_u8;
        let mut count = 0_u8;
        for &seat in members {
            let bit = 1_u8 << seat.index();
            if (mask & bit) == 0 {
                mask |= bit;
                count += 1;
            }
        }
        if count < 2 {
            return Err(SyncError::InvalidAllianceFilter {
                reason: "alliance filter requires at least 2 distinct seats".to_owned(),
            });
        }
        Ok(Self {
            seat_mask: mask & VALID_SEAT_BITS_MASK,
        })
    }

    /// Constructs a filter from a raw 4-bit seat mask (upper bits are cleared).
    #[must_use]
    pub const fn from_raw_mask(mask: u8) -> Self {
        Self {
            seat_mask: mask & VALID_SEAT_BITS_MASK,
        }
    }

    /// Returns the sanitized 4-bit seat visibility mask (`0x0..=0xF`).
    #[must_use]
    pub const fn raw_mask(self) -> u8 {
        self.seat_mask & VALID_SEAT_BITS_MASK
    }

    /// Returns `true` if `seat` is permitted to see the gated entity.
    #[must_use]
    pub const fn allows_seat(self, seat: SeatId) -> bool {
        (self.raw_mask() & (1_u8 << seat.index())) != 0
    }

    /// Returns a new filter with `seat` revoked.
    #[must_use]
    pub const fn revoke_seat(self, seat: SeatId) -> Self {
        Self {
            seat_mask: self.raw_mask() & !(1_u8 << seat.index()),
        }
    }

    /// Returns a new filter with `seat` granted.
    #[must_use]
    pub const fn grant_seat(self, seat: SeatId) -> Self {
        Self {
            seat_mask: self.raw_mask() | (1_u8 << seat.index()),
        }
    }

    /// Lists all authorized seats in canonical ascending order (`0..4`).
    #[must_use]
    pub fn authorized_seats(self) -> Vec<SeatId> {
        SeatId::ALL
            .into_iter()
            .filter(|&seat| self.allows_seat(seat))
            .collect()
    }
}

impl VisibilityFilter for SeatVisibilityFilter {
    type ClientComponent = ClientSeat;
    type Scope = Entity;
    const LIFETIME: ScopeLifetime = ScopeLifetime::WhileVisible;

    fn is_visible(&self, _client: Entity, component: Option<&Self::ClientComponent>) -> bool {
        match component {
            Some(client_seat) => self.allows_seat(client_seat.0),
            // Spectators and unauthenticated clients have no ClientSeat: ALWAYS deny.
            None => false,
        }
    }
}

/// Tier-2 private hand card replicated exclusively to its owner via [`SeatVisibilityFilter`].
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[require(SeatVisibilityFilter)]
pub struct PrivateHandCard {
    /// Authoritative game object ID.
    pub object_id: u64,
    /// Owning seat.
    pub owner: SeatId,
    /// Secret card name (must never appear in opponent/spectator byte streams).
    pub card_name: String,
    /// Mana cost string representation.
    pub mana_cost_text: String,
    /// Rules summary text.
    pub rules_text: String,
}

/// Tier-2 private scry/look-top buffer replicated exclusively to the scrying seat.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[require(SeatVisibilityFilter)]
pub struct PrivateScryBuffer {
    /// Scrying seat.
    pub owner: SeatId,
    /// Ordered secret card names currently being inspected.
    pub peeked_cards: Vec<String>,
    /// Depth of the scry operation.
    pub depth: u32,
    /// Server tick when the scry buffer was opened.
    pub opened_tick: u64,
}

/// Tier-2 private face-down permanent or face-down exile secret identity.
///
/// Replicated exclusively to the owner (or authorized viewers) via [`SeatVisibilityFilter`].
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[require(SeatVisibilityFilter)]
pub struct PrivateFaceDownSecret {
    /// Authoritative game object ID matching any public card-back slot.
    pub object_id: u64,
    /// Owning seat.
    pub owner: SeatId,
    /// True hidden card identity.
    pub true_card_name: String,
    /// Reason or zone tag (for example, `"manifest"`, `"morph"`, `"exile_face_down"`).
    pub secret_kind: String,
}

/// Tier-2 private whisper or alliance message replicated strictly to authorized participants.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[require(SeatVisibilityFilter)]
pub struct PrivateAllianceWhisper {
    /// Monotonic whisper sequence ID (internal to authorized participants).
    pub whisper_id: u64,
    /// Sending seat.
    pub sender: SeatId,
    /// Authorized recipients (sorted, deduplicated, includes sender).
    pub participants: Vec<SeatId>,
    /// Secret message text (must never leak to non-participants or spectators).
    pub body: String,
    /// Server tick when the message was recorded.
    pub tick: u64,
}

// ============================================================================
// Tier 3 - Server-Only Secrets (NEVER carry `Replicated`!)
// ============================================================================

/// Tier-3 server-only ordered library deck.
///
/// MUST NEVER be registered for replication or spawned with [`Replicated`].
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct AuthoritativeLibraryDeck {
    /// Owning seat.
    pub owner: SeatId,
    /// Exact top-to-bottom hidden library order.
    pub ordered_card_names: Vec<String>,
    /// Remaining shuffle entropy counter.
    pub shuffle_revision: u64,
}

/// Tier-3 server-only deterministic RNG seed state.
///
/// MUST NEVER be registered for replication or spawned with [`Replicated`].
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct HiddenRngSeed {
    /// 64-bit authoritative PRNG seed.
    pub seed_value: u64,
    /// Raw opaque entropy bytes (also scanned in adversarial wire-byte leak tests).
    pub seed_bytes: Vec<u8>,
    /// Human-readable audit tag used by leak detectors.
    pub audit_tag: String,
}

/// Tier-3 server-only seat reconnection secret token.
///
/// MUST NEVER be registered for replication or spawned with [`Replicated`].
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct ReconnectSecretToken {
    /// Seat authenticated by this token.
    pub seat: SeatId,
    /// Opaque secret token string.
    pub token_secret: String,
    /// Monotonic rotation generation.
    pub generation: u64,
}

// ============================================================================
// Type-safe spawn helpers (guarantees SeatVisibilityFilter is always populated)
// ============================================================================

/// Spawns a Tier-2 [`PrivateHandCard`] locked exclusively to `card.owner`.
pub fn spawn_private_hand_card(world: &mut World, card: PrivateHandCard) -> Entity {
    let filter = SeatVisibilityFilter::owner_only(card.owner);
    world.spawn((Replicated, filter, card)).id()
}

/// Spawns a Tier-2 [`PrivateScryBuffer`] locked exclusively to `scry.owner`.
pub fn spawn_private_scry_buffer(world: &mut World, scry: PrivateScryBuffer) -> Entity {
    let filter = SeatVisibilityFilter::owner_only(scry.owner);
    world.spawn((Replicated, filter, scry)).id()
}

/// Spawns a Tier-2 [`PrivateFaceDownSecret`] locked exclusively to `secret.owner`.
pub fn spawn_private_face_down_secret(world: &mut World, secret: PrivateFaceDownSecret) -> Entity {
    let filter = SeatVisibilityFilter::owner_only(secret.owner);
    world.spawn((Replicated, filter, secret)).id()
}

/// Spawns a Tier-2 [`PrivateAllianceWhisper`] locked strictly to `whisper.participants`.
pub fn spawn_private_alliance_whisper(
    world: &mut World,
    whisper: PrivateAllianceWhisper,
) -> Result<Entity, SyncError> {
    let filter = SeatVisibilityFilter::alliance(&whisper.participants)?;
    if !filter.allows_seat(whisper.sender) {
        return Err(SyncError::InvalidAllianceFilter {
            reason: format!("sender {} must be included in participants", whisper.sender),
        });
    }
    Ok(world.spawn((Replicated, filter, whisper)).id())
}

// ============================================================================
// Delayed Spectator Public-Only Projection Buffer
// ============================================================================

/// Strictly Tier-1 public snapshot frame safe for delayed spectator broadcast.
///
/// By construction this struct holds **no** Tier-2 private or Tier-3 secret fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicSnapshotFrame {
    /// Server tick when this public frame was captured.
    pub server_tick: u64,
    /// Public turn/phase state.
    pub turn_phase: PublicTurnPhase,
    /// Public seat summaries (life, commander tax, command zone names).
    pub seat_summaries: Vec<PublicSeatSummary>,
    /// Opaque hand/library counts only.
    pub card_back_counts: Vec<PublicCardBackCount>,
    /// Public battlefield permanents.
    pub battlefield: Vec<PublicBattlefieldPermanent>,
    /// Public stack entries.
    pub stack: Vec<PublicStackEntry>,
    /// Public graveyards.
    pub graveyards: Vec<PublicGraveyardEntry>,
    /// Public face-up exile entries.
    pub exile: Vec<PublicExileEntry>,
}

/// Converts a [`RedactedTableSnapshot`] from `ef-commander-live-session` into a strictly
/// public [`PublicSnapshotFrame`], intentionally discarding `viewer_hand` and `legal_actions`.
#[must_use]
pub fn project_redacted_snapshot_to_public(
    snapshot: &RedactedTableSnapshot,
    server_tick: u64,
) -> PublicSnapshotFrame {
    let seat_id_from_u32 = |raw: u32| -> SeatId {
        let idx = u8::try_from(raw.min(u32::from(COMMANDER_SEAT_COUNT - 1))).unwrap_or(0);
        SeatId::new(idx).unwrap_or(SeatId::ALL[0])
    };

    let active_seat = seat_id_from_u32(snapshot.active_player.0);
    let priority_seat = snapshot.priority_player.map(|p| seat_id_from_u32(p.0));

    let mut seat_summaries = Vec::with_capacity(snapshot.seats.len());
    let mut card_back_counts = Vec::with_capacity(snapshot.seats.len());
    let mut battlefield = Vec::new();
    let mut graveyards = Vec::new();

    for seat_view in &snapshot.seats {
        let seat = seat_id_from_u32(seat_view.player.0);
        let commander_tax = seat_view
            .commander_tax
            .values()
            .copied()
            .fold(0_u32, u32::saturating_add);
        seat_summaries.push(PublicSeatSummary {
            seat,
            display_name: seat_view.display_name.clone(),
            life: seat_view.life,
            poison_counters: seat_view.poison_counters,
            eliminated: format!("{:?}", seat_view.status) != "Active",
            commander_tax,
            land_drops_used: seat_view.land_drops_used,
            command_zone_names: seat_view
                .command_zone
                .iter()
                .map(|c| c.name.clone())
                .collect(),
        });
        // Opaque counts ONLY - never copy card names from hidden zones.
        card_back_counts.push(PublicCardBackCount {
            seat,
            hand_count: u32::try_from(seat_view.hand_count).unwrap_or(u32::MAX),
            library_count: u32::try_from(seat_view.library_count).unwrap_or(u32::MAX),
            face_down_count: 0,
        });
        for perm in &seat_view.battlefield {
            battlefield.push(PublicBattlefieldPermanent {
                object_id: perm.object_id.0,
                card_name: perm.name.clone(),
                controller: seat_id_from_u32(perm.controller.0),
                owner: seat_id_from_u32(perm.owner.0),
                tapped: perm.tapped,
                power_toughness: perm.power_toughness,
                plus_one_counters: perm.plus_one_counters,
            });
        }
        for (pos, gy_card) in seat_view.graveyard.iter().enumerate() {
            graveyards.push(PublicGraveyardEntry {
                object_id: gy_card.object_id.0,
                owner: seat,
                card_name: gy_card.name.clone(),
                position: u32::try_from(pos).unwrap_or(u32::MAX),
            });
        }
    }

    let stack = snapshot
        .stack_top_to_bottom
        .iter()
        .enumerate()
        .map(|(idx, item)| PublicStackEntry {
            stack_item_id: item.stack_item_id.0,
            source_object_id: item.source_object_id.0,
            label: item.name.clone(),
            controller: seat_id_from_u32(item.controller.0),
            stack_index: u32::try_from(idx).unwrap_or(u32::MAX),
            target_labels: item.targets.iter().map(|t| format!("{t:?}")).collect(),
        })
        .collect();

    let exile = snapshot
        .exile_zone
        .iter()
        .map(|c| PublicExileEntry {
            object_id: c.object_id.0,
            owner: seat_id_from_u32(c.owner.0),
            card_name: c.name.clone(),
        })
        .collect();

    PublicSnapshotFrame {
        server_tick,
        turn_phase: PublicTurnPhase {
            session_phase: snapshot.session_phase,
            turn_number: snapshot.turn_number,
            phase_label: format!("{:?}", snapshot.phase),
            active_seat,
            priority_seat,
            state_tick: server_tick,
        },
        seat_summaries,
        card_back_counts,
        battlefield,
        stack,
        graveyards,
        exile,
    }
}

/// Bounded FIFO delay buffer releasing strictly Tier-1 [`PublicSnapshotFrame`]s to spectators
/// only after `delay_ticks` have elapsed.
#[derive(Resource, Debug, Clone)]
pub struct SpectatorDelayBuffer {
    delay_ticks: u64,
    capacity: usize,
    frames: VecDeque<PublicSnapshotFrame>,
}

impl Default for SpectatorDelayBuffer {
    fn default() -> Self {
        Self::new(
            DEFAULT_SPECTATOR_DELAY_TICKS,
            DEFAULT_SPECTATOR_BUFFER_CAPACITY,
        )
    }
}

impl SpectatorDelayBuffer {
    /// Creates a new delayed spectator buffer.
    #[must_use]
    pub fn new(delay_ticks: u64, capacity: usize) -> Self {
        Self {
            delay_ticks,
            capacity: capacity.max(1),
            frames: VecDeque::new(),
        }
    }

    /// Configured delay in server ticks.
    #[must_use]
    pub const fn delay_ticks(&self) -> u64 {
        self.delay_ticks
    }

    /// Current buffered frame count.
    #[must_use]
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// Whether no frames are currently buffered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// Enqueues a public-only frame, evicting the oldest frame if at capacity.
    pub fn push_public_frame(&mut self, frame: PublicSnapshotFrame) {
        while self.frames.len() >= self.capacity {
            let _evicted = self.frames.pop_front();
        }
        self.frames.push_back(frame);
    }

    /// Pops and returns the oldest public frame whose age is at least `delay_ticks`.
    pub fn pop_ready(&mut self, current_tick: u64) -> Option<PublicSnapshotFrame> {
        let ready = self.frames.front().is_some_and(|frame| {
            current_tick.saturating_sub(frame.server_tick) >= self.delay_ticks
        });
        if ready { self.frames.pop_front() } else { None }
    }
}
