use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::bracket::{BracketEstimate, estimate_bracket};
use crate::collection::{
    Collection, OwnershipGapReport, ShoppingListFormat, check_ownership_gap, export_shopping_list,
};
use crate::digest::{fnv1a_deck_digest, fnv1a_vault_digest};
use crate::goldfish::{GoldfishStats, MulliganPolicy, simulate_mulligans};
use crate::types::{
    DeckCard, DeckDraft, DeckFilter, DeckSummary, ManagerError, VaultDeck, normalize_card_name,
};

/// Deterministic deck vault and card collection manager with JSON round-trip persistence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckCollectionManager {
    decks: BTreeMap<String, VaultDeck>,
    collection: Collection,
    next_deck_seq: u64,
    revision: u64,
}

impl Default for DeckCollectionManager {
    fn default() -> Self {
        Self::new()
    }
}

fn validate_cards(cards: &[DeckCard]) -> Result<(), ManagerError> {
    for card in cards {
        if card.quantity == 0 {
            return Err(ManagerError::InvalidCardQuantity {
                name: card.name.clone(),
            });
        }
    }
    Ok(())
}

fn sanitize_metadata(raw: &str) -> String {
    ef_core::spoiler_norm::strip_control_and_invisible(raw)
        .trim()
        .to_string()
}

fn validate_draft(draft: &DeckDraft) -> Result<(), ManagerError> {
    if sanitize_metadata(&draft.name).is_empty() {
        return Err(ManagerError::EmptyDeckName);
    }
    if sanitize_metadata(&draft.format).is_empty() {
        return Err(ManagerError::EmptyFormat);
    }
    validate_cards(&draft.commanders)?;
    validate_cards(&draft.mainboard)?;
    validate_cards(&draft.sideboard)?;
    Ok(())
}

fn normalize_tag(tag: &str) -> Result<String, ManagerError> {
    let trimmed = sanitize_metadata(tag).to_lowercase();
    if trimmed.is_empty() {
        return Err(ManagerError::EmptyTag);
    }
    Ok(trimmed)
}

