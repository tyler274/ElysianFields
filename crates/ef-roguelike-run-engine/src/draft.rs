//! 1-of-3 card drafts, card upgrades, and deck removal over real `ef-hsr-sets` catalog IDs.

use ef_hsr_sets::{CardRarity, HsrCardSpec, full_catalog};
use ef_mtg_deckbuilder::{DeckEntry, DeckList};
use ef_mtg_rules::CardDefId;
use ef_roguelike_core::RunRng;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Number of cards presented in each standard draft offer.
pub const DRAFT_CHOICE_COUNT: usize = 3;

/// Salt mixed into draft RNG derivation so draft rolls remain independent of map rolls.
const DRAFT_SEED_SALT: u64 = 0xd4a7_10f3_9b8c_2e61;

/// Salt mixed into starter deck generation.
const STARTER_SEED_SALT: u64 = 0x57a2_7e2d_ec40_11a9;

/// Single selectable option inside a [`DraftOffer`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardDraftOption {
    /// Real catalog card definition identifier from `ef-hsr-sets`.
    pub card_def_id: CardDefId,
    /// Display name matching the catalog specification.
    pub name: String,
    /// Card rarity tier.
    pub rarity: CardRarity,
    /// Whether this offered copy arrives pre-upgraded.
    pub upgraded: bool,
}

impl CardDraftOption {
    /// Builds a draft option from a real [`HsrCardSpec`].
    #[must_use]
    pub fn from_spec(spec: &HsrCardSpec, upgraded: bool) -> Self {
        Self {
            card_def_id: spec.id.clone(),
            name: spec.name.clone(),
            rarity: spec.rarity,
            upgraded,
        }
    }
}

/// 1-of-3 post-combat card reward offer with a shard bonus for skipping.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftOffer {
    /// Unique identifier for this draft offer within the run.
    pub offer_id: u64,
    /// Exactly three distinct choices backed by `ef-hsr-sets::full_catalog()`.
    pub choices: [CardDraftOption; DRAFT_CHOICE_COUNT],
    /// Cosmic shards awarded when the player skips drafting a card.
    pub skip_bonus_shards: u32,
}

/// Single card copy carried in a player's active roguelike run deck.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunDeckCard {
    /// Real catalog card definition identifier from `ef-hsr-sets`.
    pub card_def_id: CardDefId,
    /// Display name matching the catalog specification.
    pub name: String,
    /// Card rarity tier.
    pub rarity: CardRarity,
    /// Whether this copy has been forged/upgraded at a Rest Forge or event.
    pub upgraded: bool,
}

impl RunDeckCard {
    /// Constructs a run deck card from a real [`HsrCardSpec`].
    #[must_use]
    pub fn from_spec(spec: &HsrCardSpec, upgraded: bool) -> Self {
        Self {
            card_def_id: spec.id.clone(),
            name: spec.name.clone(),
            rarity: spec.rarity,
            upgraded,
        }
    }

    /// Converts a drafted option into a run deck card instance.
    #[must_use]
    pub fn from_draft_option(option: &CardDraftOption) -> Self {
        Self {
            card_def_id: option.card_def_id.clone(),
            name: option.name.clone(),
            rarity: option.rarity,
            upgraded: option.upgraded,
        }
    }
}

/// Errors returned by draft, upgrade, and removal operations.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DraftActionError {
    /// Draft pick index was outside `0..3`.
    #[error("draft choice index {index} is out of bounds (expected 0..3)")]
    InvalidChoiceIndex {
        /// Out-of-range choice index.
        index: usize,
    },
    /// Card definition identifier does not exist in `ef-hsr-sets::full_catalog()`.
    #[error("unknown HSR catalog card id: {0}")]
    UnknownCatalogCard(CardDefId),
    /// Requested card could not be found in the player's run deck.
    #[error("card {0} is not present in the run deck")]
    CardNotInDeck(CardDefId),
    /// Every copy of the requested card in the run deck is already upgraded.
    #[error("all copies of card {0} in the run deck are already upgraded")]
    AlreadyUpgraded(CardDefId),
    /// Attempted to remove the final remaining card from the run deck.
    #[error("cannot remove the last remaining card from the run deck")]
    DeckTooSmall,
}

