//! Built-in MTG and HSR format rulesets, banlists, restricted lists, and rarity policies.

use std::collections::BTreeSet;
use std::fmt;

use ef_mtg_deckbuilder::Rarity;
use serde::{Deserialize, Serialize};

/// Canonical identifier for every built-in constructed and Commander format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FormatId {
    /// Classic 4-player Elder Dragon Highlander (100 cards, singleton, 40 life).
    Commander,
    /// Rotating 60-card constructed format (4-of, 20 life, 15 sideboard).
    Standard,
    /// Non-rotating 60-card Modern format (4-of, 20 life, 15 sideboard).
    Modern,
    /// Eternal 60-card Legacy format (4-of, 20 life, 15 sideboard).
    Legacy,
    /// Eternal 60-card Vintage format with a Restricted (1-of) list.
    Vintage,
    /// 60-card Commons-only constructed format.
    Pauper,
    /// Non-rotating 60-card Pioneer format (4-of, 20 life, 15 sideboard).
    Pioneer,
    /// 60-card singleton format with Planeswalker commander and Signature Spell.
    Oathbreaker,
    /// 60-card singleton Commander/Planeswalker format (25 life).
    Brawl,
    /// 50-card singleton Commander format with mana value cap of 3 (25 life).
    TinyLeaders,
    /// 100-card singleton format with an uncommon creature commander and commons-only 99.
    PauperCommander,
    /// 100-card Commander ruleset with HSR planar flavor enabled.
    HsrPlanarCommander,
    /// Unrestricted sandbox format (no banlist, no color identity, no copy limit).
    Sandbox,
}

impl FormatId {
    /// All 13 built-in formats in canonical display order.
    pub const ALL: [Self; 13] = [
        Self::Commander,
        Self::Standard,
        Self::Modern,
        Self::Legacy,
        Self::Vintage,
        Self::Pauper,
        Self::Pioneer,
        Self::Oathbreaker,
        Self::Brawl,
        Self::TinyLeaders,
        Self::PauperCommander,
        Self::HsrPlanarCommander,
        Self::Sandbox,
    ];

    /// Stable kebab-case slug matching lobby and UI format selectors.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Commander => "commander",
            Self::Standard => "standard",
            Self::Modern => "modern",
            Self::Legacy => "legacy",
            Self::Vintage => "vintage",
            Self::Pauper => "pauper",
            Self::Pioneer => "pioneer",
            Self::Oathbreaker => "oathbreaker",
            Self::Brawl => "brawl",
            Self::TinyLeaders => "tiny-leaders",
            Self::PauperCommander => "pauper-commander",
            Self::HsrPlanarCommander => "hsr-planar-commander",
            Self::Sandbox => "sandbox",
        }
    }

    /// Human-readable display label.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Commander => "Commander (EDH)",
            Self::Standard => "Standard",
            Self::Modern => "Modern",
            Self::Legacy => "Legacy",
            Self::Vintage => "Vintage",
            Self::Pauper => "Pauper",
            Self::Pioneer => "Pioneer",
            Self::Oathbreaker => "Oathbreaker",
            Self::Brawl => "Brawl",
            Self::TinyLeaders => "Tiny Leaders",
            Self::PauperCommander => "Pauper Commander (PDH)",
            Self::HsrPlanarCommander => "HSR Planar Commander",
            Self::Sandbox => "Sandbox (Anything Goes)",
        }
    }

    /// Parses a format slug (case-insensitive, accepts underscores or hyphens).
    #[must_use]
    pub fn parse_slug(raw: &str) -> Option<Self> {
        let normalized = raw.trim().to_ascii_lowercase().replace('_', "-");
        match normalized.as_str() {
            "commander" | "edh" => Some(Self::Commander),
            "standard" => Some(Self::Standard),
            "modern" => Some(Self::Modern),
            "legacy" => Some(Self::Legacy),
            "vintage" => Some(Self::Vintage),
            "pauper" => Some(Self::Pauper),
            "pioneer" => Some(Self::Pioneer),
            "oathbreaker" => Some(Self::Oathbreaker),
            "brawl" => Some(Self::Brawl),
            "tiny-leaders" | "tinyleaders" => Some(Self::TinyLeaders),
            "pauper-commander" | "paupercommander" | "pdh" => Some(Self::PauperCommander),
            "hsr-planar-commander" | "hsrplanarcommander" => Some(Self::HsrPlanarCommander),
            "sandbox" => Some(Self::Sandbox),
            _ => None,
        }
    }

    /// Returns `true` for formats that use a command zone and count commanders toward deck size.
    #[must_use]
    pub const fn uses_command_zone(self) -> bool {
        matches!(
            self,
            Self::Commander
                | Self::Oathbreaker
                | Self::Brawl
                | Self::TinyLeaders
                | Self::PauperCommander
                | Self::HsrPlanarCommander
        )
    }
}

