//! CR 603.3b simultaneous trigger ordering queue and APNAP interleaving.
//!
//! Entries inside [`TriggerOrderQueue`] are stored in **bottom-to-top stack placement order**:
//! - Index `0` is placed onto the stack **first** (bottom) and resolves **last**.
//! - Index `len - 1` is placed onto the stack **last** (top) and resolves **first**.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::error::StackUxError;
use crate::types::{SeatId, StackItemInput, StackItemKind, TargetArrow};

/// Heuristic role used for deterministic automatic ordering of simultaneous triggers.
///
/// Higher weight means the trigger is placed higher on the LIFO stack so it **resolves first**.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum TriggerHeuristicRole {
    /// Setup, ramp, or mana-generating triggers resolve first so later triggers can use them.
    SetupOrMana,
    /// Buffs, +1/+1 counters, or anthem effects resolve before damage/payoffs.
    BuffOrCounter,
    /// Token creation resolves before sacrifice/damage/ETB payoffs.
    CreateToken,
    /// Card draw, scry, or surveil resolves before conditional payoffs.
    DrawOrFilter,
    /// Removal effects resolve before final damage/win checks.
    Removal,
    /// Direct damage, drain, or primary payoff triggers.
    DamageOrPayoff,
    /// Neutral generic trigger with no special ordering bias.
    Generic,
    /// Tax, discard, or sacrifice costs resolve last after beneficial effects.
    SacrificeOrTax,
}

impl TriggerHeuristicRole {
    /// Default integer weight where larger values resolve **first** (top of stack).
    #[must_use]
    pub const fn default_weight(self) -> i32 {
        match self {
            Self::SetupOrMana => 500,
            Self::BuffOrCounter => 400,
            Self::CreateToken => 350,
            Self::DrawOrFilter => 300,
            Self::Removal => 250,
            Self::DamageOrPayoff => 200,
            Self::Generic => 100,
            Self::SacrificeOrTax => 50,
        }
    }
}

/// A triggered ability waiting to be ordered onto the stack (CR 603.3b).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingTrigger {
    pub trigger_id: String,
    pub source_name: String,
    pub ability_key: String,
    pub controller_seat: SeatId,
    pub summary: String,
    pub targets: Vec<TargetArrow>,
    pub heuristic_role: TriggerHeuristicRole,
    /// Optional explicit override for heuristic ordering (higher resolves first).
    pub weight_override: Option<i32>,
}

impl PendingTrigger {
    /// Creates a new pending trigger with generic heuristic role and no targets.
    #[must_use]
    pub fn new(
        trigger_id: impl Into<String>,
        source_name: impl Into<String>,
        ability_key: impl Into<String>,
        controller_seat: SeatId,
        summary: impl Into<String>,
    ) -> Self {
        Self {
            trigger_id: trigger_id.into(),
            source_name: source_name.into(),
            ability_key: ability_key.into(),
            controller_seat,
            summary: summary.into(),
            targets: Vec::new(),
            heuristic_role: TriggerHeuristicRole::Generic,
            weight_override: None,
        }
    }

    /// Sets the heuristic role used by [`TriggerOrderQueue::auto_order_optimal`].
    #[must_use]
    pub const fn with_role(mut self, role: TriggerHeuristicRole) -> Self {
        self.heuristic_role = role;
        self
    }

    /// Sets an explicit ordering weight override (higher resolves first).
    #[must_use]
    pub const fn with_weight_override(mut self, weight: i32) -> Self {
        self.weight_override = Some(weight);
        self
    }

    /// Attaches target arrows to this trigger.
    #[must_use]
    pub fn with_targets(mut self, targets: Vec<TargetArrow>) -> Self {
        self.targets = targets;
        self
    }

    /// Effective ordering weight (higher resolves first = placed closer to top of stack).
    #[must_use]
    pub fn effective_weight(&self) -> i32 {
        self.weight_override
            .unwrap_or_else(|| self.heuristic_role.default_weight())
    }

    /// Converts this ordered trigger into a stack placement input.
    #[must_use]
    pub fn to_stack_input(&self) -> StackItemInput {
        StackItemInput {
            source_name: self.source_name.clone(),
            ability_key: Some(self.ability_key.clone()),
            controller_seat: self.controller_seat,
            kind: StackItemKind::TriggeredAbility,
            targets: self.targets.clone(),
            modal_summary: Some(self.summary.clone()),
            x_value: None,
            mana_value_paid: None,
            rules_tag: Some("CR 603.3b".to_string()),
            copied_from: None,
        }
    }
}

/// Interactive CR 603.3b queue for ordering simultaneous triggers controlled by one player.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerOrderQueue {
    owner_seat: SeatId,
    /// Bottom-to-top placement order (`entries.last()` resolves first).
    entries: Vec<PendingTrigger>,
    confirmed: bool,
}

impl TriggerOrderQueue {
    /// Builds a validated trigger ordering queue for `owner_seat`.
    pub fn new(owner_seat: SeatId, entries: Vec<PendingTrigger>) -> Result<Self, StackUxError> {
        if entries.is_empty() {
            return Err(StackUxError::EmptyTriggerQueue);
        }
        let mut seen = BTreeSet::new();
        for entry in &entries {
            if entry.trigger_id.trim().is_empty() {
                return Err(StackUxError::EmptyTriggerId(entry.trigger_id.clone()));
            }
            if entry.controller_seat != owner_seat {
                return Err(StackUxError::TriggerOwnerMismatch {
                    trigger_id: entry.trigger_id.clone(),
                    expected: owner_seat,
                    actual: entry.controller_seat,
                });
            }
            if !seen.insert(entry.trigger_id.as_str()) {
                return Err(StackUxError::DuplicateTriggerId(entry.trigger_id.clone()));
            }
        }
        Ok(Self {
            owner_seat,
            entries,
            confirmed: false,
        })
    }

