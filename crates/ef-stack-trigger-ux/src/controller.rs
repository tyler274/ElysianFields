//! Stateful orchestrator combining the LIFO stack tower, CR 603.3b trigger queues,
//! Arena priority hold/yield preferences, and interactive target/modal/cost selection.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::digest::json_digest;
use crate::error::StackUxError;
use crate::priority::{
    LegalActionAvailability, PhaseId, PriorityContext, PriorityDecision, PriorityPreferences,
    should_pause_for_player,
};
use crate::selection::TargetSelectionSession;
use crate::trigger_queue::{PendingTrigger, TriggerOrderQueue, apnap_interleave};
use crate::types::{
    SeatId, StackItemEntry, StackItemId, StackItemInput, StackItemKind, StackItemSummary,
    StackItemView, StackTowerSnapshot,
};

/// Maximum number of recently resolved stack items retained in `resolved_history`.
pub const MAX_RESOLVED_HISTORY: usize = 256;

/// Maximum permitted raw JSON byte length for [`StackPriorityController::from_json`] (1 MiB).
pub const MAX_STACK_CONTROLLER_JSON_BYTES: usize = 1024 * 1024;

/// Top-level UI-ready controller for stack visualization, trigger ordering, and priority UX.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackPriorityController {
    viewer_seat: SeatId,
    active_seat: SeatId,
    phase: PhaseId,
    next_item_id: u64,
    /// LIFO stack ordered bottom-to-top (`last()` resolves next).
    stack: Vec<StackItemEntry>,
    /// Simultaneous CR 603.3b trigger queues waiting to be ordered/placed onto the stack.
    pending_trigger_queues: BTreeMap<SeatId, TriggerOrderQueue>,
    priority: PriorityPreferences,
    active_selection: Option<TargetSelectionSession>,
    /// Recently resolved items ordered oldest-to-newest.
    resolved_history: Vec<StackItemView>,
}

impl StackPriorityController {
    /// Creates a new empty controller for the given viewer, active player, and phase.
    #[must_use]
    pub fn new(viewer_seat: SeatId, active_seat: SeatId, phase: PhaseId) -> Self {
        Self {
            viewer_seat,
            active_seat,
            phase,
            next_item_id: 1,
            stack: Vec::new(),
            pending_trigger_queues: BTreeMap::new(),
            priority: PriorityPreferences::new(),
            active_selection: None,
            resolved_history: Vec::new(),
        }
    }

    #[must_use]
    pub const fn viewer_seat(&self) -> SeatId {
        self.viewer_seat
    }

    #[must_use]
    pub const fn active_seat(&self) -> SeatId {
        self.active_seat
    }

    #[must_use]
    pub const fn phase(&self) -> PhaseId {
        self.phase
    }

    pub fn set_active_seat(&mut self, seat: SeatId) {
        if self.active_seat != seat {
            self.active_seat = seat;
            self.priority.on_turn_advance();
        }
    }

    /// Advances to `next_phase`, automatically clearing `FullControlThisPhase`.
    pub fn advance_phase(&mut self, next_phase: PhaseId) {
        self.phase = next_phase;
        self.priority.on_phase_advance();
    }

    /// Allocates the next monotonic [`StackItemId`].
    pub fn allocate_item_id(&mut self) -> StackItemId {
        let id = StackItemId(self.next_item_id);
        self.next_item_id = self.next_item_id.saturating_add(1);
        id
    }

    /// Pushes a spell, triggered ability, activated ability, or copy onto the top of the stack.
    pub fn push_item(&mut self, input: StackItemInput) -> StackItemId {
        let item_id = self.allocate_item_id();
        self.stack.push(StackItemEntry {
            item_id,
            source_name: input.source_name,
            ability_key: input.ability_key,
            controller_seat: input.controller_seat,
            kind: input.kind,
            targets: input.targets,
            modal_summary: input.modal_summary,
            x_value: input.x_value,
            mana_value_paid: input.mana_value_paid,
            rules_tag: input.rules_tag,
            copied_from: input.copied_from,
        });
        item_id
    }

    /// Copies an existing stack item onto the top of the stack (CR 707.10).
    pub fn push_copy(
        &mut self,
        source_item_id: StackItemId,
        controller_seat: SeatId,
    ) -> Result<StackItemId, StackUxError> {
        let original = self
            .stack
            .iter()
            .find(|entry| entry.item_id == source_item_id)
            .ok_or(StackUxError::StackItemNotFound(source_item_id))?
            .clone();
        let copy_id = self.push_item(StackItemInput {
            source_name: original.source_name,
            ability_key: original.ability_key,
            controller_seat,
            kind: StackItemKind::Copy,
            targets: original.targets,
            modal_summary: original.modal_summary,
            x_value: original.x_value,
            mana_value_paid: original.mana_value_paid,
            rules_tag: Some("CR 707.10".to_string()),
            copied_from: Some(source_item_id),
        });
        Ok(copy_id)
    }

