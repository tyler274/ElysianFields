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

/// Builds a [`CardRegistry`] preloaded with all 16 [`evergreen_staples`] plus
/// 36 additive Commander staple blueprints (52 total) covering ramp rocks,
/// targeted spot removal, counterspells, board wipes, enchantments, utility lands,
/// and all 12 core combat keywords (Flying, First Strike, Double Strike, Trample,
/// Deathtouch, Lifelink, Vigilance, Menace, Haste, Reach, Hexproof, Ward).
#[must_use]
pub fn expanded_commander_staple_pack() -> CardRegistry {
    let mut registry = evergreen_staples();

    for card in [
        // Ramp rocks (5)
        thought_vessel(),
        fellwar_stone(),
        mind_stone(),
        talisman_of_progress(),
        commanders_sphere(),
        // Targeted spot removal (4)
        path_to_exile(),
        natures_claim(),
        terminate(),
        generous_gift(),
        // Counterspells (4)
        negate(),
        arcane_denial(),
        swan_song(),
        dovins_veto(),
        // Board wipes (3)
        cyclonic_rift(),
        blasphemous_act(),
        farewell(),
        // Enchantments (4)
        smothering_tithe(),
        sylvan_library(),
        phyrexian_arena(),
        propaganda(),
        // Utility lands (4)
        reliquary_tower(),
        bojuka_bog(),
        ghost_quarter(),
        ancient_tomb(),
        // Combat keyword suite creatures (12)
        serra_angel(),
        baneslayer_angel(),
        swiftblade_vindicator(),
        questing_beast(),
        baleful_strix(),
        vampire_nighthawk(),
        elder_gargaroth(),
        giant_spider(),
        goblin_guide(),
        lathril_blade_of_the_elves(),
        carnage_tyrant(),
        raffine_scheming_seer(),
    ] {
        let _ = registry.register(card);
    }

    registry
}

fn mana_rock(
    id: &str,
    name: &str,
    generic: u32,
    oracle: &str,
    colors: Vec<Color>,
) -> CardBlueprint {
    let effect = if colors.is_empty() {
        EffectNode::AddColorlessMana { amount: 1 }
    } else {
        EffectNode::AddMana { colors }
    };
    CardBlueprint {
        id: CardDefId::new(id),
        name: name.to_owned(),
        mana_cost: ManaCost::new(vec![ManaSymbol::Generic(generic)]),
        color_identity: ColorIdentity::EMPTY,
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Artifact], Vec::new()),
        power_toughness: None,
        oracle_text: oracle.to_owned(),
        keywords: Vec::new(),
        effects: Vec::new(),
        activated: vec![ActivatedAbilityBlueprint {
            cost_mana: ManaCost::default(),
            tap_requirement: TapRequirement::Tap,
            effect,
            oracle_text: oracle.to_owned(),
        }],
        triggered: Vec::new(),
    }
}

fn identity_from(colors: &[Color]) -> ColorIdentity {
    colors.iter().copied().fold(ColorIdentity::EMPTY, |acc, c| {
        acc.union(ColorIdentity::from_color(c))
    })
}

#[allow(clippy::too_many_arguments)]
fn keyword_creature(
    id: &str,
    name: &str,
    cost: Vec<ManaSymbol>,
    identity: &[Color],
    supertypes: Vec<Supertype>,
    subtypes: &[&str],
    pt: (i32, i32),
    keywords: &[&str],
    oracle: &str,
) -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new(id),
        name: name.to_owned(),
        mana_cost: ManaCost::new(cost),
        color_identity: identity_from(identity),
        type_line: CardTypeLine::new(
            supertypes,
            vec![CardType::Creature],
            subtypes.iter().map(|s| (*s).to_owned()).collect(),
        ),
        power_toughness: Some(pt),
        oracle_text: oracle.to_owned(),
        keywords: keywords.iter().map(|k| (*k).to_owned()).collect(),
        effects: Vec::new(),
        activated: Vec::new(),
        triggered: Vec::new(),
    }
}

fn thought_vessel() -> CardBlueprint {
    mana_rock(
        "mtg-thought-vessel",
        "Thought Vessel",
        2,
        "You have no maximum hand size. {T}: Add {C}.",
        Vec::new(),
    )
}

fn fellwar_stone() -> CardBlueprint {
    mana_rock(
        "mtg-fellwar-stone",
        "Fellwar Stone",
        2,
        "{T}: Add one mana of any color that a land an opponent controls could produce.",
        Color::ALL.to_vec(),
    )
}

