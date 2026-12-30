//! Wave O clean-room MTG/Commander mechanics kernel (`g169_facedown_exile_phasing_politics`).
//!
//! Covers 4 CR-cited mechanic clusters while reusing existing `ef-mtg-rules` types:
//! 1. **Morph / Megamorph / Disguise / Cloak / Manifest** (CR 702.37, 702.168, 701.34,
//!    701.58, 708, 116.2b) reusing [`FaceDownCardKind`], [`FaceDownError`], [`FaceDownMethod`],
//!    [`FaceDownPermanentState`], and [`TurnFaceUpOutcome`].
//! 2. **Cast-from-Exile / Plot / Foretell / Madness / Escape** (CR 702.143, 702.170,
//!    702.35, 702.138) reusing [`ExiledPlanCard`], [`ExiledPlanError`], [`ManaCost`],
//!    [`ManaError`], [`ManaPool`], and [`ZoneKind`].
//! 3. **Phasing / Flicker / Blink / Oblivion-Ring LTB-vs-ETB & Until-Leaves Exile**
//!    (CR 702.26, 610.3, 603.6) reusing [`PhasingState`] and [`PhasingTransitionOutcome`].
//! 4. **Multiplayer Politics & Alternate Win/Loss** (CR 104.3, 119.7, 701.38, 722, 725)
//!    reusing [`RulesGoadTracker`], [`RulesInitiativeState`], [`RulesMonarchState`], and
//!    [`RulesUndercityRoom`].

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::commander::{
    RulesGoadTracker, RulesInitiativeState, RulesMonarchState, RulesUndercityRoom,
};
use crate::g158_morph_mutate_classes_split::{
    FaceDownCardKind, FaceDownError, FaceDownMethod, FaceDownPermanentState, PhasingState,
    PhasingTransitionOutcome, TurnFaceUpOutcome,
};
use crate::g160_suspect_dfc_tokens_evasion::{ExiledPlanCard, ExiledPlanError};
use crate::ids::{ObjectId, PlayerId};
use crate::mana::{ManaCost, ManaError, ManaPool};
use crate::zones::ZoneKind;

// ============================================================================
// 1. Morph / Megamorph / Disguise / Cloak / Manifest (CR 702.37, 702.168, 701.34, 701.58, 708)
// ============================================================================

/// Errors produced when attempting a paid face-up special action (CR 116.2b).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FaceUpPaymentError {
    /// Underlying face-down rule rejected the flip (already face up or non-creature manifest/cloak).
    #[error("cannot turn face up: {0}")]
    FaceDown(#[from] FaceDownError),
    /// Mana pool could not pay the turn-face-up cost.
    #[error("mana payment failed for turn-face-up action: {0}")]
    Mana(#[from] ManaError),
}

/// Turns a face-down permanent face up atomically after paying `cost` (CR 116.2b).
///
/// Does not use the stack. If either the legality check or mana payment fails, both
/// `perm` and `pool` remain unchanged.
pub fn turn_face_up_with_cost(
    perm: &mut FaceDownPermanentState,
    pool: &mut ManaPool,
    cost: &ManaCost,
) -> Result<TurnFaceUpOutcome, FaceUpPaymentError> {
    if !perm.is_face_down {
        return Err(FaceUpPaymentError::FaceDown(FaceDownError::AlreadyFaceUp {
            object_id: perm.object_id,
        }));
    }
    if matches!(
        perm.method,
        FaceDownMethod::Manifest | FaceDownMethod::Cloak
    ) && !matches!(perm.card_kind, FaceDownCardKind::Creature { .. })
    {
        return Err(FaceUpPaymentError::FaceDown(
            FaceDownError::NotCreatureCard {
                object_id: perm.object_id,
                method: perm.method,
            },
        ));
    }

    let mut working_pool = *pool;
    working_pool.spend_cost(cost)?;
    let outcome = perm.turn_face_up()?;
    *pool = working_pool;
    Ok(outcome)
}

/// Returns the generic Ward mana tax protecting a face-down permanent (`2` for Disguise/Cloak).
#[must_use]
pub const fn face_down_ward_tax(perm: &FaceDownPermanentState) -> u32 {
    if perm.has_ward_two() { 2 } else { 0 }
}

/// Record emitted when a face-down permanent leaves the battlefield and is revealed (CR 708.9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaceDownRevealOutcome {
    /// Object ID of the card that left the battlefield.
    pub object_id: ObjectId,
    /// Printed card definition ID revealed to all players.
    pub revealed_card_def: String,
    /// Destination zone.
    pub destination: ZoneKind,
    /// Whether the card was face down prior to leaving (requiring mandatory reveal).
    pub was_revealed: bool,
}