    /// Pops and resolves the top item of the LIFO stack, recording it in `resolved_history`.
    pub fn pop_resolve(&mut self) -> Result<StackItemView, StackUxError> {
        let entry = self.stack.pop().ok_or(StackUxError::EmptyStack)?;
        let view = StackItemView {
            item_id: entry.item_id,
            source_name: entry.source_name,
            ability_key: entry.ability_key,
            controller_seat: entry.controller_seat,
            kind: entry.kind,
            targets: entry.targets,
            resolves_next: true,
            modal_summary: entry.modal_summary,
            x_value: entry.x_value,
            mana_value_paid: entry.mana_value_paid,
            rules_tag: entry.rules_tag,
            copied_from: entry.copied_from,
            can_respond: false,
            depth_from_top: 0,
        };
        if self.resolved_history.len() >= MAX_RESOLVED_HISTORY {
            let drop_count = (self.resolved_history.len() - MAX_RESOLVED_HISTORY)
                .saturating_add(1)
                .min(self.resolved_history.len());
            let _ = self.resolved_history.drain(..drop_count);
        }
        self.resolved_history.push(view.clone());
        Ok(view)
    }

    /// Removes an arbitrary item from the stack (e.g., countered or exiled from the stack).
    pub fn remove_item(&mut self, item_id: StackItemId) -> Result<StackItemEntry, StackUxError> {
        let index = self
            .stack
            .iter()
            .position(|entry| entry.item_id == item_id)
            .ok_or(StackUxError::StackItemNotFound(item_id))?;
        Ok(self.stack.remove(index))
    }

    #[must_use]
    pub fn stack_len(&self) -> usize {
        self.stack.len()
    }

    #[must_use]
    pub fn stack_is_empty(&self) -> bool {
        self.stack.is_empty()
    }

    #[must_use]
    pub fn resolved_history(&self) -> &[StackItemView] {
        &self.resolved_history
    }