/// Returns `true` when `card_def_id` exists in `ef_hsr_sets::full_catalog()`.
#[must_use]
pub fn is_valid_hsr_card_id(card_def_id: &CardDefId) -> bool {
    full_catalog().iter().any(|spec| &spec.id == card_def_id)
}

/// Builds a deterministic starter deck using real `ef-hsr-sets::full_catalog()` cards.
#[must_use]
pub fn starter_run_deck(seed: u64) -> Vec<RunDeckCard> {
    let catalog = full_catalog();
    let mut rng = RunRng::new(seed ^ STARTER_SEED_SALT);

    let mut deck = Vec::with_capacity(8);
    // Anchor every run around the canonical Trailblazer when present in catalog.
    if let Some(stelle) = catalog.iter().find(|c| c.id.0 == "hss-001") {
        deck.push(RunDeckCard::from_spec(stelle, false));
    }

    let mut pool: Vec<&HsrCardSpec> = catalog
        .iter()
        .filter(|c| {
            c.id.0 != "hss-001"
                && matches!(
                    c.rarity,
                    CardRarity::Common | CardRarity::Uncommon | CardRarity::Rare
                )
        })
        .collect();
    rng.shuffle(&mut pool);

    for spec in pool.into_iter().take(7) {
        deck.push(RunDeckCard::from_spec(spec, false));
    }
    deck
}

/// Generates a deterministic 1-of-3 [`DraftOffer`] drawn from `ef_hsr_sets::full_catalog()`.
///
/// Higher `ascension` slightly increases the chance of Rare/Mythic slots and
/// pre-upgraded cards. Setting `boss_reward` guarantees at least one Rare or Mythic choice.
#[must_use]
pub fn generate_draft_offer(
    offer_id: u64,
    seed: u64,
    ascension: u8,
    boss_reward: bool,
) -> DraftOffer {
    let catalog = full_catalog();
    let derived =
        seed ^ DRAFT_SEED_SALT ^ offer_id.rotate_left(17) ^ u64::from(ascension).rotate_left(41);
    let mut rng = RunRng::new(derived);

    let mut picked_indices: Vec<usize> = Vec::with_capacity(DRAFT_CHOICE_COUNT);
    let upgrade_chance = (10 + u32::from(ascension.min(10)) * 2) as usize;

    for slot in 0..DRAFT_CHOICE_COUNT {
        let target_rarity = if boss_reward && slot == 0 {
            if rng.gen_range(100) < 40 {
                CardRarity::Mythic
            } else {
                CardRarity::Rare
            }
        } else {
            roll_draft_rarity(ascension, &mut rng)
        };

        let matching: Vec<usize> = catalog
            .iter()
            .enumerate()
            .filter(|(idx, spec)| spec.rarity == target_rarity && !picked_indices.contains(idx))
            .map(|(idx, _)| idx)
            .collect();

        let chosen_idx = if !matching.is_empty() {
            matching[rng.gen_range(matching.len())]
        } else {
            let fallback: Vec<usize> = (0..catalog.len())
                .filter(|idx| !picked_indices.contains(idx))
                .collect();
            fallback[rng.gen_range(fallback.len())]
        };
        picked_indices.push(chosen_idx);
    }

    let make_option = |idx: usize, rng: &mut RunRng| {
        let spec = &catalog[idx];
        let upgraded = boss_reward || rng.gen_range(100) < upgrade_chance;
        CardDraftOption::from_spec(spec, upgraded)
    };

    let choices = [
        make_option(picked_indices[0], &mut rng),
        make_option(picked_indices[1], &mut rng),
        make_option(picked_indices[2], &mut rng),
    ];
    let skip_bonus_shards = if boss_reward {
        50
    } else {
        25 + u32::from(ascension.min(8)) * 5
    };

    DraftOffer {
        offer_id,
        choices,
        skip_bonus_shards,
    }
}