/// Reveals a face-down permanent leaving the battlefield (CR 708.9).
#[must_use]
pub fn reveal_face_down_on_leave(
    perm: &mut FaceDownPermanentState,
    destination: ZoneKind,
) -> FaceDownRevealOutcome {
    let was_revealed = perm.is_face_down;
    perm.is_face_down = false;
    FaceDownRevealOutcome {
        object_id: perm.object_id,
        revealed_card_def: perm.card_def_id.as_str().to_owned(),
        destination,
        was_revealed,
    }
}

// ============================================================================
// 2. Cast-from-Exile / Plot / Foretell / Madness / Escape
//    (CR 702.143, 702.170, 702.35, 702.138)
// ============================================================================

/// Errors produced when casting a plotted or foretold card with mana payment.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PlannedExileCastError {
    /// Plot or Foretell timing/ownership/reuse gate rejected the cast.
    #[error("planned exile cast rejected: {0}")]
    Plan(#[from] ExiledPlanError),
    /// Mana pool could not cover the foretell generic cost.
    #[error("mana payment failed for planned exile cast: {0}")]
    Mana(#[from] ManaError),
}

/// Casts a plotted or foretold card from exile, atomically paying any required generic cost.
pub fn cast_planned_from_exile_with_mana(
    card: &mut ExiledPlanCard,
    actor: PlayerId,
    current_turn: u32,
    sorcery_speed: bool,
    pool: &mut ManaPool,
) -> Result<u32, PlannedExileCastError> {
    let mut working_card = card.clone();
    let generic_due = working_card.cast_from_exile(actor, current_turn, sorcery_speed)?;
    let mut working_pool = *pool;
    if generic_due > 0 {
        let cost = ManaCost::new(vec![crate::mana::ManaSymbol::Generic(generic_due)]);
        working_pool.spend_cost(&cost)?;
    }
    *card = working_card;
    *pool = working_pool;
    Ok(generic_due)
}

/// Lifecycle state of a card discarded via Madness (CR 702.35).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MadnessStatus {
    /// Exiled pending player's choice to cast or decline.
    PendingExileTrigger,
    /// Player cast the card using its Madness cost.
    CastFromExile,
    /// Player declined or could not pay; card moved to owner's graveyard.
    MovedToGraveyard,
}

/// Errors produced by Madness cast resolution (CR 702.35).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MadnessError {
    /// Only the owner may cast their Madness card.
    #[error("actor {actor} does not own madness card owned by {owner}")]
    NotOwner {
        /// Acting player.
        actor: PlayerId,
        /// Card owner.
        owner: PlayerId,
    },
    /// Madness trigger window is no longer pending.
    #[error("madness card {object_id} is no longer pending in exile ({status:?})")]
    NotPending {
        /// Card object ID.
        object_id: ObjectId,
        /// Current lifecycle state.
        status: MadnessStatus,
    },
    /// Mana pool could not cover the Madness cost.
    #[error("mana payment failed for madness cast: {0}")]
    Mana(#[from] ManaError),
}

/// Runtime state tracking a single discarded Madness card (CR 702.35).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MadnessState {
    /// Object ID of the discarded card in exile.
    pub object_id: ObjectId,
    /// Card owner.
    pub owner: PlayerId,
    /// Current Madness lifecycle state.
    pub status: MadnessStatus,
}

