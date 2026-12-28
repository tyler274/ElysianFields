//! Card blueprint registry and 16 preloaded evergreen Commander staples.

use std::collections::BTreeMap;

use ef_mtg_rules::{CardDefId, Color, ColorIdentity, ManaCost, ManaSymbol};

use crate::ast::{
    ActivatedAbilityBlueprint, CardBlueprint, CardType, CardTypeLine, EffectNode, RampEntry,
    Supertype, TapRequirement, TargetFilter, TriggerCondition, TriggeredAbilityBlueprint,
};

/// Deterministic in-memory registry of compiled [`CardBlueprint`] definitions.
#[derive(Debug, Clone, Default)]
pub struct CardRegistry {
    cards: BTreeMap<CardDefId, CardBlueprint>,
}

impl CardRegistry {
    /// Creates an empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts or replaces a card blueprint keyed by its [`CardDefId`].
    pub fn register(&mut self, blueprint: CardBlueprint) -> Option<CardBlueprint> {
        self.cards.insert(blueprint.id.clone(), blueprint)
    }

    /// Retrieves a blueprint by its exact [`CardDefId`].
    #[must_use]
    pub fn get(&self, id: &CardDefId) -> Option<&CardBlueprint> {
        self.cards.get(id)
    }

    /// Returns all blueprints whose color identity fits inside `identity` (CR 903.4).
    #[must_use]
    pub fn by_color_identity(&self, identity: ColorIdentity) -> Vec<&CardBlueprint> {
        self.cards
            .values()
            .filter(|card| card.color_identity.is_subset_of(identity))
            .collect()
    }

    /// Iterates over every registered blueprint in deterministic ID order.
    pub fn all(&self) -> impl ExactSizeIterator<Item = &CardBlueprint> {
        self.cards.values()
    }

    /// Returns the number of registered card blueprints.
    #[must_use]
    pub fn len(&self) -> usize {
        self.cards.len()
    }

    /// Returns `true` when no blueprints are registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }
}

/// Builds a [`CardRegistry`] preloaded with 16 evergreen MTG and Commander staples.
#[must_use]
pub fn evergreen_staples() -> CardRegistry {
    let mut registry = CardRegistry::new();

    for card in [
        basic_land("mtg-plains", "Plains", Color::White),
        basic_land("mtg-island", "Island", Color::Blue),
        basic_land("mtg-swamp", "Swamp", Color::Black),
        basic_land("mtg-mountain", "Mountain", Color::Red),
        basic_land("mtg-forest", "Forest", Color::Green),
        command_tower(),
        sol_ring(),
        arcane_signet(),
        swords_to_plowshares(),
        counterspell(),
        lightning_bolt(),
        cultivate(),
        beast_within(),
        wrath_of_god(),
        rhystic_study(),
        llanowar_elves(),
    ] {
        let _ = registry.register(card);
    }

    registry
}

fn basic_land(id: &str, name: &str, color: Color) -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new(id),
        name: name.to_owned(),
        mana_cost: ManaCost::default(),
        color_identity: ColorIdentity::from_color(color),
        type_line: CardTypeLine::new(
            vec![Supertype::Basic],
            vec![CardType::Land],
            vec![name.to_owned()],
        ),
        power_toughness: None,
        oracle_text: format!("({{T}}: Add {{{color}}}.)"),
        keywords: Vec::new(),
        effects: Vec::new(),
        activated: vec![ActivatedAbilityBlueprint {
            cost_mana: ManaCost::default(),
            tap_requirement: TapRequirement::Tap,
            effect: EffectNode::AddMana {
                colors: vec![color],
            },
            oracle_text: format!("{{T}}: Add {{{color}}}."),
        }],
        triggered: Vec::new(),
    }
}

