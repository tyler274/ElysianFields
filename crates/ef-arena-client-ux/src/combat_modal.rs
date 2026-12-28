//! Combat damage assignment order modal (CR 510.1c/d) allowing players to reorder
//! multiple blockers assigned to an attacker and automatically preview lethal damage
//! splits and trample spillover (including deathtouch and indestructible rules).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::ArenaClientUxError;

/// Attacker combat keywords relevant to damage assignment order and trample math.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AttackerDamageProfile {
    /// Standard combat damage rules (no deathtouch, no trample).
    #[default]
    Standard,
    /// Deathtouch only (1 damage counts as lethal under CR 702.2c).
    Deathtouch,
    /// Trample only (excess beyond lethal spills to defender under CR 702.19b).
    Trample,
    /// Both deathtouch and trample (1 damage per blocker is lethal; rest tramples over).
    DeathtouchTrample,
}

impl AttackerDamageProfile {
    /// Returns true if the attacker has deathtouch.
    #[must_use]
    pub const fn has_deathtouch(self) -> bool {
        matches!(self, Self::Deathtouch | Self::DeathtouchTrample)
    }

    /// Returns true if the attacker has trample.
    #[must_use]
    pub const fn has_trample(self) -> bool {
        matches!(self, Self::Trample | Self::DeathtouchTrample)
    }
}

/// One blocking creature inside the blocker damage assignment queue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockerOrderEntry {
    /// Blocking creature object ID.
    pub blocker_id: u64,
    /// Blocking creature display name.
    pub name: String,
    /// Blocker current power (informational for crackback preview).
    pub power: i32,
    /// Blocker current toughness.
    pub toughness: i32,
    /// Damage already marked on the blocker earlier this turn.
    pub damage_marked: i32,
    /// Whether the blocker is indestructible (still requires normal lethal assignment for trample).
    pub indestructible: bool,
}

impl BlockerOrderEntry {
    /// Remaining toughness before taking combat damage from this attacker.
    #[must_use]
    pub fn remaining_toughness(&self) -> i32 {
        self.toughness.saturating_sub(self.damage_marked).max(0)
    }

    /// Minimum lethal damage required from an attacker with the given [`AttackerDamageProfile`].
    #[must_use]
    pub fn lethal_required(&self, profile: AttackerDamageProfile) -> i32 {
        let remaining = self.remaining_toughness();
        if remaining == 0 {
            0
        } else if profile.has_deathtouch() {
            1
        } else {
            remaining
        }
    }
}

/// Per-blocker row in the computed combat damage preview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockerDamageSlot {
    /// Blocking creature object ID.
    pub blocker_id: u64,
    /// Blocking creature display name.
    pub name: String,
    /// Remaining toughness prior to this assignment.
    pub remaining_toughness: i32,
    /// Lethal damage required according to CR 510.1c / 702.2c.
    pub lethal_required: i32,
    /// Damage currently assigned to this blocker.
    pub assigned_damage: i32,
    /// True when `assigned_damage >= lethal_required`.
    pub meets_lethal: bool,
    /// True when the blocker has indestructible (takes damage but will not be destroyed).
    pub indestructible: bool,
}

/// Computed lethal-damage split and trample spillover preview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatDamagePreview {
    /// Ordered per-blocker damage breakdown.
    pub slots: Vec<BlockerDamageSlot>,
    /// Attacker total power available to assign.
    pub attacker_power: i32,
    /// Sum of damage assigned across all blockers.
    pub total_assigned_to_blockers: i32,
    /// Excess damage trampling through to the defending player/planeswalker.
    pub trample_spillover: i32,
    /// Any remaining unassigned power (zero under standard auto-assignment).
    pub unassigned_power: i32,
    /// True when every blocker before the last received at least lethal damage.
    pub legal_assignment: bool,
}

/// Confirmed payload emitted when the player accepts the blocker order & damage split.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfirmedBlockerOrder {
    /// Attacking creature object ID.
    pub attacker_id: u64,
    /// Final ordered list of blocking creature IDs.
    pub ordered_blocker_ids: Vec<u64>,
    /// Combat damage assigned to each blocker ID.
    pub damage_by_blocker: BTreeMap<u64, i32>,
    /// Excess damage assigned to the defender via trample.
    pub trample_spillover: i32,
}

/// Modal state for ordering multiple blockers and previewing lethal + trample splits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct BlockerOrderModal {
    /// Whether the modal is currently open.
    pub open: bool,
    /// Attacking creature object ID.
    pub attacker_id: u64,
    /// Attacking creature name.
    pub attacker_name: String,
    /// Attacking creature power.
    pub attacker_power: i32,
    /// Defending player seat index.
    pub defender_seat: u8,
    /// Deathtouch / trample keyword profile for lethal math.
    pub profile: AttackerDamageProfile,
    /// Ordered blocker queue (`index 0` receives damage first).
    pub ordered_blockers: Vec<BlockerOrderEntry>,
    /// Optional manual damage overrides (`blocker_id -> damage`).
    pub manual_overrides: BTreeMap<u64, i32>,
}

impl BlockerOrderModal {
    /// Creates a closed blocker-order modal.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Opens the modal for an attacker blocked by one or more creatures.
    pub fn open_for(
        &mut self,
        attacker_id: u64,
        attacker_name: String,
        attacker_power: i32,
        defender_seat: u8,
        profile: AttackerDamageProfile,
        blockers: Vec<BlockerOrderEntry>,
    ) {
        self.open = true;
        self.attacker_id = attacker_id;
        self.attacker_name = attacker_name;
        self.attacker_power = attacker_power.max(0);
        self.defender_seat = defender_seat;
        self.profile = profile;
        self.ordered_blockers = blockers;
        self.manual_overrides.clear();
    }