impl MadnessState {
    /// Discards a Madness card into exile, opening its cast trigger window (CR 702.35a).
    #[must_use]
    pub const fn discard_to_exile(object_id: ObjectId, owner: PlayerId) -> Self {
        Self {
            object_id,
            owner,
            status: MadnessStatus::PendingExileTrigger,
        }
    }

    /// Casts the exiled Madness card (CR 702.35a: ignores normal timing restriction).
    pub fn cast(
        &mut self,
        actor: PlayerId,
        pool: &mut ManaPool,
        madness_cost: &ManaCost,
    ) -> Result<ZoneKind, MadnessError> {
        if actor != self.owner {
            return Err(MadnessError::NotOwner {
                actor,
                owner: self.owner,
            });
        }
        if self.status != MadnessStatus::PendingExileTrigger {
            return Err(MadnessError::NotPending {
                object_id: self.object_id,
                status: self.status,
            });
        }
        let mut working_pool = *pool;
        working_pool.spend_cost(madness_cost)?;
        *pool = working_pool;
        self.status = MadnessStatus::CastFromExile;
        Ok(ZoneKind::Stack)
    }

    /// Declines casting via Madness, routing the card to its owner's graveyard (CR 702.35a).
    pub fn decline(&mut self) -> Result<ZoneKind, MadnessError> {
        if self.status != MadnessStatus::PendingExileTrigger {
            return Err(MadnessError::NotPending {
                object_id: self.object_id,
                status: self.status,
            });
        }
        self.status = MadnessStatus::MovedToGraveyard;
        Ok(ZoneKind::Graveyard)
    }
}

/// Errors produced when attempting to cast a card with Escape (CR 702.138).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EscapeError {
    /// Escape may only be cast from the owner's graveyard (CR 702.138a).
    #[error("escape requires graveyard origin, got {origin:?}")]
    NotInGraveyard {
        /// Actual origin zone.
        origin: ZoneKind,
    },
    /// Fewer distinct graveyard cards supplied than required.
    #[error("escape requires exiling {required} other graveyard cards, got {provided}")]
    InsufficientFodder {
        /// Required fodder count.
        required: usize,
        /// Supplied fodder count.
        provided: usize,
    },
    /// Escape card cannot exile itself to pay its own Escape cost.
    #[error("escape card {object_id} cannot exile itself")]
    CannotExileSelf {
        /// Escaping card object ID.
        object_id: ObjectId,
    },
    /// Duplicate fodder card ID supplied.
    #[error("duplicate escape fodder card {object_id}")]
    DuplicateFodder {
        /// Duplicated card ID.
        object_id: ObjectId,
    },
    /// Supplied fodder card is not present in the graveyard.
    #[error("escape fodder {object_id} is not in the graveyard")]
    FodderMissingFromGraveyard {
        /// Missing fodder card ID.
        object_id: ObjectId,
    },
    /// Mana pool could not cover the Escape mana cost.
    #[error("mana payment failed for escape cast: {0}")]
    Mana(#[from] ManaError),
}

/// Outcome of casting a card with Escape from the graveyard (CR 702.138).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EscapeOutcome {
    /// Object ID placed onto the stack.
    pub escaped_card: ObjectId,
    /// Other graveyard cards exiled as part of the Escape cost.
    pub exiled_fodder: Vec<ObjectId>,
    /// Remaining cards left in the graveyard.
    pub remaining_graveyard: Vec<ObjectId>,
}