fn mind_stone() -> CardBlueprint {
    mana_rock(
        "mtg-mind-stone",
        "Mind Stone",
        2,
        "{T}: Add {C}. {1}, {T}, Sacrifice Mind Stone: Draw a card.",
        Vec::new(),
    )
}

fn talisman_of_progress() -> CardBlueprint {
    mana_rock(
        "mtg-talisman-of-progress",
        "Talisman of Progress",
        2,
        "{T}: Add {C}. {T}: Add {W} or {U}. Talisman of Progress deals 1 damage to you.",
        vec![Color::White, Color::Blue],
    )
}

fn commanders_sphere() -> CardBlueprint {
    mana_rock(
        "mtg-commanders-sphere",
        "Commander's Sphere",
        3,
        "{T}: Add one mana of any color in your commander's color identity. Sacrifice Commander's Sphere: Draw a card.",
        Color::ALL.to_vec(),
    )
}

fn path_to_exile() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-path-to-exile"),
        name: "Path to Exile".to_owned(),
        mana_cost: ManaCost::new(vec![ManaSymbol::Colored(Color::White)]),
        color_identity: ColorIdentity::from_color(Color::White),
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Instant], Vec::new()),
        power_toughness: None,
        oracle_text:
            "Exile target creature. Its controller may search their library for a basic land card, put that card onto the battlefield tapped, then shuffle."
                .to_owned(),
        keywords: Vec::new(),
        effects: vec![EffectNode::ExileTarget {
            filter: TargetFilter::Creature,
        }],
        activated: Vec::new(),
        triggered: Vec::new(),
    }
}

fn natures_claim() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-natures-claim"),
        name: "Nature's Claim".to_owned(),
        mana_cost: ManaCost::new(vec![ManaSymbol::Colored(Color::Green)]),
        color_identity: ColorIdentity::from_color(Color::Green),
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Instant], Vec::new()),
        power_toughness: None,
        oracle_text: "Destroy target artifact or enchantment. Its controller gains 4 life."
            .to_owned(),
        keywords: Vec::new(),
        effects: vec![EffectNode::DestroyTarget {
            filter: TargetFilter::ArtifactOrEnchantment,
        }],
        activated: Vec::new(),
        triggered: Vec::new(),
    }
}

fn terminate() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-terminate"),
        name: "Terminate".to_owned(),
        mana_cost: ManaCost::new(vec![
            ManaSymbol::Colored(Color::Black),
            ManaSymbol::Colored(Color::Red),
        ]),
        color_identity: identity_from(&[Color::Black, Color::Red]),
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Instant], Vec::new()),
        power_toughness: None,
        oracle_text: "Destroy target creature. It can't be regenerated.".to_owned(),
        keywords: Vec::new(),
        effects: vec![EffectNode::DestroyTarget {
            filter: TargetFilter::Creature,
        }],
        activated: Vec::new(),
        triggered: Vec::new(),
    }
}

fn generous_gift() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-generous-gift"),
        name: "Generous Gift".to_owned(),
        mana_cost: ManaCost::new(vec![
            ManaSymbol::Generic(2),
            ManaSymbol::Colored(Color::White),
        ]),
        color_identity: ColorIdentity::from_color(Color::White),
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Instant], Vec::new()),
        power_toughness: None,
        oracle_text:
            "Destroy target permanent. Its controller creates a 3/3 green Elephant creature token."
                .to_owned(),
        keywords: Vec::new(),
        effects: vec![EffectNode::Sequence(vec![
            EffectNode::DestroyTarget {
                filter: TargetFilter::NonlandPermanent,
            },
            EffectNode::CreateToken {
                name: "Elephant".to_owned(),
                power: 3,
                toughness: 3,
                colors: vec![Color::Green],
            },
        ])],
        activated: Vec::new(),
        triggered: Vec::new(),
    }
}

fn negate() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-negate"),
        name: "Negate".to_owned(),
        mana_cost: ManaCost::new(vec![
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(Color::Blue),
        ]),
        color_identity: ColorIdentity::from_color(Color::Blue),
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Instant], Vec::new()),
        power_toughness: None,
        oracle_text: "Counter target noncreature spell.".to_owned(),
        keywords: Vec::new(),
        effects: vec![EffectNode::CounterSpell],
        activated: Vec::new(),
        triggered: Vec::new(),
    }
}