impl fmt::Display for FormatId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

/// Rules governing command-zone slot eligibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommanderMode {
    /// Format does not require or use a commander.
    None,
    /// Legendary creature (or card with explicit commander text), optional Partner pair.
    SingleOrPartner,
    /// Planeswalker commander plus 1 instant/sorcery Signature Spell.
    PlaneswalkerPlusSignatureSpell,
    /// Legendary creature or Planeswalker commander.
    SingleOrPlaneswalker,
    /// Uncommon creature commander (legendary or non-legendary).
    UncommonCreature,
    /// Any creature or planeswalker may act as commander (Sandbox / house rule).
    Unrestricted,
}

/// Rarity gate applied to non-commander cards in a format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RarityRestriction {
    /// All print rarities are allowed.
    Any,
    /// Only `Common` cards are allowed in the main deck (and sideboard).
    CommonsOnly,
}

impl RarityRestriction {
    /// Checks whether `rarity` satisfies this restriction.
    #[must_use]
    pub const fn allows(self, rarity: Rarity) -> bool {
        match self {
            Self::Any => true,
            Self::CommonsOnly => matches!(rarity, Rarity::Common),
        }
    }

    /// Short human-readable label for diffs and UI badges.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Any => "Any rarity",
            Self::CommonsOnly => "Commons only",
        }
    }
}

/// Deck size and copy-limit constraints for a format.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckSizePolicy {
    /// Minimum deck size (total incl. commanders for command-zone formats, mainboard otherwise).
    pub min_deck_size: u32,
    /// Optional maximum deck size (`Some(n)` enforces an exact cap when equal to `min_deck_size`).
    pub max_deck_size: Option<u32>,
    /// Maximum sideboard size (`None` = unrestricted).
    pub max_sideboard_size: Option<u32>,
    /// Maximum copies of any non-basic card (`None` = unrestricted).
    pub copy_limit: Option<u32>,
    /// Optional maximum mana value (e.g., `Some(3)` for Tiny Leaders).
    pub max_mana_value: Option<u32>,
}

/// Flavor tag for planar Commander variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanarFlavor {
    /// Standard MTG rules flavor.
    Standard,
    /// HSR planar Commander flavor.
    HsrPlanar,
}

/// Color identity enforcement rules for command-zone formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ColorIdentityPolicy {
    /// Enforce strict commander color identity on deck cards.
    pub enforce_color_identity: bool,
    /// Allow hybrid mana cards when at least one half fits commander identity.
    pub hybrid_counts_as_either_color: bool,
}

/// Command-zone and color-identity policy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderPolicy {
    /// Command-zone eligibility mode.
    pub mode: CommanderMode,
    /// Color identity and hybrid mana policy.
    pub color_identity: ColorIdentityPolicy,
    /// Override permitting planeswalkers as commanders in addition to `mode`.
    pub allow_planeswalker_commander: bool,
    /// Override permitting any creature (legendary or not) as commander.
    pub allow_any_creature_commander: bool,
    /// Exempt command-zone casts from accumulating commander tax.
    pub free_commander_tax: bool,
    /// Planar Commander flavor marker.
    pub planar_flavor: PlanarFlavor,
}

