//! Commander format deck validation, tax tracking, and combat damage (CR 903).
//!
//! Covers deck size and singleton/color-identity legality (CR 903.3–903.5),
//! commander tax escalation (CR 903.8), and lethal combat damage tracking
//! (CR 903.10a).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ids::{CardDefId, ObjectId, PlayerId};
use crate::mana::ColorIdentity;

/// Required total card count for a Commander deck including commanders (CR 903.5a).
pub const COMMANDER_DECK_SIZE: usize = 100;

/// Additional generic mana added per previous cast from the command zone (CR 903.8).
pub const COMMANDER_TAX_PER_CAST: u32 = 2;

/// Combat damage threshold from a single commander causing a player loss (CR 903.10a).
pub const LETHAL_COMMANDER_DAMAGE: u32 = 21;

/// Eligibility of a card definition to occupy a commander slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CommanderLegality {
    /// Cannot serve as a commander.
    #[default]
    NotEligible,
    /// Eligible as a solo commander.
    Single,
    /// Eligible to pair with another partner commander.
    Partner,
    /// Eligible for an explicit multi-commander pairing slot.
    MultiSlot,
}

/// Minimal card definition metadata needed for Commander deck validation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardDef {
    /// Stable card definition identifier.
    pub id: CardDefId,
    /// Display card name.
    pub name: String,
    /// Card's color identity bitmask (CR 903.4).
    pub color_identity: ColorIdentity,
    /// Whether the card is legendary.
    pub is_legendary: bool,
    /// Whether the card is a basic land (exempt from singleton rule, CR 903.5b).
    pub is_basic_land: bool,
    /// Whether rules text explicitly allows the card to be a commander.
    pub can_be_commander: bool,
    /// Typed commander pairing legality.
    #[serde(default)]
    pub commander_legality: CommanderLegality,
    /// Optional printed `(power, toughness)` for creatures.
    pub power_toughness: Option<(i32, i32)>,
}

/// Deck specification submitted for Commander validation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderDeckSpec {
    /// One or two designated commanders.
    pub commanders: Vec<CardDef>,
    /// Remaining cards in the deck library.
    pub main_deck: Vec<CardDef>,
}

/// Typed validation errors returned by [`validate_commander_deck`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DeckValidationError {
    /// Deck specifies zero commanders.
    #[error("commander deck must specify at least 1 commander")]
    NoCommander,
    /// Deck specifies more than two commanders.
    #[error("commander deck supports at most 2 commanders, got {count}")]
    TooManyCommanders {
        /// Number of commanders provided.
        count: usize,
    },
    /// Designated commander is not legally eligible.
    #[error("card `{name}` ({card_id}) cannot be a commander")]
    IneligibleCommander {
        /// Offending card ID.
        card_id: CardDefId,
        /// Offending card name.
        name: String,
    },
    /// Two commanders do not share a valid pairing legality.
    #[error("provided commanders are not legally compatible as a pair")]
    IncompatibleCommanders,
    /// Total card count (commanders + main deck) is not 100.
    #[error("commander deck must contain exactly {expected} cards, got {actual}")]
    InvalidDeckSize {
        /// Expected total count.
        expected: usize,
        /// Actual total count.
        actual: usize,
    },
    /// More than one copy of a non-basic-land card appears in the deck.
    #[error("singleton violation for `{name}` ({card_id}): found {count} copies")]
    DuplicateCard {
        /// Duplicated card ID.
        card_id: CardDefId,
        /// Duplicated card name.
        name: String,
        /// Number of copies detected.
        count: usize,
    },
    /// Card's color identity extends outside the combined commander identity.
    #[error(
        "color identity violation for `{name}` ({card_id}): card is {card_identity}, commanders allow {commander_identity}"
    )]
    ColorIdentityViolation {
        /// Offending card ID.
        card_id: CardDefId,
        /// Offending card name.
        name: String,
        /// Card's color identity.
        card_identity: ColorIdentity,
        /// Combined color identity of the deck's commanders.
        commander_identity: ColorIdentity,
    },
}

