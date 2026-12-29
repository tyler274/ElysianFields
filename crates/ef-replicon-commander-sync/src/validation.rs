#![forbid(unsafe_code)]
//! Server-authoritative `FromClient<CommanderNetAction>` validator and deterministic security audit log.

use std::collections::VecDeque;

use bevy::prelude::*;
use bevy_replicon::prelude::*;
use ef_commander_live_session::SessionPhase;
use ef_table_chat_whispers::{
    COMMANDER_SEAT_COUNT, ChatChannel, DEFAULT_MAX_MESSAGE_BYTES, DEFAULT_MAX_MESSAGE_CHARS,
    SeatId, SpoilerFirewall, fnv1a_64, fnv1a_hex, validate_message_text,
};
use serde::{Deserialize, Serialize};

use crate::privacy_autopass_ante_sync::{PrivateHiddenDealTerms, PrivateOwnerDecklist};
use crate::tiers::{
    AuthoritativeLibraryDeck, ClientSeat, HiddenRngSeed, PrivateAllianceWhisper,
    PrivateFaceDownSecret, PrivateHandCard, PrivateScryBuffer, PublicBattlefieldPermanent,
    PublicExileEntry, PublicGraveyardEntry, ReconnectSecretToken, SeatVisibilityFilter,
    SpectatorClient,
};

/// Default maximum retained entries in [`SecurityAuditLog`].
pub const DEFAULT_AUDIT_LOG_CAPACITY: usize = 256;

/// Target reference carried inside a [`CommanderNetAction`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetTargetRef {
    /// Targets a public seated player (`0..4`).
    PublicSeat(u8),
    /// Targets a public entity on the battlefield, stack, graveyard, or face-up exile.
    PublicEntity(u64),
    /// Targets a hidden-zone entity (server immediately validates visibility and rejects peeks).
    HiddenZoneEntity {
        /// Claimed owner seat of the hidden-zone entity.
        owner_seat: u8,
        /// Raw entity bits or object ID.
        entity_bits: u64,
    },
}

/// Client-submitted action validated authoritatively by the server via `FromClient<CommanderNetAction>`.
#[derive(Event, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommanderNetAction {
    /// Plays a land card from the acting seat's hand onto the battlefield.
    PlayLand {
        /// Seat ID claimed by the client (MUST match authenticated [`ClientSeat`]).
        claimed_seat: u8,
        /// Target land card entity bits.
        card_entity_bits: u64,
    },
    /// Casts a spell from hand or command zone.
    CastSpell {
        /// Seat ID claimed by the client.
        claimed_seat: u8,
        /// Spell entity bits.
        card_entity_bits: u64,
        /// Chosen targets.
        targets: Vec<NetTargetRef>,
        /// Whether this spell has instant/flash timing.
        is_instant_speed: bool,
    },
    /// Activates an ability on a permanent.
    ActivateAbility {
        /// Seat ID claimed by the client.
        claimed_seat: u8,
        /// Source permanent entity bits.
        source_entity_bits: u64,
        /// Chosen targets.
        targets: Vec<NetTargetRef>,
        /// Whether the ability may be activated at instant speed.
        is_instant_speed: bool,
    },
    /// Passes priority.
    PassPriority {
        /// Seat ID claimed by the client.
        claimed_seat: u8,
    },
    /// Concedes the match.
    Concede {
        /// Seat ID claimed by the client.
        claimed_seat: u8,
    },
    /// Sends a public table chat message.
    SendPublicChat {
        /// Seat ID claimed by the client.
        claimed_seat: u8,
        /// Message body.
        text: String,
    },
    /// Sends a private 1-to-1 whisper strictly between sender and recipient.
    SendWhisper {
        /// Seat ID claimed by the client.
        claimed_seat: u8,
        /// Recipient seat index (`0..4`, distinct from sender).
        to_seat: u8,
        /// Message body.
        text: String,
    },
    /// Sends a private alliance whisper strictly to the listed member seats.
    SendAllianceWhisper {
        /// Seat ID claimed by the client.
        claimed_seat: u8,
        /// Authorized member seat indices (must include sender and have >= 2 distinct seats).
        members: Vec<u8>,
        /// Message body.
        text: String,
    },
    /// Declares an attacker against a defending seat.
    DeclareAttack {
        /// Seat ID claimed by the client.
        claimed_seat: u8,
        /// Attacking permanent entity bits.
        attacker_bits: u64,
        /// Defending seat index (`0..4`, distinct from sender).
        defender_seat: u8,
    },
    /// Keeps an opening hand during the mulligan phase.
    KeepMulligan {
        /// Seat ID claimed by the client.
        claimed_seat: u8,
        /// Number of cards placed on bottom of library.
        bottom_count: u8,
    },
}

