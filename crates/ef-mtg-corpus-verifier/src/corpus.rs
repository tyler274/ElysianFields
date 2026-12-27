//! Curated offline multi-format Commander and tournament decklist fixtures and catalog.

use std::collections::BTreeSet;
use std::fmt;

use ef_decklist_import::{CommanderPairingVerdict, UniversalDeckFormat};
use ef_format_ruleset_engine::{FormatId, default_extended_catalog};
use ef_mtg_deckbuilder::{
    AnteRulesetMode, BanlistPolicy, CardCatalogSnapshot, CatalogCardEntry, CommanderPairingKind,
    DeckFormat, DecklistVisibility, ForgedVariantPolicy, LandKind, Rarity, Rule0DiagnosticConfig,
};
use ef_mtg_rules::{CardDefId, Color, ColorIdentity, CommanderLegality};
use serde::{Deserialize, Serialize};

/// Supported corpus MTG formats mapped across `ef-format-ruleset-engine` and `ef-mtg-deckbuilder`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CorpusFormat {
    Commander,
    Standard,
    Modern,
    Pauper,
}

impl CorpusFormat {
    /// All corpus formats in canonical order.
    pub const ALL: &'static [Self] = &[Self::Commander, Self::Standard, Self::Modern, Self::Pauper];

    /// Stable lowercase slug for CLI flags and JSON output.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Commander => "commander",
            Self::Standard => "standard",
            Self::Modern => "modern",
            Self::Pauper => "pauper",
        }
    }

    /// Human-readable label.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Commander => "Commander",
            Self::Standard => "Standard",
            Self::Modern => "Modern",
            Self::Pauper => "Pauper",
        }
    }

    /// Parses a format slug case-insensitively.
    #[must_use]
    pub fn parse_slug(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "commander" | "edh" => Some(Self::Commander),
            "standard" | "std" => Some(Self::Standard),
            "modern" | "mod" => Some(Self::Modern),
            "pauper" | "pau" => Some(Self::Pauper),
            _ => None,
        }
    }

    /// Maps to `ef_format_ruleset_engine::FormatId`.
    #[must_use]
    pub const fn to_format_id(self) -> FormatId {
        match self {
            Self::Commander => FormatId::Commander,
            Self::Standard => FormatId::Standard,
            Self::Modern => FormatId::Modern,
            Self::Pauper => FormatId::Pauper,
        }
    }

    /// Maps to `ef_mtg_deckbuilder::DeckFormat`.
    #[must_use]
    pub const fn to_deck_format(self) -> DeckFormat {
        match self {
            Self::Commander => DeckFormat::Commander100,
            Self::Standard | Self::Modern | Self::Pauper => DeckFormat::Standard60,
        }
    }
}

impl fmt::Display for CorpusFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.slug())
    }
}

/// Ten canonical Commander archetypes represented in the built-in corpus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommanderArchetype {
    Spellslinger,
    TokensGoWide,
    Aristocrats,
    Voltron,
    StaxControl,
    RampLandfall,
    PartnerPairing,
    ChooseABackground,
    DoctorsCompanion,
    GraveyardCombo,
}

impl CommanderArchetype {
    /// All ten Commander archetypes in canonical order.
    pub const ALL: &'static [Self] = &[
        Self::Spellslinger,
        Self::TokensGoWide,
        Self::Aristocrats,
        Self::Voltron,
        Self::StaxControl,
        Self::RampLandfall,
        Self::PartnerPairing,
        Self::ChooseABackground,
        Self::DoctorsCompanion,
        Self::GraveyardCombo,
    ];

    /// Stable snake_case slug.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Spellslinger => "spellslinger",
            Self::TokensGoWide => "tokens_go_wide",
            Self::Aristocrats => "aristocrats",
            Self::Voltron => "voltron",
            Self::StaxControl => "stax_control",
            Self::RampLandfall => "ramp_landfall",
            Self::PartnerPairing => "partner_pairing",
            Self::ChooseABackground => "choose_a_background",
            Self::DoctorsCompanion => "doctors_companion",
            Self::GraveyardCombo => "graveyard_combo",
        }
    }
}

/// Serializable Rule-0 banlist template attached to a fixture.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BanlistPolicyTemplate {
    pub use_ruleset_banlist: bool,
    pub disable_banlist: bool,
    pub unbanned_cards: Vec<String>,
    pub house_banned_cards: Vec<String>,
}

/// Serializable Rule-0 configuration template attached to a fixture.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Rule0ConfigTemplate {
    pub banlist: BanlistPolicyTemplate,
    pub decklist_visibility: DecklistVisibility,
    pub ante_mode: AnteRulesetMode,
    pub forged_variant_policy: ForgedVariantPolicy,
    pub is_starter_deck: bool,
    pub attempt_stake_starter_deck: bool,
    pub soulbound_cards: Vec<String>,
    pub forged_card_count: usize,
    pub pairing_overrides: Vec<(String, CommanderPairingKind)>,
}

impl Rule0ConfigTemplate {
    /// Standard closed-visibility strict banlist configuration.
    #[must_use]
    pub fn strict_closed() -> Self {
        Self {
            banlist: BanlistPolicyTemplate {
                use_ruleset_banlist: true,
                disable_banlist: false,
                unbanned_cards: Vec::new(),
                house_banned_cards: Vec::new(),
            },
            decklist_visibility: DecklistVisibility::Closed,
            ante_mode: AnteRulesetMode::Disabled,
            forged_variant_policy: ForgedVariantPolicy::TournamentNormalized,
            is_starter_deck: false,
            attempt_stake_starter_deck: false,
            soulbound_cards: Vec::new(),
            forged_card_count: 0,
            pairing_overrides: Vec::new(),
        }
    }

    /// Materializes a [`Rule0DiagnosticConfig`] populated with the ruleset base banlist.
    #[must_use]
    pub fn to_rule0_config(&self, base_banned: &BTreeSet<String>) -> Rule0DiagnosticConfig {
        let standard_banned_cards = if self.banlist.use_ruleset_banlist {
            base_banned.clone()
        } else {
            BTreeSet::new()
        };
        let mut config = Rule0DiagnosticConfig {
            banlist: BanlistPolicy {
                standard_banned_cards,
                disable_banlist: self.banlist.disable_banlist,
                unbanned_cards: self.banlist.unbanned_cards.iter().cloned().collect(),
                house_banned_cards: self.banlist.house_banned_cards.iter().cloned().collect(),
            },
            decklist_visibility: self.decklist_visibility,
            ante_mode: self.ante_mode,
            forged_variant_policy: self.forged_variant_policy,
            is_starter_deck: self.is_starter_deck,
            attempt_stake_starter_deck: self.attempt_stake_starter_deck,
            soulbound_cards: self.soulbound_cards.iter().cloned().collect(),
            forged_card_count: self.forged_card_count,
            commander_pairing_overrides: Default::default(),
        };
        for (name, kind) in &self.pairing_overrides {
            config
                .commander_pairing_overrides
                .insert(name.trim().to_ascii_lowercase(), kind.clone());
        }
        config
    }
}

/// Expected typed failure mode for negative corpus fixtures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NegativeExpectation {
    EmptyInput,
    StandardBanlistViolation,
    HouseBanOverridesUnban,
    ColorIdentityViolation,
    IncompatiblePairing,
    DeckSizeViolation,
    CopyLimitViolation,
    RarityDisallowed,
    StarterAnteBlocked,
}

/// Built-in offline decklist corpus fixture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorpusFixture {
    pub id: String,
    pub title: String,
    pub format: CorpusFormat,
    pub archetype: Option<CommanderArchetype>,
    pub importer_format: UniversalDeckFormat,
    pub expect_auto_detect: bool,
    pub raw_text: String,
    pub expected_commanders: usize,
    pub expected_mainboard: usize,
    pub expected_sideboard: usize,
    pub expected_companions: usize,
    pub expected_pairing: Option<CommanderPairingVerdict>,
    pub negative_expectation: Option<NegativeExpectation>,
    pub rule0_template: Rule0ConfigTemplate,
}

impl CorpusFixture {
    /// Returns `true` when this fixture encodes an intentional negative / fail-closed check.
    #[must_use]
    pub const fn is_negative(&self) -> bool {
        self.negative_expectation.is_some()
    }
}

struct SeedCard<'a> {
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

