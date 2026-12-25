//! Penacony Set 2 (`PE2`, 30 cards — Enemy Color Pairs) and shared planar set identifiers.
//!
//! Completes the ten two-color guild cycle alongside the 246-card Penacony Set 1 (`PEN`)
//! allied-pair draft set by introducing five enemy-pair designated commanders (`W/B`, `B/G`,
//! `G/U`, `U/R`, `R/W`) and 25 supporting Penacony Set 2 cards.

use std::fmt;

use ef_mtg_rules::{CardDefId, Color, ColorIdentity};
use serde::{Deserialize, Serialize};

use crate::mechanics::{
    BossPhaseSaga, BossPhaseSpec, CardRarity, CardRole, ElementalType, HsrSetCode, PathIdentity,
    ToughnessBar, UltimateGauge,
};
use crate::penacony_full::{
    CardAssetDescriptor, CardFrameTheme, PenaconyCardRecord, Summon3dArchetype,
};
use crate::sets::HsrCardSpec;

/// Total unique card definitions in Penacony Set 2 (`PE2`).
pub const PENACONY_SET2_SIZE: usize = 30;

/// Canonical identifier for each planar catalog in the expanded full-descriptor collection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanarSetId {
    /// Penacony Set 1 (`PEN`, 246 allied-pair cards).
    PenaconySet1,
    /// Penacony Set 2 (`PE2`, 30 enemy-pair cards).
    PenaconySet2,
    /// The Xianzhou Luofu (`XLU`, 20 cards).
    XianzhouLuofu,
    /// Amphoreus (`AMP`, 20 cards).
    Amphoreus,
    /// Herta Space Station (`HSS`, 20 cards).
    HertaSpaceStation,
    /// Jarilo-VI (`JVI`, 20 cards).
    JariloVi,
}

impl PlanarSetId {
    /// All six planar catalog identifiers in release order.
    pub const ALL: [Self; 6] = [
        Self::PenaconySet1,
        Self::PenaconySet2,
        Self::XianzhouLuofu,
        Self::Amphoreus,
        Self::HertaSpaceStation,
        Self::JariloVi,
    ];

    /// Printed uppercase collector prefix for this planar catalog.
    #[must_use]
    pub const fn as_code(self) -> &'static str {
        match self {
            Self::PenaconySet1 => "PEN",
            Self::PenaconySet2 => "PE2",
            Self::XianzhouLuofu => "XLU",
            Self::Amphoreus => "AMP",
            Self::HertaSpaceStation => "HSS",
            Self::JariloVi => "JVI",
        }
    }

    /// Display name of this planar catalog.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::PenaconySet1 => "Penacony Set 1",
            Self::PenaconySet2 => "Penacony Set 2",
            Self::XianzhouLuofu => "Xianzhou Luofu",
            Self::Amphoreus => "Amphoreus",
            Self::HertaSpaceStation => "Herta Space Station",
            Self::JariloVi => "Jarilo-VI",
        }
    }

    /// Underlying [`HsrSetCode`] associated with this planar catalog.
    #[must_use]
    pub const fn hsr_set_code(self) -> HsrSetCode {
        match self {
            Self::PenaconySet1 | Self::PenaconySet2 => HsrSetCode::Pnc,
            Self::XianzhouLuofu => HsrSetCode::Xlu,
            Self::Amphoreus => HsrSetCode::Amp,
            Self::HertaSpaceStation => HsrSetCode::Hss,
            Self::JariloVi => HsrSetCode::Jrl,
        }
    }
}

impl fmt::Display for PlanarSetId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Clone, Copy)]
pub(crate) struct PlanarSeed {
    pub name: &'static str,
    pub rarity: CardRarity,
    pub role: CardRole,
    pub path: PathIdentity,
    pub element: Option<ElementalType>,
    pub color_identity: ColorIdentity,
    pub power_toughness: Option<(i32, i32)>,
    pub is_legendary: bool,
    pub is_designated_commander: bool,
    pub palette: [u8; 3],
    pub hosiery: Option<&'static str>,
    pub ultimate: Option<(u32, &'static str)>,
    pub ost_stem: Option<&'static str>,
    pub boss_phases: &'static [(u8, &'static str, i32, &'static str, &'static str)],
    pub summary: &'static str,
}