    /// Moves a blocker one slot earlier (higher damage priority).
    pub fn move_up(&mut self, blocker_id: u64) -> bool {
        let Some(idx) = self
            .ordered_blockers
            .iter()
            .position(|b| b.blocker_id == blocker_id)
        else {
            return false;
        };
        if idx == 0 {
            return false;
        }
        self.ordered_blockers.swap(idx, idx - 1);
        self.manual_overrides.clear();
        true
    }

    /// Moves a blocker one slot later (lower damage priority).
    pub fn move_down(&mut self, blocker_id: u64) -> bool {
        let Some(idx) = self
            .ordered_blockers
            .iter()
            .position(|b| b.blocker_id == blocker_id)
        else {
            return false;
        };
        if idx.saturating_add(1) >= self.ordered_blockers.len() {
            return false;
        }
        self.ordered_blockers.swap(idx, idx + 1);
        self.manual_overrides.clear();
        true
    }

    /// Moves a blocker directly to `target_index` clamped within bounds.
    pub fn move_to_index(&mut self, blocker_id: u64, target_index: usize) -> bool {
        let Some(idx) = self
            .ordered_blockers
            .iter()
            .position(|b| b.blocker_id == blocker_id)
        else {
            return false;
        };
        let clamped = target_index.min(self.ordered_blockers.len().saturating_sub(1));
        if idx == clamped {
            return false;
        }
        let entry = self.ordered_blockers.remove(idx);
        self.ordered_blockers.insert(clamped, entry);
        self.manual_overrides.clear();
        true
    }

    /// Overrides the damage assigned to a specific blocker for manual fine-tuning.
    pub fn set_manual_damage(
        &mut self,
        blocker_id: u64,
        damage: i32,
    ) -> Result<(), ArenaClientUxError> {
        if !self
            .ordered_blockers
            .iter()
            .any(|b| b.blocker_id == blocker_id)
        {
            return Err(ArenaClientUxError::InvalidInteraction {
                reason: format!("Blocker {blocker_id} is not in the active combat order."),
            });
        }
        self.manual_overrides.insert(blocker_id, damage.max(0));
        Ok(())
    }

    /// Clears all manual overrides, restoring automatic lethal-first damage assignment.
    pub fn clear_manual_overrides(&mut self) {
        self.manual_overrides.clear();
    }

    /// Auto-computes the lethal damage split and trample spillover preview.
    #[must_use]
    pub fn compute_damage_preview(&self) -> CombatDamagePreview {
        let mut remaining = self.attacker_power.max(0);
        let mut slots = Vec::with_capacity(self.ordered_blockers.len());
        let last_idx = self.ordered_blockers.len().saturating_sub(1);

        for (idx, blocker) in self.ordered_blockers.iter().enumerate() {
            let lethal = blocker.lethal_required(self.profile);
            let assigned = if let Some(manual) = self.manual_overrides.get(&blocker.blocker_id) {
                (*manual).max(0).min(remaining)
            } else if idx == last_idx && !self.profile.has_trample() {
                // Without trample, CR 510.1c assigns all leftover combat damage to blockers.
                remaining
            } else {
                lethal.min(remaining)
            };
            remaining = remaining.saturating_sub(assigned);
            slots.push(BlockerDamageSlot {
                blocker_id: blocker.blocker_id,
                name: blocker.name.clone(),
                remaining_toughness: blocker.remaining_toughness(),
                lethal_required: lethal,
                assigned_damage: assigned,
                meets_lethal: assigned >= lethal,
                indestructible: blocker.indestructible,
            });
        }

        let total_assigned_to_blockers = slots
            .iter()
            .fold(0_i32, |acc, s| acc.saturating_add(s.assigned_damage));
        let trample_spillover =
            if self.profile.has_trample() && slots.iter().all(|s| s.meets_lethal) {
                remaining
            } else {
                0
            };
        let unassigned_power = remaining.saturating_sub(trample_spillover).max(0);

        // CR 510.1c legality check: no blocker may receive damage before earlier blockers are lethal.
        let mut seen_non_lethal = false;
        let mut legal_assignment = unassigned_power == 0;
        for slot in &slots {
            if seen_non_lethal && slot.assigned_damage > 0 {
                legal_assignment = false;
            }
            if !slot.meets_lethal {
                seen_non_lethal = true;
            }
        }

        CombatDamagePreview {
            slots,
            attacker_power: self.attacker_power.max(0),
            total_assigned_to_blockers,
            trample_spillover,
            unassigned_power,
            legal_assignment,
        }
    }

    /// Confirms the blocker order and returns the validated damage assignment payload.
    pub fn confirm(&mut self) -> Result<ConfirmedBlockerOrder, ArenaClientUxError> {
        if !self.open {
            return Err(ArenaClientUxError::InvalidInteraction {
                reason: "No blocker order modal is open.".to_string(),
            });
        }
        let preview = self.compute_damage_preview();
        if !preview.legal_assignment {
            return Err(ArenaClientUxError::InvalidInteraction {
                reason: "Damage assignment violates CR 510.1c lethal-order rules.".to_string(),
            });
        }
        let ordered_blocker_ids = self.ordered_blockers.iter().map(|b| b.blocker_id).collect();
        let damage_by_blocker = preview
            .slots
            .iter()
            .map(|s| (s.blocker_id, s.assigned_damage))
            .collect();
        let payload = ConfirmedBlockerOrder {
            attacker_id: self.attacker_id,
            ordered_blocker_ids,
            damage_by_blocker,
            trample_spillover: preview.trample_spillover,
        };
        self.close();
        Ok(payload)
    }

    /// Closes the modal and clears temporary overrides.
    pub fn close(&mut self) {
        self.open = false;
        self.manual_overrides.clear();
    }
}