    /// Builds a deterministic, UI-ready bottom-to-top LIFO stack tower snapshot.
    #[must_use]
    pub fn stack_snapshot(&self, legal_actions: LegalActionAvailability) -> StackTowerSnapshot {
        let total_items = self.stack.len();
        let can_viewer_respond =
            total_items > 0 && legal_actions != LegalActionAvailability::NoActions;
        let items: Vec<StackItemView> = self
            .stack
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                let resolves_next = index + 1 == total_items;
                StackItemView {
                    item_id: entry.item_id,
                    source_name: entry.source_name.clone(),
                    ability_key: entry.ability_key.clone(),
                    controller_seat: entry.controller_seat,
                    kind: entry.kind,
                    targets: entry.targets.clone(),
                    resolves_next,
                    modal_summary: entry.modal_summary.clone(),
                    x_value: entry.x_value,
                    mana_value_paid: entry.mana_value_paid,
                    rules_tag: entry.rules_tag.clone(),
                    copied_from: entry.copied_from,
                    can_respond: resolves_next && can_viewer_respond,
                    depth_from_top: total_items - 1 - index,
                }
            })
            .collect();
        let top_item_id = items.last().map(|item| item.item_id);
        let digest = json_digest(&items);
        StackTowerSnapshot {
            items,
            top_item_id,
            total_items,
            viewer_seat: self.viewer_seat,
            can_viewer_respond,
            digest,
        }
    }

    /// Registers a simultaneous CR 603.3b trigger queue for its owning seat.
    pub fn enqueue_simultaneous_triggers(
        &mut self,
        queue: TriggerOrderQueue,
    ) -> Result<(), StackUxError> {
        if queue.is_empty() {
            return Err(StackUxError::EmptyTriggerQueue);
        }
        self.pending_trigger_queues
            .insert(queue.owner_seat(), queue);
        Ok(())
    }

    #[must_use]
    pub fn trigger_queue(&self, seat: SeatId) -> Option<&TriggerOrderQueue> {
        self.pending_trigger_queues.get(&seat)
    }

    pub fn trigger_queue_mut(&mut self, seat: SeatId) -> Option<&mut TriggerOrderQueue> {
        self.pending_trigger_queues.get_mut(&seat)
    }

    /// Verifies all queued trigger lists are confirmed, interleaves them in APNAP order,
    /// clears the queues, and pushes the resulting triggers bottom-to-top onto the LIFO stack.
    pub fn commit_apnap_triggers(
        &mut self,
        seat_order: &[SeatId],
    ) -> Result<Vec<StackItemId>, StackUxError> {
        let mut confirmed_by_seat: BTreeMap<SeatId, Vec<PendingTrigger>> = BTreeMap::new();
        for (seat, queue) in &self.pending_trigger_queues {
            if !queue.is_confirmed() {
                return Err(StackUxError::TriggerQueueNotConfirmed(*seat));
            }
            confirmed_by_seat.insert(*seat, queue.entries().to_vec());
        }

        let ordered = apnap_interleave(self.active_seat, seat_order, &confirmed_by_seat);
        self.pending_trigger_queues.clear();

        let mut pushed_ids = Vec::with_capacity(ordered.len());
        for trigger in ordered {
            pushed_ids.push(self.push_item(trigger.to_stack_input()));
        }
        Ok(pushed_ids)
    }

    #[must_use]
    pub const fn priority_prefs(&self) -> &PriorityPreferences {
        &self.priority
    }

    pub fn priority_prefs_mut(&mut self) -> &mut PriorityPreferences {
        &mut self.priority
    }

    /// Pure convenience wrapper evaluating [`should_pause_for_player`] against current top-of-stack state.
    #[must_use]
    pub fn should_pause_for_player(
        &self,
        legal_actions: LegalActionAvailability,
        just_cast_own_item: bool,
        mandatory_decision: bool,
    ) -> PriorityDecision {
        let stack_top = self.stack.last().map(|entry| StackItemSummary {
            item_id: entry.item_id,
            controller_seat: entry.controller_seat,
            kind: entry.kind,
            ability_key: entry.ability_key.clone(),
        });
        let ctx = PriorityContext {
            viewer_seat: self.viewer_seat,
            active_seat: self.active_seat,
            phase: self.phase,
            stack_top,
            legal_actions,
            just_cast_own_item,
            mandatory_decision,
        };
        should_pause_for_player(&self.priority, &ctx)
    }

    /// Starts an interactive target/modal/X-value/cost selection session.
    pub fn begin_selection(&mut self, session: TargetSelectionSession) -> Result<(), StackUxError> {
        if let Some(active) = &self.active_selection {
            return Err(StackUxError::SelectionAlreadyActive(active.item_id));
        }
        self.active_selection = Some(session);
        Ok(())
    }

    #[must_use]
    pub fn selection(&self) -> Option<&TargetSelectionSession> {
        self.active_selection.as_ref()
    }

    pub fn selection_mut(&mut self) -> Option<&mut TargetSelectionSession> {
        self.active_selection.as_mut()
    }

    /// Cancels and returns the active selection session, if any.
    pub fn cancel_selection(&mut self) -> Option<TargetSelectionSession> {
        self.active_selection.take()
    }

    /// Validates the active selection session, clears it, and pushes the confirmed item onto the stack.
    pub fn confirm_selection_to_stack(
        &mut self,
        kind: StackItemKind,
        ability_key: Option<String>,
        rules_tag: Option<String>,
    ) -> Result<StackItemId, StackUxError> {
        let confirmed = self
            .active_selection
            .as_ref()
            .ok_or(StackUxError::NoActiveSelection)?
            .confirm()?;
        self.active_selection = None;

        let item_id = self.push_item(StackItemInput {
            source_name: confirmed.source_name,
            ability_key,
            controller_seat: confirmed.controller_seat,
            kind,
            targets: confirmed.targets,
            modal_summary: confirmed.modal_summary,
            x_value: confirmed.x_value,
            mana_value_paid: Some(confirmed.cost_breakdown.total_mana_value),
            rules_tag,
            copied_from: None,
        });
        Ok(item_id)
    }

    /// Deterministic lowercase 16-hex-char FNV-1a 64-bit digest of the entire controller state.
    #[must_use]
    pub fn state_digest(&self) -> String {
        json_digest(self)
    }

    /// Serializes the controller state to lossless pretty JSON.
    pub fn to_json(&self) -> Result<String, StackUxError> {
        serde_json::to_string_pretty(self).map_err(|err| StackUxError::InvalidJson(err.to_string()))
    }

    /// Deserializes a controller state from JSON produced by [`Self::to_json`].
    pub fn from_json(json: &str) -> Result<Self, StackUxError> {
        if json.len() > MAX_STACK_CONTROLLER_JSON_BYTES {
            return Err(StackUxError::InvalidJson(format!(
                "stack controller JSON byte length {} exceeds limit {MAX_STACK_CONTROLLER_JSON_BYTES}",
                json.len()
            )));
        }
        serde_json::from_str(json).map_err(|err| StackUxError::InvalidJson(err.to_string()))
    }
}
