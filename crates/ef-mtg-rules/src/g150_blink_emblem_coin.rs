//! Wave G150.2 clean-room rules mechanics kernel covering:
//! - Temporary exile-and-return blink (CR 701.15 / CR 400.7), including delayed end-step return
//!   and token cessation (CR 111.8 / CR 704.5d).
//! - Manifest / face-down blink (CR 701.34 / CR 708): permanents return face-up with full printed
//!   characteristics; instants and sorceries remain in exile.
//! - Counters on exiled cards (CR 702.62 Suspend Time counters, Silver, Hit, Cage, and custom
//!   markers) with upkeep ticking and free-cast triggers.
//! - Command-zone emblem effect registry (CR 114) wrapping [`crate::planeswalker::EmblemRegistry`]
//!   with immutability guards plus passive and triggered effect queries.
//! - Deterministic coin-flip queue (CR 705) wrapping [`crate::random_and_choices::DieRollQueue`]
//!   with scripted FIFO outcomes, seeded fallback, and win/lose/face trigger matching.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ids::{CardDefId, ObjectId, PlayerId, ZoneId};
use crate::planeswalker::{EmblemDescriptor, EmblemRegistry, MAX_EMBLEMS_PER_REGISTRY};
use crate::random_and_choices::{DEFAULT_DIE_ROLL_SEED, DieRollQueue};
use crate::state::{CounterKind, GameState, PermanentState, TapState};
use crate::zones::ZoneKind;

/// Hard ceiling on pending delayed blink returns preventing unbounded allocation.
pub const MAX_PENDING_BLINKS: usize = 256;

/// Hard ceiling on registered emblem effect descriptors (matches [`MAX_EMBLEMS_PER_REGISTRY`]).
pub const MAX_EMBLEM_EFFECTS: usize = MAX_EMBLEMS_PER_REGISTRY;

/// Hard ceiling on registered coin-flip triggers preventing unbounded growth.
pub const MAX_COIN_FLIP_TRIGGERS: usize = 128;

/// Card definition key assigned to face-down manifested creatures on the battlefield.
pub const MANIFEST_FACE_DOWN_DEF: &str = "manifest_face_down";

// ---------------------------------------------------------------------------
// 1. Temporary Exile-and-Return Blink (CR 701.15 / CR 400.7)
// ---------------------------------------------------------------------------

/// Timing mode for a temporary exile-and-return blink effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlinkTiming {
    /// Exiles and immediately returns the permanent under its owner's control.
    Immediate,
    /// Exiles now and schedules return at the beginning of the next end step.
    EndStep,
}

/// Request specification for blinking a single battlefield permanent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TargetBlink {
    /// Permanent object ID currently on the battlefield.
    pub target_id: ObjectId,
    /// Immediate or delayed end-step return timing.
    pub timing: BlinkTiming,
    /// Whether the target is a token (tokens exiled cease to exist and never return).
    pub is_token: bool,
}

impl TargetBlink {
    /// Creates an immediate non-token blink request.
    #[must_use]
    pub const fn immediate(target_id: ObjectId) -> Self {
        Self {
            target_id,
            timing: BlinkTiming::Immediate,
            is_token: false,
        }
    }

    /// Creates a delayed end-step non-token blink request.
    #[must_use]
    pub const fn end_step(target_id: ObjectId) -> Self {
        Self {
            target_id,
            timing: BlinkTiming::EndStep,
            is_token: false,
        }
    }

    /// Marks this blink request as targeting a token permanent.
    #[must_use]
    pub const fn as_token(mut self) -> Self {
        self.is_token = true;
        self
    }
}

/// Flags capturing ephemeral battlefield markers stripped when a permanent is blinked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BlinkClearedMarkers {
    /// Whether the permanent carried a Blitz marker prior to exile.
    pub blitzed: bool,
    /// Whether the permanent was tracked as a Battle prior to exile.
    pub battle: bool,
    /// Whether the permanent was attacking prior to exile.
    pub attacking: bool,
}

/// Last known information (LKI) captured when a permanent leaves the battlefield via blink.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlinkLkiSnapshot {
    /// Object ID the permanent had prior to leaving the battlefield.
    pub old_id: ObjectId,
    /// Backing card definition ID.
    pub card_def_id: CardDefId,
    /// Controller immediately prior to exile.
    pub previous_controller: PlayerId,
    /// Owner of the card (who controls it on return).
    pub owner: PlayerId,
    /// Orientation immediately prior to exile.
    pub previous_tapped_state: TapState,
    /// Counters discarded on zone change.
    pub previous_counters: BTreeMap<CounterKind, u32>,
    /// Marked damage discarded on zone change.
    pub previous_marked_damage: u32,
    /// Attachments detached when leaving the battlefield.
    pub detached_attachments: Vec<ObjectId>,
    /// Printed/base power preserved for return.
    pub power: i32,
    /// Printed/base toughness preserved for return.
    pub toughness: i32,
    /// Whether the permanent was a creature.
    pub is_creature: bool,
    /// Ephemeral markers cleared when leaving the battlefield.
    pub previous_markers: BlinkClearedMarkers,
}

/// Disposition of a blink operation, preventing impossible state combinations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlinkResolution {
    /// Object returned to the battlefield under its owner's control with a fresh ID.
    Returned {
        /// Fresh object ID assigned on return.
        new_id: ObjectId,
    },
    /// Object is currently exiled and awaiting delayed end-step return.
    PendingEndStep,
    /// Object was a token and ceased to exist in exile (CR 111.8 / CR 704.5d).
    CeasedAsToken,
}

/// Exiled permanent awaiting delayed end-step return.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingDelayedBlink {
    /// Captured last-known information used to materialize the returning object.
    pub lki: BlinkLkiSnapshot,
    /// Player whose end step triggers the delayed return, or `None` for the next end step.
    pub return_on_end_step_of: Option<PlayerId>,
}

/// Structured outcome emitted when a blink effect exiles, schedules, ceases, or returns an object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlinkEventOutcome {
    /// Last known information captured at the moment of exile.
    pub lki: BlinkLkiSnapshot,
    /// Timing mode executed.
    pub timing: BlinkTiming,
    /// Concrete disposition of the blinked object.
    pub resolution: BlinkResolution,
    /// Whether a leaves-the-battlefield event fired.
    pub ltb_triggered: bool,
    /// Whether an enters-the-battlefield event fired.
    pub etb_triggered: bool,
}