impl CommanderPolicy {
    /// Policy for formats without a command zone.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            mode: CommanderMode::None,
            color_identity: ColorIdentityPolicy {
                enforce_color_identity: false,
                hybrid_counts_as_either_color: false,
            },
            allow_planeswalker_commander: false,
            allow_any_creature_commander: false,
            free_commander_tax: false,
            planar_flavor: PlanarFlavor::Standard,
        }
    }

    /// Returns `true` when this policy requires a commander slot.
    #[must_use]
    pub const fn requires_commander(&self) -> bool {
        !matches!(self.mode, CommanderMode::None | CommanderMode::Unrestricted)
    }

    /// Returns `true` when a Signature Spell must accompany the commander.
    #[must_use]
    pub const fn requires_signature_spell(&self) -> bool {
        matches!(self.mode, CommanderMode::PlaneswalkerPlusSignatureSpell)
    }

    /// Returns `true` when HSR planar flavor is enabled.
    #[must_use]
    pub const fn is_hsr_planar(&self) -> bool {
        matches!(self.planar_flavor, PlanarFlavor::HsrPlanar)
    }
}

/// Complete built-in ruleset definition before any Lobby Admin Rule-0 overrides.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormatRuleset {
    /// Format identifier.
    pub format_id: FormatId,
    /// Display name.
    pub display_name: String,
    /// Starting life total per player.
    pub starting_life: i32,
    /// Whether the format uses a deck count that includes the commander zone.
    pub includes_commander_in_size: bool,
    /// Deck size, sideboard, copy limit, and mana value cap rules.
    pub deck_size: DeckSizePolicy,
    /// Command-zone, color identity, and planar flavor rules.
    pub commander: CommanderPolicy,
    /// Card rarity restriction for non-commander slots.
    pub rarity_restriction: RarityRestriction,
    /// Canonical banned card names (stored sorted for deterministic hashing).
    pub banned_cards: BTreeSet<String>,
    /// Canonical restricted (1-of) card names (stored sorted for deterministic hashing).
    pub restricted_cards: BTreeSet<String>,
}

impl FormatRuleset {
    /// Returns `true` when `card_name` appears in the format's built-in banlist (case-insensitive).
    #[must_use]
    pub fn is_banned(&self, card_name: &str) -> bool {
        let needle = normalize_card_name(card_name);
        self.banned_cards
            .iter()
            .any(|entry| normalize_card_name(entry) == needle)
    }

    /// Returns `true` when `card_name` appears in the format's built-in restricted list.
    #[must_use]
    pub fn is_restricted(&self, card_name: &str) -> bool {
        let needle = normalize_card_name(card_name);
        self.restricted_cards
            .iter()
            .any(|entry| normalize_card_name(entry) == needle)
    }
}

/// Normalizes a card name for case-insensitive, whitespace-collapsed comparisons,
/// stripping invisible zero-width and bidirectional formatting characters to prevent
/// banlist or copy-limit bypasses.
#[must_use]
pub fn normalize_card_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut pending_space = false;
    for ch in name.chars() {
        if ch.is_whitespace() {
            if !out.is_empty() {
                pending_space = true;
            }
            continue;
        }
        if ch.is_control()
            || matches!(
                ch,
                '\u{00AD}'
                    | '\u{061C}'
                    | '\u{180E}'
                    | '\u{200B}'..='\u{200F}'
                    | '\u{202A}'..='\u{202E}'
                    | '\u{2060}'..='\u{2069}'
                    | '\u{FEFF}'
            )
        {
            continue;
        }
        if pending_space {
            out.push(' ');
            pending_space = false;
        }
        out.push(ch.to_ascii_lowercase());
    }
    out
}

fn card_set(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|&n| n.to_owned()).collect()
}

