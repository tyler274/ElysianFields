//! Player vault uniting the permanent [`LapidaryGrimoire`], risk-bearing
//! [`ExtractionSatchel`], owned/forged cards, and guaranteed unlosable
//! starter deck floor (`legal_starter_deck_count() >= 1`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ante::AnteError;
use crate::ascendancy::{ForgedVariantCard, OpticalMetricsBps};
use crate::model::{
    CardProvenance, ExtractionSatchel, LapidaryGrimoire, LearnedDesignId, LearnedDesignRecord,
    MasterIntaglioSchematicRecord, OwnedCard, RaidLossReason, SatchelError, TransferAction,
    WipeOutcome,
};

/// Record of an unlosable starter deck anchored to soulbound card instances.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StarterDeckRecord {
    pub deck_id: u64,
    pub name: String,
    pub card_instance_ids: Vec<u64>,
}

/// Errors emitted by [`PlayerVault`] card registration.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum VaultError {
    #[error("card instance {card_instance_id} already exists in vault")]
    DuplicateCardInstance { card_instance_id: u64 },
}

/// Errors emitted when forging a card variant at the Lapidary Bench.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ForgeError {
    #[error("lapidary design {design_id:?} has not been learned yet")]
    DesignNotLearned { design_id: LearnedDesignId },
    #[error("forged card instance {card_instance_id} already exists in vault")]
    DuplicateCardInstance { card_instance_id: u64 },
    #[error("secured mineral required for forging: {0}")]
    MineralUnavailable(#[from] SatchelError),
}

/// Free function executing the Lapidary Bench forge step against a grimoire
/// and extraction satchel without mutating or deleting the learned design.
pub fn forge_card_at_bench(
    grimoire: &LapidaryGrimoire,
    satchel: &mut ExtractionSatchel,
    base_card_id: impl Into<String>,
    forged_instance_id: u64,
    design_id: LearnedDesignId,
    secured_lot_id: u64,
    optics: OpticalMetricsBps,
) -> Result<ForgedVariantCard, ForgeError> {
    if !grimoire.contains(design_id) {
        return Err(ForgeError::DesignNotLearned { design_id });
    }
    let lot = satchel.consume_secured(secured_lot_id)?;
    Ok(ForgedVariantCard::new(
        forged_instance_id,
        base_card_id,
        design_id,
        lot.species,
        lot.grade.material_tier(),
        lot.carat_centi,
        optics,
    ))
}

/// Authoritative per-player vault enforcing permanence of learned designs,
/// extraction risk separation, and the unlosable starter deck floor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerVault {
    pub owner_id: String,
    grimoire: LapidaryGrimoire,
    pub satchel: ExtractionSatchel,
    starter_decks: Vec<StarterDeckRecord>,
    owned_cards: BTreeMap<u64, OwnedCard>,
    forged_cards: BTreeMap<u64, ForgedVariantCard>,
}

impl PlayerVault {
    /// Initializes a player vault with at least one unlosable starter deck.
    ///
    /// Every provided starter card is stamped with
    /// `CardProvenance::SoulboundStarter`. If `starter_cards` is empty, a
    /// canonical anchor starter card is provisioned automatically so the vault
    /// can never begin below the floor.
    #[must_use]
    pub fn new_with_starter_deck(
        owner_id: impl Into<String>,
        starter_deck_id: u64,
        starter_deck_name: impl Into<String>,
        starter_cards: Vec<(u64, String)>,
    ) -> Self {
        let mut owned_cards = BTreeMap::new();
        let mut card_ids = Vec::new();

        let source_cards = if starter_cards.is_empty() {
            vec![(
                starter_deck_id.saturating_mul(1_000).saturating_add(1),
                format!("starter:{starter_deck_id}:anchor"),
            )]
        } else {
            starter_cards
        };

        for (instance_id, base_card_id) in source_cards {
            if owned_cards.contains_key(&instance_id) {
                continue;
            }
            let card = OwnedCard::soulbound_starter(instance_id, base_card_id, starter_deck_id);
            let _ = owned_cards.insert(instance_id, card);
            card_ids.push(instance_id);
        }

        let deck = StarterDeckRecord {
            deck_id: starter_deck_id,
            name: starter_deck_name.into(),
            card_instance_ids: card_ids,
        };

        Self {
            owner_id: owner_id.into(),
            grimoire: LapidaryGrimoire::new(),
            satchel: ExtractionSatchel::with_default_pocket(),
            starter_decks: vec![deck],
            owned_cards,
            forged_cards: BTreeMap::new(),
        }
    }

    /// Read-only view of the permanent monotonic lapidary grimoire.
    #[must_use]
    pub const fn grimoire(&self) -> &LapidaryGrimoire {
        &self.grimoire
    }

    /// Permanently learns a lapidary design (idempotent; never removes).
    pub fn learn_design(&mut self, record: LearnedDesignRecord) -> bool {
        self.grimoire.learn(record)
    }

    /// Permanently learns a Master Intaglio Schematic (idempotent; never removes).
    pub fn learn_intaglio_schematic(&mut self, record: MasterIntaglioSchematicRecord) -> bool {
        self.grimoire.learn_intaglio_schematic(record)
    }

    /// Read-only view of all registered starter deck floor records.
    #[must_use]
    pub fn starter_decks(&self) -> &[StarterDeckRecord] {
        &self.starter_decks
    }