fn command_tower() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-command-tower"),
        name: "Command Tower".to_owned(),
        mana_cost: ManaCost::default(),
        color_identity: ColorIdentity::EMPTY,
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Land], Vec::new()),
        power_toughness: None,
        oracle_text: "{T}: Add one mana of any color in your commander's color identity."
            .to_owned(),
        keywords: Vec::new(),
        effects: Vec::new(),
        activated: vec![ActivatedAbilityBlueprint {
            cost_mana: ManaCost::default(),
            tap_requirement: TapRequirement::Tap,
            effect: EffectNode::AddMana {
                colors: Color::ALL.to_vec(),
            },
            oracle_text: "{T}: Add one mana of any color in your commander's color identity."
                .to_owned(),
        }],
        triggered: Vec::new(),
    }
}

fn sol_ring() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-sol-ring"),
        name: "Sol Ring".to_owned(),
        mana_cost: ManaCost::new(vec![ManaSymbol::Generic(1)]),
        color_identity: ColorIdentity::EMPTY,
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Artifact], Vec::new()),
        power_toughness: None,
        oracle_text: "{T}: Add {C}{C}.".to_owned(),
        keywords: Vec::new(),
        effects: Vec::new(),
        activated: vec![ActivatedAbilityBlueprint {
            cost_mana: ManaCost::default(),
            tap_requirement: TapRequirement::Tap,
            effect: EffectNode::AddColorlessMana { amount: 2 },
            oracle_text: "{T}: Add {C}{C}.".to_owned(),
        }],
        triggered: Vec::new(),
    }
}

fn arcane_signet() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-arcane-signet"),
        name: "Arcane Signet".to_owned(),
        mana_cost: ManaCost::new(vec![ManaSymbol::Generic(2)]),
        color_identity: ColorIdentity::EMPTY,
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Artifact], Vec::new()),
        power_toughness: None,
        oracle_text: "{T}: Add one mana of any color in your commander's color identity."
            .to_owned(),
        keywords: Vec::new(),
        effects: Vec::new(),
        activated: vec![ActivatedAbilityBlueprint {
            cost_mana: ManaCost::default(),
            tap_requirement: TapRequirement::Tap,
            effect: EffectNode::AddMana {
                colors: Color::ALL.to_vec(),
            },
            oracle_text: "{T}: Add one mana of any color in your commander's color identity."
                .to_owned(),
        }],
        triggered: Vec::new(),
    }
}

fn swords_to_plowshares() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-swords-to-plowshares"),
        name: "Swords to Plowshares".to_owned(),
        mana_cost: ManaCost::new(vec![ManaSymbol::Colored(Color::White)]),
        color_identity: ColorIdentity::from_color(Color::White),
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Instant], Vec::new()),
        power_toughness: None,
        oracle_text: "Exile target creature. Its controller gains life equal to its power."
            .to_owned(),
        keywords: Vec::new(),
        effects: vec![EffectNode::ExileTarget {
            filter: TargetFilter::Creature,
        }],
        activated: Vec::new(),
        triggered: Vec::new(),
    }
}

fn counterspell() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-counterspell"),
        name: "Counterspell".to_owned(),
        mana_cost: ManaCost::new(vec![
            ManaSymbol::Colored(Color::Blue),
            ManaSymbol::Colored(Color::Blue),
        ]),
        color_identity: ColorIdentity::from_color(Color::Blue),
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Instant], Vec::new()),
        power_toughness: None,
        oracle_text: "Counter target spell.".to_owned(),
        keywords: Vec::new(),
        effects: vec![EffectNode::CounterSpell],
        activated: Vec::new(),
        triggered: Vec::new(),
    }
}

fn lightning_bolt() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-lightning-bolt"),
        name: "Lightning Bolt".to_owned(),
        mana_cost: ManaCost::new(vec![ManaSymbol::Colored(Color::Red)]),
        color_identity: ColorIdentity::from_color(Color::Red),
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Instant], Vec::new()),
        power_toughness: None,
        oracle_text: "Lightning Bolt deals 3 damage to any target.".to_owned(),
        keywords: Vec::new(),
        effects: vec![EffectNode::DealDamage { amount: 3 }],
        activated: Vec::new(),
        triggered: Vec::new(),
    }
}

