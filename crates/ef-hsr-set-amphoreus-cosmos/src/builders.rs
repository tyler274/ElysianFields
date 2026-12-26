//! Internal helper constructors for concise, collision-free card authoring.

use ef_design_workbench::{AbilitySpec, CardBlueprint, CardSupertype, CardType, PreconCardSlot};
use ef_hsr_sets::{CardRarity, ElementalType, PathIdentity};
use ef_mtg_rules::{CardDefId, Color, ColorIdentity, CommanderLegality, ManaCost, ManaSymbol};

pub(crate) fn id_of(colors: &[Color]) -> ColorIdentity {
    colors.iter().copied().fold(ColorIdentity::EMPTY, |acc, c| {
        acc.union(ColorIdentity::from_color(c))
    })
}

pub(crate) fn mana(generic: u32, colors: &[Color]) -> ManaCost {
    let mut symbols = Vec::with_capacity(colors.len() + usize::from(generic > 0));
    if generic > 0 {
        symbols.push(ManaSymbol::Generic(generic));
    }
    for &c in colors {
        symbols.push(ManaSymbol::Colored(c));
    }
    ManaCost::new(symbols)
}

pub(crate) struct CardSpec<'a> {
    pub collector_number: &'a str,
    pub card_id: &'a str,
    pub name: &'a str,
    pub generic: u32,
    pub colors: &'a [Color],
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
    pub min_book: u8,
}

pub(crate) fn build_card(spec: CardSpec<'_>) -> CardBlueprint {
    let (power, toughness) = match spec.stats {
        Some((p, t)) => (Some(p), Some(t)),
        None => (None, None),
    };
    CardBlueprint {
        collector_number: spec.collector_number.to_owned(),
        card_id: CardDefId::new(spec.card_id),
        name: spec.name.to_owned(),
        mana_cost: mana(spec.generic, spec.colors),
        color_identity: id_of(spec.colors),
        supertypes: spec.supertypes.to_vec(),
        card_types: spec.card_types.to_vec(),
        subtypes: spec.subtypes.iter().map(|s| (*s).to_owned()).collect(),
        rarity: spec.rarity,
        power,
        toughness,
        loyalty: None,
        keywords: spec.keywords.iter().map(|s| (*s).to_owned()).collect(),
        abilities: spec.abilities,
        rules_text: spec.rules_text.to_owned(),
        flavor_text: spec.flavor_text.to_owned(),
        art_prompt: spec.art_prompt.to_owned(),
        summon_vfx_cue_id: spec.vfx_cue.map(str::to_owned),
        path_tag: spec.path,
        element_tag: spec.element,
        commander_legality: spec.commander,
        rule0_custom: false,
        min_spoiler_book: Some(spec.min_book),
    }
}

pub(crate) fn standard_commander_staples_and_lands(
    pack_cards: &[CardBlueprint],
    set_code: &str,
    skip_collector_number: &str,
) -> Vec<PreconCardSlot> {
    let mut mainboard = Vec::with_capacity(pack_cards.len() + 17);
    for card in pack_cards {
        if card.collector_number != skip_collector_number {
            mainboard.push(PreconCardSlot::with_printing(
                1,
                card.name.clone(),
                set_code,
                card.collector_number.clone(),
            ));
        }
    }

    for staple in [
        "Sol Ring",
        "Arcane Signet",
        "Command Tower",
        "Swords to Plowshares",
        "Path to Exile",
        "Counterspell",
        "Brainstorm",
        "Lightning Bolt",
        "Dark Ritual",
        "Llanowar Elves",
        "Elvish Mystic",
        "Rhystic Study",
    ] {
        mainboard.push(PreconCardSlot::new(1, staple));
    }

    // 27 pack cards + 12 staples + 60 basics = 99 mainboard (+ 1 commander = 100 total).
    for basic in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
        mainboard.push(PreconCardSlot::new(12, basic));
    }

    mainboard
}