impl BlinkEventOutcome {
    /// Returns the fresh object ID if the permanent returned to the battlefield.
    #[must_use]
    pub const fn returned_id(&self) -> Option<ObjectId> {
        match self.resolution {
            BlinkResolution::Returned { new_id } => Some(new_id),
            BlinkResolution::PendingEndStep | BlinkResolution::CeasedAsToken => None,
        }
    }

    /// Returns `true` if the object is awaiting delayed end-step return.
    #[must_use]
    pub const fn is_pending_end_step(&self) -> bool {
        matches!(self.resolution, BlinkResolution::PendingEndStep)
    }

    /// Returns `true` if the object was a token that ceased to exist in exile.
    #[must_use]
    pub const fn ceased_as_token(&self) -> bool {
        matches!(self.resolution, BlinkResolution::CeasedAsToken)
    }
}

/// Errors returned when blink execution encounters an invalid target or bounded capacity limit.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BlinkError {
    /// Target object is not currently on the battlefield.
    #[error("blink target {target_id} is not on the battlefield")]
    TargetNotOnBattlefield {
        /// Missing target object ID.
        target_id: ObjectId,
    },
    /// Supplied replacement ID matches the old object ID, violating CR 400.7 fresh-identity rule.
    #[error("fresh object id {fresh_id} must differ from old object id {old_id}")]
    FreshIdEqualsOldId {
        /// Previous object ID.
        old_id: ObjectId,
        /// Colliding fresh object ID.
        fresh_id: ObjectId,
    },
    /// Supplied fresh object ID is already occupied on the battlefield.
    #[error("fresh object id {fresh_id} is already on the battlefield")]
    FreshIdOccupied {
        /// Colliding fresh object ID.
        fresh_id: ObjectId,
    },
    /// Pending delayed blink queue reached [`MAX_PENDING_BLINKS`].
    #[error("pending delayed blink queue is full (max {max})")]
    SchedulerFull {
        /// Maximum supported pending entries.
        max: usize,
    },
}

fn find_target_zone_id(
    state: &GameState,
    kind: ZoneKind,
    preferred_owner: PlayerId,
) -> Option<ZoneId> {
    state
        .zones
        .iter()
        .find(|(_, z)| z.kind() == kind && z.owner() == Some(preferred_owner))
        .or_else(|| {
            state
                .zones
                .iter()
                .find(|(_, z)| z.kind() == kind && z.owner().is_none())
        })
        .map(|(&id, _)| id)
}

fn capture_and_exile_permanent(
    state: &mut GameState,
    target_id: ObjectId,
    move_to_exile: bool,
) -> Option<(BlinkLkiSnapshot, Option<ZoneId>)> {
    let old_perm = state.permanents.remove(&target_id)?;
    let attacking = state.attacking_objects.remove(&target_id);
    let blitzed = state.blitzed.remove(&target_id).is_some();
    let battle = state.battles.remove(&target_id).is_some();
    let detached_attachments = state.attachments.attachments_on(target_id);
    for att_id in &detached_attachments {
        let _ = state.attachments.unattach(*att_id);
    }
    let _ = state.attachments.unattach(target_id);
    let mut source_bf_zone = None;
    for (&zone_id, zone) in &mut state.zones {
        if zone.kind() == ZoneKind::Battlefield && zone.remove(target_id).is_some() {
            source_bf_zone = Some(zone_id);
        }
    }
    if move_to_exile
        && let Some(exile_id) = find_target_zone_id(state, ZoneKind::Exile, old_perm.owner)
        && let Some(exile_zone) = state.zones.get_mut(&exile_id)
    {
        exile_zone.push_top(target_id);
    }

    Some((
        BlinkLkiSnapshot {
            old_id: target_id,
            card_def_id: old_perm.card_def_id,
            previous_controller: old_perm.controller,
            owner: old_perm.owner,
            previous_tapped_state: old_perm.tapped_state,
            previous_counters: old_perm.counters,
            previous_marked_damage: old_perm.marked_damage,
            detached_attachments,
            power: old_perm.power,
            toughness: old_perm.toughness,
            is_creature: old_perm.is_creature,
            previous_markers: BlinkClearedMarkers {
                blitzed,
                battle,
                attacking,
            },
        },
        source_bf_zone,
    ))
}

fn materialize_returned_permanent(
    state: &mut GameState,
    lki: &BlinkLkiSnapshot,
    fresh_id: ObjectId,
    fallback_bf_zone: Option<ZoneId>,
) -> Result<(), BlinkError> {
    if fresh_id == lki.old_id {
        return Err(BlinkError::FreshIdEqualsOldId {
            old_id: lki.old_id,
            fresh_id,
        });
    }
    if state.permanents.contains_key(&fresh_id) {
        return Err(BlinkError::FreshIdOccupied { fresh_id });
    }
    for zone in state.zones.values_mut() {
        if zone.kind() == ZoneKind::Exile {
            let _ = zone.remove(lki.old_id);
        }
    }
    let returned = PermanentState {
        object_id: fresh_id,
        card_def_id: lki.card_def_id.clone(),
        controller: lki.owner,
        owner: lki.owner,
        tapped_state: TapState::Untapped,
        counters: BTreeMap::new(),
        power: lki.power,
        toughness: lki.toughness,
        marked_damage: 0,
        is_creature: lki.is_creature,
    };
    let _ = state.permanents.insert(fresh_id, returned);
    if let Some(bf_id) =
        find_target_zone_id(state, ZoneKind::Battlefield, lki.owner).or(fallback_bf_zone)
        && let Some(bf_zone) = state.zones.get_mut(&bf_id)
    {
        bf_zone.push_top(fresh_id);
    }
    Ok(())
}

/// Bounded scheduler managing immediate and delayed end-step blink transitions.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlinkScheduler {
    pending: Vec<PendingDelayedBlink>,
}

impl BlinkScheduler {
    /// Creates an empty blink scheduler.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of exiled cards currently awaiting delayed end-step return.
    #[must_use]
    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    /// Returns `true` when no delayed blink returns are pending.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// Inspects all currently pending delayed blink entries in FIFO order.
    #[must_use]
    pub fn pending(&self) -> &[PendingDelayedBlink] {
        &self.pending
    }

