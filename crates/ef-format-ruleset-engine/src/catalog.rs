//! Extended offline card catalog combining HSR planetary cards with iconic MTG cards.

use std::borrow::Cow;
use std::collections::BTreeMap;

use ef_mtg_deckbuilder::{CardCatalogSnapshot, CatalogCardEntry, LandKind, Rarity};
use ef_mtg_rules::{CardDefId, Color, ColorIdentity, CommanderLegality};

use crate::formats::normalize_card_name;

struct CardSeed<'a> {
    id: &'a str,
    name: &'a str,
    set_code: &'a str,
    colors: &'a [Color],
    mana_value: u32,
    rarity: Rarity,
    type_line: &'a str,
    oracle_text: &'a str,
    land_kind: LandKind,
    is_legendary: bool,
    commander_legality: CommanderLegality,
}

fn build_identity(colors: &[Color]) -> ColorIdentity {
    colors.iter().copied().fold(ColorIdentity::EMPTY, |acc, c| {
        acc.union(ColorIdentity::from_color(c))
    })
}

fn make_entry(seed: CardSeed<'_>) -> CatalogCardEntry {
    let cid = build_identity(seed.colors);
    let mut color_pips = BTreeMap::new();
    for &c in seed.colors {
        color_pips.insert(c, 1);
    }
    CatalogCardEntry {
        id: CardDefId::new(seed.id),
        name: seed.name.to_owned(),
        set_code: seed.set_code.to_owned(),
        collector_number: None,
        color_identity: cid,
        colors: cid,
        mana_value: seed.mana_value,
        color_pips,
        rarity: seed.rarity,
        type_line: seed.type_line.to_owned(),
        oracle_text: seed.oracle_text.to_owned(),
        path_tag: None,
        land_kind: seed.land_kind,
        is_legendary: seed.is_legendary,
        commander_legality: seed.commander_legality,
    }
}

/// Returns hybrid color pairs associated with a card when `hybrid_counts_as_either_color` is active.
///
/// Each pair represents a hybrid pip `(A, B)` whose requirement is satisfied if the commander
/// color identity contains either `A` or `B`.
#[must_use]
pub fn hybrid_pairs_for_card(entry: &CatalogCardEntry) -> Vec<(Color, Color)> {
    let lower = normalize_card_name(&entry.name);
    match lower.as_str() {
        "kitchen finks" => vec![(Color::Green, Color::White)],
        "manamorphose" => vec![(Color::Red, Color::Green)],
        "lurrus of the dream-den" => vec![(Color::White, Color::Black)],
        "ashiok, dream render" => vec![(Color::Blue, Color::Black)],
        "vexing shusher" => vec![(Color::Red, Color::Green)],
        "lutri, the spellchaser" => vec![(Color::Blue, Color::Red)],
        "yorion, sky nomad" => vec![(Color::White, Color::Blue)],
        "figure of destiny" => vec![(Color::Red, Color::White)],
        _ => parse_hybrid_markers(&entry.oracle_text),
    }
}

/// Extracts explicit `[hybrid:X/Y]` markers from oracle text if present.
fn parse_hybrid_markers(oracle_text: &str) -> Vec<(Color, Color)> {
    let mut pairs = Vec::new();
    let tag = "[hybrid:";
    let mut rest = oracle_text;
    while let Some(pos) = rest.find(tag) {
        let after = &rest[pos + tag.len()..];
        let Some(end) = after.find(']') else {
            break;
        };
        let body = &after[..end];
        if let Some((a, b)) = body.split_once('/')
            && let (Some(ca), Some(cb)) = (parse_color_code(a), parse_color_code(b))
        {
            pairs.push((ca, cb));
        }
        rest = &after[end + 1..];
    }
    pairs
}

fn parse_color_code(raw: &str) -> Option<Color> {
    match raw.trim().to_ascii_uppercase().as_str() {
        "W" => Some(Color::White),
        "U" => Some(Color::Blue),
        "B" => Some(Color::Black),
        "R" => Some(Color::Red),
        "G" => Some(Color::Green),
        _ => None,
    }
}