impl CommanderNetAction {
    /// Returns the seat ID claimed by the client payload.
    #[must_use]
    pub const fn claimed_seat(&self) -> u8 {
        match self {
            Self::PlayLand { claimed_seat, .. }
            | Self::CastSpell { claimed_seat, .. }
            | Self::ActivateAbility { claimed_seat, .. }
            | Self::PassPriority { claimed_seat }
            | Self::Concede { claimed_seat }
            | Self::SendPublicChat { claimed_seat, .. }
            | Self::SendWhisper { claimed_seat, .. }
            | Self::SendAllianceWhisper { claimed_seat, .. }
            | Self::DeclareAttack { claimed_seat, .. }
            | Self::KeepMulligan { claimed_seat, .. } => *claimed_seat,
        }
    }
}

/// Coarse timing window used by the server validator for sorcery vs instant checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhaseWindow {
    /// Active player's main phase with an empty stack (sorcery speed permitted).
    MainEmptyStack,
    /// Combat or non-empty stack (instant speed only).
    CombatOrInstant,
    /// Setup / untap / cleanup / non-actionable window.
    #[default]
    Closed,
}

/// Authoritative server-side turn and priority snapshot queried by [`validate_client_action`].
#[derive(Resource, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnAuthorityState {
    /// Overall session phase (`Mulligan`, `ActiveGame`, `GameOver`).
    pub session_phase: SessionPhase,
    /// Current 1-based turn number.
    pub turn_number: u32,
    /// Seat whose turn it currently is.
    pub active_seat: SeatId,
    /// Seat that currently holds priority (`None` during `GameOver` or simultaneous setup).
    pub priority_seat: Option<SeatId>,
    /// Current timing window for sorcery vs instant actions.
    pub phase_window: PhaseWindow,
    /// Bitmask of eliminated seats (`1 << seat_index`).
    pub eliminated_mask: u8,
    /// Deterministic server tick counter stamped onto audit events.
    pub current_tick: u64,
}

impl Default for TurnAuthorityState {
    fn default() -> Self {
        Self {
            session_phase: SessionPhase::ActiveGame,
            turn_number: 1,
            active_seat: SeatId::ALL[0],
            priority_seat: Some(SeatId::ALL[0]),
            phase_window: PhaseWindow::MainEmptyStack,
            eliminated_mask: 0,
            current_tick: 0,
        }
    }
}

impl TurnAuthorityState {
    /// Returns `true` if `seat` has been eliminated.
    #[must_use]
    pub const fn is_eliminated(&self, seat: SeatId) -> bool {
        (self.eliminated_mask & (1_u8 << seat.index())) != 0
    }
}

/// Machine-readable classification of server-side security rejections and guard trips.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SecurityViolationKind {
    /// Client entity carried neither [`ClientSeat`] nor [`SpectatorClient`].
    UnauthenticatedClient,
    /// Spectator attempted to submit a mutating game or private-channel action.
    SpectatorActionDenied,
    /// `claimed_seat` did not match the authenticated [`ClientSeat`] bound on the server.
    SpoofedSeatId,
    /// Seat index exceeded `0..4`.
    InvalidSeatIndex,
    /// Eliminated seat tried to perform a game action.
    EliminatedSeatAction,
    /// Whisper or alliance sender did not match the authenticated seat.
    UnauthorizedWhisperSender,
    /// Whisper target or alliance member list was malformed (e.g., self-whisper or < 2 seats).
    InvalidWhisperChannel,
    /// Chat or whisper text failed `ef-table-chat-whispers` validation or spoiler firewall.
    MessageFirewallRejected,
    /// Client attempted a turn-bound or priority-bound action out of turn.
    OutOfTurnCast,
    /// Client attempted a sorcery-speed action outside its own main phase with empty stack.
    WrongTimingForSorcerySpeed,
    /// Client attempted to target or peek into a hidden-zone or Tier-3 secret entity.
    HiddenZoneTargetPeek,
    /// Guard system detected and stripped `Replicated` from a Tier-3 server-only entity.
    Tier3ReplicatedViolation,
    /// Guard system detected a Tier-2 private entity missing `SeatVisibilityFilter`.
    Tier2MissingFilterViolation,
}

impl SecurityViolationKind {
    /// Stable wire tag used in deterministic hashing.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UnauthenticatedClient => "unauthenticated_client",
            Self::SpectatorActionDenied => "spectator_action_denied",
            Self::SpoofedSeatId => "spoofed_seat_id",
            Self::InvalidSeatIndex => "invalid_seat_index",
            Self::EliminatedSeatAction => "eliminated_seat_action",
            Self::UnauthorizedWhisperSender => "unauthorized_whisper_sender",
            Self::InvalidWhisperChannel => "invalid_whisper_channel",
            Self::MessageFirewallRejected => "message_firewall_rejected",
            Self::OutOfTurnCast => "out_of_turn_cast",
            Self::WrongTimingForSorcerySpeed => "wrong_timing_for_sorcery_speed",
            Self::HiddenZoneTargetPeek => "hidden_zone_target_peek",
            Self::Tier3ReplicatedViolation => "tier3_replicated_violation",
            Self::Tier2MissingFilterViolation => "tier2_missing_filter_violation",
        }
    }
}

