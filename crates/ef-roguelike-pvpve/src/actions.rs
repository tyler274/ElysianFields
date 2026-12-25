//! Player actions, emitted events, and typed errors for the PvPvE betrayal layer.

use ef_mtg_rules::PlayerId;
use ef_roguelike_core::NodeId;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::allegiance::BetrayalMode;

/// Commands submitted by a seated player during a PvPvE raid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RaccoonAction {
    /// Quietly adopt the covert raccoon role while remaining in the Loyalist pool.
    EnterCovertRaccoon,
    /// Search a domain node's trash cans deterministically for gold and contraband curios.
    RummageTrashcan {
        /// Domain node being scavenged.
        node_id: NodeId,
        /// Deterministic roll seed supplied by the host or command log.
        seed_roll: u64,
    },
    /// Siphon gold out of the shared party loot pool into personal covert stash.
    SkimSharedLoot {
        /// Gold amount to siphon from `shared_loot_gold`.
        amount: u32,
    },
    /// Secretly plant a negative curio onto another seated player.
    SlipNegativeCurio {
        /// Target seat receiving the planted curio.
        victim: PlayerId,
        /// Identifier of the negative curio being slipped.
        curio_id: String,
    },
    /// Publicly break ranks and detach from the Loyalist squad HP pool.
    TriggerOvertBetrayal {
        /// Chosen overt betrayal stance.
        mode: BetrayalMode,
    },
    /// Accept a Trash Syndicate partnership offered by `inviter`.
    AcceptSyndicate {
        /// Seat hosting the open syndicate invitation or existing syndicate.
        inviter: PlayerId,
    },
    /// Formally accuse another seat of being a covert raccoon.
    AccuseSeat {
        /// Seat being accused of covert sabotage.
        suspect: PlayerId,
    },
    /// Attempt to flee via the Dumpster Escape Pod once stash meets the lobby target.
    AttemptDumpsterExtraction,
}

/// Deterministic events emitted after applying a valid [`RaccoonAction`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PvPvEEvent {
    /// A Loyalist secretly slipped into the covert raccoon stance.
    EnteredCovert {
        /// Seat entering covert play.
        player: PlayerId,
    },
    /// A raccoon scavenged a domain node's trash cans.
    TrashcanRummaged {
        /// Seat performing the rummage.
        player: PlayerId,
        /// Node rummaged.
        node_id: NodeId,
        /// Gold discovered and added to stolen/stash totals.
        gold_found: u32,
        /// Contraband curio discovered, if any.
        curio_found: Option<String>,
        /// Suspicion added (zero for already-overt raccoons).
        suspicion_delta: u8,
        /// Resulting suspicion score after the rummage (zero for overt raccoons).
        new_suspicion: u8,
    },
    /// Gold was skimmed from the shared pool into covert loot.
    SharedLootSkimmed {
        /// Seat skimming the pool.
        player: PlayerId,
        /// Gold transferred out of `shared_loot_gold`.
        amount: u32,
        /// Suspicion gained from the theft.
        suspicion_delta: u8,
        /// Resulting suspicion score after the theft.
        new_suspicion: u8,
    },
    /// A negative curio was planted on another seat.
    NegativeCurioPlanted {
        /// Seat planting the curio.
        actor: PlayerId,
        /// Seat receiving the planted curio.
        victim: PlayerId,
        /// Negative curio identifier.
        curio_id: String,
        /// Suspicion gained from the sabotage.
        suspicion_delta: u8,
        /// Resulting suspicion score after planting.
        new_suspicion: u8,
    },
    /// A covert raccoon was unmasked automatically at 100 suspicion or by accusation.
    RaccoonUnmasked {
        /// Exposed seat.
        player: PlayerId,
        /// Accusing seat if unmasked via `AccuseSeat`, or `None` for auto-unmask.
        by_accuser: Option<PlayerId>,
        /// Resulting overt betrayal stance.
        mode: BetrayalMode,
        /// Bounty gold placed on the exposed raccoon.
        bounty_gold: u32,
    },
    /// A player voluntarily declared overt betrayal.
    OvertBetrayalTriggered {
        /// Betraying seat.
        player: PlayerId,
        /// Chosen overt betrayal stance.
        mode: BetrayalMode,
        /// Newly detached personal health pool.
        personal_hp: u32,
        /// Bounty gold placed on the traitor.
        bounty_gold: u32,
        /// Initial stash value converted from covert loot.
        stash_value: u32,
    },
    /// Two raccoons formed or expanded a Trash Syndicate.
    SyndicateFormedOrJoined {
        /// Syndicate identifier shared by allied members.
        syndicate_id: u8,
        /// Inviting seat.
        inviter: PlayerId,
        /// Newly joined seat.
        member: PlayerId,
    },
    /// An accusation correctly exposed a covert raccoon and awarded bounty gold.
    TrueAccusationRewarded {
        /// Seat making the accurate accusation.
        accuser: PlayerId,
        /// Exposed covert raccoon seat.
        suspect: PlayerId,
        /// Bounty gold added to the Loyalist shared pool.
        bounty_awarded: u32,
    },
    /// An accusation wrongly targeted an innocent Loyalist.
    FalseAccusationPenalized {
        /// Seat making the false accusation.
        accuser: PlayerId,
        /// Innocent seat falsely accused.
        suspect: PlayerId,
        /// Compensation gold credited to the table.
        compensation_paid: u32,
        /// Chaos meter increase applied to the raid.
        chaos_delta: u32,
    },
    /// An overt raccoon or Trash Syndicate met the stash target and extracted.
    DumpsterExtractionSucceeded {
        /// Sorted winning raccoon seat IDs.
        winners: Vec<PlayerId>,
        /// Total stash value extracted.
        stash_value: u32,
    },
    /// Presentation hook cue emitted for Stage3D stingers and sound design.
    Stage3dCue {
        /// Stable cue identifier (e.g. `"aha-trashcan-betrayal-stinger"`).
        cue_id: String,
    },
}