    #[must_use]
    pub const fn owner_seat(&self) -> SeatId {
        self.owner_seat
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    #[must_use]
    pub const fn is_confirmed(&self) -> bool {
        self.confirmed
    }

    /// Returns triggers in bottom-to-top placement order (`last()` resolves first).
    #[must_use]
    pub fn entries(&self) -> &[PendingTrigger] {
        &self.entries
    }

    /// Returns triggers in top-to-bottom resolution preview order (`first()` resolves first).
    #[must_use]
    pub fn resolution_preview(&self) -> Vec<&PendingTrigger> {
        self.entries.iter().rev().collect()
    }

    /// Returns `true` when the player controls 2+ simultaneous triggers requiring CR 603.3b ordering UI.
    #[must_use]
    pub fn requires_player_ordering(&self) -> bool {
        self.entries.len() >= 2
    }

    /// Moves the trigger at `index` one slot UP (closer to top of stack / resolves sooner).
    pub fn move_up(&mut self, index: usize) -> Result<(), StackUxError> {
        self.validate_index(index)?;
        if index + 1 < self.entries.len() {
            self.entries.swap(index, index + 1);
            self.confirmed = false;
        }
        Ok(())
    }

    /// Moves the trigger at `index` one slot DOWN (closer to bottom of stack / resolves later).
    pub fn move_down(&mut self, index: usize) -> Result<(), StackUxError> {
        self.validate_index(index)?;
        if index > 0 {
            self.entries.swap(index, index - 1);
            self.confirmed = false;
        }
        Ok(())
    }

    /// Moves the trigger matching `trigger_id` one slot UP (resolves sooner).
    pub fn move_id_up(&mut self, trigger_id: &str) -> Result<(), StackUxError> {
        let index = self.find_index(trigger_id)?;
        self.move_up(index)
    }

    /// Moves the trigger matching `trigger_id` one slot DOWN (resolves later).
    pub fn move_id_down(&mut self, trigger_id: &str) -> Result<(), StackUxError> {
        let index = self.find_index(trigger_id)?;
        self.move_down(index)
    }

    /// Swaps two triggers by index in the bottom-to-top placement slice.
    pub fn swap(&mut self, a: usize, b: usize) -> Result<(), StackUxError> {
        self.validate_index(a)?;
        self.validate_index(b)?;
        if a != b {
            self.entries.swap(a, b);
            self.confirmed = false;
        }
        Ok(())
    }

    /// Deterministically orders triggers using each trigger's heuristic weight.
    ///
    /// Lower-weight triggers are placed at the bottom (resolve last) and higher-weight triggers
    /// are placed at the top (resolve first). Ties break deterministically by `trigger_id`.
    pub fn auto_order_optimal(&mut self) {
        self.entries.sort_by(|left, right| {
            left.effective_weight()
                .cmp(&right.effective_weight())
                .then_with(|| left.trigger_id.cmp(&right.trigger_id))
        });
        self.confirmed = false;
    }

    /// Marks the queue confirmed and returns triggers in bottom-to-top stack placement order.
    pub fn confirm_order(&mut self) -> Result<Vec<PendingTrigger>, StackUxError> {
        if self.entries.is_empty() {
            return Err(StackUxError::EmptyTriggerQueue);
        }
        self.confirmed = true;
        Ok(self.entries.clone())
    }

    fn validate_index(&self, index: usize) -> Result<(), StackUxError> {
        if index >= self.entries.len() {
            return Err(StackUxError::TriggerIndexOutOfBounds {
                index,
                len: self.entries.len(),
            });
        }
        Ok(())
    }

    fn find_index(&self, trigger_id: &str) -> Result<usize, StackUxError> {
        self.entries
            .iter()
            .position(|entry| entry.trigger_id == trigger_id)
            .ok_or_else(|| StackUxError::TriggerNotFound(trigger_id.to_string()))
    }
}

/// Interleaves confirmed simultaneous trigger lists according to APNAP order (CR 101.4, CR 603.3b).
///
/// Starting with `active_seat` and cycling through `seat_order`, each seat's bottom-to-top list is
/// appended in turn. Thus the active player's triggers sit on the bottom (resolve last) and the
/// last non-active player in turn order sits on top (resolves first).
#[must_use]
pub fn apnap_interleave(
    active_seat: SeatId,
    seat_order: &[SeatId],
    confirmed_by_seat: &BTreeMap<SeatId, Vec<PendingTrigger>>,
) -> Vec<PendingTrigger> {
    let mut ordered_seats = Vec::with_capacity(seat_order.len().max(1));
    if let Some(start_idx) = seat_order.iter().position(|seat| *seat == active_seat) {
        for offset in 0..seat_order.len() {
            ordered_seats.push(seat_order[(start_idx + offset) % seat_order.len()]);
        }
    } else {
        ordered_seats.push(active_seat);
        for seat in seat_order {
            if *seat != active_seat {
                ordered_seats.push(*seat);
            }
        }
    }

    let mut placed = Vec::new();
    let mut seen = BTreeSet::new();
    for seat in ordered_seats {
        if seen.insert(seat)
            && let Some(triggers) = confirmed_by_seat.get(&seat)
        {
            placed.extend(triggers.iter().cloned());
        }
    }
    // Include any extra seats not listed in `seat_order` deterministically by SeatId.
    for (seat, triggers) in confirmed_by_seat {
        if seen.insert(*seat) {
            placed.extend(triggers.iter().cloned());
        }
    }
    placed
}
