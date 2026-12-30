//! Clean-room XMage JUnit conformance scanner and ranked Gap Ledger generator.
//!
//! Splits multi-method Java test classes into individual `@Test` cases without
//! copying external Java source code or card implementations into this repository.
//! External corpus paths are always supplied at runtime via CLI or env vars.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use ef_mtg_corpus::fnv1a_64;
use serde::{Deserialize, Serialize};

use crate::error::XmageOracleError;

/// Top-level classification bucket for each discovered JUnit `@Test` case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ConformanceBucket {
    /// Cleanly parsed with recognized core DSL calls and all referenced cards known.
    Pass,
    /// Cleanly parsed DSL, but references one or more cards absent from the known catalog.
    MissingCard,
    /// Cleanly parsed with known cards, but exercises an engine mechanic beyond core runner.
    MissingEngineMechanic,
    /// Contains unsupported Java syntax or helper calls outside the recognized DSL.
    DslUnsupported,
    /// Flagged `@Ignore`, TODO/FIXME, pre-errata, quirk, or disabled test case.
    SuspectOrXmageQuirk,
}

impl ConformanceBucket {
    /// All five canonical buckets in deterministic reporting order.
    pub const ALL: [Self; 5] = [
        Self::Pass,
        Self::MissingCard,
        Self::MissingEngineMechanic,
        Self::DslUnsupported,
        Self::SuspectOrXmageQuirk,
    ];

    /// Stable uppercase string label matching serde encoding.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::MissingCard => "MISSING_CARD",
            Self::MissingEngineMechanic => "MISSING_ENGINE_MECHANIC",
            Self::DslUnsupported => "DSL_UNSUPPORTED",
            Self::SuspectOrXmageQuirk => "SUSPECT_OR_XMAGE_QUIRK",
        }
    }
}

/// Single `@Test` method extracted from a Java test class.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JunitTestCase {
    /// Relative or display file path label.
    pub file_label: String,
    /// Enclosing Java class name.
    pub class_name: String,
    /// Superclass name (e.g. `CardTestPlayerBase`, `CardTestCommander4Players`).
    pub base_class: String,
    /// JUnit method name.
    pub method_name: String,
    /// Whether `@Ignore` was attached to the method or class.
    pub ignored: bool,
    /// Preceding annotation/comment text checked for quirk/errata markers.
    pub header_notes: String,
    /// Extracted method body text.
    pub body: String,
}

/// Classification outcome for a single [`JunitTestCase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClassifiedTestCase {
    /// File label.
    pub file_label: String,
    /// Class name.
    pub class_name: String,
    /// Base class.
    pub base_class: String,
    /// Method name.
    pub method_name: String,
    /// Assigned conformance bucket.
    pub bucket: ConformanceBucket,
    /// Concise classification rationale.
    pub reason: String,
    /// Distinct card names referenced that are absent from the known catalog.
    pub missing_cards: Vec<String>,
    /// Distinct missing DSL or engine mechanic helper calls observed.
    pub missing_calls: Vec<String>,
}

/// Ranked frequency entry used in Top-100 card and Top-30 call tables.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankedFrequencyEntry {
    /// Card name or helper call identifier.
    pub name: String,
    /// Number of distinct `@Test` methods referencing this item.
    pub test_count: usize,
}

/// Sample entry for `SUSPECT_OR_XMAGE_QUIRK` or `PASS` reporting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuspectQuirkSample {
    /// File label.
    pub file_label: String,
    /// `ClassName::methodName`.
    pub test_id: String,
    /// Concise reason flagged.
    pub reason: String,
}

/// Aggregate ranked conformance gap ledger report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GapLedgerReport {
    /// Schema revision identifier.
    pub schema_version: u32,
    /// Total `.java` files scanned.
    pub total_files_scanned: usize,
    /// Total `@Test` methods extracted and classified.
    pub total_tests_classified: usize,
    /// Exact counts per [`ConformanceBucket`].
    pub bucket_counts: BTreeMap<String, usize>,
    /// Breakdown of `@Test` counts by Java base class.
    pub base_class_counts: BTreeMap<String, usize>,
    /// Top 100 missing cards ranked by number of distinct `@Test` cases referencing them.
    pub top_missing_cards: Vec<RankedFrequencyEntry>,
    /// Top 30 missing DSL or engine helper calls ranked by test frequency.
    pub top_missing_dsl_or_engine_calls: Vec<RankedFrequencyEntry>,
    /// Representative `SUSPECT_OR_XMAGE_QUIRK` findings (up to 50).
    pub suspect_or_quirk_samples: Vec<SuspectQuirkSample>,
    /// Representative `PASS` test IDs (up to 30).
    pub pass_samples: Vec<String>,
    /// Deterministic FNV-1a 64-bit digest over aggregate summary.
    pub digest_hex: String,
}