    /// Executes an immediate or delayed blink request against `state`.
    ///
    /// For [`BlinkTiming::Immediate`] non-token targets, `fresh_id` must be `Some(id)` distinct
    /// from `request.target_id` and unoccupied on the battlefield.
    pub fn execute_blink(
        &mut self,
        state: &mut GameState,
        request: TargetBlink,
        fresh_id: Option<ObjectId>,
        return_on_end_step_of: Option<PlayerId>,
    ) -> Result<BlinkEventOutcome, BlinkError> {
        if request.timing == BlinkTiming::EndStep && !request.is_token {
            if self.pending.len() >= MAX_PENDING_BLINKS {
                return Err(BlinkError::SchedulerFull {
                    max: MAX_PENDING_BLINKS,
                });
            }
            let (lki, _) = capture_and_exile_permanent(state, request.target_id, true).ok_or(
                BlinkError::TargetNotOnBattlefield {
                    target_id: request.target_id,
                },
            )?;
            self.pending.push(PendingDelayedBlink {
                lki: lki.clone(),
                return_on_end_step_of,
            });
            return Ok(BlinkEventOutcome {
                lki,
                timing: BlinkTiming::EndStep,
                resolution: BlinkResolution::PendingEndStep,
                ltb_triggered: true,
                etb_triggered: false,
            });
        }

        if request.is_token {
            let (lki, _) = capture_and_exile_permanent(state, request.target_id, false).ok_or(
                BlinkError::TargetNotOnBattlefield {
                    target_id: request.target_id,
                },
            )?;
            return Ok(BlinkEventOutcome {
                lki,
                timing: request.timing,
                resolution: BlinkResolution::CeasedAsToken,
                ltb_triggered: true,
                etb_triggered: false,
            });
        }

        let new_id = fresh_id.unwrap_or(ObjectId(request.target_id.0.wrapping_add(1)));
        if new_id == request.target_id {
            return Err(BlinkError::FreshIdEqualsOldId {
                old_id: request.target_id,
                fresh_id: new_id,
            });
        }
        if state.permanents.contains_key(&new_id) {
            return Err(BlinkError::FreshIdOccupied { fresh_id: new_id });
        }
        let (lki, src_bf_zone) = capture_and_exile_permanent(state, request.target_id, false)
            .ok_or(BlinkError::TargetNotOnBattlefield {
                target_id: request.target_id,
            })?;
        materialize_returned_permanent(state, &lki, new_id, src_bf_zone)?;
        Ok(BlinkEventOutcome {
            lki,
            timing: BlinkTiming::Immediate,
            resolution: BlinkResolution::Returned { new_id },
            ltb_triggered: true,
            etb_triggered: true,
        })
    }

    /// Returns all delayed blinks scheduled for `end_step_player` (or unconditioned next end
    /// steps), assigning fresh object IDs sequentially from `next_fresh_id`.
    pub fn flush_end_step_blinks(
        &mut self,
        state: &mut GameState,
        end_step_player: PlayerId,
        next_fresh_id: &mut u64,
    ) -> Result<Vec<BlinkEventOutcome>, BlinkError> {
        let mut remaining = Vec::new();
        let mut returned_events = Vec::new();
        let drained = std::mem::take(&mut self.pending);

        for entry in drained {
            let matches_step = entry
                .return_on_end_step_of
                .is_none_or(|owner| owner == end_step_player);
            if !matches_step {
                remaining.push(entry);
                continue;
            }
            let mut candidate = ObjectId(*next_fresh_id);
            while candidate == entry.lki.old_id || state.permanents.contains_key(&candidate) {
                *next_fresh_id = next_fresh_id.wrapping_add(1);
                candidate = ObjectId(*next_fresh_id);
            }
            *next_fresh_id = next_fresh_id.wrapping_add(1);
            materialize_returned_permanent(state, &entry.lki, candidate, None)?;
            returned_events.push(BlinkEventOutcome {
                lki: entry.lki,
                timing: BlinkTiming::EndStep,
                resolution: BlinkResolution::Returned { new_id: candidate },
                ltb_triggered: false,
                etb_triggered: true,
            });
        }

        self.pending = remaining;
        Ok(returned_events)
    }
}

/// Convenience helper for an immediate single-target blink without holding a scheduler.
pub fn execute_target_blink(
    state: &mut GameState,
    request: TargetBlink,
    fresh_id: Option<ObjectId>,
) -> Result<BlinkEventOutcome, BlinkError> {
    let mut scheduler = BlinkScheduler::new();
    scheduler.execute_blink(state, request, fresh_id, None)
}

// ---------------------------------------------------------------------------
// 2. Manifest / Face-Down Blink (CR 701.34 / CR 708)
// ---------------------------------------------------------------------------

/// Printed card category hidden beneath a manifested face-down 2/2 permanent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManifestCardKind {
    /// Permanent card that returns face-up with printed characteristics when blinked.
    Permanent {
        /// Printed base power.
        power: i32,
        /// Printed base toughness.
        toughness: i32,
        /// Whether the face-up permanent is a creature.
        is_creature: bool,
    },
    /// Instant card; remains exiled when blinked (CR 701.34 / CR 304.4).
    Instant,
    /// Sorcery card; remains exiled when blinked (CR 701.34 / CR 307.4).
    Sorcery,
}

/// Specification of the hidden card underneath a face-down manifested creature.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestCardSpec {
    /// Printed card definition identifier.
    pub card_def_id: CardDefId,
    /// Owner of the manifested card.
    pub owner: PlayerId,
    /// Controller of the face-down permanent prior to blink.
    pub controller: PlayerId,
    /// Printed card category and characteristics.
    pub kind: ManifestCardKind,
}

/// Runtime tracking record for a face-down 2/2 manifested permanent currently on the battlefield.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestedPermanent {
    /// Battlefield object ID of the face-down 2/2 permanent.
    pub face_down_id: ObjectId,
    /// Hidden printed card specification.
    pub spec: ManifestCardSpec,
    /// Always `true` while manifested face-down.
    pub is_face_down: bool,
}