/// Casts `card_id` with Escape from `graveyard`, exiling `fodder_ids` and paying `escape_cost`.
pub fn cast_with_escape(
    card_id: ObjectId,
    origin: ZoneKind,
    required_exile_count: usize,
    escape_cost: &ManaCost,
    pool: &mut ManaPool,
    graveyard: &mut Vec<ObjectId>,
    fodder_ids: &[ObjectId],
) -> Result<EscapeOutcome, EscapeError> {
    if origin != ZoneKind::Graveyard {
        return Err(EscapeError::NotInGraveyard { origin });
    }
    if fodder_ids.len() < required_exile_count {
        return Err(EscapeError::InsufficientFodder {
            required: required_exile_count,
            provided: fodder_ids.len(),
        });
    }

    let mut seen = BTreeSet::new();
    for &fid in fodder_ids {
        if fid == card_id {
            return Err(EscapeError::CannotExileSelf { object_id: card_id });
        }
        if !seen.insert(fid) {
            return Err(EscapeError::DuplicateFodder { object_id: fid });
        }
        if !graveyard.contains(&fid) {
            return Err(EscapeError::FodderMissingFromGraveyard { object_id: fid });
        }
    }

    let mut working_pool = *pool;
    working_pool.spend_cost(escape_cost)?;

    *pool = working_pool;
    graveyard.retain(|id| *id != card_id && !seen.contains(id));
    Ok(EscapeOutcome {
        escaped_card: card_id,
        exiled_fodder: fodder_ids.to_vec(),
        remaining_graveyard: graveyard.clone(),
    })
}

// ============================================================================
// 3. Phasing / Flicker / Blink / Oblivion-Ring LTB-vs-ETB & Until-Leaves Exile
//    (CR 702.26, 610.3, 603.6)
// ============================================================================

/// Summary of phasing a host permanent together with indirectly phased attachments (CR 702.26g).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndirectPhasingOutcome {
    /// Host transition result (always `triggers_ltb == false` and `triggers_etb == false`).
    pub host_transition: PhasingTransitionOutcome,
    /// Object IDs of attachments phased out/in indirectly with the host.
    pub indirectly_phased_attachments: Vec<ObjectId>,
}

/// Phases a host permanent and all of its attachments out indirectly (CR 702.26g).
#[must_use]
pub fn phase_out_with_attachments(
    host: &mut PhasingState,
    attached_ids: &[ObjectId],
) -> IndirectPhasingOutcome {
    let host_transition = host.phase_out();
    IndirectPhasingOutcome {
        host_transition,
        indirectly_phased_attachments: attached_ids.to_vec(),
    }
}

/// Phases a host permanent and all indirectly phased attachments back in before untap (CR 702.26a/g).
#[must_use]
pub fn phase_in_with_attachments(
    host: &mut PhasingState,
    attached_ids: &[ObjectId],
) -> IndirectPhasingOutcome {
    let host_transition = host.phase_in_before_untap();
    IndirectPhasingOutcome {
        host_transition,
        indirectly_phased_attachments: attached_ids.to_vec(),
    }
}

/// Timing model for exile-until-banisher-leaves permanents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExileBanishKind {
    /// Classic two-trigger template (Oblivion Ring): LTB before ETB strands target permanently.
    LegacyTwoTrigger,
    /// Modern one-shot duration (CR 610.3): banisher leaving before ETB never exiles target.
    UntilLeavesBattlefield,
}

/// Resulting state of a banished target after ETB/LTB resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BanishTargetLocation {
    /// Target remained on the battlefield (never exiled).
    StillOnBattlefield,
    /// Target is currently exiled beneath the banisher.
    ExiledUnderBanisher,
    /// Target is permanently stranded in exile (legacy LTB resolved before ETB).
    PermanentlyExiled,
    /// Target returned to the battlefield after the banisher left.
    ReturnedToBattlefield,
}

/// Deterministic state machine comparing Oblivion Ring vs Banishing Light timing (CR 610.3 / 603.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExileBanishState {
    /// Banisher permanent ID.
    pub banisher_id: ObjectId,
    /// Target permanent ID.
    pub target_id: ObjectId,
    /// Timing rule (`LegacyTwoTrigger` vs `UntilLeavesBattlefield`).
    pub kind: ExileBanishKind,
    /// Whether the banisher is still on the battlefield.
    pub banisher_on_battlefield: bool,
    /// Current location of the target permanent.
    pub target_location: BanishTargetLocation,
}