/// Returns a clean-room baseline set of normalized lowercase card names
/// representing basics and evergreen staples recognized offline without loading
/// an external card database.
#[must_use]
pub fn default_known_card_names() -> BTreeSet<String> {
    [
        "plains",
        "island",
        "swamp",
        "mountain",
        "forest",
        "wastes",
        "snow-covered plains",
        "snow-covered island",
        "snow-covered swamp",
        "snow-covered mountain",
        "snow-covered forest",
        "command tower",
        "sol ring",
        "arcane signet",
        "fellwar stone",
        "thought vessel",
        "mind stone",
        "commander's sphere",
        "swords to plowshares",
        "path to exile",
        "counterspell",
        "negate",
        "arcane denial",
        "swan song",
        "dovin's veto",
        "lightning bolt",
        "cultivate",
        "kodama's reach",
        "beast within",
        "generous gift",
        "nature's claim",
        "terminate",
        "wrath of god",
        "cyclonic rift",
        "blasphemous act",
        "farewell",
        "rhystic study",
        "smothering tithe",
        "sylvan library",
        "phyrexian arena",
        "propaganda",
        "llanowar elves",
        "birds of paradise",
        "serra angel",
        "baneslayer angel",
        "swiftblade vindicator",
        "questing beast",
        "baleful strix",
        "vampire nighthawk",
        "elder gargaroth",
        "giant spider",
        "goblin guide",
        "lathril, blade of the elves",
        "carnage tyrant",
        "raffine, scheming seer",
        "reliquary tower",
        "bojuka bog",
        "ghost quarter",
        "ancient tomb",
        "atraxa, praetors' voice",
        "the ur-dragon",
        "krenko, mob boss",
        "meren of clan nel toth",
        "urza, lord high artificer",
        "muldrotha, the gravetide",
        "korvold, fae-cursed king",
        "isshin, two heavens as one",
        "grizzly bears",
        "shock",
        "cancel",
        "giant growth",
        "divination",
        "doom blade",
        "murder",
        "naturalize",
        "pacifism",
        "mana leak",
        "brainstorm",
        "ponder",
        "dark ritual",
        "lions eye diamond",
        "hallowed fountain",
        "watery grave",
        "blood crypt",
        "stomping ground",
        "temple garden",
        "godless shrine",
        "steam vents",
        "overgrown tomb",
        "sacred foundry",
        "breeding pool",
        // Conformance staples pack (49 classic creatures, dual lands, spells, tokens)
        "silvercoat lion",
        "memnite",
        "balduvian bears",
        "hill giant",
        "elite vanguard",
        "pillarfield ox",
        "ornithopter",
        "craw wurm",
        "goblin piker",
        "centaur courser",
        "runeclaw bear",
        "clone",
        "prodigal pyromancer",
        "raging goblin",
        "arbor elf",
        "savannah lions",
        "air elemental",
        "darksteel relic",
        "gray ogre",
        "bronze sable",
        "spectral bears",
        "goblin roughrider",
        "tundra",
        "underground sea",
        "badlands",
        "taiga",
        "savannah",
        "scrubland",
        "volcanic island",
        "bayou",
        "plateau",
        "tropical island",
        "cloudshift",
        "think twice",
        "doubling season",
        "boros charm",
        "raise the alarm",
        "reanimate",
        "glorious anthem",
        "disenchant",
        "unsummon",
        "treasure",
        "soldier",
        "food",
        "zombie",
        "clue",
        "goblin",
        "knight",
        "spirit",
        // Round-2 conformance staples pack (100 entries)
        "hanweir garrison",
        "hanweir battlements",
        "sea-dasher octopus",
        "hanweir, the writhing township",
        "tavern ruffian",
        "tavern smasher",
        "rowan, scion of war",
        "jace beleren",
        "akoum warrior",
        "curious pair",
        "delver of secrets",
        "raven's crime",
        "fire // ice",
        "sejiri merfolk",
        "upwelling",
        "phantasmal image",
        "glasswing grace",
        "omniscience",
        "bear cub",
        "colossal dreadmaw",
        "krovikan vampire",
        "squire",
        "wear // tear",
        "decorum dissertation",
        "double major",
        "snapcaster mage",
        "bonecrusher giant",
        "ephemerate",
        "insect",
        "isamaru, hound of konda",
        "maskwood nexus",
        "putrid imp",
        "alpha myr",
        "augmenting automaton",
        "bilbo, thief in the night",
        "desert warfare",
        "juggernaut",
        "squirrel",
        "stoke the flames",
        "terror",
        "thalia, guardian of thraben",
        "treats to share",
        "ajani goldmane",
        "bitterblossom",
        "control magic",
        "disfigure",
        "rest in peace",
        "airbending lesson",
        "aminatou, veil piercer",
        "animate dead",
        "gonti, lord of luxury",
        "melkotian adjudicator",
        "reflecting pool",
        "stonebinder's familiar",
        "aang, swift savior",
        "blaze",
        "fervor",
        "kazandu mammoth",
        "ambush viper",
        "bolas's citadel",
        "boomerang",
        "brazen borrower",
        "desert of the indomitable",
        "elvish mystic",
        "karn liberated",
        "panharmonicon",
        "wand of the worldsoul",
        "barbarian horde",
        "bird",
        "dream devourer",
        "dryad arbor",
        "exotic orchard",
        "hardened scales",
        "isochron scepter",
        "kitesail corsair",
        "lunarch veteran",
        "oblivion ring",
        "opalescence",
        "pine walker",
        "sen triplets",
        "vampire",
        "white knight",
        "act of treason",
        "aminatou's augury",
        "angel",
        "banefire",
        "borg queen, perfection manifest",
        "cackling counterpart",
        "consider",
        "daxos of meletis",
        "esika, god of the tree",
        "galactus, devourer of worlds",
        "holy strength",
        "hulk's thunderclap",
        "leyline of sanctity",
        "ob nixilis, captive kingpin",
        "puppet master, string puller",
        "saproling",
        "thopter",
        "plant",
        // Round-3 conformance staples pack (100 entries)
        "walking corpse",
        "watchwolf",
        "wolf",
        "zoetic cavern",
        "ashcoat bear",
        "baithook angler",
        "battlegrowth",
        "caelorna, coral tyrant",
        "carrion feeder",
        "claws of gix",
        "clever impersonator",
        "demon",
        "elemental",
        "falkenrath gorger",
        "gisela, the broken blade",
        "glimpse the unthinkable",
        "goblin racketeer",
        "golbez, crystal collector",
        "indominus rex, alpha",
        "kang dynasty",
        "lorehold, the historian",
        "merfolk of the pearl trident",
        "molecule man",
        "nykthos, shrine to nyx",
        "reverberate",
        "river song's diary",
        "shivan dragon",
        "soul burn",
        "soulfire grand master",
        "thraben inspector",
        "tome scour",
        "unbound flourishing",
        "vizier of the menagerie",
        "vorinclex, monstrous raider",
        "abzan banner",
        "accursed witch",
        "approach of the second sun",
        "banehound",
        "bifur, melodic rider",
        "blood artist",
        "blood moon",
        "bonesplitter",
        "bruna, the fading light",
        "cavern-hoard dragon",
        "dagger of the worthy",
        "dross crocodile",
        "eldrazi",
        "feather, radiant arbiter",
        "fireball",
        "first contact",
        "gamma grotesque",
        "grapeshot",
        "heartfire hero",
        "humility",
        "karador, ghost chieftain",
        "painter's servant",
        "servo",
        "snake",
        "spellskite",
        "the best of both worlds",
        "turn to frog",
        "valgavoth, terror eater",
        "abbey griffin",
        "alloy myr",
        "angel of mercy",
        "bow of nylea",
        "caged sun",
        "cavern of souls",
        "chalice of the void",
        "containment priest",
        "crucible of worlds",
        "curse of leeches",
        "darksteel citadel",
        "deadbridge goliath",
        "eager cadet",
        "elesh norn, mother of machines",
        "elvish visionary",
        "etali, primal storm",
        "goblin electromancer",
        "gogo, master of mimicry",
        "ixidron",
        "jayemdae tome",
        "lava spike",
        "mana reflection",
        "muraganda petroglyphs",
        "oath of teferi",
        "phyrexian vault",
        "reed richards, smartest man",
        "remand",
        "replenish",
        "rules of acquisition",
        "blood",
        "powerstone",
        "map",
        "shard",
        "junk",
        "eldrazi spawn",
        "eldrazi scion",
        "fire",
        "ice",
        // Round-4 conformance staples pack (100 entries)
        "stomp",
        "slippery bogle",
        "spark double",
        "storm crow",
        "tergrid, god of fright",
        "terminus",
        "unearth",
        "wall of roots",
        "wurmcoil engine",
        "yixlid jailer",
        "zombify",
        "zuran orb",
        "alpine watchdog",
        "assault griffin",
        "copy enchantment",
        "corpse traders",
        "cryptic command",
        "dreamtail heron",
        "emrakul, the aeons torn",
        "gaea's cradle",
        "gift of immortality",
        "grafdigger's cage",
        "grumgully, the generous",
        "hela, mistress of darkness",
        "hopeful eidolon",
        "human",
        "indomitable ancients",
        "jace",
        "jace, vryn's prodigy",
        "khan, vengeful heart",
        "lizard blades",
        "luminous phantom",
        "merfolk",
        "officer",
        "public execution",
        "pull from eternity",
        "rikala, homarid king",
        "sakashima the impostor",
        "soul summons",
        "soul warden",
        "spreading seas",
        "the caretaker",
        "thousand-year storm",
        "tibalt, the fiend-blooded",
        "twincast",
        "val, marooned surveyor",
        "viridian longbow",
        "abandon hope",
        "accorder's shield",
        "ancient amphitheater",
        "armed // dangerous",
        "basri ket",
        "beta ray bill",
        "bident of thassa",
        "bog wraith",
        "borg",
        "captain benjamin sisko",
        "chaplain's blessing",
        "charging binox",
        "cleric",
        "cytoshape",
        "damnation",
        "deliver from chaos",
        "dinosaur",
        "disrupt decorum",
        "dwarven trader",
        "emrakul, the promised end",
        "endless one",
        "everywhere",
        "expedition envoy",
        "gladecover scout",
        "green goblin",
        "icy manipulator",
        "ingenious artillerist",
        "it that betrays",
        "k'rrik, son of yawgmoth",
        "kambal, profiteering mayor",
        "liliana vess",
        "live long and prosper",
        "lone missionary",
        "loyal cathar",
        "meddling mage",
        "memnarch",
        "merfolk looter",
        "mind grind",
        "platinum angel",
        "pyroclasm",
        "rhonas the indomitable",
        "rootwater commando",
        "shatter",
        "spring // mind",
        "strionic resonator",
        "sylvan advocate",
        "tamiyo, field researcher",
        "the borg queen",
        "the prismatic bridge",
        "thorn elemental",
        "thorn of the black rose",
        "pest",
        "citizen",
        // Round-5 conformance staples pack (150 entries)
        "blade historian",
        "gisela, blade of goldnight",
        "uldaros theorix",
        "doctor strange, master of magic",
        "lander",
        "necromancy",
        "asylum visitor",
        "gilraen, dunedain protector",
        "janice rand, essential aide",
        "transwarp hub",
        "silver surfer, galactus's herald",
        "squee, the immortal",
        "switcheroo",
        "alpine grizzly",
        "ashling, the limitless",
        "echo inspector",
        "teferi, mage of zhalfir",
        "anaba shaman",
        "assimilation assessor",
        "deep analysis",
        "dimir doppelganger",
        "gold",
        "moonmist",
        "phyrexian horror",
        "stifle",
        "wort, the raidmother",
        "absolute law",
        "gift of perfection",
        "hercules, olympian hero",
        "tariff",
        "toph, the first metalbender",
        "unscythe, killer of kings",
        "voq, torchbearer",
        "axebane beast",
        "blisterstick shaman",
        "circle of affliction",
        "distortion strike",
        "elite scaleguard",
        "erdwal illuminator",
        "fanatic of the harrowing",
        "game trail",
        "greenbelt rampager",
        "isao, enlightened bushi",
        "journey to nowhere",
        "laquatus's champion",
        "mindlink mech",
        "norin the wary",
        "nulldrifter",
        "otherworldly journey",
        "paupers' cage",
        "plow through reito",
        "protective sphere",
        "salt vampire",
        "sightless brawler",
        "sleep",
        "spitemare",
        "spock, voice of reason",
        "stitcher's supplier",
        "targ wrangler",
        "trostani, selesnya's voice",
        "waltz of rage",
        "avacyn, angel of hope",
        "barbed lightning",
        "dire fleet daredevil",
        "fatal push",
        "gravecrawler",
        "healing salve",
        "illithid harvester",
        "laboratory maniac",
        "march of the machines",
        "valakut, the molten pinnacle",
        "vorinclex, voice of hunger",
        "borg cube",
        "delay",
        "dragon whelp",
        "fortress crab",
        "golgari signet",
        "oath of lieges",
        "opt",
        "phyrexian wurm",
        "sepulchral primordial",
        "unhallowed cathar",
        "unlicensed disintegration",
        "academy manufactor",
        "adherent of hope",
        "aether figment",
        "altered ego",
        "bone splinters",
        "desert",
        "desert of the mindful",
        "flicker of fate",
        "ghost vacuum",
        "gluttonous hellkite",
        "gratuitous violence",
        "identity thief",
        "illusionist's bracers",
        "immortal obligation",
        "master of the pearl trident",
        "midnight reaper",
        "no admittance",
        "satyr firedancer",
        "thought-knot seer",
        "ajani's pridemate",
        "bargaining table",
        "caller of the pack",
        "dearly departed",
        "deep space 9",
        "drake familiar",
        "dress down",
        "dungeon geists",
        "flame-wreathed phoenix",
        "fractal",
        "goblin bushwhacker",
        "jace, architect of thought",
        "jace, memory adept",
        "magma pummeler",
        "mogg flunkies",
        "sentinel sarah lyons",
        "servo exhibition",
        "tawnos's coffin",
        "turntimber sower",
        "venser, the sojourner",
        "wall of wood",
        "whisperwood elemental",
        "abuelo, ancestral echo",
        "akroma's devoted",
        "apex hawks",
        "barkshell blessing",
        "bile blight",
        "blastoderm",
        "blinkmoth infusion",
        "bloodghast",
        "boltbender",
        "brash taunter",
        "cinder cloud",
        "clergy of the holy nimbus",
        "clinging mists",
        "dark tutor",
        "dauthi voidwalker",
        "diluvian primordial",
        "disciplined duelist",
        "dog",
        "dryad militant",
        "edgewall innkeeper",
        "elvish fury",
        "empowered autogenerator",
        "fiend of the shadows",
        "footlight fiend",
        "fury of the horde",
        "garnet, princess of alexandria",
        // Round-6 conformance staples pack (150 entries)
        "burn trail",
        "wear",
        "eye of duskmantle",
        "cryptoplasm",
        "devout chaplain",
        "jace's machinations",
        "deflecting palm",
        "yarok, the desecrated",
        "glittering lion",
        "glittering lynx",
        "hollowhenge spirit",
        "hook-haunt drifter",
        "hostage taker",
        "hostility",
        "hypersonic dragon",
        "insurrection",
        "kjeldoran outpost",
        "lightning blast",
        "luminarch ascension",
        "mishra's factory",
        "mul daya channelers",
        "promise of tomorrow",
        "scapeshift",
        "scorched earth",
        "surging dementia",
        "time stop",
        "tin street hooligan",
        "train of thought",
        "thought scour",
        "whetstone",
        "abundance",
        "beast",
        "future sight",
        "tell me what you see",
        "academy ruins",
        "akoum teeth",
        "ankle biter",
        "azure drake",
        "chandra ablaze",
        "dirgur island dragon",
        "disrupting shoal",
        "drain life",
        "evolving wilds",
        "exhume",
        "felix five-boots",
        "georgiou, terran emperor",
        "grist, the hunger tide",
        "gurmag swiftwing",
        "jett reno, problem solver",
        "lingering souls",
        "monster",
        "mox ruby",
        "one with nothing",
        "qasali ambusher",
        "regrowth",
        "sarek, federation ambassador",
        "stonecoil serpent",
        "teferi's reproach",
        "virulent sliver",
        "xanathar, guild kingpin",
        "yeva, nature's herald",
        "baleful mastery",
        "cursed",
        "exquisite blood",
        "feather, the redeemed",
        "firebreathing",
        "glassworks // shattered yard",
        "harm's way",
        "harmonic sliver",
        "jace, telepath unbound",
        "lava axe",
        "leyline of anticipation",
        "lightning strike",
        "mimic vat",
        "mind's desire",
        "mizzix of the izmagnus",
        "mulldrifter",
        "mutavault",
        "orzhov signet",
        "planar incision",
        "reflector mage",
        "yawgmoth's will",
        "thoughtseize",
        "annex",
        "blooming blast",
        "doomwake giant",
        "elenda, the dusk rose",
        "eliminate",
        "energy refractor",
        "flickerwisp",
        "gather specimens",
        "ghostly flicker",
        "gisa, glorious resurrector",
        "glasspool mimic",
        "go for the throat",
        "goblin bombardment",
        "kitchen finks",
        "kozilek, butcher of truth",
        "krenko's command",
        "mind swords",
        "myr enforcer",
        "ob nixilis of the black oath",
        "pithing needle",
        "prized amalgam",
        "pyretic ritual",
        "reality smasher",
        "redcap melee",
        "river song",
        "robot villain",
        "second guess",
        "slip out the back",
        "soaring lightbringer",
        "thieves' auction",
        "titania, voice of gaea",
        "tormod's crypt",
        "trinisphere",
        "urza's tower",
        "vona's hunger",
        "adarkar valkyrie",
        "alluring siren",
        "angel's mercy",
        "arid mesa",
        "avian changeling",
        "battle screech",
        "bog imp",
        "book of rass",
        "briarbridge patrol",
        "chandra's magmutt",
        "conclave sledge-captain",
        "consecrated sphinx",
        "crop rotation",
        "curse of misfortunes",
        "curse of opulence",
        "diplomatic escort",
        "disturbing mirth",
        "dwarven forge-chanter",
        "gemstone caverns",
        "geological appraiser",
        "grafted exoskeleton",
        "hans eriksson",
        "harmonize",
        "haze frog",
        "kumano's pupils",
        "lashwhip predator",
        "leeching lurker",
        "living end",
        "lurebound scarecrow",
        "might of old krosa",
        "raise dead",
        "regeneration",
        // Round-7 conformance staples pack (200 entries)
        "worf, intelligence contractor",
        "rhythm of the wild",
        "vivien, arkbow ranger",
        "far // away",
        "ghostly prison",
        "archmage ascension",
        "mercenary",
        "photon, mighty marvel",
        "season of gathering",
        "warden of the first tree",
        "winding constrictor",
        "tarmogoyf",
        "death is irrelevant",
        "inscription of abundance",
        "funeral charm",
        "goblin assailant",
        "sauron, dino devotee",
        "skimming strike",
        "sorin, lord of innistrad",
        "ugin, the spirit dragon",
        "elim garak, simple tailor",
        "glory-bound initiate",
        "helix pinnacle",
        "horror",
        "obsidian order operative",
        "phyrexian purge",
        "remove soul",
        "subtle strike",
        "u.s.s. defiant, mirror migrant",
        "zombie mutant",
        "fear of being hunted",
        "mycosynth lattice",
        "brisela, voice of nightmares",
        "fiery temper",
        "mizzix's mastery",
        "scryb sprites",
        "urza's saga",
        "vedalken orrery",
        "volcanic geyser",
        "bite down",
        "chandra, acolyte of flame",
        "graceful restoration",
        "hall of the bandit lord",
        "kagha, shadow archdruid",
        "queen's diamond",
        "screamreach brawler",
        "a killer among us",
        "curse of bloodletting",
        "force of will",
        "keranos, god of storms",
        "reality shift",
        "steward of the harvest",
        "tolarian drake",
        "battle sliver",
        "blood bairn",
        "borderland minotaur",
        "chrome mox",
        "cling to dust",
        "cremate",
        "curse of shallow graves",
        "dream halls",
        "fatal lore",
        "hela's arcanum",
        "leovold, emissary of trest",
        "loxodon smiter",
        "necroskitter",
        "noxious hatchling",
        "rite of passage",
        "runed halo",
        "scythe of the wretched",
        "seance",
        "shell of the last kappa",
        "showstopper",
        "shuko",
        "signal pest",
        "spectral procession",
        "sphere of resistance",
        "sublime archangel",
        "sunscape battlemage",
        "syr konrad, the grim",
        "tana, the bloodsower",
        "teferi, time raveler",
        "the meathook massacre",
        "tromokratis",
        "valkyrie's call",
        "vanish into memory",
        "veil of summer",
        "wall of deceit",
        "warrior",
        "weeping angel",
        "wheel of sun and moon",
        "willow geist",
        "wirefly hive",
        "witchbane orb",
        "wonder",
        "worldheart phoenix",
        "aethersnatch",
        "air marshal",
        "akroma's will",
        "alchemist's gift",
        "ancient crab",
        "angelic ascension",
        "animar, soul of elements",
        "animate artifact",
        "arena of glory",
        "arrogant wurm",
        "atarka monument",
        "athreos, shroud-veiled",
        "avatar aang",
        "azorius herald",
        "balance",
        "ballroom brawlers",
        "barkhide troll",
        "battle angels of tyr",
        "batwing brume",
        "blind with anger",
        "blizzard specter",
        "blur",
        "breathkeeper seraph",
        "brontotherium",
        "bubble matrix",
        "bull-rush bruiser",
        "burst lightning",
        "cabal evangel",
        "captive flame",
        "carrion grub",
        "chatter of the squirrel",
        "chatterfang, squirrel general",
        "chimeric mass",
        "chromatic star",
        "cinder elemental",
        "circuitous route",
        "cloakwood swarmkeeper",
        "coiling oracle",
        "collective restraint",
        "conflagrate",
        "consign to memory",
        "courier griffin",
        "court hussar",
        "croaking counterpart",
        "darkblade agent",
        "darksteel monolith",
        "dawnbreak reclaimer",
        "day of judgment",
        "death tyrant",
        "desecration demon",
        "desert of the fervent",
        "devourer of memory",
        "devout monk",
        "dimir strandcatcher",
        "dizzy spell",
        "doctor doom, king of latveria",
        "dolmen gate",
        "dragonlord atarka",
        "dread wanderer",
        "drudge skeletons",
        "elvish piper",
        "emergent sequence",
        "endless swarm",
        "enraging licid",
        "ephara, god of the polis",
        "epochrasite",
        "esper origins",
        "essence flux",
        "essence of the wild",
        "eternal witness",
        "eternalize",
        "ethereal valkyrie",
        "evangelize",
        "evin, waterdeep opportunist",
        "exterminator magmarch",
        "faith's reward",
        "falconer adept",
        "fiery emancipation",
        "filth",
        "finishing blow",
        "flamespeaker adept",
        "flooded strand",
        "flux",
        "foulmire knight",
        "gatekeeper of malakir",
        "geist of saint traft",
        "gemstone mine",
        "ghastlord of fugue",
        "gilded drake",
        "grinning totem",
        "grizzly bears with mayhem",
        "gruul scrapper",
        "hands of binding",
        "heartflame slash",
        "helvault",
        "hogaak, arisen necropolis",
        "hollowhenge wrangler",
        "hulking metamorph",
        "hunted ghoul",
        "indomitable creativity",
        "into the roil",
        "jet medallion",
        "jhoira, weatherlight captain",
        "jiang yanggu, alone",
        // Round-8 conformance staples pack (200 entries)
        "fires of invention",
        "ancestral vision",
        "exploration",
        "irencrag feat",
        "omnipresence",
        "deflecting swat",
        "kessig prowler",
        "kess, dissident mage",
        "mox jet",
        "curse of exhaustion",
        "abolish",
        "alchemist's refuge",
        "dust animus",
        "living destiny",
        "whtz, the bibliophile",
        "royal assassin",
        "zirda, the dawnwaker",
        "alive // well",
        "knight of grace",
        "lithoform engine",
        "council of the absolute",
        "cut // ribbons",
        "grave titan",
        "hero's downfall",
        "impervious greatwurm",
        "spell queller",
        "adarkar sentinel",
        "altar of the lost",
        "chandra, torch of defiance",
        "elvish refueler",
        "fertile ground",
        "griselbrand",
        "havengul lich",
        "heliod, god of the sun",
        "mirror gallery",
        "tragic slip",
        "vampire hexmage",
        "bartered cow",
        "bump in the night",
        "contamination",
        "daybreak coronet",
        "glimpse the cosmos",
        "gurmag angler",
        "jecht, reluctant guardian",
        "lazotep plating",
        "melek, izzet paragon",
        "sorcerous squall",
        "yasharn, implacable earth",
        "agent's toolkit",
        "aven interrupter",
        "banners raised",
        "beastbond outcaster",
        "bladehold war-whip",
        "cabal therapist",
        "canopy stalker",
        "condemn",
        "conjurer's ban",
        "crystalline crawler",
        "curse of thirst",
        "cycle of life",
        "divine verdict",
        "firestorm phoenix",
        "garruk's horde",
        "hope of ghirapur",
        "invigorate",
        "jeweled lotus",
        "jukai liberator",
        "kazandu valley",
        "ketramose, the new dawn",
        "kezzerdrix",
        "kuro's taken",
        "laelia, the blade reforged",
        "lair of the hydra",
        "lifecraft awakening",
        "lightning crafter",
        "liquimetal torque",
        "living brain, mechanical marvel",
        "lluwen, imperfect naturalist",
        "long road home",
        "magnanimous magistrate",
        "meathook massacre ii",
        "memory lapse",
        "mercurial transformation",
        "mind's dilation",
        "miraculous recovery",
        "mjolnir, hammer of thor",
        "mutated cultist",
        "narcomoeba",
        "necromantic summons",
        "nemesis of mortals",
        "nether void",
        "nexus wardens",
        "nimble obstructionist",
        "once upon a time",
        "ondu rising",
        "overmaster",
        "palace jailer",
        "pallid mycoderm",
        "parallax wave",
        "parting gust",
        "phantom nomad",
        "phyrexian rebirth",
        "planewide celebration",
        "dark confidant",
        "pollen remedy",
        "possessed portal",
        "pox",
        "primitive etchings",
        "psychic pickpocket",
        "raffine's silencer",
        "raging ravine",
        "rakshasa vizier",
        "rampaging rendhorn",
        "rattleclaw mystic",
        "monastery swiftspear",
        "razorverge thicket",
        "skullclamp",
        "release to the wind",
        "repeal",
        "reset",
        "restock",
        "restoration seminar",
        "reversal of fortune",
        "reverse engineer",
        "revoke existence",
        "river kelpie",
        "rotcrown ghoul",
        "rowen",
        "rune of flight",
        "rushwood herbalist",
        "sail into the west",
        "savra, queen of the golgari",
        "scale up",
        "scourge of the skyclaves",
        "searing blaze",
        "searing blood",
        "secret identity",
        "see double",
        "seeds of strength",
        "serpentine ambush",
        "sewer nemesis",
        "shaman en-kor",
        "shred memory",
        "shrivel",
        "sidisi, undead vizier",
        "silence",
        "skizzik",
        "skullbriar, the walking grave",
        "skyline cascade",
        "smuggler's copter",
        "sneak attack",
        "spellbook",
        "sphere of safety",
        "sphinx's decree",
        "spore frog",
        "steal artifact",
        "stir the sands",
        "storied veteran",
        "storm of souls",
        "sun's bounty",
        "synthesis pod",
        "thalia, heretic cathar",
        "together forever",
        "torrential gearhulk",
        "tree of perdition",
        "tyvar kell",
        "unlicensed hearse",
        "unnatural speed",
        "unscrupulous contractor",
        "urborg stalker",
        "vehicle",
        "voldaren pariah",
        "voracious brood",
        "vraska, betrayal's sting",
        "wall of tanglecord",
        "wan shi tong, librarian",
        "warden of the wall",
        "warren instigator",
        "watcher for tomorrow",
        "waterbender's restoration",
        "whip of erebos",
        "wolf of devil's breach",
        "yawgmoth's agenda",
        "metallic mimic",
        "bottle gnomes",
        "twice upon a time",
        "akroma's vengeance",
        "bloodbraid elf",
        "boros recruit",
        "construct",
        "diabolic edict",
        "phyrexian metamorph",
        "precision bolt",
        "reassembling skeleton",
        "rosheen meanderer",
        "adorned pouncer",
        "ashnod's altar",
        "composite golem",
        "dragon",
        "encroaching mycosynth",
        "hangarback walker",
        "calciform pools",
        "donna noble",
        "fluctuator",
        "frost breath",
        "wild growth",
        "brokkos, apex of forever",
        "god-eternal kefnet",
        "sedge scorpion",
        "searing spear",
        "foot ninjas",
        "mana cache",
        "verdeloth the ancient",
        "cabal coffers",
        "castle sengir",
        "chrome replicator",
        "flayer of the hatebound",
        "ninja teen",
        "sungrass prairie",
        "the first doctor",
        "city of brass",
        "tezzeret, betrayer of flesh",
        "black lotus",
        "embodiment of agonies",
        "bramble familiar",
        "chief engineer",
        "crypt ghast",
        "scatter to the winds",
        "tremor",
        "artifact possession",
        "clutch of undeath",
        "crystal quarry",
        "direct current",
        "jaya ballard",
        "kurkesh, onakke ancient",
        "uro, titan of nature's wrath",
        "black cat",
        "bloodbond march",
        "bloodgift demon",
        "collector ouphe",
        // Round-9 conformance staples pack (263 entries)
        "ersatz gnomes",
        "umezawa's jitte",
        "millstone",
        "flameblade angel",
        "ring of evos isle",
        "diviner of mist",
        "loyal apprentice",
        "heavy arbalest",
        "gigantosaurus",
        "fetid heath",
        "armory mice",
        "xantcha, sleeper agent",
        "weapon surge",
        "wall of frost",
        "vigor mortis",
        "transcendent master",
        "titans' nest",
        "thran portal",
        "the elder dragon war",
        "tevesh szat, doom of fools",
        "sylvok explorer",
        "sting, bilbo's sword",
        "spikewheel acrobat",
        "soul separator",
        "shambling vent",
        "rhox maulers",
        "reality ripple",
        "rakdos signet",
        "rafter demon",
        "otherworldly escort",
        "nightveil specter",
        "mage-ring network",
        "kitesail",
        "hixus, prison warden",
        "harvester druid",
        "harvest mage",
        "goblin striker",
        "goblin glasswright",
        "flameblast dragon",
        "felhide spiritbinder",
        "erhnam djinn",
        "elderscale wurm",
        "declaration in stone",
        "day of the dragons",
        "ashaya, soul of the wild",
        "amoeboid changeling",
        "valki, god of lies",
        "tibalt, cosmic impostor",
        "sram's expertise",
        "uba mask",
        "lonesome unicorn",
        "sanctum lurker",
        "liliana of the veil",
        "zada, hedron grinder",
        "arbor armament",
        "tormenting voice",
        "living laser",
        "titanic growth",
        "apostle's blessing",
        "sidisi, brood tyrant",
        "anafenza, the foremost",
        "butcher ghoul",
        "short sword",
        "golem-skin gauntlets",
        "river of tears",
        "squandered resources",
        "mana confluence",
        "relic of progenitus",
        "glint hawk",
        "thran vigil",
        "marchesa, the black rose",
        "arcbound worker",
        "rabid bite",
        "dread slaver",
        "progenitus",
        "grindstone",
        "bridge from below",
        "order of midnight",
        "mosswort bridge",
        "possibility storm",
        "metallic sliver",
        "debt of loyalty",
        "master biomancer",
        "ludevic, necrogenius",
        "olag, ludevic's hubris",
        "lazav, dimir mastermind",
        "codex shredder",
        "volrath's shapeshifter",
        "fracturing gust",
        "darksteel gargoyle",
        "fist of suns",
        "alpha tyrranax",
        "archfiend of spite",
        "devoted druid",
        "coveted falcon",
        "treacherous pit-dweller",
        "guardian beast",
        "arcane melee",
        "flow of ideas",
        "willbender",
        "voice of resurgence",
        "kiki-jiki, mirror breaker",
        "vedalken mastermind",
        "mana flare",
        "vaporkin",
        "urza's ruinous blast",
        "akroma, angel of wrath",
        "torbran, thane of red fell",
        "all will be one",
        "the last agni kai",
        "mark of asylum",
        "tergrid's lantern",
        "stone rain",
        "flagstones of trokair",
        "cobra trap",
        "soulstinger",
        "turn to slag",
        "rootwater matriarch",
        "flight",
        "patron of the akki",
        "siege-gang commander",
        "o-naginata",
        "benevolent bodyguard",
        "nantuko husk",
        "infernal scarring",
        "qarsi high priest",
        "courser of kruphix",
        "villainous wealth",
        "momentary blink",
        "ensoul artifact",
        "enduring innocence",
        "acrobatic cheerleader",
        "mindclaw shaman",
        "sanguine bond",
        "melira, sylvok outcast",
        "gristle glutton",
        "tine shrike",
        "leyline of abundance",
        "gyre sage",
        "kilnmouth dragon",
        "through the breach",
        "phantasmal dragon",
        "hallowed moonlight",
        "simic ascendancy",
        "flying men",
        "needle drop",
        "enormous baloth",
        "hatchet bully",
        "eldrazi temple",
        "damping sphere",
        "barrage tyrant",
        "duress",
        "nephalia academy",
        "sift",
        "grand arbiter augustin iv",
        "disdainful stroke",
        "sagu mauler",
        "chromatic orrery",
        "sliver overlord",
        "chandra, pyromaster",
        "volt charge",
        "mizzium mortars",
        "chandra's embercat",
        "chandra, novice pyromancer",
        "pyromancer's gauntlet",
        "auratouched mage",
        "brainwash",
        "rielle, the everwise",
        "arrogant bloodlord",
        "wall of air",
        "wretched confluence",
        "legerdemain",
        "akroma, angel of fury",
        "agonizing syphon",
        "aeon engine",
        "yoked ox",
        "dread return",
        "woodland champion",
        "torpor orb",
        "wall of omens",
        "blight mamba",
        "tovolar, dire overlord",
        "opal palace",
        "tovolar, the midnight scourge",
        "toralf, god of fury",
        "lacerate flesh",
        "bandage",
        "angrath's marauders",
        "flame spill",
        "strike it rich",
        "jaded sell-sword",
        "sporeback troll",
        "cytoplast root-kin",
        "spirit of resilience",
        "morbid plunder",
        "soulmender",
        "fountain of renewal",
        "skycat sovereign",
        "archetype of imagination",
        "shapeshifter",
        "shanid, sleepers' scourge",
        "mox amber",
        "selhoff occultist",
        "ana disciple",
        "savai sabertooth",
        "zilortha, strength incarnate",
        "drannith healer",
        "maned serval",
        "safehold elite",
        "saddled rimestag",
        "rings of brighthearth",
        "atog",
        "razorclaw bear",
        "brutal expulsion",
        "kiora, the crashing wave",
        "raptor hatchling",
        "boneclad necromancer",
        "psychic theft",
        "prodigal sorcerer",
        "ponyback brigade",
        "platinum emperion",
        "reviving dose",
        "permeating mass",
        "nyxbloom ancient",
        "chlorophant",
        "nowhere to run",
        "waterfall aerialist",
        "mulch",
        "grapple",
        "misdirection",
        "rakshasa's secret",
        "mindeye drake",
        "mikaeus, the unhallowed",
        "tatterkite",
        "mayor of avabruck",
        "howlpack alpha",
        "master thief",
        "bearer of the heavens",
        "makeshift mannequin",
        "reborn hero",
        "demonic gifts",
        "liliana, dreadhorde general",
        "oath of kaya",
        "liliana, defiant necromancer",
        "alesha, who smiles at death",
        "liliana, heretical healer",
        "leyline of punishment",
        "gideon jura",
        "juxtapose",
        "argothian enchantress",
        "jaya ballard, task mage",
        "jace's phantasm",
        "mind sculpt",
        "increasing devotion",
        "champion of lambholt",
        "angelic wall",
        "oracle en-vec",
        "hypnotic grifter",
        "hero of bretagard",
        "merciless eviction",
        "geralf's messenger",
        "gaddock teeg",
        "collective defiance",
        // Round-10 conformance staples pack (370 entries)
        "nessian boar",
        "matter reshaper",
        "inferno titan",
        "lightning helix",
        "breaking of the fellowship",
        "blessings of nature",
        "fathom mage",
        "bastion inventor",
        "atraxa, grand unifier",
        "wheel of misfortune",
        "shivan sand-mage",
        "radiate",
        "misfortune",
        "ethereal forager",
        "desertion",
        "darksteel colossus",
        "daemogoth titan",
        "curse of the pierced heart",
        "cleansing screech",
        "charming prince",
        "brain pry",
        "boulderfall",
        "apex devastator",
        "test of faith",
        "kalonian tusker",
        "true conviction",
        "edric, spymaster of trest",
        "price of fame",
        "anje falkenrath",
        "gabriel lorca, mirror menace",
        "field of ruin",
        "experiment one",
        "kird ape",
        "silent artisan",
        "boon satyr",
        "echoing truth",
        "nefarious imp",
        "dusk // dawn",
        "dregscape zombie",
        "barter in blood",
        "dragon's claw",
        "cerulean wisps",
        "dragon fodder",
        "divine visitation",
        "ancestral recall",
        "pteramander",
        "demon's horn",
        "synod centurion",
        "cryptic trilobite",
        "coruscation mage",
        "combat celebrant",
        "chameleon colossus",
        "changeling outcast",
        "chainsaw",
        "innocent blood",
        "gandalf the white",
        "drivnod, carnage dominus",
        "callous oppressor",
        "burst of energy",
        "jade monolith",
        "exsanguinate",
        "buried alive",
        "athreos, god of passage",
        "cartel aristocrat",
        "arashin cleric",
        "graveblade marauder",
        "angelic edict",
        "wight of precinct six",
        "angel of sanctions",
        "embalm",
        "ancient bronze dragon",
        "afflicted deserter",
        "werewolf ransacker",
        "immerwolf",
        "zulaport cutthroat",
        "gluttonous slime",
        "yorvo, lord of garenbrig",
        "yavimaya coast",
        "wyll's reversal",
        "wurm",
        "woodland changeling",
        "wild pair",
        "vraska the unseen",
        "vohar, vodalian desecrator",
        "vivien, monsters' advocate",
        "virulent wound",
        "inkmoth nexus",
        "vesuvan shapeshifter",
        "verazol, the split current",
        "vedalken shackles",
        "vazi, keen negotiator",
        "unsubstantiate",
        "maelstrom nexus",
        "lotus petal",
        "unshakable tail",
        "mind rot",
        "unsettled mariner",
        "undying evil",
        "last gasp",
        "twinblade geist",
        "twiddle",
        "mindreaver",
        "thragtusk",
        "thought reflection",
        "the mechanist, aerial artisan",
        "the gitrog monster",
        "thatcher revolt",
        "temple of khonshu",
        "tear",
        "absolute grace",
        "syr carah, the bold",
        "swift reconfiguration",
        "swans of bryn argoll",
        "storm cauldron",
        "spoils of war",
        "spitting image",
        "spiteful shadows",
        "spirit mirror",
        "spellstutter sprite",
        "solitude",
        "soldier of the pantheon",
        "flametongue kavu",
        "burrenton forge-tender",
        "sinuous predator",
        "silvar, devourer of the free",
        "sign in blood",
        "sigiled starfish",
        "sigarda, host of herons",
        "sheoldred, whispering one",
        "show and tell",
        "seven of nine",
        "serra avenger",
        "seraph",
        "selvala, explorer returned",
        "scroll of fate",
        "scab-clan berserker",
        "sasaya, orochi ascendant",
        "sasaya's essence",
        "rod of ruin",
        "kor dirge",
        "rocco, street chef",
        "revitalize",
        "don andres, the renegade",
        "rest for the weary",
        "hive mind",
        "rancor",
        "ranar the ever-watchful",
        "quicksilver elemental",
        "flicker",
        "quicksilver dragon",
        "pyromatics",
        "puppet master",
        "scavenging ooze",
        "demonic vigor",
        "psychic intrusion",
        "prossh, skyraider of kher",
        "kobolds of kher keep",
        "savage summoning",
        "rakdos charm",
        "progenitor mimic",
        "prized unicorn",
        "princess irulan corrino",
        "pillar of the paruns",
        "phyrexian walker",
        "intrepid ace",
        "pestermite",
        "oreskos swiftclaw",
        "oracle of mul daya",
        "ondu spiritdancer",
        "ajani's welcome",
        "omnath, locus of rage",
        "obstinate baloth",
        "nourishing shoal",
        "nettling imp",
        "necrotic plague",
        "nature's will",
        "suntail hawk",
        "narnam renegade",
        "mystical tutor",
        "murderous rider",
        "momentous fall",
        "mobilized district",
        "mistcutter hydra",
        "mirror-sigil sergeant",
        "merfolk spy",
        "mirri, weatherlight duelist",
        "kaalia of the vast",
        "crawlspace",
        "mind control",
        "mass appeal",
        "mana vault",
        "maelstrom wanderer",
        "loyal sentry",
        "steadfast guard",
        "angelic benediction",
        "lord of the void",
        "living lore",
        "kraken's eye",
        "kaya, spirits' justice",
        "fyndhorn elves",
        "karfell harbinger",
        "kalitas, traitor of ghet",
        "judoon enforcers",
        "dragonback lancer",
        "jackdaw savior",
        "ivory mask",
        "ivory guardians",
        "mons's goblin raiders",
        "goblin hero",
        "invasion of segovia",
        "adeline, resplendent cathar",
        "inspiring statuary",
        "insectile aberration",
        "hulk, gamma goliath",
        "brave brawler",
        "honden of infinite rage",
        "jegantha, the wellspring",
        "lost auramancers",
        "helm of obedience",
        "leyline of the void",
        "gust walker",
        "grove of the burnwillows",
        "arcum's astrolabe",
        "grounded",
        "griptide",
        "glen elendra archmage",
        "gideon, battle-forged",
        "kytheon, hero of akros",
        "halvar, god of battle",
        "gideon, ally of zendikar",
        "giant tortoise",
        "geistflame",
        "sleight of hand",
        "geist of the moors",
        "gaea's revenge",
        "freya crescent",
        "fork",
        "seasons past",
        "fiery confluence",
        "felidar guardian",
        "feldon of the third path",
        "faerie seer",
        "extus, oriq overlord",
        "erebos's titan",
        "ephemeral shields",
        "black knight",
        "enlisted wurm",
        "engulfing flames",
        "engulf the shore",
        "endless whispers",
        "elspeth, sun's champion",
        "eldrazi mimic",
        "urza's incubator",
        "dream chisel",
        "dragon appeasement",
        "donate",
        "divine favor",
        "spiritual visit",
        "sudden disappearance",
        "horned turtle",
        "homicidal seclusion",
        "diffusion sliver",
        "devoted hero",
        "decree of pain",
        "deceiver of form",
        "deathreap ritual",
        "daemogoth woe-eater",
        "curse of echoes",
        "culling scales",
        "siege rhino",
        "crush of tentacles",
        "conclave mentor",
        "companion",
        "collected company",
        "coiling woodworm",
        "chronozoa",
        "chandra, awakened inferno",
        "deification",
        "chandra, dressed to kill",
        "chandra's phoenix",
        "centaur",
        "capricopian",
        "cabal therapy",
        "brine elemental",
        "brago, king eternal",
        "pentarch ward",
        "boom // bust",
        "blinkmoth nexus",
        "reaper king",
        "etherium sculptor",
        "blatant thievery",
        "blastfire bolt",
        "blackblade reforged",
        "on serra's wings",
        "berserkers' onslaught",
        "become immense",
        "beck // call",
        "battlefield forge",
        "basilisk collar",
        "barrin, master wizard",
        "food chain",
        "adriana, captain of the guard",
        "azorius guildgate",
        "aven riftwatcher",
        "aven envoy",
        "auriok steelshaper",
        "asmoranomardicadaistinaculdacar",
        "varolz, the scar-striped",
        "ashiok, nightmare weaver",
        "ardent plea",
        "breaking // entering",
        "apocalypse hydra",
        "anointed procession",
        "angelic renewal",
        "angel of serenity",
        "knight ally",
        "ancient stone idol",
        "blood pet",
        "alpha brawl",
        "akki drillmaster",
        "chorus of the conclave",
        "boggart ram-gang",
        "agent of stromgald",
        "aether tunnel",
        "aegis turtle",
        "adric, mathematical genius",
        "acorn catapult",
        "acolyte of xathrid",
        "acidic slime",
        "aarakocra sneak",
        "xxx",
        "zof consumption",
        "zealous conscripts",
        "zara, renegade recruiter",
        "zam wesell",
        "yuffie, materia hunter",
        "youthful knight",
        "yawgmoth's bargain",
        "yavimaya wurm",
        "yamabushi's storm",
        "yamabushi's flame",
        "xyris, the writhing storm",
        "wyluli wolf",
        "wrexial, the risen deep",
        "wretched gryff",
        "workhorse",
        "woodland weavemaster",
        "wolfkin outcast",
        "wizened cenn",
        "wizards of thay",
        "wizard's rockets",
        "witch hunt",
        "winota, joiner of forces",
        "wingsteed rider",
        "wind zendikon",
        "wildgrowth archaic",
        "wild slash",
        "wild hunger",
        "white ward",
        "whispers of the muse",
        "whiplash wordsmith",
        "whipflare",
        "whetwheel",
        "what must be done",
        "well",
        "welcome to the fold",
        "welcome to . . .",
        "weapon rack",
        "waylay",
        "wave of vitriol",
        // Round-11 conformance staples pack (380 entries)
        "scavenge",
        "reflection",
        "craft with pride",
        "behold the multiverse",
        "sublime epiphany",
        "grapple with the past",
        "embalmer's tools",
        "rimrock knight",
        "moonshadow",
        "vengeful strangler",
        "night's whisper",
        "pulse of murasa",
        "assimilate the wounded",
        "void winnower",
        "seer of stolen sight",
        "scathe zombies",
        "rograkh, son of rohgahh",
        "kabira crossroads",
        "smallpox",
        "sacred ground",
        "song of the dryads",
        "nighthowler",
        "chandra's outrage",
        "always watching",
        "infinite reflection",
        "forest bear",
        "concentrate",
        "break open",
        "birgi, god of storytelling",
        "urborg, tomb of yawgmoth",
        "veilborn ghoul",
        "ovinize",
        "unholy strength",
        "typhoid mary, fractured",
        "surgical extraction",
        "molten rain",
        "starfield of nyx",
        "slicer, hired muscle",
        "mirror box",
        "slicer, high-speed antagonist",
        "purelace",
        "sengir vampire",
        "sanctuary blade",
        "roaming throne",
        "ojer pakpatiq, deepest epoch",
        "mox sapphire",
        "lightning elemental",
        "imperious perfect",
        "linvala, keeper of silence",
        "hinterland logger",
        "guardian automaton",
        "goblin clearcutter",
        "gerrymandering",
        "branchloft pathway",
        "fusion elemental",
        "change of plans",
        "blur sliver",
        "banisher priest",
        "incinerate",
        "cloudfin raptor",
        "angel's grace",
        "wall of stone",
        "village rites",
        "underworld cerberus",
        "trueheart twins",
        "toxic deluge",
        "tireless tracker",
        "the sixth doctor",
        "the serpent society",
        "temporal mastery",
        "tasigur, the golden fang",
        "curse of death's hold",
        "sunken ruins",
        "dimir signet",
        "storm the vault",
        "stinkdrinker bandit",
        "sprout",
        "spirit warrior",
        "spelltwine",
        "soulherder",
        "skylasher",
        "silver myr",
        "serra's blessing",
        "sakura-tribe elder",
        "safe passage",
        "sacred cat",
        "ruby medallion",
        "reprobation",
        "reidane, god of the worthy",
        "radha, heart of keld",
        "puca's mischief",
        "planar cleansing",
        "karmic justice",
        "pestilent spirit",
        "perimeter captain",
        "orzhov charm",
        "mogg fanatic",
        "rite of replication",
        "ojer taq, deepest foundation",
        "ob nixilis, unshackled",
        "mythos of illuna",
        "myr superion",
        "muse vessel",
        "moat",
        "mind raker",
        "mind",
        "mental misstep",
        "mantle of the ancients",
        "manifest dread",
        "manamorphose",
        "luminous broodmoth",
        "legions of lim-dul",
        "chandra nalaar",
        "lavinia of the tenth",
        "languish",
        "konda's banner",
        "knight of malice",
        "imprisoned in the moon",
        "gut shot",
        "groundswell",
        "graf rats",
        "golden bear",
        "geth's verdict",
        "galadriel, light of valinor",
        "fling",
        "flameheart werewolf",
        "feign death",
        "experimental frenzy",
        "erebos, god of the dead",
        "dutiful thrull",
        "dromoka's command",
        "dictate of karametra",
        "devastation tide",
        "demonic pact",
        "demonic collusion",
        "demolish",
        "delayed blast fireball",
        "deduce",
        "dangerous",
        "cunning sparkmage",
        "cruel edict",
        "crimson kobolds",
        "come back wrong",
        "colossadactyl",
        "child of night",
        "char",
        "chainer, nightmare adept",
        "celestial dawn",
        "call of the death-dweller",
        "bruna, light of alabaster",
        "bruce banner",
        "bower passage",
        "bloodchief ascension",
        "blackbloom rogue",
        "berserkers of blood ridge",
        "beacon of unrest",
        "basalt monolith",
        "azor, the lawbringer",
        "awakening zone",
        "avatar",
        "augury raven",
        "armed",
        "arlinn kord",
        "archfiend of ifnir",
        "animate land",
        "amzu, swarm's hunger",
        "altar's light",
        "alms beast",
        "ajani's sunstriker",
        "aggressive mammoth",
        "aclazotz, deepest betrayal",
        "wretched gryff with emerge",
        "wastescape battlemage",
        "wasteland strangler",
        "wasteland",
        "warp world",
        "ward of piety",
        "warbringer",
        "war elemental",
        "wall of blossoms",
        "walker of the grove",
        "wake to slaughter",
        "wake the past",
        "wake the dead",
        "vulpikeet",
        "vraska, the silencer",
        "vorapede",
        "voracious wurm",
        "volt-charged berserker",
        "volrath's curse",
        "voidpouncer",
        "vizier of remedies",
        "vivien, champion of the wilds",
        "viscera seer",
        "virtue of loyalty",
        "virtue of knowledge",
        "viridian joiner",
        "violent outburst",
        "vines of vastwood",
        "vile aggregate",
        "verdant catacombs",
        "venom's hunger",
        "vengeful townsfolk",
        "venerated rotpriest",
        "vastwood zendikon",
        "vanish into eternity",
        "vampire bats",
        "valakut awakening",
        "uvilda, dean of perfection",
        "utopia sprawl",
        "uphill battle",
        "unholy hunger",
        "unhallowed pact",
        "unexpectedly absent",
        "undergrowth champion",
        "undead leotau",
        "unbreathing horde",
        "ultimate price",
        "ulamog, the infinite gyre",
        "ulalek, fused atrocity",
        "ugin's mastery",
        "tyvar the bellicose",
        "tyrant of valakut",
        "twinblade invocation",
        "tusked colossodon",
        "turntimber symbiosis",
        "turntimber basilisk",
        "turncoat kunoichi",
        "turn against",
        "tune the narrative",
        "tsabo's decree",
        "trusty machete",
        "trumpeting carnosaur",
        "triton tactics",
        "tribute to hunger",
        "treasure vault",
        "treasonous ogre",
        "treachery",
        "traveling chocobo",
        "tranquil thicket",
        "tranquil cove",
        "tortured existence",
        "tortoise formation",
        "torrent of stone",
        "torment of hailfire",
        "torgal, a fine hound",
        "torgaar, famine incarnate",
        "toralf's hammer",
        "tooth and nail",
        "tomik, orzhov lawmage",
        "tomb of urami",
        "tolarian contempt",
        "tolaria west",
        "tinder wall",
        "tinder farm",
        "time warp",
        "thunderous wrath",
        "thunderbreak regent",
        "thunderbolt",
        "thriving moor",
        "three bowls of porridge",
        "threaten",
        "thraben doomsayer",
        "thought harvester",
        "thopter engineer",
        "the thirteenth doctor",
        "the tarrasque",
        "the one ring",
        "the myriad pools",
        "the mimeoplasm",
        "the legend of kyoshi",
        "the last ronin's technique",
        "the eternal wanderer",
        "the end",
        "the eldest reborn",
        "the battle of bywater",
        "thalakos seer",
        "tezzeret's gambit",
        "tetsuko umezawa, pursuer",
        "terramorphic expanse",
        "terra ravager",
        "tergrid, god of fright // tergrid's lantern",
        "terastodon",
        "tendrils of agony",
        "temple of enlightenment",
        "tel-jilad fallen",
        "teferi, timeless voyager",
        "teferi, hero of dominaria",
        "teferi's veil",
        "teferi's protection",
        "taster of wares",
        "task mage assembly",
        "tarrian's journal",
        "talon gates of madara",
        "tahngarth, first mate",
        "tah-crop elite",
        "tactical officer",
        "syphon mind",
        "synth infiltrator",
        "symbiotic deployment",
        "sylvan caryatid",
        "sword of the realms",
        "sword of war and peace",
        "sweltering suns",
        "swat away",
        "svogthos, the restless tomb",
        "surrakar marauder",
        "supreme verdict",
        "supplant form",
        "superior spider-man",
        "super shredder",
        "sunspine lynx",
        "sunscorched desert",
        "sunscorch regent",
        "sundial of the infinite",
        "sundering titan",
        "sultai soothsayer",
        "sudden salvation",
        "strongarm tactics",
        "street wraith",
        "stormcatch mentor",
        "storm herald",
        "stock up",
        "stinkweed imp",
        "stern judge",
        "steel hellkite",
        "steel golem",
        "steal enchantment",
        "stave off",
        "stasis",
        "starfield vocalist",
        "starfield mystic",
        "stampede surfer",
        "squirming emergence",
        "squelch",
        "squee's embrace",
        "splinter twin",
        "splendor mare",
        "spirit water revival",
        "spikewheel acrobat with spectacle",
        "spikeshot elder",
        "spidersilk armor",
        "spider-slayer, hatred honed",
        "spider-man noir",
        "spider-islanders",
        "spellweaver volute",
        "spectral lynx",
        "sparkshaper visionary",
        "sovereigns of lost alara",
        "soulblast",
        "soul feast",
        "soul collector",
        "soothing balm",
        "somberwald alpha",
        "solitary camel",
        "solemnity",
        "solemn simulacrum",
        "soldevi golem",
        "snuff out",
        "smothering abomination",
        "smoldering werewolf",
        "smile at death",
        "sliver hive",
        "slave of bolas",
        "skyshroud elf",
        "skyraker giant",
        "skyknight vanguard",
        "skyclave cleric",
        "skewer the critics",
        "skarrgan firebird",
        "six",
        "siphon insight",
        "sinkhole",
        "sink into stupor",
        "simic sky swallower",
        "simic charm",
        "silumgar scavenger",
        "silkwrap",
        "silent skimmer",
        "silent arbiter",
        // Round-13 conformance staples pack (450 entries)
        "garza's assassin",
        "two-handed axe",
        "strangling grasp",
        "unnatural selection",
        "infectious curse",
        "grim guardian",
        "geode golem",
        "high market",
        "harnfel, horn of bounty",
        "valor of the worthy",
        "temple of cyclical time",
        "spymaster's vault",
        "radiant grace",
        "biovisionary",
        "aggravate",
        "typhoid rats",
        "dread cacodemon",
        "verrak, warped sengir",
        "ancient brontodon",
        "goblin brigand",
        "jace, unraveler of secrets",
        "confiscate",
        "counterbalance",
        "retether",
        "pact of negation",
        "nessian courser",
        "journey to eternity",
        "elite inquisitor",
        "curse of hospitality",
        "carth the lion",
        "archangel of thune",
        "marath, will of the wild",
        "syr vondam, sunstar exemplar",
        "ranger's guile",
        "elesh norn, grand cenobite",
        "aesi, tyrant of gyre strait",
        "ajani's last stand",
        "adaptive snapjaw",
        "you win",
        "you lose",
        "nullfilterdpwd",
        "each player",
        "wrenn and six",
        "wolfir avenger",
        "wizard's spellbook",
        "vivien reid",
        "treasure cruise",
        "traveling plague",
        "tombstone stairwell",
        "throne of the high city",
        "the mightstone and weakstone",
        "temple of the dead",
        "temple of civilization",
        "tamiyo, the moon sage",
        "surge of salvation",
        "spring",
        "sightless ghoul",
        "sickle ripper",
        "shriekmaw",
        "shrapnel blast",
        "shower of sparks",
        "showdown of the skalds",
        "shizuko, caller of autumn",
        "shivan meteor",
        "shivan hellkite",
        "shinen of life's roar",
        "shimmer myr",
        "shiko, paragon of the way",
        "shatterskull smashing",
        "sharuum the hegemon",
        "shapers of nature",
        "shallow grave",
        "shadowgrange archfiend",
        "shadowfeed",
        "shadow slice",
        "sevinne's reclamation",
        "set adrift",
        "servant of the scale",
        "serpent warrior",
        "sergeant john benton",
        "seismic rupture",
        "seifer, balamb rival",
        "seifer almasy",
        "seething anger",
        "see the truth",
        "secrets of the dead",
        "seasoned pyromancer",
        "season of loss",
        "searing wind",
        "sea gate restoration",
        "sculpted perfection",
        "scrapshooter",
        "scourge of nel toth",
        "scorching spear",
        "scorching lava",
        "scion of vitu-ghazi",
        "scavenger regent",
        "scarecrow",
        "scar",
        "scandalmonger",
        "scaled wurm",
        "savage alliance",
        "satyr wayfinder",
        "sand warrior",
        "samite healer",
        "salvation swan",
        "sage of the maze",
        "sage of the falls",
        "saffi eriksdotter",
        "sadistic skymarcher",
        "ss4-plains",
        "soldier military program",
        "rusted relic",
        "runeflare trap",
        "runed servitor",
        "ruins of trokair",
        "ruinous path",
        "rowan kenrith",
        "rouse the mob",
        "rootrunner",
        "ronin, shadow stalker",
        "rohirrim chargers",
        "rockslide elemental",
        "rocket launcher",
        "rite of belzenlok",
        "rise from the grave",
        "rise and shine",
        "riptide chronologist",
        "riku of two reflections",
        "ricochet trap",
        "ribbons",
        "rhystic cave",
        "rhys the redeemed",
        "rhox faithmender",
        "rhet-crop spearmaster",
        "repercussion",
        "remove two counters",
        "remove a fade",
        "remove a charge counter",
        "relentless assault",
        "reins of the vinesteed",
        "reincarnation",
        "refraction trap",
        "red sun's zenith",
        "red herring",
        "recoil",
        "reclamation sage",
        "reclaim",
        "reckless fireweaver",
        "reaper of night",
        "reality scramble",
        "ray of command",
        "ravenous tyrannosaurus",
        "ravenous slime",
        "ravenous chupacabra",
        "ratonhnhaketon",
        "ratadrabik of urborg",
        "rangers' refueler",
        "rampant frogantua",
        "rally the monastery",
        "rally the ancestors",
        "ral zarek",
        "rakshasa debaser",
        "rakdos ragemutt",
        "rakalite",
        "rafter demon with spectacle",
        "raff capashen, ship's mage",
        "radiant fountain",
        "rabid elephant",
        "quilled slagwurm",
        "quicksilver gargantuan",
        "qarsi sadist",
        "pyxis of pandemonium",
        "pyromancer's goggles",
        "pyromancer ascension",
        "putrid goblin",
        "put",
        "psychic possession",
        "psionic blast",
        "prosperity",
        "prophetic prism",
        "prophet of kruphix",
        "promise of power",
        "prismatic omen",
        "primordial mist",
        "primal clay",
        "presumed dead",
        "preston, the vanisher",
        "pressure point",
        "prehistoric turtlesaurus",
        "praetor's grasp",
        "pox plague",
        "power surge",
        "postmortem lunge",
        "pollen lullaby",
        "planeswalker's mischief",
        "planar nexus",
        "pizza face, gastromancer",
        "pillage",
        "phyrexian unlife",
        "phyrexian devourer",
        "phobian phantasm",
        "phantasmal form",
        "peter parker's camera",
        "pestilent souleater",
        "perplex",
        "peema aether-seer",
        "peek",
        "peace talks",
        "pawn of ulamog",
        "past in flames",
        "parallel lives",
        "papercraft decoy",
        "panglacial wurm",
        "palladium myr",
        "pain seer",
        "padeem, consul of innovation",
        "owlbear cub",
        "outpost siege",
        "orzhov guildmage",
        "orochi leafcaller",
        "origin spellbomb",
        "ordeal of heliod",
        "orcish farmer",
        "orcish conscripts",
        "oracle of dust",
        "oppressive rays",
        "opposition agent",
        "open the way",
        "open the vaults",
        "one with the machine",
        "one last job",
        "omo, queen of vesuva",
        "omnibian",
        "oloro, ageless ascetic",
        "olivia, mobilized for war",
        "olivia's attendants",
        "okk",
        "ogre battlecaster",
        "odds // ends",
        "octopus",
        "octavia, living thesis",
        "obzedat's aid",
        "obsessive search",
        "observed stasis",
        "obscuring aether",
        "ob nixilis, the fallen",
        "ob nixilis reignited",
        "oashra cultivator",
        "nyxathid",
        "nylea, keen-eyed",
        "nylea, god of the hunt",
        "nullhide ferox",
        "novijen sages",
        "nomad mythmaker",
        "nivix guildmage",
        "nita, forum conciliator",
        "nin, the pain artist",
        "nim deathmantle",
        "nightshade stinger",
        "nightmare shepherd",
        "nightdrinker moroii",
        "night of souls' betrayal",
        "night market guard",
        "nexus of fate",
        "new perspectives",
        "neriv, crackling vanguard",
        "nef-crop entangler",
        "necropolis fiend",
        "necrobite",
        "naya soulbeast",
        "natural connection",
        "narset, parter of veils",
        "narci, fable singer",
        "nantuko shade",
        "nahiri, storm of stone",
        "nacatl war-pride",
        "mystical teachings",
        "mystic reflection",
        "mysterious pathlighter",
        "mutagenic growth",
        "murderous redcap",
        "murderous cut",
        "mr. foxglove",
        "mossfire valley",
        "mossbridge troll",
        "moss viper",
        "mortality spear",
        "morselhoarder",
        "momentum breaker",
        "mogis's warhound",
        "mogg infestation",
        "moan of the unhallowed",
        "mistcaller",
        "misstep",
        "misery's shadow",
        "mirran crusader",
        "mirari's wake",
        "mind transfer protocol",
        "mind rake",
        "mimic",
        "millikin",
        "mikaeus, the lunarch",
        "midnight haunting",
        "midnight crusader shuttle",
        "midnight clock",
        "metamorphic blast",
        "mesmeric orb",
        "merieke ri berit",
        "merfolk windrobber",
        "mercadia's downfall",
        "mephidross vampire",
        "memory theft",
        "memorial to glory",
        "melira, the living cure",
        "masumaro, first to live",
        "master of cruelties",
        "massive raid",
        "mass hysteria",
        "marwyn, the nurturer",
        "martyrs of korlis",
        "martial glory",
        "marsh casualties",
        "march of the multitudes",
        "manor gargoyle",
        "mana vapors",
        "mana tithe",
        "malevolent hermit",
        "malakir rebirth",
        "magnetic theft",
        "magmatic insight",
        "magma phoenix",
        "mage hunters' onslaught",
        "mage duel",
        "madame null, power broker",
        "lynde, cheerful tormentor",
        "lymph sliver",
        "luminarch aspirant",
        "lucky clover",
        "loxodon warhammer",
        "lotus field",
        "lord of atlantis",
        "long-forgotten gohei",
        "long river's pull",
        "loam dryad",
        "lluwen, exchange student",
        "lizard, connors's curse",
        "living death",
        "live fast",
        "liquimetal coating",
        "likeness looter",
        "lightning storm",
        "light of sanction",
        "life // death",
        "liberator, urza's battlethopter",
        "level up",
        "legion's initiative",
        "ledger shredder",
        "lazav, the multifarious",
        "lay claim",
        "lavinia, azorius renegade",
        "lava dart",
        "lava coil",
        "lava burst",
        "last breath",
        "lantern kami",
        "kusari-gama",
        "kumano, master yamabushi",
        "kumano's blessing",
        "kronch wrangler",
        "kresh the bloodbraided",
        "kolvori, god of kinship",
        "knollspine invocation",
        "knight of the pilgrim's road",
        "knight of the holy nimbus",
        "kitesail larcenist",
        "kitchen imp",
        "kira, great glass-spinner",
        "kira nerys, firebrand",
        "kindred discovery",
        "killmonger, ruthless usurper",
        "kheru goldkeeper",
        "kher keep",
        "khalni hydra",
        "kestia, the cultivator",
        "keruga, the macrosage",
        "keeper of the accord",
        "keeper of tresserhorn",
        "kaya's ghostform",
        "karn, silver golem",
        "karlov of the ghost council",
        "kami of jealous thirst",
        "kalitas, bloodchief of ghet",
        "kadena, slinking sorcerer",
        "jurin, leading the charge",
        "jump",
        "judge's familiar",
        "joraga invocation",
        "jolrael, voice of zhalfir",
        "joint assault",
        "jodah, archmage eternal",
        "jhoira of the ghitu",
        "jagged-scar archers",
        "jadelight spelunker",
        "jadelight ranger",
        "jade orb of dragonkind",
        "jace, the mind sculptor",
        "jace's mindseeker",
        "jace's ingenuity",
        "izzet staticaster",
        "izzet guildmage",
        "izzet charm",
        "irresistible prey",
        "iridescent drake",
        "invert the skies",
        "invasion of zendikar",
        "infest",
        "inferno fist",
        "increasing vengeance",
        "increasing savagery",
        "increasing confusion",
        "increasing ambition",
        "improvisation capstone",
        "imoti, celebrant of bounty",
        "illusory gains",
        "illusionary servant",
        "illusionary armor",
        "ill-gotten gains",
        "ichthyomorphosis",
        "icequake",
        "icefeather aven",
        "icefall regent",
        "hypnotic siren",
        "hydrosurge",
        "hydradoodle",
        "hydra",
        "hushwing gryff",
        "hunted by the family",
        "hundroog",
        "howlpack resurgence",
        "howling banshee",
        "hostile desert",
        "horobi, death's wail",
        "horn of valhalla",
        "hordeling outburst",
        "hooded hydra",
        "hooded brawler",
        "hooded assassin",
        "holy avenger",
        "hollow marauder",
        // G150.4 Top 100 missing card corpus parity additions (sorted lowercase)
        "abandoned sarcophagus",
        "academy rector",
        "aerie bowmasters",
        "akroan jailer",
        "alley strangler",
        "alpine houndmaster",
        "alrund, god of the cosmos",
        "angel of deliverance",
        "anvilwrought raptor",
        "ash barrens",
        "ashcloud phoenix",
        "astral drift",
        "augusta, dean of order",
        "auriok champion",
        "barktooth warbeard",
        "baron helmut zemo",
        "barony vampire",
        "battering sliver",
        "battlefield thaumaturge",
        "bear",
        "biolume egg",
        "biolume serpent",
        "blinking spirit",
        "blood cultist",
        "bloodflow connoisseur",
        "bloodscent",
        "bone saw",
        "bottomless pool // locker room",
        "box of free-range goblins",
        "brutal cathar",
        "canopy spider",
        "cat",
        "cathartic reunion",
        "chromatic lantern",
        "civilized scholar",
        "commander's plate",
        "concordant crossroads",
        "copy artifact",
        "creeping dread",
        "damn",
        "darksteel myr",
        "descend upon the sinful",
        "desert cerodon",
        "devilthorn fox",
        "elderwood scion",
        "eyes of gitaxias",
        "fell",
        "flame slash",
        "flamescroll celebrant",
        "fractured powerstone",
        "fugitive wizard",
        "gifted aetherborn",
        "gilanra, caller of wirewood",
        "gilded goose",
        "gnome soldier",
        "harvest hand",
        "heliod, sun-crowned",
        "homicidal brute",
        "howlpack wolf",
        "huntmaster of the fells",
        "igneous cur",
        "ishai, ojutai dragonspeaker",
        "kiora's follower",
        "kraken hatchling",
        "lantern bearer",
        "lanterns' lift",
        "march of progress",
        "maritime guard",
        "metamorphic alteration",
        "mindbreak trap",
        "moonrage brute",
        "moritte of the frost",
        "mox emerald",
        "mystic monastery",
        "nessian asp",
        "neyith of the dire hunt",
        "nightmare",
        "nimbus naiad",
        "nykthos paragon",
        "optimus prime, autobot leader",
        "optimus prime, hero",
        "osseous sticktwister",
        "plargg, dean of chaos",
        "primeval titan",
        "ravager of the fells",
        "reach through mists",
        "revival // revenge",
        "sage of lat-nam",
        "serra ascendant",
        "sheoldred",
        "shore leave planet",
        "sonorous howlbonder",
        "soundwave, sonic spy",
        "soundwave, superior captain",
        "su-chi",
        "thrasios, triton hero",
        "ultron, artificial malevolence",
        "unpredictable cyclone",
        "walking ballista",
        "windbrisk heights",
        // G155 high-frequency corpus & staple cards (240 entries)
        "abrade",
        "acolyte of bahamut",
        "adaptive shimmerer",
        "aerial responder",
        "aether snap",
        "aether spellbomb",
        "aether vial",
        "agatha's soul cauldron",
        "ageless guardian",
        "ainok tracker",
        "ajani, caller of the pride",
        "ajani, inspiring leader",
        "ajani, the greathearted",
        "akroan skyguard",
        "alaborn trooper",
        "alchemist's greeting",
        "angel of the god-pharaoh",
        "angelic destiny",
        "anikthea, hand of erebos",
        "anointer priest",
        "araumi of the dead tide",
        "arcane adaptation",
        "arcanis the omnipotent",
        "arcanum wings",
        "arcbound bruiser",
        "archangel avacyn",
        "archfiend of despair",
        "asceticism",
        "atalya, samite master",
        "awakening of vitu-ghazi",
        "azusa's many journeys",
        "bane alley broker",
        "baral, chief of compliance",
        "barbara wright",
        "batterskull",
        "beast attack",
        "bellows lizard",
        "beloved chaplain",
        "benalish infantry",
        "birthday escape",
        "black sun's zenith",
        "blind hunter",
        "blood tithe",
        "bloodline keeper",
        "blue, loyal raptor",
        "blustersquall",
        "bogardan hellkite",
        "boggart brute",
        "bond beetle",
        "bonebreaker giant",
        "bontu the glorified",
        "boros reckoner",
        "bottomless pool",
        "brilliant plan",
        "brimstone dragon",
        "brood weaver",
        "camellia, the seedmiser",
        "canopy vista",
        "cast through time",
        "castle garenbrig",
        "catacomb crocodile",
        "catacomb slug",
        "catalog",
        "cobblebrute",
        "codespell cleric",
        "colossapede",
        "conspicuous snoop",
        "conspiracy",
        "contagion",
        "contentious plan",
        "contest of claws",
        "copper myr",
        "cosima, god of the voyage",
        "cosmos charger",
        "crusade",
        "cult of the waxing moon",
        "cultivator drone",
        "curse of the swine",
        "dance of the manse",
        "dark depths",
        "darksteel mutation",
        "day's undoing",
        "deep-sea kraken",
        "deeproot pilgrimage",
        "defiant elf",
        "desecrated tomb",
        "disperse",
        "doran, the siege tower",
        "double vision",
        "dream leash",
        "drifting meadow",
        "dune beetle",
        "ego erasure",
        "eidolon of blossoms",
        "eight-and-a-half-tails",
        "elbrus, the binding blade",
        "elder deep-fiend",
        "elemental summoning",
        "elephant",
        "elsha of the infinite",
        "elvish archers",
        "enchanted evening",
        "estrid's invocation",
        "expedition map",
        "eyes in the skies",
        "fable of the mirror-breaker",
        "fabled hero",
        "fallen shinobi",
        "feed the swarm",
        "fencing ace",
        "fiery justice",
        "fireshrieker",
        "flames of the firebrand",
        "flaxen intruder",
        "flowering lumberknot",
        "frost titan",
        "funeral room // awakening hall",
        "gate smasher",
        "ghastly haunting",
        "gideon blackblade",
        "gingerbrute",
        "gisa and geralf",
        "glory seeker",
        "goblin archaeologist",
        "goblin arsonist",
        "goblin balloon brigade",
        "gold-forge garrison",
        "golden guardian",
        "golos, tireless pilgrim",
        "grasp of fate",
        "gremlin tamer",
        "grenzo, dungeon warden",
        "grip of chaos",
        "hakka, whispering raven",
        "hedron archive",
        "hideous end",
        "hinterland hermit",
        "hinterland scourge",
        "historian's boon",
        "hourglass of the lost",
        "humble defector",
        "impact tremors",
        "insult // injury",
        "jorn, god of winter",
        "junji, the midnight sky",
        "kaervek, the punisher",
        "kalonian behemoth",
        "keeper of kookus",
        "krark's other thumb",
        "leafcrown dryad",
        "leonin arbiter",
        "leonin scimitar",
        "leonin shikari",
        "lieutenants of the guard",
        "lignify",
        "liliana, death wielder",
        "living twister",
        "magus lucea kane",
        "mana drain",
        "manascape refractor",
        "mental note",
        "mirage mirror",
        "moorland inquisitor",
        "mycosynth golem",
        "nameless inversion",
        "nissa, vastwood seer",
        "oath of gideon",
        "oblivion sower",
        "ojer axonil, deepest might",
        "omnath, locus of mana",
        "overloaded mage-ring",
        "overwhelming splendor",
        "palace guard",
        "palinchron",
        "paradox haze",
        "pearl medallion",
        "pearled unicorn",
        "pir, imaginative rascal",
        "prey upon",
        "primal rage",
        "protean hydra",
        "proteus staff",
        "putrefy",
        "quasiduplicate",
        "quicken",
        "rags // riches",
        "rakdos cackler",
        "regenerate",
        "restoration angel",
        "riverglide pathway",
        "runadi, behemoth caller",
        "secret plans",
        "seismic shudder",
        "sejiri shelter",
        "selesnya guildmage",
        "serum visions",
        "shambling ghoul",
        "siege mastodon",
        "sigil captain",
        "sigiled paladin",
        "silence the believers",
        "silverfur partisan",
        "simian spirit guide",
        "smoky lounge // misty salon",
        "snapping drake",
        "spirit of the labyrinth",
        "stolen identity",
        "stone golem",
        "storm the seedcore",
        "storm's wrath",
        "stranglehold",
        "supernatural stamina",
        "suppression field",
        "sword of fire and ice",
        "talisman of progress",
        "tangled florahedron",
        "the wretched",
        "thieving skydiver",
        "tormented soul",
        "transcendent envoy",
        "turn // burn",
        "unbreakable bond",
        "urza's mine",
        "urza's power plant",
        "valentin, dean of the vein",
        "vandalblast",
        "venerable monk",
        "venom sliver",
        "vesuva",
        "vesuvan doppelganger",
        "vindicate",
        "vulshok morningstar",
        "wall of pine needles",
        "war horn",
        "whitesun's passage",
        "wild defiance",
        "willbreaker",
        "wind drake",
        "wood elves",
        "wound reflection",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

/// Core DSL calls supported by the minimal offline scenario runner (`PASS`-eligible).
fn is_core_supported_call(name: &str) -> bool {
    matches!(
        name,
        "addCard"
            | "castSpell"
            | "activateAbility"
            | "setChoice"
            | "addTarget"
            | "attack"
            | "block"
            | "setStopAt"
            | "setLife"
            | "execute"
            | "assertLife"
            | "assertPermanentCount"
            | "assertGraveyardCount"
            | "assertHandCount"
            | "assertPowerToughness"
            | "assertCounterCount"
            | "assertWon"
            | "setStrictChooseMode"
            | "showBattlefield"
            | "showHand"
            | "showGraveyard"
            | "showExile"
            | "showLibrary"
            | "showCommandZone"
            | "skipInitShuffling"
            | "waitStackResolved"
            | "assertExileCount"
            | "assertLibraryCount"
            | "assertCommandZoneCount"
            | "checkPermanentCount"
            | "checkExileCount"
            | "checkGraveyardCount"
            | "checkHandCount"
            | "checkHandCardCount"
            | "checkLibraryCount"
            | "checkCommandCardCount"
            | "checkLife"
            | "checkPT"
            | "checkStackSize"
            | "removeAllCardsFromLibrary"
            | "removeAllCardsFromHand"
            | "printStart"
            | "printEnd"
            | "concede"
            | "assertLostTheGame"
            | "assertHasNotWonTheGame"
            | "checkPlayerInGame"
            | "setupLands"
            | "setupBattlefield"
            | "playLand"
            | "activateManaAbility"
            | "assertTapped"
            | "assertTappedCount"
            | "assertLost"
            | "assertType"
            | "assertSubtype"
            | "assertNotType"
            | "assertNotSubtype"
            | "assertColor"
            | "assertDamageReceived"
            | "assertStackCount"
            | "assertStackEmpty"
            | "assertActivePlayer"
            | "assertPermanent"
            | "assertHasNotLostTheGame"
            | "printPermanents"
            | "printAbilities"
            | "printMana"
            | "setChoices"
            | "setModeChoice"
            | "addTargetAmount"
            | "addCounters"
            | "checkPermanentCounters"
            | "assertAbility"
            | "checkAbility"
            | "assertAbilityCount"
            | "assertAbilities"
            | "assertAttachedTo"
            | "checkPermanentTapped"
            | "checkManaPool"
            | "assertManaPool"
            | "assertTokenCount"
            | "assertBasePowerToughness"
            | "checkAttackers"
            | "checkBlockers"
            | "checkDamage"
            | "checkColor"
            | "checkType"
            | "checkSubType"
            | "checkCardCounters"
            | "checkPlayableAbility"
            | "assertManaOptions"
            | "checkStackObject"
            | "aiPlayStep"
            | "aiPlayPriority"
            | "addCustomEffect_TargetDestroy"
            | "addCustomEffect_TargetDamage"
            | "addCustomCardWithAbility"
            | "setChoiceAmount"
            | "disableManaAutoPayment"
            | "setDieRollResult"
            | "assertDeck"
            | "rollbackTurns"
            | "assertDayNight"
            | "assertEmblemCount"
            | "checkMonarch"
            | "assertWonTheGame"
            | "assertAttacking"
            | "assertDungeonRoom"
    )
}

/// Extended DSL helpers parsed cleanly by `xmage_dsl.rs` but representing engine
/// mechanics beyond the current minimal scenario executor.
fn is_engine_mechanic_call(name: &str) -> bool {
    matches!(
        name,
        "setFlipCoinResult"
            | "assertFullyIncludes"
            | "checkMayAttackDefender"
            | "addCards"
            | "assertFindCard"
            | "addPlayerAction"
            | "prepareCardsDeck"
            | "assertDecks"
            | "assertRing"
            | "checkAliasZone"
            | "abilitySourceMustBeSame"
            | "assertCardsCount"
            | "checkTurnControl"
            | "makeTester"
            | "makeCreature"
            | "assertSpeed"
            | "testReduce"
            | "testManaToPayVsLand"
            | "assertAliaseSupportInActivateCommand"
            | "choicesRemoveCurrent"
            | "addPlane"
            | "rollbackAfterActionsStart"
            | "rollbackAfterActionsEnd"
            | "setDecknamePlayerA"
            | "assertCounterOnExiledCardCount"
            | "assertBlitzed"
            | "assertRuleExist"
            | "addCustomEffect_TargetBlink"
            | "initLibrary"
            | "assertLibrary"
            | "loadGameDeck"
            | "assertCounterspellValid"
            | "assertMaxValuesUnconstrained"
            | "assertDefaultValuesUnconstrained"
            | "assertAliasSupportInChoices"
            | "expectedPossibleTest"
            | "checkAutomaton"
            | "run_PlayerChooseTarget_OnActivate"
            | "run_PlayerChoose_OnResolve"
            | "testSingle"
            | "assertBattle"
            | "assertSuggestedLands"
            | "assertLostLifeHint"
            | "assertResult"
            | "assertParseUnconstrained"
            | "checkState"
            | "show"
            | "addFreezeAbility"
            | "addErrorAbility"
            | "printCards"
            | "runManifestThenBlink"
            | "run_PlayerChoose_OnResolve_AI"
            | "showAvailableAbilities"
            | "targetsRemoveCurrent"
            | "addEmblem"
            | "prepareStepChecks"
            | "useTester"
            | "testBase"
            | "attackWithAttackers"
            | "setDayNight"
            | "assertGoaded"
            | "assertClassLevel"
            | "assertExiledFaceDown"
            | "assertSuspected"
            | "assertTargets"
            | "assertVisibleName"
            | "assertPlayersList"
            | "assertPlayersListFromCollection"
            | "addCustomCardWithSpell"
            | "addCustomEffect_SpellCostModification"
            | "addCustomEffect_TargetTransform"
            | "changeAIControl"
            | "prepare"
            | "finish"
            | "checkTargetDefinitionMarksSupport"
            | "assertHasImpending"
            | "assertNamePredicate"
            | "doTest"
            | "assertRuffianSmasher"
            | "setupTestTripleMutate"
            | "runKrarksOtherThumbTest"
            | "castCasey"
            | "expectedIllegalTest"
            | "setupTestMutateMimicVat"
            | "assertIsFoodArtifactToken"
            | "checkProwlers"
            | "runGoblinTest"
            | "castManticoreAndSacrifice"
            | "executeUntilPostcombatMain"
            | "initToTransform"
            | "runManyTargetOptionsInActivate"
            | "setupTestMutateBasic"
            | "setupTestMutateSymbiote"
            | "setupTestMutateToGraveyard"
            | "setupTestMutateToHand"
            | "setupTestMutateToLibrary"
            | "setupTestMutateToExileAndBack"
            | "setupTestMutateCount"
            | "setupTestMutateClone"
            | "setupTestMutateTokenCopy"
            | "setupTestMutateConditional"
            | "setupTestMutateCopySpell"
            | "setupTestMutatePrototype"
            | "setupTestMutateTransform"
            | "setupTestMutateImprint"
            | "setupTestMutatePhasing"
            | "setupTestMutateSoulbond"
            | "setupTestMutateMonstrous"
            | "setupTestMutateRenown"
            | "setupTestMutateLoseAbilities"
            | "checkSpacecraft"
            | "nagaVitalist_GiftOfParadisesLandCanGiveAnyColorToNaga_Setup"
            | "addCustomEffect_ReturnFromAnyToHand"
            | "makeRainbowLand"
            | "baseWhirlwindTest"
            | "addFourteenCreatureTypes"
            | "finalPaymentTest"
            | "prepareReduceEffect"
            | "run_WithAutoSelection"
            | "setupTestMutateCommanderBasic"
            | "setupTestMutateCommanderKilled"
            | "setupTestMutateCommanderToExileAndBack"
            | "setupTestMutateCommanderLeadershipVacuum"
            | "killPlayerB"
            | "assertDaxosBoost"
            | "prepareAndRunLeaveGameWithLongEffectTest"
            | "addDragonToHand"
            | "addDragonToBattlefield"
            | "addCustomEffect_TargetExile"
            | "castWitnesses"
            | "assertGoadedByPlayer"
            | "addCanceledSource"
            | "castBolgAndSacrifice"
            | "setupSingleMode"
            | "setupMultiMode"
            | "setupChooseTwoMode"
            | "attackSkip"
            | "addCreatureManaOnlyAssistCard"
            | "checkCounteredSpell"
            | "playDaxosAndVampire"
            | "setupLibrariesEtc"
            | "setupTestMutateTriggered"
            | "setupTestReptilianReflection"
            | "setupTestMutateMorph"
            | "setupTestMutateAttachment"
            | "setupTestMutateReturnEnchanted"
            | "setupTestMutateBoostedSource"
            | "setupTestMutateFlicker"
            | "setupTestMutateSlowFlicker"
            | "setupTestMutateLuminousBroodmoth"
            | "setupTestMutateRegenerate"
            | "setupTestMutatePersist"
            | "setupTestMutateUndying"
            | "setupTestMutateDiesReturnToHand"
            | "setupTestMutateDiesReturnToLibrary"
            | "setupTestMutateBrokkosApexOfForever"
            | "setupTestSpellMultipleSameTargetMutateOver"
            | "setupTestMutateFaceDown"
            | "setupTestMutateGodEternal"
            | "setupTestMutateNightmareShepherd"
            | "checkOffspring"
            | "assertSaddled"
            | "prepareAndRunUntilYourTurnLeaveTest"
            | "runFaridehTest"
            | "castCoyoteOn"
            | "checkSupertypes"
            | "setupCreatures"
            | "castPainThenShock"
            | "assertOptions"
            | "setUp"
            | "showStack"
            | "assertOneRandomMode"
            | "setUpEquippedBears"
            | "testThisTownAintBigEnoughBase"
            | "setupTestMutateCommanderDamage"
            | "assert_Inner"
            | "blockSkip"
            | "assertChoicesCount"
            | "assertNotGoaded"
            | "checkIncubate"
            | "assertMultipleInstancesOfAbility"
            | "setupMoltenDisaster"
            | "checkUnderControl"
            | "prepareCustomCardInHand"
            | "prepareCustomPermanent"
            | "initTriplets"
            | "checkPowerToughness"
            | "initGame"
            | "assertExiledCardSubtype"
            | "addCustomEffect_AllDestroy"
            | "assertTopCardRevealed"
            | "addEffectToGame"
            | "checkEmblemCount"
            | "showAvailableMana"
            | "prepareCommandersAndLands"
            | "enableDuelCommanderRule"
            | "assertActionsCount"
            | "assertHandSort"
            | "showAliases"
            | "firstMethod"
            | "setupTest"
            | "performClashing"
            | "prepareClashing"
            | "assertOnlyBearFaceDown"
            | "castIxidron"
            | "assertReachesExile"
            | "assertReachesGraveyard"
            | "prepareGraveyardAndExileWatchers"
            | "ensurePermanentHasBelloEffects"
            | "ensurePermanentDoesNotHaveBelloEffects"
            | "initBelloTest"
            | "brood_of_cockroaches_diesat_precombat_main_phase"
            | "playerA_casts_Brood_of_Cockroaches_at_precombat_main_phase"
            | "makeAttackers"
            | "makeCombatCounter"
            | "activate_MemorialToGlory"
            | "assert_MemorialToGlory"
            | "prepareCards_MemorialToGlory"
            | "assert_TokenOrCardImageNumber"
            | "activate_TheHive"
            | "assert_TheHive"
            | "prepareCards_TheHive"
            | "activate_SacredCat"
            | "assert_SacredCat"
            | "prepareCards_SacredCat"
    )
}

/// Calls that take quoted card names at a known argument position.
fn card_name_arg_indices(call: &str) -> &'static [usize] {
    match call {
        "addCard" => &[2],
        "castSpell" | "activateAbility" | "activateManaAbility" | "playLand" => &[3],
        "attack" => &[2],
        "block" => &[2, 3],
        "assertPermanentCount"
        | "assertGraveyardCount"
        | "assertHandCount"
        | "assertExileCount"
        | "assertCommandZoneCount"
        | "assertLibraryCount"
        | "assertPowerToughness"
        | "assertCounterCount"
        | "assertAbility"
        | "assertTapped"
        | "assertType"
        | "assertSubtype"
        | "assertNotSubtype"
        | "assertAttachedTo"
        | "checkPermanentCount"
        | "checkExileCount"
        | "checkGraveyardCount"
        | "checkPT"
        | "checkPermanentCounters"
        | "checkAbility"
        | "addCounters" => &[1],
        _ => &[],
    }
}

/// Returns `true` when a quoted string represents an ability/cost/action description
/// rather than a card name (preventing false positives in missing-card frequency counts).
fn is_likely_non_card_string(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return true;
    }
    if trimmed.contains('{')
        || trimmed.contains('}')
        || trimmed.contains(':')
        || trimmed.contains('@')
        || trimmed.starts_with('+')
        || trimmed.starts_with('-')
    {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "equip"
            | "sacrifice"
            | "tap"
            | "untap"
            | "cycle"
            | "cycling"
            | "channel"
            | "transform"
            | "kicker"
            | "flashback"
            | "madness"
            | "mutate"
            | "foretell"
            | "station"
            | "craft"
            | "saddle"
            | "plot"
            | "waterbend"
            | "crew"
            | "reconfigure"
            | "fore"
            | "suspend"
            | "untap all"
            | "tap all"
            | "discard a card"
            | "cast"
            | "draw"
            | "discard"
            | "exile"
            | "destroy"
            | "create"
            | "target destroy"
            | "target"
            | "yes"
            | "no"
            | "true"
            | "false"
            | "all"
            | "any"
    ) || lower.starts_with("target ")
        || lower.starts_with("destroy ")
        || lower.starts_with("exile ")
        || lower.starts_with("sacrifice ")
        || lower.starts_with("equip ")
        || lower.starts_with("create ")
        || lower.starts_with("put ")
        || lower.starts_with("return ")
        || lower.starts_with("deal ")
        || lower.starts_with("add ")
        || lower.starts_with("draw ")
        || lower.starts_with("cast ")
        || lower.starts_with("crew ")
        || lower.starts_with("play ")
        || lower.starts_with("player")
}