/// Deterministic security audit record emitted whenever the server rejects an invalid action
/// or strips an unsafe replication marker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecurityAuditEvent {
    /// Monotonic sequence number within [`SecurityAuditLog`].
    pub sequence: u64,
    /// Server tick when the violation occurred.
    pub tick: u64,
    /// Violation classification.
    pub kind: SecurityViolationKind,
    /// Raw entity bits of the offending client (or entity for tier guards).
    pub client_entity_bits: u64,
    /// Authenticated seat bound on the server, if any.
    pub authenticated_seat: Option<SeatId>,
    /// Seat ID claimed inside the action payload, if any.
    pub claimed_seat: Option<u8>,
    /// Target entity bits involved in the violation, if any.
    pub target_entity_bits: Option<u64>,
    /// Concise deterministic diagnostic string.
    pub detail: String,
}

/// Bounded deterministic ring buffer of [`SecurityAuditEvent`]s.
#[derive(Resource, Debug, Clone)]
pub struct SecurityAuditLog {
    capacity: usize,
    next_sequence: u64,
    events: VecDeque<SecurityAuditEvent>,
}

impl Default for SecurityAuditLog {
    fn default() -> Self {
        Self::new(DEFAULT_AUDIT_LOG_CAPACITY)
    }
}

impl SecurityAuditLog {
    /// Creates an empty audit log with bounded capacity.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            next_sequence: 1,
            events: VecDeque::new(),
        }
    }

    /// Appends a deterministic audit event and returns its assigned sequence number.
    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &mut self,
        tick: u64,
        kind: SecurityViolationKind,
        client_entity_bits: u64,
        authenticated_seat: Option<SeatId>,
        claimed_seat: Option<u8>,
        target_entity_bits: Option<u64>,
        detail: impl Into<String>,
    ) -> u64 {
        let sequence = self.next_sequence;
        self.next_sequence = self.next_sequence.saturating_add(1);
        while self.events.len() >= self.capacity {
            let _dropped = self.events.pop_front();
        }
        self.events.push_back(SecurityAuditEvent {
            sequence,
            tick,
            kind,
            client_entity_bits,
            authenticated_seat,
            claimed_seat,
            target_entity_bits,
            detail: detail.into(),
        });
        sequence
    }

    /// Returns all retained events in chronological order.
    #[must_use]
    pub fn events(&self) -> Vec<SecurityAuditEvent> {
        self.events.iter().cloned().collect()
    }

    /// Number of retained audit events.
    #[must_use]
    pub fn len(&self) -> usize {
        self.events.len()
    }

    /// Whether no audit events have been recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    /// Returns the most recent event, if any.
    #[must_use]
    pub fn last(&self) -> Option<&SecurityAuditEvent> {
        self.events.back()
    }

    /// Computes a deterministic FNV-1a 64-bit digest over all retained audit events.
    #[must_use]
    pub fn digest(&self) -> u64 {
        let mut buf = Vec::new();
        for ev in &self.events {
            buf.extend_from_slice(&ev.sequence.to_le_bytes());
            buf.extend_from_slice(&ev.tick.to_le_bytes());
            buf.extend_from_slice(ev.kind.as_str().as_bytes());
            buf.extend_from_slice(&ev.client_entity_bits.to_le_bytes());
            match ev.authenticated_seat {
                Some(s) => {
                    buf.push(1);
                    buf.push(s.index());
                }
                None => buf.push(0),
            }
            match ev.claimed_seat {
                Some(c) => {
                    buf.push(1);
                    buf.push(c);
                }
                None => buf.push(0),
            }
            match ev.target_entity_bits {
                Some(t) => {
                    buf.push(1);
                    buf.extend_from_slice(&t.to_le_bytes());
                }
                None => buf.push(0),
            }
            buf.extend_from_slice(&(ev.detail.len() as u64).to_le_bytes());
            buf.extend_from_slice(ev.detail.as_bytes());
        }
        fnv1a_64(&buf)
    }

    /// Returns the digest formatted as 16 lowercase hexadecimal digits.
    #[must_use]
    pub fn digest_hex(&self) -> String {
        fnv1a_hex(self.digest())
    }
}

