//! Planar Expansion catalogs for the Xianzhou Luofu (`XLU`, 20 cards) and
//! Amphoreus (`AMP`, 20 cards), plus unified 356-card HSR full-descriptor aggregators
//! (including Herta Space Station `HSS` and Jarilo-VI `JVI`).

use ef_mtg_rules::{Color, ColorIdentity};
use serde::{Deserialize, Serialize};

use crate::hss::herta_space_station_set;
use crate::jvi::jarilo_vi_set;
use crate::mechanics::{CardRarity, CardRole, ElementalType, PathIdentity};
use crate::penacony_full::{PenaconyCardRecord, penacony_full_set};
use crate::penacony_set2::{
    PlanarSeed, PlanarSetId, build_planar_record, mono, pair, penacony_set2,
};

/// Total unique card definitions in the Xianzhou Luofu (`XLU`) set.
pub const XIANZHOU_LUOFU_SET_SIZE: usize = 20;

/// Total unique card definitions in the Amphoreus (`AMP`) set.
pub const AMPHOREUS_SET_SIZE: usize = 20;

/// Total unique card definitions in the 70-card Planar Expansion (`PE2` + `XLU` + `AMP`).
pub const PLANAR_EXPANSION_SIZE: usize = 70;

/// Total unique full-descriptor cards across all six planar catalogs (`PEN` + `PE2` + `XLU` + `AMP` + `HSS` + `JVI`).
pub const ALL_HSR_RECORDS_SIZE: usize = 356;

const PHANTYLIA_PHASES: &[(u8, &str, i32, &str, &str)] = &[
    (
        1,
        "Lotus of the Arbor",
        40,
        "hoyo-pedujara-demise-of-immortality",
        "xlu-boss-phantylia-p1",
    ),
    (
        2,
        "Vessel of Destruction",
        24,
        "hoyo-pedujara-even-immortality-ends",
        "xlu-boss-phantylia-p2",
    ),
    (
        3,
        "Undying Starfall",
        10,
        "hoyo-samudrartha-echo",
        "xlu-boss-phantylia-p3",
    ),
];

const NIKADOR_PHASES: &[(u8, &str, i32, &str, &str)] = &[
    (
        1,
        "Spear of Castrum Kremnos",
        40,
        "hoyo-strife-titan-overture",
        "amp-boss-nikador-p1",
    ),
    (
        2,
        "Conquest of Ten Thousand Blades",
        24,
        "hoyo-titan-fury-cadence",
        "amp-boss-nikador-p2",
    ),
    (
        3,
        "Lance of Broken Honor",
        10,
        "hoyo-flame-chase-requiem",
        "amp-boss-nikador-p3",
    ),
];

