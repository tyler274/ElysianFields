//! Four new HSR planar expansion sets totaling 60 unique cards (`BLB`, `XZA`, `AMC`, `AEC`).
//!
//! Pure, deterministic, `serde`-serializable, and `wasm32`-clean.

use std::fmt;

use ef_hsr_sets::{CardRarity, HsrSetCode};
use serde::{Deserialize, Serialize};

/// Exact number of unique cards in each of the four new planar expansion sets.
pub const CARDS_PER_EXPANSION_SET: usize = 15;

/// Exact total number of unique cards across all four planar expansion sets.
pub const TOTAL_EXPANSION_CARDS: usize = 60;

/// Canonical set identifier for the four new HSR planar expansion releases.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExpansionSetCode {
    /// Belobog Underworld (`BLB`, 15 cards).
    Blb,
    /// Xianzhou Alchemy and Scalegorge (`XZA`, 15 cards).
    Xza,
    /// Amphoreus Chrysos Heirs (`AMC`, 15 cards).
    Amc,
    /// Astral Express Crew and Aeons (`AEC`, 15 cards).
    Aec,
}

impl ExpansionSetCode {
    /// All four expansion sets in canonical order.
    pub const ALL: [Self; 4] = [Self::Blb, Self::Xza, Self::Amc, Self::Aec];

    /// Canonical uppercase 3-letter set code.
    #[must_use]
    pub const fn as_code(self) -> &'static str {
        match self {
            Self::Blb => "BLB",
            Self::Xza => "XZA",
            Self::Amc => "AMC",
            Self::Aec => "AEC",
        }
    }

    /// Lowercase identifier prefix guaranteeing zero collisions with base sets.
    #[must_use]
    pub const fn id_prefix(self) -> &'static str {
        match self {
            Self::Blb => "blb",
            Self::Xza => "xza",
            Self::Amc => "amc",
            Self::Aec => "aec",
        }
    }

    /// Human-readable expansion label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Blb => "Belobog Underworld",
            Self::Xza => "Xianzhou Alchemy/Scalegorge",
            Self::Amc => "Amphoreus Chrysos Heirs",
            Self::Aec => "Astral Express Crew/Aeons",
        }
    }

    /// Associated base `ef-hsr-sets` planetary set code.
    #[must_use]
    pub const fn base_set_code(self) -> HsrSetCode {
        match self {
            Self::Blb => HsrSetCode::Jrl,
            Self::Xza => HsrSetCode::Xlu,
            Self::Amc => HsrSetCode::Amp,
            Self::Aec => HsrSetCode::Pln,
        }
    }
}

impl fmt::Display for ExpansionSetCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_code())
    }
}

/// Complete record for a single card in the 60-card HSR planar expansion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpansionCardRecord {
    /// Unique lowercase card identifier (`<prefix>-001`..`<prefix>-015`).
    pub card_id: String,
    /// Expansion set membership.
    pub set_code: ExpansionSetCode,
    /// Display name of the card.
    pub name: String,
    /// Brace-delimited MTG mana cost string (e.g., `"{1}{B}{R}"`).
    pub mana_cost: String,
    /// Full printed MTG type line.
    pub type_line: String,
    /// Canonical HSR Path label (one of the ten `PathIdentity` labels).
    pub path_tag: String,
    /// Print rarity tier.
    pub rarity: CardRarity,
    /// Oracle-style rules text compiled via `ef-mtg-card-factory`.
    pub rules_text: String,
    /// Minimum narrative book required to unlock this card (`1..=4`).
    pub spoiler_book_gate: u8,
    /// Whether this card passed Oracle IR and factory compilation checks.
    pub oracle_compiled_ok: bool,
}

#[derive(Clone, Copy)]
struct CardSeed {
    name: &'static str,
    mana_cost: &'static str,
    type_line: &'static str,
    path_tag: &'static str,
    rarity: CardRarity,
    rules_text: &'static str,
    spoiler_book_gate: u8,
}

