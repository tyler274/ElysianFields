//! Core identifiers, stack item representations, and LIFO tower snapshot views.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Player seat index (`0`..`N-1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SeatId(pub u8);

impl fmt::Display for SeatId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Unique monotonically allocated identifier for an object placed on the stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct StackItemId(pub u64);

impl fmt::Display for StackItemId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Classification of an item on the MTG stack (CR 405).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StackItemKind {
    /// A spell cast onto the stack.
    Spell,
    /// A triggered ability (CR 603).
    TriggeredAbility,
    /// An activated ability (CR 602).
    ActivatedAbility,
    /// A copy of a spell or ability on the stack (CR 707.10).
    Copy,
}

impl StackItemKind {
    /// Short badge label for compact stack card rendering.
    #[must_use]
    pub const fn badge_label(self) -> &'static str {
        match self {
            Self::Spell => "Spell",
            Self::TriggeredAbility => "Trigger",
            Self::ActivatedAbility => "Activated",
            Self::Copy => "Copy",
        }
    }
}

/// Zone where a target arrow points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TargetZone {
    Stack,
    Battlefield,
    Graveyard,
    Exile,
    Hand,
    Player,
    CommandZone,
}

/// Target arrow metadata rendered from a stack item to its target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetArrow {
    pub target_id: String,
    pub label: String,
    pub zone: TargetZone,
    pub controller_seat: Option<SeatId>,
    pub is_legal: bool,
}

/// Input payload for pushing a spell or ability onto the stack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackItemInput {
    pub source_name: String,
    pub ability_key: Option<String>,
    pub controller_seat: SeatId,
    pub kind: StackItemKind,
    pub targets: Vec<TargetArrow>,
    pub modal_summary: Option<String>,
    pub x_value: Option<u32>,
    pub mana_value_paid: Option<u32>,
    pub rules_tag: Option<String>,
    pub copied_from: Option<StackItemId>,
}

impl StackItemInput {
    /// Convenience constructor for a standard stack item with optional metadata left empty.
    #[must_use]
    pub fn new(
        source_name: impl Into<String>,
        controller_seat: SeatId,
        kind: StackItemKind,
    ) -> Self {
        Self {
            source_name: source_name.into(),
            ability_key: None,
            controller_seat,
            kind,
            targets: Vec::new(),
            modal_summary: None,
            x_value: None,
            mana_value_paid: None,
            rules_tag: None,
            copied_from: None,
        }
    }
}

/// Internal stored entry on the controller's LIFO stack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackItemEntry {
    pub item_id: StackItemId,
    pub source_name: String,
    pub ability_key: Option<String>,
    pub controller_seat: SeatId,
    pub kind: StackItemKind,
    pub targets: Vec<TargetArrow>,
    pub modal_summary: Option<String>,
    pub x_value: Option<u32>,
    pub mana_value_paid: Option<u32>,
    pub rules_tag: Option<String>,
    pub copied_from: Option<StackItemId>,
}

/// Lightweight summary of the top stack item used by priority evaluation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackItemSummary {
    pub item_id: StackItemId,
    pub controller_seat: SeatId,
    pub kind: StackItemKind,
    pub ability_key: Option<String>,
}

/// UI-ready view of a single item in the bottom-to-top LIFO stack tower.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackItemView {
    pub item_id: StackItemId,
    pub source_name: String,
    pub ability_key: Option<String>,
    pub controller_seat: SeatId,
    pub kind: StackItemKind,
    pub targets: Vec<TargetArrow>,
    pub resolves_next: bool,
    pub modal_summary: Option<String>,
    pub x_value: Option<u32>,
    pub mana_value_paid: Option<u32>,
    pub rules_tag: Option<String>,
    pub copied_from: Option<StackItemId>,
    pub can_respond: bool,
    /// `0` for the top item (resolves next), increasing downward.
    pub depth_from_top: usize,
}

/// Complete bottom-to-top LIFO stack tower snapshot ready for UI rendering.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackTowerSnapshot {
    /// Items ordered bottom-to-top (`items.last()` resolves next).
    pub items: Vec<StackItemView>,
    pub top_item_id: Option<StackItemId>,
    pub total_items: usize,
    pub viewer_seat: SeatId,
    pub can_viewer_respond: bool,
    pub digest: String,
}
