//! Clean-room CR 310 Battles, CR 702.152 Blitz markers, CR 702.126 exiled-card counters,
//! and CR 701.15 Blink outcome tracking integrated with [`crate::state::GameState`].

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::ids::{ObjectId, PlayerId};
use crate::planeswalker::{BattleDamageOutcome, BattleError, BattleState};
use crate::state::CounterKind;

/// Wrapper tracking a CR 310 Battle permanent's defense counters, protector, and
/// defeat/exile-cast readiness while delegating core invariants to [`BattleState`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BattleCardState {
    inner: BattleState,
}

impl BattleCardState {
    /// Creates a new Siege Battle (CR 310.11a), rejecting `protector == controller`.
    pub fn new_siege(
        object_id: ObjectId,
        controller: PlayerId,
        protector: PlayerId,
        starting_defense: u32,
    ) -> Result<Self, BattleError> {
        Ok(Self {
            inner: BattleState::new_siege(object_id, controller, protector, starting_defense)?,
        })
    }

    /// Underlying battle object identifier.
    #[must_use]
    pub const fn object_id(&self) -> ObjectId {
        self.inner.object_id
    }

    /// Current controller of the Battle permanent.
    #[must_use]
    pub const fn controller(&self) -> PlayerId {
        self.inner.controller
    }

    /// Current protector defending the Battle permanent.
    #[must_use]
    pub const fn protector(&self) -> PlayerId {
        self.inner.protector
    }

    /// Remaining defense counters on the Battle.
    #[must_use]
    pub const fn defense(&self) -> u32 {
        self.inner.defense_counters
    }

    /// Returns `true` when defense counters have reached zero.
    #[must_use]
    pub const fn defeated(&self) -> bool {
        self.inner.defeated()
    }

    /// Returns `true` when the defeated Battle is ready to be exiled and cast transformed.
    #[must_use]
    pub const fn back_face_ready_to_cast(&self) -> bool {
        self.inner.back_face_ready_to_cast
    }

    /// Deals `damage` to this Battle, removing defense counters and triggering flip readiness at 0.
    pub fn apply_damage(&mut self, damage: u32) -> BattleDamageOutcome {
        self.inner.apply_damage(damage)
    }

    /// Reassigns the Siege protector, enforcing `new_protector != controller`.
    pub fn change_protector(&mut self, new_protector: PlayerId) -> Result<(), BattleError> {
        self.inner.change_protector(new_protector)
    }

    /// Exposes the inner [`BattleState`] snapshot.
    #[must_use]
    pub const fn as_inner(&self) -> &BattleState {
        &self.inner
    }
}

/// Marker attached to a permanent cast via CR 702.152 Blitz.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BlitzedMarker {
    /// Player responsible for sacrificing the permanent at the beginning of the next end step.
    pub controller: PlayerId,
    /// Whether this permanent is flagged to be sacrificed at the next end step.
    pub sacrifice_at_end_step: bool,
    /// Whether this permanent triggers drawing a card when it dies.
    pub draw_on_death: bool,
}

impl BlitzedMarker {
    /// Creates a standard CR 702.152 Blitz marker for `controller`.
    #[must_use]
    pub const fn new(controller: PlayerId) -> Self {
        Self {
            controller,
            sacrifice_at_end_step: true,
            draw_on_death: true,
        }
    }
}

/// JSON-safe map tracking counters placed on exiled cards (CR 702.126 / Suspend / Time counters).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ExiledCounterMap {
    entries: BTreeMap<ObjectId, BTreeMap<CounterKind, u32>>,
}

impl ExiledCounterMap {
    /// Creates an empty exiled-card counter map.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `count` counters of `kind` to exiled card `object_id` (saturating).
    /// Returns the updated counter count.
    pub fn add_counter(&mut self, object_id: ObjectId, kind: CounterKind, count: u32) -> u32 {
        if count == 0 {
            return self.count(object_id, kind);
        }
        let slot = self
            .entries
            .entry(object_id)
            .or_default()
            .entry(kind)
            .or_insert(0);
        *slot = slot.saturating_add(count);
        *slot
    }

    /// Removes up to `count` counters of `kind` from exiled card `object_id` (saturating),
    /// pruning zero-count entries cleanly. Returns the updated counter count.
    pub fn remove_counter(&mut self, object_id: ObjectId, kind: CounterKind, count: u32) -> u32 {
        let Some(card_map) = self.entries.get_mut(&object_id) else {
            return 0;
        };
        let remaining = match card_map.get_mut(&kind) {
            Some(slot) => {
                *slot = slot.saturating_sub(count);
                *slot
            }
            None => return 0,
        };
        if remaining == 0 {
            let _ = card_map.remove(&kind);
        }
        if card_map.is_empty() {
            let _ = self.entries.remove(&object_id);
        }
        remaining
    }

    /// Returns the count of `kind` counters on exiled card `object_id`.
    #[must_use]
    pub fn count(&self, object_id: ObjectId, kind: CounterKind) -> u32 {
        self.entries
            .get(&object_id)
            .and_then(|m| m.get(&kind))
            .copied()
            .unwrap_or(0)
    }

    /// Returns the saturating total of all counters on exiled card `object_id`.
    #[must_use]
    pub fn total_for(&self, object_id: ObjectId) -> u32 {
        self.entries
            .get(&object_id)
            .map_or(0, |m| m.values().copied().fold(0u32, u32::saturating_add))
    }

    /// Clears all counters recorded for exiled card `object_id`.
    pub fn clear_card(&mut self, object_id: ObjectId) {
        let _ = self.entries.remove(&object_id);
    }

    /// Number of exiled cards currently holding at least one counter.
    #[must_use]
    pub fn tracked_card_count(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when no exiled cards hold counters.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Summary returned by [`crate::state::GameState::blink_permanent`] (CR 701.15 / CR 400.7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlinkOutcome {
    /// Previous object ID prior to exiling.
    pub old_id: ObjectId,
    /// Fresh object ID assigned upon returning to the battlefield.
    pub new_id: ObjectId,
    /// Owner under whose control the object returned.
    pub owner: PlayerId,
    /// Counters discarded when the object left the battlefield.
    pub previous_counters: BTreeMap<CounterKind, u32>,
    /// Attachments detached from the old object ID during blink.
    pub detached_attachments: Vec<ObjectId>,
    /// Whether the previous object carried a Blitz marker.
    pub previous_blitzed: bool,
    /// Whether the previous object was tracked as a Battle.
    pub previous_battle: bool,
}
