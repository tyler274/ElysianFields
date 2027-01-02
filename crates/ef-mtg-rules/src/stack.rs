//! LIFO stack representation for spells and abilities (CR 405).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::ids::{AbilityId, CardDefId, ObjectId, PlayerId};
use crate::zones::ZoneKind;

/// Destination replacement policy when a non-permanent spell leaves the stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SpellResolutionDestination {
    /// Standard resolution destination (owner's graveyard for instants/sorceries).
    #[default]
    Default,
    /// Exile replacement flag (for example, Flashback CR 702.34a).
    ExileInsteadOfGraveyard,
}

/// Optional casting metadata tracked alongside a [`StackItem`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub struct AsThoughCastMetadata {
    /// Zone the spell was cast from, when recorded.
    pub source_zone: Option<ZoneKind>,
    /// When `true`, a non-permanent spell is exiled instead of going to the graveyard.
    pub exile_instead_of_graveyard: bool,
    /// When `true`, a sorcery-speed card was cast using a Flash/instant-speed override.
    pub used_flash_override: bool,
    /// When `true`, mana was spent under an any-color filter.
    pub used_any_color_mana: bool,
}

impl AsThoughCastMetadata {
    /// Returns the typed resolution destination policy for this metadata.
    #[must_use]
    pub const fn resolution_destination(self) -> SpellResolutionDestination {
        if self.exile_instead_of_graveyard {
            SpellResolutionDestination::ExileInsteadOfGraveyard
        } else {
            SpellResolutionDestination::Default
        }
    }
}

/// Resolves the destination zone for a non-permanent spell leaving the stack.
#[must_use]
pub const fn resolve_nonpermanent_zone(exile_instead_of_graveyard: bool) -> ZoneKind {
    if exile_instead_of_graveyard {
        ZoneKind::Exile
    } else {
        ZoneKind::Graveyard
    }
}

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
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    metadata: BTreeMap<ObjectId, AsThoughCastMetadata>,
}

impl Stack {
    /// Creates an empty stack.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            items: Vec::new(),
            metadata: BTreeMap::new(),
        }
    }

    /// Pushes a new item onto the top of the stack, clearing any stale metadata for its ID.
    pub fn push(&mut self, item: StackItem) {
        let _ = self.metadata.remove(&item.id);
        self.items.push(item);
    }

    /// Pushes a new item along with its [`AsThoughCastMetadata`].
    pub fn push_with_metadata(&mut self, item: StackItem, meta: AsThoughCastMetadata) {
        let id = item.id;
        self.items.push(item);
        let _ = self.metadata.insert(id, meta);
    }

    /// Returns the [`AsThoughCastMetadata`] attached to stack entry `id`, if any.
    #[must_use]
    pub fn item_metadata(&self, id: ObjectId) -> Option<AsThoughCastMetadata> {
        self.metadata.get(&id).copied()
    }

    /// Marks whether stack entry `id` carries the Flashback/exile replacement flag.
    pub fn set_exile_instead_of_graveyard(&mut self, id: ObjectId, exile: bool) {
        let entry = self.metadata.entry(id).or_default();
        entry.exile_instead_of_graveyard = exile;
    }

    /// Returns `true` if stack entry `id` is flagged to exile instead of entering the graveyard.
    #[must_use]
    pub fn exile_instead_of_graveyard(&self, id: ObjectId) -> bool {
        self.metadata
            .get(&id)
            .is_some_and(|meta| meta.exile_instead_of_graveyard)
    }

    /// Removes and returns the top item on the stack, discarding any attached metadata.
    pub fn pop(&mut self) -> Option<StackItem> {
        let item = self.items.pop()?;
        let _ = self.metadata.remove(&item.id);
        Some(item)
    }

    /// Removes and returns the top item along with any attached [`AsThoughCastMetadata`].
    pub fn pop_with_metadata(&mut self) -> Option<(StackItem, Option<AsThoughCastMetadata>)> {
        let item = self.items.pop()?;
        let meta = self.metadata.remove(&item.id);
        Some((item, meta))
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
                let _ = self.metadata.remove(&item.id);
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

    /// Finds the topmost stack entry whose card definition ID or ability ID matches `name`
    /// (trimmed, ASCII case-insensitive) in LIFO top-down order (CR 405.2).
    #[must_use]
    pub fn find_stack_object_by_name(&self, name: &str) -> Option<&StackItem> {
        let needle = name.trim().to_ascii_lowercase();
        if needle.is_empty() {
            return None;
        }
        self.iter_top_down()
            .find(|item| stack_item_label(item).trim().to_ascii_lowercase() == needle)
    }

    /// Counts all spells and abilities currently on the stack controlled by `controller`.
    #[must_use]
    pub fn count_stack_objects_for_controller(&self, controller: PlayerId) -> usize {
        self.items
            .iter()
            .filter(|item| item.controller() == controller)
            .count()
    }

    /// Asserts that a stack entry matching `expected_name` (and optionally `expected_controller`)
    /// exists on the stack, emitting a deterministic mismatch diagnostic when absent.
    #[must_use]
    pub fn assert_stack_object_exists(
        &self,
        expected_name: &str,
        expected_controller: Option<PlayerId>,
    ) -> StackObjectAssertion {
        let needle = expected_name.trim().to_ascii_lowercase();
        let matched = if needle.is_empty() {
            None
        } else {
            self.iter_top_down().find(|item| {
                let name_ok = stack_item_label(item).trim().to_ascii_lowercase() == needle;
                let ctrl_ok = expected_controller.is_none_or(|c| item.controller() == c);
                name_ok && ctrl_ok
            })
        };

        let stack_len = self.items.len();
        if let Some(item) = matched {
            let detail = format!(
                "stack object '{expected_name}' matched id={} controller={} (stack_len={stack_len})",
                item.id,
                item.controller()
            );
            StackObjectAssertion {
                expected_name: expected_name.to_owned(),
                expected_controller,
                found: true,
                matched_item_id: Some(item.id),
                stack_len,
                detail,
            }
        } else {
            let present: Vec<String> = self
                .iter_top_down()
                .map(|item| format!("{}@{}", stack_item_label(item), item.controller()))
                .collect();
            let detail = format!(
                "stack object '{expected_name}' (controller={expected_controller:?}) not found; stack_top_down={present:?}"
            );
            StackObjectAssertion {
                expected_name: expected_name.to_owned(),
                expected_controller,
                found: false,
                matched_item_id: None,
                stack_len,
                detail,
            }
        }
    }
}

/// Deterministic report returned by [`Stack::assert_stack_object_exists`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackObjectAssertion {
    /// Expected card definition ID or ability ID.
    pub expected_name: String,
    /// Optional required controller seat.
    pub expected_controller: Option<PlayerId>,
    /// `true` iff a matching stack entry was found.
    pub found: bool,
    /// Object ID of the topmost matching stack entry when found.
    pub matched_item_id: Option<ObjectId>,
    /// Total entries currently on the stack.
    pub stack_len: usize,
    /// Human-readable diagnostic describing match or top-down stack contents.
    pub detail: String,
}

fn stack_item_label(item: &StackItem) -> String {
    match &item.kind {
        StackItemKind::Spell { card_def_id, .. } => card_def_id.0.clone(),
        StackItemKind::ActivatedAbility { ability_id, .. }
        | StackItemKind::TriggeredAbility { ability_id, .. } => ability_id.0.to_string(),
    }
}