    /// Read-only view of all owned card instances.
    #[must_use]
    pub const fn owned_cards(&self) -> &BTreeMap<u64, OwnedCard> {
        &self.owned_cards
    }

    /// Read-only view of all forged variant cards held in this vault.
    #[must_use]
    pub const fn forged_cards(&self) -> &BTreeMap<u64, ForgedVariantCard> {
        &self.forged_cards
    }

    /// Adds a card instance to the vault, rejecting duplicate IDs.
    pub fn add_card(&mut self, card: OwnedCard) -> Result<(), VaultError> {
        if self.owned_cards.contains_key(&card.instance_id) {
            return Err(VaultError::DuplicateCardInstance {
                card_instance_id: card.instance_id,
            });
        }
        let _ = self.owned_cards.insert(card.instance_id, card);
        Ok(())
    }

    /// Counts how many complete starter decks remain legally playable with all
    /// constituent cards present and stamped `SoulboundStarter`.
    #[must_use]
    pub fn legal_starter_deck_count(&self) -> usize {
        self.starter_decks
            .iter()
            .filter(|deck| {
                !deck.card_instance_ids.is_empty()
                    && deck.card_instance_ids.iter().all(|id| {
                        self.owned_cards
                            .get(id)
                            .is_some_and(OwnedCard::is_soulbound)
                    })
            })
            .count()
    }

    /// Returns `true` when the vault satisfies all structural permanence and
    /// starter-deck floor invariants.
    #[must_use]
    pub fn validate_invariants(&self) -> bool {
        self.legal_starter_deck_count() >= 1
    }

    /// Counts how many soulbound starter card instances are safely held.
    #[must_use]
    pub fn soulbound_card_count(&self) -> usize {
        self.owned_cards
            .values()
            .filter(|card| card.is_soulbound())
            .count()
    }

    /// Forges a new gem-forged variant card at the Lapidary Bench from a
    /// permanently learned design and a safely extracted rough mineral lot.
    ///
    /// The learned design remains permanently in `self.grimoire` for unlimited
    /// future reuse.
    pub fn forge_from_secured_mineral(
        &mut self,
        base_card_id: impl Into<String>,
        forged_instance_id: u64,
        design_id: LearnedDesignId,
        secured_lot_id: u64,
        optics: OpticalMetricsBps,
    ) -> Result<ForgedVariantCard, ForgeError> {
        if self.owned_cards.contains_key(&forged_instance_id) {
            return Err(ForgeError::DuplicateCardInstance {
                card_instance_id: forged_instance_id,
            });
        }
        let forged = forge_card_at_bench(
            &self.grimoire,
            &mut self.satchel,
            base_card_id,
            forged_instance_id,
            design_id,
            secured_lot_id,
            optics,
        )?;
        let owned = OwnedCard::new(
            forged.instance_id,
            forged.base_card_id.clone(),
            CardProvenance::ForgedVariant,
            None,
            Some(forged.score.grade),
        );
        let _ = self.owned_cards.insert(owned.instance_id, owned);
        let _ = self.forged_cards.insert(forged.instance_id, forged.clone());
        Ok(forged)
    }

    /// Checks whether `card_instance_id` can legally leave this vault for an
    /// ante wager or trade without violating soulbound immunity or the starter
    /// deck floor.
    pub fn can_transfer_card(
        &self,
        card_instance_id: u64,
        action: TransferAction,
    ) -> Result<(), AnteError> {
        let Some(card) = self.owned_cards.get(&card_instance_id) else {
            return Err(AnteError::EmptyProposalStake);
        };
        if !card.provenance.allows_action(action) {
            return Err(AnteError::SoulboundCardRejected {
                seat: 0,
                card_instance_id,
            });
        }
        if self.legal_starter_deck_count() < 1 {
            return Err(AnteError::CollectionFloorViolation { seat: 0 });
        }
        Ok(())
    }

    /// Removes and returns a transferable (non-soulbound) card instance,
    /// rejecting soulbound starter stock or floor violations.
    pub fn remove_transferable_card(
        &mut self,
        card_instance_id: u64,
        action: TransferAction,
    ) -> Result<OwnedCard, AnteError> {
        self.can_transfer_card(card_instance_id, action)?;
        let _ = self.forged_cards.remove(&card_instance_id);
        self.owned_cards
            .remove(&card_instance_id)
            .ok_or(AnteError::EmptyProposalStake)
    }

    /// Resolves a raid wipe, defeat, or betrayal against this vault.
    ///
    /// Drops ONLY unsecured raid-satchel minerals. Safe-pocket minerals,
    /// secured stash minerals, learned designs in the grimoire, and all
    /// soulbound starter cards remain intact.
    pub fn handle_raid_wipe(&mut self, reason: RaidLossReason) -> WipeOutcome {
        let dropped_minerals = self.satchel.wipe_and_drop();
        WipeOutcome {
            reason,
            dropped_minerals,
            preserved_safe_pocket_count: self.satchel.safe_pocket().len(),
            preserved_secured_count: self.satchel.secured_stash().len(),
            preserved_design_count: self.grimoire.len(),
            preserved_soulbound_card_count: self.soulbound_card_count(),
            legal_starter_deck_count: self.legal_starter_deck_count(),
        }
    }
}
