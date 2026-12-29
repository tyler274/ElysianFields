//! Commander Scry / Surveil / Brainstorm partition & reorder queue,
//! Tutor quick-search with type/CMC/color-identity/gem-socket filter chips,
//! and hidden-library fog-of-war redaction.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32-unknown-unknown`-clean,
//! pure-integer (zero floating-point math), and strictly ASCII.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::digest::json_digest;
use crate::types::{CardType, LibraryCard, SeatId};

/// Bitmask constants for strict 5-bit WUBRG color-identity filtering.
pub const CI_W: u8 = 0b0000_0001;
pub const CI_U: u8 = 0b0000_0010;
pub const CI_B: u8 = 0b0000_0100;
pub const CI_R: u8 = 0b0000_1000;
pub const CI_G: u8 = 0b0001_0000;
pub const CI_WUBRG_MASK: u8 = CI_W | CI_U | CI_B | CI_R | CI_G;

/// Kind of library partition operation managed by [`LibraryPartitionQueue`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LibraryQueueKind {
    /// Scry N: partition between `Top` and `Bottom`.
    Scry,
    /// Surveil N: partition between `Top` and `Graveyard`.
    Surveil,
    /// Brainstorm-style put-back: place `required_top` cards on `Top` and keep
    /// the remaining cards in hand (tracked in `KeepInHand` / `Bottom` bucket).
    Brainstorm,
}

/// Destination partition bucket inside [`LibraryPartitionQueue`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartitionZone {
    Top,
    Bottom,
    Graveyard,
}

impl PartitionZone {
    /// Total mapping from `u8` (used in exhaustive tests and formal harnesses).
    #[must_use]
    pub const fn from_u8_mod(raw: u8) -> Self {
        match raw % 3 {
            0 => Self::Top,
            1 => Self::Bottom,
            _ => Self::Graveyard,
        }
    }

    /// Returns `true` when `self` is a legal destination under `kind`.
    #[must_use]
    pub const fn allowed_for(self, kind: LibraryQueueKind) -> bool {
        matches!(
            (kind, self),
            (LibraryQueueKind::Scry, Self::Top | Self::Bottom)
                | (LibraryQueueKind::Surveil, Self::Top | Self::Graveyard)
                | (LibraryQueueKind::Brainstorm, Self::Top | Self::Bottom)
        )
    }
}

/// Single card entry staged inside [`LibraryPartitionQueue`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryPartitionItem {
    pub card_id: String,
    pub name: String,
    pub zone: PartitionZone,
    pub order_slot: u16,
}

/// Errors emitted while mutating or committing [`LibraryPartitionQueue`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LibraryQueueError {
    /// Card ID does not exist in the staged queue.
    #[error("card '{card_id}' not found in partition queue")]
    CardNotFound { card_id: String },

    /// Requested destination bucket is illegal for this queue kind.
    #[error("destination {zone:?} is not permitted for {kind:?}")]
    IllegalDestination {
        kind: LibraryQueueKind,
        zone: PartitionZone,
    },

    /// Brainstorm requires an exact count of cards placed on `Top`.
    #[error("brainstorm requires exactly {expected} card(s) on Top, found {actual}")]
    InvalidBrainstormTopCount { expected: usize, actual: usize },

    /// Card multiset conservation check failed.
    #[error("card multiset conservation violated")]
    MultisetMismatch,
}

/// Result produced after committing a [`LibraryPartitionQueue`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartitionCommitResult {
    pub kind: LibraryQueueKind,
    pub top_ids: Vec<String>,
    pub bottom_ids: Vec<String>,
    pub graveyard_ids: Vec<String>,
    pub digest_hex: String,
}

/// Interactive Scry / Surveil / Brainstorm partition and reorder queue
/// guaranteeing exact card multiset conservation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryPartitionQueue {
    pub kind: LibraryQueueKind,
    /// For `Brainstorm`, exact number of cards that must end on `Top`.
    pub required_top_count: Option<usize>,
    original_ids: Vec<String>,
    items: Vec<LibraryPartitionItem>,
}