const COMMANDER_BANLIST: &[&str] = &[
    "Ancestral Recall",
    "Balance",
    "Biorhythm",
    "Black Lotus",
    "Braids, Cabal Minion",
    "Channel",
    "Chaos Orb",
    "Coalition Victory",
    "Dockside Extortionist",
    "Emrakul, the Aeons Torn",
    "Erayo, Soratami Ascendant",
    "Fastbond",
    "Flash",
    "Gifts Ungiven",
    "Golos, Tireless Pilgrim",
    "Griselbrand",
    "Hullbreacher",
    "Iona, Shield of Emeria",
    "Jeweled Lotus",
    "Karakas",
    "Leovold, Emissary of Trest",
    "Library of Alexandria",
    "Limited Resources",
    "Lutri, the Spellchaser",
    "Mana Crypt",
    "Mox Emerald",
    "Mox Jet",
    "Mox Pearl",
    "Mox Ruby",
    "Mox Sapphire",
    "Nadu, Winged Wisdom",
    "Panoptic Mirror",
    "Paradox Engine",
    "Primeval Titan",
    "Prophet of Kruphix",
    "Recurring Nightmare",
    "Rofellos, Llanowar Emissary",
    "Shahrazad",
    "Sundering Titan",
    "Sway of the Stars",
    "Sylvan Primordial",
    "Time Vault",
    "Time Walk",
    "Tinker",
    "Tolarian Academy",
    "Trade Secrets",
    "Upheaval",
    "Yawgmoth's Bargain",
];

const STANDARD_BANLIST: &[&str] = &[
    "Fable of the Mirror-Breaker",
    "Invoke Despair",
    "Reckoner Bankbuster",
    "The Meathook Massacre",
];

const MODERN_BANLIST: &[&str] = &[
    "Ancient Den",
    "Arcum's Astrolabe",
    "Blazing Shoal",
    "Bridge from Below",
    "Chrome Mox",
    "Dark Depths",
    "Deathrite Shaman",
    "Dig Through Time",
    "Dread Return",
    "Eye of Ugin",
    "Field of the Dead",
    "Fury",
    "Gitaxian Probe",
    "Glimpse of Nature",
    "Golgari Grave-Troll",
    "Grief",
    "Hogaak, Arisen Necropolis",
    "Hypergenesis",
    "Krark-Clan Ironworks",
    "Lurrus of the Dream-Den",
    "Mental Misstep",
    "Mox Opal",
    "Mycosynth Lattice",
    "Nadu, Winged Wisdom",
    "Oko, Thief of Crowns",
    "Once Upon a Time",
    "Ponder",
    "Second Sunrise",
    "Seething Song",
    "Sensei's Divining Top",
    "Simian Spirit Guide",
    "Skullclamp",
    "Summer Bloom",
    "The One Ring",
    "Tibalt's Trickery",
    "Treasure Cruise",
    "Umezawa's Jitte",
    "Uro, Titan of Nature's Wrath",
    "Violent Outburst",
    "Yorion, Sky Nomad",
];

const LEGACY_BANLIST: &[&str] = &[
    "Ancestral Recall",
    "Balance",
    "Bazaar of Baghdad",
    "Black Lotus",
    "Channel",
    "Deathrite Shaman",
    "Demonic Consultation",
    "Demonic Tutor",
    "Dig Through Time",
    "Dreadhorde Arcanist",
    "Earthcraft",
    "Expressive Iteration",
    "Fastbond",
    "Flash",
    "Gitaxian Probe",
    "Grief",
    "Gush",
    "Hermit Druid",
    "Imperial Seal",
    "Library of Alexandria",
    "Lurrus of the Dream-Den",
    "Mana Crypt",
    "Mana Drain",
    "Mana Vault",
    "Mental Misstep",
    "Mind's Desire",
    "Mishra's Workshop",
    "Mox Emerald",
    "Mox Jet",
    "Mox Pearl",
    "Mox Ruby",
    "Mox Sapphire",
    "Mystical Tutor",
    "Necropotence",
    "Oath of Druids",
    "Oko, Thief of Crowns",
    "Ragavan, Nimble Pilferer",
    "Sensei's Divining Top",
    "Skullclamp",
    "Sol Ring",
    "Strip Mine",
    "Survival of the Fittest",
    "Time Vault",
    "Time Walk",
    "Timetwister",
    "Tinker",
    "Tolarian Academy",
    "Treasure Cruise",
    "Underworld Breach",
    "Vampiric Tutor",
    "Wheel of Fortune",
    "White Plume Adventurer",
    "Windfall",
    "Wrenn and Six",
    "Yawgmoth's Bargain",
    "Yawgmoth's Will",
];

const VINTAGE_BANLIST: &[&str] = &["Chaos Orb", "Falling Star", "Shahrazad"];