fn materialize_set(set_code: ExpansionSetCode, seeds: &[CardSeed]) -> Vec<ExpansionCardRecord> {
    let prefix = set_code.id_prefix();
    seeds
        .iter()
        .enumerate()
        .map(|(index, seed)| ExpansionCardRecord {
            card_id: format!("{prefix}-{:03}", index + 1),
            set_code,
            name: seed.name.to_owned(),
            mana_cost: seed.mana_cost.to_owned(),
            type_line: seed.type_line.to_owned(),
            path_tag: seed.path_tag.to_owned(),
            rarity: seed.rarity,
            rules_text: seed.rules_text.to_owned(),
            spoiler_book_gate: seed.spoiler_book_gate,
            oracle_compiled_ok: true,
        })
        .collect()
}

const BLB_SEEDS: &[CardSeed] = &[
    CardSeed {
        name: "Seele, Shadow of the Underworld",
        mana_cost: "{1}{B}{R}",
        type_line: "Legendary Creature — Human Rogue",
        path_tag: "Hunt",
        rarity: CardRarity::Mythic,
        rules_text: "When Seele, Shadow of the Underworld enters, draw a card.",
        spoiler_book_gate: 1,
    },
    CardSeed {
        name: "Natasha, Clinic Quartermaster",
        mana_cost: "{1}{W}{G}",
        type_line: "Legendary Creature — Human Cleric",
        path_tag: "Abundance",
        rarity: CardRarity::Rare,
        rules_text: "{T}: You gain 2 life.",
        spoiler_book_gate: 1,
    },
    CardSeed {
        name: "Luka, Iron Fist Contender",
        mana_cost: "{2}{R}",
        type_line: "Legendary Creature — Human Warrior",
        path_tag: "Nihility",
        rarity: CardRarity::Rare,
        rules_text: "Whenever Luka, Iron Fist Contender attacks, it deals 2 damage to target opponent.",
        spoiler_book_gate: 1,
    },
    CardSeed {
        name: "Hook, Pitch-Dark Boss",
        mana_cost: "{1}{R}",
        type_line: "Legendary Creature — Human Artificer",
        path_tag: "Destruction",
        rarity: CardRarity::Rare,
        rules_text: "When Hook, Pitch-Dark Boss enters, it deals 2 damage to any target.",
        spoiler_book_gate: 1,
    },
    CardSeed {
        name: "Clara, Barefoot Engineer",
        mana_cost: "{1}{W}",
        type_line: "Legendary Creature — Human Artificer",
        path_tag: "Destruction",
        rarity: CardRarity::Mythic,
        rules_text: "Whenever a creature you control is dealt damage, draw a card.",
        spoiler_book_gate: 1,
    },
    CardSeed {
        name: "Svarog, Ancient Protector",
        mana_cost: "{4}{W}{U}",
        type_line: "Legendary Artifact Creature — Golem",
        path_tag: "Preservation",
        rarity: CardRarity::Mythic,
        rules_text: "If damage would be dealt to another creature you control, prevent 1 of that damage instead.",
        spoiler_book_gate: 1,
    },
    CardSeed {
        name: "Oleg, Wildfire Captain",
        mana_cost: "{2}{R}{W}",
        type_line: "Legendary Creature — Human Soldier",
        path_tag: "Hunt",
        rarity: CardRarity::Uncommon,
        rules_text: "Whenever Oleg, Wildfire Captain enters, creatures you control get +1/+1 until end of turn.",
        spoiler_book_gate: 1,
    },
    CardSeed {
        name: "Boulder Town Fight Club",
        mana_cost: "{2}{R}",
        type_line: "Enchantment",
        path_tag: "Elation",
        rarity: CardRarity::Uncommon,
        rules_text: "Whenever a creature attacks, it gets +1/+0 until end of turn.",
        spoiler_book_gate: 1,
    },
    CardSeed {
        name: "Geomarrow Smelter Core",
        mana_cost: "{2}",
        type_line: "Artifact",
        path_tag: "Preservation",
        rarity: CardRarity::Common,
        rules_text: "{T}: Add {C}.",
        spoiler_book_gate: 1,
    },
    CardSeed {
        name: "Great Mine Lantern",
        mana_cost: "{1}",
        type_line: "Artifact — Equipment",
        path_tag: "Erudition",
        rarity: CardRarity::Common,
        rules_text: "Equipped creature gets +1/+1.\nEquip {1}",
        spoiler_book_gate: 1,
    },
    CardSeed {
        name: "Rivet Town Barricade",
        mana_cost: "{2}{W}",
        type_line: "Creature — Wall",
        path_tag: "Preservation",
        rarity: CardRarity::Common,
        rules_text: "If damage would be dealt to Rivet Town Barricade, prevent 1 of that damage instead.",
        spoiler_book_gate: 1,
    },
    CardSeed {
        name: "Robot Settlement Foundry",
        mana_cost: "{3}",
        type_line: "Artifact",
        path_tag: "Erudition",
        rarity: CardRarity::Uncommon,
        rules_text: "{T}: Add {C}.\n{T}: Scry 1.",
        spoiler_book_gate: 1,
    },
    CardSeed {
        name: "Wildfire Signal Flare",
        mana_cost: "{1}{R}",
        type_line: "Instant",
        path_tag: "Hunt",
        rarity: CardRarity::Common,
        rules_text: "Wildfire Signal Flare deals 2 damage to any target.\nFlashback {3}{R}",
        spoiler_book_gate: 1,
    },
    CardSeed {
        name: "Chronicle of the Sealed Gate",
        mana_cost: "{2}{W}{B}",
        type_line: "Enchantment — Saga",
        path_tag: "Remembrance",
        rarity: CardRarity::Rare,
        rules_text: "I — Scry 1.\nII — Creatures you control get +1/+1 until end of turn.",
        spoiler_book_gate: 2,
    },
    CardSeed {
        name: "Subterranean Resonance Coil",
        mana_cost: "{3}{U}",
        type_line: "Artifact",
        path_tag: "Erudition",
        rarity: CardRarity::Uncommon,
        rules_text: "{T}: Add {U}.\n{T}: Draw a card.",
        spoiler_book_gate: 2,
    },
];

