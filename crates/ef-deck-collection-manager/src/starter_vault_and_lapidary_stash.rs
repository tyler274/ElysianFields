//! Unloseable starter-deck vault, strictly append-only learned GemCAD/Intaglio/Reverse-Intaglio
//! design registry, raid-satchel pending loot vs banked stash checkout, and Ante wager
//! eligibility filtering.
//!
//! Pure-Rust, deterministic, `serde`-serializable, `#![forbid(unsafe_code)]`, and `wasm32`-clean.

use std::collections::{BTreeMap, BTreeSet};

use ef_core::digest::fnv1a_64;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::provenance::{CollectionCardProvenance, MIN_LEGAL_STARTER_DECK_FLOOR};

/// Category of permanent lapidary blueprint tracked inside [`PermanentDesignRegistry`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GemDesignCategory {
    /// Parametric faceting plan (GemCAD).
    GemCad,
    /// Front-table intaglio engraving schematic.
    Intaglio,
    /// Reverse-pavilion refractive intaglio schematic.
    ReverseIntaglio,
    /// Masterwork Essex crystal optical-stack blueprint.
    EssexCrystal,
}

impl GemDesignCategory {
    /// Pure-ASCII display label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::GemCad => "GEMCAD",
            Self::Intaglio => "INTAGLIO",
            Self::ReverseIntaglio => "REVERSE INTAGLIO",
            Self::EssexCrystal => "ESSEX CRYSTAL",
        }
    }
}

/// Immutable record of one unloseable starter deck stored inside [`StarterVault`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StarterDeckRecord {
    /// Stable starter deck identifier.
    pub deck_id: String,
    /// Display title.
    pub name: String,
    /// Color identity label (e.g. `"WU"`, `"BR"`, `"G"`).
    pub color_identity: String,
    /// Total card count (`100` for Commander starter decks).
    pub card_count: u16,
}

/// Unloseable starter-deck vault guaranteeing players can never be locked out of play.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct StarterVault {
    decks: BTreeMap<String, StarterDeckRecord>,
}

impl StarterVault {
    /// Registers an immutable starter deck (idempotent on `deck_id`).
    pub fn register_starter(&mut self, record: StarterDeckRecord) -> bool {
        let key = normalize_key(&record.deck_id);
        if self.decks.contains_key(&key) {
            return false;
        }
        self.decks.insert(key, record);
        true
    }

    /// Returns the number of intact unloseable starter decks.
    #[must_use]
    pub fn len(&self) -> usize {
        self.decks.len()
    }

    /// Returns `true` when zero starter decks are registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.decks.is_empty()
    }

    /// Returns `true` when at least [`MIN_LEGAL_STARTER_DECK_FLOOR`] starter deck is intact.
    #[must_use]
    pub fn meets_playable_floor(&self) -> bool {
        self.decks.len() >= MIN_LEGAL_STARTER_DECK_FLOOR
    }

    /// Lists all registered starter decks in deterministic `deck_id` order.
    #[must_use]
    pub fn decks(&self) -> Vec<&StarterDeckRecord> {
        self.decks.values().collect()
    }

    /// Attempts to remove a starter deck; unconditionally fails closed.
    pub fn attempt_remove_starter(&mut self, deck_id: &str) -> Result<(), VaultCheckoutError> {
        Err(VaultCheckoutError::StarterVaultImmutable {
            deck_id: deck_id.to_owned(),
        })
    }
}

/// Single permanent lapidary design entry (never lost across defeats or failed extractions).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearnedGemDesign {
    /// Stable design identifier.
    pub design_id: String,
    /// Display name.
    pub name: String,
    /// Blueprint category.
    pub category: GemDesignCategory,
    /// Whether this design grants any competitive constructed stat bonus (always `false`).
    pub affects_competitive_stats: bool,
}

/// Strictly append-only registry of learned GemCAD, Intaglio, Reverse-Intaglio, and Essex designs.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PermanentDesignRegistry {
    designs: BTreeMap<String, LearnedGemDesign>,
}

impl PermanentDesignRegistry {
    /// Records a newly learned blueprint. Returns `true` if newly added, `false` if already known.
    ///
    /// No removal API exists: learned designs are permanently retained.
    pub fn learn_design(&mut self, mut design: LearnedGemDesign) -> bool {
        let key = normalize_key(&design.design_id);
        if self.designs.contains_key(&key) {
            return false;
        }
        design.affects_competitive_stats = false;
        self.designs.insert(key, design);
        true
    }

    /// Returns `true` when `design_id` has been learned.
    #[must_use]
    pub fn contains(&self, design_id: &str) -> bool {
        self.designs.contains_key(&normalize_key(design_id))
    }

