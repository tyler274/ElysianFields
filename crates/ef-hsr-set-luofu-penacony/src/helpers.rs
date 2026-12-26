//! Shared authoring helpers for constructing validated `CardBlueprint` entries.

use ef_design_workbench::{AbilitySpec, CardBlueprint, CardSupertype, CardType};
use ef_hsr_sets::{CardRarity, ElementalType, PathIdentity};
use ef_mtg_rules::{CardDefId, Color, ColorIdentity, CommanderLegality, ManaCost, ManaSymbol};

/// Combines MTG colors into a single [`ColorIdentity`] bitmask.
pub(crate) fn id_of(colors: &[Color]) -> ColorIdentity {
    colors.iter().copied().fold(ColorIdentity::EMPTY, |acc, c| {
        acc.union(ColorIdentity::from_color(c))
    })
}

/// Builds a [`ManaCost`] from optional generic mana plus colored pips.
pub(crate) fn mana_cost(generic: u32, colors: &[Color]) -> ManaCost {
    let mut symbols = Vec::with_capacity(colors.len() + usize::from(generic > 0));
    if generic > 0 {
        symbols.push(ManaSymbol::Generic(generic));
    }
    for &c in colors {
        symbols.push(ManaSymbol::Colored(c));
    }
    ManaCost::new(symbols)
}

/// Concise owned seed converted into a [`CardBlueprint`].
pub(crate) struct BlueprintSeed {
    pub collector_number: &'static str,
    pub card_id: &'static str,
    pub name: &'static str,
    pub cost: ManaCost,
    pub color_identity: ColorIdentity,
    pub supertypes: &'static [CardSupertype],
    pub card_types: &'static [CardType],
    pub subtypes: &'static [&'static str],
    pub rarity: CardRarity,
    pub power_toughness: Option<(i32, i32)>,
    pub keywords: &'static [&'static str],
    pub abilities: Vec<AbilitySpec>,
    pub rules_text: &'static str,
    pub flavor_text: &'static str,
    pub art_prompt: &'static str,
    pub summon_vfx_cue_id: Option<&'static str>,
    pub path_tag: Option<PathIdentity>,
    pub element_tag: Option<ElementalType>,
    pub commander_legality: CommanderLegality,
    pub min_spoiler_book: u8,
}

impl BlueprintSeed {
    pub(crate) fn build(self) -> CardBlueprint {
        let (power, toughness) = match self.power_toughness {
            Some((p, t)) => (Some(p), Some(t)),
            None => (None, None),
        };
        CardBlueprint {
            collector_number: self.collector_number.to_owned(),
            card_id: CardDefId::new(self.card_id),
            name: self.name.to_owned(),
            mana_cost: self.cost,
            color_identity: self.color_identity,
            supertypes: self.supertypes.to_vec(),
            card_types: self.card_types.to_vec(),
            subtypes: self.subtypes.iter().map(|s| (*s).to_owned()).collect(),
            rarity: self.rarity,
            power,
            toughness,
            loyalty: None,
            keywords: self.keywords.iter().map(|s| (*s).to_owned()).collect(),
            abilities: self.abilities,
            rules_text: self.rules_text.to_owned(),
            flavor_text: self.flavor_text.to_owned(),
            art_prompt: self.art_prompt.to_owned(),
            summon_vfx_cue_id: self.summon_vfx_cue_id.map(str::to_owned),
            path_tag: self.path_tag,
            element_tag: self.element_tag,
            commander_legality: self.commander_legality,
            rule0_custom: false,
            min_spoiler_book: Some(self.min_spoiler_book),
        }
    }
}
