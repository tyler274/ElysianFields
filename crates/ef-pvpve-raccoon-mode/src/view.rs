//! Strictly redacted per-seat and spectator views protecting hidden agendas until revealed.

use serde::{Deserialize, Serialize};

use crate::session::RaccoonRaidSession;
use crate::types::{
    AllianceState, BetrayedRally, BossState, PendingBetrayalWindow, RaccoonEmblem, RaidOutcome,
    RaidPhase, SeatId, SharedLootVault, TrashPandaAgenda,
};

/// Public information about a seat visible to all viewers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicPlayerView {
    /// Seat identifier.
    pub seat: SeatId,
    /// Display name.
    pub name: String,
    /// Current HP.
    pub hp: u32,
    /// Maximum HP.
    pub max_hp: u32,
    /// Combined personal + stolen fragments held.
    pub total_fragments: u64,
    /// Combined personal + stolen curio count held.
    pub curio_count: usize,
    /// Public traitor flag (only true once betrayal commits).
    pub is_traitor: bool,
    /// Active Raccoon Emblem after betraying.
    pub raccoon_emblem: Option<RaccoonEmblem>,
    /// Active bounty escrow sitting on this seat's head.
    pub bounty_fragments: u64,
    /// Loyalist rally counterbalance stacks and bonuses.
    pub rally: BetrayedRally,
    /// Agenda revealed ONLY to the owning seat, after that seat betrays, or once the raid ends.
    pub revealed_agenda: Option<TrashPandaAgenda>,
}

/// Private secret state visible exclusively to the owning seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnSecretView {
    /// Owning seat identifier.
    pub seat: SeatId,
    /// Secret Trash-Panda agenda dealt to this seat.
    pub agenda: TrashPandaAgenda,
    /// Human-readable agenda objective description.
    pub agenda_description: String,
    /// Whether this seat has already met its agenda condition.
    pub agenda_completed: bool,
    /// Whether this seat may legally trigger betrayal right now.
    pub can_betray_now: bool,
    /// If blocked from betraying right now, explains why.
    pub betrayal_block_reason: Option<String>,
}

/// Strictly redacted projection of a [`RaccoonRaidSession`] for a single player seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerRaidView {
    /// Viewing seat.
    pub viewer: SeatId,
    /// Session identifier.
    pub session_id: String,
    /// Current turn number.
    pub turn_number: u32,
    /// Current raid phase.
    pub phase: RaidPhase,
    /// Current alliance state.
    pub alliance_state: AllianceState,
    /// Public boss state.
    pub boss: BossState,
    /// Shared central vault.
    pub vault: SharedLootVault,
    /// Total fragments currently escrowed across all traitor bounties.
    pub total_bounty_fragments: u64,
    /// Open betrayal warning banner, if any.
    pub pending_warning: Option<PendingBetrayalWindow>,
    /// Terminal outcome once finished.
    pub outcome: Option<RaidOutcome>,
    /// Private secret data exclusively for `viewer`.
    pub my_secret: Option<OwnSecretView>,
    /// Public summaries for all seats (other seats' agendas strictly redacted).
    pub players: Vec<PublicPlayerView>,
}

/// Strictly redacted spectator projection where hidden agendas stay hidden until revealed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpectatorRaidView {
    /// Session identifier.
    pub session_id: String,
    /// Current turn number.
    pub turn_number: u32,
    /// Current raid phase.
    pub phase: RaidPhase,
    /// Current alliance state.
    pub alliance_state: AllianceState,
    /// Public boss state.
    pub boss: BossState,
    /// Shared central vault.
    pub vault: SharedLootVault,
    /// Total fragments currently escrowed across all traitor bounties.
    pub total_bounty_fragments: u64,
    /// Open betrayal warning banner, if any.
    pub pending_warning: Option<PendingBetrayalWindow>,
    /// Terminal outcome once finished.
    pub outcome: Option<RaidOutcome>,
    /// Public summaries for all seats (hidden agendas omitted).
    pub players: Vec<PublicPlayerView>,
}

impl RaccoonRaidSession {
    /// Builds a strictly redacted view for `viewer`, exposing only `viewer`'s secret agenda
    /// and betrayal readiness while concealing all rivals' hidden agendas until revealed.
    pub fn player_view(&self, viewer: SeatId) -> PlayerRaidView {
        let reveal_all = self.phase == RaidPhase::Finished;

        let my_secret = self.players.get(&viewer).map(|p| {
            let (can_betray_now, betrayal_block_reason) =
                match self.check_betrayal_eligibility(viewer) {
                    Ok(()) => (true, None),
                    Err(err) => (false, Some(err.to_string())),
                };
            OwnSecretView {
                seat: viewer,
                agenda: p.agenda.clone(),
                agenda_description: p.agenda.description(),
                agenda_completed: self.is_agenda_completed(viewer),
                can_betray_now,
                betrayal_block_reason,
            }
        });

        let players = self
            .players
            .values()
            .map(|p| {
                let reveal_agenda = reveal_all || p.is_traitor || p.seat == viewer;
                PublicPlayerView {
                    seat: p.seat,
                    name: p.name.clone(),
                    hp: p.hp,
                    max_hp: p.max_hp,
                    total_fragments: p.total_fragments(),
                    curio_count: p.total_curio_count(),
                    is_traitor: p.is_traitor,
                    raccoon_emblem: p.raccoon_emblem.clone(),
                    bounty_fragments: self
                        .bounty_escrow
                        .get(&p.seat)
                        .map(|b| b.fragments)
                        .unwrap_or(0),
                    rally: p.rally.clone(),
                    revealed_agenda: reveal_agenda.then(|| p.agenda.clone()),
                }
            })
            .collect();

        PlayerRaidView {
            viewer,
            session_id: self.session_id.clone(),
            turn_number: self.turn_number,
            phase: self.phase,
            alliance_state: self.alliance_state.clone(),
            boss: self.boss.clone(),
            vault: self.vault.clone(),
            total_bounty_fragments: self.total_bounty_fragments(),
            pending_warning: self.pending_warning.clone(),
            outcome: self.outcome.clone(),
            my_secret,
            players,
        }
    }

    /// Builds a strictly redacted spectator view (no private agendas or betrayal readiness).
    pub fn spectator_view(&self) -> SpectatorRaidView {
        let reveal_all = self.phase == RaidPhase::Finished;
        let players = self
            .players
            .values()
            .map(|p| PublicPlayerView {
                seat: p.seat,
                name: p.name.clone(),
                hp: p.hp,
                max_hp: p.max_hp,
                total_fragments: p.total_fragments(),
                curio_count: p.total_curio_count(),
                is_traitor: p.is_traitor,
                raccoon_emblem: p.raccoon_emblem.clone(),
                bounty_fragments: self
                    .bounty_escrow
                    .get(&p.seat)
                    .map(|b| b.fragments)
                    .unwrap_or(0),
                rally: p.rally.clone(),
                revealed_agenda: (reveal_all || p.is_traitor).then(|| p.agenda.clone()),
            })
            .collect();

        SpectatorRaidView {
            session_id: self.session_id.clone(),
            turn_number: self.turn_number,
            phase: self.phase,
            alliance_state: self.alliance_state.clone(),
            boss: self.boss.clone(),
            vault: self.vault.clone(),
            total_bounty_fragments: self.total_bounty_fragments(),
            pending_warning: self.pending_warning.clone(),
            outcome: self.outcome.clone(),
            players,
        }
    }
}