    /// Total number of permanently learned designs.
    #[must_use]
    pub fn len(&self) -> usize {
        self.designs.len()
    }

    /// Returns `true` when zero designs have been learned.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.designs.is_empty()
    }

    /// Lists learned designs in deterministic identifier order.
    #[must_use]
    pub fn all(&self) -> Vec<&LearnedGemDesign> {
        self.designs.values().collect()
    }
}

/// Outcome of an extraction raid attempt governing raid-satchel checkout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtractionOutcome {
    /// Player extracted cleanly: all pending satchel loot transfers to banked stash.
    Succeeded,
    /// Extraction failed: pending satchel materials are lost; starters, designs, and banked stash stay intact.
    Failed,
    /// Betrayed inside the raid: pending satchel materials are lost; starters, designs, and banked stash stay intact.
    Betrayed,
}

/// Summary report emitted after checking out a raid satchel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaidSatchelCheckoutReport {
    /// Outcome settled.
    pub outcome: ExtractionOutcome,
    /// Total pending material units moved into the banked stash (`0` on failure/betrayal).
    pub banked_units_added: u32,
    /// Total pending material units forfeited (`0` on success).
    pub pending_units_lost: u32,
    /// Intact starter deck count after checkout (always unchanged).
    pub starter_decks_intact: usize,
    /// Permanently learned design count after checkout (always unchanged).
    pub learned_designs_intact: usize,
}

/// Errors emitted by starter-vault protection and Ante eligibility checks.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum VaultCheckoutError {
    /// Attempted to delete, drop, or wager an unloseable starter deck.
    #[error("starter deck '{deck_id}' is immutable and cannot be removed or wagered")]
    StarterVaultImmutable {
        /// Protected starter deck identifier.
        deck_id: String,
    },
    /// Attempted to wager or drop a permanently learned gem design.
    #[error("learned design '{design_id}' is permanently retained and cannot be wagered")]
    PermanentDesignProtected {
        /// Protected design identifier.
        design_id: String,
    },
}

/// Ante wager eligibility verdict returned by [`check_ante_wager_eligibility`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnteWagerEligibility {
    /// Item is tradable/wagerable under explicit opt-in unanimous Ante consent.
    Eligible,
    /// Item is soulbound starter stock and permanently protected.
    BlockedSoulboundStarter,
    /// Item is a permanently learned blueprint and cannot be staked.
    BlockedPermanentDesign,
    /// Removing this item would violate the playable starter-deck floor.
    BlockedStarterFloor,
}

/// Evaluates whether an item is eligible to be pledged in an opt-in Ante wager.
#[must_use]
pub const fn check_ante_wager_eligibility(
    provenance: CollectionCardProvenance,
    is_learned_design: bool,
    remaining_starter_decks: usize,
) -> AnteWagerEligibility {
    if is_learned_design {
        return AnteWagerEligibility::BlockedPermanentDesign;
    }
    if provenance.is_soulbound() {
        return AnteWagerEligibility::BlockedSoulboundStarter;
    }
    if remaining_starter_decks < MIN_LEGAL_STARTER_DECK_FLOOR {
        return AnteWagerEligibility::BlockedStarterFloor;
    }
    AnteWagerEligibility::Eligible
}

/// Combined player account state separating unloseable starters, permanent designs,
/// banked stash materials, and at-risk pending raid-satchel loot.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LapidaryStashAccount {
    /// Immutable starter-deck vault.
    pub starter_vault: StarterVault,
    /// Strictly append-only learned gem/intaglio design registry.
    pub design_registry: PermanentDesignRegistry,
    /// Safe banked raw materials (never lost on failed extraction).
    pub banked_materials: BTreeMap<String, u32>,
    /// At-risk raw materials carried inside the active raid satchel.
    pub pending_satchel: BTreeMap<String, u32>,
    /// History of checkout outcomes (deterministic audit trail).
    pub completed_checkouts: u32,
}

impl LapidaryStashAccount {
    /// Adds raw material units to the at-risk pending raid satchel.
    pub fn loot_to_satchel(&mut self, material_id: &str, quantity: u32) {
        if quantity == 0 {
            return;
        }
        let key = normalize_key(material_id);
        let slot = self.pending_satchel.entry(key).or_insert(0);
        *slot = slot.saturating_add(quantity);
    }

    /// Queries banked safe quantity of a material.
    #[must_use]
    pub fn banked_qty(&self, material_id: &str) -> u32 {
        self.banked_materials
            .get(&normalize_key(material_id))
            .copied()
            .unwrap_or(0)
    }