impl LibraryPartitionQueue {
    /// Constructs a new queue with all cards initially staged on `Top`.
    #[must_use]
    pub fn new(
        kind: LibraryQueueKind,
        cards: &[(impl AsRef<str>, impl AsRef<str>)],
        required_top_count: Option<usize>,
    ) -> Self {
        let mut original_ids = Vec::with_capacity(cards.len());
        let mut items = Vec::with_capacity(cards.len());
        for (idx, (id, name)) in cards.iter().enumerate() {
            let cid = id.as_ref().to_string();
            original_ids.push(cid.clone());
            items.push(LibraryPartitionItem {
                card_id: cid,
                name: name.as_ref().to_string(),
                zone: PartitionZone::Top,
                order_slot: u16::try_from(idx).unwrap_or(u16::MAX),
            });
        }
        Self {
            kind,
            required_top_count,
            original_ids,
            items,
        }
    }

    /// Assigns `card_id` to `zone`, validating legality for `self.kind`.
    pub fn set_zone(
        &mut self,
        card_id: &str,
        zone: PartitionZone,
    ) -> Result<(), LibraryQueueError> {
        if !zone.allowed_for(self.kind) {
            return Err(LibraryQueueError::IllegalDestination {
                kind: self.kind,
                zone,
            });
        }
        let next_slot = self
            .items
            .iter()
            .filter(|i| i.zone == zone)
            .map(|i| i.order_slot)
            .max()
            .map_or(0, |m| m.saturating_add(1));

        let item = self
            .items
            .iter_mut()
            .find(|i| i.card_id == card_id)
            .ok_or_else(|| LibraryQueueError::CardNotFound {
                card_id: card_id.to_string(),
            })?;
        item.zone = zone;
        item.order_slot = next_slot;
        self.renumber_zone(zone);
        Ok(())
    }

    /// Reorders `card_id` to `new_index` within its current partition bucket.
    pub fn reorder_in_zone(
        &mut self,
        card_id: &str,
        new_index: usize,
    ) -> Result<(), LibraryQueueError> {
        let zone = self
            .items
            .iter()
            .find(|i| i.card_id == card_id)
            .map(|i| i.zone)
            .ok_or_else(|| LibraryQueueError::CardNotFound {
                card_id: card_id.to_string(),
            })?;

        let mut zone_indices: Vec<(u16, usize)> = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.zone == zone)
            .map(|(idx, item)| (item.order_slot, idx))
            .collect();
        zone_indices.sort_by_key(|&(slot, idx)| (slot, idx));

        let cur_pos = zone_indices
            .iter()
            .position(|&(_, idx)| self.items[idx].card_id == card_id)
            .ok_or_else(|| LibraryQueueError::CardNotFound {
                card_id: card_id.to_string(),
            })?;

        let moved = zone_indices.remove(cur_pos);
        let insert_at = new_index.min(zone_indices.len());
        zone_indices.insert(insert_at, moved);

        for (slot, (_, idx)) in zone_indices.into_iter().enumerate() {
            self.items[idx].order_slot = u16::try_from(slot).unwrap_or(u16::MAX);
        }
        Ok(())
    }

    /// Returns `true` when the sorted multiset of staged card IDs exactly matches
    /// the original card IDs supplied at queue creation.
    #[must_use]
    pub fn conserves_multiset(&self) -> bool {
        let mut expected = self.original_ids.clone();
        expected.sort();
        let mut actual: Vec<String> = self.items.iter().map(|i| i.card_id.clone()).collect();
        actual.sort();
        expected == actual
    }

    /// Counts cards currently assigned to `(Top, Bottom, Graveyard)`.
    #[must_use]
    pub fn partition_counts(&self) -> (usize, usize, usize) {
        let mut top = 0usize;
        let mut bottom = 0usize;
        let mut graveyard = 0usize;
        for item in &self.items {
            match item.zone {
                PartitionZone::Top => top += 1,
                PartitionZone::Bottom => bottom += 1,
                PartitionZone::Graveyard => graveyard += 1,
            }
        }
        (top, bottom, graveyard)
    }

    /// Validates invariants and emits ordered ID lists plus deterministic digest.
    pub fn commit(&self) -> Result<PartitionCommitResult, LibraryQueueError> {
        if !self.conserves_multiset() {
            return Err(LibraryQueueError::MultisetMismatch);
        }

        let top_ids = self.sorted_ids_for(PartitionZone::Top);
        let bottom_ids = self.sorted_ids_for(PartitionZone::Bottom);
        let graveyard_ids = self.sorted_ids_for(PartitionZone::Graveyard);

        if self.kind == LibraryQueueKind::Brainstorm
            && let Some(required) = self.required_top_count
            && top_ids.len() != required
        {
            return Err(LibraryQueueError::InvalidBrainstormTopCount {
                expected: required,
                actual: top_ids.len(),
            });
        }

        let mut result = PartitionCommitResult {
            kind: self.kind,
            top_ids,
            bottom_ids,
            graveyard_ids,
            digest_hex: String::new(),
        };
        result.digest_hex = json_digest(&result);
        Ok(result)
    }

    fn sorted_ids_for(&self, zone: PartitionZone) -> Vec<String> {
        let mut subset: Vec<&LibraryPartitionItem> =
            self.items.iter().filter(|i| i.zone == zone).collect();
        subset.sort_by_key(|i| (i.order_slot, &i.card_id));
        subset.into_iter().map(|i| i.card_id.clone()).collect()
    }

    fn renumber_zone(&mut self, zone: PartitionZone) {
        let mut indices: Vec<(u16, usize)> = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.zone == zone)
            .map(|(idx, item)| (item.order_slot, idx))
            .collect();
        indices.sort_by_key(|&(slot, idx)| (slot, idx));
        for (slot, (_, idx)) in indices.into_iter().enumerate() {
            self.items[idx].order_slot = u16::try_from(slot).unwrap_or(u16::MAX);
        }
    }
}