pub(crate) const fn mono(color: Color) -> ColorIdentity {
    ColorIdentity::from_color(color)
}

pub(crate) const fn pair(first: Color, second: Color) -> ColorIdentity {
    ColorIdentity::from_color(first).union(ColorIdentity::from_color(second))
}

const DOMINICUS_PHASES: &[(u8, &str, i32, &str, &str)] = &[
    (
        1,
        "Overture of Equal Measures",
        40,
        "hoyo-golden-hour",
        "pe2-boss-dominicus-p1",
    ),
    (
        2,
        "Choir of the Threefold Vow",
        24,
        "hoyo-hope-is-the-thing-with-feathers",
        "pe2-boss-dominicus-p2",
    ),
    (
        3,
        "Final Cadence of Order",
        10,
        "hoyo-pedujara-even-immortality-ends",
        "pe2-boss-dominicus-p3",
    ),
];

const PE2_SEEDS: &[PlanarSeed] = &[
    // ===== 5 ENEMY-PAIR DESIGNATED COMMANDERS =====
    PlanarSeed {
        name: "Jade, Ten Stonehearts Usurer",
        rarity: CardRarity::Mythic,
        role: CardRole::Companion,
        path: PathIdentity::Erudition,
        element: Some(ElementalType::Quantum),
        color_identity: pair(Color::White, Color::Black),
        power_toughness: Some((3, 4)),
        is_legendary: true,
        is_designated_commander: true,
        palette: [92, 132, 118],
        hosiery: Some("penacony_jade_emerald_stockings"),
        ultimate: Some((140, "Vow of the Golden Scales")),
        ost_stem: Some("hoyo-bonajade-exchange"),
        boss_phases: &[],
        summary: "Enemy WB designated commander. Names a Debt Collector ally to build Pawned Asset counters and unleash sweeping Quantum follow-ups.",
    },
    PlanarSeed {
        name: "Gallagher, Hound of the Enigmata",
        rarity: CardRarity::Mythic,
        role: CardRole::Companion,
        path: PathIdentity::Abundance,
        element: Some(ElementalType::Fire),
        color_identity: pair(Color::Black, Color::Green),
        power_toughness: Some((3, 5)),
        is_legendary: true,
        is_designated_commander: true,
        palette: [112, 84, 70],
        hosiery: None,
        ultimate: Some((110, "Champagne Etiquette")),
        ost_stem: Some("hoyo-dreamflux-blues"),
        boss_phases: &[],
        summary: "Enemy BG designated commander. Marks foes with Besotted counters so allied strikes drain vitality and supercharge Break damage.",
    },
    PlanarSeed {
        name: "Black Swan, Memokeeper of Remembrance",
        rarity: CardRarity::Mythic,
        role: CardRole::Companion,
        path: PathIdentity::Nihility,
        element: Some(ElementalType::Wind),
        color_identity: pair(Color::Green, Color::Blue),
        power_toughness: Some((2, 4)),
        is_legendary: true,
        is_designated_commander: true,
        palette: [98, 76, 168],
        hosiery: Some("penacony_black_swan_veil_tights"),
        ultimate: Some((120, "Bliss of Otherworld's Embrace")),
        ost_stem: Some("hoyo-crystal-tarot-nocturne"),
        boss_phases: &[],
        summary: "Enemy GU designated commander. Stacks Arcana omens across enemy permanents and turns every card drawn into compounding attrition.",
    },
    PlanarSeed {
        name: "Sparkle, Masked Fool of Elation",
        rarity: CardRarity::Mythic,
        role: CardRole::Companion,
        path: PathIdentity::Harmony,
        element: Some(ElementalType::Quantum),
        color_identity: pair(Color::Blue, Color::Red),
        power_toughness: Some((2, 3)),
        is_legendary: true,
        is_designated_commander: true,
        palette: [216, 62, 84],
        hosiery: Some("penacony_sparkle_crimson_tabi"),
        ultimate: Some((110, "The Hero with a Thousand Faces")),
        ost_stem: Some("hoyo-monodrama"),
        boss_phases: &[],
        summary: "Enemy UR designated commander. Refunds skill resources, advances allied action priority, and rewards chaotic high-cost turns with Cipher bursts.",
    },
    PlanarSeed {
        name: "Boothill, Galaxy Ranger Outlaw",
        rarity: CardRarity::Mythic,
        role: CardRole::Companion,
        path: PathIdentity::Hunt,
        element: Some(ElementalType::Physical),
        color_identity: pair(Color::Red, Color::White),
        power_toughness: Some((4, 3)),
        is_legendary: true,
        is_designated_commander: true,
        palette: [196, 84, 62],
        hosiery: None,
        ultimate: Some((115, "Dust Devil's Sunset Rodeo")),
        ost_stem: Some("hoyo-sunset-gunsmoke"),
        boss_phases: &[],
        summary: "Enemy RW designated commander. Locks a target into a Standoff duel, earns Pocket Trickshot counters, and implants Physical weakness.",
    },
    // ===== 25 ADDITIONAL PENACONY SET 2 CARDS =====
    PlanarSeed {
        name: "Acheron, Emanator of Nihility",
        rarity: CardRarity::Mythic,
        role: CardRole::Companion,
        path: PathIdentity::Nihility,
        element: Some(ElementalType::Lightning),
        color_identity: pair(Color::Blue, Color::Black),
        power_toughness: Some((5, 4)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [148, 42, 74],
        hosiery: Some("penacony_acheron_obi_tights"),
        ultimate: Some((9, "Slashed Dream Cries in Red")),
        ost_stem: Some("hoyo-your-color"),
        boss_phases: &[],
        summary: "Charges Slashed Dream petals whenever any foe is afflicted with a debuff, then unleashes a sweeping crimson blade strike.",
    },
    PlanarSeed {
        name: "Misha, Bellboy of the Reverie",
        rarity: CardRarity::Rare,
        role: CardRole::Companion,
        path: PathIdentity::Destruction,
        element: Some(ElementalType::Ice),
        color_identity: mono(Color::Blue),
        power_toughness: Some((2, 2)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [118, 166, 224],
        hosiery: None,
        ultimate: Some((100, "G-Gonna Be Late!")),
        ost_stem: Some("hoyo-reverie-bellhop"),
        boss_phases: &[],
        summary: "Gains a luggage-strike hit for every skill resource spent by your team this turn, freezing foes on final impact.",
    },
    PlanarSeed {
        name: "Rappa, Dazzling Ninja",
        rarity: CardRarity::Mythic,
        role: CardRole::Companion,
        path: PathIdentity::Erudition,
        element: Some(ElementalType::Imaginary),
        color_identity: pair(Color::Red, Color::White),
        power_toughness: Some((4, 3)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [228, 88, 146],
        hosiery: Some("penacony_rappa_graffiti_leggings"),
        ultimate: Some((140, "Ningu: Demonbane Petalblade")),
        ost_stem: Some("hoyo-no-dazzle-no-break"),
        boss_phases: &[],
        summary: "Builds Charge stacks on every Weakness Break, sweeping the board in Sealform with paint-bright Imaginary shurikens.",
    },
    PlanarSeed {
        name: "Fugue, Nine-Tailed Rebirth",
        rarity: CardRarity::Mythic,
        role: CardRole::Companion,
        path: PathIdentity::Nihility,
        element: Some(ElementalType::Fire),
        color_identity: pair(Color::Black, Color::Green),
        power_toughness: Some((3, 3)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [212, 92, 58],
        hosiery: Some("penacony_fugue_foxian_silk"),
        ultimate: Some((130, "Solar Splendor Shines Upon All")),
        ost_stem: Some("hoyo-blazing-tails"),
        boss_phases: &[],
        summary: "Grants Foxian Prayer to an ally and manifests a second Exo-Toughness bar on enemies for double Weakness Break payoffs.",
    },
    PlanarSeed {
        name: "Dominicus, Choir of Balance",
        rarity: CardRarity::Mythic,
        role: CardRole::Boss,
        path: PathIdentity::Harmony,
        element: Some(ElementalType::Imaginary),
        color_identity: pair(Color::White, Color::Black),
        power_toughness: Some((7, 7)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [236, 212, 148],
        hosiery: None,
        ultimate: Some((160, "Volte-Face of the Harmonious")),
        ost_stem: Some("hoyo-hope-is-the-thing-with-feathers"),
        boss_phases: DOMINICUS_PHASES,
        summary: "Three-phase Boss Saga echoing the Grand Theater choir; equalizes life totals and reshapes combat cadence each act.",
    },
    PlanarSeed {
        name: "Clockie, Cartoon Mentor",
        rarity: CardRarity::Rare,
        role: CardRole::Support,
        path: PathIdentity::Harmony,
        element: Some(ElementalType::Imaginary),
        color_identity: ColorIdentity::EMPTY,
        power_toughness: Some((1, 3)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [238, 198, 76],
        hosiery: None,
        ultimate: Some((100, "Tick-Tock Rescue")),
        ost_stem: None,
        boss_phases: &[],
        summary: "Activates Clockwork tuning to untap a Trailblazer or ally and refill a fraction of their Ultimate energy gauge.",
    },
    PlanarSeed {
        name: "Sweet Dreams Troupe",
        rarity: CardRarity::Uncommon,
        role: CardRole::Support,
        path: PathIdentity::Elation,
        element: Some(ElementalType::Fire),
        color_identity: pair(Color::Green, Color::Blue),
        power_toughness: Some((3, 3)),
        is_legendary: false,
        is_designated_commander: false,
        palette: [152, 196, 178],
        hosiery: None,
        ultimate: None,
        ost_stem: None,
        boss_phases: &[],
        summary: "Enters with two dream-foil counters; spend a counter to flip between defensive shield mode and reckless follow-up mode.",
    },
    PlanarSeed {
        name: "Dreamflux Reef",
        rarity: CardRarity::Rare,
        role: CardRole::Location,
        path: PathIdentity::Remembrance,
        element: Some(ElementalType::Imaginary),
        color_identity: pair(Color::Black, Color::Green),
        power_toughness: None,
        is_legendary: true,
        is_designated_commander: false,
        palette: [72, 108, 124],
        hosiery: None,
        ultimate: None,
        ost_stem: None,
        boss_phases: &[],
        summary: "Submerged memory district where defeated allies linger; return one creature card from your graveyard to hand once per round.",
    },
    PlanarSeed {
        name: "Aide's Golden Ticket",
        rarity: CardRarity::Common,
        role: CardRole::Relic,
        path: PathIdentity::Elation,
        element: Some(ElementalType::Physical),
        color_identity: ColorIdentity::EMPTY,
        power_toughness: None,
        is_legendary: false,
        is_designated_commander: false,
        palette: [228, 192, 92],
        hosiery: None,
        ultimate: None,
        ost_stem: None,
        boss_phases: &[],
        summary: "Sacrifice this token relic to draw a card or spin an arcade prize wheel for one bonus Treasure.",
    },
    PlanarSeed {
        name: "Scorchsand Audition",
        rarity: CardRarity::Uncommon,
        role: CardRole::Location,
        path: PathIdentity::Elation,
        element: Some(ElementalType::Fire),
        color_identity: pair(Color::Red, Color::White),
        power_toughness: None,
        is_legendary: false,
        is_designated_commander: false,
        palette: [226, 134, 72],
        hosiery: None,
        ultimate: None,
        ost_stem: None,
        boss_phases: &[],
        summary: "Arena of spotlight trials. Attacking creatures earn +1/+0 and trigger crowd cheers that build Ultimate energy.",
    },
    PlanarSeed {
        name: "SoulGlad Classic",
        rarity: CardRarity::Common,
        role: CardRole::Relic,
        path: PathIdentity::Elation,
        element: Some(ElementalType::Fire),
        color_identity: mono(Color::Red),
        power_toughness: None,
        is_legendary: false,
        is_designated_commander: false,
        palette: [232, 118, 48],
        hosiery: None,
        ultimate: None,
        ost_stem: None,
        boss_phases: &[],
        summary: "Crack open for +2/+0, haste, and 2 life lost at end of turn if the creature remains unblocked.",
    },
    PlanarSeed {
        name: "Paperfold University Campus",
        rarity: CardRarity::Uncommon,
        role: CardRole::Location,
        path: PathIdentity::Erudition,
        element: Some(ElementalType::Imaginary),
        color_identity: pair(Color::Blue, Color::Red),
        power_toughness: None,
        is_legendary: true,
        is_designated_commander: false,
        palette: [132, 162, 224],
        hosiery: None,
        ultimate: None,
        ost_stem: None,
        boss_phases: &[],
        summary: "Scholarly campus humming with bananacademic beats. Scry 1 whenever you cast your second spell each turn.",
    },
    PlanarSeed {
        name: "Radiant Feldspar",
        rarity: CardRarity::Rare,
        role: CardRole::Location,
        path: PathIdentity::Harmony,
        element: Some(ElementalType::Physical),
        color_identity: pair(Color::White, Color::Black),
        power_toughness: None,
        is_legendary: true,
        is_designated_commander: false,
        palette: [218, 206, 178],
        hosiery: None,
        ultimate: None,
        ost_stem: None,
        boss_phases: &[],
        summary: "Floating sky-yacht of high-stakes deals. Taps for White or Black mana and creates a Treasure on entering.",
    },
    PlanarSeed {
        name: "Aiden Park Arcade",
        rarity: CardRarity::Common,
        role: CardRole::Location,
        path: PathIdentity::Elation,
        element: Some(ElementalType::Lightning),
        color_identity: pair(Color::Blue, Color::Red),
        power_toughness: None,
        is_legendary: false,
        is_designated_commander: false,
        palette: [192, 96, 176],
        hosiery: None,
        ultimate: None,
        ost_stem: None,
        boss_phases: &[],
        summary: "Neon plaza offering coin-flip rerolls; tap to pay 1 mana and peek at the top card of your library.",
    },
    PlanarSeed {
        name: "Origami Bird Flock",
        rarity: CardRarity::Common,
        role: CardRole::Support,
        path: PathIdentity::Harmony,
        element: Some(ElementalType::Wind),
        color_identity: pair(Color::Green, Color::Blue),
        power_toughness: Some((1, 2)),
        is_legendary: false,
        is_designated_commander: false,
        palette: [112, 204, 152],
        hosiery: None,
        ultimate: None,
        ost_stem: None,
        boss_phases: &[],
        summary: "Flying flock tucked across Golden Hour cornices. When it enters, inspect the top two cards and place one in hand.",
    },
    PlanarSeed {
        name: "Debt Collector's Contract",
        rarity: CardRarity::Uncommon,
        role: CardRole::Event,
        path: PathIdentity::Preservation,
        element: Some(ElementalType::Quantum),
        color_identity: pair(Color::White, Color::Black),
        power_toughness: None,
        is_legendary: false,
        is_designated_commander: false,
        palette: [108, 126, 118],
        hosiery: None,
        ultimate: None,
        ost_stem: None,
        boss_phases: &[],
        summary: "Target opponent discards a card or creates a Pawned Asset debt counter that drains 1 life each upkeep.",
    },
    PlanarSeed {
        name: "Arcana Unraveled",
        rarity: CardRarity::Rare,
        role: CardRole::Event,
        path: PathIdentity::Nihility,
        element: Some(ElementalType::Wind),
        color_identity: pair(Color::Green, Color::Blue),
        power_toughness: None,
        is_legendary: false,
        is_designated_commander: false,
        palette: [118, 94, 184],
        hosiery: None,
        ultimate: None,
        ost_stem: None,
        boss_phases: &[],
        summary: "Doubles all Arcana and debuff counters on opposing creatures, then deals Wind attrition equal to their sum.",
    },
    PlanarSeed {
        name: "Red Herring Gambit",
        rarity: CardRarity::Uncommon,
        role: CardRole::Event,
        path: PathIdentity::Elation,
        element: Some(ElementalType::Quantum),
        color_identity: pair(Color::Blue, Color::Red),
        power_toughness: None,
        is_legendary: false,
        is_designated_commander: false,
        palette: [204, 72, 108],
        hosiery: None,
        ultimate: None,
        ost_stem: None,
        boss_phases: &[],
        summary: "Counter target non-creature spell unless its controller yields a Treasure, or bounce an attacker to its owner's hand.",
    },
    PlanarSeed {
        name: "Standoff at High Noon",
        rarity: CardRarity::Common,
        role: CardRole::Event,
        path: PathIdentity::Hunt,
        element: Some(ElementalType::Physical),
        color_identity: pair(Color::Red, Color::White),
        power_toughness: None,
        is_legendary: false,
        is_designated_commander: false,
        palette: [212, 114, 74],
        hosiery: None,
        ultimate: None,
        ost_stem: None,
        boss_phases: &[],
        summary: "Target ally and target foe deal damage equal to their power to each other; if the ally survives, gain first strike.",
    },
    PlanarSeed {
        name: "Memory Zone Meme: Something Unto Death",
        rarity: CardRarity::Rare,
        role: CardRole::Boss,
        path: PathIdentity::Nihility,
        element: Some(ElementalType::Quantum),
        color_identity: pair(Color::Black, Color::Green),
        power_toughness: Some((4, 5)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [84, 62, 128],
        hosiery: None,
        ultimate: Some((130, "Sunset Reaping")),
        ost_stem: Some("hoyo-dreamscape-omen"),
        boss_phases: &[],
        summary: "Swoops from the memory zone to imprison an opposing creature inside a Morbid Dream cocoon until the cocoon breaks.",
    },
    PlanarSeed {
        name: "Mr. Reca, Film Director",
        rarity: CardRarity::Rare,
        role: CardRole::Companion,
        path: PathIdentity::Remembrance,
        element: Some(ElementalType::Imaginary),
        color_identity: pair(Color::Blue, Color::Red),
        power_toughness: Some((2, 3)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [152, 118, 198],
        hosiery: None,
        ultimate: Some((115, "Action! Cut! Premiere!")),
        ost_stem: None,
        boss_phases: &[],
        summary: "Records every spell cast during combat onto a Film Reel counter; sacrifice three counters to replay an instant.",
    },
    PlanarSeed {
        name: "Siobhan, Dreamjolt Bartender",
        rarity: CardRarity::Uncommon,
        role: CardRole::Companion,
        path: PathIdentity::Abundance,
        element: Some(ElementalType::Ice),
        color_identity: pair(Color::Black, Color::Green),
        power_toughness: Some((2, 3)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [92, 146, 138],
        hosiery: Some("penacony_siobhan_bartender_sheer"),
        ultimate: None,
        ost_stem: None,
        boss_phases: &[],
        summary: "Mixes bespoke concoctions each upkeep: grant an ally vigilance, restore 2 life, or clear one lingering debuff counter.",
    },
    PlanarSeed {
        name: "Watchmaker's Compass",
        rarity: CardRarity::Rare,
        role: CardRole::Relic,
        path: PathIdentity::Remembrance,
        element: Some(ElementalType::Imaginary),
        color_identity: ColorIdentity::EMPTY,
        power_toughness: None,
        is_legendary: true,
        is_designated_commander: false,
        palette: [212, 184, 116],
        hosiery: None,
        ultimate: None,
        ost_stem: None,
        boss_phases: &[],
        summary: "Legacy relic of Mikhail. Adds one mana of any color to cast Trailblazer or Harmony spells and grants +15 Ultimate energy.",
    },
    PlanarSeed {
        name: "Slashed Dream Echo",
        rarity: CardRarity::Uncommon,
        role: CardRole::Event,
        path: PathIdentity::Nihility,
        element: Some(ElementalType::Lightning),
        color_identity: mono(Color::Black),
        power_toughness: None,
        is_legendary: false,
        is_designated_commander: false,
        palette: [128, 38, 66],
        hosiery: None,
        ultimate: None,
        ost_stem: None,
        boss_phases: &[],
        summary: "Destroy target weakened creature and apply a lingering debuff counter to up to one adjacent opposing permanent.",
    },
    PlanarSeed {
        name: "Dreamweaver's Lullaby",
        rarity: CardRarity::Common,
        role: CardRole::Event,
        path: PathIdentity::Harmony,
        element: Some(ElementalType::Ice),
        color_identity: mono(Color::White),
        power_toughness: None,
        is_legendary: false,
        is_designated_commander: false,
        palette: [222, 228, 240],
        hosiery: None,
        ultimate: None,
        ost_stem: None,
        boss_phases: &[],
        summary: "Prevent all combat damage dealt by target creature this turn and gain 3 life.",
    },
];

pub(crate) fn slug_token(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut prev_underscore = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_underscore = false;
        } else if !prev_underscore && !out.is_empty() {
            out.push('_');
            prev_underscore = true;
        }
    }
    while out.ends_with('_') {
        let _ = out.pop();
    }
    out
}

fn secondary_weakness(primary: ElementalType) -> ElementalType {
    match primary {
        ElementalType::Fire => ElementalType::Imaginary,
        ElementalType::Ice => ElementalType::Fire,
        ElementalType::Lightning => ElementalType::Wind,
        ElementalType::Quantum => ElementalType::Lightning,
        ElementalType::Wind => ElementalType::Ice,
        ElementalType::Physical => ElementalType::Quantum,
        ElementalType::Imaginary => ElementalType::Physical,
    }
}

fn toughness_for(seed: PlanarSeed) -> Option<ToughnessBar> {
    let (_, tough) = seed.power_toughness?;
    let max = u32::try_from(tough.max(1)).unwrap_or(1).saturating_mul(20);
    let primary = seed.element.unwrap_or(ElementalType::Physical);
    let secondary = secondary_weakness(primary);
    Some(ToughnessBar::new(max, vec![primary, secondary]))
}

fn frame_theme_for(seed: PlanarSeed) -> CardFrameTheme {
    if !seed.boss_phases.is_empty() {
        CardFrameTheme::BossSagaFrame
    } else if seed.role == CardRole::Relic && seed.is_legendary {
        CardFrameTheme::AstralRelic
    } else if seed.color_identity.colors().count() >= 2 {
        CardFrameTheme::AlliedGold
    } else if seed.color_identity.colors().count() == 0 {
        CardFrameTheme::ColorlessCurio
    } else {
        CardFrameTheme::StandardColor
    }
}

fn summon_archetype_for(seed: PlanarSeed) -> Summon3dArchetype {
    if seed.role == CardRole::Boss {
        Summon3dArchetype::BossAvatar
    } else if seed.is_designated_commander
        || matches!(seed.role, CardRole::Companion | CardRole::Trailblazer)
    {
        Summon3dArchetype::HumanoidHologram
    } else if matches!(seed.role, CardRole::Relic | CardRole::Location) {
        Summon3dArchetype::RelicProp
    } else if seed.role == CardRole::Event {
        Summon3dArchetype::DreamscapeVfx
    } else {
        Summon3dArchetype::CardSlabOnly
    }
}

fn boss_saga_for(seed: PlanarSeed) -> Option<BossPhaseSaga> {
    if seed.boss_phases.is_empty() {
        return None;
    }
    let phases = seed
        .boss_phases
        .iter()
        .map(
            |&(phase_number, title, hp_threshold, music_track_id, stage3d_cue_id)| BossPhaseSpec {
                phase_number,
                title: title.to_owned(),
                hp_threshold,
                music_track_id: music_track_id.to_owned(),
                stage3d_cue_id: stage3d_cue_id.to_owned(),
            },
        )
        .collect();
    Some(BossPhaseSaga::new(phases))
}

pub(crate) fn build_planar_record(
    planar_set: PlanarSetId,
    index: usize,
    seed: PlanarSeed,
) -> PenaconyCardRecord {
    let number = index + 1;
    let code_upper = planar_set.as_code();
    let code_lower = code_upper.to_ascii_lowercase();
    let id = CardDefId::new(format!("{code_lower}-{number:03}"));
    let collector_number = format!("{code_upper}-{number:03}");
    let slug = slug_token(seed.name);

    let spec = HsrCardSpec {
        id,
        name: seed.name.to_owned(),
        set: planar_set.hsr_set_code(),
        rarity: seed.rarity,
        role: seed.role,
        path: seed.path,
        element: seed.element,
        color_identity: seed.color_identity,
        is_legendary: seed.is_legendary,
        can_be_commander: seed.is_designated_commander
            || (seed.is_legendary && seed.power_toughness.is_some()),
        power_toughness: seed.power_toughness,
        toughness_bar: toughness_for(seed),
        ultimate: seed
            .ultimate
            .map(|(cost, name)| UltimateGauge::new(cost, name)),
        boss_saga: boss_saga_for(seed),
        rules_summary: seed.summary.to_owned(),
    };

    let voice_actor_cue_id = if seed.is_designated_commander
        || matches!(
            seed.role,
            CardRole::Companion | CardRole::Trailblazer | CardRole::Boss
        ) {
        Some(format!("{code_lower}_vo_{slug}"))
    } else {
        None
    };

    let path_lower = seed.path.label().to_ascii_lowercase();
    let assets = CardAssetDescriptor {
        collector_number,
        is_designated_commander: seed.is_designated_commander,
        back_face_name: None,
        art_palette_hex: seed.palette,
        frame_theme: frame_theme_for(seed),
        summon_3d_archetype: summon_archetype_for(seed),
        hosiery_preset_key: seed.hosiery.map(str::to_owned),
        vfx_preset_key: format!("{code_lower}_vfx_{path_lower}_{slug}"),
        audio_sfx_profile: format!("{code_lower}_sfx_{path_lower}_{slug}"),
        voice_actor_cue_id,
        ost_stem_id: seed.ost_stem.map(str::to_owned),
    };

    PenaconyCardRecord { spec, assets }
}

/// Returns all 30 unique cards in Penacony Set 2 (`PE2`, `pe2-001`..`pe2-030`).
#[must_use]
pub fn penacony_set2() -> Vec<PenaconyCardRecord> {
    PE2_SEEDS
        .iter()
        .copied()
        .enumerate()
        .map(|(index, seed)| build_planar_record(PlanarSetId::PenaconySet2, index, seed))
        .collect()
}

/// Returns the 5 enemy-pair designated commanders from Penacony Set 2 (`W/B`, `B/G`, `G/U`, `U/R`, `R/W`).
#[must_use]
pub fn penacony_set2_designated_commanders() -> Vec<PenaconyCardRecord> {
    penacony_set2()
        .into_iter()
        .filter(|card| card.assets.is_designated_commander)
        .collect()
}