/// Queue of validated actions accepted by [`validate_client_action`].
#[derive(Resource, Debug, Clone, Default)]
pub struct ValidatedActionQueue {
    /// Accepted `(authenticated_seat, action)` pairs ready for the rules engine.
    pub accepted: Vec<(SeatId, CommanderNetAction)>,
}

impl ValidatedActionQueue {
    /// Drains all accepted actions.
    pub fn drain_all(&mut self) -> Vec<(SeatId, CommanderNetAction)> {
        std::mem::take(&mut self.accepted)
    }
}

/// Spoiler firewall resource used when validating chat/whisper payloads.
#[derive(Resource, Clone, Default)]
pub struct NetMessageFirewall(pub SpoilerFirewall);

/// Query filter matching Tier-1 public entities eligible as targets.
pub type PublicTargetFilter = Or<(
    With<PublicBattlefieldPermanent>,
    With<PublicGraveyardEntry>,
    With<PublicExileEntry>,
)>;

/// Tuple of optional Tier-2 private components used for visibility checks.
pub type Tier2PrivateComponents = (
    Entity,
    Option<&'static SeatVisibilityFilter>,
    Option<&'static PrivateHandCard>,
    Option<&'static PrivateScryBuffer>,
    Option<&'static PrivateFaceDownSecret>,
    Option<&'static PrivateAllianceWhisper>,
    Option<&'static PrivateOwnerDecklist>,
    Option<&'static PrivateHiddenDealTerms>,
);

/// Query filter matching Tier-3 server-only entities.
pub type Tier3SecretFilter = Or<(
    With<AuthoritativeLibraryDeck>,
    With<HiddenRngSeed>,
    With<ReconnectSecretToken>,
)>;

/// Helper bundle of entity queries used by [`validate_client_action`] to distinguish
/// public entities from private/server-only entities when checking targets.
#[derive(bevy::ecs::system::SystemParam)]
pub struct EntityTierLookup<'w, 's> {
    pub public_entities: Query<'w, 's, Entity, PublicTargetFilter>,
    pub tier2_private: Query<'w, 's, Tier2PrivateComponents>,
    pub tier3_secret: Query<'w, 's, Entity, Tier3SecretFilter>,
}