fn make_seed(seed: SeedCard<'_>) -> CatalogCardEntry {
    let cid = seed
        .colors
        .iter()
        .copied()
        .fold(ColorIdentity::EMPTY, |acc, c| {
            acc.union(ColorIdentity::from_color(c))
        });
    let mut color_pips = std::collections::BTreeMap::new();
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

/// Builds the complete offline card catalog snapshot covering `default_extended_catalog()`
/// plus all curated Commander, Standard, Modern, and Pauper fixture cards.
#[must_use]
pub fn corpus_card_catalog() -> CardCatalogSnapshot {
    let base = default_extended_catalog();
    let mut cards: Vec<CatalogCardEntry> = base.cards().to_vec();
    let mut seen: BTreeSet<String> = cards
        .iter()
        .map(|c| c.name.trim().to_ascii_lowercase())
        .collect();

    let extras = vec![
        // Commanders (solo and multi-commander pairings)
        make_seed(SeedCard {
            id: "niv_mizzet_parun",
            name: "Niv-Mizzet, Parun",
            set_code: "GRN",
            colors: &[Color::Blue, Color::Red],
            mana_value: 6,
            rarity: Rarity::Rare,
            type_line: "Legendary Creature - Dragon Wizard",
            oracle_text: "Flying. Whenever you draw a card, deal 1 damage to any target.",
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::Single,
        }),
        make_seed(SeedCard {
            id: "rhys_the_redeemed",
            name: "Rhys the Redeemed",
            set_code: "2XM",
            colors: &[Color::White, Color::Green],
            mana_value: 1,
            rarity: Rarity::Rare,
            type_line: "Legendary Creature - Elf Warrior",
            oracle_text: "Create a 1/1 green and white Elf Warrior creature token. [hybrid:G/W]",
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::Single,
        }),
        make_seed(SeedCard {
            id: "bruenor_battlehammer",
            name: "Bruenor Battlehammer",
            set_code: "AFR",
            colors: &[Color::White, Color::Red],
            mana_value: 4,
            rarity: Rarity::Uncommon,
            type_line: "Legendary Creature - Dwarf Warrior",
            oracle_text: "Each creature you control gets +2/+0 for each Equipment attached to it.",
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::Single,
        }),
        make_seed(SeedCard {
            id: "zirda_dawnwaker",
            name: "Zirda, the Dawnwaker",
            set_code: "IKO",
            colors: &[Color::White, Color::Red],
            mana_value: 3,
            rarity: Rarity::Rare,
            type_line: "Legendary Creature - Elemental Fox",
            oracle_text: "Companion - Each permanent card in your starting deck has an activated ability.",
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::Single,
        }),
        make_seed(SeedCard {
            id: "grand_arbiter_augustin",
            name: "Grand Arbiter Augustin IV",
            set_code: "2X2",
            colors: &[Color::White, Color::Blue],
            mana_value: 4,
            rarity: Rarity::Rare,
            type_line: "Legendary Creature - Human Advisor",
            oracle_text: "Spells your opponents cast cost 1 more to cast.",
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::Single,
        }),
        make_seed(SeedCard {
            id: "aesi_tyrant",
            name: "Aesi, Tyrant of Gyre Strait",
            set_code: "CMR",
            colors: &[Color::Blue, Color::Green],
            mana_value: 6,
            rarity: Rarity::Mythic,
            type_line: "Legendary Creature - Serpent",
            oracle_text: "You may play an additional land on each of your turns.",
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::Single,
        }),
        make_seed(SeedCard {
            id: "kraum_ludevic",
            name: "Kraum, Ludevic's Opus",
            set_code: "C16",
            colors: &[Color::Blue, Color::Red],
            mana_value: 5,
            rarity: Rarity::Rare,
            type_line: "Legendary Creature - Zombie Horror",
            oracle_text: "Flying, haste. Partner",
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::Partner,
        }),
        make_seed(SeedCard {
            id: "silas_renn",
            name: "Silas Renn, Seeker Adept",
            set_code: "C16",
            colors: &[Color::Blue, Color::Black],
            mana_value: 3,
            rarity: Rarity::Mythic,
            type_line: "Legendary Artifact Creature - Human",
            oracle_text: "Deathtouch. Partner",
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::Partner,
        }),
        make_seed(SeedCard {
            id: "jaheira_friend",
            name: "Jaheira, Friend of the Forest",
            set_code: "CLB",
            colors: &[Color::Green],
            mana_value: 3,
            rarity: Rarity::Rare,
            type_line: "Legendary Creature - Human Elf Druid",
            oracle_text: "Tokens you control have tap add G. Choose a Background",
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::MultiSlot,
        }),
        make_seed(SeedCard {
            id: "agent_iron_throne",
            name: "Agent of the Iron Throne",
            set_code: "CLB",
            colors: &[Color::Black],
            mana_value: 3,
            rarity: Rarity::Uncommon,
            type_line: "Legendary Enchantment - Background",
            oracle_text: "Commander creatures you own have whenever an artifact or creature dies, opponents lose 1 life.",
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::MultiSlot,
        }),
        make_seed(SeedCard {
            id: "tenth_doctor",
            name: "The Tenth Doctor",
            set_code: "WHO",
            colors: &[Color::Blue, Color::Red],
            mana_value: 5,
            rarity: Rarity::Mythic,
            type_line: "Legendary Creature - Time Lord Doctor",
            oracle_text: "Whenever you attack, exile cards from the top of your library until you exile a nonland card.",
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::MultiSlot,
        }),
        make_seed(SeedCard {
            id: "rose_tyler",
            name: "Rose Tyler",
            set_code: "WHO",
            colors: &[Color::White],
            mana_value: 2,
            rarity: Rarity::Rare,
            type_line: "Legendary Creature - Human",
            oracle_text: "Doctor's companion",
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::MultiSlot,
        }),
        make_seed(SeedCard {
            id: "meren_clan_nel_toth",
            name: "Meren of Clan Nel Toth",
            set_code: "C15",
            colors: &[Color::Black, Color::Green],
            mana_value: 4,
            rarity: Rarity::Mythic,
            type_line: "Legendary Creature - Human Shaman",
            oracle_text: "At the beginning of your end step, choose target creature card in your graveyard.",
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::Single,
        }),
        // Dual lands (shocklands)
        make_seed(SeedCard {
            id: "steam_vents",
            name: "Steam Vents",
            set_code: "GRN",
            colors: &[Color::Blue, Color::Red],
            mana_value: 0,
            rarity: Rarity::Rare,
            type_line: "Land - Island Mountain",
            oracle_text: "Tap: Add U or R.",
            land_kind: LandKind::NonBasicLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "temple_garden",
            name: "Temple Garden",
            set_code: "GRN",
            colors: &[Color::White, Color::Green],
            mana_value: 0,
            rarity: Rarity::Rare,
            type_line: "Land - Forest Plains",
            oracle_text: "Tap: Add G or W.",
            land_kind: LandKind::NonBasicLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "blood_crypt",
            name: "Blood Crypt",
            set_code: "RNA",
            colors: &[Color::Black, Color::Red],
            mana_value: 0,
            rarity: Rarity::Rare,
            type_line: "Land - Swamp Mountain",
            oracle_text: "Tap: Add B or R.",
            land_kind: LandKind::NonBasicLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "sacred_foundry",
            name: "Sacred Foundry",
            set_code: "GRN",
            colors: &[Color::White, Color::Red],
            mana_value: 0,
            rarity: Rarity::Rare,
            type_line: "Land - Mountain Plains",
            oracle_text: "Tap: Add R or W.",
            land_kind: LandKind::NonBasicLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "hallowed_fountain",
            name: "Hallowed Fountain",
            set_code: "RNA",
            colors: &[Color::White, Color::Blue],
            mana_value: 0,
            rarity: Rarity::Rare,
            type_line: "Land - Plains Island",
            oracle_text: "Tap: Add W or U.",
            land_kind: LandKind::NonBasicLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "breeding_pool",
            name: "Breeding Pool",
            set_code: "RNA",
            colors: &[Color::Blue, Color::Green],
            mana_value: 0,
            rarity: Rarity::Rare,
            type_line: "Land - Forest Island",
            oracle_text: "Tap: Add G or U.",
            land_kind: LandKind::NonBasicLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "watery_grave",
            name: "Watery Grave",
            set_code: "GRN",
            colors: &[Color::Blue, Color::Black],
            mana_value: 0,
            rarity: Rarity::Rare,
            type_line: "Land - Island Swamp",
            oracle_text: "Tap: Add U or B.",
            land_kind: LandKind::NonBasicLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "overgrown_tomb",
            name: "Overgrown Tomb",
            set_code: "GRN",
            colors: &[Color::Black, Color::Green],
            mana_value: 0,
            rarity: Rarity::Rare,
            type_line: "Land - Swamp Forest",
            oracle_text: "Tap: Add B or G.",
            land_kind: LandKind::NonBasicLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        // Dual-faced, split, and Saga cards
        make_seed(SeedCard {
            id: "fire_ice",
            name: "Fire // Ice",
            set_code: "MH2",
            colors: &[Color::Blue, Color::Red],
            mana_value: 4,
            rarity: Rarity::Uncommon,
            type_line: "Instant // Instant",
            oracle_text: "Deal 2 damage divided // Tap target permanent and draw a card.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "fable_dfc",
            name: "Fable of the Mirror-Breaker // Reflection of Kiki-Jiki",
            set_code: "NEO",
            colors: &[Color::Red],
            mana_value: 3,
            rarity: Rarity::Rare,
            type_line: "Enchantment - Saga // Enchantment Creature - Goblin Shaman",
            oracle_text: "Create a Goblin Shaman token. Transforms into Reflection of Kiki-Jiki.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "fable_std_ban",
            name: "Fable of the Mirror-Breaker",
            set_code: "NEO",
            colors: &[Color::Red],
            mana_value: 3,
            rarity: Rarity::Rare,
            type_line: "Enchantment - Saga",
            oracle_text: "Create a Goblin Shaman token.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "bala_ged_recovery",
            name: "Bala Ged Recovery // Bala Ged Sanctuary",
            set_code: "ZNR",
            colors: &[Color::Green],
            mana_value: 3,
            rarity: Rarity::Uncommon,
            type_line: "Sorcery // Land",
            oracle_text: "Return target card from your graveyard to your hand.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "the_eldest_reborn",
            name: "The Eldest Reborn",
            set_code: "DOM",
            colors: &[Color::Black],
            mana_value: 5,
            rarity: Rarity::Uncommon,
            type_line: "Enchantment - Saga",
            oracle_text: "I: sacrifice. II: discard. III: reanimate.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "delver_of_secrets",
            name: "Delver of Secrets // Insectile Aberration",
            set_code: "MID",
            colors: &[Color::Blue],
            mana_value: 1,
            rarity: Rarity::Common,
            type_line: "Creature - Human Wizard // Creature - Human Insect",
            oracle_text: "At upkeep look at top card; reveal instant or sorcery to transform.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        // Archetype staples
        make_seed(SeedCard {
            id: "opt",
            name: "Opt",
            set_code: "DOM",
            colors: &[Color::Blue],
            mana_value: 1,
            rarity: Rarity::Common,
            type_line: "Instant",
            oracle_text: "Scry 1. Draw a card.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "preordain",
            name: "Preordain",
            set_code: "CMR",
            colors: &[Color::Blue],
            mana_value: 1,
            rarity: Rarity::Common,
            type_line: "Sorcery",
            oracle_text: "Scry 2, then draw a card.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "expressive_iteration",
            name: "Expressive Iteration",
            set_code: "STX",
            colors: &[Color::Blue, Color::Red],
            mana_value: 2,
            rarity: Rarity::Uncommon,
            type_line: "Sorcery",
            oracle_text: "Look at the top three cards of your library.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "goblin_electromancer",
            name: "Goblin Electromancer",
            set_code: "GRN",
            colors: &[Color::Blue, Color::Red],
            mana_value: 2,
            rarity: Rarity::Common,
            type_line: "Creature - Goblin Wizard",
            oracle_text: "Instant and sorcery spells you cast cost 1 less to cast.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "guttersnipe",
            name: "Guttersnipe",
            set_code: "M19",
            colors: &[Color::Red],
            mana_value: 3,
            rarity: Rarity::Uncommon,
            type_line: "Creature - Goblin Shaman",
            oracle_text: "Whenever you cast an instant or sorcery spell, deal 2 damage to each opponent.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "young_pyromancer",
            name: "Young Pyromancer",
            set_code: "2X2",
            colors: &[Color::Red],
            mana_value: 2,
            rarity: Rarity::Uncommon,
            type_line: "Creature - Human Shaman",
            oracle_text: "Whenever you cast an instant or sorcery spell, create a 1/1 red Elemental token.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "swiftfoot_boots",
            name: "Swiftfoot Boots",
            set_code: "CMR",
            colors: &[],
            mana_value: 2,
            rarity: Rarity::Uncommon,
            type_line: "Artifact - Equipment",
            oracle_text: "Equipped creature has hexproof and haste.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "lightning_greaves",
            name: "Lightning Greaves",
            set_code: "2XM",
            colors: &[],
            mana_value: 2,
            rarity: Rarity::Uncommon,
            type_line: "Artifact - Equipment",
            oracle_text: "Equipped creature has haste and shroud.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "parallel_lives",
            name: "Parallel Lives",
            set_code: "ISD",
            colors: &[Color::Green],
            mana_value: 4,
            rarity: Rarity::Rare,
            type_line: "Enchantment",
            oracle_text: "If an effect would create tokens, it creates twice that many.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "anointed_procession",
            name: "Anointed Procession",
            set_code: "AKH",
            colors: &[Color::White],
            mana_value: 4,
            rarity: Rarity::Rare,
            type_line: "Enchantment",
            oracle_text: "If an effect would create tokens, it creates twice that many.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "beastmaster_ascension",
            name: "Beastmaster Ascension",
            set_code: "ZEN",
            colors: &[Color::Green],
            mana_value: 3,
            rarity: Rarity::Rare,
            type_line: "Enchantment",
            oracle_text: "Creatures you control get +5/+5 with seven quest counters.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "avenger_of_zendikar",
            name: "Avenger of Zendikar",
            set_code: "CMR",
            colors: &[Color::Green],
            mana_value: 7,
            rarity: Rarity::Mythic,
            type_line: "Creature - Elemental",
            oracle_text: "Create a 0/1 Plant token for each land you control.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "secure_the_wastes",
            name: "Secure the Wastes",
            set_code: "DTK",
            colors: &[Color::White],
            mana_value: 1,
            rarity: Rarity::Rare,
            type_line: "Instant",
            oracle_text: "Create X 1/1 white Warrior creature tokens.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "cultivate",
            name: "Cultivate",
            set_code: "CMR",
            colors: &[Color::Green],
            mana_value: 3,
            rarity: Rarity::Common,
            type_line: "Sorcery",
            oracle_text: "Search your library for up to two basic land cards.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "kodamas_reach",
            name: "Kodama's Reach",
            set_code: "CMR",
            colors: &[Color::Green],
            mana_value: 3,
            rarity: Rarity::Common,
            type_line: "Sorcery - Arcane",
            oracle_text: "Search your library for up to two basic land cards.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "rampant_growth",
            name: "Rampant Growth",
            set_code: "CMR",
            colors: &[Color::Green],
            mana_value: 2,
            rarity: Rarity::Common,
            type_line: "Sorcery",
            oracle_text: "Search your library for a basic land card and put it onto the battlefield tapped.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "blood_artist",
            name: "Blood Artist",
            set_code: "2X2",
            colors: &[Color::Black],
            mana_value: 2,
            rarity: Rarity::Uncommon,
            type_line: "Creature - Vampire",
            oracle_text: "Whenever a creature dies, target player loses 1 life and you gain 1 life.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "zulaport_cutthroat",
            name: "Zulaport Cutthroat",
            set_code: "BFZ",
            colors: &[Color::Black],
            mana_value: 2,
            rarity: Rarity::Uncommon,
            type_line: "Creature - Human Rogue Ally",
            oracle_text: "Whenever a creature you control dies, each opponent loses 1 life and you gain 1 life.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "viscera_seer",
            name: "Viscera Seer",
            set_code: "CMR",
            colors: &[Color::Black],
            mana_value: 1,
            rarity: Rarity::Common,
            type_line: "Creature - Vampire Wizard",
            oracle_text: "Sacrifice a creature: Scry 1.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "skullclamp",
            name: "Skullclamp",
            set_code: "C20",
            colors: &[],
            mana_value: 1,
            rarity: Rarity::Uncommon,
            type_line: "Artifact - Equipment",
            oracle_text: "Equipped creature gets +1/-1 and draws two cards when it dies.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "cruel_celebrant",
            name: "Cruel Celebrant",
            set_code: "WAR",
            colors: &[Color::White, Color::Black],
            mana_value: 2,
            rarity: Rarity::Uncommon,
            type_line: "Creature - Vampire",
            oracle_text: "Whenever a creature or planeswalker you control dies, each opponent loses 1 life.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "pitiless_plunderer",
            name: "Pitiless Plunderer",
            set_code: "RIX",
            colors: &[Color::Black],
            mana_value: 4,
            rarity: Rarity::Uncommon,
            type_line: "Creature - Human Pirate",
            oracle_text: "Whenever another creature you control dies, create a Treasure token.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "sword_feast_famine",
            name: "Sword of Feast and Famine",
            set_code: "2XM",
            colors: &[],
            mana_value: 3,
            rarity: Rarity::Mythic,
            type_line: "Artifact - Equipment",
            oracle_text: "Equipped creature gets +2/+2 and protection from black and green.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "colossus_hammer",
            name: "Colossus Hammer",
            set_code: "M20",
            colors: &[],
            mana_value: 1,
            rarity: Rarity::Uncommon,
            type_line: "Artifact - Equipment",
            oracle_text: "Equipped creature gets +10/+10 and loses flying.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "sigardas_aid",
            name: "Sigarda's Aid",
            set_code: "CMR",
            colors: &[Color::White],
            mana_value: 1,
            rarity: Rarity::Rare,
            type_line: "Enchantment",
            oracle_text: "You may cast Aura and Equipment spells as though they had flash.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "puresteel_paladin",
            name: "Puresteel Paladin",
            set_code: "2XM",
            colors: &[Color::White],
            mana_value: 2,
            rarity: Rarity::Rare,
            type_line: "Creature - Human Knight",
            oracle_text: "Whenever an Equipment enters, you may draw a card.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "sram_senior_edificer",
            name: "Sram, Senior Edificer",
            set_code: "CMR",
            colors: &[Color::White],
            mana_value: 2,
            rarity: Rarity::Rare,
            type_line: "Legendary Creature - Dwarf Advisor",
            oracle_text: "Whenever you cast an Aura, Equipment, or Vehicle spell, draw a card.",
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::Single,
        }),
        make_seed(SeedCard {
            id: "drannith_magistrate",
            name: "Drannith Magistrate",
            set_code: "IKO",
            colors: &[Color::White],
            mana_value: 2,
            rarity: Rarity::Rare,
            type_line: "Creature - Human Wizard",
            oracle_text: "Your opponents can't cast spells from anywhere other than their hands.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "aven_mindcensor",
            name: "Aven Mindcensor",
            set_code: "AKH",
            colors: &[Color::White],
            mana_value: 3,
            rarity: Rarity::Uncommon,
            type_line: "Creature - Bird Wizard",
            oracle_text: "Flash, flying. Opponents search only the top four cards.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "winter_orb",
            name: "Winter Orb",
            set_code: "EMA",
            colors: &[],
            mana_value: 2,
            rarity: Rarity::Rare,
            type_line: "Artifact",
            oracle_text: "Players can't untap more than one land during their untap steps.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "static_orb",
            name: "Static Orb",
            set_code: "7ED",
            colors: &[],
            mana_value: 3,
            rarity: Rarity::Rare,
            type_line: "Artifact",
            oracle_text: "Players can't untap more than two permanents during their untap steps.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "smothering_tithe",
            name: "Smothering Tithe",
            set_code: "2X2",
            colors: &[Color::White],
            mana_value: 4,
            rarity: Rarity::Rare,
            type_line: "Enchantment",
            oracle_text: "Whenever an opponent draws a card, they may pay 2.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "blind_obedience",
            name: "Blind Obedience",
            set_code: "C17",
            colors: &[Color::White],
            mana_value: 2,
            rarity: Rarity::Rare,
            type_line: "Enchantment",
            oracle_text: "Extort. Artifacts and creatures opponents control enter tapped.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "lotus_cobra",
            name: "Lotus Cobra",
            set_code: "ZNR",
            colors: &[Color::Green],
            mana_value: 2,
            rarity: Rarity::Rare,
            type_line: "Creature - Snake",
            oracle_text: "Landfall - Add one mana of any color.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "scute_swarm",
            name: "Scute Swarm",
            set_code: "ZNR",
            colors: &[Color::Green],
            mana_value: 3,
            rarity: Rarity::Rare,
            type_line: "Creature - Insect",
            oracle_text: "Landfall - Create a 1/1 green Insect token or a copy.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "tatyova_benthic",
            name: "Tatyova, Benthic Druid",
            set_code: "DOM",
            colors: &[Color::Blue, Color::Green],
            mana_value: 5,
            rarity: Rarity::Uncommon,
            type_line: "Legendary Creature - Merfolk Druid",
            oracle_text: "Landfall - Gain 1 life and draw a card.",
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::Single,
        }),
        make_seed(SeedCard {
            id: "entomb",
            name: "Entomb",
            set_code: "EMA",
            colors: &[Color::Black],
            mana_value: 1,
            rarity: Rarity::Rare,
            type_line: "Instant",
            oracle_text: "Search your library for a card and put it into your graveyard.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "reanimate",
            name: "Reanimate",
            set_code: "UMA",
            colors: &[Color::Black],
            mana_value: 1,
            rarity: Rarity::Rare,
            type_line: "Sorcery",
            oracle_text: "Put target creature card from a graveyard onto the battlefield under your control.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "eternal_witness",
            name: "Eternal Witness",
            set_code: "2X2",
            colors: &[Color::Green],
            mana_value: 3,
            rarity: Rarity::Uncommon,
            type_line: "Creature - Human Shaman",
            oracle_text: "When Eternal Witness enters, return target card from your graveyard to your hand.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "spore_frog",
            name: "Spore Frog",
            set_code: "MH1",
            colors: &[Color::Green],
            mana_value: 1,
            rarity: Rarity::Common,
            type_line: "Creature - Frog",
            oracle_text: "Sacrifice Spore Frog: Prevent all combat damage this turn.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "sakura_tribe_elder",
            name: "Sakura-Tribe Elder",
            set_code: "C20",
            colors: &[Color::Green],
            mana_value: 2,
            rarity: Rarity::Common,
            type_line: "Creature - Snake Shaman",
            oracle_text: "Sacrifice: search for a basic land card and put it onto the battlefield tapped.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        // Modern staples
        make_seed(SeedCard {
            id: "thoughtseize",
            name: "Thoughtseize",
            set_code: "2XM",
            colors: &[Color::Black],
            mana_value: 1,
            rarity: Rarity::Rare,
            type_line: "Sorcery",
            oracle_text: "Target player reveals their hand; choose a nonland card to discard.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "fatal_push",
            name: "Fatal Push",
            set_code: "AER",
            colors: &[Color::Black],
            mana_value: 1,
            rarity: Rarity::Uncommon,
            type_line: "Instant",
            oracle_text: "Destroy target creature if it has mana value 2 or less.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "bloodbraid_elf",
            name: "Bloodbraid Elf",
            set_code: "PCA",
            colors: &[Color::Red, Color::Green],
            mana_value: 4,
            rarity: Rarity::Uncommon,
            type_line: "Creature - Elf Berserker",
            oracle_text: "Haste. Cascade",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "abrupt_decay",
            name: "Abrupt Decay",
            set_code: "RTR",
            colors: &[Color::Black, Color::Green],
            mana_value: 2,
            rarity: Rarity::Rare,
            type_line: "Instant",
            oracle_text: "Destroy target nonland permanent with mana value 3 or less.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "kolaghans_command",
            name: "Kolaghan's Command",
            set_code: "DTK",
            colors: &[Color::Black, Color::Red],
            mana_value: 3,
            rarity: Rarity::Rare,
            type_line: "Instant",
            oracle_text: "Choose two modes.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        // Pauper commons
        make_seed(SeedCard {
            id: "ponder",
            name: "Ponder",
            set_code: "C18",
            colors: &[Color::Blue],
            mana_value: 1,
            rarity: Rarity::Common,
            type_line: "Sorcery",
            oracle_text: "Look at the top three cards of your library, then draw a card.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "spellstutter_sprite",
            name: "Spellstutter Sprite",
            set_code: "LRW",
            colors: &[Color::Blue],
            mana_value: 2,
            rarity: Rarity::Common,
            type_line: "Creature - Faerie Wizard",
            oracle_text: "Flash, flying. Counter target spell with mana value X or less.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "snap",
            name: "Snap",
            set_code: "ULG",
            colors: &[Color::Blue],
            mana_value: 2,
            rarity: Rarity::Common,
            type_line: "Instant",
            oracle_text: "Return target creature to its owner's hand. Untap up to two lands.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "faerie_miscreant",
            name: "Faerie Miscreant",
            set_code: "M20",
            colors: &[Color::Blue],
            mana_value: 1,
            rarity: Rarity::Common,
            type_line: "Creature - Faerie Rogue",
            oracle_text: "Flying. Draw a card if you control another Faerie Miscreant.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "augur_of_bolas",
            name: "Augur of Bolas",
            set_code: "WAR",
            colors: &[Color::Blue],
            mana_value: 2,
            rarity: Rarity::Common,
            type_line: "Creature - Merfolk Wizard",
            oracle_text: "Look at the top three cards of your library; reveal an instant or sorcery.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "hydroblast",
            name: "Hydroblast",
            set_code: "EMA",
            colors: &[Color::Blue],
            mana_value: 1,
            rarity: Rarity::Common,
            type_line: "Instant",
            oracle_text: "Counter target spell if it is red or destroy target red permanent.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "stormbound_geist",
            name: "Stormbound Geist",
            set_code: "DKA",
            colors: &[Color::Blue],
            mana_value: 3,
            rarity: Rarity::Common,
            type_line: "Creature - Spirit",
            oracle_text: "Flying, undying.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "relic_of_progenitus",
            name: "Relic of Progenitus",
            set_code: "ALA",
            colors: &[],
            mana_value: 1,
            rarity: Rarity::Common,
            type_line: "Artifact",
            oracle_text: "Exile target card from a graveyard.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_seed(SeedCard {
            id: "dispel",
            name: "Dispel",
            set_code: "BFZ",
            colors: &[Color::Blue],
            mana_value: 1,
            rarity: Rarity::Common,
            type_line: "Instant",
            oracle_text: "Counter target instant spell.",
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        }),
    ];

    for card in extras {
        let key = card.name.trim().to_ascii_lowercase();
        if seen.insert(key) {
            cards.push(card);
        }
    }

    CardCatalogSnapshot::new(cards)
}

const CMD_SPELLSLINGER_MTGA: &str = "\
About
Name Niv-Mizzet Spellslinger

Commander
1 Niv-Mizzet, Parun (GRN) 192

Deck
1 Sol Ring (C21) 263
1 Arcane Signet (C21) 234
1 Command Tower (C21) 284
1 Steam Vents (GRN) 257
1 Counterspell (MH2) 267
1 Brainstorm (STA) 13
1 Lightning Bolt (STA) 42
1 Opt (DOM) 60
1 Preordain (CMR) 84
1 Expressive Iteration (STX) 186
1 Fire // Ice (MH2) 290
1 Goblin Electromancer (GRN) 174
1 Guttersnipe (M19) 145
1 Young Pyromancer (2X2) 131
1 Swiftfoot Boots (CMR) 474
44 Island (DOM) 254
40 Mountain (DOM) 262
";

const CMD_TOKENS_MOXFIELD: &str = "\
Name: Rhys Tokens Go-Wide
COMMANDER:
1 Rhys the Redeemed (2XM) 213 *F*

DECK:
1 Sol Ring (C21) 263 *E*
1 Arcane Signet (C21) 234
1 Command Tower (C21) 284
1 Temple Garden (GRN) 258
1 Swords to Plowshares (STA) 10
1 Path to Exile (2XM) 25
1 Llanowar Elves (DOM) 168
1 Elvish Mystic (C14) 191
1 Parallel Lives (ISD) 199
1 Anointed Procession (AKH) 2
1 Beastmaster Ascension (ZEN) 159
1 Avenger of Zendikar (CMR) 422
1 Secure the Wastes (DTK) 36
1 Cultivate (CMR) 424
43 Plains (DOM) 250
42 Forest (DOM) 266
";

const CMD_ARISTOCRATS_ARCHIDEKT: &str = "\
1x Alesha, Who Smiles at Death (FRF) 90 [Commander{top}] #Commander ^Have,#37d67a^ *F*
1x Sol Ring (C21) 263 [Ramp] *E*
1x Arcane Signet (C21) 234 [Ramp]
1x Command Tower (C21) 284 [Land]
1x Blood Crypt (RNA) 245 [Land]
1x Syr Konrad, the Grim (ELD) 107 [Payoff]
1x Blood Artist (2X2) 70 [Drain]
1x Zulaport Cutthroat (BFZ) 126 [Drain]
1x Viscera Seer (CMR) 158 [SacOutlet]
1x Skullclamp (C20) 251 [Draw]
1x Cruel Celebrant (WAR) 188 [Drain]
1x Pitiless Plunderer (RIX) 81 [Ramp]
1x Swords to Plowshares (STA) 10 [Removal]
1x Lightning Bolt (STA) 42 [Removal]
1x Dark Ritual (STA) 26 [Ramp]
1x Fable of the Mirror-Breaker // Reflection of Kiki-Jiki (NEO) 141 [Value]
28x Plains (DOM) 250 [Land]
28x Swamp (DOM) 258 [Land]
28x Mountain (DOM) 262 [Land]
";

const CMD_VOLTRON_MTGGOLDFISH: &str = "\
// Name: Bruenor Voltron Equipment
// Commander
1 Bruenor Battlehammer <219> [AFR] (F)

// Companion
1 Zirda, the Dawnwaker <233> [IKO] (E)

// Main Deck
1 Sol Ring <263> [C21]
1 Arcane Signet <234> [C21]
1 Command Tower <284> [C21]
1 Sacred Foundry <254> [GRN]
1 Swiftfoot Boots <474> [CMR]
1 Lightning Greaves <267> [2XM]
1 Sword of Feast and Famine <296> [2XM] (F)
1 Colossus Hammer <223> [M20]
1 Sigarda's Aid <384> [CMR]
1 Puresteel Paladin <26> [2XM]
1 Sram, Senior Edificer <388> [CMR]
1 Swords to Plowshares <10> [STA]
1 Path to Exile <25> [2XM]
1 Lightning Bolt <42> [STA]
43 Plains <250> [DOM]
42 Mountain <262> [DOM]
";

const CMD_STAX_EDHREC: &str = "\
Commander
1x Grand Arbiter Augustin IV

Creatures (2)
1x Drannith Magistrate
1x Aven Mindcensor

Artifacts (4)
1x Sol Ring
1x Arcane Signet
1x Winter Orb
1x Static Orb

Enchantments (3)
1x Rhystic Study
1x Smothering Tithe
1x Blind Obedience

Instants (3)
1x Counterspell
1x Swords to Plowshares
1x Brainstorm

Lands (87)
1x Command Tower
1x Hallowed Fountain
43x Plains
42x Island
";

const CMD_RAMP_TAPPEDOUT: &str = "\
// Name: Aesi Landfall Ramp
// Commander
1x Aesi, Tyrant of Gyre Strait [CMR] *CMDR* *F*
// Mainboard
1x Sol Ring [C21] *E*
1x Arcane Signet [C21]
1x Command Tower [C21]
1x Breeding Pool [RNA]
1x Llanowar Elves [DOM]
1x Elvish Mystic [C14]
1x Cultivate [CMR] #Ramp
1x Kodama's Reach [CMR] #Ramp
1x Rampant Growth [CMR] #Ramp
1x Lotus Cobra [ZNR] #Landfall
1x Scute Swarm [ZNR] #Landfall
1x Counterspell [MH2] #Interaction
1x Brainstorm [STA] #Draw
1x Tatyova, Benthic Druid [DOM] #Landfall
1x Bala Ged Recovery // Bala Ged Sanctuary [ZNR] #Recursion
40x Island [DOM]
44x Forest [DOM]
";

const CMD_PARTNER_MOXFIELD: &str = "\
Name: Kraum and Silas Partner Grixis
Partner:
1 Kraum, Ludevic's Opus (C16) 34 *F*
1 Silas Renn, Seeker Adept (C16) 43 *E*

DECK:
1 Sol Ring (C21) 263
1 Arcane Signet (C21) 234
1 Command Tower (C21) 284
1 Watery Grave (GRN) 259
1 Counterspell (MH2) 267
1 Brainstorm (STA) 13
1 Lightning Bolt (STA) 42
1 Dark Ritual (STA) 26
1 Rhystic Study (JMP) 169
1 Syr Konrad, the Grim (ELD) 107
1 Opt (DOM) 60
1 Fire // Ice (MH2) 290
1 Ashiok, Dream Render (WAR) 228
29 Island (DOM) 254
28 Swamp (DOM) 258
28 Mountain (DOM) 262
";

const CMD_BACKGROUND_ARCHIDEKT: &str = "\
1x Jaheira, Friend of the Forest (CLB) 237 [Commander{top},Choose a Background] ^Have,#37d67a^
1x Agent of the Iron Throne (CLB) 107 [Commander{top},Background] ^Have,#37d67a^
1x Sol Ring (C21) 263 [Ramp] *F*
1x Arcane Signet (C21) 234 [Ramp]
1x Command Tower (C21) 284 [Land]
1x Overgrown Tomb (GRN) 253 [Land]
1x Llanowar Elves (DOM) 168 [Ramp]
1x Elvish Mystic (C14) 191 [Ramp]
1x Syr Konrad, the Grim (ELD) 107 [Payoff]
1x Dark Ritual (STA) 26 [Ramp]
1x Cultivate (CMR) 424 [Ramp]
1x Gray Merchant of Asphodel (THB) 99 [Payoff]
1x Blood Artist (2X2) 70 [Drain]
1x Zulaport Cutthroat (BFZ) 126 [Drain]
1x Skullclamp (C20) 251 [Draw]
42x Swamp (DOM) 258 [Land]
43x Forest (DOM) 266 [Land]
";

const CMD_DOCTORS_COMPANION_MTGGOLDFISH: &str = "\
// Name: Tenth Doctor and Rose Tyler
// Time Lord Doctor
1 The Tenth Doctor <166> [WHO] (F)
// Doctor's Companion
1 Rose Tyler <5> [WHO] (E)

// Main Deck
1 Sol Ring <263> [C21]
1 Arcane Signet <234> [C21]
1 Command Tower <284> [C21]
1 Hallowed Fountain <251> [RNA]
1 Counterspell <267> [MH2]
1 Brainstorm <13> [STA]
1 Lightning Bolt <42> [STA]
1 Swords to Plowshares <10> [STA]
1 Path to Exile <25> [2XM]
1 Rhystic Study <169> [JMP]
1 Swiftfoot Boots <474> [CMR]
1 Opt <60> [DOM]
1 Fire // Ice <290> [MH2]
29 Plains <250> [DOM]
28 Island <254> [DOM]
28 Mountain <262> [DOM]
";

const CMD_GRAVEYARD_MTGO: &str = "\
Commander
1 Meren of Clan Nel Toth

Deck
1 Sol Ring
1 Arcane Signet
1 Command Tower
1 Overgrown Tomb
1 Syr Konrad, the Grim
1 Gray Merchant of Asphodel
1 Llanowar Elves
1 Dark Ritual
1 Entomb
1 Reanimate
1 Eternal Witness
1 Spore Frog
1 The Eldest Reborn
1 Sakura-Tribe Elder
43 Swamp
42 Forest
";

const STD_BOROS_MTGA: &str = "\
About
Name Boros Midrange Standard

Deck
4 Lightning Bolt (STA) 42
4 Swords to Plowshares (STA) 10
4 Serra Angel (DOM) 33
4 Monastery Swiftspear (BRO) 144
4 Chandra, Torch of Defiance (KLD) 110
4 Aven Mindcensor (AKH) 5
4 Sacred Foundry (GRN) 254
4 Path to Exile (2XM) 25
14 Plains (DOM) 250
14 Mountain (DOM) 262

Sideboard
4 Blind Obedience (C17) 57
4 Drannith Magistrate (IKO) 11
4 Puresteel Paladin (2XM) 26
3 Swiftfoot Boots (CMR) 474
";

const MOD_JUND_MTGGOLDFISH: &str = "\
// Name: Jund Midrange Modern
// Main Deck
4 Tarmogoyf <235> [2XM]
4 Liliana of the Veil <105> [2X2] (F)
4 Lightning Bolt <42> [STA]
4 Thoughtseize <109> [2XM]
4 Fatal Push <57> [AER]
4 Bloodbraid Elf <84> [PCA]
4 Abrupt Decay <141> [RTR]
4 Kolaghan's Command <224> [DTK]
4 Blood Crypt <245> [RNA]
4 Overgrown Tomb <253> [GRN]
7 Swamp <258> [DOM]
7 Mountain <262> [DOM]
6 Forest <266> [DOM]

// Sideboard
4 Kitchen Finks <213> [UMA]
4 Manamorphose <208> [2XM]
4 Chandra, Torch of Defiance <110> [KLD]
3 Viscera Seer <158> [CMR]
";

const PAU_DELVER_MTGO: &str = "\
4 Delver of Secrets // Insectile Aberration
4 Counterspell
4 Brainstorm
4 Preordain
4 Opt
4 Spellstutter Sprite
4 Snap
4 Ponder
4 Faerie Miscreant
4 Augur of Bolas
20 Island

4 Hydroblast
4 Stormbound Geist
4 Relic of Progenitus
3 Dispel
";

const NEG_CMD_BANNED: &str = "\
COMMANDER:
1 Urza, Lord High Artificer (MH1) 75

DECK:
1 Mana Crypt (2XM) 270
1 Sol Ring (C21) 263
97 Island (DOM) 254
";

const NEG_CMD_COLOR_IDENTITY: &str = "\
COMMANDER:
1 Urza, Lord High Artificer (MH1) 75

DECK:
1 Lightning Bolt (STA) 42
1 Sol Ring (C21) 263
97 Island (DOM) 254
";

const NEG_CMD_INCOMPATIBLE_PAIR: &str = "\
1x Kraum, Ludevic's Opus (C16) 34 [Commander{top},Partner]
1x Agent of the Iron Throne (CLB) 107 [Commander{top},Background]
1x Sol Ring (C21) 263 [Ramp]
97x Island (DOM) 254 [Land]
";

const NEG_CMD_WRONG_SIZE: &str = "\
COMMANDER:
1 Urza, Lord High Artificer (MH1) 75

DECK:
1 Sol Ring (C21) 263
58 Island (DOM) 254
";

const NEG_CMD_DUPLICATE_SINGLETON: &str = "\
COMMANDER:
1 Urza, Lord High Artificer (MH1) 75

DECK:
2 Sol Ring (C21) 263
97 Island (DOM) 254
";

const NEG_PAUPER_RARE: &str = "\
4 Tarmogoyf
4 Counterspell
4 Brainstorm
48 Island
";

const NEG_STARTER_ANTE: &str = "\
COMMANDER:
1 Urza, Lord High Artificer (MH1) 75

DECK:
1 Sol Ring (C21) 263
98 Island (DOM) 254
";

const NEG_STD_BANNED: &str = "\
About
Name Banned Standard Check

Deck
4 Fable of the Mirror-Breaker (NEO) 141
4 Lightning Bolt (STA) 42
52 Mountain (DOM) 262
";

/// Returns all built-in positive and negative corpus fixtures in deterministic order.
#[must_use]
pub fn builtin_corpus_fixtures() -> Vec<CorpusFixture> {
    vec![
        // 10 Commander archetypes covering all 7 text interchange formats
        CorpusFixture {
            id: "cmd-spellslinger".to_owned(),
            title: "Niv-Mizzet Spellslinger (Izzet)".to_owned(),
            format: CorpusFormat::Commander,
            archetype: Some(CommanderArchetype::Spellslinger),
            importer_format: UniversalDeckFormat::MtgaText,
            expect_auto_detect: true,
            raw_text: CMD_SPELLSLINGER_MTGA.to_owned(),
            expected_commanders: 1,
            expected_mainboard: 99,
            expected_sideboard: 0,
            expected_companions: 0,
            expected_pairing: Some(CommanderPairingVerdict::Solo),
            negative_expectation: None,
            rule0_template: Rule0ConfigTemplate::strict_closed(),
        },
        CorpusFixture {
            id: "cmd-tokens-gowide".to_owned(),
            title: "Rhys Tokens Go-Wide (Selesnya)".to_owned(),
            format: CorpusFormat::Commander,
            archetype: Some(CommanderArchetype::TokensGoWide),
            importer_format: UniversalDeckFormat::MoxfieldText,
            expect_auto_detect: true,
            raw_text: CMD_TOKENS_MOXFIELD.to_owned(),
            expected_commanders: 1,
            expected_mainboard: 99,
            expected_sideboard: 0,
            expected_companions: 0,
            expected_pairing: Some(CommanderPairingVerdict::Solo),
            negative_expectation: None,
            rule0_template: Rule0ConfigTemplate::strict_closed(),
        },
        CorpusFixture {
            id: "cmd-aristocrats".to_owned(),
            title: "Alesha Aristocrats (Mardu)".to_owned(),
            format: CorpusFormat::Commander,
            archetype: Some(CommanderArchetype::Aristocrats),
            importer_format: UniversalDeckFormat::ArchidektText,
            expect_auto_detect: true,
            raw_text: CMD_ARISTOCRATS_ARCHIDEKT.to_owned(),
            expected_commanders: 1,
            expected_mainboard: 99,
            expected_sideboard: 0,
            expected_companions: 0,
            expected_pairing: Some(CommanderPairingVerdict::Solo),
            negative_expectation: None,
            rule0_template: Rule0ConfigTemplate::strict_closed(),
        },
        CorpusFixture {
            id: "cmd-voltron".to_owned(),
            title: "Bruenor Voltron Equipment (Boros + Companion)".to_owned(),
            format: CorpusFormat::Commander,
            archetype: Some(CommanderArchetype::Voltron),
            importer_format: UniversalDeckFormat::MtggoldfishText,
            expect_auto_detect: true,
            raw_text: CMD_VOLTRON_MTGGOLDFISH.to_owned(),
            expected_commanders: 1,
            expected_mainboard: 99,
            expected_sideboard: 0,
            expected_companions: 1,
            expected_pairing: Some(CommanderPairingVerdict::Solo),
            negative_expectation: None,
            rule0_template: Rule0ConfigTemplate::strict_closed(),
        },
        CorpusFixture {
            id: "cmd-stax-control".to_owned(),
            title: "Grand Arbiter Stax Control (Azorius)".to_owned(),
            format: CorpusFormat::Commander,
            archetype: Some(CommanderArchetype::StaxControl),
            importer_format: UniversalDeckFormat::EdhrecText,
            expect_auto_detect: true,
            raw_text: CMD_STAX_EDHREC.to_owned(),
            expected_commanders: 1,
            expected_mainboard: 99,
            expected_sideboard: 0,
            expected_companions: 0,
            expected_pairing: Some(CommanderPairingVerdict::Solo),
            negative_expectation: None,
            rule0_template: Rule0ConfigTemplate::strict_closed(),
        },
        CorpusFixture {
            id: "cmd-ramp-landfall".to_owned(),
            title: "Aesi Ramp Landfall (Simic)".to_owned(),
            format: CorpusFormat::Commander,
            archetype: Some(CommanderArchetype::RampLandfall),
            importer_format: UniversalDeckFormat::TappedOutText,
            expect_auto_detect: true,
            raw_text: CMD_RAMP_TAPPEDOUT.to_owned(),
            expected_commanders: 1,
            expected_mainboard: 99,
            expected_sideboard: 0,
            expected_companions: 0,
            expected_pairing: Some(CommanderPairingVerdict::Solo),
            negative_expectation: None,
            rule0_template: Rule0ConfigTemplate::strict_closed(),
        },
        CorpusFixture {
            id: "cmd-partner-pairing".to_owned(),
            title: "Kraum + Silas Partner Pairing (Grixis)".to_owned(),
            format: CorpusFormat::Commander,
            archetype: Some(CommanderArchetype::PartnerPairing),
            importer_format: UniversalDeckFormat::MoxfieldText,
            expect_auto_detect: false,
            raw_text: CMD_PARTNER_MOXFIELD.to_owned(),
            expected_commanders: 2,
            expected_mainboard: 98,
            expected_sideboard: 0,
            expected_companions: 0,
            expected_pairing: Some(CommanderPairingVerdict::ValidPartnerPair),
            negative_expectation: None,
            rule0_template: Rule0ConfigTemplate::strict_closed(),
        },
        CorpusFixture {
            id: "cmd-choose-a-background".to_owned(),
            title: "Jaheira + Agent of the Iron Throne (Golgari Background)".to_owned(),
            format: CorpusFormat::Commander,
            archetype: Some(CommanderArchetype::ChooseABackground),
            importer_format: UniversalDeckFormat::ArchidektText,
            expect_auto_detect: true,
            raw_text: CMD_BACKGROUND_ARCHIDEKT.to_owned(),
            expected_commanders: 2,
            expected_mainboard: 98,
            expected_sideboard: 0,
            expected_companions: 0,
            expected_pairing: Some(CommanderPairingVerdict::ValidBackgroundPair),
            negative_expectation: None,
            rule0_template: Rule0ConfigTemplate::strict_closed(),
        },
        CorpusFixture {
            id: "cmd-doctors-companion".to_owned(),
            title: "The Tenth Doctor + Rose Tyler (Jeskai Doctor's Companion)".to_owned(),
            format: CorpusFormat::Commander,
            archetype: Some(CommanderArchetype::DoctorsCompanion),
            importer_format: UniversalDeckFormat::MtggoldfishText,
            expect_auto_detect: true,
            raw_text: CMD_DOCTORS_COMPANION_MTGGOLDFISH.to_owned(),
            expected_commanders: 2,
            expected_mainboard: 98,
            expected_sideboard: 0,
            expected_companions: 0,
            expected_pairing: Some(CommanderPairingVerdict::ValidDoctorsCompanionPair),
            negative_expectation: None,
            rule0_template: Rule0ConfigTemplate::strict_closed(),
        },
        CorpusFixture {
            id: "cmd-graveyard-combo".to_owned(),
            title: "Meren Graveyard Combo (Golgari)".to_owned(),
            format: CorpusFormat::Commander,
            archetype: Some(CommanderArchetype::GraveyardCombo),
            importer_format: UniversalDeckFormat::MtgoText,
            expect_auto_detect: false,
            raw_text: CMD_GRAVEYARD_MTGO.to_owned(),
            expected_commanders: 1,
            expected_mainboard: 99,
            expected_sideboard: 0,
            expected_companions: 0,
            expected_pairing: Some(CommanderPairingVerdict::Solo),
            negative_expectation: None,
            rule0_template: Rule0ConfigTemplate::strict_closed(),
        },
        // Constructed 60-card tournament formats
        CorpusFixture {
            id: "std-boros-midrange".to_owned(),
            title: "Boros Midrange (Standard)".to_owned(),
            format: CorpusFormat::Standard,
            archetype: None,
            importer_format: UniversalDeckFormat::MtgaText,
            expect_auto_detect: true,
            raw_text: STD_BOROS_MTGA.to_owned(),
            expected_commanders: 0,
            expected_mainboard: 60,
            expected_sideboard: 15,
            expected_companions: 0,
            expected_pairing: None,
            negative_expectation: None,
            rule0_template: Rule0ConfigTemplate::strict_closed(),
        },
        CorpusFixture {
            id: "mod-jund-midrange".to_owned(),
            title: "Jund Midrange (Modern)".to_owned(),
            format: CorpusFormat::Modern,
            archetype: None,
            importer_format: UniversalDeckFormat::MtggoldfishText,
            expect_auto_detect: true,
            raw_text: MOD_JUND_MTGGOLDFISH.to_owned(),
            expected_commanders: 0,
            expected_mainboard: 60,
            expected_sideboard: 15,
            expected_companions: 0,
            expected_pairing: None,
            negative_expectation: None,
            rule0_template: Rule0ConfigTemplate::strict_closed(),
        },
        CorpusFixture {
            id: "pau-mono-blue-delver".to_owned(),
            title: "Mono-Blue Delver (Pauper)".to_owned(),
            format: CorpusFormat::Pauper,
            archetype: None,
            importer_format: UniversalDeckFormat::MtgoText,
            expect_auto_detect: true,
            raw_text: PAU_DELVER_MTGO.to_owned(),
            expected_commanders: 0,
            expected_mainboard: 60,
            expected_sideboard: 15,
            expected_companions: 0,
            expected_pairing: None,
            negative_expectation: None,
            rule0_template: Rule0ConfigTemplate::strict_closed(),
        },
        // Negative fail-closed fixtures
        CorpusFixture {
            id: "neg-empty-input".to_owned(),
            title: "Negative: Empty Decklist Input".to_owned(),
            format: CorpusFormat::Commander,
            archetype: None,
            importer_format: UniversalDeckFormat::MtgoText,
            expect_auto_detect: false,
            raw_text: "   \n\t\n".to_owned(),
            expected_commanders: 0,
            expected_mainboard: 0,
            expected_sideboard: 0,
            expected_companions: 0,
            expected_pairing: None,
            negative_expectation: Some(NegativeExpectation::EmptyInput),
            rule0_template: Rule0ConfigTemplate::strict_closed(),
        },
        CorpusFixture {
            id: "neg-cmd-banned-card".to_owned(),
            title: "Negative: Commander Standard Banlist Violation (Mana Crypt)".to_owned(),
            format: CorpusFormat::Commander,
            archetype: None,
            importer_format: UniversalDeckFormat::MoxfieldText,
            expect_auto_detect: true,
            raw_text: NEG_CMD_BANNED.to_owned(),
            expected_commanders: 1,
            expected_mainboard: 99,
            expected_sideboard: 0,
            expected_companions: 0,
            expected_pairing: Some(CommanderPairingVerdict::Solo),
            negative_expectation: Some(NegativeExpectation::StandardBanlistViolation),
            rule0_template: Rule0ConfigTemplate::strict_closed(),
        },
        CorpusFixture {
            id: "neg-cmd-house-ban-override".to_owned(),
            title: "Negative: House Ban Overrides Unban (Mana Crypt)".to_owned(),
            format: CorpusFormat::Commander,
            archetype: None,
            importer_format: UniversalDeckFormat::MoxfieldText,
            expect_auto_detect: true,
            raw_text: NEG_CMD_BANNED.to_owned(),
            expected_commanders: 1,
            expected_mainboard: 99,
            expected_sideboard: 0,
            expected_companions: 0,
            expected_pairing: Some(CommanderPairingVerdict::Solo),
            negative_expectation: Some(NegativeExpectation::HouseBanOverridesUnban),
            rule0_template: Rule0ConfigTemplate {
                banlist: BanlistPolicyTemplate {
                    use_ruleset_banlist: true,
                    disable_banlist: false,
                    unbanned_cards: vec!["Mana Crypt".to_owned()],
                    house_banned_cards: vec!["Mana Crypt".to_owned()],
                },
                ..Rule0ConfigTemplate::strict_closed()
            },
        },
        CorpusFixture {
            id: "neg-cmd-color-identity".to_owned(),
            title: "Negative: Commander Color Identity Violation (Bolt in Mono-U)".to_owned(),
            format: CorpusFormat::Commander,
            archetype: None,
            importer_format: UniversalDeckFormat::MoxfieldText,
            expect_auto_detect: true,
            raw_text: NEG_CMD_COLOR_IDENTITY.to_owned(),
            expected_commanders: 1,
            expected_mainboard: 99,
            expected_sideboard: 0,
            expected_companions: 0,
            expected_pairing: Some(CommanderPairingVerdict::Solo),
            negative_expectation: Some(NegativeExpectation::ColorIdentityViolation),
            rule0_template: Rule0ConfigTemplate::strict_closed(),
        },
        CorpusFixture {
            id: "neg-cmd-incompatible-pair".to_owned(),
            title: "Negative: Incompatible Partner + Background Pairing".to_owned(),
            format: CorpusFormat::Commander,
            archetype: None,
            importer_format: UniversalDeckFormat::ArchidektText,
            expect_auto_detect: true,
            raw_text: NEG_CMD_INCOMPATIBLE_PAIR.to_owned(),
            expected_commanders: 2,
            expected_mainboard: 98,
            expected_sideboard: 0,
            expected_companions: 0,
            expected_pairing: None,
            negative_expectation: Some(NegativeExpectation::IncompatiblePairing),
            rule0_template: Rule0ConfigTemplate::strict_closed(),
        },
        CorpusFixture {
            id: "neg-cmd-wrong-size".to_owned(),
            title: "Negative: Commander Under 100 Cards".to_owned(),
            format: CorpusFormat::Commander,
            archetype: None,
            importer_format: UniversalDeckFormat::MoxfieldText,
            expect_auto_detect: true,
            raw_text: NEG_CMD_WRONG_SIZE.to_owned(),
            expected_commanders: 1,
            expected_mainboard: 59,
            expected_sideboard: 0,
            expected_companions: 0,
            expected_pairing: Some(CommanderPairingVerdict::Solo),
            negative_expectation: Some(NegativeExpectation::DeckSizeViolation),
            rule0_template: Rule0ConfigTemplate::strict_closed(),
        },
        CorpusFixture {
            id: "neg-cmd-duplicate-singleton".to_owned(),
            title: "Negative: Commander Singleton Violation (2x Sol Ring)".to_owned(),
            format: CorpusFormat::Commander,
            archetype: None,
            importer_format: UniversalDeckFormat::MoxfieldText,
            expect_auto_detect: true,
            raw_text: NEG_CMD_DUPLICATE_SINGLETON.to_owned(),
            expected_commanders: 1,
            expected_mainboard: 99,
            expected_sideboard: 0,
            expected_companions: 0,
            expected_pairing: Some(CommanderPairingVerdict::Solo),
            negative_expectation: Some(NegativeExpectation::CopyLimitViolation),
            rule0_template: Rule0ConfigTemplate::strict_closed(),
        },
        CorpusFixture {
            id: "neg-pauper-rare-card".to_owned(),
            title: "Negative: Pauper Rarity Gate Violation (Tarmogoyf)".to_owned(),
            format: CorpusFormat::Pauper,
            archetype: None,
            importer_format: UniversalDeckFormat::MtgoText,
            expect_auto_detect: true,
            raw_text: NEG_PAUPER_RARE.to_owned(),
            expected_commanders: 0,
            expected_mainboard: 60,
            expected_sideboard: 0,
            expected_companions: 0,
            expected_pairing: None,
            negative_expectation: Some(NegativeExpectation::RarityDisallowed),
            rule0_template: Rule0ConfigTemplate::strict_closed(),
        },
        CorpusFixture {
            id: "neg-starter-ante-stake".to_owned(),
            title: "Negative: Soulbound Starter Deck Ante Stake Blocked".to_owned(),
            format: CorpusFormat::Commander,
            archetype: None,
            importer_format: UniversalDeckFormat::MoxfieldText,
            expect_auto_detect: true,
            raw_text: NEG_STARTER_ANTE.to_owned(),
            expected_commanders: 1,
            expected_mainboard: 99,
            expected_sideboard: 0,
            expected_companions: 0,
            expected_pairing: Some(CommanderPairingVerdict::Solo),
            negative_expectation: Some(NegativeExpectation::StarterAnteBlocked),
            rule0_template: Rule0ConfigTemplate {
                ante_mode: AnteRulesetMode::EnabledUnanimousOnly,
                is_starter_deck: true,
                attempt_stake_starter_deck: true,
                soulbound_cards: vec!["Sol Ring".to_owned()],
                ..Rule0ConfigTemplate::strict_closed()
            },
        },
        CorpusFixture {
            id: "neg-std-banned-card".to_owned(),
            title: "Negative: Standard Banlist Violation (Fable)".to_owned(),
            format: CorpusFormat::Standard,
            archetype: None,
            importer_format: UniversalDeckFormat::MtgaText,
            expect_auto_detect: true,
            raw_text: NEG_STD_BANNED.to_owned(),
            expected_commanders: 0,
            expected_mainboard: 60,
            expected_sideboard: 0,
            expected_companions: 0,
            expected_pairing: None,
            negative_expectation: Some(NegativeExpectation::StandardBanlistViolation),
            rule0_template: Rule0ConfigTemplate::strict_closed(),
        },
    ]
}