/// Returns `true` if `entry`'s color identity fits within `commander_identity`,
/// optionally allowing hybrid mana pairs to match if either color is present.
#[must_use]
pub fn matches_color_identity(
    entry: &CatalogCardEntry,
    commander_identity: ColorIdentity,
    hybrid_counts_as_either_color: bool,
) -> bool {
    if entry.color_identity.is_subset_of(commander_identity) {
        return true;
    }
    if !hybrid_counts_as_either_color {
        return false;
    }
    let pairs = hybrid_pairs_for_card(entry);
    if pairs.is_empty() {
        return false;
    }
    // Every hybrid pair must have at least one color inside commander_identity,
    // and any color in entry.color_identity that is NOT covered by a hybrid pair
    // must strictly be inside commander_identity.
    let mut covered_bits = 0u8;
    for (a, b) in pairs {
        if !commander_identity.contains(a) && !commander_identity.contains(b) {
            return false;
        }
        covered_bits |= a.bit() | b.bit();
    }
    let uncovered = entry.color_identity.bits() & !covered_bits;
    (uncovered & !commander_identity.bits()) == 0
}

fn iconic_mtg_cards() -> Vec<CatalogCardEntry> {
    vec![
        // Basic lands
        make_entry(CardSeed {
            id: "mtg-plains",
            name: "Plains",
            set_code: "FDN",
            colors: &[],
            mana_value: 0,
            rarity: Rarity::Common,
            type_line: "Basic Land - Plains",
            oracle_text: "({T}: Add {W}.)",
            land_kind: LandKind::BasicLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-island",
            name: "Island",
            set_code: "FDN",
            colors: &[],
            mana_value: 0,
            rarity: Rarity::Common,
            type_line: "Basic Land - Island",
            oracle_text: "({T}: Add {U}.)",
            land_kind: LandKind::BasicLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-swamp",
            name: "Swamp",
            set_code: "FDN",
            colors: &[],
            mana_value: 0,
            rarity: Rarity::Common,
            type_line: "Basic Land - Swamp",
            oracle_text: "({T}: Add {B}.)",
            land_kind: LandKind::BasicLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-mountain",
            name: "Mountain",
            set_code: "FDN",
            colors: &[],
            mana_value: 0,
            rarity: Rarity::Common,
            type_line: "Basic Land - Mountain",
            oracle_text: "({T}: Add {R}.)",
            land_kind: LandKind::BasicLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-forest",
            name: "Forest",
            set_code: "FDN",
            colors: &[],
            mana_value: 0,
            rarity: Rarity::Common,
            type_line: "Basic Land - Forest",
            oracle_text: "({T}: Add {G}.)",
            land_kind: LandKind::BasicLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-wastes",
            name: "Wastes",
            set_code: "OGW",
            colors: &[],
            mana_value: 0,
            rarity: Rarity::Common,
            type_line: "Basic Land",
            oracle_text: "({T}: Add {C}.)",
            land_kind: LandKind::BasicLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        // Power Nine & iconic banned/restricted artifacts/spells
        make_entry(CardSeed {
            id: "mtg-black-lotus",
            name: "Black Lotus",
            set_code: "LEA",
            colors: &[],
            mana_value: 0,
            rarity: Rarity::Rare,
            type_line: "Artifact",
            oracle_text: "{T}, Sacrifice Black Lotus: Add three mana of any one color.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-mox-pearl",
            name: "Mox Pearl",
            set_code: "LEA",
            colors: &[],
            mana_value: 0,
            rarity: Rarity::Rare,
            type_line: "Artifact",
            oracle_text: "{T}: Add {W}.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-mox-sapphire",
            name: "Mox Sapphire",
            set_code: "LEA",
            colors: &[],
            mana_value: 0,
            rarity: Rarity::Rare,
            type_line: "Artifact",
            oracle_text: "{T}: Add {U}.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-mox-jet",
            name: "Mox Jet",
            set_code: "LEA",
            colors: &[],
            mana_value: 0,
            rarity: Rarity::Rare,
            type_line: "Artifact",
            oracle_text: "{T}: Add {B}.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-mox-ruby",
            name: "Mox Ruby",
            set_code: "LEA",
            colors: &[],
            mana_value: 0,
            rarity: Rarity::Rare,
            type_line: "Artifact",
            oracle_text: "{T}: Add {R}.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-mox-emerald",
            name: "Mox Emerald",
            set_code: "LEA",
            colors: &[],
            mana_value: 0,
            rarity: Rarity::Rare,
            type_line: "Artifact",
            oracle_text: "{T}: Add {G}.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-ancestral-recall",
            name: "Ancestral Recall",
            set_code: "LEA",
            colors: &[Color::Blue],
            mana_value: 1,
            rarity: Rarity::Rare,
            type_line: "Instant",
            oracle_text: "Target player draws three cards.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-time-walk",
            name: "Time Walk",
            set_code: "LEA",
            colors: &[Color::Blue],
            mana_value: 2,
            rarity: Rarity::Rare,
            type_line: "Sorcery",
            oracle_text: "Take an extra turn after this one.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-sol-ring",
            name: "Sol Ring",
            set_code: "CMM",
            colors: &[],
            mana_value: 1,
            rarity: Rarity::Uncommon,
            type_line: "Artifact",
            oracle_text: "{T}: Add {C}{C}.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-mana-crypt",
            name: "Mana Crypt",
            set_code: "2XM",
            colors: &[],
            mana_value: 0,
            rarity: Rarity::Mythic,
            type_line: "Artifact",
            oracle_text: "At the beginning of your upkeep, flip a coin. {T}: Add {C}{C}.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-jeweled-lotus",
            name: "Jeweled Lotus",
            set_code: "CMM",
            colors: &[],
            mana_value: 0,
            rarity: Rarity::Mythic,
            type_line: "Artifact",
            oracle_text: "{T}, Sacrifice Jeweled Lotus: Add three mana of any one color for your commander.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-dockside",
            name: "Dockside Extortionist",
            set_code: "2X2",
            colors: &[Color::Red],
            mana_value: 2,
            rarity: Rarity::Mythic,
            type_line: "Creature - Goblin Pirate",
            oracle_text: "When Dockside Extortionist enters, create X Treasure tokens.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-nadu",
            name: "Nadu, Winged Wisdom",
            set_code: "MH3",
            colors: &[Color::Green, Color::Blue],
            mana_value: 3,
            rarity: Rarity::Rare,
            type_line: "Legendary Creature - Bird Wizard",
            oracle_text: "Flying. Whenever a creature becomes the target of a spell or ability, reveal the top card.",
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::Single,
        }),
        make_entry(CardSeed {
            id: "mtg-prophet-of-kruphix",
            name: "Prophet of Kruphix",
            set_code: "THS",
            colors: &[Color::Green, Color::Blue],
            mana_value: 5,
            rarity: Rarity::Rare,
            type_line: "Creature - Human Wizard",
            oracle_text: "Untap all creatures and lands you control during each other player's untap step.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-tolarian-academy",
            name: "Tolarian Academy",
            set_code: "USG",
            colors: &[Color::Blue],
            mana_value: 0,
            rarity: Rarity::Rare,
            type_line: "Legendary Land",
            oracle_text: "{T}: Add {U} for each artifact you control.",
            land_kind: LandKind::NonBasicLand,
            is_legendary: true,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-emrakul",
            name: "Emrakul, the Aeons Torn",
            set_code: "ROE",
            colors: &[],
            mana_value: 15,
            rarity: Rarity::Mythic,
            type_line: "Legendary Creature - Eldrazi",
            oracle_text: "Flying, protection from spells that are one or more colors, annihilator 6.",
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::Single,
        }),
        make_entry(CardSeed {
            id: "mtg-oko",
            name: "Oko, Thief of Crowns",
            set_code: "ELD",
            colors: &[Color::Green, Color::Blue],
            mana_value: 3,
            rarity: Rarity::Mythic,
            type_line: "Legendary Planeswalker - Oko",
            oracle_text: "+1: Target artifact or creature loses all abilities and becomes a 3/3 Elk.",
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-hogaak",
            name: "Hogaak, Arisen Necropolis",
            set_code: "MH1",
            colors: &[Color::Black, Color::Green],
            mana_value: 7,
            rarity: Rarity::Rare,
            type_line: "Legendary Creature - Avatar",
            oracle_text: "Convoke, delve, trample.",
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::Single,
        }),
        // Legal staples across rarities & formats
        make_entry(CardSeed {
            id: "mtg-lightning-bolt",
            name: "Lightning Bolt",
            set_code: "STA",
            colors: &[Color::Red],
            mana_value: 1,
            rarity: Rarity::Common,
            type_line: "Instant",
            oracle_text: "Lightning Bolt deals 3 damage to any target.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-counterspell",
            name: "Counterspell",
            set_code: "MH2",
            colors: &[Color::Blue],
            mana_value: 2,
            rarity: Rarity::Common,
            type_line: "Instant",
            oracle_text: "Counter target spell.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-brainstorm",
            name: "Brainstorm",
            set_code: "STA",
            colors: &[Color::Blue],
            mana_value: 1,
            rarity: Rarity::Common,
            type_line: "Instant",
            oracle_text: "Draw three cards, then put two cards from your hand on top of your library.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-llanowar-elves",
            name: "Llanowar Elves",
            set_code: "FDN",
            colors: &[Color::Green],
            mana_value: 1,
            rarity: Rarity::Common,
            type_line: "Creature - Elf Druid",
            oracle_text: "{T}: Add {G}.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-elvish-mystic",
            name: "Elvish Mystic",
            set_code: "M14",
            colors: &[Color::Green],
            mana_value: 1,
            rarity: Rarity::Common,
            type_line: "Creature - Elf Druid",
            oracle_text: "{T}: Add {G}.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-dark-ritual",
            name: "Dark Ritual",
            set_code: "STA",
            colors: &[Color::Black],
            mana_value: 1,
            rarity: Rarity::Common,
            type_line: "Instant",
            oracle_text: "Add {B}{B}{B}.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-swords-to-plowshares",
            name: "Swords to Plowshares",
            set_code: "CMM",
            colors: &[Color::White],
            mana_value: 1,
            rarity: Rarity::Uncommon,
            type_line: "Instant",
            oracle_text: "Exile target creature. Its controller gains life equal to its power.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-path-to-exile",
            name: "Path to Exile",
            set_code: "CMM",
            colors: &[Color::White],
            mana_value: 1,
            rarity: Rarity::Uncommon,
            type_line: "Instant",
            oracle_text: "Exile target creature. Its controller may search for a basic land.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-command-tower",
            name: "Command Tower",
            set_code: "CMM",
            colors: &[],
            mana_value: 0,
            rarity: Rarity::Common,
            type_line: "Land",
            oracle_text: "{T}: Add one mana of any color in your commander's color identity.",
            land_kind: LandKind::NonBasicLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-arcane-signet",
            name: "Arcane Signet",
            set_code: "CMM",
            colors: &[],
            mana_value: 2,
            rarity: Rarity::Common,
            type_line: "Artifact",
            oracle_text: "{T}: Add one mana of any color in your commander's color identity.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-rhystic-study",
            name: "Rhystic Study",
            set_code: "WOT",
            colors: &[Color::Blue],
            mana_value: 3,
            rarity: Rarity::Rare,
            type_line: "Enchantment",
            oracle_text: "Whenever an opponent casts a spell, you may draw a card unless they pay {1}.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-serra-angel",
            name: "Serra Angel",
            set_code: "FDN",
            colors: &[Color::White],
            mana_value: 5,
            rarity: Rarity::Uncommon,
            type_line: "Creature - Angel",
            oracle_text: "Flying, vigilance.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-gray-merchant",
            name: "Gray Merchant of Asphodel",
            set_code: "THB",
            colors: &[Color::Black],
            mana_value: 5,
            rarity: Rarity::Common,
            type_line: "Creature - Zombie",
            oracle_text: "When Gray Merchant enters, each opponent loses X life equal to devotion to black.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-colossal-dreadmaw",
            name: "Colossal Dreadmaw",
            set_code: "M21",
            colors: &[Color::Green],
            mana_value: 6,
            rarity: Rarity::Common,
            type_line: "Creature - Dinosaur",
            oracle_text: "Trample.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-monastery-swiftspear",
            name: "Monastery Swiftspear",
            set_code: "BRO",
            colors: &[Color::Red],
            mana_value: 1,
            rarity: Rarity::Common,
            type_line: "Creature - Human Monk",
            oracle_text: "Haste, prowess.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        // Commanders & uncommon PDH commanders
        make_entry(CardSeed {
            id: "mtg-atraxa",
            name: "Atraxa, Praetors' Voice",
            set_code: "2XM",
            colors: &[Color::White, Color::Blue, Color::Black, Color::Green],
            mana_value: 4,
            rarity: Rarity::Mythic,
            type_line: "Legendary Creature - Phyrexian Angel Horror",
            oracle_text: "Flying, vigilance, deathtouch, lifelink. Proliferate at your end step.",
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::Single,
        }),
        make_entry(CardSeed {
            id: "mtg-urza",
            name: "Urza, Lord High Artificer",
            set_code: "MH1",
            colors: &[Color::Blue],
            mana_value: 4,
            rarity: Rarity::Mythic,
            type_line: "Legendary Creature - Human Artificer",
            oracle_text: "Tap an untapped artifact you control: Add {U}.",
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::Single,
        }),
        make_entry(CardSeed {
            id: "mtg-alesha",
            name: "Alesha, Who Smiles at Death",
            set_code: "FRF",
            colors: &[Color::Red, Color::White, Color::Black],
            mana_value: 3,
            rarity: Rarity::Rare,
            type_line: "Legendary Creature - Human Warrior",
            oracle_text: "First strike. Pay {W/B}{W/B} when attacking to return power 2 or less.",
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::Single,
        }),
        make_entry(CardSeed {
            id: "mtg-tetsuko",
            name: "Tetsuko Umezawa, Fugitive",
            set_code: "DOM",
            colors: &[Color::Blue],
            mana_value: 2,
            rarity: Rarity::Uncommon,
            type_line: "Legendary Creature - Human Rogue",
            oracle_text: "Creatures you control with power or toughness 1 or less can't be blocked.",
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::Single,
        }),
        make_entry(CardSeed {
            id: "mtg-syr-konrad",
            name: "Syr Konrad, the Grim",
            set_code: "ELD",
            colors: &[Color::Black],
            mana_value: 5,
            rarity: Rarity::Uncommon,
            type_line: "Legendary Creature - Human Knight",
            oracle_text: "Whenever another creature dies or leaves a graveyard, deal 1 damage to each opponent.",
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::Single,
        }),
        make_entry(CardSeed {
            id: "mtg-tarmogoyf",
            name: "Tarmogoyf",
            set_code: "TSR",
            colors: &[Color::Green],
            mana_value: 2,
            rarity: Rarity::Mythic,
            type_line: "Creature - Lhurgoyf",
            oracle_text: "Power equals card types in all graveyards.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        // Planeswalkers for Oathbreaker / Brawl / Rule-0
        make_entry(CardSeed {
            id: "mtg-jace-tms",
            name: "Jace, the Mind Sculptor",
            set_code: "2XM",
            colors: &[Color::Blue],
            mana_value: 4,
            rarity: Rarity::Mythic,
            type_line: "Legendary Planeswalker - Jace",
            oracle_text: "0: Brainstorm. +2: Fate seal. -1: Unsummon. -12: Exile library.",
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-liliana-veil",
            name: "Liliana of the Veil",
            set_code: "DMU",
            colors: &[Color::Black],
            mana_value: 3,
            rarity: Rarity::Mythic,
            type_line: "Legendary Planeswalker - Liliana",
            oracle_text: "+1: Each player discards a card. -2: Target player sacrifices a creature.",
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-chandra-tod",
            name: "Chandra, Torch of Defiance",
            set_code: "CMM",
            colors: &[Color::Red],
            mana_value: 4,
            rarity: Rarity::Mythic,
            type_line: "Legendary Planeswalker - Chandra",
            oracle_text: "+1: Exile top card or add {R}{R}. -3: Deal 4 damage to target creature.",
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::NotEligible,
        }),
        // Hybrid cards for hybrid_counts_as_either_color Rule-0
        make_entry(CardSeed {
            id: "mtg-kitchen-finks",
            name: "Kitchen Finks",
            set_code: "UMA",
            colors: &[Color::Green, Color::White],
            mana_value: 3,
            rarity: Rarity::Uncommon,
            type_line: "Creature - Ouphe",
            oracle_text: "When Kitchen Finks enters, gain 2 life. Persist. [hybrid:G/W]",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-manamorphose",
            name: "Manamorphose",
            set_code: "2XM",
            colors: &[Color::Red, Color::Green],
            mana_value: 2,
            rarity: Rarity::Uncommon,
            type_line: "Instant",
            oracle_text: "Add two mana in any combination of colors. Draw a card. [hybrid:R/G]",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_entry(CardSeed {
            id: "mtg-ashiok-dream-render",
            name: "Ashiok, Dream Render",
            set_code: "WAR",
            colors: &[Color::Blue, Color::Black],
            mana_value: 3,
            rarity: Rarity::Uncommon,
            type_line: "Legendary Planeswalker - Ashiok",
            oracle_text: "Opponents can't search libraries. [hybrid:U/B]",
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::NotEligible,
        }),
    ]
}

/// Normalizes typographic Unicode glyphs to clean ASCII so Bevy's default embedded font
/// renders zero tofu boxes while allowing canonical card lookup keys to remain unchanged.
#[must_use]
pub fn ascii_safe_display_text(text: &str) -> Cow<'_, str> {
    if text.is_ascii() {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            c if c.is_ascii() => out.push(c),
            '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}' => out.push('\''),
            '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{201F}' => out.push('"'),
            '\u{2013}' | '\u{2014}' | '\u{2015}' | '\u{2212}' => out.push('-'),
            '\u{00B7}' | '\u{2022}' | '\u{2027}' => out.push('|'),
            '\u{00D7}' => out.push('x'),
            '\u{2192}' => out.push_str("->"),
            '\u{2190}' => out.push_str("<-"),
            '\u{2026}' => out.push_str("..."),
            '\u{00A0}' => out.push(' '),
            _ => out.push('?'),
        }
    }
    Cow::Owned(out)
}

/// Builds an offline catalog snapshot containing all HSR planetary cards plus iconic MTG staples,
/// Power Nine, banned/restricted cards, commons/uncommons/rares/mythics, planeswalkers, and hybrids.
#[must_use]
pub fn default_extended_catalog() -> CardCatalogSnapshot {
    let base = CardCatalogSnapshot::from_hsr_catalog();
    let mut seen: BTreeMap<String, ()> = BTreeMap::new();
    let mut cards = Vec::with_capacity(base.cards().len() + 64);

    for entry in base.cards() {
        let key = normalize_card_name(&entry.name);
        if seen.insert(key, ()).is_none() {
            let mut normalized = entry.clone();
            normalized.type_line = ascii_safe_display_text(&normalized.type_line).into_owned();
            normalized.oracle_text = ascii_safe_display_text(&normalized.oracle_text).into_owned();
            cards.push(normalized);
        }
    }
    for entry in iconic_mtg_cards() {
        let key = normalize_card_name(&entry.name);
        if seen.insert(key, ()).is_none() {
            cards.push(entry);
        }
    }

    CardCatalogSnapshot::new(cards)
}