fn arcane_denial() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-arcane-denial"),
        name: "Arcane Denial".to_owned(),
        mana_cost: ManaCost::new(vec![
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(Color::Blue),
        ]),
        color_identity: ColorIdentity::from_color(Color::Blue),
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Instant], Vec::new()),
        power_toughness: None,
        oracle_text:
            "Counter target spell. Its controller may draw up to two cards at the beginning of the next turn's upkeep. You draw a card at the beginning of the next turn's upkeep."
                .to_owned(),
        keywords: Vec::new(),
        effects: vec![EffectNode::Sequence(vec![
            EffectNode::CounterSpell,
            EffectNode::DrawCards { count: 1 },
        ])],
        activated: Vec::new(),
        triggered: Vec::new(),
    }
}

fn swan_song() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-swan-song"),
        name: "Swan Song".to_owned(),
        mana_cost: ManaCost::new(vec![ManaSymbol::Colored(Color::Blue)]),
        color_identity: ColorIdentity::from_color(Color::Blue),
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Instant], Vec::new()),
        power_toughness: None,
        oracle_text:
            "Counter target enchantment, instant, or sorcery spell. Its controller creates a 2/2 blue Bird creature token with flying."
                .to_owned(),
        keywords: Vec::new(),
        effects: vec![EffectNode::CounterSpell],
        activated: Vec::new(),
        triggered: Vec::new(),
    }
}

fn dovins_veto() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-dovins-veto"),
        name: "Dovin's Veto".to_owned(),
        mana_cost: ManaCost::new(vec![
            ManaSymbol::Colored(Color::White),
            ManaSymbol::Colored(Color::Blue),
        ]),
        color_identity: identity_from(&[Color::White, Color::Blue]),
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Instant], Vec::new()),
        power_toughness: None,
        oracle_text: "This spell can't be countered. Counter target noncreature spell.".to_owned(),
        keywords: Vec::new(),
        effects: vec![EffectNode::CounterSpell],
        activated: Vec::new(),
        triggered: Vec::new(),
    }
}

fn cyclonic_rift() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-cyclonic-rift"),
        name: "Cyclonic Rift".to_owned(),
        mana_cost: ManaCost::new(vec![
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(Color::Blue),
        ]),
        color_identity: ColorIdentity::from_color(Color::Blue),
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Instant], Vec::new()),
        power_toughness: None,
        oracle_text: "Return target nonland permanent you don't control to its owner's hand. Overload {6}{U}."
            .to_owned(),
        keywords: Vec::new(),
        effects: vec![EffectNode::DestroyAll {
            filter: TargetFilter::NonlandPermanent,
        }],
        activated: Vec::new(),
        triggered: Vec::new(),
    }
}

fn blasphemous_act() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-blasphemous-act"),
        name: "Blasphemous Act".to_owned(),
        mana_cost: ManaCost::new(vec![
            ManaSymbol::Generic(8),
            ManaSymbol::Colored(Color::Red),
        ]),
        color_identity: ColorIdentity::from_color(Color::Red),
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Sorcery], Vec::new()),
        power_toughness: None,
        oracle_text:
            "This spell costs {1} less to cast for each creature on the battlefield. Blasphemous Act deals 13 damage to each creature."
                .to_owned(),
        keywords: Vec::new(),
        effects: vec![EffectNode::DealDamage { amount: 13 }],
        activated: Vec::new(),
        triggered: Vec::new(),
    }
}

fn farewell() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-farewell"),
        name: "Farewell".to_owned(),
        mana_cost: ManaCost::new(vec![
            ManaSymbol::Generic(4),
            ManaSymbol::Colored(Color::White),
            ManaSymbol::Colored(Color::White),
        ]),
        color_identity: ColorIdentity::from_color(Color::White),
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Sorcery], Vec::new()),
        power_toughness: None,
        oracle_text:
            "Choose one or more: Exile all artifacts; Exile all creatures; Exile all enchantments; Exile all graveyards."
                .to_owned(),
        keywords: Vec::new(),
        effects: vec![EffectNode::ModalChoice {
            choose_count: 1,
            options: vec![
                EffectNode::DestroyAll {
                    filter: TargetFilter::ArtifactOrEnchantment,
                },
                EffectNode::DestroyAll {
                    filter: TargetFilter::Creature,
                },
            ],
        }],
        activated: Vec::new(),
        triggered: Vec::new(),
    }
}