/// Typed failures returned when a PvPvE betrayal action is rejected.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PvPvEError {
    /// Lobby rule is `PureCoOpOnly`; betrayal actions are disabled.
    #[error("PvPvE betrayal actions are disabled in PureCoOpOnly lobbies")]
    BetrayalDisabled,
    /// Referenced player seat does not exist in this raid.
    #[error("unknown seat {0}")]
    UnknownSeat(PlayerId),
    /// Action is illegal for the actor's (or target's) current allegiance state.
    #[error("invalid transition for seat {player}: cannot perform {action}")]
    InvalidTransition {
        /// Seat attempting the invalid action.
        player: PlayerId,
        /// Action label for diagnostics.
        action: &'static str,
    },
    /// Shared party loot pool cannot cover the requested skim amount.
    #[error("insufficient shared loot: requested {requested}, available {available}")]
    InsufficientSharedLoot {
        /// Amount attempted to skim.
        requested: u32,
        /// Remaining gold in `shared_loot_gold`.
        available: u32,
    },
    /// Raccoon or syndicate stash is below the lobby extraction requirement.
    #[error("insufficient extraction stash: current {current}, required {required}")]
    InsufficientStash {
        /// Current personal or pooled syndicate stash value.
        current: u32,
        /// Target stash value set by `BetrayalLobbyRule`.
        required: u32,
    },
    /// Trash Syndicate cannot accept another member without exceeding `max_syndicate_size`.
    #[error("trash syndicate {syndicate_id} is full (max size {max_size})")]
    SyndicateFull {
        /// Syndicate identifier that reached capacity.
        syndicate_id: u8,
        /// Maximum allowed syndicate size for the lobby.
        max_size: usize,
    },
    /// Seat attempted to formally accuse itself.
    #[error("seat {0} cannot accuse itself")]
    SelfAccusation(PlayerId),
    /// Action attempted to target the actor's own faction where forbidden.
    #[error("seat {actor} cannot target same-faction seat {target}")]
    CannotTargetSameFaction {
        /// Acting seat.
        actor: PlayerId,
        /// Forbidden same-faction target seat.
        target: PlayerId,
    },
}
