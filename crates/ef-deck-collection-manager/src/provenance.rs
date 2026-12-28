//! Ownership provenance and unlosable starter-deck floor invariants.
//!
//! Pure-Rust and `wasm32-unknown-unknown`-clean.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::collection::Collection;
use crate::types::{VaultDeck, normalize_card_name};

/// Minimum number of legal starter decks that must always remain intact.
pub const MIN_LEGAL_STARTER_DECK_FLOOR: usize = 1;

/// Ownership provenance governing transferability, ante eligibility, and
/// tournament format normalization.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum CollectionCardProvenance {
    /// Starter deck floor card. Always immune to ante, trade, theft,
    /// betrayal, drop, or sacrifice.
    SoulboundStarter,
    /// Non-starter card earned through play. Eligible for trade and opt-in
    /// ante provided the owner's legal starter deck floor remains `>= 1`.
    #[default]
    EarnedTradable,
    /// Gem-forged variant card. Eligible for trade and opt-in ante provided
    /// the owner's legal starter deck floor remains `>= 1`.
    ForgedVariant,
}

/// Transfer-like actions guarded by card provenance rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CollectionTransferAction {
    AnteWager,
    Trade,
    Theft,
    BetrayalDrop,
    RaidWipeDrop,
    Sacrifice,
}

impl CollectionCardProvenance {
    /// Returns `true` when this provenance is unlosable starter-deck stock.
    #[must_use]
    pub const fn is_soulbound(self) -> bool {
        matches!(self, Self::SoulboundStarter)
    }

    /// Returns `true` when this provenance may ever leave a player's vault
    /// under explicit rules.
    #[must_use]
    pub const fn is_transferable(self) -> bool {
        !self.is_soulbound()
    }

    /// Returns `true` for gem-forged variant cards.
    #[must_use]
    pub const fn is_forged(self) -> bool {
        matches!(self, Self::ForgedVariant)
    }

    /// Checks whether `action` is permitted for a card with this provenance.
    /// [`Self::SoulboundStarter`] returns `false` for every action.
    #[must_use]
    pub const fn allows_action(self, action: CollectionTransferAction) -> bool {
        let _ = action;
        !self.is_soulbound()
    }
}

/// Errors emitted when an ante stake or trade would violate soulbound immunity
/// or the unlosable starter deck floor.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum StarterDeckFloorError {
    /// Attempted to stake or trade a card protected as `SoulboundStarter`.
    #[error("soulbound starter card '{card_name}' cannot be staked or traded")]
    SoulboundCardProtected {
        /// Card name rejected by soulbound immunity.
        card_name: String,
    },
    /// Attempted to stake or trade zero copies or more copies than owned.
    #[error("insufficient owned copies of '{card_name}': requested {requested}, owned {owned}")]
    InsufficientCopies {
        /// Card name requested for transfer.
        card_name: String,
        /// Number of copies requested.
        requested: u32,
        /// Number of copies currently owned.
        owned: u32,
    },
    /// Transfer would leave fewer than [`MIN_LEGAL_STARTER_DECK_FLOOR`] legal starter decks.
    #[error(
        "starter deck floor violation: only {remaining_legal_starter_decks} legal starter deck(s) would remain"
    )]
    FloorViolation {
        /// Count of legal starter decks remaining after the proposed transfer.
        remaining_legal_starter_decks: usize,
    },
}

/// Returns `true` if `collection` owns enough copies of every commander and
/// mainboard card to build `deck` as a legal starter deck.
#[must_use]
pub fn is_starter_deck_complete(collection: &Collection, deck: &VaultDeck) -> bool {
    let mut needs = std::collections::BTreeMap::<String, u32>::new();
    for card in deck.commanders.iter().chain(deck.mainboard.iter()) {
        let key = normalize_card_name(&card.name);
        let qty = needs.entry(key).or_insert(0);
        *qty = qty.saturating_add(card.quantity);
    }
    if needs.is_empty() {
        return false;
    }
    needs
        .iter()
        .all(|(key, &required)| collection.owned_qty(key) >= required)
}

/// Counts how many decks in `starter_decks` are fully covered by `collection`.
#[must_use]
pub fn legal_starter_deck_count(collection: &Collection, starter_decks: &[VaultDeck]) -> usize {
    starter_decks
        .iter()
        .filter(|deck| is_starter_deck_complete(collection, deck))
        .count()
}

/// Verifies that staking or trading `qty` copies of `card_name` respects both
/// `SoulboundStarter` immunity and the unlosable starter deck floor (`>= 1`).
///
/// Fails closed if:
/// - `provenance` is [`CollectionCardProvenance::SoulboundStarter`]
/// - `collection.provenance(card_name)` is [`CollectionCardProvenance::SoulboundStarter`]
/// - `qty == 0` or `owned < qty`
/// - fewer than [`MIN_LEGAL_STARTER_DECK_FLOOR`] decks in `starter_decks`
///   would remain complete after removing `qty` copies of `card_name`.
pub fn can_stake_or_trade(
    collection: &Collection,
    card_name: &str,
    qty: u32,
    provenance: CollectionCardProvenance,
    starter_decks: &[VaultDeck],
) -> Result<(), StarterDeckFloorError> {
    if provenance.is_soulbound() || collection.provenance(card_name).is_soulbound() {
        return Err(StarterDeckFloorError::SoulboundCardProtected {
            card_name: card_name.to_owned(),
        });
    }
    let owned = collection.owned_qty(card_name);
    if qty == 0 || owned < qty {
        return Err(StarterDeckFloorError::InsufficientCopies {
            card_name: card_name.to_owned(),
            requested: qty,
            owned,
        });
    }

    let key = normalize_card_name(card_name);
    let mut simulated = collection.clone();
    simulated.set_owned(
        card_name.to_owned(),
        owned.saturating_sub(qty),
        collection.unit_price_cents(&key),
    );
    let remaining = legal_starter_deck_count(&simulated, starter_decks);
    if remaining < MIN_LEGAL_STARTER_DECK_FLOOR {
        return Err(StarterDeckFloorError::FloorViolation {
            remaining_legal_starter_decks: remaining,
        });
    }
    Ok(())
}