fn smothering_tithe() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-smothering-tithe"),
        name: "Smothering Tithe".to_owned(),
        mana_cost: ManaCost::new(vec![
            ManaSymbol::Generic(3),
            ManaSymbol::Colored(Color::White),
        ]),
        color_identity: ColorIdentity::from_color(Color::White),
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Enchantment], Vec::new()),
        power_toughness: None,
        oracle_text:
            "Whenever an opponent draws a card, that player may pay {2}. If the player doesn't, you create a Treasure token."
                .to_owned(),
        keywords: Vec::new(),
        effects: Vec::new(),
        activated: Vec::new(),
        triggered: vec![TriggeredAbilityBlueprint {
            condition: TriggerCondition::SpellCastByOpponent,
            effect: EffectNode::TaxOrTrigger {
                generic_tax: 2,
                fallback_effect: Box::new(EffectNode::CreateToken {
                    name: "Treasure".to_owned(),
                    power: 0,
                    toughness: 0,
                    colors: Vec::new(),
                }),
            },
            oracle_text: "Opponents may pay {2} or you create a Treasure token.".to_owned(),
        }],
    }
}

fn sylvan_library() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-sylvan-library"),
        name: "Sylvan Library".to_owned(),
        mana_cost: ManaCost::new(vec![
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(Color::Green),
        ]),
        color_identity: ColorIdentity::from_color(Color::Green),
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Enchantment], Vec::new()),
        power_toughness: None,
        oracle_text:
            "At the beginning of your draw step, you may draw two additional cards. For each card chosen, pay 4 life or put it back on top of your library."
                .to_owned(),
        keywords: Vec::new(),
        effects: Vec::new(),
        activated: Vec::new(),
        triggered: vec![TriggeredAbilityBlueprint {
            condition: TriggerCondition::BeginningOfUpkeep,
            effect: EffectNode::DrawCards { count: 2 },
            oracle_text: "Draw up to two extra cards, paying 4 life per kept card.".to_owned(),
        }],
    }
}

fn phyrexian_arena() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-phyrexian-arena"),
        name: "Phyrexian Arena".to_owned(),
        mana_cost: ManaCost::new(vec![
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(Color::Black),
            ManaSymbol::Colored(Color::Black),
        ]),
        color_identity: ColorIdentity::from_color(Color::Black),
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Enchantment], Vec::new()),
        power_toughness: None,
        oracle_text: "At the beginning of your upkeep, you draw a card and you lose 1 life."
            .to_owned(),
        keywords: Vec::new(),
        effects: Vec::new(),
        activated: Vec::new(),
        triggered: vec![TriggeredAbilityBlueprint {
            condition: TriggerCondition::BeginningOfUpkeep,
            effect: EffectNode::Sequence(vec![
                EffectNode::DrawCards { count: 1 },
                EffectNode::LoseLife { amount: 1 },
            ]),
            oracle_text: "At the beginning of your upkeep, draw a card and lose 1 life.".to_owned(),
        }],
    }
}

fn propaganda() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-propaganda"),
        name: "Propaganda".to_owned(),
        mana_cost: ManaCost::new(vec![
            ManaSymbol::Generic(2),
            ManaSymbol::Colored(Color::Blue),
        ]),
        color_identity: ColorIdentity::from_color(Color::Blue),
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Enchantment], Vec::new()),
        power_toughness: None,
        oracle_text:
            "Creatures can't attack you unless their controller pays {2} for each creature they control that's attacking you."
                .to_owned(),
        keywords: Vec::new(),
        effects: Vec::new(),
        activated: Vec::new(),
        triggered: Vec::new(),
    }
}

fn reliquary_tower() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-reliquary-tower"),
        name: "Reliquary Tower".to_owned(),
        mana_cost: ManaCost::default(),
        color_identity: ColorIdentity::EMPTY,
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Land], Vec::new()),
        power_toughness: None,
        oracle_text: "You have no maximum hand size. {T}: Add {C}.".to_owned(),
        keywords: Vec::new(),
        effects: Vec::new(),
        activated: vec![ActivatedAbilityBlueprint {
            cost_mana: ManaCost::default(),
            tap_requirement: TapRequirement::Tap,
            effect: EffectNode::AddColorlessMana { amount: 1 },
            oracle_text: "{T}: Add {C}.".to_owned(),
        }],
        triggered: Vec::new(),
    }
}