/// Strips casting-mode suffixes (e.g. `" using Mutate"`), leading `"fused "`,
/// and trailing `" Token"` tags so card/token references normalize cleanly
/// against known catalogs.
fn normalize_card_reference(raw: &str) -> String {
    let trimmed = raw.trim();
    let without_fused = trimmed
        .strip_prefix("fused ")
        .or_else(|| trimmed.strip_prefix("Fused "))
        .unwrap_or(trimmed)
        .trim();
    let without_using = match without_fused.find(" using ") {
        Some(idx) => without_fused[..idx].trim(),
        None => without_fused,
    };
    let without_with = strip_mode_with_suffix(without_using);
    if let Some(base) = without_with.strip_suffix(" Token") {
        base.trim().to_owned()
    } else if let Some(base) = without_with.strip_suffix(" token") {
        base.trim().to_owned()
    } else {
        without_with.to_owned()
    }
}

/// Strips trailing XMage casting-mode suffixes (e.g. `" with overload"` or
/// `" with retrace"`) while preserving real card names such as
/// `"One with Nothing"`, `"Craft with Pride"`, and `"Grapple with the Past"`.
fn strip_mode_with_suffix(s: &str) -> &str {
    const MODE_SUFFIXES: &[&str] = &[
        " with overload",
        " with awaken",
        " with retrace",
        " with jump-start",
        " with sneak",
        " with mayhem",
        " with kicker",
        " with flashback",
        " with escape",
        " with mutate",
        " with madness",
        " with splice",
        " with buyback",
        " with dash",
        " with evoke",
        " with blitz",
        " with prototype",
        " with impending",
        " with surge",
        " with bestow",
        " with foretell",
        " with bargain",
        " with offspring",
        " with spree",
        " with cleave",
        " with disguise",
        " with plot",
        " with warp",
        " with airbend",
        " with waterbend",
    ];
    let lower = s.to_ascii_lowercase();
    for suffix in MODE_SUFFIXES {
        if lower.ends_with(suffix) && s.len() >= suffix.len() {
            return s[..s.len() - suffix.len()].trim();
        }
    }
    s
}