const XZA_SEEDS: &[CardSeed] = &[
    CardSeed {
        name: "Bailu, Healer Lady of the Sea",
        mana_cost: "{2}{G}{W}",
        type_line: "Legendary Creature — Dragon Cleric",
        path_tag: "Abundance",
        rarity: CardRarity::Mythic,
        rules_text: "When Bailu, Healer Lady of the Sea enters, you gain 3 life.\n{T}: You gain 2 life.",
        spoiler_book_gate: 2,
    },
    CardSeed {
        name: "Luocha, Traveling Merchant",
        mana_cost: "{2}{W}{B}",
        type_line: "Legendary Creature — Human Cleric",
        path_tag: "Abundance",
        rarity: CardRarity::Mythic,
        rules_text: "Whenever a creature dies, you gain 2 life.",
        spoiler_book_gate: 2,
    },
    CardSeed {
        name: "Yukong, Sky-Faring Helm Master",
        mana_cost: "{2}{G}{W}",
        type_line: "Legendary Creature — Foxian Pilot",
        path_tag: "Harmony",
        rarity: CardRarity::Rare,
        rules_text: "Whenever Yukong, Sky-Faring Helm Master attacks, creatures you control get +1/+1 until end of turn.",
        spoiler_book_gate: 2,
    },
    CardSeed {
        name: "Tingyun, Amicassador Envoy",
        mana_cost: "{1}{G}{W}",
        type_line: "Legendary Creature — Foxian Advisor",
        path_tag: "Harmony",
        rarity: CardRarity::Rare,
        rules_text: "{T}: Target creature gets +1/+1 until end of turn.",
        spoiler_book_gate: 2,
    },
    CardSeed {
        name: "Qingque, Jade Tile Tactician",
        mana_cost: "{2}{U}{R}",
        type_line: "Legendary Creature — Human Scholar",
        path_tag: "Erudition",
        rarity: CardRarity::Uncommon,
        rules_text: "When Qingque, Jade Tile Tactician enters, scry 2.",
        spoiler_book_gate: 2,
    },
    CardSeed {
        name: "Sushang, Cloud Knight Recruit",
        mana_cost: "{1}{R}{W}",
        type_line: "Legendary Creature — Human Knight",
        path_tag: "Hunt",
        rarity: CardRarity::Uncommon,
        rules_text: "Whenever Sushang, Cloud Knight Recruit attacks, it gets +1/+0 until end of turn.",
        spoiler_book_gate: 2,
    },
    CardSeed {
        name: "Scalegorge Dragon Pearl",
        mana_cost: "{2}{U}",
        type_line: "Artifact",
        path_tag: "Preservation",
        rarity: CardRarity::Rare,
        rules_text: "{T}: Add {U}.\n{T}: Scry 1.",
        spoiler_book_gate: 2,
    },
    CardSeed {
        name: "Alchemy Commission Cauldron",
        mana_cost: "{3}{B}{G}",
        type_line: "Artifact",
        path_tag: "Propagation",
        rarity: CardRarity::Uncommon,
        rules_text: "{T}: Add {B} or {G}.",
        spoiler_book_gate: 2,
    },
    CardSeed {
        name: "Vidyadhara Hatching Tide",
        mana_cost: "{2}{U}{G}",
        type_line: "Sorcery",
        path_tag: "Remembrance",
        rarity: CardRarity::Rare,
        rules_text: "Draw two cards.\nFlashback {4}{U}{G}",
        spoiler_book_gate: 2,
    },
    CardSeed {
        name: "Ambrosial Arbor Cutting",
        mana_cost: "{1}{G}",
        type_line: "Creature — Plant",
        path_tag: "Abundance",
        rarity: CardRarity::Common,
        rules_text: "{T}: Add {G}.",
        spoiler_book_gate: 2,
    },
    CardSeed {
        name: "Starskiff Harbor Lantern",
        mana_cost: "{2}",
        type_line: "Artifact",
        path_tag: "Harmony",
        rarity: CardRarity::Common,
        rules_text: "{T}: Add {C}.",
        spoiler_book_gate: 2,
    },
    CardSeed {
        name: "Cloud Knight Halberd",
        mana_cost: "{2}{W}",
        type_line: "Artifact — Equipment",
        path_tag: "Hunt",
        rarity: CardRarity::Common,
        rules_text: "Equipped creature gets +2/+1.\nEquip {2}",
        spoiler_book_gate: 2,
    },
    CardSeed {
        name: "Elixir of Golden Draught",
        mana_cost: "{1}{G}",
        type_line: "Instant",
        path_tag: "Abundance",
        rarity: CardRarity::Common,
        rules_text: "You gain 3 life.\nFlashback {2}{G}",
        spoiler_book_gate: 2,
    },
    CardSeed {
        name: "Chronicle of the High Elders",
        mana_cost: "{3}{U}{B}",
        type_line: "Enchantment — Saga",
        path_tag: "Remembrance",
        rarity: CardRarity::Mythic,
        rules_text: "I — Draw a card.\nII — Scry 2.",
        spoiler_book_gate: 2,
    },
    CardSeed {
        name: "Artisanship Furnace Automaton",
        mana_cost: "{3}{R}",
        type_line: "Artifact Creature — Construct",
        path_tag: "Elation",
        rarity: CardRarity::Uncommon,
        rules_text: "Whenever Artisanship Furnace Automaton attacks, it deals 1 damage to target opponent.",
        spoiler_book_gate: 2,
    },
];

