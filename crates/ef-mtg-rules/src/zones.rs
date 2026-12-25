//! Core game zones and ordered zone containers (CR 400).
//!
//! Ante is intentionally excluded from [`ZoneKind`].

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::ids::{ObjectId, PlayerId, ZoneId};

/// Standard game zone classification (CR 400.1, excluding Ante).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZoneKind {
    /// Player's library (top of library is the last element).
    Library,
    /// Player's hand.
    Hand,
    /// Shared battlefield zone.
    Battlefield,
    /// Player's graveyard.
    Graveyard,
    /// Shared LIFO stack zone.
    Stack,
    /// Shared exile zone.
    Exile,
    /// Shared command zone (CR 903.3, CR 408).
    Command,
}

impl fmt::Display for ZoneKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            Self::Library => "library",
            Self::Hand => "hand",
            Self::Battlefield => "battlefield",
            Self::Graveyard => "graveyard",
            Self::Stack => "stack",
            Self::Exile => "exile",
            Self::Command => "command",
        };
        f.write_str(label)
    }
}

/// Ordered container of [`ObjectId`]s belonging to a specific zone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneContents {
    id: ZoneId,
    kind: ZoneKind,
    owner: Option<PlayerId>,
    objects: Vec<ObjectId>,
}

impl ZoneContents {
    /// Creates an empty zone container.
    #[must_use]
    pub fn new(id: ZoneId, kind: ZoneKind, owner: Option<PlayerId>) -> Self {
        Self {
            id,
            kind,
            owner,
            objects: Vec::new(),
        }
    }

    /// Unique identifier for this zone instance.
    #[must_use]
    pub const fn id(&self) -> ZoneId {
        self.id
    }

    /// Classification of this zone.
    #[must_use]
    pub const fn kind(&self) -> ZoneKind {
        self.kind
    }

    /// Owning player for per-player zones (`None` for shared zones).
    #[must_use]
    pub const fn owner(&self) -> Option<PlayerId> {
        self.owner
    }

    /// Ordered slice of objects currently in this zone.
    #[must_use]
    pub fn objects(&self) -> &[ObjectId] {
        &self.objects
    }

    /// Number of objects in this zone.
    #[must_use]
    pub fn len(&self) -> usize {
        self.objects.len()
    }

    /// Returns `true` when the zone contains no objects.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }

    /// Returns `true` if `object_id` is currently in this zone.
    #[must_use]
    pub fn contains(&self, object_id: ObjectId) -> bool {
        self.objects.contains(&object_id)
    }

    /// Places `object_id` at the top (end) of the zone.
    pub fn push_top(&mut self, object_id: ObjectId) {
        self.objects.push(object_id);
    }

    /// Removes and returns the top (last) object in the zone.
    pub fn pop_top(&mut self) -> Option<ObjectId> {
        self.objects.pop()
    }

    /// Places `object_id` at the bottom (index 0) of the zone.
    pub fn push_bottom(&mut self, object_id: ObjectId) {
        self.objects.insert(0, object_id);
    }

    /// Removes the first occurrence of `object_id`, preserving relative order.
    pub fn remove(&mut self, object_id: ObjectId) -> Option<ObjectId> {
        let pos = self.objects.iter().position(|&id| id == object_id)?;
        Some(self.objects.remove(pos))
    }

    /// Iterates objects from top (last) to bottom (first).
    pub fn iter_top_down(&self) -> impl Iterator<Item = ObjectId> + '_ {
        self.objects.iter().rev().copied()
    }
}
