//! Small pure helpers for constructing validated `ef-design-workbench` blueprints.

use ef_design_workbench::{AbilitySpec, CardBlueprint, CardSupertype, CardType};
use ef_hsr_sets::{CardRarity, ElementalType, PathIdentity};
use ef_mtg_rules::{CardDefId, Color, ColorIdentity, CommanderLegality, ManaCost, ManaSymbol};

/// Combines MTG colors into a bitmask [`ColorIdentity`].
pub(crate) fn id_of(colors: &[Color]) -> ColorIdentity {
    colors.iter().copied().fold(ColorIdentity::EMPTY, |acc, c| {
        acc.union(ColorIdentity::from_color(c))
    })
}

/// Builds a [`ManaCost`] from generic mana and colored mana symbols.
pub(crate) fn cost(generic: u32, colors: &[Color]) -> ManaCost {
    let mut symbols = Vec::with_capacity(colors.len() + usize::from(generic > 0));
    if generic > 0 {
        symbols.push(ManaSymbol::Generic(generic));
    }
    for &c in colors {
        symbols.push(ManaSymbol::Colored(c));
    }
    ManaCost::new(symbols)
}

/// Ergonomic internal seed for authoring readable, collision-free card blueprints.
pub(crate) struct CardSeed<'a> {
    pub num: &'a str,
    pub id: &'a str,
    pub name: &'a str,
    pub mana_cost: ManaCost,
    pub color_identity: ColorIdentity,
    pub supertypes: &'a [CardSupertype],
    pub card_types: &'a [CardType],
    pub subtypes: &'a [&'a str],
    pub rarity: CardRarity,
    pub stats: Option<(i32, i32)>,
    pub keywords: &'a [&'a str],
    pub abilities: Vec<AbilitySpec>,
    pub rules_text: &'a str,
    pub flavor_text: &'a str,
    pub art_prompt: &'a str,
    pub vfx_cue: Option<&'a str>,
    pub path: Option<PathIdentity>,
    pub element: Option<ElementalType>,
    pub commander: CommanderLegality,
}

impl CardSeed<'_> {
    pub(crate) fn build(self) -> CardBlueprint {
        CardBlueprint {
            collector_number: self.num.to_owned(),
            card_id: CardDefId::new(self.id),
            name: self.name.to_owned(),
            mana_cost: self.mana_cost,
            color_identity: self.color_identity,
            supertypes: self.supertypes.to_vec(),
            card_types: self.card_types.to_vec(),
            subtypes: self.subtypes.iter().map(|&s| s.to_owned()).collect(),
            rarity: self.rarity,
            power: self.stats.map(|(p, _)| p),
            toughness: self.stats.map(|(_, t)| t),
            loyalty: None,
            keywords: self.keywords.iter().map(|&k| k.to_owned()).collect(),
            abilities: self.abilities,
            rules_text: self.rules_text.to_owned(),
            flavor_text: self.flavor_text.to_owned(),
            art_prompt: self.art_prompt.to_owned(),
            summon_vfx_cue_id: self.vfx_cue.map(str::to_owned),
            path_tag: self.path,
            element_tag: self.element,
            commander_legality: self.commander,
            rule0_custom: false,
            min_spoiler_book: Some(1),
        }
    }
}