fn cultivate() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-cultivate"),
        name: "Cultivate".to_owned(),
        mana_cost: ManaCost::new(vec![
            ManaSymbol::Generic(2),
            ManaSymbol::Colored(Color::Green),
        ]),
        color_identity: ColorIdentity::from_color(Color::Green),
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Sorcery], Vec::new()),
        power_toughness: None,
        oracle_text: "Search your library for up to two basic land cards, reveal those cards, put one onto the battlefield tapped and the other into your hand, then shuffle.".to_owned(),
        keywords: Vec::new(),
        effects: vec![EffectNode::RampBasicLand {
            tapped: RampEntry::Tapped,
        }],
        activated: Vec::new(),
        triggered: Vec::new(),
    }
}

fn beast_within() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-beast-within"),
        name: "Beast Within".to_owned(),
        mana_cost: ManaCost::new(vec![
            ManaSymbol::Generic(2),
            ManaSymbol::Colored(Color::Green),
        ]),
        color_identity: ColorIdentity::from_color(Color::Green),
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Instant], Vec::new()),
        power_toughness: None,
        oracle_text:
            "Destroy target nonland permanent. Its controller creates a 3/3 green Beast creature token."
                .to_owned(),
        keywords: Vec::new(),
        effects: vec![EffectNode::Sequence(vec![
            EffectNode::DestroyTarget {
                filter: TargetFilter::NonlandPermanent,
            },
            EffectNode::CreateToken {
                name: "Beast".to_owned(),
                power: 3,
                toughness: 3,
                colors: vec![Color::Green],
            },
        ])],
        activated: Vec::new(),
        triggered: Vec::new(),
    }
}

fn wrath_of_god() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-wrath-of-god"),
        name: "Wrath of God".to_owned(),
        mana_cost: ManaCost::new(vec![
            ManaSymbol::Generic(2),
            ManaSymbol::Colored(Color::White),
            ManaSymbol::Colored(Color::White),
        ]),
        color_identity: ColorIdentity::from_color(Color::White),
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Sorcery], Vec::new()),
        power_toughness: None,
        oracle_text: "Destroy all creatures. They can't be regenerated.".to_owned(),
        keywords: Vec::new(),
        effects: vec![EffectNode::DestroyAll {
            filter: TargetFilter::Creature,
        }],
        activated: Vec::new(),
        triggered: Vec::new(),
    }
}

fn rhystic_study() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-rhystic-study"),
        name: "Rhystic Study".to_owned(),
        mana_cost: ManaCost::new(vec![
            ManaSymbol::Generic(2),
            ManaSymbol::Colored(Color::Blue),
        ]),
        color_identity: ColorIdentity::from_color(Color::Blue),
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Enchantment], Vec::new()),
        power_toughness: None,
        oracle_text: "Whenever an opponent casts a spell, you may draw a card unless that player pays {1}.".to_owned(),
        keywords: Vec::new(),
        effects: Vec::new(),
        activated: Vec::new(),
        triggered: vec![TriggeredAbilityBlueprint {
            condition: TriggerCondition::SpellCastByOpponent,
            effect: EffectNode::TaxOrTrigger {
                generic_tax: 1,
                fallback_effect: Box::new(EffectNode::DrawCards { count: 1 }),
            },
            oracle_text: "Whenever an opponent casts a spell, you may draw a card unless that player pays {1}.".to_owned(),
        }],
    }
}

fn llanowar_elves() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-llanowar-elves"),
        name: "Llanowar Elves".to_owned(),
        mana_cost: ManaCost::new(vec![ManaSymbol::Colored(Color::Green)]),
        color_identity: ColorIdentity::from_color(Color::Green),
        type_line: CardTypeLine::new(
            Vec::new(),
            vec![CardType::Creature],
            vec!["Elf".to_owned(), "Druid".to_owned()],
        ),
        power_toughness: Some((1, 1)),
        oracle_text: "{T}: Add {G}.".to_owned(),
        keywords: Vec::new(),
        effects: Vec::new(),
        activated: vec![ActivatedAbilityBlueprint {
            cost_mana: ManaCost::default(),
            tap_requirement: TapRequirement::Tap,
            effect: EffectNode::AddMana {
                colors: vec![Color::Green],
            },
            oracle_text: "{T}: Add {G}.".to_owned(),
        }],
        triggered: Vec::new(),
    }
}