/// Validates a Commander deck against CR 903.3–903.5 rules.
pub fn validate_commander_deck(spec: &CommanderDeckSpec) -> Result<(), DeckValidationError> {
    match spec.commanders.len() {
        0 => return Err(DeckValidationError::NoCommander),
        1 | 2 => {}
        count => return Err(DeckValidationError::TooManyCommanders { count }),
    }

    for commander in &spec.commanders {
        let eligible_flag = commander.is_legendary || commander.can_be_commander;
        if !eligible_flag || commander.commander_legality == CommanderLegality::NotEligible {
            return Err(DeckValidationError::IneligibleCommander {
                card_id: commander.id.clone(),
                name: commander.name.clone(),
            });
        }
    }

    if spec.commanders.len() == 2 {
        let first = spec.commanders[0].commander_legality;
        let second = spec.commanders[1].commander_legality;
        let compatible = matches!(
            (first, second),
            (CommanderLegality::Partner, CommanderLegality::Partner)
                | (CommanderLegality::MultiSlot, CommanderLegality::MultiSlot)
        );
        if !compatible {
            return Err(DeckValidationError::IncompatibleCommanders);
        }
    }

    let total_cards = spec.commanders.len().saturating_add(spec.main_deck.len());
    if total_cards != COMMANDER_DECK_SIZE {
        return Err(DeckValidationError::InvalidDeckSize {
            expected: COMMANDER_DECK_SIZE,
            actual: total_cards,
        });
    }

    let commander_identity = spec
        .commanders
        .iter()
        .fold(ColorIdentity::EMPTY, |acc, c| acc.union(c.color_identity));

    for card in &spec.main_deck {
        if !card.color_identity.is_subset_of(commander_identity) {
            return Err(DeckValidationError::ColorIdentityViolation {
                card_id: card.id.clone(),
                name: card.name.clone(),
                card_identity: card.color_identity,
                commander_identity,
            });
        }
    }

    let mut counts: BTreeMap<&CardDefId, (&str, bool, usize)> = BTreeMap::new();
    for card in spec.commanders.iter().chain(spec.main_deck.iter()) {
        let entry = counts
            .entry(&card.id)
            .or_insert((card.name.as_str(), card.is_basic_land, 0));
        entry.2 = entry.2.saturating_add(1);
        if !entry.1 && entry.2 > 1 {
            return Err(DeckValidationError::DuplicateCard {
                card_id: card.id.clone(),
                name: entry.0.to_owned(),
                count: entry.2,
            });
        }
    }

    Ok(())
}

/// Tracks per-commander tax casts (CR 903.8) and combat damage dealt (CR 903.10a).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CommanderTracker {
    /// Number of times each commander object has been cast from the command zone.
    pub command_zone_casts: BTreeMap<ObjectId, u32>,
    /// Total combat damage dealt to each player by each commander object.
    #[serde(with = "combat_damage_serde")]
    pub combat_damage: BTreeMap<(PlayerId, ObjectId), u32>,
}

impl CommanderTracker {
    /// Creates a fresh tracker with zero recorded casts or combat damage.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            command_zone_casts: BTreeMap::new(),
            combat_damage: BTreeMap::new(),
        }
    }

    /// Returns the current commander tax (additional generic mana) for `id` (CR 903.8).
    #[must_use]
    pub fn commander_tax(&self, id: ObjectId) -> u32 {
        self.casts_from_command_zone(id)
            .saturating_mul(COMMANDER_TAX_PER_CAST)
    }

    /// Returns how many times `id` has been cast from the command zone.
    #[must_use]
    pub fn casts_from_command_zone(&self, id: ObjectId) -> u32 {
        self.command_zone_casts.get(&id).copied().unwrap_or(0)
    }

    /// Records a cast of `id` from the command zone and returns its updated tax.
    pub fn record_cast_from_command_zone(&mut self, id: ObjectId) -> u32 {
        let entry = self.command_zone_casts.entry(id).or_insert(0);
        *entry = entry.saturating_add(1);
        entry.saturating_mul(COMMANDER_TAX_PER_CAST)
    }

    /// Returns cumulative combat damage dealt to `player` by `commander`.
    #[must_use]
    pub fn combat_damage_dealt(&self, player: PlayerId, commander: ObjectId) -> u32 {
        self.combat_damage
            .get(&(player, commander))
            .copied()
            .unwrap_or(0)
    }

    /// Adds combat damage dealt to `player` by `commander` and returns the new total.
    pub fn record_commander_combat_damage(
        &mut self,
        player: PlayerId,
        commander: ObjectId,
        amount: u32,
    ) -> u32 {
        let entry = self.combat_damage.entry((player, commander)).or_insert(0);
        *entry = entry.saturating_add(amount);
        *entry
    }

    /// Checks whether any single commander has dealt 21+ combat damage to `player` (CR 903.10a).
    #[must_use]
    pub fn lethal_commander_damage(&self, player: PlayerId) -> Option<(ObjectId, u32)> {
        self.combat_damage
            .iter()
            .filter(|((target, _), damage)| {
                *target == player && **damage >= LETHAL_COMMANDER_DAMAGE
            })
            .map(|((_, commander), damage)| (*commander, *damage))
            .next()
    }
}

/// Deterministic JSON-safe serialization for `(PlayerId, ObjectId)` composite map keys.
mod combat_damage_serde {
    use std::collections::BTreeMap;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use crate::ids::{ObjectId, PlayerId};

    #[derive(Serialize, Deserialize)]
    struct DamageEntry {
        player: PlayerId,
        commander: ObjectId,
        damage: u32,
    }

    pub fn serialize<S>(
        map: &BTreeMap<(PlayerId, ObjectId), u32>,
        serializer: S,
    ) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let entries: Vec<DamageEntry> = map
            .iter()
            .map(|(&(player, commander), &damage)| DamageEntry {
                player,
                commander,
                damage,
            })
            .collect();
        entries.serialize(serializer)
    }

    pub fn deserialize<'de, D>(
        deserializer: D,
    ) -> Result<BTreeMap<(PlayerId, ObjectId), u32>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let entries = Vec::<DamageEntry>::deserialize(deserializer)?;
        let mut map = BTreeMap::new();
        for entry in entries {
            let _ = map.insert((entry.player, entry.commander), entry.damage);
        }
        Ok(map)
    }
}