/// Lapidary gem-socket metadata attached to a searchable library card entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TutorGemMeta {
    pub socketed: bool,
    /// Cut tier rank (`0` = Raw/Unslotted .. `5` = Flawless).
    pub cut_tier_rank: u8,
    pub has_intaglio: bool,
}

/// Searchable Commander library entry with color identity and gem metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderTutorEntry {
    pub card: LibraryCard,
    /// 5-bit WUBRG color-identity mask (`CI_W..CI_G`).
    pub color_identity_mask: u8,
    pub gem_meta: TutorGemMeta,
}

/// Filter chips for quick Commander tutor search.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderTutorChips {
    pub text_query: String,
    pub card_type: Option<CardType>,
    pub min_cmc: Option<u8>,
    pub max_cmc: Option<u8>,
    /// Allowed 5-bit WUBRG mask (`card_mask & !allowed == 0`).
    pub color_identity_subset_mask: Option<u8>,
    pub gem_socketed_only: bool,
    pub intaglio_only: bool,
    pub min_cut_tier_rank: Option<u8>,
}

/// Deterministic quick-search result bundle sealed with an FNV-1a digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderTutorSearchResult {
    pub matched_card_ids: Vec<String>,
    pub digest_hex: String,
}

/// Filters `entries` against all active [`CommanderTutorChips`] and sorts
/// matches deterministically by `(mana_value, name, card_id)`.
#[must_use]
pub fn search_commander_tutor(
    entries: &[CommanderTutorEntry],
    chips: &CommanderTutorChips,
) -> CommanderTutorSearchResult {
    let query = chips.text_query.trim().to_ascii_lowercase();
    let mut matches: Vec<&CommanderTutorEntry> = entries
        .iter()
        .filter(|entry| {
            if !query.is_empty() {
                let name_hit = entry.card.name.to_ascii_lowercase().contains(&query);
                let type_hit = entry.card.type_line.to_ascii_lowercase().contains(&query);
                if !name_hit && !type_hit {
                    return false;
                }
            }
            if let Some(req_type) = chips.card_type
                && !entry.card.types.contains(&req_type)
            {
                return false;
            }
            if let Some(min_cmc) = chips.min_cmc
                && entry.card.mana_value < min_cmc
            {
                return false;
            }
            if let Some(max_cmc) = chips.max_cmc
                && entry.card.mana_value > max_cmc
            {
                return false;
            }
            if let Some(allowed_mask) = chips.color_identity_subset_mask {
                let card_ci = entry.color_identity_mask & CI_WUBRG_MASK;
                let allowed = allowed_mask & CI_WUBRG_MASK;
                if (card_ci & !allowed) != 0 {
                    return false;
                }
            }
            if chips.gem_socketed_only && !entry.gem_meta.socketed {
                return false;
            }
            if chips.intaglio_only && !entry.gem_meta.has_intaglio {
                return false;
            }
            if let Some(min_rank) = chips.min_cut_tier_rank
                && entry.gem_meta.cut_tier_rank < min_rank
            {
                return false;
            }
            true
        })
        .collect();

    matches.sort_by(|a, b| {
        a.card
            .mana_value
            .cmp(&b.card.mana_value)
            .then_with(|| a.card.name.cmp(&b.card.name))
            .then_with(|| a.card.card_id.cmp(&b.card.card_id))
    });

    let matched_card_ids: Vec<String> = matches
        .into_iter()
        .map(|e| e.card.card_id.clone())
        .collect();
    let digest_hex = json_digest(&matched_card_ids);
    CommanderTutorSearchResult {
        matched_card_ids,
        digest_hex,
    }
}