impl ExileBanishState {
    /// Creates a new exile banisher awaiting ETB resolution.
    #[must_use]
    pub const fn new(banisher_id: ObjectId, target_id: ObjectId, kind: ExileBanishKind) -> Self {
        Self {
            banisher_id,
            target_id,
            kind,
            banisher_on_battlefield: true,
            target_location: BanishTargetLocation::StillOnBattlefield,
        }
    }

    /// Banisher leaves the battlefield (either before or after its ETB resolves).
    pub fn on_banisher_leaves(&mut self) -> BanishTargetLocation {
        if !self.banisher_on_battlefield {
            return self.target_location;
        }
        self.banisher_on_battlefield = false;
        if self.target_location == BanishTargetLocation::ExiledUnderBanisher {
            self.target_location = BanishTargetLocation::ReturnedToBattlefield;
        }
        self.target_location
    }

    /// Resolves the banisher's ETB exile effect.
    pub fn resolve_etb(&mut self) -> BanishTargetLocation {
        if self.target_location != BanishTargetLocation::StillOnBattlefield {
            return self.target_location;
        }
        if self.banisher_on_battlefield {
            self.target_location = BanishTargetLocation::ExiledUnderBanisher;
        } else {
            match self.kind {
                // Oblivion Ring LTB already fired on an empty exile link -> target exiled forever.
                ExileBanishKind::LegacyTwoTrigger => {
                    self.target_location = BanishTargetLocation::PermanentlyExiled;
                }
                // CR 610.3: event duration already ended -> target is never exiled.
                ExileBanishKind::UntilLeavesBattlefield => {
                    self.target_location = BanishTargetLocation::StillOnBattlefield;
                }
            }
        }
        self.target_location
    }
}

// ============================================================================
// 4. Multiplayer Politics & Alternate Win/Loss (CR 104.3, 119.7, 701.38, 722, 725)
// ============================================================================

/// Active rule lock modifying win/loss or life total changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutcomeLockKind {
    /// Player cannot win the game (Abyssal Persecutor pattern, CR 104.3h).
    CantWin,
    /// Player cannot lose the game (Platinum Angel pattern, CR 104.3h).
    CantLose,
    /// Player's life total cannot change (Platinum Emperion pattern, CR 119.7/119.8).
    LifeTotalCantChange,
}

/// Verdict returned by win/loss evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutcomeVerdict {
    /// Game continues; attempt was blocked by an active lock.
    BlockedByLock,
    /// Attempt succeeded; player wins.
    PlayerWins(PlayerId),
    /// Attempt succeeded; player loses.
    PlayerLoses(PlayerId),
}

/// Tracks win/loss locks and life totals across a multiplayer pod (CR 104.3 / 119.7).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PodOutcomeRules {
    locks: BTreeMap<PlayerId, BTreeSet<OutcomeLockKind>>,
    life: BTreeMap<PlayerId, i32>,
}

impl PodOutcomeRules {
    /// Creates a new outcome tracker initialized with starting life for each player.
    #[must_use]
    pub fn with_players(players: &[(PlayerId, i32)]) -> Self {
        let mut life = BTreeMap::new();
        for &(p, hp) in players {
            let _ = life.insert(p, hp);
        }
        Self {
            locks: BTreeMap::new(),
            life,
        }
    }

    /// Grants `lock` to `player`.
    pub fn add_lock(&mut self, player: PlayerId, lock: OutcomeLockKind) {
        let _ = self.locks.entry(player).or_default().insert(lock);
    }

    /// Removes `lock` from `player`.
    pub fn remove_lock(&mut self, player: PlayerId, lock: OutcomeLockKind) {
        if let Some(set) = self.locks.get_mut(&player) {
            let _ = set.remove(&lock);
        }
    }

    /// Returns `true` if `player` currently holds `lock`.
    #[must_use]
    pub fn has_lock(&self, player: PlayerId, lock: OutcomeLockKind) -> bool {
        self.locks.get(&player).is_some_and(|s| s.contains(&lock))
    }