/// Result of blinking a manifested face-down permanent (CR 701.34 / CR 708).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManifestBlinkOutcome {
    /// Permanent card left exile and returned face-up with full printed characteristics.
    ReturnedFaceUp {
        /// Old face-down object ID.
        old_id: ObjectId,
        /// New face-up object ID.
        new_id: ObjectId,
        /// Owner who controls the returned face-up permanent.
        owner: PlayerId,
        /// Printed card definition restored.
        card_def_id: CardDefId,
        /// Restored base power.
        power: i32,
        /// Restored base toughness.
        toughness: i32,
        /// Restored creature type flag.
        is_creature: bool,
        /// Counters discarded when leaving the battlefield.
        stripped_counters: BTreeMap<CounterKind, u32>,
        /// Attachments detached when leaving the battlefield.
        detached_attachments: Vec<ObjectId>,
        /// Whether an enters-the-battlefield event fired.
        etb_triggered: bool,
    },
    /// Instant or sorcery card cannot enter the battlefield face-up and stays exiled.
    StayedExiledNonPermanent {
        /// Old face-down object ID.
        old_id: ObjectId,
        /// Owner of the exiled card.
        owner: PlayerId,
        /// Printed card definition now face-up in exile.
        card_def_id: CardDefId,
        /// Counters discarded when leaving the battlefield.
        stripped_counters: BTreeMap<CounterKind, u32>,
        /// Attachments detached when leaving the battlefield.
        detached_attachments: Vec<ObjectId>,
        /// Always `false` for non-permanents that stay in exile.
        etb_triggered: bool,
    },
}

/// Errors returned by manifest or manifest-blink operations.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ManifestError {
    /// Manifest face-down target is not currently on the battlefield.
    #[error("manifested object {object_id} is not on the battlefield")]
    NotOnBattlefield {
        /// Missing object ID.
        object_id: ObjectId,
    },
    /// Supplied face-down or returned ID is already occupied on the battlefield.
    #[error("object id {object_id} is already occupied on the battlefield")]
    ObjectIdOccupied {
        /// Colliding object ID.
        object_id: ObjectId,
    },
    /// Returned fresh object ID matched the old face-down object ID.
    #[error("fresh object id {fresh_id} must differ from face-down id {old_id}")]
    FreshIdEqualsOldId {
        /// Previous face-down ID.
        old_id: ObjectId,
        /// Colliding fresh ID.
        fresh_id: ObjectId,
    },
}

/// Places a face-down 2/2 creature permanent onto `state.permanents` representing `spec`
/// (CR 701.34a).
pub fn manifest_card(
    state: &mut GameState,
    face_down_id: ObjectId,
    spec: ManifestCardSpec,
) -> Result<ManifestedPermanent, ManifestError> {
    if state.permanents.contains_key(&face_down_id) {
        return Err(ManifestError::ObjectIdOccupied {
            object_id: face_down_id,
        });
    }
    let perm = PermanentState {
        object_id: face_down_id,
        card_def_id: CardDefId::new(MANIFEST_FACE_DOWN_DEF),
        controller: spec.controller,
        owner: spec.owner,
        tapped_state: TapState::Untapped,
        counters: BTreeMap::new(),
        power: 2,
        toughness: 2,
        marked_damage: 0,
        is_creature: true,
    };
    let _ = state.permanents.insert(face_down_id, perm);
    for zone in state.zones.values_mut() {
        if zone.kind() == ZoneKind::Library {
            let _ = zone.remove(face_down_id);
        }
    }
    if let Some(bf_id) = find_target_zone_id(state, ZoneKind::Battlefield, spec.controller)
        && let Some(bf_zone) = state.zones.get_mut(&bf_id)
    {
        bf_zone.push_top(face_down_id);
    }
    Ok(ManifestedPermanent {
        face_down_id,
        spec,
        is_face_down: true,
    })
}

/// Blinks a manifested face-down permanent (CR 701.34 / CR 708):
/// - Strips counters, damage, tapped state, Blitz/Battle markers, attacking status, and attachments.
/// - If the hidden card is a permanent, returns it face-up with `fresh_id` and printed stats.
/// - If the hidden card is an instant or sorcery, keeps it exiled without returning.
pub fn run_manifest_then_blink(
    state: &mut GameState,
    manifested: &ManifestedPermanent,
    fresh_id: ObjectId,
) -> Result<ManifestBlinkOutcome, ManifestError> {
    let old_id = manifested.face_down_id;
    if matches!(manifested.spec.kind, ManifestCardKind::Permanent { .. }) {
        if fresh_id == old_id {
            return Err(ManifestError::FreshIdEqualsOldId { old_id, fresh_id });
        }
        if state.permanents.contains_key(&fresh_id) {
            return Err(ManifestError::ObjectIdOccupied {
                object_id: fresh_id,
            });
        }
    }

    let move_to_exile = !matches!(manifested.spec.kind, ManifestCardKind::Permanent { .. });
    let (lki, src_bf_zone) = capture_and_exile_permanent(state, old_id, move_to_exile)
        .ok_or(ManifestError::NotOnBattlefield { object_id: old_id })?;

    match manifested.spec.kind {
        ManifestCardKind::Permanent {
            power,
            toughness,
            is_creature,
        } => {
            let returned = PermanentState {
                object_id: fresh_id,
                card_def_id: manifested.spec.card_def_id.clone(),
                controller: manifested.spec.owner,
                owner: manifested.spec.owner,
                tapped_state: TapState::Untapped,
                counters: BTreeMap::new(),
                power,
                toughness,
                marked_damage: 0,
                is_creature,
            };
            let _ = state.permanents.insert(fresh_id, returned);
            if let Some(bf_id) =
                find_target_zone_id(state, ZoneKind::Battlefield, manifested.spec.owner)
                    .or(src_bf_zone)
                && let Some(bf_zone) = state.zones.get_mut(&bf_id)
            {
                bf_zone.push_top(fresh_id);
            }
            Ok(ManifestBlinkOutcome::ReturnedFaceUp {
                old_id,
                new_id: fresh_id,
                owner: manifested.spec.owner,
                card_def_id: manifested.spec.card_def_id.clone(),
                power,
                toughness,
                is_creature,
                stripped_counters: lki.previous_counters,
                detached_attachments: lki.detached_attachments,
                etb_triggered: true,
            })
        }
        ManifestCardKind::Instant | ManifestCardKind::Sorcery => {
            Ok(ManifestBlinkOutcome::StayedExiledNonPermanent {
                old_id,
                owner: manifested.spec.owner,
                card_def_id: manifested.spec.card_def_id.clone(),
                stripped_counters: lki.previous_counters,
                detached_attachments: lki.detached_attachments,
                etb_triggered: false,
            })
        }
    }
}

// ---------------------------------------------------------------------------
// 3. Counters on Exiled Cards & Suspend Upkeep (CR 702.62 / CR 702.126)
// ---------------------------------------------------------------------------