const VINTAGE_RESTRICTED: &[&str] = &[
    "Ancestral Recall",
    "Balance",
    "Black Lotus",
    "Brainstorm",
    "Chalice of the Void",
    "Channel",
    "Demonic Consultation",
    "Demonic Tutor",
    "Dig Through Time",
    "Flash",
    "Gitaxian Probe",
    "Gush",
    "Imperial Seal",
    "Karn, the Great Creator",
    "Library of Alexandria",
    "Lion's Eye Diamond",
    "Lotus Petal",
    "Mana Crypt",
    "Mana Vault",
    "Memory Jar",
    "Mental Misstep",
    "Merchant Scroll",
    "Mind's Desire",
    "Monastery Mentor",
    "Mox Emerald",
    "Mox Jet",
    "Mox Pearl",
    "Mox Ruby",
    "Mox Sapphire",
    "Mystic Forge",
    "Mystical Tutor",
    "Narset, Parter of Veils",
    "Necropotence",
    "Ponder",
    "Sol Ring",
    "Strip Mine",
    "Time Vault",
    "Time Walk",
    "Timetwister",
    "Tinker",
    "Tolarian Academy",
    "Treasure Cruise",
    "Trinisphere",
    "Urza's Saga",
    "Vampiric Tutor",
    "Vexing Bauble",
    "Wheel of Fortune",
    "Windfall",
    "Yawgmoth's Will",
];

const PAUPER_BANLIST: &[&str] = &[
    "All That Glitters",
    "Arcum's Astrolabe",
    "Atog",
    "Bonder's Ornament",
    "Chatterstorm",
    "Cloud of Faeries",
    "Cloudpost",
    "Cranial Plating",
    "Daze",
    "Disciple of the Vault",
    "Empty the Warrens",
    "Fall from Favor",
    "Frantic Search",
    "Galvanic Relay",
    "Gitaxian Probe",
    "Grapeshot",
    "Gush",
    "Invigorate",
    "Monastery Swiftspear",
    "Mystic Sanctuary",
    "Peregrine Drake",
    "Prophetic Prism",
    "Sinkhole",
    "Sojourner's Companion",
    "Temporal Fissure",
    "Treasure Cruise",
];

const PIONEER_BANLIST: &[&str] = &[
    "Amalia Benavides Aguirre",
    "Balustrade Spy",
    "Bloodstained Mire",
    "Expressive Iteration",
    "Felidar Guardian",
    "Field of the Dead",
    "Flooded Strand",
    "Geological Appraiser",
    "Inverter of Truth",
    "Karn, the Great Creator",
    "Kethis, the Hidden Hand",
    "Leyline of Abundance",
    "Lurrus of the Dream-Den",
    "Nexus of Fate",
    "Oko, Thief of Crowns",
    "Once Upon a Time",
    "Polluted Delta",
    "Smuggler's Copter",
    "Sorin, Imperious Bloodlord",
    "Teferi, Time Raveler",
    "Undercity Informer",
    "Underworld Breach",
    "Uro, Titan of Nature's Wrath",
    "Veil of Summer",
    "Walking Ballista",
    "Wilderness Reclamation",
    "Windswept Heath",
    "Winota, Joiner of Forces",
    "Wooded Foothills",
];

const OATHBREAKER_BANLIST: &[&str] = &[
    "Ancestral Recall",
    "Balance",
    "Black Lotus",
    "Channel",
    "Dark Ritual",
    "Doomsday",
    "Emrakul, the Aeons Torn",
    "Fastbond",
    "Gifts Ungiven",
    "Griselbrand",
    "High Tide",
    "Library of Alexandria",
    "Lion's Eye Diamond",
    "Mana Crypt",
    "Mana Vault",
    "Mox Emerald",
    "Mox Jet",
    "Mox Pearl",
    "Mox Ruby",
    "Mox Sapphire",
    "Natural Order",
    "Saheeli, the Gifted",
    "Sol Ring",
    "Time Vault",
    "Time Walk",
    "Tinker",
    "Tolarian Academy",
    "Tooth and Nail",
];