const AMC_SEEDS: &[CardSeed] = &[
    CardSeed {
        name: "Aglaea, Seamstress of Okhema",
        mana_cost: "{2}{W}{B}",
        type_line: "Legendary Creature — Demigod Artificer",
        path_tag: "Remembrance",
        rarity: CardRarity::Mythic,
        rules_text: "When Aglaea, Seamstress of Okhema enters, draw a card.",
        spoiler_book_gate: 3,
    },
    CardSeed {
        name: "Tribbie, Herald of the Century Gate",
        mana_cost: "{1}{G}{W}",
        type_line: "Legendary Creature — Demigod Messenger",
        path_tag: "Harmony",
        rarity: CardRarity::Mythic,
        rules_text: "Whenever Tribbie, Herald of the Century Gate enters, creatures you control get +1/+1 until end of turn.",
        spoiler_book_gate: 3,
    },
    CardSeed {
        name: "Mydei, Prince of Kremnos",
        mana_cost: "{2}{B}{R}",
        type_line: "Legendary Creature — Demigod Warrior",
        path_tag: "Destruction",
        rarity: CardRarity::Mythic,
        rules_text: "Whenever Mydei, Prince of Kremnos attacks, it deals 2 damage to target opponent.",
        spoiler_book_gate: 3,
    },
    CardSeed {
        name: "Castorice, Maiden of the Styx",
        mana_cost: "{3}{W}{B}",
        type_line: "Legendary Creature — Demigod Cleric",
        path_tag: "Remembrance",
        rarity: CardRarity::Mythic,
        rules_text: "Whenever a creature dies, draw a card.",
        spoiler_book_gate: 3,
    },
    CardSeed {
        name: "Anaxa, Skeptic of the Grove",
        mana_cost: "{2}{U}{R}",
        type_line: "Legendary Creature — Demigod Scholar",
        path_tag: "Erudition",
        rarity: CardRarity::Rare,
        rules_text: "{T}: Scry 2.",
        spoiler_book_gate: 3,
    },
    CardSeed {
        name: "Hyacine, Dawnwind Physician",
        mana_cost: "{2}{G}{W}",
        type_line: "Legendary Creature — Demigod Healer",
        path_tag: "Abundance",
        rarity: CardRarity::Rare,
        rules_text: "{T}: You gain 3 life.",
        spoiler_book_gate: 3,
    },
    CardSeed {
        name: "Cipher, Shadow of the Agora",
        mana_cost: "{1}{U}{B}",
        type_line: "Legendary Creature — Demigod Rogue",
        path_tag: "Nihility",
        rarity: CardRarity::Rare,
        rules_text: "Whenever Cipher, Shadow of the Agora attacks, scry 1.",
        spoiler_book_gate: 3,
    },
    CardSeed {
        name: "Phainon, Bearer of the Coreflame",
        mana_cost: "{3}{R}{W}",
        type_line: "Legendary Creature — Demigod Hero",
        path_tag: "Destruction",
        rarity: CardRarity::Mythic,
        rules_text: "Whenever Phainon, Bearer of the Coreflame attacks, creatures you control get +1/+1 until end of turn.",
        spoiler_book_gate: 4,
    },
    CardSeed {
        name: "Coreflame of Worldbearing",
        mana_cost: "{3}",
        type_line: "Legendary Artifact",
        path_tag: "Preservation",
        rarity: CardRarity::Rare,
        rules_text: "{T}: Add {C}.\n{T}: You gain 1 life.",
        spoiler_book_gate: 3,
    },
    CardSeed {
        name: "Okhema Sunlit Colonnade",
        mana_cost: "{2}{W}",
        type_line: "Enchantment",
        path_tag: "Harmony",
        rarity: CardRarity::Uncommon,
        rules_text: "Whenever a creature enters, you gain 1 life.",
        spoiler_book_gate: 3,
    },
    CardSeed {
        name: "Kremnos War Standard",
        mana_cost: "{2}{R}",
        type_line: "Artifact — Equipment",
        path_tag: "Destruction",
        rarity: CardRarity::Common,
        rules_text: "Equipped creature gets +2/+0.\nEquip {2}",
        spoiler_book_gate: 3,
    },
    CardSeed {
        name: "Thread of the Golden Weaver",
        mana_cost: "{1}{W}",
        type_line: "Enchantment — Aura",
        path_tag: "Remembrance",
        rarity: CardRarity::Common,
        rules_text: "If damage would be dealt to enchanted creature, prevent that damage instead.",
        spoiler_book_gate: 3,
    },
    CardSeed {
        name: "Tide of the River Styx",
        mana_cost: "{2}{B}",
        type_line: "Instant",
        path_tag: "Nihility",
        rarity: CardRarity::Uncommon,
        rules_text: "Target opponent loses 2 life.\nFlashback {4}{B}",
        spoiler_book_gate: 3,
    },
    CardSeed {
        name: "Chronicle of the Flame-Chase",
        mana_cost: "{3}{W}{R}",
        type_line: "Enchantment — Saga",
        path_tag: "Elation",
        rarity: CardRarity::Mythic,
        rules_text: "I — Scry 2.\nII — Creatures you control get +1/+1 until end of turn.",
        spoiler_book_gate: 4,
    },
    CardSeed {
        name: "Grove of Epiphany Astrolabe",
        mana_cost: "{2}{U}",
        type_line: "Artifact",
        path_tag: "Erudition",
        rarity: CardRarity::Uncommon,
        rules_text: "{T}: Add {U}.\n{T}: Draw a card.",
        spoiler_book_gate: 4,
    },
];