/// Typed counters tracked on exiled cards.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExiledCardCounterKind {
    /// Time counters used by Suspend (CR 702.62) and similar delayed exile effects.
    Time,
    /// Silver counters placed on exiled cards.
    Silver,
    /// Hit counters placed on exiled cards.
    Hit,
    /// Cage counters placed on exiled cards.
    Cage,
    /// Named custom counter category on an exiled card.
    Custom(String),
}

/// Per-card metadata and counter counts stored in [`ExiledCardCounterLedger`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExiledCardEntry {
    /// Owner of the exiled card.
    pub owner: PlayerId,
    /// Card definition identifier.
    pub card_def_id: CardDefId,
    /// Whether this exiled card is actively suspended (CR 702.62).
    pub suspended: bool,
    /// Typed counters currently on this exiled card.
    pub counters: BTreeMap<ExiledCardCounterKind, u32>,
}

/// Trigger emitted when a suspended card's last time counter is removed (CR 702.62a).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuspendFreeCastTrigger {
    /// Exiled object ID ready to be cast without paying its mana cost.
    pub object_id: ObjectId,
    /// Owner who may cast the suspended spell.
    pub owner: PlayerId,
    /// Card definition identifier.
    pub card_def_id: CardDefId,
}

/// Outcome of ticking suspend upkeep triggers for a player.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SuspendTickOutcome {
    /// Player whose upkeep was ticked.
    pub player: Option<PlayerId>,
    /// Exiled object IDs that had a time counter removed this upkeep.
    pub ticked_cards: Vec<ObjectId>,
    /// Cards whose time counter count reached zero and triggered free-cast.
    pub free_cast_triggers: Vec<SuspendFreeCastTrigger>,
}

/// Deterministic ledger tracking typed counters and Suspend state on exiled cards.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExiledCardCounterLedger {
    entries: BTreeMap<ObjectId, ExiledCardEntry>,
}

impl ExiledCardCounterLedger {
    /// Creates an empty exiled-card counter ledger.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers an exiled card with owner and definition metadata (no counters added yet).
    pub fn register_exiled(
        &mut self,
        object_id: ObjectId,
        owner: PlayerId,
        card_def_id: CardDefId,
    ) {
        let _ = self.entries.entry(object_id).or_insert(ExiledCardEntry {
            owner,
            card_def_id,
            suspended: false,
            counters: BTreeMap::new(),
        });
    }

    /// Suspends an exiled card with `time_counters` Time counters (CR 702.62).
    ///
    /// Returns the resulting Time counter count on the card.
    pub fn register_suspended(
        &mut self,
        object_id: ObjectId,
        owner: PlayerId,
        card_def_id: CardDefId,
        time_counters: u32,
    ) -> u32 {
        let entry = self.entries.entry(object_id).or_insert(ExiledCardEntry {
            owner,
            card_def_id: card_def_id.clone(),
            suspended: false,
            counters: BTreeMap::new(),
        });
        entry.owner = owner;
        entry.card_def_id = card_def_id;
        entry.suspended = time_counters > 0;
        if time_counters == 0 {
            let _ = entry.counters.remove(&ExiledCardCounterKind::Time);
            0
        } else {
            let slot = entry
                .counters
                .entry(ExiledCardCounterKind::Time)
                .or_insert(0);
            *slot = slot.saturating_add(time_counters);
            *slot
        }
    }

    /// Adds `count` counters of `kind` to exiled card `object_id` (saturating).
    ///
    /// If the card was not previously registered, creates an entry owned by `PlayerId(0)`.
    pub fn add_counter(
        &mut self,
        object_id: ObjectId,
        kind: ExiledCardCounterKind,
        count: u32,
    ) -> u32 {
        if count == 0 {
            return self.count(object_id, &kind);
        }
        let entry = self
            .entries
            .entry(object_id)
            .or_insert_with(|| ExiledCardEntry {
                owner: PlayerId(0),
                card_def_id: CardDefId::new("exiled_unknown"),
                suspended: false,
                counters: BTreeMap::new(),
            });
        let slot = entry.counters.entry(kind).or_insert(0);
        *slot = slot.saturating_add(count);
        *slot
    }

    /// Adds `count` counters of `kind` to an exiled card owned by `owner`.
    pub fn add_counter_for_owner(
        &mut self,
        object_id: ObjectId,
        owner: PlayerId,
        card_def_id: CardDefId,
        kind: ExiledCardCounterKind,
        count: u32,
    ) -> u32 {
        self.register_exiled(object_id, owner, card_def_id);
        self.add_counter(object_id, kind, count)
    }

    /// Removes up to `count` counters of `kind` from exiled card `object_id`, pruning zeroes.
    pub fn remove_counter(
        &mut self,
        object_id: ObjectId,
        kind: &ExiledCardCounterKind,
        count: u32,
    ) -> u32 {
        let Some(entry) = self.entries.get_mut(&object_id) else {
            return 0;
        };
        let remaining = match entry.counters.get_mut(kind) {
            Some(slot) => {
                *slot = slot.saturating_sub(count);
                *slot
            }
            None => return 0,
        };
        if remaining == 0 {
            let _ = entry.counters.remove(kind);
        }
        remaining
    }

    /// Returns the number of `kind` counters on exiled card `object_id`.
    #[must_use]
    pub fn count(&self, object_id: ObjectId, kind: &ExiledCardCounterKind) -> u32 {
        self.entries
            .get(&object_id)
            .and_then(|e| e.counters.get(kind))
            .copied()
            .unwrap_or(0)
    }

    /// Returns `true` when exiled card `object_id` has at least one counter of `kind`.
    #[must_use]
    pub fn has_counter_kind(&self, object_id: ObjectId, kind: &ExiledCardCounterKind) -> bool {
        self.count(object_id, kind) > 0
    }

    /// Total number of all counters currently on exiled card `object_id` (saturating).
    #[must_use]
    pub fn total_for(&self, object_id: ObjectId) -> u32 {
        self.entries.get(&object_id).map_or(0, |e| {
            e.counters.values().copied().fold(0u32, u32::saturating_add)
        })
    }

    /// Number of exiled cards tracked in this ledger.
    #[must_use]
    pub fn tracked_card_count(&self) -> usize {
        self.entries.len()
    }

    /// Removes all metadata and counters for exiled card `object_id`.
    pub fn clear_card(&mut self, object_id: ObjectId) {
        let _ = self.entries.remove(&object_id);
    }