    /// Current life total of `player`.
    #[must_use]
    pub fn life_of(&self, player: PlayerId) -> i32 {
        self.life.get(&player).copied().unwrap_or(0)
    }

    /// Applies a signed life total change, honoring `LifeTotalCantChange` (CR 119.7/119.8).
    /// Returns `(updated_life, did_change)`.
    pub fn apply_life_change(&mut self, player: PlayerId, delta: i32) -> (i32, bool) {
        let current = self.life_of(player);
        if self.has_lock(player, OutcomeLockKind::LifeTotalCantChange) || delta == 0 {
            return (current, false);
        }
        let next = current.saturating_add(delta);
        let _ = self.life.insert(player, next);
        (next, true)
    }

    /// Evaluates a direct loss condition (lethal life, poison, empty library).
    #[must_use]
    pub fn check_loss(&self, player: PlayerId, condition_met: bool) -> OutcomeVerdict {
        if !condition_met || self.has_lock(player, OutcomeLockKind::CantLose) {
            OutcomeVerdict::BlockedByLock
        } else {
            OutcomeVerdict::PlayerLoses(player)
        }
    }

    /// Evaluates an alternate win condition against `opponents` (CR 104.3h).
    #[must_use]
    pub fn check_alternate_win(
        &self,
        candidate: PlayerId,
        opponents: &[PlayerId],
    ) -> OutcomeVerdict {
        if self.has_lock(candidate, OutcomeLockKind::CantWin) {
            return OutcomeVerdict::BlockedByLock;
        }
        if opponents
            .iter()
            .any(|&opp| self.has_lock(opp, OutcomeLockKind::CantLose))
        {
            return OutcomeVerdict::BlockedByLock;
        }
        OutcomeVerdict::PlayerWins(candidate)
    }
}

/// Result of combat damage potentially stealing Monarch and/or Initiative in a 4p pod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodCrownTransfer {
    /// Whether Monarch transferred to the attacker.
    pub monarch_stolen: bool,
    /// Updated Monarch holder.
    pub monarch: Option<PlayerId>,
    /// Undercity room entered when Initiative transferred, if any.
    pub initiative_room: Option<RulesUndercityRoom>,
    /// Updated Initiative holder.
    pub initiative_holder: Option<PlayerId>,
}

/// Coordinates Monarch, Initiative, and Goad transitions in a multiplayer pod (CR 701.38 / 722 / 725).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PodPoliticsCoordinator {
    /// Monarch tracker (CR 724).
    pub monarch: RulesMonarchState,
    /// Initiative tracker (CR 725).
    pub initiative: RulesInitiativeState,
    /// Goad tracker (CR 701.15 / 701.38).
    pub goad: RulesGoadTracker,
}

impl PodPoliticsCoordinator {
    /// Creates an empty 4-player pod politics coordinator.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            monarch: RulesMonarchState::new(),
            initiative: RulesInitiativeState::new(),
            goad: RulesGoadTracker::new(),
        }
    }

    /// Resolves combat damage by `attacker` to `damaged`, stealing Monarch and Initiative.
    pub fn on_combat_damage(&mut self, attacker: PlayerId, damaged: PlayerId) -> PodCrownTransfer {
        let monarch_stolen = self.monarch.transfer_on_combat_damage(attacker, damaged);
        let initiative_room = self.initiative.steal_on_combat_damage(attacker, damaged);
        PodCrownTransfer {
            monarch_stolen,
            monarch: self.monarch.current(),
            initiative_room,
            initiative_holder: self.initiative.holder(),
        }
    }

    /// Cleans up Monarch, Initiative, and Goad effects when `departed` leaves the pod.
    pub fn on_player_left_game(&mut self, departed: PlayerId, next_active: Option<PlayerId>) {
        self.monarch.on_player_left_game(departed, next_active);
        self.initiative.on_player_left_game(departed, next_active);
        self.goad.on_player_left_game(departed);
    }
}