fn bojuka_bog() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-bojuka-bog"),
        name: "Bojuka Bog".to_owned(),
        mana_cost: ManaCost::default(),
        color_identity: ColorIdentity::from_color(Color::Black),
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Land], Vec::new()),
        power_toughness: None,
        oracle_text:
            "Bojuka Bog enters tapped. When Bojuka Bog enters, exile target player's graveyard. {T}: Add {B}."
                .to_owned(),
        keywords: Vec::new(),
        effects: Vec::new(),
        activated: vec![ActivatedAbilityBlueprint {
            cost_mana: ManaCost::default(),
            tap_requirement: TapRequirement::Tap,
            effect: EffectNode::AddMana {
                colors: vec![Color::Black],
            },
            oracle_text: "{T}: Add {B}.".to_owned(),
        }],
        triggered: vec![TriggeredAbilityBlueprint {
            condition: TriggerCondition::EntersBattlefield,
            effect: EffectNode::ExileTarget {
                filter: TargetFilter::Player,
            },
            oracle_text: "Exile target player's graveyard.".to_owned(),
        }],
    }
}

fn ghost_quarter() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-ghost-quarter"),
        name: "Ghost Quarter".to_owned(),
        mana_cost: ManaCost::default(),
        color_identity: ColorIdentity::EMPTY,
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Land], Vec::new()),
        power_toughness: None,
        oracle_text:
            "{T}: Add {C}. {T}, Sacrifice Ghost Quarter: Destroy target land. Its controller may search their library for a basic land card."
                .to_owned(),
        keywords: Vec::new(),
        effects: Vec::new(),
        activated: vec![ActivatedAbilityBlueprint {
            cost_mana: ManaCost::default(),
            tap_requirement: TapRequirement::Tap,
            effect: EffectNode::AddColorlessMana { amount: 1 },
            oracle_text: "{T}: Add {C}.".to_owned(),
        }],
        triggered: Vec::new(),
    }
}

fn ancient_tomb() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new("mtg-ancient-tomb"),
        name: "Ancient Tomb".to_owned(),
        mana_cost: ManaCost::default(),
        color_identity: ColorIdentity::EMPTY,
        type_line: CardTypeLine::new(Vec::new(), vec![CardType::Land], Vec::new()),
        power_toughness: None,
        oracle_text: "{T}: Add {C}{C}. Ancient Tomb deals 2 damage to you.".to_owned(),
        keywords: Vec::new(),
        effects: Vec::new(),
        activated: vec![ActivatedAbilityBlueprint {
            cost_mana: ManaCost::default(),
            tap_requirement: TapRequirement::Tap,
            effect: EffectNode::Sequence(vec![
                EffectNode::AddColorlessMana { amount: 2 },
                EffectNode::LoseLife { amount: 2 },
            ]),
            oracle_text: "{T}: Add {C}{C}. Ancient Tomb deals 2 damage to you.".to_owned(),
        }],
        triggered: Vec::new(),
    }
}

fn serra_angel() -> CardBlueprint {
    keyword_creature(
        "mtg-serra-angel",
        "Serra Angel",
        vec![
            ManaSymbol::Generic(3),
            ManaSymbol::Colored(Color::White),
            ManaSymbol::Colored(Color::White),
        ],
        &[Color::White],
        Vec::new(),
        &["Angel"],
        (4, 4),
        &["Flying", "Vigilance"],
        "Flying, vigilance.",
    )
}

fn baneslayer_angel() -> CardBlueprint {
    keyword_creature(
        "mtg-baneslayer-angel",
        "Baneslayer Angel",
        vec![
            ManaSymbol::Generic(3),
            ManaSymbol::Colored(Color::White),
            ManaSymbol::Colored(Color::White),
        ],
        &[Color::White],
        Vec::new(),
        &["Angel"],
        (5, 5),
        &["Flying", "First Strike", "Lifelink"],
        "Flying, first strike, lifelink, protection from Demons and from Dragons.",
    )
}

fn swiftblade_vindicator() -> CardBlueprint {
    keyword_creature(
        "mtg-swiftblade-vindicator",
        "Swiftblade Vindicator",
        vec![
            ManaSymbol::Colored(Color::Red),
            ManaSymbol::Colored(Color::White),
        ],
        &[Color::Red, Color::White],
        Vec::new(),
        &["Human", "Soldier"],
        (1, 1),
        &["Double Strike", "Vigilance", "Trample"],
        "Double strike, vigilance, trample.",
    )
}

fn questing_beast() -> CardBlueprint {
    keyword_creature(
        "mtg-questing-beast",
        "Questing Beast",
        vec![
            ManaSymbol::Generic(2),
            ManaSymbol::Colored(Color::Green),
            ManaSymbol::Colored(Color::Green),
        ],
        &[Color::Green],
        vec![Supertype::Legendary],
        &["Beast"],
        (4, 4),
        &["Vigilance", "Deathtouch", "Haste"],
        "Vigilance, deathtouch, haste. Combat damage dealt by creatures you control can't be prevented.",
    )
}