    /// Lists all exiled object IDs holding at least one counter of `kind`.
    #[must_use]
    pub fn cards_with_counter(&self, kind: &ExiledCardCounterKind) -> Vec<ObjectId> {
        self.entries
            .iter()
            .filter(|(_, entry)| entry.counters.get(kind).copied().unwrap_or(0) > 0)
            .map(|(id, _)| *id)
            .collect()
    }

    /// Removes 1 Time counter from every suspended card owned by `player` and emits
    /// [`SuspendFreeCastTrigger`] for each card whose Time counter count hits `0` (CR 702.62a).
    pub fn tick_suspend_upkeep(&mut self, player: PlayerId) -> SuspendTickOutcome {
        let mut outcome = SuspendTickOutcome {
            player: Some(player),
            ticked_cards: Vec::new(),
            free_cast_triggers: Vec::new(),
        };

        for (&object_id, entry) in &mut self.entries {
            if !entry.suspended || entry.owner != player {
                continue;
            }
            let current = entry
                .counters
                .get(&ExiledCardCounterKind::Time)
                .copied()
                .unwrap_or(0);
            if current == 0 {
                entry.suspended = false;
                continue;
            }
            let next = current - 1;
            outcome.ticked_cards.push(object_id);
            if next == 0 {
                let _ = entry.counters.remove(&ExiledCardCounterKind::Time);
                entry.suspended = false;
                outcome.free_cast_triggers.push(SuspendFreeCastTrigger {
                    object_id,
                    owner: entry.owner,
                    card_def_id: entry.card_def_id.clone(),
                });
            } else {
                let _ = entry.counters.insert(ExiledCardCounterKind::Time, next);
            }
        }

        outcome
    }

    /// Produces a deterministic canonical string summary suitable for parity checks.
    #[must_use]
    pub fn canonical_summary(&self) -> String {
        let mut parts = Vec::with_capacity(self.entries.len());
        for (id, entry) in &self.entries {
            let mut counters = Vec::with_capacity(entry.counters.len());
            for (kind, count) in &entry.counters {
                counters.push(format!("{kind:?}={count}"));
            }
            parts.push(format!(
                "{}:owner={}:susp={}:[{}]",
                id.0,
                entry.owner.0,
                entry.suspended,
                counters.join(",")
            ));
        }
        parts.join("|")
    }
}

// ---------------------------------------------------------------------------
// 4. Command-Zone Emblem Effects (CR 114)
// ---------------------------------------------------------------------------

/// Event kinds capable of firing triggered command-zone emblem abilities.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmblemTriggerEvent {
    /// Beginning of `player`'s upkeep step.
    UpkeepOf {
        /// Active player.
        player: PlayerId,
    },
    /// Beginning of `player`'s end step.
    EndStepOf {
        /// Active player.
        player: PlayerId,
    },
    /// `player` cast a spell.
    SpellCastBy {
        /// Spell caster.
        player: PlayerId,
    },
    /// A creature entered the battlefield under `player`'s control.
    CreatureEnteredUnder {
        /// Controller of the entering creature.
        player: PlayerId,
    },
    /// A creature owned by `player` died.
    CreatureDiedOwnedBy {
        /// Owner of the creature that died.
        player: PlayerId,
    },
    /// `player` attacked with one or more creatures.
    AttackDeclaredBy {
        /// Attacking player.
        player: PlayerId,
    },
    /// `player` drew a card.
    CardDrawnBy {
        /// Drawing player.
        player: PlayerId,
    },
}

impl EmblemTriggerEvent {
    /// Player associated with this event.
    #[must_use]
    pub const fn player(&self) -> PlayerId {
        match self {
            Self::UpkeepOf { player }
            | Self::EndStepOf { player }
            | Self::SpellCastBy { player }
            | Self::CreatureEnteredUnder { player }
            | Self::CreatureDiedOwnedBy { player }
            | Self::AttackDeclaredBy { player }
            | Self::CardDrawnBy { player } => *player,
        }
    }
}

/// Passive or triggered effect provided by a command-zone emblem (CR 114).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmblemEffectKind {
    /// Static power/toughness bonus applied to creatures the emblem controller controls.
    StaticPowerToughnessBonus {
        /// Power modifier.
        power: i32,
        /// Toughness modifier.
        toughness: i32,
    },
    /// Static generic mana cost reduction for spells cast by the emblem controller.
    StaticCostReduction {
        /// Generic mana reduction amount.
        generic: u32,
    },
    /// Static keyword granted to permanents controlled by the emblem controller.
    StaticKeywordGrant {
        /// Keyword name (e.g., `"indestructible"`, `"trample"`).
        keyword: String,
    },
    /// Triggered draw when `on_event` occurs.
    TriggeredDraw {
        /// Event matching this trigger.
        on_event: EmblemTriggerEvent,
        /// Number of cards drawn.
        count: u32,
    },
    /// Triggered direct damage when `on_event` occurs.
    TriggeredDamage {
        /// Event matching this trigger.
        on_event: EmblemTriggerEvent,
        /// Damage amount dealt.
        amount: u32,
    },
    /// Triggered token creation when `on_event` occurs.
    TriggeredCreateToken {
        /// Event matching this trigger.
        on_event: EmblemTriggerEvent,
        /// Token label.
        token_label: String,
        /// Token power.
        power: i32,
        /// Token toughness.
        toughness: i32,
    },
    /// Triggered life gain when `on_event` occurs.
    TriggeredLifeGain {
        /// Event matching this trigger.
        on_event: EmblemTriggerEvent,
        /// Life gained.
        amount: u32,
    },
}

/// Complete descriptor combining command-zone identity with a typed emblem effect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmblemEffectDescriptor {
    /// Underlying command-zone emblem descriptor.
    pub descriptor: EmblemDescriptor,
    /// Structured passive or triggered effect granted by the emblem.
    pub effect: EmblemEffectKind,
}

/// Trigger firing produced when an emblem reacts to an [`EmblemTriggerEvent`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmblemTriggerMatch {
    /// Emblem object ID in the command zone.
    pub emblem_id: ObjectId,
    /// Controller of the emblem.
    pub controller: PlayerId,
    /// Source card name for auditability.
    pub source_card: String,
    /// Fired effect descriptor.
    pub effect: EmblemEffectKind,
}