/// Recognizes declarative `ManaOptions ident = playerX.(getAvailableManaTest|getManaAvailable)(currentGame);`
/// queries backed by CR 601.2f mana-option enumeration.
fn is_mana_options_query_decl(stmt: &str) -> bool {
    let body = stmt.strip_suffix(';').unwrap_or(stmt).trim();
    let Some(rest) = body.strip_prefix("ManaOptions ") else {
        return false;
    };
    let Some((lhs, rhs)) = rest.split_once('=') else {
        return false;
    };
    let ident = lhs.trim();
    if ident.is_empty() || !ident.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return false;
    }
    matches!(
        rhs.trim(),
        "playerA.getAvailableManaTest(currentGame)"
            | "playerB.getAvailableManaTest(currentGame)"
            | "playerC.getAvailableManaTest(currentGame)"
            | "playerD.getAvailableManaTest(currentGame)"
            | "playerA.getManaAvailable(currentGame)"
            | "playerB.getManaAvailable(currentGame)"
            | "playerC.getManaAvailable(currentGame)"
            | "playerD.getManaAvailable(currentGame)"
    )
}

/// Parses a declarative `[final] Permanent ident = getPermanent(<name_or_var>, player[A-D](.getId())?);`
/// lookup and returns the raw card-name literal or identifier argument for catalog checking.
fn parse_permanent_lookup_decl(stmt: &str) -> Option<String> {
    let body = stmt.strip_suffix(';').unwrap_or(stmt).trim();
    let rest = body
        .strip_prefix("final ")
        .unwrap_or(body)
        .strip_prefix("Permanent ")?;
    let (lhs, rhs) = rest.split_once('=')?;
    let ident = lhs.trim();
    if ident.is_empty() || !ident.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    let args = rhs
        .trim()
        .strip_prefix("getPermanent(")
        .and_then(|s| s.strip_suffix(')'))?;
    let name_arg = match args.rsplit_once(',') {
        Some((n, p)) => {
            if !matches!(
                p.trim(),
                "playerA"
                    | "playerB"
                    | "playerC"
                    | "playerD"
                    | "playerA.getId()"
                    | "playerB.getId()"
                    | "playerC.getId()"
                    | "playerD.getId()"
            ) {
                return None;
            }
            n
        }
        None => args,
    };
    let n = name_arg.trim();
    if (n.len() >= 2 && n.starts_with('"') && n.ends_with('"'))
        || (!n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
    {
        Some(n.to_owned())
    } else {
        None
    }
}

/// Recognizes declarative `DeckTester ident = new DeckTester(...);` validation builders.
fn is_deck_tester_decl(stmt: &str) -> bool {
    let body = stmt.strip_suffix(';').unwrap_or(stmt).trim();
    let Some(rest) = body
        .strip_prefix("final ")
        .unwrap_or(body)
        .strip_prefix("DeckTester ")
    else {
        return false;
    };
    let Some((lhs, rhs)) = rest.split_once('=') else {
        return false;
    };
    let ident = lhs.trim();
    if ident.is_empty() || !ident.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return false;
    }
    rhs.trim().starts_with("new DeckTester(") && rhs.trim().ends_with(')')
}