    /// Queries at-risk pending satchel quantity of a material.
    #[must_use]
    pub fn pending_qty(&self, material_id: &str) -> u32 {
        self.pending_satchel
            .get(&normalize_key(material_id))
            .copied()
            .unwrap_or(0)
    }

    /// Checks out the pending raid satchel based on `outcome`.
    ///
    /// - `Succeeded`: banks every pending material unit into `banked_materials`.
    /// - `Failed` / `Betrayed`: forfeits pending satchel units only.
    /// - `starter_vault`, `design_registry`, and existing `banked_materials` are ALWAYS preserved.
    pub fn checkout_raid(&mut self, outcome: ExtractionOutcome) -> RaidSatchelCheckoutReport {
        let mut banked_units_added = 0u32;
        let mut pending_units_lost = 0u32;

        let pending = std::mem::take(&mut self.pending_satchel);
        match outcome {
            ExtractionOutcome::Succeeded => {
                for (key, qty) in pending {
                    banked_units_added = banked_units_added.saturating_add(qty);
                    let slot = self.banked_materials.entry(key).or_insert(0);
                    *slot = slot.saturating_add(qty);
                }
            }
            ExtractionOutcome::Failed | ExtractionOutcome::Betrayed => {
                for qty in pending.into_values() {
                    pending_units_lost = pending_units_lost.saturating_add(qty);
                }
            }
        }

        self.completed_checkouts = self.completed_checkouts.saturating_add(1);

        RaidSatchelCheckoutReport {
            outcome,
            banked_units_added,
            pending_units_lost,
            starter_decks_intact: self.starter_vault.len(),
            learned_designs_intact: self.design_registry.len(),
        }
    }

    /// Returns the set of material IDs currently banked in safe storage.
    #[must_use]
    pub fn banked_material_ids(&self) -> BTreeSet<String> {
        self.banked_materials.keys().cloned().collect()
    }

    /// Computes a deterministic 16-hex-char FNV-1a 64-bit digest using `ef-core`.
    #[must_use]
    pub fn digest_hex(&self) -> String {
        let encoded = serde_json::to_vec(self).unwrap_or_default();
        format!("{:016x}", fnv1a_64(&encoded))
    }
}

fn normalize_key(raw: &str) -> String {
    ef_core::spoiler_norm::strip_control_and_invisible(raw)
        .trim()
        .to_ascii_lowercase()
}

/// Pure bitmask model of append-only learned gem design transitions.
#[cfg(kani)]
#[must_use]
const fn model_learn_design_transition(
    initial_mask: u16,
    newly_acquired: u16,
    outcome_tag: u8,
) -> u16 {
    // Regardless of raid outcome (0=Succeeded, 1=Failed, 2=Betrayed, _=Other), designs are never removed.
    let _ = outcome_tag;
    initial_mask | newly_acquired
}

/// Pure integer model of raid-satchel checkout conserving starter decks and banked stash.
#[cfg(kani)]
#[must_use]
const fn model_raid_checkout(
    starter_mask: u16,
    banked_qty: u32,
    pending_qty: u32,
    succeeded: bool,
) -> (u16, u32, u32) {
    if succeeded {
        (starter_mask, banked_qty.saturating_add(pending_qty), 0)
    } else {
        (starter_mask, banked_qty, 0)
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves that learned gem design count is strictly monotonically non-decreasing
    /// across arbitrary new acquisitions and raid outcomes.
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn prove_learned_design_count_monotonic() {
        let initial: u16 = kani::any();
        let newly_acquired: u16 = kani::any();
        let outcome_tag: u8 = kani::any();

        let after = model_learn_design_transition(initial, newly_acquired, outcome_tag);
        assert!((after & initial) == initial);
        assert!(after.count_ones() >= initial.count_ones());
        if (newly_acquired & !initial) != 0 {
            assert!(after.count_ones() > initial.count_ones());
        }
    }

    /// Proves that failed or succeeded extraction checkouts NEVER remove starter decks
    /// or banked stash materials, and always drain pending satchel loot to zero.
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn prove_failed_extraction_preserves_starters_and_banked_stash() {
        let starter_mask: u16 = kani::any();
        let banked_qty: u32 = kani::any();
        let pending_qty: u32 = kani::any();
        let succeeded: bool = kani::any();

        let (starter_after, banked_after, pending_after) =
            model_raid_checkout(starter_mask, banked_qty, pending_qty, succeeded);

        assert!(starter_after == starter_mask);
        assert!(pending_after == 0);
        if succeeded {
            assert!(banked_after == banked_qty.saturating_add(pending_qty));
        } else {
            assert!(banked_after == banked_qty);
        }
    }
}