/// Errors returned by [`EmblemEffectRegistry`] enforcing CR 114.2 immutability and capacity.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EmblemEffectError {
    /// Emblems reside exclusively in the command zone and cannot be destroyed, exiled, or bounced.
    #[error("emblem {emblem_id} is immutable in the command zone and cannot be {action}")]
    ImmutableCommandZoneObject {
        /// Protected emblem object ID.
        emblem_id: ObjectId,
        /// Rejected removal verb.
        action: &'static str,
    },
    /// Registry reached [`MAX_EMBLEM_EFFECTS`].
    #[error("emblem effect registry is full (max {max})")]
    RegistryFull {
        /// Maximum supported emblems.
        max: usize,
    },
}

/// Bounded registry of command-zone emblem effects wrapping [`EmblemRegistry`] (CR 114).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmblemEffectRegistry {
    base: EmblemRegistry,
    effects: Vec<EmblemEffectDescriptor>,
}

impl EmblemEffectRegistry {
    /// Creates an empty emblem effect registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of active emblems in the command zone.
    #[must_use]
    pub fn len(&self) -> usize {
        self.effects.len()
    }

    /// Returns `true` when no emblems are active.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.effects.is_empty()
    }

    /// Exposes the underlying [`EmblemRegistry`] snapshot.
    #[must_use]
    pub const fn as_base(&self) -> &EmblemRegistry {
        &self.base
    }

    /// Adds a command-zone emblem with its typed effect.
    pub fn push_effect(
        &mut self,
        emblem_id: ObjectId,
        owner: PlayerId,
        source_card: impl Into<String>,
        effect_summary: impl Into<String>,
        effect: EmblemEffectKind,
    ) -> Result<(), EmblemEffectError> {
        if self.effects.len() >= MAX_EMBLEM_EFFECTS {
            return Err(EmblemEffectError::RegistryFull {
                max: MAX_EMBLEM_EFFECTS,
            });
        }
        let descriptor =
            EmblemDescriptor::new_command_zone(emblem_id, owner, source_card, effect_summary);
        if !self.base.push(descriptor.clone()) {
            return Err(EmblemEffectError::RegistryFull {
                max: MAX_EMBLEM_EFFECTS,
            });
        }
        self.effects
            .push(EmblemEffectDescriptor { descriptor, effect });
        Ok(())
    }

    /// Rejects destroying a command-zone emblem (CR 114.2 / CR 114.5).
    pub fn attempt_destroy(&mut self, emblem_id: ObjectId) -> Result<(), EmblemEffectError> {
        Err(EmblemEffectError::ImmutableCommandZoneObject {
            emblem_id,
            action: "destroyed",
        })
    }

    /// Rejects exiling a command-zone emblem (CR 114.2 / CR 114.5).
    pub fn attempt_exile(&mut self, emblem_id: ObjectId) -> Result<(), EmblemEffectError> {
        Err(EmblemEffectError::ImmutableCommandZoneObject {
            emblem_id,
            action: "exiled",
        })
    }

    /// Rejects bouncing a command-zone emblem (CR 114.2 / CR 114.5).
    pub fn attempt_bounce(&mut self, emblem_id: ObjectId) -> Result<(), EmblemEffectError> {
        Err(EmblemEffectError::ImmutableCommandZoneObject {
            emblem_id,
            action: "bounced",
        })
    }

    /// Lists all active emblem descriptors controlled by `player`.
    #[must_use]
    pub fn effects_for_controller(&self, player: PlayerId) -> Vec<&EmblemEffectDescriptor> {
        self.effects
            .iter()
            .filter(|e| e.descriptor.controller == player)
            .collect()
    }

    /// Returns the cumulative static power/toughness bonus granted to `player`'s creatures.
    #[must_use]
    pub fn passive_pt_bonus(&self, player: PlayerId) -> (i32, i32) {
        let mut p = 0i32;
        let mut t = 0i32;
        for entry in self.effects_for_controller(player) {
            if let EmblemEffectKind::StaticPowerToughnessBonus { power, toughness } = entry.effect {
                p = p.saturating_add(power);
                t = t.saturating_add(toughness);
            }
        }
        (p, t)
    }

    /// Returns the cumulative generic mana cost reduction granted to `player`.
    #[must_use]
    pub fn passive_cost_reduction(&self, player: PlayerId) -> u32 {
        let mut reduction = 0u32;
        for entry in self.effects_for_controller(player) {
            if let EmblemEffectKind::StaticCostReduction { generic } = entry.effect {
                reduction = reduction.saturating_add(generic);
            }
        }
        reduction
    }

    /// Returns all static keywords granted by `player`'s emblems in deterministic order.
    #[must_use]
    pub fn passive_granted_keywords(&self, player: PlayerId) -> Vec<String> {
        let mut out = Vec::new();
        for entry in self.effects_for_controller(player) {
            if let EmblemEffectKind::StaticKeywordGrant { keyword } = &entry.effect {
                out.push(keyword.clone());
            }
        }
        out
    }

    /// Evaluates all emblem triggers matching `event` in deterministic insertion order.
    #[must_use]
    pub fn matching_triggers(&self, event: &EmblemTriggerEvent) -> Vec<EmblemTriggerMatch> {
        let mut matches = Vec::new();
        for entry in &self.effects {
            let fired = match &entry.effect {
                EmblemEffectKind::TriggeredDraw { on_event, .. }
                | EmblemEffectKind::TriggeredDamage { on_event, .. }
                | EmblemEffectKind::TriggeredCreateToken { on_event, .. }
                | EmblemEffectKind::TriggeredLifeGain { on_event, .. } => on_event == event,
                EmblemEffectKind::StaticPowerToughnessBonus { .. }
                | EmblemEffectKind::StaticCostReduction { .. }
                | EmblemEffectKind::StaticKeywordGrant { .. } => false,
            };
            if fired {
                matches.push(EmblemTriggerMatch {
                    emblem_id: entry.descriptor.emblem_id,
                    controller: entry.descriptor.controller,
                    source_card: entry.descriptor.source_card.clone(),
                    effect: entry.effect.clone(),
                });
            }
        }
        matches
    }
}

// ---------------------------------------------------------------------------
// 5. Deterministic Coin-Flip Queue (CR 705)
// ---------------------------------------------------------------------------

/// Face of a flipped coin (CR 705.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoinFace {
    /// Heads side.
    Heads,
    /// Tails side.
    Tails,
}