const BRAWL_BANLIST: &[&str] = &[
    "Drannith Magistrate",
    "Field of the Dead",
    "Gideon's Intervention",
    "Lutri, the Spellchaser",
    "Oko, Thief of Crowns",
    "Pithing Needle",
    "Runed Halo",
    "Sorcerous Spyglass",
    "Ugin, the Spirit Dragon",
];

const TINY_LEADERS_BANLIST: &[&str] = &[
    "Ancestral Recall",
    "Balance",
    "Black Lotus",
    "Chaos Orb",
    "Counterbalance",
    "Demonic Tutor",
    "Earthcraft",
    "Fastbond",
    "Gaea's Cradle",
    "Grindstone",
    "Hermit Druid",
    "High Tide",
    "Imperial Seal",
    "Library of Alexandria",
    "Mana Crypt",
    "Mana Drain",
    "Mana Vault",
    "Metalworker",
    "Mind Twist",
    "Mishra's Workshop",
    "Mox Emerald",
    "Mox Jet",
    "Mox Pearl",
    "Mox Ruby",
    "Mox Sapphire",
    "Necropotence",
    "Skullclamp",
    "Sol Ring",
    "Strip Mine",
    "Survival of the Fittest",
    "Sword of Body and Mind",
    "Time Vault",
    "Time Walk",
    "Tolarian Academy",
    "Umezawa's Jitte",
    "Vampiric Tutor",
    "Wheel of Fortune",
];

const PAUPER_COMMANDER_BANLIST: &[&str] = &["Mystic Remora", "Rhystic Study"];