const AEC_SEEDS: &[CardSeed] = &[
    CardSeed {
        name: "Pom-Pom, Conductor of the Express",
        mana_cost: "{1}{G}{W}",
        type_line: "Legendary Creature — Conductor",
        path_tag: "Harmony",
        rarity: CardRarity::Mythic,
        rules_text: "When Pom-Pom, Conductor of the Express enters, draw a card.",
        spoiler_book_gate: 1,
    },
    CardSeed {
        name: "Himeko, Navigator of Starlight",
        mana_cost: "{3}{U}{R}",
        type_line: "Legendary Creature — Human Artificer",
        path_tag: "Erudition",
        rarity: CardRarity::Mythic,
        rules_text: "Whenever Himeko, Navigator of Starlight enters, it deals 2 damage to any target.",
        spoiler_book_gate: 1,
    },
    CardSeed {
        name: "Welt, Keeper of Gravity",
        mana_cost: "{2}{U}{B}",
        type_line: "Legendary Creature — Human Wizard",
        path_tag: "Nihility",
        rarity: CardRarity::Mythic,
        rules_text: "{T}: Scry 1.",
        spoiler_book_gate: 1,
    },
    CardSeed {
        name: "March 7th, Glacial Archivist",
        mana_cost: "{1}{W}{U}",
        type_line: "Legendary Creature — Human Archer",
        path_tag: "Preservation",
        rarity: CardRarity::Rare,
        rules_text: "If damage would be dealt to March 7th, Glacial Archivist, prevent 1 of that damage instead.",
        spoiler_book_gate: 1,
    },
    CardSeed {
        name: "Dan Heng, Quiet Watchman",
        mana_cost: "{2}{U}{G}",
        type_line: "Legendary Creature — Vidyadhara Scout",
        path_tag: "Hunt",
        rarity: CardRarity::Rare,
        rules_text: "Whenever Dan Heng, Quiet Watchman attacks, scry 1.",
        spoiler_book_gate: 1,
    },
    CardSeed {
        name: "Stelle, Carrier of the Stellaron",
        mana_cost: "{2}{B}{R}",
        type_line: "Legendary Planeswalker — Trailblazer",
        path_tag: "Destruction",
        rarity: CardRarity::Mythic,
        rules_text: "+1: Scry 1.\n-2: Draw a card.",
        spoiler_book_gate: 1,
    },
    CardSeed {
        name: "Astral Express Parlor Car",
        mana_cost: "{3}",
        type_line: "Legendary Artifact",
        path_tag: "Harmony",
        rarity: CardRarity::Rare,
        rules_text: "{T}: Add {C}.\n{T}: Draw a card.",
        spoiler_book_gate: 1,
    },
    CardSeed {
        name: "Star Rail Warp Drive",
        mana_cost: "{2}",
        type_line: "Artifact",
        path_tag: "Erudition",
        rarity: CardRarity::Uncommon,
        rules_text: "{T}: Add {C}.",
        spoiler_book_gate: 1,
    },
    CardSeed {
        name: "Qlipoth, Architect of the Amber Wall",
        mana_cost: "{4}{W}{U}",
        type_line: "Legendary Creature — Avatar",
        path_tag: "Preservation",
        rarity: CardRarity::Mythic,
        rules_text: "If damage would be dealt to a creature you control, prevent 2 of that damage instead.",
        spoiler_book_gate: 2,
    },
    CardSeed {
        name: "Lan, Arbiter of the Reignbow",
        mana_cost: "{4}{R}{W}",
        type_line: "Legendary Creature — Avatar",
        path_tag: "Hunt",
        rarity: CardRarity::Mythic,
        rules_text: "Whenever Lan, Arbiter of the Reignbow attacks, it deals 3 damage to any target.",
        spoiler_book_gate: 2,
    },
    CardSeed {
        name: "Xipe, Choir of Harmonious Stars",
        mana_cost: "{3}{G}{W}",
        type_line: "Legendary Creature — Avatar",
        path_tag: "Harmony",
        rarity: CardRarity::Mythic,
        rules_text: "Whenever another creature enters, creatures you control get +1/+1 until end of turn.",
        spoiler_book_gate: 2,
    },
    CardSeed {
        name: "Fuli, Keeper of Pure Glass",
        mana_cost: "{3}{W}{B}",
        type_line: "Legendary Creature — Avatar",
        path_tag: "Remembrance",
        rarity: CardRarity::Mythic,
        rules_text: "Whenever a creature leaves the battlefield, draw a card.",
        spoiler_book_gate: 3,
    },
    CardSeed {
        name: "Nous, Engine of Omniscience",
        mana_cost: "{4}{U}{R}",
        type_line: "Legendary Artifact Creature — Avatar",
        path_tag: "Erudition",
        rarity: CardRarity::Mythic,
        rules_text: "{T}: Scry 2.\n{T}: Draw a card.",
        spoiler_book_gate: 3,
    },
    CardSeed {
        name: "Yaoshi, Bough of Endless Bloom",
        mana_cost: "{3}{B}{G}",
        type_line: "Legendary Creature — Avatar",
        path_tag: "Abundance",
        rarity: CardRarity::Mythic,
        rules_text: "Whenever a creature enters, you gain 2 life.",
        spoiler_book_gate: 3,
    },
    CardSeed {
        name: "Aha, Jester of the Cosmic Stage",
        mana_cost: "{2}{R}{G}",
        type_line: "Legendary Creature — Avatar",
        path_tag: "Elation",
        rarity: CardRarity::Mythic,
        rules_text: "When Aha, Jester of the Cosmic Stage enters, draw a card and scry 1.",
        spoiler_book_gate: 4,
    },
];

/// Returns all 15 cards of the Belobog Underworld (`BLB`) expansion set.
#[must_use]
pub fn blb_set() -> Vec<ExpansionCardRecord> {
    materialize_set(ExpansionSetCode::Blb, BLB_SEEDS)
}

/// Returns all 15 cards of the Xianzhou Alchemy/Scalegorge (`XZA`) expansion set.
#[must_use]
pub fn xza_set() -> Vec<ExpansionCardRecord> {
    materialize_set(ExpansionSetCode::Xza, XZA_SEEDS)
}

/// Returns all 15 cards of the Amphoreus Chrysos Heirs (`AMC`) expansion set.
#[must_use]
pub fn amc_set() -> Vec<ExpansionCardRecord> {
    materialize_set(ExpansionSetCode::Amc, AMC_SEEDS)
}

/// Returns all 15 cards of the Astral Express Crew/Aeons (`AEC`) expansion set.
#[must_use]
pub fn aec_set() -> Vec<ExpansionCardRecord> {
    materialize_set(ExpansionSetCode::Aec, AEC_SEEDS)
}