impl CoinFace {
    /// Converts a boolean (`true` = heads, `false` = tails) into a [`CoinFace`].
    #[must_use]
    pub const fn from_bool(heads: bool) -> Self {
        if heads { Self::Heads } else { Self::Tails }
    }

    /// Converts this face to its numeric override code (`1` = heads, `0` = tails).
    #[must_use]
    pub const fn to_override_code(self) -> u32 {
        match self {
            Self::Heads => 1,
            Self::Tails => 0,
        }
    }
}

/// Condition under which a coin-flip trigger fires (CR 705.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoinFlipTriggerKind {
    /// Fires when the flipping player wins the flip.
    OnWin,
    /// Fires when the flipping player loses the flip.
    OnLose,
    /// Fires whenever the coin lands heads.
    OnHeads,
    /// Fires whenever the coin lands tails.
    OnTails,
}

/// Registered trigger listening for coin-flip outcomes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoinFlipTrigger {
    /// Unique label identifying the triggered ability.
    pub label: String,
    /// Player who controls the trigger (or `None` to observe all players).
    pub watch_player: Option<PlayerId>,
    /// Condition under which this trigger fires.
    pub kind: CoinFlipTriggerKind,
}

/// Outcome record produced by a single coin flip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoinFlipOutcome {
    /// Zero-based sequential flip index.
    pub flip_index: u64,
    /// Player who flipped the coin.
    pub player: PlayerId,
    /// Face called by the player (if any).
    pub called: Option<CoinFace>,
    /// Resulting face of the coin.
    pub result: CoinFace,
    /// Whether the flipping player won the flip (CR 705.2).
    pub won: bool,
    /// `true` if produced by a scripted FIFO override; `false` if produced by seeded fallback.
    pub from_scripted_queue: bool,
    /// Trigger labels that fired as a result of this flip.
    pub fired_triggers: Vec<String>,
}

/// Deterministic CR 705 coin-flip queue with FIFO scripted outcomes, seeded PRNG fallback,
/// win/lose/face trigger matching, and running statistics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoinFlipQueue {
    inner: DieRollQueue,
    triggers: Vec<CoinFlipTrigger>,
    flips_total: u64,
    wins_total: u64,
    losses_total: u64,
    heads_total: u64,
    tails_total: u64,
}

impl Default for CoinFlipQueue {
    fn default() -> Self {
        Self::new(DEFAULT_DIE_ROLL_SEED)
    }
}

impl CoinFlipQueue {
    /// Creates a new coin-flip queue initialized with `seed` for fallback flips.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self {
            inner: DieRollQueue::new(seed),
            triggers: Vec::new(),
            flips_total: 0,
            wins_total: 0,
            losses_total: 0,
            heads_total: 0,
            tails_total: 0,
        }
    }

    /// Enqueues a single scripted coin-flip face outcome in FIFO order.
    pub fn enqueue_face(&mut self, face: CoinFace) -> bool {
        self.inner.set_die_roll_result(face.to_override_code())
    }

    /// Enqueues multiple scripted coin-flip face outcomes in FIFO order.
    pub fn enqueue_faces(&mut self, faces: impl IntoIterator<Item = CoinFace>) -> usize {
        self.inner
            .set_die_roll_results(faces.into_iter().map(CoinFace::to_override_code))
    }

    /// Registers a coin-flip trigger, returning `false` if at [`MAX_COIN_FLIP_TRIGGERS`].
    pub fn register_trigger(&mut self, trigger: CoinFlipTrigger) -> bool {
        if self.triggers.len() >= MAX_COIN_FLIP_TRIGGERS {
            return false;
        }
        self.triggers.push(trigger);
        true
    }

    /// Remaining number of scripted outcomes queued.
    #[must_use]
    pub fn queued_len(&self) -> usize {
        self.inner.queued_len()
    }

    /// Total flips performed.
    #[must_use]
    pub const fn flips_total(&self) -> u64 {
        self.flips_total
    }

    /// Total flips won.
    #[must_use]
    pub const fn wins_total(&self) -> u64 {
        self.wins_total
    }

    /// Total flips lost.
    #[must_use]
    pub const fn losses_total(&self) -> u64 {
        self.losses_total
    }

    /// Total heads results.
    #[must_use]
    pub const fn heads_total(&self) -> u64 {
        self.heads_total
    }

    /// Total tails results.
    #[must_use]
    pub const fn tails_total(&self) -> u64 {
        self.tails_total
    }

    /// Flips a coin where `player` calls `called_face` (CR 705.2).
    pub fn flip_with_call(&mut self, player: PlayerId, called_face: CoinFace) -> CoinFlipOutcome {
        self.execute_flip(player, Some(called_face))
    }

    /// Flips a coin without a call; `Heads` counts as a win and `Tails` counts as a loss.
    pub fn flip_uncalled(&mut self, player: PlayerId) -> CoinFlipOutcome {
        self.execute_flip(player, None)
    }

    fn execute_flip(&mut self, player: PlayerId, called: Option<CoinFace>) -> CoinFlipOutcome {
        let from_scripted_queue = self.inner.queued_len() > 0;
        let result = CoinFace::from_bool(self.inner.flip_coin());
        let won = match called {
            Some(face) => result == face,
            None => result == CoinFace::Heads,
        };
        let flip_index = self.flips_total;
        self.flips_total = self.flips_total.saturating_add(1);
        if won {
            self.wins_total = self.wins_total.saturating_add(1);
        } else {
            self.losses_total = self.losses_total.saturating_add(1);
        }
        match result {
            CoinFace::Heads => self.heads_total = self.heads_total.saturating_add(1),
            CoinFace::Tails => self.tails_total = self.tails_total.saturating_add(1),
        }

        let mut fired_triggers = Vec::new();
        for trigger in &self.triggers {
            if trigger.watch_player.is_some_and(|p| p != player) {
                continue;
            }
            let matches = match trigger.kind {
                CoinFlipTriggerKind::OnWin => won,
                CoinFlipTriggerKind::OnLose => !won,
                CoinFlipTriggerKind::OnHeads => result == CoinFace::Heads,
                CoinFlipTriggerKind::OnTails => result == CoinFace::Tails,
            };
            if matches {
                fired_triggers.push(trigger.label.clone());
            }
        }

        CoinFlipOutcome {
            flip_index,
            player,
            called,
            result,
            won,
            from_scripted_queue,
            fired_triggers,
        }
    }
}