/// Returns the canonical built-in [`FormatRuleset`] for `format_id`.
#[must_use]
pub fn builtin_ruleset(format_id: FormatId) -> FormatRuleset {
    match format_id {
        FormatId::Commander => FormatRuleset {
            format_id,
            display_name: format_id.display_name().to_owned(),
            starting_life: 40,
            includes_commander_in_size: true,
            deck_size: DeckSizePolicy {
                min_deck_size: 100,
                max_deck_size: Some(100),
                max_sideboard_size: Some(0),
                copy_limit: Some(1),
                max_mana_value: None,
            },
            commander: CommanderPolicy {
                mode: CommanderMode::SingleOrPartner,
                color_identity: ColorIdentityPolicy {
                    enforce_color_identity: true,
                    hybrid_counts_as_either_color: false,
                },
                allow_planeswalker_commander: false,
                allow_any_creature_commander: false,
                free_commander_tax: false,
                planar_flavor: PlanarFlavor::Standard,
            },
            rarity_restriction: RarityRestriction::Any,
            banned_cards: card_set(COMMANDER_BANLIST),
            restricted_cards: BTreeSet::new(),
        },
        FormatId::Standard => FormatRuleset {
            format_id,
            display_name: format_id.display_name().to_owned(),
            starting_life: 20,
            includes_commander_in_size: false,
            deck_size: DeckSizePolicy {
                min_deck_size: 60,
                max_deck_size: None,
                max_sideboard_size: Some(15),
                copy_limit: Some(4),
                max_mana_value: None,
            },
            commander: CommanderPolicy::none(),
            rarity_restriction: RarityRestriction::Any,
            banned_cards: card_set(STANDARD_BANLIST),
            restricted_cards: BTreeSet::new(),
        },
        FormatId::Modern => FormatRuleset {
            format_id,
            display_name: format_id.display_name().to_owned(),
            starting_life: 20,
            includes_commander_in_size: false,
            deck_size: DeckSizePolicy {
                min_deck_size: 60,
                max_deck_size: None,
                max_sideboard_size: Some(15),
                copy_limit: Some(4),
                max_mana_value: None,
            },
            commander: CommanderPolicy::none(),
            rarity_restriction: RarityRestriction::Any,
            banned_cards: card_set(MODERN_BANLIST),
            restricted_cards: BTreeSet::new(),
        },
        FormatId::Legacy => FormatRuleset {
            format_id,
            display_name: format_id.display_name().to_owned(),
            starting_life: 20,
            includes_commander_in_size: false,
            deck_size: DeckSizePolicy {
                min_deck_size: 60,
                max_deck_size: None,
                max_sideboard_size: Some(15),
                copy_limit: Some(4),
                max_mana_value: None,
            },
            commander: CommanderPolicy::none(),
            rarity_restriction: RarityRestriction::Any,
            banned_cards: card_set(LEGACY_BANLIST),
            restricted_cards: BTreeSet::new(),
        },
        FormatId::Vintage => FormatRuleset {
            format_id,
            display_name: format_id.display_name().to_owned(),
            starting_life: 20,
            includes_commander_in_size: false,
            deck_size: DeckSizePolicy {
                min_deck_size: 60,
                max_deck_size: None,
                max_sideboard_size: Some(15),
                copy_limit: Some(4),
                max_mana_value: None,
            },
            commander: CommanderPolicy::none(),
            rarity_restriction: RarityRestriction::Any,
            banned_cards: card_set(VINTAGE_BANLIST),
            restricted_cards: card_set(VINTAGE_RESTRICTED),
        },
        FormatId::Pauper => FormatRuleset {
            format_id,
            display_name: format_id.display_name().to_owned(),
            starting_life: 20,
            includes_commander_in_size: false,
            deck_size: DeckSizePolicy {
                min_deck_size: 60,
                max_deck_size: None,
                max_sideboard_size: Some(15),
                copy_limit: Some(4),
                max_mana_value: None,
            },
            commander: CommanderPolicy::none(),
            rarity_restriction: RarityRestriction::CommonsOnly,
            banned_cards: card_set(PAUPER_BANLIST),
            restricted_cards: BTreeSet::new(),
        },
        FormatId::Pioneer => FormatRuleset {
            format_id,
            display_name: format_id.display_name().to_owned(),
            starting_life: 20,
            includes_commander_in_size: false,
            deck_size: DeckSizePolicy {
                min_deck_size: 60,
                max_deck_size: None,
                max_sideboard_size: Some(15),
                copy_limit: Some(4),
                max_mana_value: None,
            },
            commander: CommanderPolicy::none(),
            rarity_restriction: RarityRestriction::Any,
            banned_cards: card_set(PIONEER_BANLIST),
            restricted_cards: BTreeSet::new(),
        },
        FormatId::Oathbreaker => FormatRuleset {
            format_id,
            display_name: format_id.display_name().to_owned(),
            starting_life: 20,
            includes_commander_in_size: true,
            deck_size: DeckSizePolicy {
                min_deck_size: 60,
                max_deck_size: Some(60),
                max_sideboard_size: Some(0),
                copy_limit: Some(1),
                max_mana_value: None,
            },
            commander: CommanderPolicy {
                mode: CommanderMode::PlaneswalkerPlusSignatureSpell,
                color_identity: ColorIdentityPolicy {
                    enforce_color_identity: true,
                    hybrid_counts_as_either_color: false,
                },
                allow_planeswalker_commander: true,
                allow_any_creature_commander: false,
                free_commander_tax: false,
                planar_flavor: PlanarFlavor::Standard,
            },
            rarity_restriction: RarityRestriction::Any,
            banned_cards: card_set(OATHBREAKER_BANLIST),
            restricted_cards: BTreeSet::new(),
        },
        FormatId::Brawl => FormatRuleset {
            format_id,
            display_name: format_id.display_name().to_owned(),
            starting_life: 25,
            includes_commander_in_size: true,
            deck_size: DeckSizePolicy {
                min_deck_size: 60,
                max_deck_size: Some(60),
                max_sideboard_size: Some(0),
                copy_limit: Some(1),
                max_mana_value: None,
            },
            commander: CommanderPolicy {
                mode: CommanderMode::SingleOrPlaneswalker,
                color_identity: ColorIdentityPolicy {
                    enforce_color_identity: true,
                    hybrid_counts_as_either_color: false,
                },
                allow_planeswalker_commander: true,
                allow_any_creature_commander: false,
                free_commander_tax: false,
                planar_flavor: PlanarFlavor::Standard,
            },
            rarity_restriction: RarityRestriction::Any,
            banned_cards: card_set(BRAWL_BANLIST),
            restricted_cards: BTreeSet::new(),
        },
        FormatId::TinyLeaders => FormatRuleset {
            format_id,
            display_name: format_id.display_name().to_owned(),
            starting_life: 25,
            includes_commander_in_size: true,
            deck_size: DeckSizePolicy {
                min_deck_size: 50,
                max_deck_size: Some(50),
                max_sideboard_size: Some(10),
                copy_limit: Some(1),
                max_mana_value: Some(3),
            },
            commander: CommanderPolicy {
                mode: CommanderMode::SingleOrPartner,
                color_identity: ColorIdentityPolicy {
                    enforce_color_identity: true,
                    hybrid_counts_as_either_color: false,
                },
                allow_planeswalker_commander: false,
                allow_any_creature_commander: false,
                free_commander_tax: false,
                planar_flavor: PlanarFlavor::Standard,
            },
            rarity_restriction: RarityRestriction::Any,
            banned_cards: card_set(TINY_LEADERS_BANLIST),
            restricted_cards: BTreeSet::new(),
        },
        FormatId::PauperCommander => FormatRuleset {
            format_id,
            display_name: format_id.display_name().to_owned(),
            starting_life: 30,
            includes_commander_in_size: true,
            deck_size: DeckSizePolicy {
                min_deck_size: 100,
                max_deck_size: Some(100),
                max_sideboard_size: Some(0),
                copy_limit: Some(1),
                max_mana_value: None,
            },
            commander: CommanderPolicy {
                mode: CommanderMode::UncommonCreature,
                color_identity: ColorIdentityPolicy {
                    enforce_color_identity: true,
                    hybrid_counts_as_either_color: false,
                },
                allow_planeswalker_commander: false,
                allow_any_creature_commander: false,
                free_commander_tax: false,
                planar_flavor: PlanarFlavor::Standard,
            },
            rarity_restriction: RarityRestriction::CommonsOnly,
            banned_cards: card_set(PAUPER_COMMANDER_BANLIST),
            restricted_cards: BTreeSet::new(),
        },
        FormatId::HsrPlanarCommander => FormatRuleset {
            format_id,
            display_name: format_id.display_name().to_owned(),
            starting_life: 40,
            includes_commander_in_size: true,
            deck_size: DeckSizePolicy {
                min_deck_size: 100,
                max_deck_size: Some(100),
                max_sideboard_size: Some(0),
                copy_limit: Some(1),
                max_mana_value: None,
            },
            commander: CommanderPolicy {
                mode: CommanderMode::SingleOrPartner,
                color_identity: ColorIdentityPolicy {
                    enforce_color_identity: true,
                    hybrid_counts_as_either_color: false,
                },
                allow_planeswalker_commander: false,
                allow_any_creature_commander: false,
                free_commander_tax: false,
                planar_flavor: PlanarFlavor::HsrPlanar,
            },
            rarity_restriction: RarityRestriction::Any,
            banned_cards: card_set(COMMANDER_BANLIST),
            restricted_cards: BTreeSet::new(),
        },
        FormatId::Sandbox => FormatRuleset {
            format_id,
            display_name: format_id.display_name().to_owned(),
            starting_life: 40,
            includes_commander_in_size: false,
            deck_size: DeckSizePolicy {
                min_deck_size: 1,
                max_deck_size: None,
                max_sideboard_size: None,
                copy_limit: None,
                max_mana_value: None,
            },
            commander: CommanderPolicy {
                mode: CommanderMode::Unrestricted,
                color_identity: ColorIdentityPolicy {
                    enforce_color_identity: false,
                    hybrid_counts_as_either_color: true,
                },
                allow_planeswalker_commander: true,
                allow_any_creature_commander: true,
                free_commander_tax: true,
                planar_flavor: PlanarFlavor::HsrPlanar,
            },
            rarity_restriction: RarityRestriction::Any,
            banned_cards: BTreeSet::new(),
            restricted_cards: BTreeSet::new(),
        },
    }
}

/// Returns all 13 built-in format rulesets in canonical order.
#[must_use]
pub fn all_builtin_rulesets() -> Vec<FormatRuleset> {
    FormatId::ALL.into_iter().map(builtin_ruleset).collect()
}