/// Authoritative observer enforcing seat authentication, whisper permissions, turn/timing rules,
/// message firewall hygiene, and zero hidden-zone target peeks on every [`FromClient<CommanderNetAction>`].
#[allow(clippy::too_many_arguments)]
pub fn validate_client_action(
    event: On<FromClient<CommanderNetAction>>,
    clients: Query<(Option<&ClientSeat>, Option<&SpectatorClient>)>,
    turn: Res<TurnAuthorityState>,
    firewall: Res<NetMessageFirewall>,
    lookup: EntityTierLookup<'_, '_>,
    mut audit: ResMut<SecurityAuditLog>,
    mut accepted: ResMut<ValidatedActionQueue>,
) {
    let action = &event.message;
    let claimed_raw = action.claimed_seat();

    let Some(client_entity) = event.client_id.entity() else {
        audit.record(
            turn.current_tick,
            SecurityViolationKind::UnauthenticatedClient,
            0,
            None,
            Some(claimed_raw),
            None,
            "rejected action from non-client ClientId::Server without seat binding",
        );
        return;
    };
    let client_bits = client_entity.to_bits();

    let Ok((seat_opt, spectator_opt)) = clients.get(client_entity) else {
        audit.record(
            turn.current_tick,
            SecurityViolationKind::UnauthenticatedClient,
            client_bits,
            None,
            Some(claimed_raw),
            None,
            "sender entity is not registered as a connected client",
        );
        return;
    };

    // Spectators are strictly read-only.
    if spectator_opt.is_some() && seat_opt.is_none() {
        audit.record(
            turn.current_tick,
            SecurityViolationKind::SpectatorActionDenied,
            client_bits,
            None,
            Some(claimed_raw),
            None,
            "spectator client attempted to submit an action",
        );
        return;
    }

    let Some(client_seat) = seat_opt else {
        audit.record(
            turn.current_tick,
            SecurityViolationKind::UnauthenticatedClient,
            client_bits,
            None,
            Some(claimed_raw),
            None,
            "client has no authenticated ClientSeat binding",
        );
        return;
    };
    let auth_seat = client_seat.0;

    // Reject out-of-range seat indices.
    let Ok(claimed_seat) = SeatId::new(claimed_raw) else {
        let kind = if matches!(
            action,
            CommanderNetAction::SendWhisper { .. } | CommanderNetAction::SendAllianceWhisper { .. }
        ) {
            SecurityViolationKind::UnauthorizedWhisperSender
        } else {
            SecurityViolationKind::InvalidSeatIndex
        };
        audit.record(
            turn.current_tick,
            kind,
            client_bits,
            Some(auth_seat),
            Some(claimed_raw),
            None,
            format!("claimed seat index {claimed_raw} is outside 0..{COMMANDER_SEAT_COUNT}"),
        );
        return;
    };

    // Reject spoofed seat IDs (stricter classification for whisper sender spoofing).
    if claimed_seat != auth_seat {
        let kind = if matches!(
            action,
            CommanderNetAction::SendWhisper { .. } | CommanderNetAction::SendAllianceWhisper { .. }
        ) {
            SecurityViolationKind::UnauthorizedWhisperSender
        } else {
            SecurityViolationKind::SpoofedSeatId
        };
        audit.record(
            turn.current_tick,
            kind,
            client_bits,
            Some(auth_seat),
            Some(claimed_raw),
            None,
            format!("authenticated seat {auth_seat} attempted to act as {claimed_seat}"),
        );
        return;
    }

    // Chat and whisper actions remain available even if a seat is eliminated,
    // but still pass full channel authorization and spoiler firewall validation.
    match action {
        CommanderNetAction::SendPublicChat { text, .. } => {
            if let Err(err) = validate_message_text(
                text,
                DEFAULT_MAX_MESSAGE_BYTES,
                DEFAULT_MAX_MESSAGE_CHARS,
                &firewall.0,
            ) {
                audit.record(
                    turn.current_tick,
                    SecurityViolationKind::MessageFirewallRejected,
                    client_bits,
                    Some(auth_seat),
                    Some(claimed_raw),
                    None,
                    err.to_string(),
                );
                return;
            }
            accepted.accepted.push((auth_seat, action.clone()));
            return;
        }
        CommanderNetAction::SendWhisper { to_seat, text, .. } => {
            let Ok(recipient) = SeatId::new(*to_seat) else {
                audit.record(
                    turn.current_tick,
                    SecurityViolationKind::InvalidWhisperChannel,
                    client_bits,
                    Some(auth_seat),
                    Some(claimed_raw),
                    None,
                    format!("whisper recipient seat {to_seat} is out of range"),
                );
                return;
            };
            if recipient == auth_seat {
                audit.record(
                    turn.current_tick,
                    SecurityViolationKind::InvalidWhisperChannel,
                    client_bits,
                    Some(auth_seat),
                    Some(claimed_raw),
                    None,
                    "whisper recipient must differ from sender",
                );
                return;
            }
            if let Err(err) = validate_message_text(
                text,
                DEFAULT_MAX_MESSAGE_BYTES,
                DEFAULT_MAX_MESSAGE_CHARS,
                &firewall.0,
            ) {
                audit.record(
                    turn.current_tick,
                    SecurityViolationKind::MessageFirewallRejected,
                    client_bits,
                    Some(auth_seat),
                    Some(claimed_raw),
                    None,
                    err.to_string(),
                );
                return;
            }
            accepted.accepted.push((auth_seat, action.clone()));
            return;
        }
        CommanderNetAction::SendAllianceWhisper { members, text, .. } => {
            let mut seat_members = Vec::with_capacity(members.len());
            for &raw in members {
                match SeatId::new(raw) {
                    Ok(s) => seat_members.push(s),
                    Err(err) => {
                        audit.record(
                            turn.current_tick,
                            SecurityViolationKind::InvalidWhisperChannel,
                            client_bits,
                            Some(auth_seat),
                            Some(claimed_raw),
                            None,
                            err.to_string(),
                        );
                        return;
                    }
                }
            }
            if let Err(err) = ChatChannel::alliance(auth_seat, &seat_members) {
                audit.record(
                    turn.current_tick,
                    SecurityViolationKind::InvalidWhisperChannel,
                    client_bits,
                    Some(auth_seat),
                    Some(claimed_raw),
                    None,
                    err.to_string(),
                );
                return;
            }
            if let Err(err) = validate_message_text(
                text,
                DEFAULT_MAX_MESSAGE_BYTES,
                DEFAULT_MAX_MESSAGE_CHARS,
                &firewall.0,
            ) {
                audit.record(
                    turn.current_tick,
                    SecurityViolationKind::MessageFirewallRejected,
                    client_bits,
                    Some(auth_seat),
                    Some(claimed_raw),
                    None,
                    err.to_string(),
                );
                return;
            }
            accepted.accepted.push((auth_seat, action.clone()));
            return;
        }
        _ => {}
    }

    // Reject gameplay actions from eliminated seats.
    if turn.is_eliminated(auth_seat) {
        audit.record(
            turn.current_tick,
            SecurityViolationKind::EliminatedSeatAction,
            client_bits,
            Some(auth_seat),
            Some(claimed_raw),
            None,
            format!("eliminated seat {auth_seat} attempted a gameplay action"),
        );
        return;
    }

    // Gameplay turn, phase, priority, and hidden-zone target checks.
    match action {
        CommanderNetAction::Concede { .. } => {}
        CommanderNetAction::KeepMulligan { .. } => {
            if !matches!(turn.session_phase, SessionPhase::Mulligan) {
                audit.record(
                    turn.current_tick,
                    SecurityViolationKind::OutOfTurnCast,
                    client_bits,
                    Some(auth_seat),
                    Some(claimed_raw),
                    None,
                    "cannot keep mulligan outside Mulligan phase",
                );
                return;
            }
        }
        CommanderNetAction::PassPriority { .. } => {
            if turn.priority_seat != Some(auth_seat) {
                audit.record(
                    turn.current_tick,
                    SecurityViolationKind::OutOfTurnCast,
                    client_bits,
                    Some(auth_seat),
                    Some(claimed_raw),
                    None,
                    format!(
                        "seat {auth_seat} tried to pass priority while {:?} holds it",
                        turn.priority_seat
                    ),
                );
                return;
            }
        }
        CommanderNetAction::PlayLand {
            card_entity_bits, ..
        } => {
            if !matches!(turn.session_phase, SessionPhase::ActiveGame)
                || turn.active_seat != auth_seat
                || turn.priority_seat != Some(auth_seat)
            {
                audit.record(
                    turn.current_tick,
                    SecurityViolationKind::OutOfTurnCast,
                    client_bits,
                    Some(auth_seat),
                    Some(claimed_raw),
                    Some(*card_entity_bits),
                    "cannot play a land out of turn or without priority",
                );
                return;
            }
            if !matches!(turn.phase_window, PhaseWindow::MainEmptyStack) {
                audit.record(
                    turn.current_tick,
                    SecurityViolationKind::WrongTimingForSorcerySpeed,
                    client_bits,
                    Some(auth_seat),
                    Some(claimed_raw),
                    Some(*card_entity_bits),
                    "cannot play a land outside main phase with empty stack",
                );
                return;
            }
            if let Some(reason) =
                check_source_ownership(*card_entity_bits, auth_seat, &lookup, &turn, client_bits)
            {
                audit.record(
                    reason.tick,
                    reason.kind,
                    reason.client_entity_bits,
                    reason.authenticated_seat,
                    Some(claimed_raw),
                    reason.target_entity_bits,
                    reason.detail,
                );
                return;
            }
        }
        CommanderNetAction::CastSpell {
            card_entity_bits,
            targets,
            is_instant_speed,
            ..
        } => {
            if !matches!(turn.session_phase, SessionPhase::ActiveGame)
                || turn.priority_seat != Some(auth_seat)
            {
                audit.record(
                    turn.current_tick,
                    SecurityViolationKind::OutOfTurnCast,
                    client_bits,
                    Some(auth_seat),
                    Some(claimed_raw),
                    Some(*card_entity_bits),
                    "cannot cast spell without priority in active game",
                );
                return;
            }
            if !*is_instant_speed
                && (turn.active_seat != auth_seat
                    || !matches!(turn.phase_window, PhaseWindow::MainEmptyStack))
            {
                audit.record(
                    turn.current_tick,
                    SecurityViolationKind::WrongTimingForSorcerySpeed,
                    client_bits,
                    Some(auth_seat),
                    Some(claimed_raw),
                    Some(*card_entity_bits),
                    "sorcery-speed spell requires own main phase with empty stack",
                );
                return;
            }
            if let Some(reason) =
                check_source_ownership(*card_entity_bits, auth_seat, &lookup, &turn, client_bits)
            {
                audit.record(
                    reason.tick,
                    reason.kind,
                    reason.client_entity_bits,
                    reason.authenticated_seat,
                    Some(claimed_raw),
                    reason.target_entity_bits,
                    reason.detail,
                );
                return;
            }
            for target in targets {
                if let Some(reason) =
                    check_target_visibility(target, auth_seat, &lookup, &turn, client_bits)
                {
                    audit.record(
                        reason.tick,
                        reason.kind,
                        reason.client_entity_bits,
                        reason.authenticated_seat,
                        Some(claimed_raw),
                        reason.target_entity_bits,
                        reason.detail,
                    );
                    return;
                }
            }
        }
        CommanderNetAction::ActivateAbility {
            source_entity_bits,
            targets,
            is_instant_speed,
            ..
        } => {
            if !matches!(turn.session_phase, SessionPhase::ActiveGame)
                || turn.priority_seat != Some(auth_seat)
            {
                audit.record(
                    turn.current_tick,
                    SecurityViolationKind::OutOfTurnCast,
                    client_bits,
                    Some(auth_seat),
                    Some(claimed_raw),
                    Some(*source_entity_bits),
                    "cannot activate ability without priority",
                );
                return;
            }
            if !*is_instant_speed
                && (turn.active_seat != auth_seat
                    || !matches!(turn.phase_window, PhaseWindow::MainEmptyStack))
            {
                audit.record(
                    turn.current_tick,
                    SecurityViolationKind::WrongTimingForSorcerySpeed,
                    client_bits,
                    Some(auth_seat),
                    Some(claimed_raw),
                    Some(*source_entity_bits),
                    "sorcery-speed ability requires own main phase with empty stack",
                );
                return;
            }
            if let Some(reason) =
                check_source_ownership(*source_entity_bits, auth_seat, &lookup, &turn, client_bits)
            {
                audit.record(
                    reason.tick,
                    reason.kind,
                    reason.client_entity_bits,
                    reason.authenticated_seat,
                    Some(claimed_raw),
                    reason.target_entity_bits,
                    reason.detail,
                );
                return;
            }
            for target in targets {
                if let Some(reason) =
                    check_target_visibility(target, auth_seat, &lookup, &turn, client_bits)
                {
                    audit.record(
                        reason.tick,
                        reason.kind,
                        reason.client_entity_bits,
                        reason.authenticated_seat,
                        Some(claimed_raw),
                        reason.target_entity_bits,
                        reason.detail,
                    );
                    return;
                }
            }
        }
        CommanderNetAction::DeclareAttack {
            attacker_bits,
            defender_seat,
            ..
        } => {
            if !matches!(turn.session_phase, SessionPhase::ActiveGame)
                || turn.active_seat != auth_seat
            {
                audit.record(
                    turn.current_tick,
                    SecurityViolationKind::OutOfTurnCast,
                    client_bits,
                    Some(auth_seat),
                    Some(claimed_raw),
                    Some(*attacker_bits),
                    "cannot declare attackers outside own turn",
                );
                return;
            }
            let Ok(defender) = SeatId::new(*defender_seat) else {
                audit.record(
                    turn.current_tick,
                    SecurityViolationKind::InvalidSeatIndex,
                    client_bits,
                    Some(auth_seat),
                    Some(claimed_raw),
                    Some(*attacker_bits),
                    format!("defender seat index {defender_seat} out of range"),
                );
                return;
            };
            if defender == auth_seat {
                audit.record(
                    turn.current_tick,
                    SecurityViolationKind::OutOfTurnCast,
                    client_bits,
                    Some(auth_seat),
                    Some(claimed_raw),
                    Some(*attacker_bits),
                    "cannot declare attack against self",
                );
                return;
            }
            if let Some(reason) =
                check_source_ownership(*attacker_bits, auth_seat, &lookup, &turn, client_bits)
            {
                audit.record(
                    reason.tick,
                    reason.kind,
                    reason.client_entity_bits,
                    reason.authenticated_seat,
                    Some(claimed_raw),
                    reason.target_entity_bits,
                    reason.detail,
                );
                return;
            }
        }
        CommanderNetAction::SendPublicChat { .. }
        | CommanderNetAction::SendWhisper { .. }
        | CommanderNetAction::SendAllianceWhisper { .. } => unreachable!("handled above"),
    }

    accepted.accepted.push((auth_seat, action.clone()));
}