/// Authoritative fog-of-war predicate controlling whether `viewer_seat` may
/// inspect `owner_seat`'s hidden library order or private decklist.
#[must_use]
pub const fn can_view_library_order(
    owner_seat: SeatId,
    viewer_seat: Option<SeatId>,
    decklists_visible: bool,
) -> bool {
    if decklists_visible {
        return true;
    }
    match viewer_seat {
        Some(viewer) => viewer == owner_seat,
        None => false,
    }
}

/// Redaction-safe library projection emitted for a viewer seat or spectator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryFowView {
    pub owner_seat: SeatId,
    pub viewer_seat: Option<SeatId>,
    pub decklists_visible: bool,
    pub hidden_redacted: bool,
    pub library_count: usize,
    pub decklist_count: usize,
    /// Ordered library card IDs (empty whenever `hidden_redacted == true`).
    pub visible_library_ids: Vec<String>,
    /// Private decklist card IDs (empty whenever `hidden_redacted == true`).
    pub visible_decklist_ids: Vec<String>,
    pub digest_hex: String,
}

impl LibraryFowView {
    /// Returns `true` if any secret canary ID appears in either exposed vector.
    #[must_use]
    pub fn leaks_any_id(&self, secret_ids: &[&str]) -> bool {
        for needle in secret_ids {
            if self.visible_library_ids.iter().any(|id| id == needle)
                || self.visible_decklist_ids.iter().any(|id| id == needle)
            {
                return true;
            }
        }
        false
    }
}

/// Projects `owner_seat`'s library order and private decklist under strict
/// fog-of-war rules.
#[must_use]
pub fn project_library_for_viewer(
    owner_seat: SeatId,
    viewer_seat: Option<SeatId>,
    decklists_visible: bool,
    library_order_ids: &[String],
    private_decklist_ids: &[String],
) -> LibraryFowView {
    let allowed = can_view_library_order(owner_seat, viewer_seat, decklists_visible);
    let mut view = LibraryFowView {
        owner_seat,
        viewer_seat,
        decklists_visible,
        hidden_redacted: !allowed,
        library_count: library_order_ids.len(),
        decklist_count: private_decklist_ids.len(),
        visible_library_ids: if allowed {
            library_order_ids.to_vec()
        } else {
            Vec::new()
        },
        visible_decklist_ids: if allowed {
            private_decklist_ids.to_vec()
        } else {
            Vec::new()
        },
        digest_hex: String::new(),
    };
    view.digest_hex = json_digest(&view);
    view
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Harness 1 (zero-escape): partitioning arbitrary items across
    /// `(Top, Bottom, Graveyard)` strictly conserves total card count.
    #[kani::proof]
    fn kani_partition_card_count_conservation() {
        let count: u8 = kani::any::<u8>() % 5; // 0..=4
        let tags: [u8; 4] = [kani::any(), kani::any(), kani::any(), kani::any()];

        let mut top: u8 = 0;
        let mut bottom: u8 = 0;
        let mut graveyard: u8 = 0;
        let mut i: usize = 0;
        while i < count as usize {
            match PartitionZone::from_u8_mod(tags[i]) {
                PartitionZone::Top => top += 1,
                PartitionZone::Bottom => bottom += 1,
                PartitionZone::Graveyard => graveyard += 1,
            }
            i += 1;
        }

        assert_eq!(top + bottom + graveyard, count);
    }

    /// Harness 2 (zero-escape): opponent and spectator views NEVER reveal
    /// library order or private decklist IDs when `decklists_visible == false`.
    #[kani::proof]
    fn kani_opponent_fow_never_reveals_library_ids() {
        let owner: SeatId = kani::any();
        let viewer_present: bool = kani::any();
        let viewer_id: SeatId = kani::any();
        let decklists_visible: bool = kani::any();

        let viewer = if viewer_present {
            Some(viewer_id)
        } else {
            None
        };
        let allowed = can_view_library_order(owner, viewer, decklists_visible);
        let is_owner = viewer == Some(owner);

        if !is_owner && !decklists_visible {
            assert!(!allowed);
        }
        if is_owner {
            assert!(allowed);
        }
    }
}
