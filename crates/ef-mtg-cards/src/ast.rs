//! Typed card blueprints, type lines, targets, triggers, and effect AST nodes.

use std::fmt;

use ef_mtg_rules::{
    CardDef, CardDefId, Color, ColorIdentity, CommanderLegality, CounterKind, ManaCost,
};
use serde::{Deserialize, Serialize};

/// Card supertypes as defined by CR 205.4a.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Supertype {
    /// Basic supertype (exempt from Commander singleton rule, CR 903.5b).
    Basic,
    /// Legendary supertype (CR 205.4d, CR 903.3).
    Legendary,
    /// Snow supertype (CR 205.4g).
    Snow,
}

impl fmt::Display for Supertype {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            Self::Basic => "Basic",
            Self::Legendary => "Legendary",
            Self::Snow => "Snow",
        };
        f.write_str(label)
    }
}

/// Primary card types supported by the headless card compiler (CR 300).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardType {
    /// Land permanent card.
    Land,
    /// Creature permanent card.
    Creature,
    /// Artifact permanent card.
    Artifact,
    /// Enchantment permanent card.
    Enchantment,
    /// Instant spell card.
    Instant,
    /// Sorcery spell card.
    Sorcery,
    /// Planeswalker permanent card.
    Planeswalker,
    /// Battle permanent card.
    Battle,
}

impl fmt::Display for CardType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            Self::Land => "Land",
            Self::Creature => "Creature",
            Self::Artifact => "Artifact",
            Self::Enchantment => "Enchantment",
            Self::Instant => "Instant",
            Self::Sorcery => "Sorcery",
            Self::Planeswalker => "Planeswalker",
            Self::Battle => "Battle",
        };
        f.write_str(label)
    }
}

/// Structured card type line comprising supertypes, card types, and subtypes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CardTypeLine {
    /// Leading supertypes such as `Basic` or `Legendary`.
    #[serde(default)]
    pub supertypes: Vec<Supertype>,
    /// Primary card types such as `Creature` or `Instant`.
    #[serde(default)]
    pub types: Vec<CardType>,
    /// Trailing subtypes such as `Elf`, `Druid`, or `Plains`.
    #[serde(default)]
    pub subtypes: Vec<String>,
}

impl CardTypeLine {
    /// Constructs a new structured type line.
    #[must_use]
    pub fn new(supertypes: Vec<Supertype>, types: Vec<CardType>, subtypes: Vec<String>) -> Self {
        Self {
            supertypes,
            types,
            subtypes,
        }
    }

    /// Returns `true` if the card carries the `Legendary` supertype.
    #[must_use]
    pub fn is_legendary(&self) -> bool {
        self.supertypes.contains(&Supertype::Legendary)
    }

    /// Returns `true` if the card is both `Basic` and a `Land`.
    #[must_use]
    pub fn is_basic_land(&self) -> bool {
        self.supertypes.contains(&Supertype::Basic) && self.types.contains(&CardType::Land)
    }

    /// Returns `true` if the card has the `Creature` type.
    #[must_use]
    pub fn is_creature(&self) -> bool {
        self.types.contains(&CardType::Creature)
    }

    /// Returns `true` if the card has the `Land` type.
    #[must_use]
    pub fn is_land(&self) -> bool {
        self.types.contains(&CardType::Land)
    }
}

impl fmt::Display for CardTypeLine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut left = Vec::with_capacity(self.supertypes.len() + self.types.len());
        for st in &self.supertypes {
            left.push(st.to_string());
        }
        for ct in &self.types {
            left.push(ct.to_string());
        }
        f.write_str(&left.join(" "))?;
        if !self.subtypes.is_empty() {
            write!(f, " \u{2014} {}", self.subtypes.join(" "))?;
        }
        Ok(())
    }
}

/// Typed target restriction for spells and abilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetFilter {
    /// Any creature, player, or planeswalker/battle target.
    AnyTarget,
    /// Any creature permanent.
    Creature,
    /// An artifact or enchantment permanent.
    ArtifactOrEnchantment,
    /// Any nonland permanent.
    NonlandPermanent,
    /// Any spell on the stack.
    Spell,
    /// Any player.
    Player,
    /// A basic land card searched from a library.
    BasicLandInLibrary,
}

/// Event condition under which a triggered ability queues.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerCondition {
    /// Triggers when this permanent enters the battlefield.
    EntersBattlefield,
    /// Triggers when this creature or permanent dies.
    Dies,
    /// Triggers when this creature is declared as an attacker.
    Attacks,
    /// Triggers when this creature deals combat damage.
    DealsCombatDamage,
    /// Triggers at the beginning of the controller's upkeep.
    BeginningOfUpkeep,
    /// Triggers whenever an opponent casts a spell.
    SpellCastByOpponent,
}

/// Battlefield entry orientation for land ramp effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RampEntry {
    /// Land enters the battlefield untapped.
    Untapped,
    /// Land enters the battlefield tapped.
    Tapped,
}

/// Tap requirement for an activated ability cost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TapRequirement {
    /// Ability does not require tapping its source.
    None,
    /// Ability requires tapping its source (`{T}`).
    Tap,
}