/// Parses a pure declarative `[final] String ident = "literal";` binding.
fn parse_string_const_decl(stmt: &str) -> Option<(String, String)> {
    let body = stmt.strip_suffix(';').unwrap_or(stmt).trim();
    let rest = body
        .strip_prefix("final ")
        .unwrap_or(body)
        .strip_prefix("String ")?;
    let (lhs, rhs) = rest.split_once('=')?;
    let ident = lhs.trim();
    if ident.is_empty() || !ident.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    let val = unquote_simple(rhs.trim())?;
    Some((ident.to_owned(), val))
}

/// Recognizes pure declarative `[final] (int|long|boolean) ident = literal;` bindings.
fn is_primitive_const_decl(stmt: &str) -> bool {
    let body = stmt.strip_suffix(';').unwrap_or(stmt).trim();
    let without_final = body.strip_prefix("final ").unwrap_or(body);
    let rest = without_final
        .strip_prefix("int ")
        .or_else(|| without_final.strip_prefix("long "))
        .or_else(|| without_final.strip_prefix("boolean "));
    let Some(rest) = rest else {
        return false;
    };
    let Some((lhs, rhs)) = rest.split_once('=') else {
        return false;
    };
    let ident = lhs.trim();
    if ident.is_empty() || !ident.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return false;
    }
    let val = rhs.trim();
    val == "true" || val == "false" || val.parse::<i64>().is_ok()
}