struct PendingAudit {
    tick: u64,
    kind: SecurityViolationKind,
    client_entity_bits: u64,
    authenticated_seat: Option<SeatId>,
    target_entity_bits: Option<u64>,
    detail: String,
}

fn check_source_ownership(
    entity_bits: u64,
    auth_seat: SeatId,
    lookup: &EntityTierLookup<'_, '_>,
    turn: &TurnAuthorityState,
    client_bits: u64,
) -> Option<PendingAudit> {
    let entity = Entity::try_from_bits(entity_bits)?;
    if lookup.tier3_secret.contains(entity) {
        return Some(PendingAudit {
            tick: turn.current_tick,
            kind: SecurityViolationKind::HiddenZoneTargetPeek,
            client_entity_bits: client_bits,
            authenticated_seat: Some(auth_seat),
            target_entity_bits: Some(entity_bits),
            detail: "source references Tier-3 server-only entity".to_owned(),
        });
    }
    if let Ok((_, filter_opt, hand, scry, face_down, whisper, decklist, deal_terms)) =
        lookup.tier2_private.get(entity)
    {
        let is_tier2 = hand.is_some()
            || scry.is_some()
            || face_down.is_some()
            || whisper.is_some()
            || decklist.is_some()
            || deal_terms.is_some();
        if is_tier2 {
            let allowed = filter_opt.is_some_and(|f| f.allows_seat(auth_seat));
            if !allowed {
                return Some(PendingAudit {
                    tick: turn.current_tick,
                    kind: SecurityViolationKind::HiddenZoneTargetPeek,
                    client_entity_bits: client_bits,
                    authenticated_seat: Some(auth_seat),
                    target_entity_bits: Some(entity_bits),
                    detail: "source references unauthorized Tier-2 private entity".to_owned(),
                });
            }
        }
    }
    None
}