/// Structured, serializable AST describing card effect semantics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectNode {
    /// Deals a fixed amount of damage.
    DealDamage {
        /// Damage quantity.
        amount: u32,
    },
    /// Draws one or more cards.
    DrawCards {
        /// Number of cards to draw.
        count: u32,
    },
    /// Gains life.
    GainLife {
        /// Life quantity gained.
        amount: u32,
    },
    /// Loses life.
    LoseLife {
        /// Life quantity lost.
        amount: u32,
    },
    /// Creates a creature token with printed characteristics.
    CreateToken {
        /// Token name (and default subtype).
        name: String,
        /// Printed power.
        power: i32,
        /// Printed toughness.
        toughness: i32,
        /// Colors of the created token.
        colors: Vec<Color>,
    },
    /// Adds one mana of each listed color (or choice among listed colors for mana rocks/lands).
    AddMana {
        /// Colors produced by this mana effect.
        colors: Vec<Color>,
    },
    /// Adds strictly colorless mana (`{C}`).
    AddColorlessMana {
        /// Quantity of colorless mana produced.
        amount: u32,
    },
    /// Modifies power and toughness until end of turn.
    ModifyPtUntilEot {
        /// Power delta applied until end of turn.
        power_delta: i32,
        /// Toughness delta applied until end of turn.
        toughness_delta: i32,
    },
    /// Places typed counters on a permanent or player.
    AddCounters {
        /// Counter category from `ef-mtg-rules`.
        kind: CounterKind,
        /// Number of counters to place.
        count: u32,
    },
    /// Destroys a single target matching `filter`.
    DestroyTarget {
        /// Target filter restriction.
        filter: TargetFilter,
    },
    /// Destroys all permanents matching `filter`.
    DestroyAll {
        /// Filter selecting affected permanents.
        filter: TargetFilter,
    },
    /// Exiles a single target matching `filter`.
    ExileTarget {
        /// Target filter restriction.
        filter: TargetFilter,
    },
    /// Counters a target spell on the stack.
    CounterSpell,
    /// Searches for a basic land card and puts it onto the battlefield.
    RampBasicLand {
        /// Whether the ramped land enters tapped or untapped.
        tapped: RampEntry,
    },
    /// Modal spell or ability choosing `choose_count` options from `options`.
    ModalChoice {
        /// Number of modes chosen.
        choose_count: u8,
        /// Available effect branches.
        options: Vec<EffectNode>,
    },
    /// Ordered sequence of effects resolved in order.
    Sequence(Vec<EffectNode>),
    /// Opponents may pay generic mana; otherwise `fallback_effect` resolves.
    TaxOrTrigger {
        /// Generic mana tax required to prevent the fallback effect.
        generic_tax: u32,
        /// Effect executed if the tax is not paid.
        fallback_effect: Box<EffectNode>,
    },
}

/// Blueprint for a card's activated ability (`cost: effect`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivatedAbilityBlueprint {
    /// Mana cost component of activating this ability.
    pub cost_mana: ManaCost,
    /// Whether the ability requires tapping its source.
    pub tap_requirement: TapRequirement,
    /// Effect resolved when the ability executes.
    pub effect: EffectNode,
    /// Canonical oracle text for the activated ability.
    pub oracle_text: String,
}

/// Blueprint for a card's triggered ability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggeredAbilityBlueprint {
    /// Event condition causing the trigger to fire.
    pub condition: TriggerCondition,
    /// Effect executed when the trigger resolves.
    pub effect: EffectNode,
    /// Canonical oracle text for the triggered ability.
    pub oracle_text: String,
}

/// Complete typed blueprint for a compiled card definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardBlueprint {
    /// Stable card definition identifier.
    pub id: CardDefId,
    /// Display name of the card.
    pub name: String,
    /// Printed mana cost.
    pub mana_cost: ManaCost,
    /// CR 903.4 color identity bitmask.
    pub color_identity: ColorIdentity,
    /// Structured supertypes, types, and subtypes.
    pub type_line: CardTypeLine,
    /// Optional printed `(power, toughness)` for creatures.
    pub power_toughness: Option<(i32, i32)>,
    /// Full canonical oracle text.
    pub oracle_text: String,
    /// Extracted keyword ability names.
    #[serde(default)]
    pub keywords: Vec<String>,
    /// Top-level spell/permanent resolution effects.
    #[serde(default)]
    pub effects: Vec<EffectNode>,
    /// Activated ability definitions.
    #[serde(default)]
    pub activated: Vec<ActivatedAbilityBlueprint>,
    /// Triggered ability definitions.
    #[serde(default)]
    pub triggered: Vec<TriggeredAbilityBlueprint>,
}

impl CardBlueprint {
    /// Converts this blueprint into the minimal [`CardDef`] consumed by `ef-mtg-rules`.
    #[must_use]
    pub fn to_card_def(&self) -> CardDef {
        let is_legendary = self.type_line.is_legendary();
        let is_basic_land = self.type_line.is_basic_land();
        let explicit_commander = self
            .oracle_text
            .to_ascii_lowercase()
            .contains("can be your commander");
        let can_be_commander = (is_legendary && self.type_line.is_creature()) || explicit_commander;
        let commander_legality = if can_be_commander {
            CommanderLegality::Single
        } else {
            CommanderLegality::NotEligible
        };

        CardDef {
            id: self.id.clone(),
            name: self.name.clone(),
            color_identity: self.color_identity,
            is_legendary,
            is_basic_land,
            can_be_commander,
            commander_legality,
            power_toughness: self.power_toughness,
        }
    }
}
