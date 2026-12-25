//! LIFO stack representation for spells and abilities (CR 405).

use serde::{Deserialize, Serialize};

use crate::ids::{AbilityId, CardDefId, ObjectId, PlayerId};

/// Distinguishes spells from activated and triggered abilities on the stack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StackItemKind {
    /// A spell object awaiting resolution.
    Spell {
        /// Object ID of the spell on the stack.
        object_id: ObjectId,
        /// Player controlling the spell.
        controller: PlayerId,
        /// Card definition backing the spell.
        card_def_id: CardDefId,
    },
    /// An activated ability on the stack.
    ActivatedAbility {
        /// Source object that generated the ability.
        source: ObjectId,
        /// Player controlling the ability.
        controller: PlayerId,
        /// Specific ability identifier.
        ability_id: AbilityId,
    },
    /// A triggered ability on the stack.
    TriggeredAbility {
        /// Source object that triggered.
        source: ObjectId,
        /// Player controlling the trigger.
        controller: PlayerId,
        /// Specific ability identifier.
        ability_id: AbilityId,
    },
}

/// Single entry placed on the LIFO [`Stack`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackItem {
    /// Unique object ID assigned to this stack entry.
    pub id: ObjectId,
    /// Kind and payload of the spell or ability.
    pub kind: StackItemKind,
}

impl StackItem {
    /// Returns the controller of this stack entry.
    #[must_use]
    pub const fn controller(&self) -> PlayerId {
        match &self.kind {
            StackItemKind::Spell { controller, .. }
            | StackItemKind::ActivatedAbility { controller, .. }
            | StackItemKind::TriggeredAbility { controller, .. } => *controller,
        }
    }
}

/// Ordered LIFO stack of spells and abilities (CR 405.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Stack {
    items: Vec<StackItem>,
}

impl Stack {
    /// Creates an empty stack.
    #[must_use]
    pub const fn new() -> Self {
        Self { items: Vec::new() }
    }

    /// Pushes a new item onto the top of the stack.
    pub fn push(&mut self, item: StackItem) {
        self.items.push(item);
    }

    /// Removes and returns the top item on the stack.
    pub fn pop(&mut self) -> Option<StackItem> {
        self.items.pop()
    }

    /// Returns a reference to the top item without removing it.
    #[must_use]
    pub fn peek(&self) -> Option<&StackItem> {
        self.items.last()
    }

    /// Iterates stack items from top (next to resolve) to bottom.
    pub fn iter_top_down(&self) -> impl Iterator<Item = &StackItem> {
        self.items.iter().rev()
    }

    /// Returns `true` if no spells or abilities are on the stack.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Number of items currently on the stack.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Removes and returns all stack items matching `pred`, preserving LIFO order of remaining items.
    pub fn remove_where<F: FnMut(&StackItem) -> bool>(&mut self, mut pred: F) -> Vec<StackItem> {
        let mut removed = Vec::new();
        let mut kept = Vec::with_capacity(self.items.len());
        for item in self.items.drain(..) {
            if pred(&item) {
                removed.push(item);
            } else {
                kept.push(item);
            }
        }
        self.items = kept;
        removed
    }

    /// Removes and returns all stack items controlled by `player`, preserving LIFO order.
    pub fn remove_by_player(&mut self, player: PlayerId) -> Vec<StackItem> {
        self.remove_where(|item| item.controller() == player)
    }
}