fn check_target_visibility(
    target: &NetTargetRef,
    auth_seat: SeatId,
    lookup: &EntityTierLookup<'_, '_>,
    turn: &TurnAuthorityState,
    client_bits: u64,
) -> Option<PendingAudit> {
    match target {
        NetTargetRef::PublicSeat(seat_idx) => {
            if SeatId::new(*seat_idx).is_err() {
                return Some(PendingAudit {
                    tick: turn.current_tick,
                    kind: SecurityViolationKind::InvalidSeatIndex,
                    client_entity_bits: client_bits,
                    authenticated_seat: Some(auth_seat),
                    target_entity_bits: None,
                    detail: format!("target seat index {seat_idx} is out of range"),
                });
            }
            None
        }
        NetTargetRef::HiddenZoneEntity {
            owner_seat,
            entity_bits,
        } => {
            if *owner_seat != auth_seat.index() {
                return Some(PendingAudit {
                    tick: turn.current_tick,
                    kind: SecurityViolationKind::HiddenZoneTargetPeek,
                    client_entity_bits: client_bits,
                    authenticated_seat: Some(auth_seat),
                    target_entity_bits: Some(*entity_bits),
                    detail: format!(
                        "seat {auth_seat} attempted to target hidden zone owned by seat {owner_seat}"
                    ),
                });
            }
            check_source_ownership(*entity_bits, auth_seat, lookup, turn, client_bits)
        }
        NetTargetRef::PublicEntity(entity_bits) => {
            let entity = Entity::try_from_bits(*entity_bits)?;
            if lookup.public_entities.contains(entity) {
                return None;
            }
            check_source_ownership(*entity_bits, auth_seat, lookup, turn, client_bits)
        }
    }
}