fn baleful_strix() -> CardBlueprint {
    keyword_creature(
        "mtg-baleful-strix",
        "Baleful Strix",
        vec![
            ManaSymbol::Colored(Color::Blue),
            ManaSymbol::Colored(Color::Black),
        ],
        &[Color::Blue, Color::Black],
        Vec::new(),
        &["Bird"],
        (1, 1),
        &["Flying", "Deathtouch"],
        "Flying, deathtouch. When Baleful Strix enters, draw a card.",
    )
}

fn vampire_nighthawk() -> CardBlueprint {
    keyword_creature(
        "mtg-vampire-nighthawk",
        "Vampire Nighthawk",
        vec![
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(Color::Black),
            ManaSymbol::Colored(Color::Black),
        ],
        &[Color::Black],
        Vec::new(),
        &["Vampire", "Shaman"],
        (2, 3),
        &["Flying", "Deathtouch", "Lifelink"],
        "Flying, deathtouch, lifelink.",
    )
}

fn elder_gargaroth() -> CardBlueprint {
    keyword_creature(
        "mtg-elder-gargaroth",
        "Elder Gargaroth",
        vec![
            ManaSymbol::Generic(3),
            ManaSymbol::Colored(Color::Green),
            ManaSymbol::Colored(Color::Green),
        ],
        &[Color::Green],
        Vec::new(),
        &["Beast"],
        (6, 6),
        &["Vigilance", "Reach", "Trample"],
        "Vigilance, reach, trample. Whenever Elder Gargaroth attacks or blocks, choose one: create a 3/3 Beast token, gain 3 life, or draw a card.",
    )
}

fn giant_spider() -> CardBlueprint {
    keyword_creature(
        "mtg-giant-spider",
        "Giant Spider",
        vec![ManaSymbol::Generic(3), ManaSymbol::Colored(Color::Green)],
        &[Color::Green],
        Vec::new(),
        &["Spider"],
        (2, 4),
        &["Reach"],
        "Reach.",
    )
}

fn goblin_guide() -> CardBlueprint {
    keyword_creature(
        "mtg-goblin-guide",
        "Goblin Guide",
        vec![ManaSymbol::Colored(Color::Red)],
        &[Color::Red],
        Vec::new(),
        &["Goblin", "Scout"],
        (2, 2),
        &["Haste"],
        "Haste. Whenever Goblin Guide attacks, defending player reveals the top card of their library.",
    )
}

fn lathril_blade_of_the_elves() -> CardBlueprint {
    keyword_creature(
        "mtg-lathril-blade-of-the-elves",
        "Lathril, Blade of the Elves",
        vec![
            ManaSymbol::Generic(2),
            ManaSymbol::Colored(Color::Black),
            ManaSymbol::Colored(Color::Green),
        ],
        &[Color::Black, Color::Green],
        vec![Supertype::Legendary],
        &["Elf", "Noble"],
        (2, 3),
        &["Menace"],
        "Menace. Whenever Lathril deals combat damage to a player, create that many 1/1 green Elf Warrior creature tokens.",
    )
}

fn carnage_tyrant() -> CardBlueprint {
    keyword_creature(
        "mtg-carnage-tyrant",
        "Carnage Tyrant",
        vec![
            ManaSymbol::Generic(4),
            ManaSymbol::Colored(Color::Green),
            ManaSymbol::Colored(Color::Green),
        ],
        &[Color::Green],
        Vec::new(),
        &["Dinosaur"],
        (7, 6),
        &["Trample", "Hexproof"],
        "This spell can't be countered. Trample, hexproof.",
    )
}

fn raffine_scheming_seer() -> CardBlueprint {
    keyword_creature(
        "mtg-raffine-scheming-seer",
        "Raffine, Scheming Seer",
        vec![
            ManaSymbol::Colored(Color::White),
            ManaSymbol::Colored(Color::Blue),
            ManaSymbol::Colored(Color::Black),
        ],
        &[Color::White, Color::Blue, Color::Black],
        vec![Supertype::Legendary],
        &["Sphinx", "Demon"],
        (1, 4),
        &["Flying", "Ward"],
        "Flying, ward {1}. Whenever you attack, target attacking creature connives X.",
    )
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