fn roll_draft_rarity(ascension: u8, rng: &mut RunRng) -> CardRarity {
    let mythic_boost = usize::from(ascension.min(10));
    let roll = rng.gen_range(100);
    if roll < 10 + mythic_boost {
        CardRarity::Mythic
    } else if roll < 38 + mythic_boost {
        CardRarity::Rare
    } else if roll < 74 {
        CardRarity::Uncommon
    } else {
        CardRarity::Common
    }
}

/// Applies a player's 1-of-3 draft decision to `deck` and `shards`.
///
/// - `Some(0..3)` validates the choice against `ef-hsr-sets::full_catalog()`, appends
///   it to `deck`, and returns `Ok(Some(chosen_option))`.
/// - `None` skips drafting, adds `offer.skip_bonus_shards` to `*shards`, and returns
///   `Ok(None)`.
pub fn apply_draft_pick(
    deck: &mut Vec<RunDeckCard>,
    shards: &mut u32,
    offer: &DraftOffer,
    choice_index: Option<usize>,
) -> Result<Option<CardDraftOption>, DraftActionError> {
    let Some(index) = choice_index else {
        *shards = shards.saturating_add(offer.skip_bonus_shards);
        return Ok(None);
    };
    let option = offer
        .choices
        .get(index)
        .ok_or(DraftActionError::InvalidChoiceIndex { index })?;
    if !is_valid_hsr_card_id(&option.card_def_id) {
        return Err(DraftActionError::UnknownCatalogCard(
            option.card_def_id.clone(),
        ));
    }
    deck.push(RunDeckCard::from_draft_option(option));
    Ok(Some(option.clone()))
}

/// Upgrades the first un-upgraded copy of `card_def_id` inside `deck`.
pub fn upgrade_card_in_deck(
    deck: &mut [RunDeckCard],
    card_def_id: &CardDefId,
) -> Result<RunDeckCard, DraftActionError> {
    if !is_valid_hsr_card_id(card_def_id) {
        return Err(DraftActionError::UnknownCatalogCard(card_def_id.clone()));
    }
    let mut found_any = false;
    for card in deck.iter_mut() {
        if &card.card_def_id == card_def_id {
            found_any = true;
            if !card.upgraded {
                card.upgraded = true;
                return Ok(card.clone());
            }
        }
    }
    if found_any {
        Err(DraftActionError::AlreadyUpgraded(card_def_id.clone()))
    } else {
        Err(DraftActionError::CardNotInDeck(card_def_id.clone()))
    }
}

/// Removes one copy of `card_def_id` from `deck`, preserving at least one card.
pub fn remove_card_from_deck(
    deck: &mut Vec<RunDeckCard>,
    card_def_id: &CardDefId,
) -> Result<RunDeckCard, DraftActionError> {
    if !is_valid_hsr_card_id(card_def_id) {
        return Err(DraftActionError::UnknownCatalogCard(card_def_id.clone()));
    }
    if deck.len() <= 1 {
        return Err(DraftActionError::DeckTooSmall);
    }
    let Some(pos) = deck.iter().position(|c| &c.card_def_id == card_def_id) else {
        return Err(DraftActionError::CardNotInDeck(card_def_id.clone()));
    };
    Ok(deck.remove(pos))
}

/// Projects a roguelike run deck into an `ef_mtg_deckbuilder::DeckList` with
/// identical mainboard quantities and card names.
#[must_use]
pub fn run_deck_to_decklist(deck: &[RunDeckCard]) -> DeckList {
    let mut list = DeckList::new();
    for card in deck {
        if let Some(entry) = list.deck.iter_mut().find(|e| e.name == card.name) {
            entry.quantity = entry.quantity.saturating_add(1);
        } else {
            list.deck.push(DeckEntry::new(1, card.name.clone()));
        }
    }
    list
}