/// Fail-closed guard running before `ServerSystems::Send` that strips [`Replicated`] from any
/// entity carrying a Tier-3 server-only component and logs a [`SecurityAuditEvent`].
#[allow(clippy::type_complexity)]
pub fn audit_tier3_isolation(
    mut commands: Commands,
    turn: Res<TurnAuthorityState>,
    mut audit: ResMut<SecurityAuditLog>,
    leaked: Query<
        (
            Entity,
            Option<&AuthoritativeLibraryDeck>,
            Option<&HiddenRngSeed>,
            Option<&ReconnectSecretToken>,
        ),
        (
            With<Replicated>,
            Or<(
                With<AuthoritativeLibraryDeck>,
                With<HiddenRngSeed>,
                With<ReconnectSecretToken>,
            )>,
        ),
    >,
) {
    for (entity, deck, seed, token) in &leaked {
        let component_name = if deck.is_some() {
            "AuthoritativeLibraryDeck"
        } else if seed.is_some() {
            "HiddenRngSeed"
        } else if token.is_some() {
            "ReconnectSecretToken"
        } else {
            "Tier3Secret"
        };
        commands.entity(entity).remove::<Replicated>();
        audit.record(
            turn.current_tick,
            SecurityViolationKind::Tier3ReplicatedViolation,
            entity.to_bits(),
            None,
            None,
            Some(entity.to_bits()),
            format!("stripped accidental Replicated marker from Tier-3 {component_name}"),
        );
    }
}

/// Fail-closed guard running before `ServerSystems::Send` that inserts a deny-all
/// [`SeatVisibilityFilter::server_only`] and strips [`Replicated`] if any Tier-2 entity is
/// ever observed without a [`SeatVisibilityFilter`].
#[allow(clippy::type_complexity)]
pub fn audit_tier2_filter_guard(
    mut commands: Commands,
    turn: Res<TurnAuthorityState>,
    mut audit: ResMut<SecurityAuditLog>,
    unguarded: Query<
        Entity,
        (
            With<Replicated>,
            Without<SeatVisibilityFilter>,
            Or<(
                With<PrivateHandCard>,
                With<PrivateScryBuffer>,
                With<PrivateFaceDownSecret>,
                With<PrivateAllianceWhisper>,
                With<PrivateOwnerDecklist>,
                With<PrivateHiddenDealTerms>,
            )>,
        ),
    >,
) {
    for entity in &unguarded {
        commands
            .entity(entity)
            .insert(SeatVisibilityFilter::server_only())
            .remove::<Replicated>();
        audit.record(
            turn.current_tick,
            SecurityViolationKind::Tier2MissingFilterViolation,
            entity.to_bits(),
            None,
            None,
            Some(entity.to_bits()),
            "quarantined Tier-2 entity missing SeatVisibilityFilter",
        );
    }
}