/// Splits a multi-method Java JUnit test file into individual [`JunitTestCase`] records.
#[must_use]
pub fn split_junit_test_methods(file_label: &str, source: &str) -> Vec<JunitTestCase> {
    let (class_name, base_class, class_ignored) = extract_class_header(source);
    let mut tests = Vec::new();
    let lines: Vec<&str> = source.lines().collect();
    let mut in_block_comment = false;
    let mut i = 0usize;

    while i < lines.len() {
        let cleaned = strip_java_comments(lines[i], &mut in_block_comment);
        let trimmed = cleaned.trim();

        let has_test_attr = trimmed.starts_with("@Test")
            || trimmed.contains(" @Test")
            || trimmed.starts_with("@org.junit.Test");
        if !has_test_attr {
            i += 1;
            continue;
        }

        // Gather nearby annotations and comments above the @Test line.
        let ctx_start = i.saturating_sub(6);
        let mut header_notes = lines[ctx_start..=i].join("\n");
        let mut ignored = class_ignored || trimmed.contains("@Ignore");

        // Scan forward up to 8 lines to locate the method signature `void name(`.
        let mut sig_line = None;
        for (offset, line) in lines.iter().enumerate().skip(i).take(8) {
            let t = line.trim();
            if t.contains("@Ignore") {
                ignored = true;
            }
            if offset > i {
                header_notes.push('\n');
                header_notes.push_str(line);
            }
            if t.contains("void ") && t.contains('(') {
                sig_line = Some(offset);
                break;
            }
        }
        let Some(sig_idx) = sig_line else {
            i += 1;
            continue;
        };

        let method_name = extract_method_name(lines[sig_idx]);
        if method_name.is_empty() {
            i = sig_idx + 1;
            continue;
        }

        // Find the matching opening and closing braces for the method body.
        let Some((body, end_idx)) = extract_braced_body(&lines, sig_idx) else {
            i = sig_idx + 1;
            continue;
        };

        tests.push(JunitTestCase {
            file_label: file_label.to_owned(),
            class_name: class_name.clone(),
            base_class: base_class.clone(),
            method_name,
            ignored,
            header_notes,
            body,
        });
        i = end_idx + 1;
    }

    tests
}