const XLU_SEEDS: &[PlanarSeed] = &[
    PlanarSeed {
        name: "Jing Yuan",
        rarity: CardRarity::Mythic,
        role: CardRole::Companion,
        path: PathIdentity::Erudition,
        element: Some(ElementalType::Lightning),
        color_identity: pair(Color::White, Color::Blue),
        power_toughness: Some((3, 4)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [224, 206, 152],
        hosiery: None,
        ultimate: Some((130, "Lightbringer")),
        ost_stem: Some("hoyo-divine-foresight"),
        boss_phases: &[],
        summary: "General of the Cloud Knights. Accumulates Lightning-Lord hits that crash down in a massive multi-strike follow-up.",
    },
    PlanarSeed {
        name: "Dan Heng \u{00B7} Imbibitor Lunae",
        rarity: CardRarity::Mythic,
        role: CardRole::Companion,
        path: PathIdentity::Destruction,
        element: Some(ElementalType::Imaginary),
        color_identity: pair(Color::Blue, Color::Green),
        power_toughness: Some((5, 4)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [64, 156, 148],
        hosiery: None,
        ultimate: Some((140, "Azure's Aqua Ablutes All")),
        ost_stem: Some("hoyo-samudrartha"),
        boss_phases: &[],
        summary: "High Elder of the Vidyadhara. Spends up to three bonus skill resources to enhance Fulgurant Leap into a draconic blast.",
    },
    PlanarSeed {
        name: "Fu Xuan",
        rarity: CardRarity::Mythic,
        role: CardRole::Companion,
        path: PathIdentity::Preservation,
        element: Some(ElementalType::Quantum),
        color_identity: pair(Color::White, Color::Blue),
        power_toughness: Some((2, 5)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [212, 134, 186],
        hosiery: Some("xlu_fu_xuan_diviner_tights"),
        ultimate: Some((135, "Woes of Many Searched")),
        ost_stem: Some("hoyo-matrix-of-prescience"),
        boss_phases: &[],
        summary: "Master Diviner of the Divination Commission. Redistributes allied damage through the Matrix of Prescience and restores HP when low.",
    },
    PlanarSeed {
        name: "Jingliu",
        rarity: CardRarity::Mythic,
        role: CardRole::Companion,
        path: PathIdentity::Destruction,
        element: Some(ElementalType::Ice),
        color_identity: pair(Color::Blue, Color::Black),
        power_toughness: Some((5, 3)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [152, 198, 236],
        hosiery: Some("xlu_jingliu_transcendent_silk"),
        ultimate: Some((140, "Florephemeral Dreamflux")),
        ost_stem: Some("hoyo-transcendent-flash"),
        boss_phases: &[],
        summary: "Former Sword Champion who enters Spectral Transmigration, draining slivered vitality from allies to cleave foes with Ice.",
    },
    PlanarSeed {
        name: "Blade",
        rarity: CardRarity::Mythic,
        role: CardRole::Companion,
        path: PathIdentity::Destruction,
        element: Some(ElementalType::Wind),
        color_identity: pair(Color::Black, Color::Red),
        power_toughness: Some((4, 5)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [108, 62, 74],
        hosiery: None,
        ultimate: Some((130, "Death Sentence")),
        ost_stem: Some("hoyo-hellscape-blade"),
        boss_phases: &[],
        summary: "Immortal Stellaron Hunter. Every time Blade loses life, he charges Shuhu's Gift and answers with a sweeping Wind counterstrike.",
    },
    PlanarSeed {
        name: "Kafka",
        rarity: CardRarity::Mythic,
        role: CardRole::Companion,
        path: PathIdentity::Nihility,
        element: Some(ElementalType::Lightning),
        color_identity: pair(Color::Blue, Color::Black),
        power_toughness: Some((3, 3)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [132, 76, 128],
        hosiery: Some("xlu_kafka_spider_tights"),
        ultimate: Some((120, "Twilight Trill")),
        ost_stem: Some("hoyo-a-dramatic-irony"),
        boss_phases: &[],
        summary: "Mastermind of the Stellaron Hunters. Detonates every lingering Shock and attrition counter on enemies immediately.",
    },
    PlanarSeed {
        name: "Feixiao",
        rarity: CardRarity::Mythic,
        role: CardRole::Companion,
        path: PathIdentity::Hunt,
        element: Some(ElementalType::Wind),
        color_identity: pair(Color::Red, Color::White),
        power_toughness: Some((4, 3)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [92, 186, 168],
        hosiery: Some("xlu_feixiao_merlin_leggings"),
        ultimate: Some((12, "Terrasplit")),
        ost_stem: Some("hoyo-merlins-claw"),
        boss_phases: &[],
        summary: "General of the Yaoqing. Stacks Flying Aureus from allied attacks and rips through any Weakness bar with Windshear precision.",
    },
    PlanarSeed {
        name: "Lingsha",
        rarity: CardRarity::Rare,
        role: CardRole::Companion,
        path: PathIdentity::Abundance,
        element: Some(ElementalType::Fire),
        color_identity: pair(Color::Black, Color::Green),
        power_toughness: Some((2, 4)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [204, 88, 72],
        hosiery: Some("xlu_lingsha_incense_silk"),
        ultimate: Some((110, "Dripping Mist of Vermilion")),
        ost_stem: Some("hoyo-alchemy-incense"),
        boss_phases: &[],
        summary: "Cauldron Master of the Alchemy Commission. Summons Fuyuan incense spirits that cleanse debuffs and scorch Fire weaknesses.",
    },
    PlanarSeed {
        name: "Yunli",
        rarity: CardRarity::Rare,
        role: CardRole::Companion,
        path: PathIdentity::Destruction,
        element: Some(ElementalType::Physical),
        color_identity: pair(Color::Red, Color::White),
        power_toughness: Some((3, 4)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [198, 92, 84],
        hosiery: None,
        ultimate: Some((120, "Earthbind, Etherbreak")),
        ost_stem: None,
        boss_phases: &[],
        summary: "Young swordsmith of the Zhuming. Taunts incoming attackers and answers with devastating Physical Parry counterblows.",
    },
    PlanarSeed {
        name: "Jiaoqiu",
        rarity: CardRarity::Rare,
        role: CardRole::Companion,
        path: PathIdentity::Nihility,
        element: Some(ElementalType::Fire),
        color_identity: pair(Color::Black, Color::Red),
        power_toughness: Some((2, 3)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [216, 108, 76],
        hosiery: None,
        ultimate: Some((100, "Pyrograph Field")),
        ost_stem: None,
        boss_phases: &[],
        summary: "Foxian healer-turned-strategist. Spreads Ashen Roast stacks that amplify incoming Ultimate damage against every enemy.",
    },
    PlanarSeed {
        name: "HuoHuo",
        rarity: CardRarity::Rare,
        role: CardRole::Companion,
        path: PathIdentity::Abundance,
        element: Some(ElementalType::Wind),
        color_identity: pair(Color::Green, Color::White),
        power_toughness: Some((1, 4)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [108, 198, 162],
        hosiery: None,
        ultimate: Some((140, "Tail: Spiritual Domination")),
        ost_stem: Some("hoyo-fright-decree"),
        boss_phases: &[],
        summary: "Timid judge-in-training of the Ten-Lords Commission. Restores allied vitality and surges energy across the entire squad.",
    },
    PlanarSeed {
        name: "Tingyun",
        rarity: CardRarity::Uncommon,
        role: CardRole::Companion,
        path: PathIdentity::Harmony,
        element: Some(ElementalType::Lightning),
        color_identity: pair(Color::Green, Color::White),
        power_toughness: Some((1, 3)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [218, 168, 92],
        hosiery: Some("xlu_tingyun_skyfaring_tights"),
        ultimate: Some((130, "Amidst the Rejoicing Clouds")),
        ost_stem: None,
        boss_phases: &[],
        summary: "Amicassador of the Sky-Faring Commission. Grants Benediction power boosts and refills a target ally's Ultimate gauge.",
    },
    PlanarSeed {
        name: "Yukong",
        rarity: CardRarity::Uncommon,
        role: CardRole::Companion,
        path: PathIdentity::Harmony,
        element: Some(ElementalType::Imaginary),
        color_identity: pair(Color::White, Color::Green),
        power_toughness: Some((2, 3)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [214, 188, 128],
        hosiery: Some("xlu_yukong_helm_stockings"),
        ultimate: Some((130, "Diving Kestrel")),
        ost_stem: None,
        boss_phases: &[],
        summary: "Helm Master of the Sky-Faring Commission. Triggers Roaring Bowstrings to sharply boost the next two allied strikes.",
    },
    PlanarSeed {
        name: "Sushang",
        rarity: CardRarity::Uncommon,
        role: CardRole::Companion,
        path: PathIdentity::Hunt,
        element: Some(ElementalType::Physical),
        color_identity: mono(Color::White),
        power_toughness: Some((2, 2)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [212, 198, 174],
        hosiery: None,
        ultimate: Some((120, "Shape of Taixu: Dawn Herald")),
        ost_stem: None,
        boss_phases: &[],
        summary: "Cloud Knight newcomer who advances immediately after breaking a foe and unleashes Sword Stance bonus strikes.",
    },
    PlanarSeed {
        name: "Qingque",
        rarity: CardRarity::Uncommon,
        role: CardRole::Companion,
        path: PathIdentity::Erudition,
        element: Some(ElementalType::Quantum),
        color_identity: pair(Color::Blue, Color::Red),
        power_toughness: Some((2, 2)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [92, 172, 134],
        hosiery: Some("xlu_qingque_celestial_tights"),
        ultimate: Some((140, "A Quartet? Woo-hoo!")),
        ost_stem: None,
        boss_phases: &[],
        summary: "Diviner who would rather play Celestial Jade. Draws tiles until four match, firing a massive Hidden Hand Quantum blast.",
    },
    PlanarSeed {
        name: "Bailu",
        rarity: CardRarity::Rare,
        role: CardRole::Companion,
        path: PathIdentity::Abundance,
        element: Some(ElementalType::Lightning),
        color_identity: pair(Color::Green, Color::Blue),
        power_toughness: Some((1, 4)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [118, 168, 226],
        hosiery: None,
        ultimate: Some((100, "Felicitous Thunderleap")),
        ost_stem: None,
        boss_phases: &[],
        summary: "High Elder healer of the Vidyadhara. Weaves Invigoration wards that rescue one fallen ally from lethal damage.",
    },
    PlanarSeed {
        name: "Xueyi",
        rarity: CardRarity::Uncommon,
        role: CardRole::Companion,
        path: PathIdentity::Destruction,
        element: Some(ElementalType::Quantum),
        color_identity: pair(Color::Black, Color::Blue),
        power_toughness: Some((3, 2)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [112, 84, 152],
        hosiery: Some("xlu_xueyi_puppet_stockings"),
        ultimate: Some((120, "Divine Castigation")),
        ost_stem: None,
        boss_phases: &[],
        summary: "Ten-Lords puppet judge. Tracks Karma from toughness reduction and ignores weakness types during her Ultimate execution.",
    },
    PlanarSeed {
        name: "Hanya",
        rarity: CardRarity::Uncommon,
        role: CardRole::Companion,
        path: PathIdentity::Harmony,
        element: Some(ElementalType::Physical),
        color_identity: pair(Color::White, Color::Black),
        power_toughness: Some((1, 3)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [168, 148, 184],
        hosiery: Some("xlu_hanya_scribe_tights"),
        ultimate: Some((140, "Ten-Lords' Decree, All Shall Obey")),
        ost_stem: None,
        boss_phases: &[],
        summary: "Judge-scribe of the Ten-Lords Commission. Brands foes with Burden to refund skill resources whenever allies strike them.",
    },
    PlanarSeed {
        name: "Phantylia, the Undying",
        rarity: CardRarity::Mythic,
        role: CardRole::Boss,
        path: PathIdentity::Destruction,
        element: Some(ElementalType::Wind),
        color_identity: pair(Color::Black, Color::Green),
        power_toughness: Some((7, 7)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [76, 132, 92],
        hosiery: None,
        ultimate: Some((160, "Starcrusher Bloom")),
        ost_stem: Some("hoyo-pedujara-even-immortality-ends"),
        boss_phases: PHANTYLIA_PHASES,
        summary: "Three-phase Boss Saga merging Abundance lotus roots with Destruction starfire inside Scalegorge Waterscape.",
    },
    PlanarSeed {
        name: "Ambrosial Arbor",
        rarity: CardRarity::Rare,
        role: CardRole::Location,
        path: PathIdentity::Abundance,
        element: Some(ElementalType::Wind),
        color_identity: mono(Color::Green),
        power_toughness: None,
        is_legendary: true,
        is_designated_commander: false,
        palette: [84, 158, 96],
        hosiery: None,
        ultimate: None,
        ost_stem: Some("hoyo-ambrosial-canopy"),
        boss_phases: &[],
        summary: "Mythic relic tree anchored in the Luofu's heart. Generates Green mana and places a regeneration counter on damaged creatures.",
    },
];

const AMP_SEEDS: &[PlanarSeed] = &[
    PlanarSeed {
        name: "Aglaea",
        rarity: CardRarity::Mythic,
        role: CardRole::Companion,
        path: PathIdentity::Remembrance,
        element: Some(ElementalType::Lightning),
        color_identity: pair(Color::White, Color::Blue),
        power_toughness: Some((3, 4)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [228, 198, 118],
        hosiery: Some("amp_aglaea_goldweaver_silk"),
        ultimate: Some((350, "Dance, Destined Weaveress")),
        ost_stem: Some("hoyo-thread-of-gold"),
        boss_phases: &[],
        summary: "Goldweaver of Okhema. Summons a Garmentmaker memosprite that stitches Lightning strikes in rapid accelerating tandem.",
    },
    PlanarSeed {
        name: "Tribbie",
        rarity: CardRarity::Mythic,
        role: CardRole::Companion,
        path: PathIdentity::Harmony,
        element: Some(ElementalType::Quantum),
        color_identity: pair(Color::Red, Color::White),
        power_toughness: Some((1, 3)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [226, 98, 108],
        hosiery: None,
        ultimate: Some((120, "Guess Who Lives Here")),
        ost_stem: Some("hoyo-century-gate"),
        boss_phases: &[],
        summary: "Demigod triplet of Passage. Opens a resonance zone after allied Ultimates and launches coordinated Quantum follow-ups.",
    },
    PlanarSeed {
        name: "Mydei",
        rarity: CardRarity::Mythic,
        role: CardRole::Companion,
        path: PathIdentity::Destruction,
        element: Some(ElementalType::Imaginary),
        color_identity: pair(Color::Black, Color::Red),
        power_toughness: Some((5, 5)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [198, 74, 58],
        hosiery: None,
        ultimate: Some((160, "Throne of Bones")),
        ost_stem: Some("hoyo-kremnos-warhorn"),
        boss_phases: &[],
        summary: "Undying crown prince of Castrum Kremnos. Enters Vendetta state after sacrificing vitality to hurl Kingslayer strikes.",
    },
    PlanarSeed {
        name: "Castorice",
        rarity: CardRarity::Mythic,
        role: CardRole::Companion,
        path: PathIdentity::Remembrance,
        element: Some(ElementalType::Quantum),
        color_identity: pair(Color::White, Color::Black),
        power_toughness: Some((3, 5)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [148, 118, 198],
        hosiery: Some("amp_castorice_asphodel_tights"),
        ultimate: Some((100, "Doomshroom: Netherwing Roar")),
        ost_stem: Some("hoyo-nether-elegy"),
        boss_phases: &[],
        summary: "Servant of Death in Amphoreus. Channels allied HP flux to summon the Netherwing dragon and shield teammates near defeat.",
    },
    PlanarSeed {
        name: "Anaxa",
        rarity: CardRarity::Rare,
        role: CardRole::Companion,
        path: PathIdentity::Erudition,
        element: Some(ElementalType::Wind),
        color_identity: pair(Color::Blue, Color::Green),
        power_toughness: Some((2, 3)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [92, 168, 148],
        hosiery: None,
        ultimate: Some((140, "Sprouting Life Sculpts Earth")),
        ost_stem: None,
        boss_phases: &[],
        summary: "Sage of the Grove of Epiphany. Implants missing elemental weaknesses across enemy boards and doubles skill volleys.",
    },
    PlanarSeed {
        name: "Hyacine",
        rarity: CardRarity::Rare,
        role: CardRole::Companion,
        path: PathIdentity::Remembrance,
        element: Some(ElementalType::Wind),
        color_identity: pair(Color::Green, Color::White),
        power_toughness: Some((2, 4)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [142, 208, 196],
        hosiery: Some("amp_hyacine_twilight_sheer"),
        ultimate: Some((140, "We Who Fly Into Twilight")),
        ost_stem: None,
        boss_phases: &[],
        summary: "Physician of the Twilight Courtyard. Calls forth Little Ica to mend team HP ceilings and disperse Wind debuffs.",
    },
    PlanarSeed {
        name: "Cipher",
        rarity: CardRarity::Rare,
        role: CardRole::Companion,
        path: PathIdentity::Nihility,
        element: Some(ElementalType::Quantum),
        color_identity: pair(Color::Blue, Color::Black),
        power_toughness: Some((3, 2)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [88, 108, 174],
        hosiery: Some("amp_cipher_trickery_tights"),
        ultimate: Some((130, "Yours Truly, Kitty Phantom Thief!")),
        ost_stem: None,
        boss_phases: &[],
        summary: "Fleet-footed Chrysos Heir of Trickery. Records damage dealt to a Patron target and unleashes it back as true damage.",
    },
    PlanarSeed {
        name: "Phainon",
        rarity: CardRarity::Mythic,
        role: CardRole::Companion,
        path: PathIdentity::Destruction,
        element: Some(ElementalType::Physical),
        color_identity: pair(Color::White, Color::Blue),
        power_toughness: Some((4, 4)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [204, 218, 242],
        hosiery: None,
        ultimate: Some((12, "He Who Bears the World Must Burn")),
        ost_stem: Some("hoyo-deliverer-dawn"),
        boss_phases: &[],
        summary: "Nameless Deliverer of Aedes Elysiae. Gathers Coreflame charges when targeted by allies to transform into a radiant titan.",
    },
    PlanarSeed {
        name: "Hysilens",
        rarity: CardRarity::Rare,
        role: CardRole::Companion,
        path: PathIdentity::Nihility,
        element: Some(ElementalType::Physical),
        color_identity: pair(Color::Blue, Color::Black),
        power_toughness: Some((2, 4)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [74, 134, 186],
        hosiery: Some("amp_hysilens_siren_stockings"),
        ultimate: Some((115, "Maelstrom Rhapsody")),
        ost_stem: None,
        boss_phases: &[],
        summary: "Ocean-song commander of the Chrysos Heirs. Lays down tidal melodies that turn Physical attrition into cascading echoes.",
    },
    PlanarSeed {
        name: "Cerydra",
        rarity: CardRarity::Rare,
        role: CardRole::Companion,
        path: PathIdentity::Harmony,
        element: Some(ElementalType::Wind),
        color_identity: pair(Color::White, Color::Green),
        power_toughness: Some((2, 3)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [118, 178, 212],
        hosiery: Some("amp_cerydra_imperator_silk"),
        ultimate: Some((130, "All Is Chess, Checkmate in Four")),
        ost_stem: None,
        boss_phases: &[],
        summary: "Tactician sovereign of the Law. Elevates an ally to Pawn-Turned-Queen status so its signature skill fires twice.",
    },
    PlanarSeed {
        name: "Cyrene",
        rarity: CardRarity::Mythic,
        role: CardRole::Companion,
        path: PathIdentity::Remembrance,
        element: Some(ElementalType::Ice),
        color_identity: pair(Color::White, Color::Blue),
        power_toughness: Some((2, 4)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [228, 172, 212],
        hosiery: Some("amp_cyrene_ripple_tights"),
        ultimate: Some((120, "Poem of First Dawn")),
        ost_stem: Some("hoyo-ripples-of-past-reverie"),
        boss_phases: &[],
        summary: "Chronicler of Amphoreus's closing page. Reframes past memory echoes into a fresh turn of coordinated Ice brilliance.",
    },
    PlanarSeed {
        name: "Trailblazer of Remembrance",
        rarity: CardRarity::Mythic,
        role: CardRole::Trailblazer,
        path: PathIdentity::Remembrance,
        element: Some(ElementalType::Ice),
        color_identity: pair(Color::White, Color::Black),
        power_toughness: Some((3, 3)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [178, 206, 236],
        hosiery: None,
        ultimate: Some((160, "Together, We Write Tomorrow!")),
        ost_stem: Some("hoyo-mem-chronicle"),
        boss_phases: &[],
        summary: "Stelle inscribing the Flame-Chase with the quill of Oronyx. Calls forth Mem to advance an ally and add true Ice damage.",
    },
    PlanarSeed {
        name: "Mem, Whisper of Time",
        rarity: CardRarity::Rare,
        role: CardRole::Support,
        path: PathIdentity::Remembrance,
        element: Some(ElementalType::Ice),
        color_identity: mono(Color::Blue),
        power_toughness: Some((1, 2)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [232, 198, 224],
        hosiery: None,
        ultimate: Some((100, "Lemme! Help! You!")),
        ost_stem: None,
        boss_phases: &[],
        summary: "Memosprite born of lingering recollection. Fills charge whenever allies draw or gain energy, granting Mem's Support.",
    },
    PlanarSeed {
        name: "Nikador, Strife Titan",
        rarity: CardRarity::Mythic,
        role: CardRole::Boss,
        path: PathIdentity::Destruction,
        element: Some(ElementalType::Lightning),
        color_identity: pair(Color::Black, Color::Red),
        power_toughness: Some((8, 6)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [188, 128, 64],
        hosiery: None,
        ultimate: Some((160, "Titans' Spear of Conquest")),
        ost_stem: Some("hoyo-flame-chase-requiem"),
        boss_phases: NIKADOR_PHASES,
        summary: "Three-phase Boss Saga bearing the Coreflame of Strife. Splits its War Armor across three escalating trial phases.",
    },
    PlanarSeed {
        name: "Pollux, Netherwing",
        rarity: CardRarity::Rare,
        role: CardRole::Boss,
        path: PathIdentity::Remembrance,
        element: Some(ElementalType::Quantum),
        color_identity: pair(Color::White, Color::Black),
        power_toughness: Some((5, 5)),
        is_legendary: true,
        is_designated_commander: false,
        palette: [124, 88, 178],
        hosiery: None,
        ultimate: Some((120, "Breath of the River of Souls")),
        ost_stem: None,
        boss_phases: &[],
        summary: "Twin dragon of death and rebirth. Soars over the battlefield to siphon HP flux into sweeping Quantum flame.",
    },
    PlanarSeed {
        name: "Flame-Chase Oath",
        rarity: CardRarity::Uncommon,
        role: CardRole::Event,
        path: PathIdentity::Harmony,
        element: Some(ElementalType::Fire),
        color_identity: pair(Color::Red, Color::White),
        power_toughness: None,
        is_legendary: false,
        is_designated_commander: false,
        palette: [226, 152, 74],
        hosiery: None,
        ultimate: None,
        ost_stem: None,
        boss_phases: &[],
        summary: "Put a Coreflame counter on each Chrysos Heir or Trailblazer you control; they gain vigilance and +1/+1 until end of turn.",
    },
    PlanarSeed {
        name: "Okhema, Holy City",
        rarity: CardRarity::Rare,
        role: CardRole::Location,
        path: PathIdentity::Preservation,
        element: Some(ElementalType::Imaginary),
        color_identity: mono(Color::White),
        power_toughness: None,
        is_legendary: true,
        is_designated_commander: false,
        palette: [238, 224, 186],
        hosiery: None,
        ultimate: None,
        ost_stem: Some("hoyo-eternal-okhema"),
        boss_phases: &[],
        summary: "Bastion beneath the eternal Dawn Device. Shield counters on your permanents absorb one extra point of combat damage.",
    },
    PlanarSeed {
        name: "Vortex of Genesis",
        rarity: CardRarity::Rare,
        role: CardRole::Location,
        path: PathIdentity::Remembrance,
        element: Some(ElementalType::Quantum),
        color_identity: ColorIdentity::EMPTY,
        power_toughness: None,
        is_legendary: true,
        is_designated_commander: false,
        palette: [116, 148, 198],
        hosiery: None,
        ultimate: None,
        ost_stem: None,
        boss_phases: &[],
        summary: "Mirror pool anchoring the twelve Titan Coreflames. Taps for colorless mana or filters any color for Remembrance spells.",
    },
    PlanarSeed {
        name: "Coreflame of Worldbearing",
        rarity: CardRarity::Rare,
        role: CardRole::Relic,
        path: PathIdentity::Destruction,
        element: Some(ElementalType::Imaginary),
        color_identity: ColorIdentity::EMPTY,
        power_toughness: None,
        is_legendary: true,
        is_designated_commander: false,
        palette: [236, 182, 82],
        hosiery: None,
        ultimate: None,
        ost_stem: None,
        boss_phases: &[],
        summary: "Radiant Titan ember borne by the Deliverer. Equipped creature gains +2/+2 and builds double Ultimate energy on combat hits.",
    },
    PlanarSeed {
        name: "Tide of Time",
        rarity: CardRarity::Common,
        role: CardRole::Event,
        path: PathIdentity::Remembrance,
        element: Some(ElementalType::Ice),
        color_identity: mono(Color::Blue),
        power_toughness: None,
        is_legendary: false,
        is_designated_commander: false,
        palette: [128, 178, 228],
        hosiery: None,
        ultimate: None,
        ost_stem: None,
        boss_phases: &[],
        summary: "Return target permanent to its owner's hand or rewind one elapsed turn counter, then draw a card.",
    },
];

/// Summary counts for the 70-card Planar Expansion and combined 356-card full-descriptor catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanarExpansionStats {
    /// Cards in Penacony Set 1 (`PEN`, `246`).
    pub penacony_set1_cards: usize,
    /// Cards in Penacony Set 2 (`PE2`, `30`).
    pub penacony_set2_cards: usize,
    /// Designated enemy-pair commanders in Penacony Set 2 (`5`).
    pub penacony_set2_commanders: usize,
    /// Cards in Xianzhou Luofu (`XLU`, `20`).
    pub xianzhou_luofu_cards: usize,
    /// Cards in Amphoreus (`AMP`, `20`).
    pub amphoreus_cards: usize,
    /// Cards in Herta Space Station (`HSS`, `20`).
    pub herta_space_station_cards: usize,
    /// Cards in Jarilo-VI (`JVI`, `20`).
    pub jarilo_vi_cards: usize,
    /// Total cards across the expansion catalogs (`PE2` + `XLU` + `AMP` = `70`).
    pub expansion_cards: usize,
    /// Total unique full-descriptor cards (`PEN` + `PE2` + `XLU` + `AMP` + `HSS` + `JVI` = `356`).
    pub total_cards: usize,
    /// Total printed card faces across all six catalogs (`357`, including Firefly/SAM DFC).
    pub total_faces: usize,
    /// Number of multi-phase Boss Saga cards across all six catalogs.
    pub boss_saga_cards: usize,
    /// Number of expansion cards tagged with cloth/hosiery simulation presets.
    pub hosiery_tagged_expansion_cards: usize,
}

/// Returns all 20 unique cards in the Xianzhou Luofu (`XLU`, `xlu-001`..`xlu-020`) set.
#[must_use]
pub fn xianzhou_luofu_set() -> Vec<PenaconyCardRecord> {
    XLU_SEEDS
        .iter()
        .copied()
        .enumerate()
        .map(|(index, seed)| build_planar_record(PlanarSetId::XianzhouLuofu, index, seed))
        .collect()
}

/// Returns all 20 unique cards in the Amphoreus (`AMP`, `amp-001`..`amp-020`) set.
#[must_use]
pub fn amphoreus_set() -> Vec<PenaconyCardRecord> {
    AMP_SEEDS
        .iter()
        .copied()
        .enumerate()
        .map(|(index, seed)| build_planar_record(PlanarSetId::Amphoreus, index, seed))
        .collect()
}

/// Returns the full-descriptor card records for the specified [`PlanarSetId`].
#[must_use]
pub fn records_for_planar_set(id: PlanarSetId) -> Vec<PenaconyCardRecord> {
    match id {
        PlanarSetId::PenaconySet1 => penacony_full_set(),
        PlanarSetId::PenaconySet2 => penacony_set2(),
        PlanarSetId::XianzhouLuofu => xianzhou_luofu_set(),
        PlanarSetId::Amphoreus => amphoreus_set(),
        PlanarSetId::HertaSpaceStation => herta_space_station_set(),
        PlanarSetId::JariloVi => jarilo_vi_set(),
    }
}

/// Returns all 70 cards in the Planar Expansion (`PE2` + `XLU` + `AMP`).
#[must_use]
pub fn all_planar_expansion_records() -> Vec<PenaconyCardRecord> {
    let mut records = Vec::with_capacity(PLANAR_EXPANSION_SIZE);
    records.extend(penacony_set2());
    records.extend(xianzhou_luofu_set());
    records.extend(amphoreus_set());
    records
}

/// Returns all 356 full-descriptor HSR card records (`PEN` + `PE2` + `XLU` + `AMP` + `HSS` + `JVI`).
#[must_use]
pub fn all_hsr_card_records() -> Vec<PenaconyCardRecord> {
    let mut records = Vec::with_capacity(ALL_HSR_RECORDS_SIZE);
    records.extend(penacony_full_set());
    records.extend(all_planar_expansion_records());
    records.extend(herta_space_station_set());
    records.extend(jarilo_vi_set());
    records
}

/// Computes summary statistics across the 70-card Planar Expansion and 356-card combined catalog.
#[must_use]
pub fn planar_expansion_stats() -> PlanarExpansionStats {
    let pen = penacony_full_set();
    let pe2 = penacony_set2();
    let xlu = xianzhou_luofu_set();
    let amp = amphoreus_set();
    let hss = herta_space_station_set();
    let jvi = jarilo_vi_set();

    let penacony_set2_commanders = pe2
        .iter()
        .filter(|card| card.assets.is_designated_commander)
        .count();
    let expansion_cards = pe2.len() + xlu.len() + amp.len();
    let total_cards = pen.len() + expansion_cards + hss.len() + jvi.len();

    let total_faces: usize = pen
        .iter()
        .chain(pe2.iter())
        .chain(xlu.iter())
        .chain(amp.iter())
        .chain(hss.iter())
        .chain(jvi.iter())
        .map(PenaconyCardRecord::face_count)
        .sum();
    let boss_saga_cards = pen
        .iter()
        .chain(pe2.iter())
        .chain(xlu.iter())
        .chain(amp.iter())
        .chain(hss.iter())
        .chain(jvi.iter())
        .filter(|card| card.spec.boss_saga.is_some())
        .count();
    let hosiery_tagged_expansion_cards = pe2
        .iter()
        .chain(xlu.iter())
        .chain(amp.iter())
        .filter(|card| card.assets.hosiery_preset_key.is_some())
        .count();

    PlanarExpansionStats {
        penacony_set1_cards: pen.len(),
        penacony_set2_cards: pe2.len(),
        penacony_set2_commanders,
        xianzhou_luofu_cards: xlu.len(),
        amphoreus_cards: amp.len(),
        herta_space_station_cards: hss.len(),
        jarilo_vi_cards: jvi.len(),
        expansion_cards,
        total_cards,
        total_faces,
        boss_saga_cards,
        hosiery_tagged_expansion_cards,
    }
}