impl DeckCollectionManager {
    /// Creates an empty vault manager starting at revision 0.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            decks: BTreeMap::new(),
            collection: Collection::new(),
            next_deck_seq: 1,
            revision: 0,
        }
    }

    fn bump_revision(&mut self) -> u64 {
        self.revision = self.revision.saturating_add(1);
        self.revision
    }

    /// Monotonic revision counter incremented on every mutating operation.
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    /// Total number of decks currently stored in the vault.
    #[must_use]
    pub fn deck_count(&self) -> usize {
        self.decks.len()
    }

    /// Read-only access to the underlying deterministic deck map.
    #[must_use]
    pub const fn decks_map(&self) -> &BTreeMap<String, VaultDeck> {
        &self.decks
    }

    /// Read-only access to the card collection ledger.
    #[must_use]
    pub const fn collection(&self) -> &Collection {
        &self.collection
    }

    /// Updates the owned quantity and optional unit price for a collection card.
    pub fn set_collection_card(
        &mut self,
        card_name: impl Into<String>,
        owned_qty: u32,
        unit_price_cents: Option<u32>,
    ) {
        self.collection
            .set_owned(card_name, owned_qty, unit_price_cents);
        let _ = self.bump_revision();
    }

    /// Adds copies of a card to the collection ledger.
    pub fn add_collection_copies(&mut self, card_name: impl Into<String>, delta: u32) {
        if delta == 0 {
            return;
        }
        self.collection.add_copies(card_name, delta);
        let _ = self.bump_revision();
    }

    /// Creates a new deck in the vault and returns its persisted record.
    pub fn create_deck(&mut self, draft: DeckDraft) -> Result<&VaultDeck, ManagerError> {
        validate_draft(&draft)?;
        let id = format!("deck-{:04}", self.next_deck_seq);
        self.next_deck_seq = self.next_deck_seq.saturating_add(1);
        let rev = self.bump_revision();
        let tags = draft
            .tags
            .into_iter()
            .filter_map(|t| normalize_tag(&t).ok())
            .collect();

        let deck = VaultDeck {
            id: id.clone(),
            name: sanitize_metadata(&draft.name),
            format: sanitize_metadata(&draft.format).to_lowercase(),
            description: draft.description,
            commanders: draft.commanders,
            mainboard: draft.mainboard,
            sideboard: draft.sideboard,
            tags,
            favorite: draft.favorite,
            revision: 1,
            updated_seq: rev,
        };
        let _ = self.decks.insert(id.clone(), deck);
        self.decks.get(&id).ok_or(ManagerError::DeckNotFound(id))
    }

    /// Looks up a deck by identifier.
    #[must_use]
    pub fn get_deck(&self, id: &str) -> Option<&VaultDeck> {
        self.decks.get(id)
    }

    /// Replaces editable fields on an existing deck and bumps revision counters.
    pub fn update_deck(&mut self, id: &str, draft: DeckDraft) -> Result<&VaultDeck, ManagerError> {
        validate_draft(&draft)?;
        if !self.decks.contains_key(id) {
            return Err(ManagerError::DeckNotFound(id.to_string()));
        }
        let rev = self.bump_revision();
        let tags = draft
            .tags
            .into_iter()
            .filter_map(|t| normalize_tag(&t).ok())
            .collect();
        let deck = self
            .decks
            .get_mut(id)
            .ok_or_else(|| ManagerError::DeckNotFound(id.to_string()))?;
        deck.name = sanitize_metadata(&draft.name);
        deck.format = sanitize_metadata(&draft.format).to_lowercase();
        deck.description = draft.description;
        deck.commanders = draft.commanders;
        deck.mainboard = draft.mainboard;
        deck.sideboard = draft.sideboard;
        deck.tags = tags;
        deck.favorite = draft.favorite;
        deck.revision = deck.revision.saturating_add(1);
        deck.updated_seq = rev;
        self.decks
            .get(id)
            .ok_or_else(|| ManagerError::DeckNotFound(id.to_string()))
    }

    /// Clones an existing deck into a new vault entry and returns the clone's ID.
    pub fn clone_deck(&mut self, id: &str, new_name: Option<&str>) -> Result<String, ManagerError> {
        let source = self
            .decks
            .get(id)
            .cloned()
            .ok_or_else(|| ManagerError::DeckNotFound(id.to_string()))?;
        let new_id = format!("deck-{:04}", self.next_deck_seq);
        self.next_deck_seq = self.next_deck_seq.saturating_add(1);
        let rev = self.bump_revision();

        let name = match new_name {
            Some(n) => {
                let clean = sanitize_metadata(n);
                if clean.is_empty() {
                    format!("{} (Copy)", source.name)
                } else {
                    clean
                }
            }
            _ => format!("{} (Copy)", source.name),
        };
        let cloned = VaultDeck {
            id: new_id.clone(),
            name,
            format: source.format,
            description: source.description,
            commanders: source.commanders,
            mainboard: source.mainboard,
            sideboard: source.sideboard,
            tags: source.tags,
            favorite: false,
            revision: 1,
            updated_seq: rev,
        };
        let _ = self.decks.insert(new_id.clone(), cloned);
        Ok(new_id)
    }

    /// Removes a deck from the vault and returns it.
    pub fn delete_deck(&mut self, id: &str) -> Result<VaultDeck, ManagerError> {
        let removed = self
            .decks
            .remove(id)
            .ok_or_else(|| ManagerError::DeckNotFound(id.to_string()))?;
        let _ = self.bump_revision();
        Ok(removed)
    }

    /// Adds a normalized tag to a deck.
    pub fn add_tag(&mut self, id: &str, tag: &str) -> Result<(), ManagerError> {
        let norm = normalize_tag(tag)?;
        if !self.decks.contains_key(id) {
            return Err(ManagerError::DeckNotFound(id.to_string()));
        }
        let rev = self.bump_revision();
        let deck = self
            .decks
            .get_mut(id)
            .ok_or_else(|| ManagerError::DeckNotFound(id.to_string()))?;
        if deck.tags.insert(norm) {
            deck.revision = deck.revision.saturating_add(1);
            deck.updated_seq = rev;
        }
        Ok(())
    }

    /// Removes a tag from a deck, returning `true` if it was present.
    pub fn remove_tag(&mut self, id: &str, tag: &str) -> Result<bool, ManagerError> {
        let norm = normalize_tag(tag)?;
        if !self.decks.contains_key(id) {
            return Err(ManagerError::DeckNotFound(id.to_string()));
        }
        let removed = self
            .decks
            .get_mut(id)
            .ok_or_else(|| ManagerError::DeckNotFound(id.to_string()))?
            .tags
            .remove(&norm);
        if removed {
            let rev = self.bump_revision();
            if let Some(deck) = self.decks.get_mut(id) {
                deck.revision = deck.revision.saturating_add(1);
                deck.updated_seq = rev;
            }
        }
        Ok(removed)
    }

    /// Pins or unpins a deck as a favorite.
    pub fn set_favorite(&mut self, id: &str, favorite: bool) -> Result<(), ManagerError> {
        if !self.decks.contains_key(id) {
            return Err(ManagerError::DeckNotFound(id.to_string()));
        }
        let changed = self.decks.get(id).is_some_and(|d| d.favorite != favorite);
        if changed {
            let rev = self.bump_revision();
            if let Some(deck) = self.decks.get_mut(id) {
                deck.favorite = favorite;
                deck.revision = deck.revision.saturating_add(1);
                deck.updated_seq = rev;
            }
        }
        Ok(())
    }

    /// Toggles favorite pinning on a deck and returns the new state.
    pub fn toggle_favorite(&mut self, id: &str) -> Result<bool, ManagerError> {
        let current = self
            .decks
            .get(id)
            .ok_or_else(|| ManagerError::DeckNotFound(id.to_string()))?
            .favorite;
        let next = !current;
        self.set_favorite(id, next)?;
        Ok(next)
    }

    /// Returns decks matching `filter` with favorites pinned first, then ordered by
    /// descending `updated_seq` and ascending `id` for determinism.
    #[must_use]
    pub fn filter_decks(&self, filter: &DeckFilter) -> Vec<&VaultDeck> {
        let query_norm = filter.query.as_deref().map(normalize_card_name);
        let tag_norm = filter.tag.as_deref().map(|t| t.trim().to_lowercase());
        let format_norm = filter.format.as_deref().map(|f| f.trim().to_lowercase());

        let mut results: Vec<&VaultDeck> = self
            .decks
            .values()
            .filter(|deck| {
                if filter.favorite_only && !deck.favorite {
                    return false;
                }
                if let Some(ref fmt) = format_norm
                    && deck.format != *fmt
                {
                    return false;
                }
                if let Some(ref tag) = tag_norm
                    && !deck.tags.contains(tag)
                {
                    return false;
                }
                if let Some(color) = filter.color
                    && !deck.color_identity().contains(&color)
                {
                    return false;
                }
                if let Some(ref q) = query_norm
                    && !q.is_empty()
                {
                    let name_hit = normalize_card_name(&deck.name).contains(q);
                    let desc_hit = normalize_card_name(&deck.description).contains(q);
                    let cmd_hit = deck
                        .commanders
                        .iter()
                        .any(|c| c.normalized_name().contains(q));
                    if !name_hit && !desc_hit && !cmd_hit {
                        return false;
                    }
                }
                if let Some(target_bracket) = filter.bracket
                    && estimate_bracket(deck).bracket.as_u8() != target_bracket
                {
                    return false;
                }
                true
            })
            .collect();

        results.sort_by(|a, b| {
            b.favorite
                .cmp(&a.favorite)
                .then_with(|| b.updated_seq.cmp(&a.updated_seq))
                .then_with(|| a.id.cmp(&b.id))
        });
        results
    }

    /// Returns lightweight summaries matching `filter`.
    #[must_use]
    pub fn list_summaries(&self, filter: &DeckFilter) -> Vec<DeckSummary> {
        self.filter_decks(filter)
            .into_iter()
            .map(|deck| DeckSummary {
                id: deck.id.clone(),
                name: deck.name.clone(),
                format: deck.format.clone(),
                playable_cards: deck.playable_card_count(),
                land_count: deck.land_count(),
                favorite: deck.favorite,
                tags: deck.tags.clone(),
                bracket: estimate_bracket(deck).bracket.as_u8(),
                revision: deck.revision,
                digest: fnv1a_deck_digest(deck),
            })
            .collect()
    }

    /// Estimates the Commander Power-Level Bracket for a stored deck.
    pub fn estimate_deck_bracket(&self, id: &str) -> Result<BracketEstimate, ManagerError> {
        let deck = self
            .decks
            .get(id)
            .ok_or_else(|| ManagerError::DeckNotFound(id.to_string()))?;
        Ok(estimate_bracket(deck))
    }

    /// Runs a deterministic London mulligan simulation on a stored deck.
    pub fn goldfish_deck(
        &self,
        id: &str,
        seed: u64,
        iterations: u32,
        policy: &MulliganPolicy,
    ) -> Result<GoldfishStats, ManagerError> {
        let deck = self
            .decks
            .get(id)
            .ok_or_else(|| ManagerError::DeckNotFound(id.to_string()))?;
        Ok(simulate_mulligans(deck, seed, iterations, policy))
    }

    /// Checks collection ownership gaps for a stored deck.
    pub fn check_deck_ownership(&self, id: &str) -> Result<OwnershipGapReport, ManagerError> {
        let deck = self
            .decks
            .get(id)
            .ok_or_else(|| ManagerError::DeckNotFound(id.to_string()))?;
        Ok(check_ownership_gap(deck, &self.collection))
    }

    /// Exports a missing-card shopping list for a stored deck.
    pub fn export_deck_shopping_list(
        &self,
        id: &str,
        format: ShoppingListFormat,
    ) -> Result<String, ManagerError> {
        let report = self.check_deck_ownership(id)?;
        Ok(export_shopping_list(&report, format))
    }

    /// Deterministic FNV-1a 64-bit digest covering the entire vault and collection.
    #[must_use]
    pub fn digest(&self) -> u64 {
        fnv1a_vault_digest(self)
    }

    /// Serializes the vault and collection to pretty-printed canonical JSON.
    pub fn to_json(&self) -> Result<String, ManagerError> {
        serde_json::to_string_pretty(self).map_err(|e| ManagerError::SerializeError(e.to_string()))
    }

    /// Restores a vault manager from JSON produced by [`Self::to_json`].
    pub fn from_json(json: &str) -> Result<Self, ManagerError> {
        let mut manager: Self = serde_json::from_str(json)
            .map_err(|e| ManagerError::DeserializeError(e.to_string()))?;
        for id in manager.decks.keys() {
            if let Some(seq) = id.strip_prefix("deck-").and_then(|s| s.parse::<u64>().ok()) {
                let next_needed = seq.saturating_add(1);
                if manager.next_deck_seq < next_needed {
                    manager.next_deck_seq = next_needed;
                }
            }
        }
        Ok(manager)
    }
}