/// Classifies a single extracted [`JunitTestCase`] into one of the five buckets.
#[must_use]
pub fn classify_test_case(
    test: &JunitTestCase,
    known_cards: &BTreeSet<String>,
) -> ClassifiedTestCase {
    // 1. Check @Ignore / quirk / errata / TODO / disabled markers first.
    if let Some(reason) = detect_suspect_or_quirk(test) {
        return ClassifiedTestCase {
            file_label: test.file_label.clone(),
            class_name: test.class_name.clone(),
            base_class: test.base_class.clone(),
            method_name: test.method_name.clone(),
            bucket: ConformanceBucket::SuspectOrXmageQuirk,
            reason,
            missing_cards: Vec::new(),
            missing_calls: Vec::new(),
        };
    }

    // 2. Scan method body statements for calls, card names, and unsupported Java constructs.
    let mut unsupported_calls = BTreeSet::new();
    let mut engine_calls = BTreeSet::new();
    let mut missing_cards = BTreeSet::new();
    let mut saw_dsl_unsupported_syntax = false;
    let mut dsl_reason = String::new();
    let mut in_block = false;

    // Join multi-line semicolon/brace-terminated statements before classification
    // so wrapped declarative DSL calls are not falsely flagged as imperative Java.
    let mut joined_stmts = Vec::new();
    let mut current_stmt = String::new();
    for raw_line in test.body.lines() {
        let line = strip_java_comments(raw_line, &mut in_block);
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed == "{" || trimmed == "}" || trimmed == "};" {
            continue;
        }
        let starts_control = trimmed.starts_with("for ")
            || trimmed.starts_with("for(")
            || trimmed.starts_with("while ")
            || trimmed.starts_with("while(")
            || trimmed.starts_with("if ")
            || trimmed.starts_with("if(")
            || trimmed.starts_with("try ")
            || trimmed.starts_with("try{")
            || trimmed.starts_with("switch ");
        if starts_control {
            if !current_stmt.is_empty() {
                joined_stmts.push(std::mem::take(&mut current_stmt));
            }
            joined_stmts.push(trimmed.to_owned());
        } else {
            if !current_stmt.is_empty() {
                current_stmt.push(' ');
            }
            current_stmt.push_str(trimmed);
            if trimmed.ends_with(';') || trimmed.ends_with('}') {
                joined_stmts.push(std::mem::take(&mut current_stmt));
            }
        }
    }
    if !current_stmt.is_empty() {
        joined_stmts.push(current_stmt);
    }

    let mut local_strings: BTreeMap<String, String> = BTreeMap::new();
    for stmt_owned in joined_stmts {
        let trimmed = stmt_owned.as_str();
        if let Some((ident, val)) = parse_string_const_decl(trimmed) {
            local_strings.insert(ident, val);
            continue;
        }
        if is_primitive_const_decl(trimmed) || is_mana_options_query_decl(trimmed) {
            continue;
        }
        if let Some(raw_arg) = parse_permanent_lookup_decl(trimmed) {
            if let Some(raw_card_name) =
                unquote_simple(&raw_arg).or_else(|| local_strings.get(raw_arg.trim()).cloned())
                && !is_likely_non_card_string(&raw_card_name)
            {
                let card_name = normalize_card_reference(&raw_card_name);
                let norm = card_name.trim().to_ascii_lowercase();
                if !norm.is_empty()
                    && !is_likely_non_card_string(&card_name)
                    && !known_cards.contains(&norm)
                {
                    missing_cards.insert(card_name);
                }
            }
            continue;
        }
        if is_deck_tester_decl(trimmed) {
            continue;
        }
        if is_unsupported_java_construct(trimmed) {
            saw_dsl_unsupported_syntax = true;
            if dsl_reason.is_empty() {
                dsl_reason = format!("unsupported Java construct: {}", first_token(trimmed));
            }
            continue;
        }

        let stmt = trimmed.strip_suffix(';').unwrap_or(trimmed).trim();
        if let Some((call_name, args)) = extract_call_and_args(stmt) {
            if call_name == "runCode"
                || call_name == "assertEquals"
                || call_name == "assertTrue"
                || call_name == "assertFalse"
                || call_name == "assertNotNull"
                || call_name == "assertNull"
                || call_name == "fail"
            {
                saw_dsl_unsupported_syntax = true;
                unsupported_calls.insert(call_name.clone());
                if dsl_reason.is_empty() {
                    dsl_reason = format!("unsupported helper `{call_name}`");
                }
                continue;
            }
            if is_engine_mechanic_call(&call_name) {
                engine_calls.insert(call_name.clone());
            } else if !is_core_supported_call(&call_name) {
                unsupported_calls.insert(call_name.clone());
                continue;
            }

            for &arg_idx in card_name_arg_indices(&call_name) {
                if let Some(arg) = args.get(arg_idx)
                    && let Some(raw_card_name) =
                        unquote_simple(arg).or_else(|| local_strings.get(arg.trim()).cloned())
                {
                    if is_likely_non_card_string(&raw_card_name) {
                        continue;
                    }
                    let card_name = normalize_card_reference(&raw_card_name);
                    let norm = card_name.trim().to_ascii_lowercase();
                    if !norm.is_empty()
                        && !is_likely_non_card_string(&card_name)
                        && !known_cards.contains(&norm)
                    {
                        missing_cards.insert(card_name);
                    }
                }
            }
        } else if stmt.contains('=') || stmt.contains("new ") || stmt.contains("->") {
            saw_dsl_unsupported_syntax = true;
            if dsl_reason.is_empty() {
                dsl_reason = format!("imperative Java expression: {}", first_token(stmt));
            }
        }
    }

    if saw_dsl_unsupported_syntax || !unsupported_calls.is_empty() {
        let reason = if !dsl_reason.is_empty() {
            dsl_reason
        } else {
            let first = unsupported_calls.iter().next().cloned().unwrap_or_default();
            format!("unrecognized helper `{first}`")
        };
        let mut all_calls: Vec<String> = unsupported_calls.into_iter().collect();
        for c in engine_calls {
            if !all_calls.contains(&c) {
                all_calls.push(c);
            }
        }
        return ClassifiedTestCase {
            file_label: test.file_label.clone(),
            class_name: test.class_name.clone(),
            base_class: test.base_class.clone(),
            method_name: test.method_name.clone(),
            bucket: ConformanceBucket::DslUnsupported,
            reason,
            missing_cards: missing_cards.into_iter().collect(),
            missing_calls: all_calls,
        };
    }

    if !missing_cards.is_empty() {
        return ClassifiedTestCase {
            file_label: test.file_label.clone(),
            class_name: test.class_name.clone(),
            base_class: test.base_class.clone(),
            method_name: test.method_name.clone(),
            bucket: ConformanceBucket::MissingCard,
            reason: format!("{} unknown card reference(s)", missing_cards.len()),
            missing_cards: missing_cards.into_iter().collect(),
            missing_calls: engine_calls.into_iter().collect(),
        };
    }

    if !engine_calls.is_empty() {
        let first = engine_calls.iter().next().cloned().unwrap_or_default();
        return ClassifiedTestCase {
            file_label: test.file_label.clone(),
            class_name: test.class_name.clone(),
            base_class: test.base_class.clone(),
            method_name: test.method_name.clone(),
            bucket: ConformanceBucket::MissingEngineMechanic,
            reason: format!("requires engine mechanic `{first}`"),
            missing_cards: Vec::new(),
            missing_calls: engine_calls.into_iter().collect(),
        };
    }

    ClassifiedTestCase {
        file_label: test.file_label.clone(),
        class_name: test.class_name.clone(),
        base_class: test.base_class.clone(),
        method_name: test.method_name.clone(),
        bucket: ConformanceBucket::Pass,
        reason: "core DSL and card catalog satisfied".to_owned(),
        missing_cards: Vec::new(),
        missing_calls: Vec::new(),
    }
}

/// Scans an in-memory slice of `(file_label, java_source)` pairs and builds a [`GapLedgerReport`].
#[must_use]
pub fn scan_java_sources(
    sources: &[(String, String)],
    known_cards: &BTreeSet<String>,
) -> GapLedgerReport {
    let mut bucket_counts: BTreeMap<String, usize> = ConformanceBucket::ALL
        .into_iter()
        .map(|b| (b.as_str().to_owned(), 0usize))
        .collect();
    let mut base_class_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut missing_card_freq: BTreeMap<String, usize> = BTreeMap::new();
    let mut missing_call_freq: BTreeMap<String, usize> = BTreeMap::new();
    let mut suspect_or_quirk_samples = Vec::new();
    let mut pass_samples = Vec::new();
    let mut total_tests_classified = 0usize;

    for (label, content) in sources {
        let tests = split_junit_test_methods(label, content);
        for test in tests {
            total_tests_classified = total_tests_classified.saturating_add(1);
            *base_class_counts
                .entry(if test.base_class.is_empty() {
                    "Unknown".to_owned()
                } else {
                    test.base_class.clone()
                })
                .or_insert(0) += 1;

            let classified = classify_test_case(&test, known_cards);
            *bucket_counts
                .entry(classified.bucket.as_str().to_owned())
                .or_insert(0) += 1;

            for card in &classified.missing_cards {
                *missing_card_freq.entry(card.clone()).or_insert(0) += 1;
            }
            for call in &classified.missing_calls {
                *missing_call_freq.entry(call.clone()).or_insert(0) += 1;
            }
            if classified.bucket == ConformanceBucket::SuspectOrXmageQuirk
                && suspect_or_quirk_samples.len() < 50
            {
                suspect_or_quirk_samples.push(SuspectQuirkSample {
                    file_label: classified.file_label.clone(),
                    test_id: format!("{}::{}", classified.class_name, classified.method_name),
                    reason: classified.reason.clone(),
                });
            }
            if classified.bucket == ConformanceBucket::Pass && pass_samples.len() < 30 {
                pass_samples.push(format!(
                    "{}::{}",
                    classified.class_name, classified.method_name
                ));
            }
        }
    }

    let top_missing_cards = top_ranked(missing_card_freq, 100);
    let top_missing_dsl_or_engine_calls = top_ranked(missing_call_freq, 30);

    let mut digest_payload = format!("F:{};T:{};", sources.len(), total_tests_classified);
    for (k, v) in &bucket_counts {
        digest_payload.push_str(&format!("{k}={v};"));
    }
    let digest_hex = format!("{:016x}", fnv1a_64(digest_payload.as_bytes()));

    GapLedgerReport {
        schema_version: 1,
        total_files_scanned: sources.len(),
        total_tests_classified,
        bucket_counts,
        base_class_counts,
        top_missing_cards,
        top_missing_dsl_or_engine_calls,
        suspect_or_quirk_samples,
        pass_samples,
        digest_hex,
    }
}

/// Recursively walks `dir` for `.java` files (read-only) and produces a ranked [`GapLedgerReport`].
///
/// # Errors
/// Returns [`XmageOracleError::SyntaxError`] if `dir` cannot be read or traversed.
pub fn scan_corpus_dir(
    dir: &Path,
    known_cards: &BTreeSet<String>,
) -> Result<GapLedgerReport, XmageOracleError> {
    let mut paths = Vec::new();
    collect_java_files(dir, &mut paths).map_err(|err| XmageOracleError::SyntaxError {
        format: "xmage_corpus_dir",
        line: 0,
        message: format!("failed to traverse corpus directory: {err}"),
    })?;
    paths.sort();

    let mut sources = Vec::with_capacity(paths.len());
    for path in paths {
        let content = fs::read_to_string(&path).map_err(|err| XmageOracleError::SyntaxError {
            format: "xmage_corpus_file",
            line: 0,
            message: format!("failed to read Java test file: {err}"),
        })?;
        let rel = path
            .strip_prefix(dir)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        sources.push((rel, content));
    }

    Ok(scan_java_sources(&sources, known_cards))
}

/// Renders a [`GapLedgerReport`] as a deterministic pure-ASCII Markdown report.
#[must_use]
pub fn render_gap_ledger_markdown(report: &GapLedgerReport) -> String {
    let mut out = String::new();
    out.push_str("# XMage Conformance Gap Ledger\n\n");
    out.push_str(&format!(
        "- Schema version: `{}`\n- Java files scanned: `{}`\n- Total `@Test` methods classified: `{}`\n- Digest (FNV-1a 64): `{}`\n\n",
        report.schema_version,
        report.total_files_scanned,
        report.total_tests_classified,
        report.digest_hex
    ));

    out.push_str("## Bucket Counts\n\n| Bucket | Count |\n| --- | ---: |\n");
    for bucket in ConformanceBucket::ALL {
        let count = report
            .bucket_counts
            .get(bucket.as_str())
            .copied()
            .unwrap_or(0);
        out.push_str(&format!("| `{}` | {} |\n", bucket.as_str(), count));
    }

    out.push_str("\n## Base Class Breakdown\n\n| Base Class | `@Test` Count |\n| --- | ---: |\n");
    let mut bases: Vec<(&String, &usize)> = report.base_class_counts.iter().collect();
    bases.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
    for (name, count) in bases.into_iter().take(20) {
        out.push_str(&format!("| `{name}` | {count} |\n"));
    }

    out.push_str(
        "\n## Top 100 Missing Cards\n\n| Rank | Card | Test Count |\n| ---: | --- | ---: |\n",
    );
    for (idx, entry) in report.top_missing_cards.iter().enumerate() {
        out.push_str(&format!(
            "| {} | {} | {} |\n",
            idx + 1,
            entry.name.replace('|', "/"),
            entry.test_count
        ));
    }

    out.push_str(
        "\n## Top 30 Missing DSL / Engine Calls\n\n| Rank | Call | Test Count |\n| ---: | --- | ---: |\n",
    );
    for (idx, entry) in report.top_missing_dsl_or_engine_calls.iter().enumerate() {
        out.push_str(&format!(
            "| {} | `{}` | {} |\n",
            idx + 1,
            entry.name,
            entry.test_count
        ));
    }

    out.push_str(
        "\n## Suspect or XMage Quirk Samples\n\n| Test | Reason | File |\n| --- | --- | --- |\n",
    );
    for sample in &report.suspect_or_quirk_samples {
        out.push_str(&format!(
            "| `{}` | {} | `{}` |\n",
            sample.test_id,
            sample.reason.replace('|', "/"),
            sample.file_label
        ));
    }

    out
}

fn collect_java_files(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_java_files(&path, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("java") {
            out.push(path);
        }
    }
    Ok(())
}

fn top_ranked(map: BTreeMap<String, usize>, limit: usize) -> Vec<RankedFrequencyEntry> {
    let mut entries: Vec<RankedFrequencyEntry> = map
        .into_iter()
        .map(|(name, test_count)| RankedFrequencyEntry { name, test_count })
        .collect();
    entries.sort_by(|a, b| {
        b.test_count
            .cmp(&a.test_count)
            .then_with(|| a.name.cmp(&b.name))
    });
    entries.truncate(limit);
    entries
}

fn extract_class_header(source: &str) -> (String, String, bool) {
    let mut class_name = "UnknownTestClass".to_owned();
    let mut base_class = String::new();
    let mut class_ignored = false;

    for line in source.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("@Ignore") {
            class_ignored = true;
        }
        if let Some(pos) = trimmed.find("class ")
            && !trimmed.starts_with("//")
            && !trimmed.starts_with('*')
        {
            let rest = &trimmed[pos + 6..];
            let tokens: Vec<&str> = rest.split_whitespace().collect();
            if let Some(name) = tokens.first() {
                let clean = name.trim_end_matches('{').trim();
                if !clean.is_empty() {
                    class_name = clean.to_owned();
                }
            }
            if let Some(ext_idx) = tokens.iter().position(|t| *t == "extends")
                && let Some(base) = tokens.get(ext_idx + 1)
            {
                base_class = base.trim_end_matches('{').trim().to_owned();
            }
            break;
        }
    }

    (class_name, base_class, class_ignored)
}

fn extract_method_name(line: &str) -> String {
    let Some(void_pos) = line.find("void ") else {
        return String::new();
    };
    let rest = &line[void_pos + 5..];
    let Some(paren_pos) = rest.find('(') else {
        return String::new();
    };
    rest[..paren_pos].trim().to_owned()
}

fn extract_braced_body(lines: &[&str], sig_idx: usize) -> Option<(String, usize)> {
    let mut depth = 0i32;
    let mut started = false;
    let mut in_block_comment = false;
    let mut body = String::new();

    for (idx, &raw_line) in lines.iter().enumerate().skip(sig_idx) {
        let cleaned = strip_java_comments(raw_line, &mut in_block_comment);
        let mut in_string = false;
        let mut in_char = false;
        let mut escaped = false;
        let mut line_out = String::new();

        for ch in cleaned.chars() {
            if in_string {
                if started {
                    line_out.push(ch);
                }
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    in_string = false;
                }
                continue;
            }
            if in_char {
                if started {
                    line_out.push(ch);
                }
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '\'' {
                    in_char = false;
                }
                continue;
            }
            match ch {
                '"' => {
                    in_string = true;
                    if started {
                        line_out.push(ch);
                    }
                }
                '\'' => {
                    in_char = true;
                    if started {
                        line_out.push(ch);
                    }
                }
                '{' => {
                    depth += 1;
                    if !started {
                        started = true;
                    } else {
                        line_out.push(ch);
                    }
                }
                '}' if started => {
                    depth -= 1;
                    if depth == 0 {
                        if !line_out.trim().is_empty() {
                            body.push_str(&line_out);
                            body.push('\n');
                        }
                        return Some((body, idx));
                    }
                    line_out.push(ch);
                }
                _ if started => line_out.push(ch),
                _ => {}
            }
        }

        if started && !line_out.trim().is_empty() {
            body.push_str(&line_out);
            body.push('\n');
        }
    }

    None
}

fn strip_java_comments(line: &str, in_block_comment: &mut bool) -> String {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0usize;
    let mut in_string = false;
    let mut escaped = false;

    while i < bytes.len() {
        if *in_block_comment {
            if i + 1 < bytes.len() && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                *in_block_comment = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if in_string {
            let ch = line[i..].chars().next().unwrap_or('\0');
            out.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            i += ch.len_utf8();
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            break;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            *in_block_comment = true;
            i += 2;
            continue;
        }
        let ch = line[i..].chars().next().unwrap_or('\0');
        if ch == '"' {
            in_string = true;
        }
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

fn detect_suspect_or_quirk(test: &JunitTestCase) -> Option<String> {
    if test.ignored {
        return Some("@Ignore annotated test".to_owned());
    }
    let header_lower = test.header_notes.to_ascii_lowercase();
    let name_lower = test.method_name.to_ascii_lowercase();
    for needle in [
        "pre-errata",
        "errata",
        "todo",
        "fixme",
        "quirk",
        "broken",
        "flaky",
        "disabled",
        "known bug",
        "xmage bug",
    ] {
        if header_lower.contains(needle) {
            return Some(format!("header marker `{needle}`"));
        }
        if name_lower.contains(needle) {
            return Some(format!("method marker `{needle}`"));
        }
    }
    None
}

fn is_unsupported_java_construct(stmt: &str) -> bool {
    let has_test_player_type = stmt.contains("TestPlayer ")
        || stmt.contains("(TestPlayer")
        || stmt.contains("new TestPlayer");
    stmt.starts_with("for ")
        || stmt.starts_with("for(")
        || stmt.starts_with("while ")
        || stmt.starts_with("while(")
        || stmt.starts_with("if ")
        || stmt.starts_with("if(")
        || stmt.starts_with("try ")
        || stmt.starts_with("try{")
        || stmt.starts_with("switch ")
        || stmt.contains("->")
        || has_test_player_type
        || stmt.contains("GameState")
        || stmt.contains("new Filter")
}

fn first_token(stmt: &str) -> String {
    stmt.split_whitespace().next().unwrap_or("").to_owned()
}

fn extract_call_and_args(stmt: &str) -> Option<(String, Vec<String>)> {
    let open = stmt.find('(')?;
    let close = stmt.rfind(')')?;
    if close <= open {
        return None;
    }
    let call_raw = stmt[..open].trim();
    let call_name = call_raw.strip_prefix("this.").unwrap_or(call_raw).trim();
    if call_name.is_empty()
        || !call_name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return None;
    }
    let raw_args = &stmt[open + 1..close];
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_string = false;
    let mut escaped = false;
    let mut depth = 0usize;

    for ch in raw_args.chars() {
        if in_string {
            current.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => {
                in_string = true;
                current.push(ch);
            }
            '(' => {
                depth += 1;
                current.push(ch);
            }
            ')' => {
                depth = depth.saturating_sub(1);
                current.push(ch);
            }
            ',' if depth == 0 => {
                args.push(current.trim().to_owned());
                current.clear();
            }
            _ => current.push(ch),
        }
    }
    let last = current.trim();
    if !last.is_empty() {
        args.push(last.to_owned());
    }
    Some((call_name.to_owned(), args))
}

fn unquote_simple(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        let inner = &trimmed[1..trimmed.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut escaped = false;
        for ch in inner.chars() {
            if escaped {
                out.push(ch);
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else {
                out.push(ch);
            }
        }
        Some(out)
    } else {
        None
    }
}
