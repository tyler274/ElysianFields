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
        "a killer among us",
        "a little chat",
        "a.i.m. bot",
        "aang, airbending master",
        "aang, swift savior",
        "aarakocra sneak",
        "aatchik, emerald radian",
        "abaddon the despoiler",
        "abandon hope",
        "abandoned sarcophagus",
        "abattoir ghoul",
        "abbey griffin",
        "aberrant manawurm",
        "aberrant researcher",
        "abnormal endurance",
        "aboleth spawn",
        "abolish",
        "abomination",
        "abrade",
        "abrupt decay",
        "absolute grace",
        "absolute law",
        "absolute virtue",
        "absorb",
        "absorb identity",
        "absorb vis",
        "absorbing man",
        "abstruse appropriation",
        "abuelo's awakening",
        "abuelo, ancestral echo",
        "abuna acolyte",
        "abundance",
        "abundant growth",
        "abyssal gatekeeper",
        "abyssal hunter",
        "abzan banner",
        "abzan beastmaster",
        "academy drake",
        "academy loremaster",
        "academy manufactor",
        "academy rector",
        "academy researchers",
        "academy ruins",
        "accelerated mutation",
        "access denied",
        "accorder's shield",
        "accursed centaur",
        "accursed horde",
        "accursed witch",
        "ace's baseball bat",
        "acid web spider",
        "acidic slime",
        "aclazotz, deepest betrayal",
        "acolyte of bahamut",
        "acolyte of xathrid",
        "acorn catapult",
        "acorn harvest",
        "acquire",
        "acrobatic cheerleader",
        "acrobatic leap",
        "act of aggression",
        "act of authority",
        "act of heroism",
        "act of treason",
        "activated sleeper",
        "ad nauseam",
        "adaptive automaton",
        "adaptive shimmerer",
        "adaptive snapjaw",
        "adarkar sentinel",
        "adarkar valkyrie",
        "adarkar wastes",
        "adelbert steiner",
        "adeline, resplendent cathar",
        "adherent of hope",
        "admiral beckett brass",
        "adorned pouncer",
        "adrestia",
        "adriana, captain of the guard",
        "adric, mathematical genius",
        "adult gold dragon",
        "advent of the wurm",
        "adverse conditions",
        "aegar, the freezing flame",
        "aegis angel",
        "aegis automaton",
        "aegis of the gods",
        "aegis turtle",
        "aeolipile",
        "aeon engine",
        "aerathi berserker",
        "aerial doombot",
        "aerial maneuver",
        "aerial modification",
        "aerial responder",
        "aerial surveyor",
        "aerial volley",
        "aerie bowmasters",
        "aerie ouphes",
        "aesi, tyrant of gyre strait",
        "aesthir glider",
        "aether figment",
        "aether gust",
        "aether helix",
        "aether herder",
        "aether mutation",
        "aether snap",
        "aether spellbomb",
        "aether tradewinds",
        "aether tunnel",
        "aether vial",
        "aetherflame wall",
        "aetherize",
        "aetherplasm",
        "aethersnatch",
        "aetherspouts",
        "aethertide whale",
        "aetherwind basker",
        "aetherwing, golden-scale flagship",
        "aetherworks marvel",
        "aettir and priwen",
        "aeve, progenitor ooze",
        "affa protector",
        "afflicted deserter",
        "afterlife",
        "agadeem's awakening",
        "agadeem, the undercrypt",
        "agate-blade assassin",
        "agatha's soul cauldron",
        "ageless entity",
        "ageless guardian",
        "agent maria hill",
        "agent of atlas",
        "agent of horizons",
        "agent of masks",
        "agent of stromgald",
        "agent of treachery",
        "agent's toolkit",
        "aggravate",
        "aggravated assault",
        "aggressive mammoth",
        "aggressive mining",
        "aggressive urge",
        "agility",
        "agonasaur rex",
        "agonizing demise",
        "agonizing syphon",
        "agoraphobia",
        "agrus kos, eternal soldier",
        "ainok tracker",
        "air elemental",
        "air marshal",
        "air-cult elemental",
        "airbender's reversal",
        "airbending lesson",
        "airtight alibi",
        "ajani goldmane",
        "ajani vengeant",
        "ajani's aid",
        "ajani's last stand",
        "ajani's mantra",
        "ajani's pridemate",
        "ajani's sunstriker",
        "ajani's welcome",
        "ajani, adversary of tyrants",
        "ajani, caller of the pride",
        "ajani, inspiring leader",
        "ajani, mentor of heroes",
        "ajani, the greathearted",
        "akiri, line-slinger",
        "akki blizzard-herder",
        "akki drillmaster",
        "akki lavarunner",
        "akoum teeth",
        "akoum warrior",
        "akroan conscriptor",
        "akroan crusader",
        "akroan jailer",
        "akroan skyguard",
        "akroma's devoted",
        "akroma's vengeance",
        "akroma's will",
        "akroma, angel of fury",
        "akroma, angel of wrath",
        "akroma, vision of ixidor",
        "akron legionnaire",
        "al-abara's carpet",
        "alabaster kirin",
        "alabaster mage",
        "alaborn grenadier",
        "alaborn trooper",
        "aladdin's lamp",
        "alandra, sky dreamer",
        "alania's pathmaker",
        "alania, divergent storm",
        "alchemist's apprentice",
        "alchemist's gift",
        "alchemist's greeting",
        "alchemist's refuge",
        "alchor's tomb",
        "alela, cunning conqueror",
        "alena, kessig trapper",
        "alesha, who smiles at death",
        "alex wilder, runaway",
        "alexi's cloak",
        "alhammarret, high arbiter",
        "ali from cairo",
        "alibou, ancient witness",
        "alien symbiosis",
        "alive // well",
        "all will be one",
        "allay",
        "alley strangler",
        "allied assault",
        "allied reinforcements",
        "alloy myr",
        "alluring siren",
        "alluring suitor",
        "almighty brushwagg",
        "alms",
        "alms beast",
        "alms collector",
        "alms of the vein",
        "alpha authority",
        "alpha brawl",
        "alpha myr",
        "alpha tyrranax",
        "alpharael, stonechosen",
        "alpine grizzly",
        "alpine houndmaster",
        "alpine meadow",
        "alpine moon",
        "alpine watchdog",
        "alrund, god of the cosmos",
        "altar of dementia",
        "altar of the lost",
        "altar of the wretched",
        "altar's light",
        "altar's reap",
        "altered ego",
        "aluren",
        "always watching",
        "amaranthine wall",
        "amazing spider-man",
        "ambitious augmenter",
        "ambush commander",
        "ambush viper",
        "aminatou's augury",
        "aminatou, the fateshifter",
        "aminatou, veil piercer",
        "ammit eternal",
        "amnesia",
        "amoeboid changeling",
        "amok",
        "amorphous axe",
        "amped raptor",
        "amphin cutthroat",
        "amulet of kroog",
        "amy pond",
        "amzu, swarm's hunger",
        "an-havva constable",
        "ana disciple",
        "anaba bodyguard",
        "anaba shaman",
        "anaconda",
        "anafenza, the foremost",
        "anarchy",
        "anavolver",
        "ancestral mask",
        "ancestral recall",
        "ancestral vengeance",
        "ancestral vision",
        "ancient adamantoise",
        "ancient amphitheater",
        "ancient brontodon",
        "ancient bronze dragon",
        "ancient carp",
        "ancient crab",
        "ancient den",
        "ancient excavation",
        "ancient greenwarden",
        "ancient grudge",
        "ancient hellkite",
        "ancient imperiosaur",
        "ancient kavu",
        "ancient lumberknot",
        "ancient of the equinox",
        "ancient silverback",
        "ancient stone idol",
        "ancient tomb",
        "angel",
        "angel of condemnation",
        "angel of deliverance",
        "angel of destiny",
        "angel of invention",
        "angel of jubilation",
        "angel of light",
        "angel of mercy",
        "angel of sanctions",
        "angel of serenity",
        "angel of the god-pharaoh",
        "angel of vitality",
        "angel's feather",
        "angel's grace",
        "angel's herald",
        "angel's mercy",
        "angel's tomb",
        "angelfire crusader",
        "angelic ascension",
        "angelic benediction",
        "angelic blessing",
        "angelic chorus",
        "angelic cub",
        "angelic destiny",
        "angelic edict",
        "angelic enforcer",
        "angelic gift",
        "angelic protector",
        "angelic purge",
        "angelic renewal",
        "angelic wall",
        "angrath's marauders",
        "angrath, captain of chaos",
        "angrath, minotaur pirate",
        "anguished unmaking",
        "anhelo, the painter",
        "anikthea, hand of erebos",
        "animal sanctuary",
        "animar, soul of elements",
        "animate artifact",
        "animate dead",
        "animate land",
        "animation module",
        "animus of night's reach",
        "anje falkenrath",
        "ankh of mishra",
        "ankle biter",
        "annex",
        "anodet lurker",
        "anointed chorister",
        "anointed procession",
        "anointer of champions",
        "anointer priest",
        "anrakyr the traveller",
        "anthem of champions",
        "anurid barkripper",
        "anvilwrought raptor",
        "apex altisaur",
        "apex devastator",
        "apex hawks",
        "apex observatory",
        "aphetto alchemist",
        "apocalypse",
        "apocalypse hydra",
        "apostle of purifying light",
        "apostle's blessing",
        "appetite for the unnatural",
        "apple of eden, isu relic",
        "apprentice necromancer",
        "approach of the second sun",
        "aquamorph entity",
        "aquitect's will",
        "arachne, psionic weaver",
        "arachnoform",
        "arachnus spinner",
        "arachnus web",
        "aradara express",
        "arashin cleric",
        "araumi of the dead tide",
        "arbiter of knollridge",
        "arbiter of the ideal",
        "arbor armament",
        "arbor elf",
        "arboreal grazer",
        "arboretum elemental",
        "arc lightning",
        "arc trail",
        "arcade gannon",
        "arcades, the strategist",
        "arcane adaptation",
        "arcane denial",
        "arcane encyclopedia",
        "arcane flight",
        "arcane melee",
        "arcane signet",
        "arcanis the omnipotent",
        "arcanum wings",
        "arcbound bruiser",
        "arcbound fiend",
        "arcbound hybrid",
        "arcbound javelineer",
        "arcbound lancer",
        "arcbound ravager",
        "arcbound slasher",
        "arcbound worker",
        "archaeomancer's map",
        "archangel avacyn",
        "archangel of thune",
        "archangel of tithes",
        "archangel's light",
        "archelos, lagoon mystic",
        "archetype of courage",
        "archetype of imagination",
        "archfiend of depravity",
        "archfiend of despair",
        "archfiend of ifnir",
        "archfiend of spite",
        "archfiend's vessel",
        "archive trap",
        "archivist",
        "archmage ascension",
        "archmage of echoes",
        "archnemesis",
        "archon of absolution",
        "archpriest of iona",
        "arco-flagellant",
        "arctic merfolk",
        "arctic treeline",
        "arcum's astrolabe",
        "ardent elementalist",
        "ardent plea",
        "ardent soldier",
        "ardenvale tactician",
        "arena of glory",
        "argent dais",
        "argent mutation",
        "argoth, sanctum of nature",
        "argothian enchantress",
        "arguel's blood fast",
        "arid mesa",
        "arlinn kord",
        "arm with aether",
        "armadillo cloak",
        "armageddon",
        "armed",
        "armed // dangerous",
        "armed assailant",
        "armillary sphere",
        "armix, filigree thrasher",
        "armored cancrix",
        "armored transport",
        "armored warhorse",
        "armored wolf-rider",
        "armory automaton",
        "armory mice",
        "arrest",
        "arrogant bloodlord",
        "arrogant poet",
        "arrogant vampire",
        "arrogant wurm",
        "arrow storm",
        "artful takedown",
        "artifact mutation",
        "artifact possession",
        "artisan of forms",
        "arwen undomiel",
        "arwen, weaver of hope",
        "asceticism",
        "ash barrens",
        "ash, party crasher",
        "ashaya's enduring bond",
        "ashaya, soul of the wild",
        "ashaya, the awoken world",
        "ashcloud phoenix",
        "ashcoat bear",
        "ashen rider",
        "ashen-skin zubera",
        "ashenmoor liege",
        "ashiok's skulker",
        "ashiok, nightmare muse",
        "ashiok, nightmare weaver",
        "ashiok, sculptor of fears",
        "ashiok, wicked manipulator",
        "ashling the pilgrim",
        "ashling, the limitless",
        "ashmouth blade",
        "ashnod the uncaring",
        "ashnod's altar",
        "asmodeus the archfiend",
        "asmoranomardicadaistinaculdacar",
        "aspect of manticore",
        "aspiring champion",
        "assault griffin",
        "assault suit",
        "assemble the players",
        "assimilate the wounded",
        "assimilation aegis",
        "assimilation assessor",
        "assisted construct",
        "assisted growth",
        "assisted procession",
        "assisted superion",
        "astarion's thirst",
        "astarion, the decadent",
        "astartes warrior",
        "astral cornucopia",
        "astral drift",
        "astral slide",
        "astrid peth",
        "asylum visitor",
        "atalya, samite master",
        "atarka efreet",
        "atarka monument",
        "athreos, god of passage",
        "athreos, shroud-veiled",
        "atog",
        "atogatog",
        "atraxa's skitterfang",
        "atraxa, grand unifier",
        "atraxa, praetors' voice",
        "attended knight",
        "attended socialite",
        "attentive sunscribe",
        "auditore ambush",
        "augmenter pugilist",
        "augmenting automaton",
        "augur il-vec",
        "augur of bolas",
        "augury raven",
        "augusta, dean of order",
        "auntie's snitch",
        "aura finesse",
        "aura graft",
        "aura mutation",
        "auramancer",
        "auratouched mage",
        "aurelia's fury",
        "auriok champion",
        "auriok glaivemaster",
        "auriok steelshaper",
        "auriok windwalker",
        "aurora shifter",
        "autochthon wurm",
        "autumn's veil",
        "autumnal gloom",
        "avacyn",
        "avacyn's collar",
        "avacyn's judgment",
        "avacyn, angel of hope",
        "avacyn, the purifier",
        "avalanche of sector 7",
        "avalanche riders",
        "avaricious dragon",
        "avatar",
        "avatar aang",
        "avatar enthusiasts",
        "avatar of will",
        "avatar of woe",
        "aven envoy",
        "aven gagglemaster",
        "aven interrupter",
        "aven reedstalker",
        "aven riftwatcher",
        "aven skirmisher",
        "aven squire",
        "aven trailblazer",
        "aven trooper",
        "avenge",
        "avian changeling",
        "avian oddity",
        "awaken the sky tyrant",
        "awaken the woods",
        "awakening of vitu-ghazi",
        "awakening zone",
        "awoken horror",
        "axebane beast",
        "axebane ferox",
        "axebane stag",
        "axegrinder giant",
        "ayara, furnace queen",
        "ayara, widow of the realm",
        "ayli, eternal pilgrim",
        "azcanta, the sunken ruin",
        "azog, moria's ruin",
        "azor, the lawbringer",
        "azorius aethermage",
        "azorius first-wing",
        "azorius guildgate",
        "azorius herald",
        "azure drake",
        "azusa's many journeys",
        "azusa, lost but seeking",
        "baba lysaga, night witch",
        "back from the brink",
        "backslide",
        "bad deal",
        "bad moon",
        "badgermole cub",
        "badlands",
        "baeloth barrityl, entertainer",
        "baithook angler",
        "bala ged recovery",
        "balamb garden, seed academy",
        "balamb t-rexaur",
        "balance",
        "balancing act",
        "balduvian bears",
        "balduvian warlord",
        "baleful mastery",
        "baleful strix",
        "ball lightning",
        "ballad of the black flag",
        "ballot broker",
        "ballroom brawlers",
        "baloth prime",
        "baloth pup",
        "balthor the defiled",
        "banana",
        "band together",
        "bandage",
        "bane alley blackguard",
        "bane alley broker",
        "bane of progress",
        "baneblade scoundrel",
        "banefire",
        "banehound",
        "baneslayer angel",
        "banewasp affliction",
        "banewhip punisher",
        "banisher priest",
        "banishing light",
        "banishment",
        "banishment decree",
        "banners raised",
        "banon, the returners' leader",
        "barad-dur",
        "baral, chief of compliance",
        "barbara wright",
        "barbarian class",
        "barbarian horde",
        "barbed battlegear",
        "barbed lightning",
        "barbtooth wurm",
        "bargaining table",
        "barkchannel pathway",
        "barkhide mauler",
        "barkhide troll",
        "barkshell blessing",
        "barktooth warbeard",
        "barkweave crusher",
        "baron helmut zemo",
        "barony vampire",
        "barrage tyrant",
        "barrin, master wizard",
        "barrin, tolarian archmage",
        "barroom brawl",
        "barrowgoyf",
        "barter in blood",
        "bartered cow",
        "baru, wurmspeaker",
        "basalt monolith",
        "basilica stalker",
        "basilisk collar",
        "basking rootwalla",
        "basri ket",
        "basri's acolyte",
        "basri's aegis",
        "basri's lieutenant",
        "basri's solidarity",
        "basri, devoted paladin",
        "bassara tower archer",
        "bastion inventor",
        "bat",
        "bathe in dragonfire",
        "battering krasis",
        "battering sliver",
        "batterskull",
        "battle angels of tyr",
        "battle at the helvault",
        "battle mammoth",
        "battle mastery",
        "battle screech",
        "battle sliver",
        "battle strain",
        "battle-mad ronin",
        "battlefield butcher",
        "battlefield forge",
        "battlefield thaumaturge",
        "battlegate mimic",
        "battlegrowth",
        "battlemage's bracers",
        "battletide alchemist",
        "battlewise hoplite",
        "batwing brume",
        "bayou",
        "bazaar of baghdad",
        "beacon of immortality",
        "beacon of unrest",
        "beamsplitter mage",
        "bear",
        "bear cub",
        "bear trap",
        "bear umbra",
        "bearer of the heavens",
        "beast",
        "beast attack",
        "beast within",
        "beast, erudite aerialist",
        "beastbond outcaster",
        "beastcaller savant",
        "beck // call",
        "become brutes",
        "become immense",
        "befuddle",
        "beguiler of wills",
        "behemoth sledge",
        "behind the scenes",
        "behold the multiverse",
        "bell borca, spectral sergeant",
        "belligerent brontodon",
        "belligerent guest",
        "belligerent hatchling",
        "bello, bard of the brambles",
        "bellowing aegisaur",
        "bellowing bruiser",
        "bellows lizard",
        "beloved chaplain",
        "belt of giant strength",
        "benalish infantry",
        "benalish knight",
        "benalish marshal",
        "beneath the sands",
        "benevolent bodyguard",
        "benevolent river spirit",
        "benthic explorers",
        "berg strider",
        "berserkers of blood ridge",
        "berserkers' onslaught",
        "beseech the mirror",
        "beseech the queen",
        "bess, soul nourisher",
        "bestial menace",
        "beta ray bill",
        "betor, ancestor's voice",
        "biblioplex tomekeeper",
        "bident of thassa",
        "bifur, melodic rider",
        "big score",
        "bilbo, luckwearer",
        "bilbo, thief in the night",
        "bile blight",
        "bile urchin",
        "bilious skulldweller",
        "bill ferny, bree swindler",
        "bill potts",
        "bind the monster",
        "binding agony",
        "binding mummy",
        "biolume egg",
        "biolume serpent",
        "biomass mutation",
        "biophagus",
        "biorganic carapace",
        "bioshift",
        "biotransference",
        "biovisionary",
        "birchlore rangers",
        "bird",
        "bird soldier",
        "birds of paradise",
        "birgi, god of storytelling",
        "birthday escape",
        "birthing hulk",
        "birthing ritual",
        "bite down",
        "bite down on crime",
        "bitterblade warrior",
        "bitterblossom",
        "bitterheart witch",
        "black cat",
        "black cat, cunning thief",
        "black knight",
        "black lotus",
        "black market",
        "black sun's twilight",
        "black sun's zenith",
        "black vise",
        "blackblade reforged",
        "blackbloom bog",
        "blackbloom rogue",
        "blackcleave cliffs",
        "blackcleave goblin",
        "blade historian",
        "blade of selves",
        "blade splicer",
        "bladebrand",
        "bladegriff prototype",
        "bladehold war-whip",
        "bladewheel chariot",
        "bladewing's thrall",
        "blanchwood armor",
        "blanchwood treefolk",
        "blasphemous act",
        "blast zone",
        "blast-furnace hellkite",
        "blaster, combat dj",
        "blaster, morale booster",
        "blastfire bolt",
        "blastoderm",
        "blatant thievery",
        "blaze",
        "blazing archon",
        "blazing firesinger",
        "blazing hope",
        "blazing specter",
        "blazing sunsteel",
        "blazing torch",
        "bleeding effect",
        "blessed breath",
        "blessings of nature",
        "blight mamba",
        "blightbeetle",
        "blighted agent",
        "blightsteel colossus",
        "blightwing bandit",
        "blind hunter",
        "blind with anger",
        "blinding souleater",
        "blinking spirit",
        "blinkmoth infusion",
        "blinkmoth nexus",
        "blinkmoth urn",
        "blisterpod",
        "blisterstick shaman",
        "blitz automaton",
        "blizzard specter",
        "bloated toad",
        "bloatfly swarm",
        "blood",
        "blood artist",
        "blood aspirant",
        "blood bairn",
        "blood crypt",
        "blood cultist",
        "blood moon",
        "blood pact",
        "blood pet",
        "blood researcher",
        "blood scrivener",
        "blood sun",
        "blood tithe",
        "blood tyrant",
        "bloodbond march",
        "bloodbraid elf",
        "bloodbriar",
        "bloodchief ascension",
        "bloodcrazed goblin",
        "bloodfell caves",
        "bloodflow connoisseur",
        "bloodforged battle-axe",
        "bloodghast",
        "bloodgift demon",
        "bloodhusk ritualist",
        "bloodied ghost",
        "bloodletter of aclazotz",
        "bloodline keeper",
        "bloodline recollector",
        "bloodlord of vaasgoth",
        "bloodmark mentor",
        "bloodrage vampire",
        "bloodscent",
        "bloodthirsty blade",
        "bloodthrone vampire",
        "bloom hulk",
        "bloom tender",
        "blooming blast",
        "bloomvine regent",
        "blossoming calm",
        "blow off steam",
        "blue sun's zenith",
        "blue, loyal raptor",
        "blur",
        "blur sliver",
        "blustersquall",
        "boar",
        "body double",
        "bog imp",
        "bog raiders",
        "bog wraith",
        "bogardan hellkite",
        "boggart brute",
        "boggart ram-gang",
        "boggart shenanigans",
        "bogstomper",
        "bohn, beguiling balladeer",
        "boil",
        "boiling rock rioter",
        "bojuka bog",
        "bolas's citadel",
        "bolg of the north",
        "bolg's company",
        "bolt bend",
        "bolt hound",
        "bolt of keranos",
        "boltbender",
        "boltwave",
        "bombard",
        "bond beetle",
        "bond of agony",
        "bond of discipline",
        "bond of revival",
        "bonded construct",
        "bone mask",
        "bone pit brute",
        "bone saw",
        "bone splinters",
        "bonebreaker giant",
        "boneclad necromancer",
        "bonecrusher giant",
        "bonesplitter",
        "boneyard aberration",
        "boneyard lurker",
        "boneyard wurm",
        "bontu the glorified",
        "bontu's last reckoning",
        "bonus round",
        "boo",
        "book of rass",
        "boom // bust",
        "boom scholar",
        "boomerang",
        "boon reflection",
        "boon satyr",
        "boonweaver giant",
        "borderland minotaur",
        "boreal druid",
        "boreal elemental",
        "boreal outrider",
        "borg",
        "borg cube",
        "borg queen, perfection manifest",
        "boromir, warden of the tower",
        "boros charm",
        "boros guildgate",
        "boros guildmage",
        "boros reckoner",
        "boros recruit",
        "boros strike-captain",
        "borrowed hostility",
        "boseiju, who shelters all",
        "bottle gnomes",
        "bottle golems",
        "bottomless pool",
        "bottomless pool // locker room",
        "bottomless vault",
        "boulder rush",
        "boulderbranch golem",
        "boulderfall",
        "boulderloft pathway",
        "bound // determined",
        "bounty of the deep",
        "bow of nylea",
        "bower passage",
        "box of free-range goblins",
        "brago's representative",
        "brago, king eternal",
        "braidwood cup",
        "brain in a jar",
        "brain maggot",
        "brain pry",
        "braingeyser",
        "brainstealer dragon",
        "brainstorm",
        "brainwash",
        "bramble elemental",
        "bramble familiar",
        "bramblewood paragon",
        "branching evolution",
        "branchloft pathway",
        "brash taunter",
        "brave brawler",
        "brave the sands",
        "brazen borrower",
        "brazen dwarf",
        "break open",
        "breaker of armies",
        "breaking // entering",
        "breaking of the fellowship",
        "breath of fury",
        "breath of life",
        "breathkeeper seraph",
        "breathless knight",
        "breeding pool",
        "breena, the demagogue",
        "brenard, ginger sculptor",
        "briar hydra",
        "briarbridge patrol",
        "bribery",
        "bridge from below",
        "brightclimb pathway",
        "brilliant plan",
        "brimstone dragon",
        "brimstone vandal",
        "brindle boar",
        "brine comber",
        "brine elemental",
        "brineborn cutthroat",
        "brinebound gift",
        "bringer of the black dawn",
        "brion stoutarm",
        "brisela, voice of nightmares",
        "bristling hydra",
        "broken wings",
        "brokers initiate",
        "brokkos, apex of forever",
        "brontotherium",
        "bronze bombshell",
        "bronze sable",
        "bronze satyr",
        "bronze sword",
        "bronzehide lion",
        "bronzeplate boar",
        "brood of cockroaches",
        "brood sliver",
        "brood weaver",
        "brothers of fire",
        "bruce banner",
        "bruenor battlehammer",
        "bruna, light of alabaster",
        "bruna, the fading light",
        "brushland",
        "brutal cathar",
        "brutal expulsion",
        "bubble matrix",
        "bubble snare",
        "bull-rush bruiser",
        "bump in the night",
        "burdened stoneback",
        "bureau headmaster",
        "burgeoning",
        "buried alive",
        "burlfist oak",
        "burn bright",
        "burn down the house",
        "burn trail",
        "burning earth",
        "burning sun's avatar",
        "burning-tree shaman",
        "burrenton forge-tender",
        "burst lightning",
        "burst of energy",
        "burst of strength",
        "butcher ghoul",
        "bygone colossus",
        "c.a.m.p.",
        "cabal coffers",
        "cabal evangel",
        "cabal therapist",
        "cabal therapy",
        "cackling counterpart",
        "cadaverous bloom",
        "cadric, soul kindler",
        "caelorna, coral tyrant",
        "caged sun",
        "caged zombie",
        "cairn wanderer",
        "calciform pools",
        "caldaia guardian",
        "call in a professional",
        "call of the conclave",
        "call of the death-dweller",
        "call of the herd",
        "call of the ring",
        "call the cavalry",
        "call the scions",
        "call to mind",
        "caller of the hunt",
        "caller of the pack",
        "callous oppressor",
        "camel",
        "camellia, the seedmiser",
        "campfire",
        "campus renovation",
        "cancel",
        "candelabra of tawnos",
        "candlestick",
        "canopy cover",
        "canopy gorger",
        "canopy spider",
        "canopy stalker",
        "canopy vista",
        "canyon lurkers",
        "canyon minotaur",
        "capricopian",
        "captain benjamin sisko",
        "captain of the mists",
        "captain's call",
        "captain's claws",
        "captivating vampire",
        "captive audience",
        "captive flame",
        "capture sphere",
        "captured by the consulate",
        "carapace",
        "caravan hurda",
        "carnage gladiator",
        "carnage tyrant",
        "carnage, crimson chaos",
        "carnival // carnage",
        "carnivore",
        "carnivorous moss-beast",
        "carnivorous plant",
        "carnophage",
        "carrion feeder",
        "carrion grub",
        "carrion screecher",
        "carrot cake",
        "cartel aristocrat",
        "carth the lion",
        "cartouche of strength",
        "cascading cataracts",
        "case of the burning masks",
        "case of the crimson pulse",
        "case of the gorgon's kiss",
        "case of the locked hothouse",
        "casey & raph, hotheads",
        "cass, hand of vengeance",
        "cast through time",
        "castle ardenvale",
        "castle garenbrig",
        "castle sengir",
        "cat",
        "cat bird",
        "cat burglar",
        "cataclysmic prospecting",
        "catacomb crocodile",
        "catacomb slug",
        "catalog",
        "catalyst elemental",
        "catalyst stone",
        "catch // release",
        "cathartic reunion",
        "cathedral membrane",
        "cathedral sanctifier",
        "cauldron dance",
        "cauldron familiar",
        "cauldron haze",
        "cauldron of essence",
        "cauldron of souls",
        "cautious survivor",
        "cavern of souls",
        "cavern-hoard dragon",
        "caverns of despair",
        "caves of koilos",
        "ceaseless searblades",
        "celebrity fencer",
        "celestial dawn",
        "celestial enforcer",
        "celestial purge",
        "cemetery illuminator",
        "cemetery recruitment",
        "centaur",
        "centaur courser",
        "cerodon yearling",
        "cerulean wisps",
        "chain of vapor",
        "chainbreaker",
        "chainer, nightmare adept",
        "chainsaw",
        "chalice of life",
        "chalice of the void",
        "challenger troll",
        "chameleon colossus",
        "champion of lambholt",
        "champion of the parish",
        "champion of the perished",
        "champion of wits",
        "champion's drake",
        "champions of the perfect",
        "chance-met elves",
        "chandra ablaze",
        "chandra nalaar",
        "chandra's embercat",
        "chandra's fury",
        "chandra's incinerator",
        "chandra's magmutt",
        "chandra's outrage",
        "chandra's phoenix",
        "chandra's pyreling",
        "chandra's spitfire",
        "chandra, acolyte of flame",
        "chandra, awakened inferno",
        "chandra, dressed to kill",
        "chandra, fire artisan",
        "chandra, flame's fury",
        "chandra, flamecaller",
        "chandra, novice pyromancer",
        "chandra, pyromaster",
        "chandra, torch of defiance",
        "change of fortune",
        "change of plans",
        "changeling outcast",
        "chani, blade of sietch tabr",
        "channeled dragonfire",
        "channeler initiate",
        "chaos dragon",
        "chaos maw",
        "chaos spewer",
        "chaos wand",
        "chaoslace",
        "chaplain's blessing",
        "char",
        "charcoal diamond",
        "charge",
        "charging binox",
        "charismatic conqueror",
        "charmed griffin",
        "charmed pendant",
        "charming prince",
        "charring bite",
        "chasm skulker",
        "chatter of the squirrel",
        "chatterfang, squirrel general",
        "cheering crowd",
        "chemister's insight",
        "cherubael",
        "chief engineer",
        "chief of the foundry",
        "child of alara",
        "child of night",
        "children of korlis",
        "chimeric idol",
        "chimeric mass",
        "chimeric staff",
        "chiss-goria, forge tyrant",
        "chittering host",
        "chlorophant",
        "cho-arrim alchemist",
        "cho-arrim legate",
        "cho-manno's blessing",
        "cho-manno, revolutionary",
        "chop down",
        "chorus of the conclave",
        "chromanticore",
        "chromatic lantern",
        "chromatic orrery",
        "chromatic star",
        "chrome mox",
        "chrome prowler",
        "chrome replicator",
        "chrome steed",
        "chronozoa",
        "cinder cloud",
        "cinder elemental",
        "cinder pyromancer",
        "cinderclasm",
        "circle of affliction",
        "circuitous route",
        "citadel of pain",
        "citanul druid",
        "citizen",
        "city in a bottle",
        "city of brass",
        "city on fire",
        "civic saber",
        "civilized scholar",
        "clara oswald",
        "claustrophobia",
        "claws of gix",
        "cleansing screech",
        "clear",
        "clear a path",
        "clement, the worrywort",
        "clergy of the holy nimbus",
        "cleric",
        "cleric of the forward order",
        "clever impersonator",
        "clifftop retreat",
        "cling to dust",
        "clinging mists",
        "clive, ifrit's dominant",
        "cloak and dagger",
        "cloak of feathers",
        "cloaked siren",
        "cloakwood swarmkeeper",
        "clone",
        "cloud cover",
        "cloud key",
        "cloud, midgar mercenary",
        "cloudfin raptor",
        "cloudform",
        "cloudpost",
        "cloudshift",
        "clue",
        "clutch of currents",
        "clutch of undeath",
        "coal golem",
        "coastline marauders",
        "coat of arms",
        "coat with venom",
        "cobblebrute",
        "cobbled wings",
        "cobra trap",
        "codespell cleric",
        "codex shredder",
        "codsworth, handy helper",
        "coercion",
        "coffin purge",
        "coiled tinviper",
        "coiling oracle",
        "coiling woodworm",
        "collapsing borders",
        "collected company",
        "collective brutality",
        "collective defiance",
        "collective effort",
        "collective restraint",
        "collector ouphe",
        "colossadactyl",
        "colossal dreadmaw",
        "colossal plow",
        "colossapede",
        "combat calligrapher",
        "combat celebrant",
        "combo attack",
        "combust",
        "come back wrong",
        "comet, stellar pup",
        "command the storm",
        "command tower",
        "commander's plate",
        "commander's sphere",
        "common bond",
        "communal brewing",
        "commune with lava",
        "companion",
        "composite golem",
        "concealed weapon",
        "conceited witch",
        "concentrate",
        "conclave mentor",
        "conclave sledge-captain",
        "concordant crossroads",
        "condemn",
        "condescend",
        "conduit of ruin",
        "conduit of worlds",
        "cone of flame",
        "confiscate",
        "conflagrate",
        "conjurer's ban",
        "conjurer's closet",
        "consecrate land",
        "consecrated sphinx",
        "consider",
        "consign to memory",
        "conspicuous snoop",
        "conspiracy",
        "conspiracy theorist",
        "conspiracy unraveler",
        "construct",
        "consume spirit",
        "consuming aetherborn",
        "contagion",
        "contagion engine",
        "containment membrane",
        "containment priest",
        "contamination",
        "contentious plan",
        "contest of claws",
        "control magic",
        "copper myr",
        "copy artifact",
        "copy enchantment",
        "coral barrier",
        "coral commando",
        "coral merfolk",
        "coral trickster",
        "coram, the undertaker",
        "corpse traders",
        "corpsejack menace",
        "corridor monitor",
        "corrosive ooze",
        "corrupted conscience",
        "coruscation mage",
        "cosi's trickster",
        "cosima, god of the voyage",
        "cosmium catalyst",
        "cosmos charger",
        "council of the absolute",
        "counsel of the soratami",
        "counterbalance",
        "counterflux",
        "counterlash",
        "counterspell",
        "courier griffin",
        "courser of kruphix",
        "court hussar",
        "court of garenbrig",
        "court of locthwain",
        "courtly provocateur",
        "coveted falcon",
        "covetous urge",
        "cowed by wisdom",
        "cower in fear",
        "crab",
        "crack in time",
        "crackdown construct",
        "crackle with power",
        "craft with pride",
        "crafty cutpurse",
        "cragcrown pathway",
        "cragplate baloth",
        "craig boone, novac guard",
        "cranial extraction",
        "crash through",
        "craterhoof behemoth",
        "craw wurm",
        "crawling sensation",
        "crawlspace",
        "crazed goblin",
        "creeping corrosion",
        "creeping dread",
        "creeping peeper",
        "cremate",
        "crib swap",
        "crimestopper sprite",
        "crimson hellkite",
        "crimson kobolds",
        "crippling fear",
        "croaking counterpart",
        "crocanura",
        "crookshank kobolds",
        "crop rotation",
        "crown-hunter hireling",
        "crucible of fire",
        "crucible of worlds",
        "cruel edict",
        "cruel reality",
        "cruel ultimatum",
        "crumbling vestige",
        "crusade",
        "crusader of odric",
        "crush of tentacles",
        "crushing disappointment",
        "cryoshatter",
        "crypt creeper",
        "crypt ghast",
        "crypt rats",
        "cryptek",
        "cryptic coat",
        "cryptic command",
        "cryptic trilobite",
        "cryptolith rite",
        "cryptoplasm",
        "crystal quarry",
        "crystal vein",
        "crystalline crawler",
        "cudgel troll",
        "culling scales",
        "cult of skaro",
        "cult of the waxing moon",
        "cultivate",
        "cultivator drone",
        "cultivator's caravan",
        "cunning sparkmage",
        "curate",
        "curator of mysteries",
        "curator of sun's creation",
        "curiosity",
        "curious pair",
        "curse of bloodletting",
        "curse of death's hold",
        "curse of echoes",
        "curse of exhaustion",
        "curse of hospitality",
        "curse of leeches",
        "curse of misfortunes",
        "curse of opulence",
        "curse of shallow graves",
        "curse of surveillance",
        "curse of the pierced heart",
        "curse of the swine",
        "curse of the werefox",
        "curse of thirst",
        "curse of vengeance",
        "curse of verbosity",
        "cursed",
        "cursed courtier",
        "custodian of the trove",
        "cut // ribbons",
        "cut down",
        "cycle of life",
        "cyclonic rift",
        "cyclops of one-eyed pass",
        "cylian elf",
        "cytoplast root-kin",
        "cytoshape",
        "dack fayden",
        "dack fayden, helping hand",
        "daemogoth titan",
        "daemogoth woe-eater",
        "dagger of the worthy",
        "daggerback basilisk",
        "dai li agents",
        "dalek",
        "damia, sage of stone",
        "damn",
        "damnation",
        "dampening pulse",
        "damping sphere",
        "dance of the dead",
        "dance of the manse",
        "dance with devils",
        "dangerous",
        "danitha, benalia's hope",
        "danitha, new benalia's light",
        "dapper shieldmate",
        "daredevil, fearless fighter",
        "daretti, scrap savant",
        "daring demolition",
        "dark confidant",
        "dark depths",
        "dark impostor",
        "dark intimations",
        "dark petition",
        "dark ritual",
        "dark sphere",
        "dark tutor",
        "darkblade agent",
        "darkheart sliver",
        "darksteel axe",
        "darksteel citadel",
        "darksteel colossus",
        "darksteel forge",
        "darksteel gargoyle",
        "darksteel monolith",
        "darksteel mutation",
        "darksteel myr",
        "darksteel relic",
        "darksteel sentinel",
        "darkwatch elves",
        "dauntless dismantler",
        "dauthi marauder",
        "dauthi voidwalker",
        "dawn's reflection",
        "dawn's truce",
        "dawnbreak reclaimer",
        "dawnhand dissident",
        "daxos of meletis",
        "daxos the returned",
        "daxos's torment",
        "day of judgment",
        "day of the dragons",
        "day of the moon",
        "day's undoing",
        "daybreak charger",
        "daybreak coronet",
        "daybreak ranger",
        "dazzling reflection",
        "dead weight",
        "deadbridge chant",
        "deadbridge goliath",
        "deadeye navigator",
        "deadeye tormentor",
        "deadly dispute",
        "deadly insect",
        "deadly tempest",
        "dearly departed",
        "death baron",
        "death grasp",
        "death is irrelevant",
        "death mutation",
        "death pit offering",
        "death pits of rath",
        "death tyrant",
        "deathbloom thallid",
        "deathcap glade",
        "deathforge shaman",
        "deathknell kami",
        "deathmist raptor",
        "deathreap ritual",
        "deathrite shaman",
        "debt of loyalty",
        "decadent dragon",
        "deceiver of form",
        "decimator beetle",
        "declaration in stone",
        "decorum dissertation",
        "decree of pain",
        "deduce",
        "deep analysis",
        "deep freeze",
        "deep gnome terramancer",
        "deep space 9",
        "deep-sea kraken",
        "deepglow skate",
        "deeproot champion",
        "deeproot pilgrimage",
        "deepwood denizen",
        "defenders of humanity",
        "defense grid",
        "defiant bloodlord",
        "defiant elf",
        "defiant khenra",
        "defiant strike",
        "defiant vanguard",
        "defiler of instinct",
        "defiler of vigor",
        "deflecting palm",
        "deflecting swat",
        "deft duelist",
        "dehydration",
        "deicide",
        "deification",
        "delay",
        "delayed blast fireball",
        "delirium",
        "deliver from chaos",
        "delver of secrets",
        "demanding dragon",
        "demilich",
        "demolish",
        "demon",
        "demon of catastrophes",
        "demon of fate's design",
        "demon's horn",
        "demon-possessed witch",
        "demonic collusion",
        "demonic embrace",
        "demonic gifts",
        "demonic pact",
        "demonic stench",
        "demonic tutor",
        "demonic vigor",
        "demonmail hauberk",
        "demystify",
        "den of the bugbear",
        "dense foliage",
        "depressurize",
        "deranged hermit",
        "deranged outcast",
        "dermotaxi",
        "descend upon the sinful",
        "descent of the dragons",
        "desecrated tomb",
        "desecration demon",
        "desert",
        "desert cerodon",
        "desert drake",
        "desert nomads",
        "desert of the fervent",
        "desert of the indomitable",
        "desert of the mindful",
        "desert sandstorm",
        "desert twister",
        "desert warfare",
        "desertion",
        "desmond miles",
        "despark",
        "desperate castaways",
        "desperate plea",
        "destined confrontation",
        "destroy the evidence",
        "detection tower",
        "detective's phoenix",
        "deus of calamity",
        "devastation tide",
        "devil",
        "devilthorn fox",
        "devkarin dissident",
        "devoted druid",
        "devoted hero",
        "devoted retainer",
        "devourer of memory",
        "devouring greed",
        "devout chaplain",
        "devout monk",
        "diabolic edict",
        "diabolic revelation",
        "diamond knight",
        "dictate of erebos",
        "dictate of heliod",
        "dictate of karametra",
        "dictate of kruphix",
        "diffusion sliver",
        "diluvian primordial",
        "dimensional infiltrator",
        "dimir doppelganger",
        "dimir signet",
        "dimir strandcatcher",
        "dinosaur",
        "dinosaur headdress",
        "diplomatic escort",
        "diplomatic immunity",
        "dire blunderbuss",
        "dire fleet daredevil",
        "dire fleet warmonger",
        "dire-strain brawler",
        "direct current",
        "dirgur focusmage",
        "dirgur island dragon",
        "disa the restless",
        "disallow",
        "disciple of grace",
        "disciplined duelist",
        "discontinuity",
        "discovery // dispersal",
        "disdainful stroke",
        "disenchant",
        "disfigure",
        "dismember",
        "disorder in the court",
        "disperse",
        "disrupt decorum",
        "disrupting shoal",
        "dissipate",
        "dissipation field",
        "distant melody",
        "distortion strike",
        "distress",
        "disturbing mirth",
        "divergent transformations",
        "divert disaster",
        "divination",
        "divine favor",
        "divine intervention",
        "divine offering",
        "divine verdict",
        "divine visitation",
        "diviner of mist",
        "diviner's wand",
        "divinity of pride",
        "dizzy spell",
        "dizzying swoop",
        "djinn illuminatus",
        "djinn of fool's fall",
        "doc aurlock, grizzled genius",
        "dockside chef",
        "dockside extortionist",
        "doctor doom, king of latveria",
        "doctor strange, master of magic",
        "does machines",
        "dog",
        "dog umbra",
        "dog walker",
        "dolmen gate",
        "don andres, the renegade",
        "don't move",
        "donate",
        "donatello, mutant mechanic",
        "donna noble",
        "doom blade",
        "doom foretold",
        "doom's time platform",
        "doomed dissenter",
        "doomed traveler",
        "doomsday excruciator",
        "doomskar",
        "doomwake giant",
        "doran, the siege tower",
        "dormant gomazoa",
        "dosan's oldest chant",
        "dose of dawnglow",
        "double cleave",
        "double major",
        "double vision",
        "doublecast",
        "doubling cube",
        "doubling season",
        "douse",
        "douser of lights",
        "dovin's veto",
        "downwind ambusher",
        "draconic roar",
        "dracoplasm",
        "dragon",
        "dragon appeasement",
        "dragon fodder",
        "dragon grip",
        "dragon hatchling",
        "dragon shadow",
        "dragon whelp",
        "dragon's claw",
        "dragon's eye sentry",
        "dragon's prey",
        "dragonback lancer",
        "dragonfire blade",
        "dragonlord atarka",
        "dragonlord kolaghan",
        "dragonlord's servant",
        "dragonscale boon",
        "dragonshift",
        "dragonsoul knight",
        "drain life",
        "drake",
        "drake familiar",
        "drake umbra",
        "dramatic reversal",
        "drannith healer",
        "drannith magistrate",
        "drannith stinger",
        "draugr necromancer",
        "draw arcanum",
        "dread cacodemon",
        "dread return",
        "dread slaver",
        "dread wanderer",
        "dreadbore",
        "dreadful apathy",
        "dreadhorde arcanist",
        "dream chisel",
        "dream devourer",
        "dream fracture",
        "dream halls",
        "dream leash",
        "dreamtail heron",
        "dregscape zombie",
        "dress down",
        "driftgloom coyote",
        "drifting meadow",
        "drinker of sorrow",
        "dripping-tongue zubera",
        "driven // despair",
        "drivnod, carnage dominus",
        "drizzt do'urden",
        "drogskol cavalry",
        "drogskol reaver",
        "dromar's attendant",
        "dromoka dunecaster",
        "dromoka's command",
        "dross crocodile",
        "drowner of truth",
        "drudge skeletons",
        "druid class",
        "druid's call",
        "druids' repository",
        "dryad arbor",
        "dryad militant",
        "dryad sophisticate",
        "dualcaster mage",
        "dub",
        "dubious challenge",
        "dueling grounds",
        "duergar assailant",
        "dune beetle",
        "dune chanter",
        "duneblast",
        "dunes of the dead",
        "dungeon crawler",
        "dungeon geists",
        "dungrove elder",
        "duress",
        "durkwood baloth",
        "durkwood boars",
        "dusk // dawn",
        "duskrider peregrine",
        "dust animus",
        "dust of moments",
        "dutiful thrull",
        "dwarf berserker",
        "dwarven forge-chanter",
        "dwarven grunt",
        "dwarven mine",
        "dwarven miner",
        "dwarven reinforcements",
        "dwarven trader",
        "dynaheir, invoker adept",
        "each player",
        "eager cadet",
        "eagle vision",
        "eagle's rescue",
        "early winter",
        "earth elemental",
        "earth kingdom protectors",
        "earthbending lesson",
        "eaten by piranhas",
        "eater of days",
        "eater of virtue",
        "ebony rhino",
        "echo inspector",
        "echo of eons",
        "echocasting symposium",
        "echoing assault",
        "echoing decay",
        "echoing deeps",
        "echoing equation",
        "echoing truth",
        "eddie brock",
        "edgar markov",
        "edgar markov's coffin",
        "edgar, charmed groom",
        "edgar, king of figaro",
        "edgar, master machinist",
        "edgewall innkeeper",
        "edric, spymaster of trest",
        "eerie interlude",
        "ego erasure",
        "egon, god of death",
        "eidolon of blossoms",
        "eidolon of obstruction",
        "eidolon of the great revel",
        "eiganjo uprising",
        "eight-and-a-half-tails",
        "ekthi, contaminator priest",
        "eladamri, korvecdal",
        "elbrus, the binding blade",
        "elder deep-fiend",
        "elder gargaroth",
        "elder of laurels",
        "elderscale wurm",
        "elderwood scion",
        "eldrazi",
        "eldrazi conscription",
        "eldrazi displacer",
        "eldrazi mimic",
        "eldrazi obligator",
        "eldrazi scion",
        "eldrazi spawn",
        "eldrazi temple",
        "electro, assaulting battery",
        "electrodominance",
        "elemental",
        "elemental bond",
        "elemental cat",
        "elemental shaman",
        "elemental summoning",
        "elemental uprising",
        "elenda, the dusk rose",
        "elephant",
        "elephant ambush",
        "elesh norn",
        "elesh norn, grand cenobite",
        "elesh norn, mother of machines",
        "elf druid",
        "elf warrior",
        "eligeth, crossroads augur",
        "elim garak, simple tailor",
        "eliminate",
        "elite arcanist",
        "elite inquisitor",
        "elite scaleguard",
        "elite spellbinder",
        "elite vanguard",
        "elixir of immortality",
        "elrond, moon-reader",
        "elsewhere flask",
        "elsha of the infinite",
        "elspeth, sun's champion",
        "elves of deep shadow",
        "elvish archdruid",
        "elvish archers",
        "elvish champion",
        "elvish fury",
        "elvish lookout",
        "elvish mystic",
        "elvish piper",
        "elvish refueler",
        "elvish spirit guide",
        "elvish vanguard",
        "elvish visionary",
        "embalm",
        "embalmer's tools",
        "ember beast",
        "ember hauler",
        "ember swallower",
        "ember-fist zubera",
        "emberhorn minotaur",
        "embermage goblin",
        "embiggen",
        "embodiment of agonies",
        "embraal bruiser",
        "embrace the unknown",
        "embrose, dean of shadow",
        "emergent sequence",
        "emergent ultimatum",
        "emeria shepherd",
        "emeria's call",
        "emeritus of woe",
        "emet-selch of the third seat",
        "emissary of hope",
        "emissary of soulfire",
        "empowered autogenerator",
        "empyrial archangel",
        "empyrial armor",
        "emrakul, the aeons torn",
        "emrakul, the promised end",
        "emrakul, the world anew",
        "enatu golem",
        "enchanted evening",
        "enchantress's presence",
        "encouraging aviator",
        "encroaching mycosynth",
        "endbringer",
        "endless one",
        "endless sands",
        "endless swarm",
        "endless whispers",
        "endling",
        "endrek sahr, master breeder",
        "enduring angel",
        "enduring bondwarden",
        "enduring curiosity",
        "enduring innocence",
        "enduring renewal",
        "energy refractor",
        "energy storm",
        "engineered explosives",
        "engulf the shore",
        "engulfing flames",
        "enigma drake",
        "enlarge",
        "enlisted wurm",
        "ennis, debate moderator",
        "enormous baloth",
        "enormous energy blade",
        "enraging licid",
        "enshrouding mist",
        "enslave",
        "ensoul artifact",
        "enter the unknown",
        "enthralling hold",
        "entreat the angels",
        "entropic battlecruiser",
        "eon frolicker",
        "eon hub",
        "eowyn, lady of rohan",
        "ephara, god of the polis",
        "ephemeral shields",
        "ephemerate",
        "epochrasite",
        "equal treatment",
        "eradicator valkyrie",
        "erdwal illuminator",
        "erebos's titan",
        "erebos, god of the dead",
        "erestor of the council",
        "erhnam djinn",
        "eriette, the beguiler",
        "errand of duty",
        "erratic apparition",
        "ersatz gnomes",
        "ertai's familiar",
        "ertai's trickery",
        "ertha jo, frontier mentor",
        "escape to the wilds",
        "esika, god of the tree",
        "esix, fractal bloom",
        "esoteric duplicator",
        "esper origins",
        "esper sentinel",
        "esper sojourners",
        "essence flux",
        "essence harvest",
        "essence of orthodoxy",
        "essence of the wild",
        "essence scatter",
        "essence symbiote",
        "estrid's invocation",
        "etali, primal conqueror",
        "etali, primal storm",
        "eternal witness",
        "eternalize",
        "ethereal forager",
        "ethereal haze",
        "ethereal valkyrie",
        "etherium sculptor",
        "ethersworn canonist",
        "etrata, the silencer",
        "evacuation",
        "evangelize",
        "even the odds",
        "evendo, waking haven",
        "everdream",
        "everflowing chalice",
        "evermind",
        "evernight shade",
        "evershrike",
        "everybody lives!",
        "everywhere",
        "evidence examiner",
        "evin, waterdeep opportunist",
        "evolving wilds",
        "exalted angel",
        "excalibur, sword of eden",
        "excavation",
        "excavator",
        "excommunicate",
        "executioner's capsule",
        "exhaustion",
        "exhibition tidecaller",
        "exhume",
        "exotic orchard",
        "expansion // explosion",
        "expedite",
        "expedited inheritance",
        "expedition envoy",
        "expedition map",
        "expensive taste",
        "experiment kraj",
        "experiment one",
        "experimental frenzy",
        "experimental overload",
        "exploration",
        "explosive apparatus",
        "explosive entry",
        "exquisite blood",
        "exquisite firecraft",
        "exsanguinate",
        "exterminator magmarch",
        "extinction",
        "extract power",
        "extraplanar lens",
        "extus, oriq overlord",
        "extus, oriq overlord // awaken the blood avatar",
        "eye of doom",
        "eye of duskmantle",
        "eye of nidhogg",
        "eye of nowhere",
        "eye of ojer taq",
        "eye of ramos",
        "eye of the storm",
        "eyes in the skies",
        "eyes of gitaxias",
        "ezio, blade of vengeance",
        "ezuri's predation",
        "fable of the mirror-breaker",
        "fabled hero",
        "face of divinity",
        "fact or fiction",
        "fade into antiquity",
        "faerie artisans",
        "faerie fencing",
        "faerie guidemother",
        "faerie miscreant",
        "faerie rogue",
        "faerie seer",
        "failure // comply",
        "fairgrounds trumpeter",
        "faith's reward",
        "faith's shield",
        "faithbound judge",
        "faithless looting",
        "falcon abomination",
        "falconer adept",
        "falkenrath gorger",
        "falkenrath noble",
        "falkenrath reaver",
        "fall of the hammer",
        "fallaji dragon engine",
        "fallaji excavation",
        "fallen shinobi",
        "famine",
        "fanatic of the harrowing",
        "fanatical firebrand",
        "fandaniel, telophoroi ascian",
        "fang of shigeki",
        "fang, roku's companion",
        "fangs of kalonia",
        "far // away",
        "farewell",
        "farideh, devil's chosen",
        "farm // market",
        "farrelite priest",
        "fastbond",
        "fatal lore",
        "fatal push",
        "fate transfer",
        "fated conflagration",
        "fated intervention",
        "fateful absence",
        "fathom mage",
        "faultgrinder",
        "favorable winds",
        "favored hoplite",
        "fblthp, lost on the range",
        "fear of being hunted",
        "fear of burning alive",
        "fear of the dark",
        "fearless halberdier",
        "feast of the victorious dead",
        "feather of flight",
        "feather, radiant arbiter",
        "feather, the redeemed",
        "fecundity",
        "feed the pack",
        "feed the serpent",
        "feed the swarm",
        "feign death",
        "feldon of the third path",
        "felhide brawler",
        "felhide minotaur",
        "felhide spiritbinder",
        "felidar cub",
        "felidar guardian",
        "felix five-boots",
        "fell",
        "fell shepherd",
        "fellwar stone",
        "fencing ace",
        "fenric",
        "feral abomination",
        "feral invocation",
        "feral krushok",
        "feral maaka",
        "ferocious zheng",
        "ferocity of the underworld",
        "fertile ground",
        "fertilid",
        "fervent cathar",
        "fervent champion",
        "fervor",
        "festering goblin",
        "festival of trokin",
        "fetch quest",
        "fetid heath",
        "field creeper",
        "field of ruin",
        "field of the dead",
        "fiend hunter",
        "fiend of the shadows",
        "fierce guardianship",
        "fierce invocation",
        "fiery confluence",
        "fiery emancipation",
        "fiery justice",
        "fiery temper",
        "fight for the throne",
        "fighter class",
        "figure of destiny",
        "filth",
        "final act",
        "final payment",
        "final punishment",
        "final showdown",
        "finale of promise",
        "finishing blow",
        "fire",
        "fire // ice",
        "fire ambush",
        "fire elemental",
        "fire giant's fury",
        "fire lord ozai",
        "fireball",
        "firebolt",
        "firebrand archer",
        "firebreathing",
        "firecat blitz",
        "firemind vessel",
        "fires of invention",
        "fires of mount doom",
        "fireshrieker",
        "firesong and sunspeaker",
        "firestorm phoenix",
        "firewild borderpost",
        "firewing phoenix",
        "first contact",
        "first response",
        "fish",
        "fist of suns",
        "flagstones of trokair",
        "flailing drake",
        "flame jab",
        "flame jet",
        "flame rift",
        "flame slash",
        "flame spill",
        "flame-chain mauler",
        "flame-wreathed phoenix",
        "flameblade angel",
        "flameblast dragon",
        "flamebreak",
        "flameheart werewolf",
        "flamerush rider",
        "flames of the firebrand",
        "flames of the raze-boar",
        "flamescroll celebrant",
        "flameshadow conjuring",
        "flameshape",
        "flamespeaker adept",
        "flametongue kavu",
        "flaxen intruder",
        "flayer of the hatebound",
        "fleecemane lion",
        "flesh // blood",
        "fleshmad steed",
        "flexible waterbender",
        "flicker",
        "flicker of fate",
        "flickerform",
        "flickering ward",
        "flickerwisp",
        "flight",
        "fling",
        "flinthoof boar",
        "floating-dream zubera",
        "flood plain",
        "flooded strand",
        "flotsam // jetsam",
        "flow of ideas",
        "flowering lumberknot",
        "flowstone surge",
        "fluctuator",
        "flusterstorm",
        "flux",
        "flying drone",
        "flying men",
        "focus the mind",
        "foe-razer regent",
        "fog",
        "fog patch",
        "foil",
        "followed footsteps",
        "font of agonies",
        "food",
        "food chain",
        "fool's demise",
        "foot ninjas",
        "footlight fiend",
        "forbidden orchard",
        "forbidding watchtower",
        "force lightning",
        "force of negation",
        "force of savagery",
        "force of will",
        "forcefield",
        "forest",
        "forest bear",
        "forest dryad",
        "forge anew",
        "forge devil",
        "forging the tyrite sword",
        "forgotten cave",
        "forgotten sentinel",
        "fork",
        "forked bolt",
        "formidable speaker",
        "fortress crab",
        "fortune teller's talent",
        "fortune, loyal steed",
        "forum filibuster",
        "foulmire knight",
        "foundry inspector",
        "foundry street denizen",
        "fountain of renewal",
        "fountain of youth",
        "fountainport bell",
        "fowl play",
        "fractal",
        "fractured identity",
        "fractured loyalty",
        "fractured powerstone",
        "fracturing gust",
        "frantic inventory",
        "fraying omnipotence",
        "free borg revolutionaries",
        "freestrider commando",
        "frenzied raptor",
        "freya crescent",
        "freyalise, llanowar's fury",
        "friendly rivalry",
        "frodo, sauron's bane",
        "frog tongue",
        "frogify",
        "frogmite",
        "frolicking familiar",
        "from beyond",
        "frondland felidar",
        "frontier bivouac",
        "frontline devastator",
        "frost breath",
        "frost titan",
        "frost walker",
        "frostpyre arcanist",
        "frostwielder",
        "frozen shade",
        "fugitive codebreaker",
        "fugitive wizard",
        "full bore",
        "fully grown",
        "fume spitter",
        "fuming effigy",
        "funeral charm",
        "funeral room // awakening hall",
        "fungal fortitude",
        "fungal rebirth",
        "fungus dinosaur",
        "furnace punisher",
        "furnace whelp",
        "fury",
        "fury of the horde",
        "fusion elemental",
        "future sight",
        "fyndhorn elves",
        "fynn, the fangbearer",
        "gabriel lorca, mirror menace",
        "gaddock teeg",
        "gaea's blessing",
        "gaea's cradle",
        "gaea's protector",
        "gaea's revenge",
        "gaea's will",
        "galactus, devourer of worlds",
        "galadriel, light of valinor",
        "galazeth prismari",
        "gale, waterdeep prodigy",
        "galedrifter",
        "galvanizing sawship",
        "galvanoth",
        "game trail",
        "game-trail changeling",
        "gamma grotesque",
        "gandalf of the secret fire",
        "gandalf the white",
        "gandalf, goblins' bane",
        "gang up",
        "garnet, princess of alexandria",
        "garruk's companion",
        "garruk's horde",
        "garruk's uprising",
        "garruk, veiled butcher",
        "garth one-eye",
        "garza's assassin",
        "gate smasher",
        "gatecreeper vine",
        "gatekeeper of malakir",
        "gather specimens",
        "gather the townsfolk",
        "gauntlet of power",
        "geist of saint traft",
        "geist of the moors",
        "geist trappers",
        "geistflame",
        "geistlight snare",
        "gemstone caverns",
        "gemstone mine",
        "generous gift",
        "genesis hydra",
        "genesis of the daleks",
        "genesis ultimatum",
        "genju of the spires",
        "genomic enhancement",
        "gentleman's rise",
        "geode golem",
        "geode rager",
        "geological appraiser",
        "geometer's arthropod",
        "georgiou, terran emperor",
        "geralf's messenger",
        "germination practicum",
        "gerrard's battle cry",
        "gerrard's hourglass pendant",
        "gerrymandering",
        "geth's verdict",
        "geth, lord of the vault",
        "ghalta and mavren",
        "ghalta, primal hunger",
        "ghastlord of fugue",
        "ghastly conscription",
        "ghastly haunting",
        "ghastly mimicry",
        "ghitu lavarunner",
        "ghost quarter",
        "ghost vacuum",
        "ghost, spectral saboteur",
        "ghost-spider",
        "ghostfire",
        "ghostfire blade",
        "ghostly flicker",
        "ghostly prison",
        "ghoulflesh",
        "ghouls' night out",
        "giant",
        "giant growth",
        "giant killer",
        "giant ox",
        "giant spider",
        "giant tortoise",
        "gideon blackblade",
        "gideon jura",
        "gideon of the trials",
        "gideon, ally of zendikar",
        "gideon, battle-forged",
        "gideon, champion of justice",
        "gideon, martial paragon",
        "gift of doom",
        "gift of immortality",
        "gift of paradise",
        "gift of perfection",
        "gift of the fae",
        "gifted aetherborn",
        "gigantosaurus",
        "gigastorm titan",
        "gilanra, caller of wirewood",
        "gilded drake",
        "gilded goose",
        "gilded lotus",
        "gilded sentinel",
        "gilraen, dunedain protector",
        "gingerbrute",
        "gisa and geralf",
        "gisa's bidding",
        "gisa, glorious resurrector",
        "gisela, blade of goldnight",
        "gisela, the broken blade",
        "gitaxian probe",
        "glacial stalker",
        "gladecover scout",
        "gladehart cavalry",
        "glamdring",
        "glamer spinners",
        "glamorous grapplers",
        "glarb, calamity's augur",
        "glarecaster",
        "glasspool mimic",
        "glasswing grace",
        "glassworks // shattered yard",
        "glen elendra archmage",
        "glen elendra liege",
        "glider kids",
        "glimmer",
        "glimmerbell",
        "glimmerpost",
        "glimpse of freedom",
        "glimpse of nature",
        "glimpse of tomorrow",
        "glimpse the cosmos",
        "glimpse the unthinkable",
        "glint hawk",
        "glint-eye nephilim",
        "glissa sunslayer",
        "glistener elf",
        "glittering lion",
        "glittering lynx",
        "glittermonger",
        "gloom pangolin",
        "gloom stalker",
        "glorious anthem",
        "glorious end",
        "glorious purpose",
        "glory seeker",
        "glory-bound initiate",
        "glowing one",
        "gluttonous hellkite",
        "gluttonous slime",
        "glyph keeper",
        "gnarlid colony",
        "gnawing zombie",
        "gnome soldier",
        "go for the throat",
        "go nuts!",
        "go-shintai of life's origin",
        "goblin",
        "goblin archaeologist",
        "goblin army",
        "goblin arsonist",
        "goblin assailant",
        "goblin assault",
        "goblin balloon brigade",
        "goblin bombardment",
        "goblin brigand",
        "goblin bushwhacker",
        "goblin cannon",
        "goblin chainwhirler",
        "goblin champion",
        "goblin chieftain",
        "goblin clearcutter",
        "goblin cohort",
        "goblin deathraiders",
        "goblin electromancer",
        "goblin fireslinger",
        "goblin glasswright",
        "goblin glory chaser",
        "goblin goliath",
        "goblin guide",
        "goblin hero",
        "goblin lackey",
        "goblin mountaineer",
        "goblin piker",
        "goblin rabblemaster",
        "goblin racketeer",
        "goblin roughrider",
        "goblin shaman",
        "goblin striker",
        "goblin traprunner",
        "goblin warchief",
        "goblin wardriver",
        "goblin welder",
        "god-eternal bontu",
        "god-eternal kefnet",
        "god-eternal rhonas",
        "godless shrine",
        "gods willing",
        "gogo, master of mimicry",
        "golbez, crystal collector",
        "gold",
        "gold-forge garrison",
        "gold-forged sentinel",
        "goldberry, river-daughter",
        "golden bear",
        "golden egg",
        "golden guardian",
        "goldnight commander",
        "goldspan dragon",
        "golem",
        "golem's heart",
        "golem-skin gauntlets",
        "golgari brownscale",
        "golgari germination",
        "golgari guildgate",
        "golgari signet",
        "goliath truck",
        "golos, tireless pilgrim",
        "goma fada vanguard",
        "gomazoa",
        "gonti's machinations",
        "gonti, canny acquisitor",
        "gonti, lord of luxury",
        "gor muldrak, amphinologist",
        "gore swine",
        "gorgon flail",
        "gorgon recluse",
        "goring warplow",
        "goryo's vengeance",
        "graceful adept",
        "graceful reprieve",
        "graceful restoration",
        "graceful takedown",
        "graf harvest",
        "graf rats",
        "grafdigger's cage",
        "grafted exoskeleton",
        "grakk the pacifist",
        "grand abolisher",
        "grand arbiter augustin iv",
        "grand melee",
        "grand summon",
        "grand warlord radha",
        "grapeshot",
        "grapple",
        "grapple with the past",
        "grappler spider",
        "grasp of fate",
        "grasp of the hieromancer",
        "grasslands",
        "gratuitous violence",
        "grave betrayal",
        "grave titan",
        "graveblade marauder",
        "gravecrawler",
        "graven lore",
        "graveyard glutton",
        "graveyard trespasser",
        "gravity negator",
        "gravity sphere",
        "gray merchant of asphodel",
        "gray ogre",
        "grazing gladehart",
        "great fierce bee",
        "great intelligence's plan",
        "green goblin",
        "green sun's zenith",
        "greenbelt rampager",
        "gremlin",
        "gremlin tamer",
        "grenzo, dungeon warden",
        "grim affliction",
        "grim guardian",
        "grim haruspex",
        "grinding station",
        "grindstone",
        "grinning totem",
        "grip of chaos",
        "griptide",
        "griselbrand",
        "grist, the hunger tide",
        "grist, the plague swarm",
        "grist, voracious larva",
        "gristle glutton",
        "grizzled leotau",
        "grizzled outcasts",
        "grizzly bears",
        "grizzly bears with mayhem",
        "grounded",
        "groundswell",
        "grove of the burnwillows",
        "grudge keeper",
        "gruesome discovery",
        "grumgully, the generous",
        "gruul scrapper",
        "gruul signet",
        "gryff's boon",
        "guardian automaton",
        "guardian beast",
        "guild feud",
        "guile",
        "gul dukat, colonial prefect",
        "gurmag angler",
        "gurmag swiftwing",
        "gust walker",
        "gustha's scepter",
        "gut shot",
        "gutless ghoul",
        "gutter grime",
        "gutter skulk",
        "guttersnipe",
        "gwen stacy",
        "gwenom, remorseless",
        "gylwain, casting director",
        "gyre sage",
        "h.e.r.b.i.e., lovable robot",
        "haakon, stromgald scourge",
        "hagra constrictor",
        "hagra mauling",
        "hail storm",
        "hakim, loreweaver",
        "hakka, whispering raven",
        "haldan, avid arcanist",
        "halimar tidecaller",
        "halimar wavewatch",
        "hall of the bandit lord",
        "hallar, the firefletcher",
        "hallowed fountain",
        "hallowed moonlight",
        "halo forager",
        "halvar, god of battle",
        "hama pashar, ruin seeker",
        "hamlet glutton",
        "hamletback goliath",
        "hammer jammer",
        "hammer of nazahn",
        "hamza, guardian of arashin",
        "hanabi blast",
        "hands of binding",
        "hangarback walker",
        "hans eriksson",
        "hanweir battlements",
        "hanweir garrison",
        "hanweir militia captain",
        "hanweir, the writhing township",
        "hapatra, vizier of poisons",
        "haphazard bombardment",
        "harald unites the elves",
        "harbor serpent",
        "hard evidence",
        "hardened scales",
        "harm's way",
        "harmless offering",
        "harmonic sliver",
        "harmonize",
        "harmonized trio",
        "harness the storm",
        "harnfel, horn of bounty",
        "harrow",
        "harsh mentor",
        "harvest hand",
        "harvest mage",
        "harvester druid",
        "harvester of souls",
        "hatchery sliver",
        "hatchet bully",
        "haunted plate mail",
        "haunting hymn",
        "haunting wind",
        "havengul laboratory",
        "havengul lich",
        "havenwood battleground",
        "haze frog",
        "healer of the pride",
        "healer's hawk",
        "healing salve",
        "heap doll",
        "heart of kiran",
        "heart of yavimaya",
        "heart's desire",
        "heart-piercer manticore",
        "heart-shaped herb",
        "heartbeat of spring",
        "heartfire",
        "heartfire hero",
        "heartflame duelist",
        "heartflame slash",
        "hearthcage giant",
        "heartless conscription",
        "heartless summoning",
        "heartstone",
        "heartwood treefolk",
        "heat stroke",
        "heavy arbalest",
        "hedron archive",
        "heightened awareness",
        "heir of falkenrath",
        "heirs of stromkirk",
        "hela's arcanum",
        "hela, mistress of darkness",
        "helga, skittish seer",
        "heliod's emissary",
        "heliod, god of the sun",
        "heliod, sun-crowned",
        "helios one",
        "helix pinnacle",
        "hellfire",
        "hellkite courser",
        "hellkite hatchling",
        "hellkite tyrant",
        "hellrider",
        "hellspark elemental",
        "helm of awakening",
        "helm of obedience",
        "helm of possession",
        "helm of the host",
        "helvault",
        "herald of faith",
        "hercules, olympian hero",
        "herigast, erupting nullkite",
        "hero",
        "hero of bretagard",
        "hero's downfall",
        "heroes' reunion",
        "heroic return",
        "hex parasite",
        "hexplate golem",
        "hezrou",
        "hibernation sliver",
        "hidden predators",
        "hideous end",
        "hideous laughter",
        "hidetsugu consumes all",
        "hieroglyphic illumination",
        "high market",
        "high perfect morcant",
        "high tide",
        "highland game",
        "highway robber",
        "hildibrand manderville",
        "hill giant",
        "hinterland hermit",
        "hinterland logger",
        "hinterland scourge",
        "hired poisoner",
        "historian's boon",
        "historian's wisdom",
        "history of benalia",
        "hithlain rope",
        "hive mind",
        "hivestone",
        "hixus, prison warden",
        "hoard hauler",
        "hoarder's greed",
        "hoarding broodlord",
        "hofri ghostforge",
        "hogaak, arisen necropolis",
        "hold the gates",
        "hollow marauder",
        "hollowhenge spirit",
        "hollowhenge wrangler",
        "holy avenger",
        "holy strength",
        "homicidal brute",
        "homicidal seclusion",
        "homing sliver",
        "honden of cleansing fire",
        "honden of infinite rage",
        "honden of life's web",
        "honden of seeing winds",
        "honor guard",
        "honor of the pure",
        "honored hierarch",
        "hooded assassin",
        "hooded blightfang",
        "hooded brawler",
        "hooded hydra",
        "hook-haunt drifter",
        "hope of ghirapur",
        "hopeful eidolon",
        "horde of notions",
        "hordeling outburst",
        "horizon chimera",
        "horn of valhalla",
        "horned sliver",
        "horned turtle",
        "hornet sting",
        "horobi, death's wail",
        "horror",
        "horseshoe crab",
        "host of the hereafter",
        "hostage taker",
        "hostile desert",
        "hostile realm",
        "hostility",
        "hotheaded giant",
        "hotshot mechanic",
        "hour of eternity",
        "hour of revelation",
        "hourglass of the lost",
        "hovermyr",
        "howling banshee",
        "howling mine",
        "howlpack alpha",
        "howlpack piper",
        "howlpack resurgence",
        "howlpack wolf",
        "huatli's snubhorn",
        "huatli, warrior poet",
        "hulk's thunderclap",
        "hulk, gamma goliath",
        "hulking devil",
        "hulking metamorph",
        "hullbreaker horror",
        "human",
        "human soldier",
        "humble budoka",
        "humble defector",
        "humility",
        "hundred-battle veteran",
        "hundred-handed one",
        "hundroog",
        "hunt the weak",
        "hunted by the family",
        "hunted ghoul",
        "hunter's insight",
        "hunting velociraptor",
        "huntmaster of the fells",
        "hurkyl, master wizard",
        "hurloon minotaur",
        "hushbringer",
        "hushwing gryff",
        "hydra",
        "hydradoodle",
        "hydro-man, fluid felon",
        "hydroid krasis",
        "hydrosurge",
        "hyena pack",
        "hyena umbra",
        "hypersonic dragon",
        "hypnotic grifter",
        "hypnotic siren",
        "hypnox",
        "ian malcolm, chaotician",
        "ice",
        "icebreaker kraken",
        "icefall regent",
        "icefeather aven",
        "icehide golem",
        "icequake",
        "icewrought sentry",
        "ichor elixir",
        "ichor rats",
        "ichthyomorphosis",
        "icy manipulator",
        "identity echo",
        "identity thief",
        "idol of endurance",
        "ifrit, warden of inferno",
        "igneous cur",
        "igneous golem",
        "ikra shidiqi, the usurper",
        "ill-gotten gains",
        "illithid harvester",
        "illusion",
        "illusion of choice",
        "illusionary armor",
        "illusionary servant",
        "illusionist's bracers",
        "illusions of grandeur",
        "illusory gains",
        "illustrious historian",
        "images of the past",
        "immerwolf",
        "immolation shaman",
        "immortal obligation",
        "immortus, master of eternity",
        "imodane, the pyrohammer",
        "imoti, celebrant of bounty",
        "impact tremors",
        "impelled giant",
        "imperiosaur",
        "imperious perfect",
        "impervious greatwurm",
        "imposing sovereign",
        "impostor of the sixth pride",
        "impostor syndrome",
        "imprint",
        "imprison",
        "imprisoned in the moon",
        "improvisation capstone",
        "impulse",
        "in garruk's wake",
        "incandescent aria",
        "incarnation technique",
        "incendiary flow",
        "incinerate",
        "incorrigible youths",
        "increasing ambition",
        "increasing confusion",
        "increasing devotion",
        "increasing savagery",
        "increasing vengeance",
        "incubator",
        "indestructibility",
        "indominus rex, alpha",
        "indomitable ancients",
        "indomitable creativity",
        "indomitable might",
        "indoraptor, the perfect hybrid",
        "indulgent aristocrat",
        "industrial advancement",
        "infectious curse",
        "infectious rage",
        "infernal caretaker",
        "infernal grasp",
        "infernal scarring",
        "inferno fist",
        "inferno jet",
        "inferno titan",
        "inferno trap",
        "infest",
        "infesting radroach",
        "infinite reflection",
        "ingenious artillerist",
        "ingenuity engine",
        "ink-eyes, servant of oni",
        "ink-treader nephilim",
        "inkling",
        "inkmoth nexus",
        "innocent blood",
        "inquisitive glimmer",
        "inquisitor eisenhorn",
        "insatiable hemophage",
        "inscription of abundance",
        "insect",
        "insectile aberration",
        "inside out",
        "inspiration",
        "inspiring statuary",
        "insult // injury",
        "insurrection",
        "intangible virtue",
        "interdimensional web watch",
        "intet, the dreamer",
        "into the fray",
        "into the roil",
        "into the void",
        "intrepid ace",
        "intrepid paleontologist",
        "invasion of alara",
        "invasion of amonkhet",
        "invasion of dominaria",
        "invasion of fiora",
        "invasion of kaladesh",
        "invasion of segovia",
        "invasion of zendikar",
        "invert the skies",
        "invigorate",
        "invisible stalker",
        "invulnerability",
        "iona, shield of emeria",
        "irencrag feat",
        "iridescent drake",
        "iridescent vinelasher",
        "irma, part-time mutant",
        "iroas, god of victory",
        "iron golem",
        "iron man, armored avenger",
        "iron monger, sadistic tycoon",
        "irontread crusher",
        "irregular cohort",
        "irresistible prey",
        "isamaru, hound of konda",
        "isao, enlightened bushi",
        "ishai, ojutai dragonspeaker",
        "island",
        "isochron scepter",
        "isshin, two heavens as one",
        "it of the horrid swarm",
        "it that betrays",
        "it that heralds the end",
        "it that rides as one",
        "it's clobberin' time!",
        "ithorian initiate",
        "ivory guardians",
        "ivory mask",
        "ivy lane denizen",
        "ixidron",
        "izzet charm",
        "izzet generatorium",
        "izzet guildmage",
        "izzet signet",
        "izzet staticaster",
        "jace",
        "jace beleren",
        "jace's archivist",
        "jace's ingenuity",
        "jace's machinations",
        "jace's mindseeker",
        "jace's phantasm",
        "jace, arcane strategist",
        "jace, architect of thought",
        "jace, cunning castaway",
        "jace, memory adept",
        "jace, multiverse architect",
        "jace, telepath unbound",
        "jace, the mind sculptor",
        "jace, unraveler of secrets",
        "jace, vryn's prodigy",
        "jackal, genius geneticist",
        "jackdaw savior",
        "jackhammer",
        "jade monolith",
        "jade orb of dragonkind",
        "jade seedstones",
        "jaded sell-sword",
        "jadelight ranger",
        "jadelight spelunker",
        "jadzi, oracle of arcavios",
        "jagged-scar archers",
        "janice rand, essential aide",
        "jasmine boreal of the seven",
        "jaya ballard",
        "jaya ballard, task mage",
        "jaya, fiery negotiator",
        "jayemdae tome",
        "jecht, reluctant guardian",
        "jedi training",
        "jeering homunculus",
        "jegantha, the wellspring",
        "jeleva, nephalia's scourge",
        "jennifer walters",
        "jeskai infiltrator",
        "jet medallion",
        "jett reno, problem solver",
        "jeweled lotus",
        "jhoira of the ghitu",
        "jhoira, weatherlight captain",
        "jhoira, weatherlight corsair",
        "jiang yanggu, alone",
        "jin-gitaxias",
        "jin-gitaxias, core augur",
        "jinxed ring",
        "jodah, archmage eternal",
        "joined researchers",
        "joint assault",
        "jolene, the plunder queen",
        "jolly gerbils",
        "jolrael, voice of zhalfir",
        "jon irenicus, shattered one",
        "joraga invocation",
        "jorn, god of winter",
        "journey to eternity",
        "journey to nowhere",
        "jubilant skybonder",
        "jubilation",
        "judge's familiar",
        "judoon enforcers",
        "juggernaut",
        "jukai liberator",
        "jump",
        "jungle patrol",
        "junji, the midnight sky",
        "junk",
        "jurin, leading the charge",
        "just the wind",
        "juxtapose",
        "jwari scuttler",
        "k'rrik, son of yawgmoth",
        "kaalia of the vast",
        "kabira crossroads",
        "kadena, slinking sorcerer",
        "kaervek the merciless",
        "kaervek, the punisher",
        "kagha, shadow archdruid",
        "kairi, the swirling sky",
        "kalastria healer",
        "kaldring, the rimestaff",
        "kalitas, bloodchief of ghet",
        "kalitas, traitor of ghet",
        "kalonian behemoth",
        "kalonian hydra",
        "kalonian tusker",
        "kambal, profiteering mayor",
        "kami of jealous thirst",
        "kang dynasty",
        "karador, ghost chieftain",
        "karakas",
        "kardur, doomscourge",
        "karfell harbinger",
        "karlov of the ghost council",
        "karmic justice",
        "karn liberated",
        "karn's sylex",
        "karn's temporal sundering",
        "karn's touch",
        "karn, scion of urza",
        "karn, silver golem",
        "karn, the great creator",
        "karstoderm",
        "karumonix, the rat king",
        "kaseto, orochi archmage",
        "katara, water tribe's hope",
        "kav landseeker",
        "kaya's ghostform",
        "kaya, spirits' justice",
        "kayla's music box",
        "kazandu mammoth",
        "kazandu valley",
        "keen sense",
        "keeper of kookus",
        "keeper of the accord",
        "keeper of the mind",
        "keeper of tresserhorn",
        "keiga, the tide star",
        "kellan joins up",
        "kemba, kha regent",
        "kenrith's transformation",
        "keranos, god of storms",
        "keruga, the macrosage",
        "kess, dissident mage",
        "kessig dire swine",
        "kessig forgemaster",
        "kessig prowler",
        "kestia, the cultivator",
        "ketramose, the new dawn",
        "kezzerdrix",
        "khalni hydra",
        "khan, vengeful heart",
        "kharn the betrayer",
        "khenra eternal",
        "kher keep",
        "kheru goldkeeper",
        "kibo, uktabi prince",
        "kick in the door",
        "kiki-jiki, mirror breaker",
        "kill shot",
        "killmonger, ruthless usurper",
        "kilnmouth dragon",
        "kin-tree invocation",
        "kindled fury",
        "kindly stranger",
        "kindred discovery",
        "kindred dominance",
        "king narfi's betrayal",
        "king solomon's frogs",
        "kinnan, bonder prodigy",
        "kiora's follower",
        "kiora, behemoth beckoner",
        "kiora, the crashing wave",
        "kira nerys, firebrand",
        "kira, great glass-spinner",
        "kird ape",
        "kitchen finks",
        "kitchen imp",
        "kitesail",
        "kitesail corsair",
        "kitesail larcenist",
        "kithkin mourncaller",
        "kitnap",
        "kjeldoran outpost",
        "knight",
        "knight ally",
        "knight of dusk",
        "knight of grace",
        "knight of malice",
        "knight of meadowgrain",
        "knight of the holy nimbus",
        "knight of the pilgrim's road",
        "knight of the white orchid",
        "knighthood",
        "knollspine invocation",
        "knowledge exploitation",
        "knowledge pool",
        "kobolds of kher keep",
        "kodama's reach",
        "kogla, the titan ape",
        "kolaghan's command",
        "kolvori, god of kinship",
        "konda's banner",
        "kor ally",
        "kor celebrant",
        "kor dirge",
        "kor firewalker",
        "kormus bell",
        "korvold, fae-cursed king",
        "korvold, gleeful glutton",
        "kotori, pilot prodigy",
        "kozilek, butcher of truth",
        "kozilek, the great distortion",
        "kraken",
        "kraken hatchling",
        "kraken's eye",
        "krallenhorde wantons",
        "krang, the all-powerful",
        "kranioceros",
        "krark's other thumb",
        "krark's thumb",
        "krark, the thumbless",
        "kraven the hunter",
        "krenko's command",
        "krenko, mob boss",
        "kresh the bloodbraided",
        "kronch wrangler",
        "krovikan vampire",
        "kruphix, god of horizons",
        "kudo, king among bears",
        "kumano's blessing",
        "kumano's pupils",
        "kumano, master yamabushi",
        "kurgadon",
        "kurkesh, onakke ancient",
        "kuro's taken",
        "kusari-gama",
        "kytheon's irregulars",
        "kytheon, hero of akros",
        "lab rats",
        "laboratory maniac",
        "labyrinth of skophos",
        "lacerate flesh",
        "lady loki, agent of chaos",
        "lady octopus, inspired inventor",
        "lae'zel's acrobatics",
        "lae'zel, vlaakith's champion",
        "laelia, the blade reforged",
        "lagac lizard",
        "lagonna-band trailblazer",
        "lair of the hydra",
        "lake of the dead",
        "lambholt butcher",
        "lambholt pacifist",
        "lander",
        "languish",
        "lantern bearer",
        "lantern kami",
        "lanterns' lift",
        "laquatus's champion",
        "lara croft, tomb raider",
        "laserbeak",
        "lashwhip predator",
        "last breath",
        "last gasp",
        "lasting fayth",
        "lathril, blade of the elves",
        "launch the fleet",
        "lava axe",
        "lava burst",
        "lava coil",
        "lava dart",
        "lava spike",
        "lavaglide pathway",
        "lavinia of the tenth",
        "lavinia, azorius renegade",
        "lay claim",
        "lay of the land",
        "lazav, dimir mastermind",
        "lazav, the multifarious",
        "lazotep plating",
        "lead astray",
        "leader, super-genius",
        "leadership vacuum",
        "leafcrown dryad",
        "leatherback baloth",
        "leave no trace",
        "ledger shredder",
        "leech bonder",
        "leeching lurker",
        "legacy weapon",
        "legerdemain",
        "legion's initiative",
        "legion's landing",
        "legions of lim-dul",
        "legitimate businessperson",
        "leonin arbiter",
        "leonin elder",
        "leonin scimitar",
        "leonin shikari",
        "leonin snarecaster",
        "leovold, emissary of trest",
        "lesser masticore",
        "lethal scheme",
        "lethal vapors",
        "level up",
        "ley druid",
        "leyline of abundance",
        "leyline of anticipation",
        "leyline of punishment",
        "leyline of sanctity",
        "leyline of the guildpact",
        "leyline of the void",
        "liability",
        "liberated livestock",
        "liberator, urza's battlethopter",
        "lich's caress",
        "lieutenants of the guard",
        "life // death",
        "life and limb",
        "life of the party",
        "lifecraft awakening",
        "lifecraft engine",
        "lifelink",
        "lifestream's blessing",
        "light of sanction",
        "light-paws, emperor's voice",
        "lightning blast",
        "lightning bolt",
        "lightning coils",
        "lightning crafter",
        "lightning elemental",
        "lightning greaves",
        "lightning helix",
        "lightning mauler",
        "lightning rager",
        "lightning storm",
        "lightning strike",
        "lightstall inquisitor",
        "lignify",
        "likeness looter",
        "likeness of the seeker",
        "liliana of the veil",
        "liliana vess",
        "liliana's caress",
        "liliana's mastery",
        "liliana, death wielder",
        "liliana, death's majesty",
        "liliana, defiant necromancer",
        "liliana, dreadhorde general",
        "liliana, heretical healer",
        "liliana, untouched by death",
        "lingering souls",
        "linvala, keeper of silence",
        "linvala, the preserver",
        "lion sash",
        "lion's eye diamond",
        "lions eye diamond",
        "liquimetal coating",
        "liquimetal torque",
        "lisette, dean of the root",
        "lithoform engine",
        "live fast",
        "live long and prosper",
        "living brain, mechanical marvel",
        "living conundrum",
        "living death",
        "living destiny",
        "living end",
        "living laser",
        "living lore",
        "living plane",
        "living twister",
        "living wall",
        "lizard",
        "lizard blades",
        "lizard, connors's curse",
        "llanowar elves",
        "lluwen, exchange student",
        "lluwen, imperfect naturalist",
        "loading zone",
        "loam dryad",
        "lodestone bauble",
        "loki, the deceiver",
        "lone missionary",
        "lone rider",
        "lonesome unicorn",
        "long list of the ents",
        "long river's pull",
        "long road home",
        "long-forgotten gohei",
        "longhorn sharpshooter",
        "loot, the pathfinder",
        "lord of atlantis",
        "lord of the unreal",
        "lord of the void",
        "lorehold, the historian",
        "lorescale coatl",
        "lost auramancers",
        "lotus field",
        "lotus petal",
        "lovestruck beast",
        "loxodon smiter",
        "loxodon surveyor",
        "loxodon warhammer",
        "loyal apprentice",
        "loyal cathar",
        "loyal sentry",
        "lucius the eternal",
        "lucky clover",
        "lucky offering",
        "lucy maclean, positively armed",
        "ludevic, necrogenius",
        "lumbering megasloth",
        "luminarch ascension",
        "luminarch aspirant",
        "luminous broodmoth",
        "luminous phantom",
        "lunar hatchling",
        "lunarch veteran",
        "lurebound scarecrow",
        "lurking evil",
        "lymph sliver",
        "lynde, cheerful tormentor",
        "lys alana huntmaster",
        "m'baku, jabari chieftain",
        "machinate",
        "madame null, power broker",
        "madblind mountain",
        "maddening hex",
        "maelstrom colossus",
        "maelstrom nexus",
        "maelstrom wanderer",
        "magda, brazen outlaw",
        "mage duel",
        "mage hunters' onslaught",
        "mage-ring network",
        "magebane armor",
        "magewright's stone",
        "magma jet",
        "magma phoenix",
        "magma pummeler",
        "magma spray",
        "magmatic galleon",
        "magmatic insight",
        "magnanimous magistrate",
        "magnetic mine",
        "magnetic theft",
        "magus lucea kane",
        "magus of the balance",
        "magus of the moon",
        "mairsil, the pretender",
        "majestic auricorn",
        "makeshift mannequin",
        "malakir cullblade",
        "malakir rebirth",
        "malevolent hermit",
        "malignus",
        "mammoth spider",
        "man-o'-war",
        "mana cache",
        "mana confluence",
        "mana crypt",
        "mana drain",
        "mana flare",
        "mana leak",
        "mana maze",
        "mana reflection",
        "mana tithe",
        "mana vapors",
        "mana vault",
        "manabarbs",
        "manakin",
        "manalith",
        "manamorphose",
        "manascape refractor",
        "manaweft sliver",
        "maned serval",
        "manifest dread",
        "manor gargoyle",
        "manta riders",
        "mantis rider",
        "mantle of the ancients",
        "map",
        "maralen, fae ascendant",
        "marath, will of the wild",
        "marble chalice",
        "march of progress",
        "march of the machines",
        "march of the multitudes",
        "marchesa's emissary",
        "marchesa's infiltrator",
        "marchesa, resolute monarch",
        "marchesa, the black rose",
        "mardu runemark",
        "mari, the killing quill",
        "marionette apprentice",
        "mariposa military base",
        "maritime guard",
        "mark of asylum",
        "market gnome",
        "markov blademaster",
        "marneus calgar",
        "maro",
        "marrow-gnawer",
        "marsh casualties",
        "marsh hulk",
        "martial glory",
        "martyr of sands",
        "martyr's bond",
        "martyrs of korlis",
        "marvel boy, noh-varr",
        "marvin, murderous mimic",
        "marwyn, the nurturer",
        "maskwood nexus",
        "mass appeal",
        "mass hysteria",
        "massive raid",
        "master biomancer",
        "master of barbs",
        "master of cruelties",
        "master of etherium",
        "master of pearls",
        "master of the feast",
        "master of the pearl trident",
        "master thief",
        "mastercraft raptor",
        "masterwork of ingenuity",
        "masumaro, first to live",
        "matopi golem",
        "matoya, archon elder",
        "matter reshaper",
        "maximize velocity",
        "maximum carnage",
        "mayhem devil",
        "mayor of avabruck",
        "meandering towershell",
        "meathook massacre ii",
        "mech hangar",
        "meddling mage",
        "medomai the ageless",
        "megatron, destructive force",
        "megatron, tyrant",
        "melek, izzet paragon",
        "melira, sylvok outcast",
        "melira, the living cure",
        "melkotian adjudicator",
        "memnarch",
        "memnite",
        "memorial to glory",
        "memory lapse",
        "memory plunder",
        "memory theft",
        "mental misstep",
        "mental note",
        "mephidross vampire",
        "mercadia's downfall",
        "mercenary",
        "merciless eviction",
        "merciless executioner",
        "mercurial transformation",
        "meren of clan nel toth",
        "merfolk",
        "merfolk branchwalker",
        "merfolk looter",
        "merfolk of the pearl trident",
        "merfolk sovereign",
        "merfolk spy",
        "merfolk trickster",
        "merfolk windrobber",
        "merfolk wizard",
        "merieke ri berit",
        "mesmeric fiend",
        "mesmeric orb",
        "metallic mimic",
        "metallic sliver",
        "metamorphic alteration",
        "metamorphic blast",
        "meteor golem",
        "michiko konda, truth seeker",
        "michiko's reign of truth",
        "midnight clock",
        "midnight crusader shuttle",
        "midnight haunting",
        "midnight reaper",
        "midnight scavengers",
        "might of alara",
        "might of old krosa",
        "mikaeus, the lunarch",
        "mikaeus, the unhallowed",
        "mileva, the stalwart",
        "militant angel",
        "millikin",
        "millstone",
        "mimic",
        "mimic vat",
        "mind",
        "mind control",
        "mind grind",
        "mind rake",
        "mind raker",
        "mind rot",
        "mind sculpt",
        "mind shatter",
        "mind sludge",
        "mind stone",
        "mind swords",
        "mind transfer protocol",
        "mind's desire",
        "mind's dilation",
        "mindbreak trap",
        "mindclaw shaman",
        "mindeye drake",
        "mindlink mech",
        "mindreaver",
        "mindslaver",
        "mine worker",
        "minimus containment",
        "minion of the wastes",
        "minister of pain",
        "ministrant of obligation",
        "minotaur aggressor",
        "minsc, beloved ranger",
        "miraculous recovery",
        "mirage mirror",
        "mirari",
        "mirari's wake",
        "mirran crusader",
        "mirri, cat warrior",
        "mirri, weatherlight duelist",
        "mirror box",
        "mirror gallery",
        "mirror golem",
        "mirror mockery",
        "mirror-shield hoplite",
        "mirror-sigil sergeant",
        "mirrorform",
        "mirrorhall mimic",
        "mirrorweave",
        "mirrorworks",
        "mischievous quanar",
        "misdirection",
        "misery's shadow",
        "misfortune",
        "mishra's domination",
        "mishra's factory",
        "mishra's workshop",
        "mishra, claimed by gix",
        "mishra, lost to phyrexia",
        "misleading signpost",
        "misstep",
        "mist leopard",
        "mist raven",
        "mistbind clique",
        "mistcaller",
        "mistcutter hydra",
        "mister immortal",
        "mister negative",
        "mistfire adept",
        "mistform ultimus",
        "misthollow griffin",
        "mistrise village",
        "mizzium mortars",
        "mizzix of the izmagnus",
        "mizzix's mastery",
        "mjolnir, hammer of thor",
        "moan of the unhallowed",
        "moat",
        "mob rule",
        "mobilized district",
        "mogg fanatic",
        "mogg flunkies",
        "mogg infestation",
        "mogis's warhound",
        "molecule man",
        "molten disaster",
        "molten man, inferno incarnate",
        "molten rain",
        "molten sentry",
        "molting snakeskin",
        "momentary blink",
        "momentous fall",
        "momentum breaker",
        "monastery flock",
        "monastery mentor",
        "monastery swiftspear",
        "mondrak, glory dominus",
        "mongrel pack",
        "monk",
        "mons's goblin raiders",
        "monster",
        "monstrous rage",
        "moonblade shinobi",
        "moonhold",
        "moonmist",
        "moonrage brute",
        "moonshadow",
        "moorland inquisitor",
        "moraug, fury of akoum",
        "morbid plunder",
        "morgue burst",
        "moritte of the frost",
        "morningtide's light",
        "morophon, the boundless",
        "morselhoarder",
        "mortality spear",
        "mortician beetle",
        "mortus strider",
        "moseo, vein's new dean",
        "moss viper",
        "mossbridge troll",
        "mossfire valley",
        "mosswort bridge",
        "mountain",
        "mountain goat",
        "mowu, loyal companion",
        "mox amber",
        "mox diamond",
        "mox emerald",
        "mox jet",
        "mox opal",
        "mox pearl",
        "mox ruby",
        "mox sapphire",
        "mox tantalite",
        "mr. foxglove",
        "mu yanling, wind rider",
        "muck rats",
        "muerra, trash tactician",
        "mukotai ambusher",
        "mul daya channelers",
        "mulch",
        "muldrotha, the gravetide",
        "mulldrifter",
        "multani's presence",
        "multani, maro-sorcerer",
        "multiversal passage",
        "mungha wurm",
        "muraganda petroglyphs",
        "murder",
        "murder investigation",
        "murderous cut",
        "murderous redcap",
        "murderous rider",
        "muscle sliver",
        "muse vessel",
        "mutagen connoisseur",
        "mutagenic growth",
        "mutated cultist",
        "mutavault",
        "muzzio, visionary architect",
        "mycosynth golem",
        "mycosynth lattice",
        "myojin of cleansing fire",
        "myojin of grim betrayal",
        "myr",
        "myr enforcer",
        "myr reservoir",
        "myr superion",
        "myr welder",
        "myrkul's edict",
        "myrsmith",
        "mysterious pathlighter",
        "mystic forge",
        "mystic monastery",
        "mystic of the hidden way",
        "mystic reflection",
        "mystic repeal",
        "mystic subdual",
        "mystical teachings",
        "mystical tutor",
        "myth unbound",
        "mythos of illuna",
        "naban, dean of iteration",
        "nacatl outlander",
        "nacatl war-pride",
        "nadier, agent of the duskenel",
        "nadu, winged wisdom",
        "naga eternal",
        "naga vitalist",
        "nahiri's sacrifice",
        "nahiri, forged in fury",
        "nahiri, storm of stone",
        "nahiri, the lithomancer",
        "nameless inversion",
        "nanogene conversion",
        "nantuko husk",
        "nantuko shade",
        "narci, fable singer",
        "narcomoeba",
        "narnam renegade",
        "narrow escape",
        "narset, enlightened master",
        "narset, parter of veils",
        "natural connection",
        "naturalize",
        "nature's claim",
        "nature's will",
        "navigator's compass",
        "naya soulbeast",
        "nazahn, revered bladesmith",
        "nearby planet",
        "nearheath pilgrim",
        "necrobite",
        "necrodominance",
        "necromancy",
        "necromantic summons",
        "necromaster dragon",
        "necropede",
        "necropolis fiend",
        "necroskitter",
        "necrotic ooze",
        "necrotic plague",
        "needle drop",
        "neera, wild mage",
        "nef-crop entangler",
        "nefarious imp",
        "nefashu",
        "negate",
        "neglected heirloom",
        "nekrataal",
        "nekusar, the mindrazer",
        "nelly borca, impulsive accuser",
        "nemesis of mortals",
        "nephalia academy",
        "nerf herder",
        "neriv, crackling vanguard",
        "nessian asp",
        "nessian boar",
        "nessian courser",
        "nest of scarabs",
        "nesting dragon",
        "nether traitor",
        "nether void",
        "nethergoyf",
        "nettle drone",
        "nettle guard",
        "nettle sentinel",
        "nettling imp",
        "neverwinter hydra",
        "new perspectives",
        "new way forward",
        "nexus of fate",
        "nexus wardens",
        "neyam shai murad",
        "neyith of the dire hunt",
        "nicanzil, current conductor",
        "nicol bolas, god-pharaoh",
        "nicol bolas, the arisen",
        "nicol bolas, the ravager",
        "night market guard",
        "night of souls' betrayal",
        "night's whisper",
        "nightdrinker moroii",
        "nighthowler",
        "nightmare",
        "nightmare shepherd",
        "nightshade stinger",
        "nightveil specter",
        "nihiloor",
        "niko defies destiny",
        "nim deathmantle",
        "nimble obstructionist",
        "nimbus maze",
        "nimbus naiad",
        "nimbus wings",
        "nin, the pain artist",
        "ninja teen",
        "nissa of shadowed boughs",
        "nissa revane",
        "nissa, sage animist",
        "nissa, steward of elements",
        "nissa, vastwood seer",
        "nissa, voice of zendikar",
        "nita, forum conciliator",
        "nivix cyclops",
        "nivix guildmage",
        "nivmagus elemental",
        "no admittance",
        "no mercy",
        "no rest for the wicked",
        "no witnesses",
        "noble hierarch",
        "noble stand",
        "nocturnal hunger",
        "nomad mythmaker",
        "norin the wary",
        "norn's annex",
        "not dead after all",
        "not of this world",
        "notion thief",
        "notorious throng",
        "nourishing shoal",
        "novijen sages",
        "nowhere to run",
        "noxious gearhulk",
        "noxious ghoul",
        "noxious hatchling",
        "nuclear fallout",
        "nulldrifter",
        "nullfilterdpwd",
        "nullhide ferox",
        "nykthos paragon",
        "nykthos, shrine to nyx",
        "nylea's emissary",
        "nylea, god of the hunt",
        "nylea, keen-eyed",
        "nyxathid",
        "nyxbloom ancient",
        "nyxborn colossus",
        "nyxborn courser",
        "nyxborn rollicker",
        "o-naginata",
        "oashra cultivator",
        "oath of gideon",
        "oath of jace",
        "oath of kaya",
        "oath of lieges",
        "oath of lim-dul",
        "oath of nissa",
        "oath of teferi",
        "oathkeeper, takeno's daisho",
        "oathsworn knight",
        "ob nixilis of the black oath",
        "ob nixilis reignited",
        "ob nixilis, captive kingpin",
        "ob nixilis, the adversary",
        "ob nixilis, the fallen",
        "ob nixilis, the hate-twisted",
        "ob nixilis, unshackled",
        "obeka, splitter of seconds",
        "obelisk spider",
        "oblivion ring",
        "oblivion sower",
        "obosh, the preypiercer",
        "obscura confluence",
        "obscuring aether",
        "observed stasis",
        "obsessive search",
        "obsidian order operative",
        "obstinate baloth",
        "obzedat's aid",
        "ocelot pride",
        "octavia, living thesis",
        "octopus",
        "ocular halo",
        "odds // ends",
        "officer",
        "ogre battlecaster",
        "ogre resister",
        "ogre slumlord",
        "ojer axonil, deepest might",
        "ojer kaslem, deepest growth",
        "ojer pakpatiq, deepest epoch",
        "ojer taq, deepest foundation",
        "ojutai's command",
        "oketra's monument",
        "okk",
        "okoye, mighty and adored",
        "olag, ludevic's hubris",
        "olivia's attendants",
        "olivia, mobilized for war",
        "oloro, ageless ascetic",
        "omega myr",
        "ominous roost",
        "omnath, locus of mana",
        "omnath, locus of rage",
        "omnibian",
        "omnipresence",
        "omniscience",
        "omo, queen of vesuva",
        "on serra's wings",
        "once upon a time",
        "ondu inversion",
        "ondu rising",
        "ondu skyruins",
        "ondu spiritdancer",
        "one last job",
        "one with nothing",
        "one with the machine",
        "one with the multiverse",
        "one with the stars",
        "one-eyed scarecrow",
        "onyx goblet",
        "ooze",
        "ooze flux",
        "opal palace",
        "opalescence",
        "open communications",
        "open the vaults",
        "open the way",
        "opportunistic dragon",
        "opportunity",
        "opposition agent",
        "oppressive rays",
        "opt",
        "optimus prime, autobot leader",
        "optimus prime, hero",
        "oracle en-vec",
        "oracle of dust",
        "oracle of mul daya",
        "orator of ojutai",
        "orb of dreams",
        "orchard warden",
        "orcish conscripts",
        "orcish farmer",
        "orcish lumberjack",
        "ordeal of heliod",
        "order // chaos",
        "order of midnight",
        "order of the stars",
        "ore gorger",
        "ore-rich stalactite",
        "oreskos swiftclaw",
        "origin spellbomb",
        "orim's chant",
        "ornamental courage",
        "ornithopter",
        "orochi leafcaller",
        "orvar, the all-form",
        "orzhov advokist",
        "orzhov charm",
        "orzhov guildmage",
        "orzhov signet",
        "oscorp industries",
        "oskar, rubbish reclaimer",
        "osseous sticktwister",
        "otharri, suns' glory",
        "otherworldly escort",
        "otherworldly journey",
        "otrimi, the ever-playful",
        "oust",
        "outpost siege",
        "outwit",
        "overbeing of myth",
        "overgrown tomb",
        "overlaid terrain",
        "overloaded mage-ring",
        "overlord of the hauntwoods",
        "overmaster",
        "overwhelming splendor",
        "overwhelming stampede",
        "ovinize",
        "oviya pashiri, sage lifecrafter",
        "owlbear cub",
        "owlin shieldmage",
        "ox",
        "pacifism",
        "pact of negation",
        "pact of the titan",
        "padeem, consul of innovation",
        "padishah emperor shaddam iv",
        "pain // suffering",
        "pain for all",
        "pain seer",
        "painful truths",
        "painter's servant",
        "painter's studio // defaced gallery",
        "pako, arcane retriever",
        "palace guard",
        "palace jailer",
        "palace sentinels",
        "paladin of prahv",
        "paleontologist's pick-axe",
        "palinchron",
        "palisade giant",
        "palladium myr",
        "pallid mycoderm",
        "panglacial wurm",
        "panharmonicon",
        "panic",
        "panther habit",
        "papercraft decoy",
        "paperfin rascal",
        "paradise mantle",
        "paradox haze",
        "parallax nexus",
        "parallax wave",
        "parallel lives",
        "parapet thrasher",
        "pariah's shield",
        "parker luck",
        "parley",
        "parting gust",
        "party dude",
        "party thrasher",
        "past in flames",
        "path of peace",
        "path to exile",
        "pathbreaker ibex",
        "pathbreaker wurm",
        "patron of the akki",
        "patron of the nezumi",
        "patron of the orochi",
        "paupers' cage",
        "pawn of ulamog",
        "pawpatch recruit",
        "peace talks",
        "peach garden oath",
        "pearl medallion",
        "pearled unicorn",
        "peek",
        "peema aether-seer",
        "peer through depths",
        "pelt collector",
        "penance",
        "pensive minotaur",
        "pentarch ward",
        "peregrin took",
        "perilous myr",
        "perimeter captain",
        "permeating mass",
        "pernicious deed",
        "perplex",
        "perplexing chimera",
        "persist",
        "persistent marshstalker",
        "persistent nightmare",
        "pest",
        "pest friend",
        "pestermite",
        "pestilence",
        "pestilent souleater",
        "pestilent spirit",
        "peter parker",
        "peter parker's camera",
        "phabine, boss's confidant",
        "phage the untouchable",
        "phantasmal bear",
        "phantasmal dragon",
        "phantasmal form",
        "phantasmal image",
        "phantom nomad",
        "phantom wurm",
        "pharagax giant",
        "pharika's chosen",
        "pharika's disciple",
        "pharika, god of affliction",
        "phelia, exuberant shepherd",
        "phobian phantasm",
        "photon, mighty marvel",
        "phyrexian",
        "phyrexian arena",
        "phyrexian devourer",
        "phyrexian dragon engine",
        "phyrexian dreadnought",
        "phyrexian germ",
        "phyrexian horror",
        "phyrexian hulk",
        "phyrexian ingester",
        "phyrexian metamorph",
        "phyrexian mite",
        "phyrexian negator",
        "phyrexian obliterator",
        "phyrexian purge",
        "phyrexian rebirth",
        "phyrexian splicer",
        "phyrexian unlife",
        "phyrexian vault",
        "phyrexian walker",
        "phyrexian wurm",
        "phytotitan",
        "pia nalaar",
        "pilgrim of justice",
        "pilgrim's eye",
        "pili-pala",
        "pillage",
        "pillar of flame",
        "pillar of the paruns",
        "pillarfield ox",
        "pincher beetles",
        "pine walker",
        "pinnacle monk",
        "pir, imaginative rascal",
        "pithing needle",
        "pixie guide",
        "pizza face, gastromancer",
        "plagiarize",
        "plague engineer",
        "plains",
        "planar cleansing",
        "planar incision",
        "planar nexus",
        "planar outburst",
        "planar void",
        "planeswalker's mischief",
        "planewide celebration",
        "plant",
        "plargg, dean of chaos",
        "plasma bolt",
        "plateau",
        "plated slagwurm",
        "platinum angel",
        "platinum emperion",
        "play arcanum",
        "play of the game",
        "plow through",
        "plow through reito",
        "plumb the forbidden",
        "poison the cup",
        "polis crusher",
        "political triumph",
        "pollen lullaby",
        "pollen remedy",
        "polluted bonds",
        "polluted cistern // dim oubliette",
        "polukranos, unchained",
        "polymorphous rush",
        "ponder",
        "ponyback brigade",
        "pooling venom",
        "pore over the pages",
        "port town",
        "portable hole",
        "portrait of michiko",
        "possessed portal",
        "possibility storm",
        "postmortem lunge",
        "power surge",
        "power word kill",
        "powerleech",
        "powerstone",
        "pox",
        "pox plague",
        "praetor's grasp",
        "pramikon, sky rampart",
        "precision bolt",
        "precognition field",
        "predatory advantage",
        "prehistoric turtlesaurus",
        "preordain",
        "pressure point",
        "preston, the vanisher",
        "presumed dead",
        "prey upon",
        "price of betrayal",
        "price of fame",
        "price of progress",
        "prickly boggart",
        "priest of the blood rite",
        "priest of titania",
        "priest of yawgmoth",
        "primal clay",
        "primal plasma",
        "primal prayers",
        "primal rage",
        "primeval bounty",
        "primeval spawn",
        "primeval titan",
        "primitive etchings",
        "primordial mist",
        "princess irulan corrino",
        "prismatic omen",
        "privileged position",
        "prized amalgam",
        "prized unicorn",
        "prodigal pyromancer",
        "prodigal sorcerer",
        "profane transfusion",
        "progenitor mimic",
        "progenitus",
        "projektor inspector",
        "promise of loyalty",
        "promise of power",
        "promise of tomorrow",
        "propaganda",
        "proper burial",
        "prophet of kruphix",
        "prophetic bolt",
        "prophetic prism",
        "prosper, tome-bound",
        "prosperity",
        "prosperous innkeeper",
        "prossh, skyraider of kher",
        "protean hydra",
        "protective sphere",
        "proteus staff",
        "proud wildbonder",
        "prowl, pursuit vehicle",
        "prowl, stoic strategist",
        "psionic blast",
        "psychic",
        "psychic intrusion",
        "psychic pickpocket",
        "psychic possession",
        "psychic stimulus",
        "psychic theft",
        "psychic venom",
        "pteramander",
        "public execution",
        "puca's mischief",
        "pull from eternity",
        "pulmonic sliver",
        "pulse of murasa",
        "puncture blast",
        "puppet master",
        "puppet master, string puller",
        "purelace",
        "puresteel paladin",
        "purestrain genestealer",
        "purphoros, god of the forge",
        "push // pull",
        "put",
        "putrefy",
        "putrid goblin",
        "putrid imp",
        "pygmy hippo",
        "pyretic ritual",
        "pyroblast",
        "pyroclasm",
        "pyrogoyf",
        "pyromancer ascension",
        "pyromancer's gauntlet",
        "pyromancer's goggles",
        "pyromania",
        "pyromatics",
        "pyrrhic revival",
        "python",
        "pyxis of pandemonium",
        "qarsi deceiver",
        "qarsi high priest",
        "qarsi sadist",
        "qasali ambusher",
        "quasiduplicate",
        "queen's diamond",
        "quest for the gravelord",
        "questing beast",
        "quicken",
        "quicksand",
        "quicksilver dragon",
        "quicksilver elemental",
        "quicksilver fountain",
        "quicksilver gargantuan",
        "quicksilver, pietro maximoff",
        "quill-blade laureate",
        "quilled charger",
        "quilled slagwurm",
        "quintessential katana",
        "quistis trepe",
        "rabbit",
        "rabid bite",
        "rabid elephant",
        "rack and ruin",
        "radagast the brown",
        "radha, heart of keld",
        "radiant flames",
        "radiant fountain",
        "radiant grace",
        "radiant scrollwielder",
        "radiate",
        "radical idea",
        "raff capashen, ship's mage",
        "raffine's silencer",
        "raffine, scheming seer",
        "rafter demon",
        "rafter demon with spectacle",
        "ragavan, nimble pilferer",
        "raging bull",
        "raging cougar",
        "raging goblin",
        "raging minotaur",
        "raging ravine",
        "raging regisaur",
        "rags // riches",
        "rain of riches",
        "raise dead",
        "raise the alarm",
        "raise the past",
        "rakalite",
        "rakdos cackler",
        "rakdos charm",
        "rakdos ragemutt",
        "rakdos signet",
        "rakshasa debaser",
        "rakshasa vizier",
        "rakshasa's secret",
        "ral zarek",
        "rally the ancestors",
        "rally the monastery",
        "ram through",
        "rambling possum",
        "rampaging rendhorn",
        "rampant frogantua",
        "rampant growth",
        "ramses, assassin lord",
        "ranar the ever-watchful",
        "rancor",
        "ranger's guile",
        "rangers' refueler",
        "rapacious dragon",
        "rapid augmenter",
        "raptor hatchling",
        "rashmi, eternities crafter",
        "rassilon, the war president",
        "rat",
        "ratadrabik of urborg",
        "ratonhnhaketon",
        "rattleclaw mystic",
        "raul, trouble shooter",
        "ravage",
        "ravager of the fells",
        "raven's crime",
        "ravenous chupacabra",
        "ravenous slime",
        "ravenous tyrannosaurus",
        "ray of command",
        "razaketh, the foulblooded",
        "razorclaw bear",
        "razorfield thresher",
        "razortip whip",
        "razorverge thicket",
        "reach of shadows",
        "reach through mists",
        "read the bones",
        "ready // willing",
        "reality ripple",
        "reality scramble",
        "reality shift",
        "reality smasher",
        "reanimate",
        "reap the seagraf",
        "reaper king",
        "reaper of night",
        "reassembling skeleton",
        "rebbec, architect of ascension",
        "rebel",
        "reborn hero",
        "reckless bushwhacker",
        "reckless embermage",
        "reckless fireweaver",
        "reckless stormseeker",
        "reckless waif",
        "reclaim",
        "reclamation sage",
        "recoil",
        "recommission",
        "red herring",
        "red sun's zenith",
        "redcap melee",
        "redeem",
        "redemptor dreadnought",
        "reed richards, smartest man",
        "reef worm",
        "reflecting pool",
        "reflection",
        "reflector mage",
        "reforge the soul",
        "refraction trap",
        "refurbish",
        "regenerate",
        "regeneration",
        "regress",
        "regrowth",
        "reidane, god of the worthy",
        "reincarnation",
        "reins of the vinesteed",
        "reiterate",
        "release the ants",
        "release to the wind",
        "relentless assault",
        "relic of progenitus",
        "relic seeker",
        "relic ward",
        "relic's roar",
        "reliquary tower",
        "relm's sketching",
        "remand",
        "remove a charge counter",
        "remove a fade",
        "remove soul",
        "remove two counters",
        "renegade krasis",
        "renewed faith",
        "repay in kind",
        "repeal",
        "repeat offender",
        "repeated reverberation",
        "repercussion",
        "replenish",
        "replication technique",
        "reprieve",
        "reprobation",
        "reptilian reflection",
        "requisition raid",
        "reset",
        "resolute reinforcements",
        "resourceful defense",
        "rest for the weary",
        "rest in peace",
        "restock",
        "restoration angel",
        "restoration magic",
        "restoration seminar",
        "resurrection orb",
        "retched wretch",
        "retether",
        "retribution of the ancients",
        "return to the ranks",
        "revel in riches",
        "revel in silence",
        "reverberate",
        "revered elder",
        "reversal of fortune",
        "reverse engineer",
        "revitalize",
        "revival // revenge",
        "reviving dose",
        "revoke existence",
        "rewind",
        "reyhan, last of the abzan",
        "rhet-crop spearmaster",
        "rhino's rampage",
        "rhino, terrible trampler",
        "rhonas the indomitable",
        "rhox faithmender",
        "rhox maulers",
        "rhys the redeemed",
        "rhystic cave",
        "rhystic study",
        "rhythm of the wild",
        "ribbons",
        "ricochet trap",
        "rider in need",
        "ridgescale tusker",
        "rielle, the everwise",
        "rift bolt",
        "rikala, homarid king",
        "riku of many paths",
        "riku of two reflections",
        "rimefeather owl",
        "rimescale dragon",
        "rimrock knight",
        "ring of evos isle",
        "rings of brighthearth",
        "riot devils",
        "ripples of potential",
        "ripples of undeath",
        "riptide chronologist",
        "rise and shine",
        "rise from the grave",
        "rise of the dark realms",
        "risen executioner",
        "risen reef",
        "rishadan port",
        "rite of belzenlok",
        "rite of passage",
        "rite of replication",
        "rite of the raging storm",
        "ritual of soot",
        "rivals' duel",
        "river kelpie",
        "river of tears",
        "river song",
        "river song's diary",
        "riverglide pathway",
        "riveteers decoy",
        "roaming throne",
        "robber of the rich",
        "robot domination",
        "robot villain",
        "rocco, street chef",
        "rocket launcher",
        "rocket-powered goblin glider",
        "rockslide elemental",
        "rod of ruin",
        "rograkh, son of rohgahh",
        "rohirrim chargers",
        "roil elemental",
        "role reversal",
        "romulan bird-of-prey",
        "ronin, shadow stalker",
        "roon of the hidden realm",
        "roost seek",
        "root sliver",
        "rooting moloch",
        "rootless yew",
        "rootpath purifier",
        "rootrunner",
        "rootwater commando",
        "rootwater hunter",
        "rootwater matriarch",
        "rootwater shaman",
        "rosheen meanderer",
        "rotcrown ghoul",
        "rouse the mob",
        "rowan kenrith",
        "rowan, scion of war",
        "rowen",
        "royal assassin",
        "ruby medallion",
        "ruhan of the fomori",
        "ruin processor",
        "ruin rat",
        "ruinous path",
        "ruins of trokair",
        "rules of acquisition",
        "rumbling baloth",
        "runadi, behemoth caller",
        "rune of flight",
        "rune of might",
        "rune-scarred demon",
        "runeclaw bear",
        "runed crown",
        "runed halo",
        "runed servitor",
        "runeflare trap",
        "runic armasaur",
        "runic repetition",
        "rushwood herbalist",
        "rusted relic",
        "ruthless cullblade",
        "sacred boon",
        "sacred cat",
        "sacred foundry",
        "sacred ground",
        "sacred wolf",
        "saddled rimestag",
        "sadistic skymarcher",
        "safe passage",
        "safehold elite",
        "saffi eriksdotter",
        "sage of ancient lore",
        "sage of lat-nam",
        "sage of the falls",
        "sage of the maze",
        "sage's reverie",
        "sage-eye harrier",
        "sagu archer",
        "sagu mauler",
        "sagu wildling",
        "saheeli's lattice",
        "saheeli, sublime artificer",
        "sai, master thopterist",
        "sail into the west",
        "sakashima the impostor",
        "sakura-tribe elder",
        "salamander warrior",
        "salt vampire",
        "salvation swan",
        "sami, wildcat captain",
        "samite blessing",
        "samite healer",
        "samurai",
        "sanctifier en-vec",
        "sanctuary blade",
        "sanctuary cat",
        "sanctum lurker",
        "sand warrior",
        "sandbar crocodile",
        "sandman's quicksand",
        "sanguinary mage",
        "sanguine bond",
        "sapphire medallion",
        "saproling",
        "sarek, federation ambassador",
        "sarkhan the masterless",
        "sarkhan's scorn",
        "saruman of many colors",
        "sasaya's essence",
        "sasaya, orochi ascendant",
        "satoru umezawa",
        "satoru, the infiltrator",
        "satyr firedancer",
        "satyr wayfinder",
        "satyr's cunning",
        "sauron, dino devotee",
        "savage alliance",
        "savage beating",
        "savage summoning",
        "savage swipe",
        "savai sabertooth",
        "savannah",
        "savannah lions",
        "saving grasp",
        "savior of ollenbock",
        "savra, queen of the golgari",
        "savvy trader",
        "scab-clan berserker",
        "scalding tarn",
        "scale up",
        "scalebane's elite",
        "scaled wurm",
        "scaleguard sentinels",
        "scalelord reckoner",
        "scandalmonger",
        "scapeshift",
        "scar",
        "scarab of the unseen",
        "scarecrow",
        "scarlet spider, ben reilly",
        "scarlet witch, chaotic avenger",
        "scarwood goblins",
        "scathe zombies",
        "scatter to the winds",
        "scattershot",
        "scavenge",
        "scavenger regent",
        "scavenging ooze",
        "scholar of the lost trove",
        "scion of halaster",
        "scion of ugin",
        "scion of vitu-ghazi",
        "scorched earth",
        "scorching lava",
        "scorching spear",
        "scorn effigy",
        "scourge of nel toth",
        "scourge of the nobilis",
        "scourge of the skyclaves",
        "scourge of valkas",
        "scrapshooter",
        "screaming nemesis",
        "screamreach brawler",
        "screeching bat",
        "screeching scorchbeast",
        "scroll of fate",
        "scroll of isildur",
        "scrounged scythe",
        "scrubland",
        "scryb sprites",
        "sculpted perfection",
        "sculpting steel",
        "scute mob",
        "scythe of the wretched",
        "scytheclaw raptor",
        "sea gate restoration",
        "sea monster",
        "sea of clouds",
        "sea-dasher octopus",
        "seacoast drake",
        "seance",
        "search for azcanta",
        "search for glory",
        "searing blaze",
        "searing blood",
        "searing spear",
        "searing wind",
        "season of gathering",
        "season of loss",
        "seasoned pyromancer",
        "seasons past",
        "seat of the synod",
        "second guess",
        "secret arcade // dusty parlor",
        "secret identity",
        "secret plans",
        "secret rendezvous",
        "secrets of the dead",
        "secure the wastes",
        "security rhox",
        "sedge scorpion",
        "see double",
        "see the truth",
        "seeds of strength",
        "seedship impact",
        "seeker of slaanesh",
        "seer of stolen sight",
        "seething anger",
        "segovian angel",
        "seht's tiger",
        "seifer almasy",
        "seifer, balamb rival",
        "seismic rupture",
        "seismic shudder",
        "sejiri glacier",
        "sejiri merfolk",
        "sejiri shelter",
        "selesnya guildmage",
        "selhoff occultist",
        "selvala, explorer returned",
        "selvala, heart of the wilds",
        "sen triplets",
        "sengir vampire",
        "sentinel sarah lyons",
        "sentinel spider",
        "sentinel tower",
        "senu, keen-eyed protector",
        "sephiroth, fabled soldier",
        "sepulchral primordial",
        "seraph",
        "serene sleuth",
        "sergeant john benton",
        "serpent warrior",
        "serpentine ambush",
        "serra angel",
        "serra ascendant",
        "serra avenger",
        "serra faithkeeper",
        "serra paragon",
        "serra zealot",
        "serra's blessing",
        "serra's sanctum",
        "serum visions",
        "servant of the scale",
        "servo",
        "servo exhibition",
        "set adrift",
        "sethron, hurloon general",
        "seton, krosan protector",
        "settle beyond reality",
        "seven of nine",
        "sevinne's reclamation",
        "sewer nemesis",
        "shadow of the goblin",
        "shadow of the grave",
        "shadow puppeteers",
        "shadow slice",
        "shadowbane",
        "shadowborn apostle",
        "shadowfeed",
        "shadowgrange archfiend",
        "shai-hulud",
        "shaile, dean of radiance",
        "shalai, voice of plenty",
        "shallow grave",
        "shaman en-kor",
        "shambling ghoul",
        "shambling vent",
        "shanid, sleepers' scourge",
        "shape stealer",
        "shapers of nature",
        "shapeshifter",
        "shard",
        "sharding sphinx",
        "share the spoils",
        "shared animosity",
        "shark",
        "shark typhoon",
        "sharkey, tyrant of the shire",
        "sharuum the hegemon",
        "shatter",
        "shatterskull smashing",
        "shatterstorm",
        "shay cormac",
        "shell of the last kappa",
        "shelldock isle",
        "shelob, child of ungoliant",
        "sheoldred",
        "sheoldred, whispering one",
        "shield broker",
        "shielded passage",
        "shieldmage elder",
        "shields up!",
        "shifting loyalties",
        "shifting shadow",
        "shifting woodland",
        "shiko, paragon of the way",
        "shimmer myr",
        "shinen of life's roar",
        "shipwreck sentry",
        "shire scarecrow",
        "shirei, shizo's caretaker",
        "shivan dragon",
        "shivan hellkite",
        "shivan meteor",
        "shivan sand-mage",
        "shizuko, caller of autumn",
        "shock",
        "shoot the sheriff",
        "shore leave planet",
        "shorikai, genesis engine",
        "short sword",
        "show and tell",
        "show of confidence",
        "showdown of the skalds",
        "shower of coals",
        "shower of sparks",
        "showstopper",
        "shrapnel blast",
        "shred memory",
        "shriekmaw",
        "shrine of boundless growth",
        "shrine of the forsaken gods",
        "shrivel",
        "shuko",
        "siani, eye of the storm",
        "sickle ripper",
        "sidewinder naga",
        "sidisi, brood tyrant",
        "sidisi, undead vizier",
        "siege mastodon",
        "siege rhino",
        "siege-gang commander",
        "sift",
        "sift through sands",
        "sigarda's aid",
        "sigarda's splendor",
        "sigarda, host of herons",
        "sightless brawler",
        "sightless ghoul",
        "sigil captain",
        "sigil tracer",
        "sigiled paladin",
        "sigiled starfish",
        "sign in blood",
        "signal pest",
        "sigurd, jarl of ravensthorpe",
        "silence",
        "silence the believers",
        "silent arbiter",
        "silent artisan",
        "silent departure",
        "silent skimmer",
        "silent-chant zubera",
        "silkwrap",
        "silumgar butcher",
        "silumgar scavenger",
        "silumgar, the drifting death",
        "silvar, devourer of the free",
        "silver myr",
        "silver surfer, galactus's herald",
        "silver-fur master",
        "silvercoat lion",
        "silverfur partisan",
        "silvergill adept",
        "silverquill, the disputant",
        "simian spirit guide",
        "simic ascendancy",
        "simic charm",
        "simic guildmage",
        "simic sky swallower",
        "singing bell strike",
        "sinister concierge",
        "sink into stupor",
        "sinkhole",
        "sinner's judgment",
        "sinuous predator",
        "siona, captain of the pyleas",
        "siphon insight",
        "siren's ruse",
        "six",
        "skarrgan firebird",
        "skeleton crew",
        "skeleton pirate",
        "skewer the critics",
        "skimming strike",
        "skittish valesk",
        "skizzik",
        "skophos warleader",
        "skullbriar, the walking grave",
        "skullclamp",
        "skullcrack",
        "sky ruin drake",
        "sky spirit",
        "skycat sovereign",
        "skyclave cleric",
        "skycoach waypoint",
        "skyfire kirin",
        "skyfire phoenix",
        "skyhunter skirmisher",
        "skyknight vanguard",
        "skylasher",
        "skyline cascade",
        "skyraker giant",
        "skyrider patrol",
        "skyrider trainee",
        "skyshroud elf",
        "skyshroud lookout",
        "skyway robber",
        "slaughter specialist",
        "slave of bolas",
        "slayer's cleaver",
        "sleep",
        "sleight of hand",
        "slicer, high-speed antagonist",
        "slicer, hired muscle",
        "slick sequence",
        "slimebind",
        "slip out the back",
        "slippery bogle",
        "slither blade",
        "sliver",
        "sliver construct",
        "sliver hive",
        "sliver hivelord",
        "sliver overlord",
        "sludge titan",
        "slumbering trudge",
        "smallpox",
        "smaug",
        "smelt-ward gatekeepers",
        "smile at death",
        "smirking spelljacker",
        "smog elemental",
        "smokebraider",
        "smoky lounge // misty salon",
        "smoldering stagecoach",
        "smoldering werewolf",
        "smothering abomination",
        "smothering tithe",
        "smuggler's copter",
        "smuggler's share",
        "snake",
        "snapcaster mage",
        "snapping drake",
        "snare thopter",
        "sneak attack",
        "sneaky snacker",
        "snow-covered forest",
        "snow-covered island",
        "snow-covered mountain",
        "snow-covered plains",
        "snow-covered swamp",
        "snuff out",
        "soaring lightbringer",
        "sol ring",
        "sol talisman",
        "soldevi excavations",
        "soldevi golem",
        "soldevi sentry",
        "soldier",
        "soldier military program",
        "soldier of fortune",
        "soldier of the pantheon",
        "solemn simulacrum",
        "solemnity",
        "solitary camel",
        "solitude",
        "soltari visionary",
        "solved",
        "somberwald alpha",
        "somberwald dryad",
        "song of the dryads",
        "sonorous howlbonder",
        "soothing balm",
        "sorceress's schemes",
        "sorcerous squall",
        "sorin of house markov",
        "sorin's vengeance",
        "sorin, lord of innistrad",
        "sorin, ravenous neonate",
        "sorin, solemn visitor",
        "soul burn",
        "soul collector",
        "soul conduit",
        "soul feast",
        "soul foundry",
        "soul reap",
        "soul seizer",
        "soul separator",
        "soul snuffers",
        "soul summons",
        "soul warden",
        "soul's attendant",
        "soul's fire",
        "soul's majesty",
        "soul-scar mage",
        "soulblast",
        "soulbright flamekin",
        "soulcoil viper",
        "soulfire grand master",
        "soulflayer",
        "soulherder",
        "soulmender",
        "soulstinger",
        "soundwave, sonic spy",
        "soundwave, superior captain",
        "south pole voyager",
        "southern elephant",
        "sovereigns of lost alara",
        "sower of temptation",
        "sp//dr, piloted by peni",
        "spark double",
        "spark spray",
        "sparkmage apprentice",
        "sparkshaper visionary",
        "spatial binding",
        "spatial contortion",
        "spear of heliod",
        "specter's wail",
        "spectra ward",
        "spectral bears",
        "spectral lynx",
        "spectral procession",
        "spectral snatcher",
        "speedway fanatic",
        "spell queller",
        "spell rupture",
        "spell snare",
        "spellbook",
        "spelleater wolverine",
        "spellskite",
        "spellstutter sprite",
        "spelltwine",
        "spellweaver volute",
        "sphere of resistance",
        "sphere of safety",
        "sphinx of the second sun",
        "sphinx's decree",
        "sphinx's tutelage",
        "spider",
        "spider-islanders",
        "spider-man noir",
        "spider-punk",
        "spider-slayer, hatred honed",
        "spider-verse",
        "spidersilk armor",
        "spiked baloth",
        "spiked corridor // torture pit",
        "spikeshot elder",
        "spikewheel acrobat",
        "spikewheel acrobat with spectacle",
        "spirit",
        "spirit link",
        "spirit mantle",
        "spirit mirror",
        "spirit of resilience",
        "spirit of the labyrinth",
        "spirit warrior",
        "spirit water revival",
        "spirited companion",
        "spiritual visit",
        "spiteful shadows",
        "spiteful squad",
        "spitemare",
        "spitting image",
        "splash portal",
        "splendor mare",
        "splinter twin",
        "spock, voice of reason",
        "spoils of war",
        "spore frog",
        "sporeback troll",
        "sporogenesis",
        "spotter thopter",
        "spreading plague",
        "spreading seas",
        "spring",
        "spring // mind",
        "spring-loaded sawblades",
        "springheart nantuko",
        "sprout",
        "spymaster's vault",
        "squandered resources",
        "squee's embrace",
        "squee, the immortal",
        "squelch",
        "squire",
        "squirming emergence",
        "squirrel",
        "sram's expertise",
        "ss4-plains",
        "stalwart successor",
        "stampede surfer",
        "stampeding elk herd",
        "stampeding rhino",
        "star pupil",
        "starfield mystic",
        "starfield of nyx",
        "starfield vocalist",
        "starseer mentor",
        "startled awake",
        "starving revenant",
        "stasis",
        "stasis snare",
        "staunch defenders",
        "stave off",
        "steadfast guard",
        "steadfast sentinel",
        "steady progress",
        "steal artifact",
        "steal enchantment",
        "steam vents",
        "steel golem",
        "steel hellkite",
        "steel overseer",
        "steel squirrel",
        "steelbane hydra",
        "stern constable",
        "stern judge",
        "stern scolding",
        "steward of the harvest",
        "stifle",
        "sting, bilbo's sword",
        "stinging study",
        "stinkdrinker bandit",
        "stinkweed imp",
        "stir the sands",
        "stitcher's graft",
        "stitcher's supplier",
        "stock up",
        "stoic champion",
        "stoke the flames",
        "stolen goods",
        "stolen identity",
        "stomp",
        "stomping ground",
        "stone golem",
        "stone haven medic",
        "stone haven outfitter",
        "stone rain",
        "stonebinder's familiar",
        "stonecoil serpent",
        "stoneforge mystic",
        "stonework puma",
        "stonewright",
        "storage matrix",
        "storied veteran",
        "storm cauldron",
        "storm crow",
        "storm herald",
        "storm of memories",
        "storm of saruman",
        "storm of souls",
        "storm the seedcore",
        "storm the vault",
        "storm's wrath",
        "storm, queen of wakanda",
        "storm-charged slasher",
        "storm-kiln artist",
        "stormbreath dragon",
        "stormcatch mentor",
        "stormfront pegasus",
        "stormfront riders",
        "stormtide leviathan",
        "storrev, devkarin lich",
        "story circle",
        "stranglehold",
        "strangleroot geist",
        "strangling grasp",
        "street wraith",
        "streetwise negotiator",
        "strength of the harvest",
        "strict proctor",
        "strike it rich",
        "strionic resonator",
        "strip mine",
        "strix serenade",
        "stroke of midnight",
        "strongarm tactics",
        "stronghold assassin",
        "struggle for project purity",
        "stuffy doll",
        "su-chi",
        "sublime archangel",
        "sublime epiphany",
        "subtle strike",
        "sudden disappearance",
        "sudden salvation",
        "sudden shock",
        "sultai soothsayer",
        "summon the school",
        "summon: bahamut",
        "summon: fenrir",
        "summon: knights of round",
        "summoner's egg",
        "sun droplet",
        "sun's bounty",
        "sunbird effigy",
        "sunbird standard",
        "sundering archaic",
        "sundering titan",
        "sundial of the infinite",
        "sunforger",
        "sunglasses of urza",
        "sungrass prairie",
        "sunhome enforcer",
        "sunken ruins",
        "sunscape battlemage",
        "sunscorch regent",
        "sunscorched desert",
        "sunspine lynx",
        "suntail hawk",
        "super shredder",
        "superior spider-man",
        "supernatural stamina",
        "supplant form",
        "suppression field",
        "suppression ray",
        "supreme verdict",
        "suq'ata lancer",
        "surge of salvation",
        "surgical extraction",
        "surgical suite // hospital room",
        "surging dementia",
        "surrakar marauder",
        "surveillance monitor",
        "survive the night",
        "survivor",
        "sutured ghoul",
        "svogthos, the restless tomb",
        "swab goblin",
        "swamp",
        "swan song",
        "swans of bryn argoll",
        "swarm intelligence",
        "swarm surge",
        "swarming goblins",
        "swashbuckler extraordinaire",
        "swat away",
        "sweet-gum recluse",
        "sweltering suns",
        "swift reconfiguration",
        "swift warkite",
        "swiftblade vindicator",
        "swiftfoot boots",
        "switcheroo",
        "sword of feast and famine",
        "sword of fire and ice",
        "sword of the meek",
        "sword of the realms",
        "sword of vengeance",
        "sword of war and peace",
        "swords to plowshares",
        "sydri, galvanic genius",
        "sylvan advocate",
        "sylvan caryatid",
        "sylvan echoes",
        "sylvan library",
        "sylvok explorer",
        "symbiotic deployment",
        "synod centurion",
        "synod sanctum",
        "synth infiltrator",
        "synthesis pod",
        "syphon mind",
        "syr carah, the bold",
        "syr gwyn, hero of ashvale",
        "syr konrad, the grim",
        "syr vondam, sunstar exemplar",
        "syrix, carrier of the flame",
        "tactical officer",
        "tadeas, juniper ascendant",
        "tah-crop elite",
        "tahngarth, first mate",
        "taiga",
        "taigam, master opportunist",
        "take into custody",
        "take the bait",
        "takklemaggot",
        "tale of tinuviel",
        "talent of the telepath",
        "talisman of progress",
        "talon gates of madara",
        "talrand, sky summoner",
        "tamanoa",
        "tamiyo's compleation",
        "tamiyo's journal",
        "tamiyo, compleated sage",
        "tamiyo, field researcher",
        "tamiyo, inquisitive student",
        "tamiyo, seasoned scholar",
        "tamiyo, the moon sage",
        "tamiyo, upriser crowned",
        "tana, the bloodsower",
        "tangled florahedron",
        "tangled florahedron // tangled vale",
        "tangleweave armor",
        "tannuk, steadfast second",
        "tapestry warden",
        "targ wrangler",
        "tariff",
        "tarmogoyf",
        "tarrian's journal",
        "tasigur, the golden fang",
        "task mage assembly",
        "taskmaster, mercenary mimic",
        "tasseled dromedary",
        "taste of blood",
        "taster of wares",
        "tatsumasa, the dragon's fang",
        "tatterkite",
        "taunt from the rampart",
        "tavern ruffian",
        "tavern smasher",
        "tavern swindler",
        "tawnos's coffin",
        "tear",
        "tectonic hazard",
        "teferi's imp",
        "teferi's protection",
        "teferi's realm",
        "teferi's reproach",
        "teferi's response",
        "teferi's time twist",
        "teferi's veil",
        "teferi, hero of dominaria",
        "teferi, mage of zhalfir",
        "teferi, master of time",
        "teferi, time raveler",
        "teferi, timeless voyager",
        "tel-jilad fallen",
        "tell me what you see",
        "tempered sliver",
        "tempered steel",
        "temple garden",
        "temple of civilization",
        "temple of cultivation",
        "temple of cyclical time",
        "temple of enlightenment",
        "temple of khonshu",
        "temple of power",
        "temple of the dead",
        "temporal firestorm",
        "temporal isolation",
        "temporal mastery",
        "tempt with immortality",
        "tenacious underdog",
        "tendrils of agony",
        "tenth district hero",
        "tephraderm",
        "terastodon",
        "tergrid's lantern",
        "tergrid, god of fright",
        "tergrid, god of fright // tergrid's lantern",
        "terminate",
        "terminus",
        "terra eternal",
        "terra ravager",
        "terramorphic expanse",
        "terrasymbiosis",
        "terrific team-up",
        "territorial bruntar",
        "territory forge",
        "terror",
        "test of faith",
        "test of talents",
        "tetsuko umezawa, pursuer",
        "tetsuo, imperial champion",
        "tevesh szat, doom of fools",
        "teysa karlov",
        "teysa, envoy of ghosts",
        "tezzeret's gambit",
        "tezzeret, betrayer of flesh",
        "thada adel, acquisitor",
        "thalakos seer",
        "thalia, guardian of thraben",
        "thalia, heretic cathar",
        "thatcher revolt",
        "thaumatic compass",
        "the abyss",
        "the aesir escape valhalla",
        "the akroan war",
        "the argent etchings",
        "the battle of bywater",
        "the best of both worlds",
        "the big idea",
        "the borg queen",
        "the caretaker",
        "the cauldron of eternity",
        "the clone saga",
        "the creation of avacyn",
        "the curse of fenric",
        "the dalek emperor",
        "the day of the doctor",
        "the death of gwen stacy",
        "the eagles are coming!",
        "the elder dragon war",
        "the eldest reborn",
        "the end",
        "the enigma jewel",
        "the eternal wanderer",
        "the first doctor",
        "the gitrog monster",
        "the hive",
        "the horus heresy",
        "the immortal sun",
        "the jolly balloon man",
        "the last agni kai",
        "the last ronin's technique",
        "the legend of kyoshi",
        "the locust god",
        "the long reach of night",
        "the masamune",
        "the meathook massacre",
        "the mechanist, aerial artisan",
        "the mightstone and weakstone",
        "the millennium calendar",
        "the mimeoplasm",
        "the mindskinner",
        "the myriad pools",
        "the ninth doctor",
        "the omenkeel",
        "the one ring",
        "the ozolith",
        "the phasing of zhalfir",
        "the princess takes flight",
        "the prismatic bridge",
        "the reaver cleaver",
        "the red terror",
        "the ruinous powers",
        "the scarab god",
        "the second doctor",
        "the sensational she-hulk",
        "the serpent society",
        "the sixth doctor",
        "the skullspore nexus",
        "the soul stone",
        "the spear of bashenga",
        "the spot, living portal",
        "the tarrasque",
        "the thirteenth doctor",
        "the triumph of anax",
        "the true scriptures",
        "the unspeakable",
        "the ur-dragon",
        "the ur-sphinx",
        "the war games",
        "the wise mothman",
        "the world tree",
        "the wretched",
        "there and back again",
        "thermal glider",
        "thief of existence",
        "thieves' auction",
        "thieving amalgam",
        "thieving magpie",
        "thieving skydiver",
        "thijarian witness",
        "thing in the ice",
        "think twice",
        "thirst for meaning",
        "this town ain't big enough",
        "thopter",
        "thopter engineer",
        "thopter foundry",
        "thopter spy network",
        "thor, asgard's avenger",
        "thorn elemental",
        "thorn of the black rose",
        "thornscape battlemage",
        "thought courier",
        "thought harvester",
        "thought reflection",
        "thought scour",
        "thought shucker",
        "thought vessel",
        "thought-knot seer",
        "thoughtcast",
        "thoughtseize",
        "thousand moons smithy",
        "thousand-year storm",
        "thraben doomsayer",
        "thraben inspector",
        "thragtusk",
        "thran dynamo",
        "thran golem",
        "thran portal",
        "thran vigil",
        "thrashing brontodon",
        "thrasios, triton hero",
        "thrasta, tempest's roar",
        "threads of disloyalty",
        "threaten",
        "three bowls of porridge",
        "three tree mascot",
        "threefold signal",
        "thrill of possibility",
        "thrill-kill disciple",
        "thriving moor",
        "thromok the insatiable",
        "throne of death",
        "throne of eldraine",
        "throne of the god-pharaoh",
        "throne of the high city",
        "through the breach",
        "thrull",
        "thrull wizard",
        "thrumming stone",
        "thunderbolt",
        "thunderbreak regent",
        "thundering giant",
        "thunderous might",
        "thunderous wrath",
        "tibalt, cosmic impostor",
        "tibalt, rakish instigator",
        "tibalt, the fiend-blooded",
        "tidechannel pathway",
        "tidehollow sculler",
        "tiller engine",
        "timber shredder",
        "timberland guide",
        "time and tide",
        "time stop",
        "time walk",
        "time warp",
        "timecrafting",
        "timeline culler",
        "tin street hooligan",
        "tinder farm",
        "tinder wall",
        "tine shrike",
        "tinybones, the pickpocket",
        "tireless hauler",
        "tireless tracker",
        "titan's presence",
        "titania, gaea incarnate",
        "titania, voice of gaea",
        "titanic growth",
        "titans' nest",
        "together forever",
        "toggo, goblin weaponsmith",
        "tolaria west",
        "tolarian contempt",
        "tolarian drake",
        "tomakul honor guard",
        "tomb of urami",
        "tombstone stairwell",
        "tome scour",
        "tomik, distinguished advokist",
        "tomik, orzhov lawmage",
        "tooth and claw",
        "tooth and nail",
        "toph, the first metalbender",
        "topography tracker",
        "toralf's hammer",
        "toralf, god of fury",
        "torbran, thane of red fell",
        "torch the tower",
        "torgaar, famine incarnate",
        "torgal, a fine hound",
        "torment of hailfire",
        "tormented soul",
        "tormenting voice",
        "tormod's crypt",
        "torpor orb",
        "torrent of stone",
        "torrential gearhulk",
        "tortoise formation",
        "tortured existence",
        "touch of moonglove",
        "tovolar, dire overlord",
        "tovolar, the midnight scourge",
        "toxic deluge",
        "toxic nim",
        "trading post",
        "tragic slip",
        "train of thought",
        "trained caracal",
        "trained jackal",
        "training grounds",
        "tranquil cove",
        "tranquil thicket",
        "transcendent envoy",
        "transcendent master",
        "transgress the mind",
        "transpose",
        "transwarp hub",
        "trap runner",
        "traproot kami",
        "traveler's cloak",
        "traveling chocobo",
        "traveling plague",
        "traverse eternity",
        "traxos, scourge of kroog",
        "treacherous pit-dweller",
        "treachery",
        "treasonous ogre",
        "treasure",
        "treasure cove",
        "treasure cruise",
        "treasure vault",
        "treats to share",
        "tree monkey",
        "tree of perdition",
        "tree of tales",
        "treetop village",
        "tremor",
        "trial of a time lord",
        "tribal unity",
        "tribute to hunger",
        "trigon of corruption",
        "trinisphere",
        "triton tactics",
        "triumph of the hordes",
        "triumphant chomp",
        "tromokratis",
        "tropical island",
        "trostani discordant",
        "trostani, selesnya's voice",
        "trostani, three whispers",
        "troublemaker ouphe",
        "trove of temptation",
        "true conviction",
        "trueheart twins",
        "trumpeting carnosaur",
        "trusted forcemage",
        "trusty machete",
        "tsabo's decree",
        "tundra",
        "tune the narrative",
        "tunnel",
        "tunnel ignus",
        "turn // burn",
        "turn against",
        "turn to frog",
        "turn to mist",
        "turn to slag",
        "turnabout",
        "turncoat kunoichi",
        "turntimber basilisk",
        "turntimber sower",
        "turntimber symbiosis",
        "tusked colossodon",
        "tuvasa the sunlit",
        "twice upon a time",
        "twiddle",
        "twilight mire",
        "twinblade geist",
        "twinblade invocation",
        "twincast",
        "twinflame travelers",
        "twinmaw stormbrood",
        "twinning glass",
        "twinning staff",
        "twists and turns",
        "two-handed axe",
        "two-headed giant",
        "two-headed sliver",
        "twofold intent",
        "tymaret, chosen from death",
        "typhoid mary, fractured",
        "typhoid rats",
        "tyrant of valakut",
        "tyrant's choice",
        "tyvar kell",
        "tyvar the bellicose",
        "u.s.s. defiant, mirror migrant",
        "u.s.s. voyager, lone wanderer",
        "uba mask",
        "ugin's insight",
        "ugin's mastery",
        "ugin, the spirit dragon",
        "ulalek, fused atrocity",
        "ulamog's crusher",
        "ulamog, the ceaseless hunger",
        "ulamog, the defiler",
        "ulamog, the infinite gyre",
        "uldaros theorix",
        "ulrich, uncontested alpha",
        "ultimate price",
        "ultron drone",
        "ultron, artificial malevolence",
        "ultron, unlimited",
        "umara skyfalls",
        "umara wizard",
        "umezawa's jitte",
        "unable to scream",
        "unbound flourishing",
        "unbreakable bond",
        "unbreathing horde",
        "unburial rites",
        "undead leotau",
        "underground sea",
        "undergrowth champion",
        "underworld breach",
        "underworld cerberus",
        "underworld dreams",
        "undiscovered paradise",
        "undying evil",
        "unearth",
        "unesh, criosphinx sovereign",
        "unexpectedly absent",
        "unfinished business",
        "unfortunate accident",
        "unhallowed cathar",
        "unhallowed pact",
        "unholy hunger",
        "unholy indenture",
        "unholy strength",
        "unidentified hovership",
        "unified front",
        "unimpeded trespasser",
        "uninvited geist",
        "universal automaton",
        "unknown shores",
        "unleash the inferno",
        "unlicensed disintegration",
        "unlicensed hearse",
        "unlucky witness",
        "unnatural selection",
        "unnatural speed",
        "unpredictable cyclone",
        "unscrupulous contractor",
        "unscythe, killer of kings",
        "unseal the necropolis",
        "unsettled mariner",
        "unshakable tail",
        "unstable amulet",
        "unsubstantiate",
        "unsummon",
        "untamed hunger",
        "untamed wilds",
        "unwavering initiate",
        "unwinding clock",
        "uphill battle",
        "upwelling",
        "urborg scavengers",
        "urborg stalker",
        "urborg, tomb of yawgmoth",
        "urianger augurelt",
        "uro, titan of nature's wrath",
        "urza's incubator",
        "urza's mine",
        "urza's power plant",
        "urza's ruinous blast",
        "urza's saga",
        "urza's tower",
        "urza, lord high artificer",
        "urza, lord protector",
        "urza, planeswalker",
        "utopia sprawl",
        "utter end",
        "uvilda, dean of perfection",
        "val, marooned surveyor",
        "valakut awakening",
        "valakut, the molten pinnacle",
        "valentin, dean of the vein",
        "valgavoth's lair",
        "valgavoth, terror eater",
        "valiant rescuer",
        "valki, god of lies",
        "valkyrie's call",
        "valley rally",
        "valor of the worthy",
        "vampire",
        "vampire aristocrat",
        "vampire bats",
        "vampire hexmage",
        "vampire lacerator",
        "vampire nighthawk",
        "vampire scrivener",
        "vampiric rites",
        "vandalblast",
        "vanish into eternity",
        "vanish into memory",
        "vaporkin",
        "varchild, betrayer of kjeldor",
        "varolz, the scar-striped",
        "vastwood gorger",
        "vastwood zendikon",
        "vault 112: sadistic simulation",
        "vazi, keen negotiator",
        "vedalken mastermind",
        "vedalken orrery",
        "vedalken outlander",
        "vedalken shackles",
        "vehicle",
        "veil of secrecy",
        "veil of summer",
        "veilborn ghoul",
        "veiled ascension",
        "venerable monk",
        "venerated loxodon",
        "venerated rotpriest",
        "vengeful pharaoh",
        "vengeful strangler",
        "vengeful townsfolk",
        "venom sliver",
        "venom's hunger",
        "venom, lethal protector",
        "venser, fervent forger",
        "venser, the sojourner",
        "verazol, the split current",
        "verdant catacombs",
        "verdant force",
        "verdant succession",
        "verdeloth the ancient",
        "verge rangers",
        "verity circle",
        "verrak, warped sengir",
        "vessel of the all-consuming",
        "vesuva",
        "vesuvan doppelganger",
        "vesuvan shapeshifter",
        "veteran cavalier",
        "veteran's sidearm",
        "vigor mortis",
        "vihaan, goldwaker",
        "vile aggregate",
        "vile entomber",
        "village rites",
        "villainous wealth",
        "vindicate",
        "vindictive lich",
        "vines of vastwood",
        "violent outburst",
        "viridian joiner",
        "viridian longbow",
        "virtue of knowledge",
        "virtue of loyalty",
        "virulent sliver",
        "virulent wound",
        "visara the dreadful",
        "viscera seer",
        "vitu-ghazi",
        "vivi ornitier",
        "vivid creek",
        "vivien reid",
        "vivien, arkbow ranger",
        "vivien, champion of the wilds",
        "vivien, monsters' advocate",
        "vizier of remedies",
        "vizier of the anointed",
        "vizier of the menagerie",
        "vizier of tumbling sands",
        "vizzerdrix",
        "vodalian arcanist",
        "vodalian hexcatcher",
        "vohar, vodalian desecrator",
        "voice of resurgence",
        "void attendant",
        "void snare",
        "void winnower",
        "voidpouncer",
        "voidslime",
        "voja, jaws of the conclave",
        "volatile arsonist",
        "volatile stormdrake",
        "volcanic dragon",
        "volcanic geyser",
        "volcanic hammer",
        "volcanic island",
        "voldaren pariah",
        "volo, guide to monsters",
        "volrath's curse",
        "volrath's shapeshifter",
        "volrath's stronghold",
        "volrath, the shapestealer",
        "volt charge",
        "volt-charged berserker",
        "voltaic key",
        "voltaic visionary",
        "vona's hunger",
        "voq, torchbearer",
        "voracious brood",
        "voracious wurm",
        "vorapede",
        "vorinclex, monstrous raider",
        "vorinclex, voice of hunger",
        "vorpal sword",
        "vraska the unseen",
        "vraska, betrayal's sting",
        "vraska, the silencer",
        "vrondiss, rage of ancients",
        "vulpikeet",
        "vulshok morningstar",
        "wake the dead",
        "wake the past",
        "wake to slaughter",
        "walker of the grove",
        "walking ballista",
        "walking bulwark",
        "walking corpse",
        "walking sarcophagus",
        "wall of air",
        "wall of blossoms",
        "wall of deceit",
        "wall of denial",
        "wall of dust",
        "wall of essence",
        "wall of frost",
        "wall of omens",
        "wall of pine needles",
        "wall of roots",
        "wall of spears",
        "wall of stone",
        "wall of tanglecord",
        "wall of wood",
        "waltz of rage",
        "wan shi tong, librarian",
        "wand of the worldsoul",
        "wand of vertebrae",
        "wandering mage",
        "wandertale mentor",
        "war elemental",
        "war elephant",
        "war falcon",
        "war horn",
        "warbringer",
        "warclamp mastiff",
        "ward of piety",
        "ward sliver",
        "warden of the first tree",
        "warden of the wall",
        "warmind infantry",
        "warp world",
        "warpath ghoul",
        "warren instigator",
        "warrior",
        "warrior angel",
        "warstorm surge",
        "wasp",
        "wasteland",
        "wasteland strangler",
        "wastes",
        "wastescape battlemage",
        "watcher for tomorrow",
        "watcher in the web",
        "watchwolf",
        "water elemental",
        "waterbender's restoration",
        "waterfall aerialist",
        "waterkin shaman",
        "watery grave",
        "wave of vitriol",
        "wax // wane",
        "waxmane baku",
        "waylay",
        "weapon rack",
        "weapon surge",
        "wear",
        "wear // tear",
        "weathered sentinels",
        "weatherseed totem",
        "weeping angel",
        "weequay beastmaster",
        "weird",
        "welcome home",
        "welcome to . . .",
        "welcome to the fold",
        "welcoming vampire",
        "well",
        "well of knowledge",
        "werewolf of ancient hunger",
        "werewolf ransacker",
        "wernog, rider's chaplain",
        "westvale abbey",
        "westvale cult leader",
        "whale",
        "what must be done",
        "wheel of fortune",
        "wheel of misfortune",
        "wheel of sun and moon",
        "whetstone",
        "whetwheel",
        "whip of erebos",
        "whipflare",
        "whipgrass entangler",
        "whiplash wordsmith",
        "whirlwind denial",
        "whispers of the muse",
        "whispersilk cloak",
        "whispersteel dagger",
        "whisperwood elemental",
        "white glove gourmand",
        "white knight",
        "white sun's twilight",
        "white ward",
        "whitesun's passage",
        "whtz, the bibliophile",
        "wicked",
        "wicked role",
        "wicker witch",
        "wickersmith's tools",
        "widespread panic",
        "wight of precinct six",
        "wild defiance",
        "wild growth",
        "wild hunger",
        "wild mongrel",
        "wild nacatl",
        "wild pair",
        "wild slash",
        "wild-field scarecrow",
        "wilderness hypnotist",
        "wildgrowth archaic",
        "wildgrowth walker",
        "wildsong howler",
        "wildwood rebirth",
        "will-forged golem",
        "willbender",
        "willbreaker",
        "willow geist",
        "wily bandar",
        "wind drake",
        "wind zendikon",
        "windbrisk heights",
        "winding constrictor",
        "windshaper planetar",
        "winged shepherd",
        "winged sliver",
        "wingsteed rider",
        "wingsteed trainer",
        "winota, joiner of forces",
        "winter's rest",
        "wirefly",
        "wirefly hive",
        "wishcoin crab",
        "wit's end",
        "witch enchanter",
        "witch hunt",
        "witch's familiar",
        "witch's oven",
        "witch-king of angmar",
        "witchbane orb",
        "withengar unbound",
        "withstand death",
        "witness protection",
        "witness the end",
        "wizard",
        "wizard class",
        "wizard's rockets",
        "wizard's spellbook",
        "wizard's staff",
        "wizards of thay",
        "wizened cenn",
        "wizened mentor",
        "wolf",
        "wolf of devil's breach",
        "wolfir avenger",
        "wolfkin outcast",
        "wonder",
        "wonder man, hollywood hero",
        "wood",
        "wood elves",
        "wooded foothills",
        "woodland champion",
        "woodland changeling",
        "woodland wanderer",
        "woodland weavemaster",
        "woolly thoctar",
        "word of command",
        "words of wilding",
        "worf, intelligence contractor",
        "workhorse",
        "world at war",
        "worldgorger dragon",
        "worldheart phoenix",
        "worm",
        "worm harvest",
        "worms of the earth",
        "worship",
        "wort, the raidmother",
        "wound reflection",
        "wrath of god",
        "wrenn and six",
        "wrenn's resolve",
        "wretched bonemass",
        "wretched confluence",
        "wretched gryff",
        "wretched gryff with emerge",
        "wrexial, the risen deep",
        "wrong turn",
        "wurm",
        "wurmcoil engine",
        "wyll's reversal",
        "wyluli wolf",
        "xanathar, guild kingpin",
        "xantcha, sleeper agent",
        "xathrid necromancer",
        "xenagos, the reveler",
        "xxx",
        "xyris, the writhing storm",
        "yamabushi's flame",
        "yamabushi's storm",
        "yargle, glutton of urborg",
        "yarok, the desecrated",
        "yasharn, implacable earth",
        "yavimaya coast",
        "yavimaya wurm",
        "yavimaya, cradle of growth",
        "yawgmoth's agenda",
        "yawgmoth's bargain",
        "yawgmoth's will",
        "yellow scarves troops",
        "yeva, nature's herald",
        "yixlid jailer",
        "yoked ox",
        "yorion, sky nomad",
        "yorvo, lord of garenbrig",
        "you cannot pass!",
        "you lose",
        "you win",
        "young red dragon",
        "young wolf",
        "youthful knight",
        "yuffie, materia hunter",
        "yuna, grand summoner",
        "zabaz, the glimmerwasp",
        "zack fair",
        "zada, hedron grinder",
        "zam wesell",
        "zanarkand, ancient metropolis",
        "zara, renegade recruiter",
        "zareth san, the trickster",
        "zaxara, the exemplary",
        "zealous conscripts",
        "zellix, sanity flayer",
        "zephyr falcon",
        "zephyr sprite",
        "zetalpa, primal dawn",
        "zilortha, strength incarnate",
        "zirda, the dawnwaker",
        "zodiac dog",
        "zodiac goat",
        "zodiac horse",
        "zodiac pig",
        "zodiac rabbit",
        "zodiac rooster",
        "zoetic cavern",
        "zof consumption",
        "zombie",
        "zombie apocalypse",
        "zombie goliath",
        "zombie mutant",
        "zombify",
        "zulaport cutthroat",
        "zur the enchanter",
        "zur's weirding",
        "zur, eternal schemer",
        "zuran orb",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

/// Core DSL calls supported by the offline rules engine and scenario runner (`PASS`-eligible).
///
/// Synced with merged PR #249 engine-mechanics modules:
/// - `g150_blink_emblem_coin`: `execute_target_blink` / `BlinkScheduler` (`addCustomEffect_TargetBlink`),
///   `run_manifest_then_blink` (`runManifestThenBlink`), `ExiledCardCounterLedger`
///   (`assertCounterOnExiledCardCount`), `EmblemEffectRegistry` (`addEmblem`),
///   `CoinFlipQueue` (`setFlipCoinResult`).
/// - `g150_battle_blitz_plane`: `BlitzTracker` (`assertBlitzed`), `SpeedTracker` (`assertSpeed`),
///   `PlanarDeckState` (`addPlane`), `OrderedLibraryHarness` (`initLibrary`, `assertLibrary`),
///   `BatchedRollbackScope` (`rollbackAfterActionsStart`, `rollbackAfterActionsEnd`).
///   Note: `BattleRegistry` is paired with Wave J `SiegeCoordinator` /
///   `check_battle_permanent_assertion` (`assertBattle` promoted below).
/// - `g151_apnap_and_choices`: `TargetChoiceQueue` / `choose_targets_on_activate`
///   (`run_PlayerChooseTarget_OnActivate`), `ResolveChoiceQueue` / `resolve_player_choice`
///   (`run_PlayerChoose_OnResolve`).
/// - `g155_attachments_daynight_xspells`: `attach_equipment_checked` / `attach_aura_checked` /
///   `evaluate_and_apply_attachment_sbas` (`assertAttachedTo`), `DayNightController`
///   (`setDayNight`, `assertDayNight`), `compute_spell_cost`
///   (`addCustomEffect_SpellCostModification`), `concede_player` (`concede`).
/// - `g157_layers_flashback_sagas`: `evaluate_layers_with_dependencies`, `cast_from_graveyard`,
///   `SagaLifecycle`, `apply_competing_replacements`, and `DelayedTriggerQueue`.
/// - `g158_morph_mutate_classes_split` (Wave F): `WaveFGoadTracker` (`assertGoaded`,
///   `assertGoadedByPlayer`, `assertNotGoaded`), `ClassEnchantment` (`assertClassLevel`),
///   `FaceDownPermanentState` (`assertOnlyBearFaceDown`).
///   Note: `assertExiledFaceDown` and `assertBattle` remain gated in `is_engine_mechanic_call`.
/// - `g159_mutate_copy_mana_combat` (Wave G): `MergedPermanent` / `MutateResolution` /
///   `MutatePlacement` (`setupTestMutateBasic`, `setupTestMutateCount`, `setupTestTripleMutate`,
///   `setupTestMutateToGraveyard`, `setupTestMutateToHand`, `setupTestMutateToLibrary`,
///   `setupTestMutateToExileAndBack`), `copy_permanent_via_layer1` (`setupTestMutateClone`),
///   `copy_spell_on_stack` (`setupTestMutateCopySpell`), `MergedPermanent` + `FaceDownPermanentState`
///   (`setupTestMutateFaceDown`, `setupTestMutateMorph`), `MergedPermanent` + `PhasingState`
///   (`setupTestMutatePhasing`), `WaveGDieRollQueue` (`runKrarksOtherThumbTest`),
///   `compute_advanced_spell_cost` (`testReduce`, `prepareReduceEffect`).
/// - `g160_suspect_dfc_tokens_evasion` (Wave H): `SuspectState` (`assertSuspected`),
///   `ImpendingState` (`assertHasImpending`), `ExiledPlanCard` / `ExiledPlanKind`
///   (`assertExiledFaceDown`), `try_transform_tdfc` / `cast_or_play_mdfc` / `MeldPairState`
///   (`addCustomEffect_TargetTransform`, `initToTransform`, `setupTestMutateTransform`),
///   `PredefinedTokenKind` / `predefined_token_cost` / `predefined_token_effect` /
///   `RoleAuraRegistry` (`assertIsFoodArtifactToken`), `check_may_attack_defender` /
///   `AttackRestrictionKind` / `AttackerProfile` / `AttackTaxCheck` (`checkMayAttackDefender`).
/// - `g161_planeswalkers_triggers_mana_crew` (Wave I): `ChainVeilPlaneswalker` /
///   `resolve_planeswalker_combat_damage` / `check_single_planeswalker_sba`,
///   `build_lki_trigger` / `stack_intervening_if_apnap` / `resolve_next_apnap_trigger`
///   (`setupTestMutateTriggered`, `setupTestMutateDiesReturnToHand`,
///   `setupTestMutateDiesReturnToLibrary`), `ExtendedManaPool` / `LondonMulliganState` /
///   `LandDropTracker` (`testManaToPayVsLand`), `VehicleState` / `MountState` / `CrewCandidate`
///   (`assertSaddled`), `evaluate_wave_i_attachment_sbas` / `AttachmentSbaSnapshot`
///   (`setupTestMutateAttachment`, `setupTestMutateReturnEnchanted`).
/// - Zero-mutation diagnostic / batch-alias helpers synced with existing core calls:
///   `addCards`, `attackSkip`, `blockSkip`, `checkPowerToughness`, `checkEmblemCount`,
///   `addCustomEffect_TargetExile`, `addCustomEffect_AllDestroy`, `prepareCommandersAndLands`,
///   `show`, `showStack`, `showAvailableMana`, `showAvailableAbilities`, `showAliases`,
///   `printCards`.
/// - `g162_battles_storm_evasion_turns` (Wave J, PR #262):
///   - Battles & Sieges (CR 310, CR 702.164): `SiegeCoordinator`, `BattleSbaOutcome`,
///     `ProtectorReassignOutcome`, `check_battle_permanent_assertion`, `BattleRegistry`,
///     `BattleState` (`assertBattle`).
///   - Storm, Cascade, Suspend, Rebound & Miracle (CR 702.40/85/62/88/94):
///     `TurnSpellCastTracker`, `resolve_cascade`, `tick_suspend_with_haste`, `ReboundTracker`,
///     `MiracleTracker`.
///   - Ninjutsu, Flanking, Shadow, Horsemanship & Bushido (CR 702.49/25/28/31/45):
///     `WaveJCombatCreature`, `activate_ninjutsu`, `can_block_wave_j_evasion`,
///     `evaluate_flanking_triggers`, `evaluate_bushido_bonus`.
///   - Extra Turns, Turn Skipping, Rule of Law & Prevention Shields (CR 500.7/614.10/615):
///     `ExtraTurnScheduler`, `RuleOfLawTracker`, `PreventionShieldLedger`.
/// - Combined existing-core + Wave F/G/J assertions/helpers: `setupTestMutateFlicker` /
///   `setupTestMutateSlowFlicker` (`BlinkScheduler` + `MergedPermanent`),
///   `assertReachesExile` / `assertReachesGraveyard` (zone tracking), `assertTargets` /
///   `assertChoicesCount` / `assertActionsCount` (action/target queue tracking),
///   `checkTurnControl` (`ExtraTurnScheduler`), `assertPlayersList` /
///   `assertPlayersListFromCollection` (player roster checks).
/// - `g163_monarch_emblems_companion_kicker` (Wave K):
///   - Monarch / Initiative-Steal & Goad Multiplayer Politics (CR 722/724/725, CR 701.15/701.38):
///     `MultiplayerPoliticsState`, `CrownTransferOutcome`, `CrownDepartureOutcome`,
///     `GoadAttackRequirement` (`killPlayerB` departure cleanup).
///   - Emblems & Layer-6/7 Continuous Dependency Timestamps (CR 114, CR 613.7-613.8):
///     `EmblemWipeSurvivalOutcome`, `survive_board_wipe_with_emblems`, `fire_emblem_triggers`,
///     `grant_wave_k_emblem`, `Layer6Layer7Trace`, `evaluate_layer6_layer7_ordered`
///     (`setupTestMutateLoseAbilities`, `setupTestMutateBoostedSource`).
///   - Companion, Partner, Partner-With & Background Legality (CR 702.139, CR 903.3-903.10a):
///     `CompanionSideboardState`, `CompanionLocation`, `CompanionError`,
///     `PairedCommanderSession` (`setupTestMutateCommanderBasic`, `setupTestMutateCommanderKilled`,
///     `setupTestMutateCommanderToExileAndBack`, `setupTestMutateCommanderLeadershipVacuum`,
///     `setupTestMutateCommanderDamage`).
///   - Kicker, Multikicker, Entwine, Escalate, Spree, Buyback & Squad (CR 702.33/42/120/157/172):
///     `AdditionalCostSpec`, `AdditionalCostChoice`, `AdditionalCostResolution`,
///     `resolve_additional_costs`.
/// - `g166_banding_splice_delirium_counters` (Wave L, PR #266):
///   - Banding, Rampage, Provoke & Lure (CR 702.22/23/39): `WaveLCombatCreature`,
///     `validate_attacking_band`, `validate_blocking_band`, `distribute_band_damage`,
///     `evaluate_rampage_bonus`, `apply_provoke`, `validate_lure_blocks`.
///   - Splice, Cipher, Soulbond & Conspire (CR 702.47/78/95/99): `splice_onto_spell`,
///     `CipherEncodedSpell`, `SoulbondPair` (`setupTestMutateSoulbond`), `resolve_conspire`.
///   - Delirium, Threshold, Descend 4/8 & Metalcraft: `CardTypeKind`, `GraveyardCardRecord`,
///     `ZonePredicateKind`, `ZonePredicateReport`, `evaluate_zone_predicates`.
///   - Energy, Experience, Rad, Stun, Oil, Proliferate & Toxic/Corrupted: `PlayerCounterLedger`,
///     `PermanentCounterLedger`, `RadUpkeepOutcome`, `StunUntapOutcome`, `proliferate_subset`,
///     `apply_toxic_combat_damage`.
/// - `g167_devotion_dredge_cycling_regen` (Wave M, PR #266):
///   - Devotion, Domain, Affinity & Converge: `BasicLandType`, `devotion_to`, `domain_count`,
///     `affinity_generic_cost`, `converge_colors_spent`.
///   - Dredge, Surveil, Explore, Connive & Manifest Dread: `apply_dredge_draw_replacement`,
///     `resolve_surveil`, `resolve_explore`, `resolve_connive`, `resolve_manifest_dread`.
///   - Forecast, Transmute, Cycling, Unearth, Encore & Dash: `activate_cycling`,
///     `ForecastTracker`, `activate_transmute`, `GraveyardBlitzKind`, `GraveyardBlitzState`,
///     `activate_dash`.
///   - Regenerate, Umbra Armor, Indestructible-vs-Zero-Toughness & Multi-Blocker Damage:
///     `DestructionCause`, `DurabilityState`, `SurvivalOutcome`, `evaluate_durability`
///     (`setupTestMutateRegenerate`), `BlockerDamageSlot`, `validate_multiblocker_damage_assignment`.
/// - `g168_mutate_daynight_dungeons_costs` (Wave N, merged `76eb87d5`):
///   - Mutate / Bestow / Reconfigure / Living Weapon / For Mirrodin! (CR 702.140/103/151/92/163):
///     `MutateMergeOutcome`, `resolve_mutate_merge` (`setupTestMutateBrokkosApexOfForever`,
///     `setupTestSpellMultipleSameTargetMutateOver`), `BestowMode`, `BestowState`,
///     `ReconfigureContext`, `ReconfigureState`, `LivingEquipmentKind`,
///     `resolve_living_equipment_etb`, `living_equipment_token_survives_detach`.
///   - Daybound / Nightbound / Disturb / Craft / Transforming DFCs (CR 702.145/146/167, 712):
///     `enter_daybound_or_nightbound`, `DisturbPermanent`, `CraftMaterial`, `CraftOutcome`,
///     `resolve_craft_ability`.
///   - Dungeons & Venture / The Ring Tempts You / Class & Case (CR 309, 701.46/52, 716, 719):
///     `ClassicDungeon`, `DungeonBranch`, `DungeonProgressState`, `venture_undercity_branch`,
///     `claim_initiative_room`, `RingTemptsState` (`assertRing` remains pinned as a sentinel in
///     `g148_xmage_conformance_runner_e2e.rs`), `CaseEnchantment`, `advance_class_safely`.
///   - Split Second / Phyrexian Mana / Improvise / Emerge / Undaunted / Assist
///     (CR 702.61, 107.4f, 702.126/119/125/132): `SplitSecondActionKind`, `SplitSecondError`,
///     `check_action_under_split_second` (`setupMoltenDisaster`), `PhyrexianChoice`,
///     `pay_cost_with_phyrexian`, `compute_improvise_cost`, `compute_emerge_cost`,
///     `compute_undaunted_cost`, `AssistOutcome`, `resolve_assist_cost`
///     (`addCreatureManaOnlyAssistCard`).
/// - `g169_facedown_exile_phasing_politics` (Wave O, merged `76eb87d5`):
///   - Morph / Megamorph / Disguise / Cloak / Manifest (CR 702.37/168, 701.34/58, 708, 116.2b):
///     `turn_face_up_with_cost`, `face_down_ward_tax`, `FaceDownRevealOutcome`,
///     `reveal_face_down_on_leave` (`castIxidron`).
///   - Cast-from-Exile / Plot / Foretell / Madness / Escape (CR 702.143/170/35/138):
///     `cast_planned_from_exile_with_mana`, `MadnessStatus`, `MadnessState`, `EscapeOutcome`,
///     `cast_with_escape`.
///   - Phasing / Flicker / Blink / Oblivion-Ring & Until-Leaves Exile (CR 702.26, 610.3, 603.6):
///     `IndirectPhasingOutcome`, `phase_out_with_attachments`, `phase_in_with_attachments`,
///     `ExileBanishKind`, `BanishTargetLocation`, `ExileBanishState`.
///   - Multiplayer Politics & Alternate Win/Loss (CR 104.3, 119.7, 701.38, 722, 725):
///     `OutcomeLockKind`, `OutcomeVerdict`, `PodOutcomeRules`, `PodCrownTransfer`,
///     `PodPoliticsCoordinator`.
/// - `g171_counters_exile_saga_commander` (Wave P, merged `b0dc2501`):
///   - Monstrosity / Adapt / Renown / Bolster / Support / Outlast
///     (CR 701.31, 701.43, 702.112, 701.32, 701.35, 702.107):
///     `CounterStatusFlag` (`Monstrous`, `Renowned`), `CounterCreatureState`,
///     `activate_monstrosity` (`setupTestMutateMonstrous`), `activate_adapt`,
///     `trigger_renown` (`setupTestMutateRenown`), `apply_bolster`, `SupportError`,
///     `apply_support`, `OutlastError`, `activate_outlast`.
///   - Hideaway / Discover / Impulsive-Draw / Adventure (CR 702.75, 701.55, 715):
///     `ExileCastGateError`, `HideawayState`, `DiscoverCardSpec`, `DiscoverOutcome`,
///     `resolve_discover`, `ImpulsiveExileCard`, `cast_adventure_step`.
///   - Level Up / Prototype / Saga Read-Ahead / Battle Combat (CR 702.87/160, 714.3, 310.10):
///     `PrototypeCastMode`, `PrototypeSpec`, `PrototypeOutcome`, `resolve_prototype_cast`,
///     `prototype_off_battlefield_mv` (`setupTestMutatePrototype`), `BattleCombatOutcome`,
///     `evaluate_battle_combat_status`, `advance_level_up_and_tag`, `enter_saga_read_ahead`.
///   - Commander Edge Cases (CR 903.3/4/9/10): `CommanderMoveKind`, `CommanderMoveOutcome`,
///     `resolve_commander_move`, `validate_pair_and_identity`, `record_single_commander_hit`,
///     `identity_from_colors`.
/// - `g172_vehicles_time_layers_split` (Wave Q, `7f4c67f9`):
///   - Vehicles / Crew / Saddle / Mount / Station (CR 702.122, 702.171):
///     `StationError`, `StationState` (`activate_station`, `is_online`; `checkSpacecraft`),
///     `crew_vehicle`, `saddle_mount`.
///   - Time Counters / Vanishing / Fading / Echo / Cumulative Upkeep
///     (CR 702.63, 702.32, 702.30, 702.24):
///     `UpkeepSurvival`, `VanishingState`, `FadingState`, `EchoState`,
///     `CumulativeUpkeepState`.
///   - Layer 4/5 Type- and Color-Changing Continuous Effects (CR 613.1d-e, 613.8):
///     `blood_moon_effect`, `urborg_swamp_effect`, `dryad_all_basic_types_effects`,
///     `painters_servant_effect`, `evaluate_layer4_layer5`.
///   - Split Cards / Fuse / Aftermath / Rooms / Omen & Modal Spells / Escalate
///     (CR 709, 702.102, 702.127, 700.2):
///     `ModalSpellSpec`, `ModalCastError`, `ModalCastOutcome`, `validate_modal_cast`,
///     `OmenCastChoice`, `OmenCastOutcome`, `resolve_omen_cast`, `cast_wave_q_split`,
///     `wave_q_split_off_stack_mv`, `wave_q_room_battlefield_mv`.
///     (Random triggered mode checks such as `assertOneRandomMode` and AI modal
///     choice setups such as `setupSingleMode`, `setupMultiMode`, `setupChooseTwoMode`
///     remain gated in `is_engine_mechanic_call`.)
/// - `g173_triggers_copies_casting_sba` (Wave R, merged `bd24697b`):
///   - Storm / Cascade / Replicate / Gravestorm / Copy-Spell LIFO
///     (CR 702.40, 702.56, 702.85, 707.10): `ReplicateOutcome`,
///     `compute_gravestorm_copies`, `resolve_replicate_stack`,
///     `lifo_spell_resolution_order`, `cascade_from_library`,
///     `record_cast_and_storm_count`.
///   - Triggers (Intervening-If, Delayed, Reflexive, Doublers)
///     (CR 603.4, 603.7, 603.10, 603.12): `InterveningIfVerdict`,
///     `evaluate_intervening_if`, `DelayedTrigger`, `fire_delayed_triggers`,
///     `ReflexiveTriggerVerdict`, `resolve_reflexive_trigger`,
///     `apply_trigger_doublers`.
///   - Casting Restrictions, Flash, Alternative/Additional Costs & X-Costs
///     (CR 601.2f, 118.9, 107.3): `CastTimingKind`, `CastingRuleError`,
///     `validate_cast_timing`, `validate_alternative_cost_count`,
///     `resolve_free_cast_x`, `compute_cr601_2f_total_generic`.
///   - SBA Edge Cases (0-Toughness vs Indestructible, Deathtouch/Trample, Legend Rule,
///     Simultaneous Loss) (CR 704.5, 702.12, 702.19): `CreatureSbaVerdict`,
///     `evaluate_creature_sba`, `assign_trample_deathtouch_damage`,
///     `LegendRuleError`, `resolve_legend_rule_multi_copy`, `PlayerLossCheckInput`,
///     `evaluate_simultaneous_losses`.
///     (No unmodeled `is_engine_mechanic_call` entries directly match Wave R helpers,
///     so all remain honestly gated.)
/// - `g174_replacement_copy_mana_multiplayer` (Wave S, merged `f4780d5f`):
///   - Replacement & Prevention Effects Ordering / Shields (CR 614, 615, 616):
///     `DamageModifierKind`, `DamageModifierEffect`, `DamageModifierError`,
///     `OrderedDamageOutcome`, `resolve_damage_replacements_cr616`,
///     `apply_shielded_replaced_damage`.
///   - Copy Effects & Layer 1 Copiable Values / Clone / Mutate-on-Clone / Transform-Copy
///     (CR 707.2, 707.9, 712.14): `TransformCopyOutcome`, `CloneLegendVerdict`,
///     `copy_merged_permanent` (`setupTestMutateTokenCopy`), `copy_transforming_dfc`,
///     `evaluate_clone_legend_rule`, `clone_of_clone_preserves_chain`.
///   - Mana Abilities, Spend Tracking, Convoke/Delve/Improvise, Phyrexian/Hybrid/Snow
///     (CR 605, 106.6, 107.4): `ManaAbilityTimingVerdict`, `ManaAbilityCandidateKind`,
///     `check_mana_ability_cr605`, `resolve_mana_ability_under_split_second`,
///     `AlternateCostPayment`, `ManaSpendRecord`, `WaveSManaPaymentError`,
///     `TrackedSpellCost`, `TrackedManaPool`.
///   - Multiplayer Range, Extra Turns LIFO, Control-Change Cleanup on Player Leave &
///     Phased-Out Protection (CR 800.4a, 500.7, 801): `RangeDirection`,
///     `legal_attack_defenders`, `PermanentControlRecord`, `PlayerLeaveCleanupOutcome`,
///     `cleanup_player_leave_cr800_4a` (`prepareAndRunLeaveGameWithLongEffectTest`,
///     `prepareAndRunUntilYourTurnLeaveTest`), `phased_out_blocks_action`.
/// - `g175_combat_artifacts_graveyard_zones` (Wave T, merged `a32f8612`):
///   - Combat Edge Cases (First/Double Strike, Deathtouch, Lifelink, Menace, Skulk,
///     Fear, Intimidate, Vigilance, Goad, Regenerate) (CR 508, 509, 510, 702):
///     `WaveTCombatKeyword`, `BlockerTrait`, `can_block_wave_t`,
///     `validate_menace_blocker_count`, `attacker_taps_on_attack`,
///     `MustAttackVerdict`, `evaluate_must_attack_goad`, `StrikeStepSummary`,
///     `resolve_strike_exchange`, `apply_combat_durability`.
///   - Artifact & Enchantment Subtypes (Equipment, Aura SBA, Food/Clue/Treasure/Blood/Map,
///     Battles/Sieges) (CR 301.5, 303.4, 111.10, 310): `EquipmentState`, `EquipError`,
///     `try_equip`, `detach_equipment_on_animate` (`setUpEquippedBears`),
///     `AuraSbaVerdict`, `evaluate_aura_attachment_sba`, `inspect_predefined_token`,
///     `SiegeFlipOutcome`, `evaluate_siege_zero_defense`.
///   - Graveyard Mechanics (Unearth, Embalm, Eternalize, Encore, Collect Evidence,
///     Flashback/Jump-Start/Retrace/Aftermath, Threshold/Delirium/Descend)
///     (CR 702.84, 702.128, 702.129, 702.141): `GraveyardCastMechanic`,
///     `graveyard_cast_leave_replacement`, `embalm_or_eternalize_token_stats`,
///     `CollectEvidenceError`, `validate_collect_evidence`, `blitz_graveyard_leave_zone`,
///     `recheck_graveyard_predicates` (`prepareGraveyardAndExileWatchers`).
///   - Zone Transitions, Tokens, Blink New-Object Identity, Delayed End-Step Returns &
///     Replacement-vs-Trigger Ordering (CR 400.7, 111.7, 603.7, 614.6):
///     `ZoneTransitionRecord`, `transition_object_cr400_7`, `DelayedReturnEntry`,
///     `schedule_delayed_blink_entry`, `flush_delayed_end_step_returns`,
///     `ReplacementVsTriggerOutcome`, `evaluate_replacement_vs_trigger`.
/// - `g176_targets_layers67_protection_planeswalker` (Wave U, merged `a32f8612`):
///   - Spell Fizzle, Illegal/Partial Targets, Redirect & Modal-Target Legality
///     (CR 608.2b, 115.7, 700.2a): `TargetResolutionVerdict`,
///     `resolve_spell_targets_cr608_2b`, `TargetRedirectError`,
///     `redirect_single_target_cr115_7`, `ModalTargetLegality`, `validate_modal_targets`.
///   - Layer 6 Ability Grant/Remove & Layer 7a-7d P/T Pipeline (CR 613.1f-g, 613.4a-d):
///     `evaluate_wave_u_layers67`, `apply_layer7c_counters`, `apply_layer7d_switch`.
///   - Protection (DEBT), Hexproof, Shroud, Ward & Indestructible
///     (CR 702.16, 702.11, 702.18, 702.21, 702.12): `ShroudVerdict`,
///     `shroud_blocks_targeting`, `IndestructibleRemovalKind`, `IndestructibleVerdict`,
///     `evaluate_indestructible_removal`, `check_protection_debt_wave_u`,
///     `check_hexproof_wave_u`, `check_ward_wave_u`.
///   - Planeswalker Loyalty, Emblems, Saga-vs-Blood-Moon & Combat Damage Redirection
///     (CR 306.5, 114, 714.4, 613): `LoyaltyActivationOutcome`,
///     `activate_pw_loyalty_ability`, `EmblemInteractionVerdict`,
///     `emblem_survives_board_wipe`, `SagaBloodMoonVerdict`,
///     `evaluate_saga_under_blood_moon`, `CombatRedirectOutcome`,
///     `redirect_combat_damage_to_pw`.
///     (Wave U helpers have no direct remaining unmodeled matches, and pending
///     next-wave mechanics remain honestly gated in `is_engine_mechanic_call`.)
/// - `g177_ring_counterspell_mutate_freeze` (Wave V, merged `11a5396b`):
///   - The Ring Tempts You (CR 701.52): `RingTierSnapshot`, `WaveVRingTracker`
///     (`tempt`, `clear_bearer_if_matches`, `can_block_bearer`, `on_bearer_attacks`,
///     `on_bearer_becomes_blocked`, `on_bearer_combat_damage_player`, `snapshot`;
///     `assertRing`).
///   - Counterspell Legality & Ward Interaction (CR 701.5): `CounterspellTargetKind`,
///     `CounterspellOutcome`, `is_counterspell_target_valid` (`assertCounterspellValid`),
///     `evaluate_counterspell_cr701_5` (`checkCounteredSpell`),
///     `check_counterspell_ward_interaction`.
///   - Mutate Leave-Battlefield Interactions (CR 727.3c): `MutateComponentRecord`,
///     `MutateLtbEffectKind` (`Persist`, `Undying`, `LuminousBroodmoth`,
///     `MimicVatImprint`, `SymbioteToHand`, `ConditionalReturn`), `MutateLtbContext`,
///     `MutateLtbReturnOutcome`, `resolve_mutate_ltb_cr727_3c`
///     (`setupTestMutatePersist`, `setupTestMutateUndying`,
///     `setupTestMutateLuminousBroodmoth`, `setupTestMutateMimicVat`,
///     `setupTestMutateImprint`, `setupTestMutateSymbiote`,
///     `setupTestMutateConditional`).
///   - Freeze, Stun Stacking, Triggered Animation & Modal Validation
///     (CR 611.2b, 122.1d, 700.2): `FreezeAndStunState` (`add_freeze`, `add_stun`,
///     `process_untap_step`; `addFreezeAbility`), `TriggeredAnimationState`
///     (`trigger_animate`, `cleanup_end_of_turn`; `setupTestReptilianReflection`),
///     `validate_single_mode_cast` (`setupSingleMode`),
///     `validate_multi_mode_cast` (`setupMultiMode`),
///     `validate_choose_two_mode_cast` (`setupChooseTwoMode`).
/// - `g178_incubate_offspring_clash_duel` (Wave W, merged `c664799b`):
///   - Incubate, Offspring & Mutate Exile/Library LTB (CR 701.53, 702.175, 727.3c):
///     `IncubateError`, `IncubatorTokenState` (`incubate`, `transform`; `checkIncubate`),
///     `OffspringError`, `OffspringOutcome`, `resolve_offspring_cast` (`checkOffspring`),
///     `MutateNightmareShepherdOutcome`, `resolve_mutate_nightmare_shepherd`
///     (`setupTestMutateNightmareShepherd`), `resolve_mutate_god_eternal_tuck`
///     (`setupTestMutateGodEternal`).
///   - Clash, Top-Card Reveal, Exiled Subtype & Hand/Deck Ordering (CR 701.23, 401.4,
///     406): `ClashChoice`, `ClashPlayerInput`, `ClashOutcome`, `resolve_clash_cr701_23`
///     (`performClashing`, `prepareClashing`), `TopCardVisibility`,
///     `check_top_card_revealed` (`assertTopCardRevealed`), `check_exiled_card_subtype`
///     (`assertExiledCardSubtype`), `sort_hand_deterministic` (`assertHandSort`).
///   - Bello Layer-4/6/7 Animation, Control Change, Supertypes & Multi-Instance Abilities
///     (CR 613, 205.4, 113.2c): `BelloPermanentSpec`, `BelloAnimationOutcome`,
///     `evaluate_bello_effect` (`initBelloTest`, `ensurePermanentHasBelloEffects`,
///     `ensurePermanentDoesNotHaveBelloEffects`), `ControlRecord`, `is_under_control`,
///     `transfer_control` (`checkUnderControl`), `has_supertype` (`checkSupertypes`),
///     `count_ability_instances_triggered` (`assertMultipleInstancesOfAbility`).
///   - Duel Commander Rules, Random Mode Selection, Rainbow Mana & Life-Loss/Land Hints
///     (CR 903, 700.2, 106.5): `DuelCommanderConfig`, `duel_commander_config`
///     (`enableDuelCommanderRule`), `select_one_random_mode` (`assertOneRandomMode`),
///     `RainbowLandState` (`makeRainbowLand`,
///     `nagaVitalist_GiftOfParadisesLandCanGiveAnyColorToNaga_Setup`), `LifeLossHint`,
///     `compute_life_loss_hint` (`assertLostLifeHint`), `suggest_land_count`
///     (`assertSuggestedLands`).
/// - `g179_aliases_targets_decks_triggers` (Wave X, merged `8cddc32f`):
///   - Target Definition Marks, Illegal Targets & Auto-Selection (CR 115, 601.2c):
///     `TargetDefinitionMark`, `TargetValidationVerdict`, `validate_target_definition_marks`
///     (`expectedPossibleTest`, `expectedIllegalTest`, `checkTargetDefinitionMarksSupport`),
///     `remove_current_targets` (`targetsRemoveCurrent`), `auto_select_targets`
///     (`run_WithAutoSelection`).
///   - Choice Lists, Options, Aliases & Visible Name Predicates (CR 115.6, 201.3, 708.2a):
///     `filter_remaining_choices` (`assertOptions`, `choicesRemoveCurrent`),
///     `visible_name_matches_predicate` (`assertVisibleName`, `assertNamePredicate`),
///     `ChoiceAliasMap` (`checkAliasZone`, `assertAliasSupportInChoices`,
///     `assertAliaseSupportInActivateCommand`).
///   - Deck Preparation, Card-Count Validation & Unconstrained Bounds (CR 100.2, 107.1):
///     `DeckValidationSummary`, `DeckPrepError`, `prepare_and_validate_deck`
///     (`prepareCardsDeck`, `assertDecks`, `assertCardsCount`), `find_card_in_deck`
///     (`assertFindCard`), `UnconstrainedBounds`, `UnconstrainedParseError`,
///     `parse_unconstrained_value` (`assertMaxValuesUnconstrained`,
///     `assertDefaultValuesUnconstrained`, `assertParseUnconstrained`).
///   - Step Checks, Delayed Dies-Return Triggers, Token-Copy Batch Creation & Source Identity
///     (CR 500, 603.7, 111.10): `StepCheckpoint`, `verify_step_checkpoints`
///     (`prepareStepChecks`), `SourceIdentityVerdict`, `verify_ability_source_identity`
///     (`abilitySourceMustBeSame`, `addCanceledSource`), `DelayedDiesReturn`,
///     `DelayedDiesReturnQueue` (`brood_of_cockroaches_diesat_precombat_main_phase`),
///     `TokenBatchKind`, `TokenBatchError`, `TokenBatchOutcome`, `activate_token_batch`
///     (`activate_MemorialToGlory`, `activate_TheHive`, `activate_SacredCat`).
/// - `g180_combat_dice_types_effects` (Wave Y, merged `8cddc32f`):
///   - Combat Attackers, Combat Counters & Combat Modifier Actions (CR 508-510):
///     `CombatAttackerSpec`, `collect_legal_attackers` (`attackWithAttackers`,
///     `makeAttackers`), `CombatCounterState` (`makeCombatCounter`), `CombatModifierKind`,
///     `CombatModifierOutcome`, `resolve_combat_modifier` (`checkProwlers`,
///     `castBolgAndSacrifice`, `castManticoreAndSacrifice`, `castCoyoteOn`).
///   - Dice Rolling (Farideh), 14+ Creature Types / Changeling & Payment Finalization
///     (CR 706, 205.3m, 601.2f): `FaridehRollOutcome`, `evaluate_farideh_die_roll`
///     (`runFaridehTest`), `TypalCountOutcome`, `evaluate_creature_type_count`
///     (`addFourteenCreatureTypes`, `checkAutomaton`), `PaymentFinalization`,
///     `finalize_spell_payment` (`finalPaymentTest`).
///   - Return-From-Any-Zone, Continuous Effect Injection & Postcombat Main Progression
///     (CR 400.7, 611, 505): `ReturnToHandOutcome`, `return_from_any_zone_to_hand`
///     (`addCustomEffect_ReturnFromAnyToHand`), `InjectedEffectRegistry` (`addEffectToGame`),
///     `TurnProgressionStep`, `advance_to_postcombat_main` (`executeUntilPostcombatMain`).
///   - Rule Presence, Set-Inclusion, AI Control Handover & Multi-Target Option Enumeration
///     (CR 100, 115, 718): `RuleTagSet` (`assertRuleExist`), `set_fully_includes`
///     (`assertFullyIncludes`), `AiControlHandover` (`changeAIControl`, `addPlayerAction`),
///     `enumerate_target_combinations` (`runManyTargetOptionsInActivate`),
///     `choose_ai_resolve_option` (`run_PlayerChoose_OnResolve_AI`), `daxos_boost_pt`
///     (`assertDaxosBoost`).
///   - Honestly kept gated in `is_engine_mechanic_call`: `baseWhirlwindTest`,
///     `addCustomCardWithSpell`, `testThisTownAintBigEnoughBase` (no dedicated Wave Y symbol).
/// - `g181_factories_combos_state_lifecycle` (Wave Z, merged `6c0f6471`):
///   - Custom Card/Permanent Factories, Deck Loading & Setup State (CR 100, 103, 110):
///     `CustomCardSpec`, `LoadedDeckConfig`, `FactorySetupState` (`init_game`,
///     `set_deck_player_a`, `prepare_custom_card_in_hand`, `prepare_custom_permanent`,
///     `set_library`, `battlefield_creature_count`; `setDecknamePlayerA`, `loadGameDeck`,
///     `prepareCustomCardInHand`, `prepareCustomPermanent`, `setupLibrariesEtc`,
///     `setupCreatures`, `makeCreature`, `initGame`, `setUp`, `setupTest`, `firstMethod`).
///   - Token/Card Image Numbers, Error-Ability Guard & State Verification (CR 111, 704, 104):
///     `ImageNumberRecord`, `verify_image_number` (`assert_TokenOrCardImageNumber`),
///     `ErrorAbilityVerdict`, `ErrorAbilityGuard` (`addErrorAbility`),
///     `StateCheckSnapshot`, `verify_state_snapshot` (`checkState`, `assertResult`,
///     `assert_Inner`), `evaluate_ruffian_smasher_combat` (`assertRuffianSmasher`).
///   - Pain/Shock Life-Damage & Multi-Step Tribal/Combo Triggers (CR 118, 120, 603):
///     `resolve_pain_then_shock` (`castPainThenShock`), `resolve_triplets_lock`
///     (`initTriplets`), `resolve_dragon_tribal_count` (`addDragonToHand`,
///     `addDragonToBattlefield`), `resolve_goblin_combo_count` (`runGoblinTest`),
///     `resolve_daxos_and_vampire_gain` (`playDaxosAndVampire`),
///     `resolve_witness_recursion` (`castWitnesses`).
///   - Parameterized Scenario Lifecycle & Batch Execution Contracts (CR 601, 608):
///     `LifecyclePhase`, `LifecycleError`, `ScenarioLifecycleHarness` (`make_tester`,
///     `prepare`, `execute_single`, `finish`), `run_lifecycle_batch` (`makeTester`,
///     `useTester`, `doTest`, `testSingle`, `testBase`, `prepare`, `finish`).
///   - Honestly kept gated in `is_engine_mechanic_call`: `castCasey` (no dedicated
///     Wave Z symbol), `baseWhirlwindTest`, `addCustomCardWithSpell`,
///     `testThisTownAintBigEnoughBase`, `playerA_casts_Brood_of_Cockroaches_at_precombat_main_phase`,
///     `assert_MemorialToGlory`, `prepareCards_MemorialToGlory`, `assert_TheHive`,
///     `prepareCards_TheHive`, `assert_SacredCat`, `prepareCards_SacredCat`.
/// - Live-executed JUnit assertions (`live_batch_executor.rs`, Waves 18-20):
///   `assertEquals`, `assertTrue`, `assertFalse`, `assertNotNull` promoted to
///   `is_core_supported_call` (keeping `runCode`, `assertNull`, and `fail` gated).
/// - `g182_remaining_ledger_mechanics_aa` (Wave AA, merged `772a562b`):
///   - Whirlwind Cost-Reduction, Variable Cost Reduction & Custom Spell Factory
///     (CR 601.2f): `WhirlwindReductionOutcome`, `compute_whirlwind_cost`
///     (`baseWhirlwindTest`), `SpreeBounceOutcome`, `resolve_this_town_bounce`
///     (`testThisTownAintBigEnoughBase`), `CustomSpellSpec`, `create_custom_spell_in_hand`
///     (`addCustomCardWithSpell`).
///   - Token-Batch Prep/Assert & Delayed Dies-Return Complete Contracts
///     (CR 111.10, 603.7, 702.128): `TokenContractPrep`, `TokenContractVerdict`,
///     `prepare_token_contract` (`prepareCards_MemorialToGlory`, `prepareCards_TheHive`,
///     `prepareCards_SacredCat`), `assert_token_contract` (`assert_MemorialToGlory`,
///     `assert_TheHive`, `assert_SacredCat`), `BroodCastOutcome`,
///     `run_brood_of_cockroaches_contract`
///     (`playerA_casts_Brood_of_Cockroaches_at_precombat_main_phase`).
///   - Energy `{E}` & Rad Player Counters (CR 122.1, 725):
///     `WaveAAPlayerCounterKind`, `EnergyError`, `RadTriggerResult`, `PlayerEnergyRadState`.
///   - Possible-Set Combinatorics, Pair Verification & Runner Result Diagnostics
///     (CR 115, 601.2c): `assert_possible_sets_equal` (`assertPossibleSets`),
///     `check_pair_equal` (`CheckPair`), `RunnerDiagnosticSummary`,
///     `summarize_runner_results` (`assertAndPrintRunnerResults`), `ExpectedFailVerdict`,
///     `verify_expected_failure` (`fail`).
///   - Honestly kept gated: `castCasey` (final remaining `is_engine_mechanic_call`),
///     `runCode`, and `assertNull`.
/// - `g183_facedown_zcc_partners_views` (Wave AB, merged `56b07906`):
///   - Casey Multi-Mode Cast Triggers, Psychatog Pump/Discard & Draw-Untap Combos
///     (CR 601, 602, 701.8): `CaseyCastMode`, `CaseyCastSpec`, `CaseyCastOutcome`,
///     `cast_casey` (`castCasey`), `PsychatogActivationError`, `PsychatogState`,
///     `assert_psychatog_valid` (`assertPsychatogValid`), `DrawUntapComboState`,
///     `DrawUntapOutcome`, `activate_draw_card_and_untap` (`activateDrawCardAndUntap`).
///   - Face-Down Morph/Manifest Characteristics, Morph Image Numbers & View Projection
///     (CR 708.2a, 701.34, 400.2): `FaceDownCharacteristicsSummary`,
///     `inspect_face_down_characteristics`, `assert_face_down_characteristics`
///     (`assertFaceDownCharacteristics`), `ManifestStateSummary`,
///     `assert_face_down_manifest` (`assertFaceDownManifest`),
///     `assert_face_down_morph_image_number` (`assert_FaceDownMorphImageNumber`),
///     `ViewerPerspective`, `CardViewProjection`, `project_card_view`,
///     `assert_public_only_for_other_viewer` (`assertPublicOnlyForOtherViewer`),
///     `GameViewSnapshot`, `check_game_view` (`checkGameView`).
///   - Zone Change Counter (ZCC), Original Card Data & Token/Card Image Lists
///     (CR 400.7, 707.2, 111): `OriginalCardData`, `assert_original_data`
///     (`assertOriginalData`), `ZccObjectRecord`, `prepare_zone_and_zcc`
///     (`prepareZoneAndZCC`), `PreparedCardBatch`, `prepare_cards` (`prepareCards`),
///     `assert_token_or_card_image_number_from_list`
///     (`assert_TokenOrCardImageNumberFromList`).
///   - Partner-With Boosts, Playable-Ability Enumeration, Tournament Simulation &
///     Inequality Checks (CR 702.124, 601.2, 100.6): `PartnerPairSpec`,
///     `PartnerBoostOutcome`, `check_one_partner_boost` (`checkOnePartnerBoost`),
///     `PlayableAbilityEntry`, `PlayableAbilityFilter`, `assert_playable_abilities`
///     (`assertPlayableAbilities`), `TournamentMatchResult`, `TournamentStanding`,
///     `simulate_tournament` (`SimulateTournament`), `assert_not_equals` (`assertNotEquals`).
///   - All real-corpus `is_engine_mechanic_call` items are now promoted; only
///     `"__unimplemented_engine_mechanic_sentinel"` remains reserved for synthetic
///     bucket-coverage unit tests. `runCode` and `assertNull` remain honestly gated.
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
            // PR #249 G150-G157 engine-mechanics promotions
            | "addCustomEffect_TargetBlink"
            | "runManifestThenBlink"
            | "assertCounterOnExiledCardCount"
            | "addEmblem"
            | "setFlipCoinResult"
            | "assertBlitzed"
            | "assertSpeed"
            | "addPlane"
            | "initLibrary"
            | "assertLibrary"
            | "rollbackAfterActionsStart"
            | "rollbackAfterActionsEnd"
            | "run_PlayerChooseTarget_OnActivate"
            | "run_PlayerChoose_OnResolve"
            | "setDayNight"
            | "addCustomEffect_SpellCostModification"
            // Wave F (g158_morph_mutate_classes_split) promotions
            | "assertGoaded"
            | "assertGoadedByPlayer"
            | "assertNotGoaded"
            | "assertClassLevel"
            | "assertOnlyBearFaceDown"
            // Wave G (g159_mutate_copy_mana_combat) promotions
            | "setupTestMutateBasic"
            | "setupTestMutateCount"
            | "setupTestTripleMutate"
            | "setupTestMutateToGraveyard"
            | "setupTestMutateToHand"
            | "setupTestMutateToLibrary"
            | "setupTestMutateToExileAndBack"
            | "setupTestMutateClone"
            | "setupTestMutateCopySpell"
            | "setupTestMutateFaceDown"
            | "setupTestMutateMorph"
            | "setupTestMutatePhasing"
            | "runKrarksOtherThumbTest"
            | "testReduce"
            | "prepareReduceEffect"
            // Wave H (g160_suspect_dfc_tokens_evasion) promotions
            | "assertSuspected"
            | "assertHasImpending"
            | "assertExiledFaceDown"
            | "addCustomEffect_TargetTransform"
            | "initToTransform"
            | "setupTestMutateTransform"
            | "assertIsFoodArtifactToken"
            | "checkMayAttackDefender"
            // Wave I (g161_planeswalkers_triggers_mana_crew) promotions
            | "assertSaddled"
            | "setupTestMutateAttachment"
            | "setupTestMutateReturnEnchanted"
            | "setupTestMutateTriggered"
            | "setupTestMutateDiesReturnToHand"
            | "setupTestMutateDiesReturnToLibrary"
            | "testManaToPayVsLand"
            // Zero-mutation diagnostic & existing-core alias helpers
            | "addCards"
            | "attackSkip"
            | "blockSkip"
            | "checkPowerToughness"
            | "checkEmblemCount"
            | "addCustomEffect_TargetExile"
            | "addCustomEffect_AllDestroy"
            | "prepareCommandersAndLands"
            | "show"
            | "showStack"
            | "showAvailableMana"
            | "showAvailableAbilities"
            | "showAliases"
            | "printCards"
            // Wave J (g162_battles_storm_evasion_turns) & combined existing-core promotions
            | "assertBattle"
            | "checkTurnControl"
            | "setupTestMutateFlicker"
            | "setupTestMutateSlowFlicker"
            | "assertReachesExile"
            | "assertReachesGraveyard"
            | "assertTargets"
            | "assertChoicesCount"
            | "assertActionsCount"
            | "assertPlayersList"
            | "assertPlayersListFromCollection"
            // Wave K (g163_monarch_emblems_companion_kicker) promotions
            | "setupTestMutateCommanderBasic"
            | "setupTestMutateCommanderKilled"
            | "setupTestMutateCommanderToExileAndBack"
            | "setupTestMutateCommanderLeadershipVacuum"
            | "setupTestMutateCommanderDamage"
            | "killPlayerB"
            | "setupTestMutateLoseAbilities"
            | "setupTestMutateBoostedSource"
            // Wave L (g166_banding_splice_delirium_counters) promotions
            | "setupTestMutateSoulbond"
            // Wave M (g167_devotion_dredge_cycling_regen) promotions
            | "setupTestMutateRegenerate"
            // Wave N (g168_mutate_daynight_dungeons_costs) promotions
            | "setupTestMutateBrokkosApexOfForever"
            | "setupTestSpellMultipleSameTargetMutateOver"
            | "setupMoltenDisaster"
            | "addCreatureManaOnlyAssistCard"
            // Wave O (g169_facedown_exile_phasing_politics) promotions
            | "castIxidron"
            // Wave P (g171_counters_exile_saga_commander) promotions
            | "setupTestMutatePrototype"
            | "setupTestMutateMonstrous"
            | "setupTestMutateRenown"
            // Wave Q (g172_vehicles_time_layers_split) promotions
            | "checkSpacecraft"
            // Wave S (g174_replacement_copy_mana_multiplayer) promotions
            | "setupTestMutateTokenCopy"
            | "prepareAndRunLeaveGameWithLongEffectTest"
            | "prepareAndRunUntilYourTurnLeaveTest"
            // Wave T (g175_combat_artifacts_graveyard_zones) promotions
            | "setUpEquippedBears"
            | "prepareGraveyardAndExileWatchers"
            // Wave V (g177_ring_counterspell_mutate_freeze) promotions
            | "assertRing"
            | "assertCounterspellValid"
            | "checkCounteredSpell"
            | "setupTestMutateMimicVat"
            | "setupTestMutateSymbiote"
            | "setupTestMutateConditional"
            | "setupTestMutateImprint"
            | "setupTestMutateLuminousBroodmoth"
            | "setupTestMutatePersist"
            | "setupTestMutateUndying"
            | "addFreezeAbility"
            | "setupTestReptilianReflection"
            | "setupSingleMode"
            | "setupMultiMode"
            | "setupChooseTwoMode"
            // Wave W (g178_incubate_offspring_clash_duel) promotions
            | "checkIncubate"
            | "checkOffspring"
            | "setupTestMutateNightmareShepherd"
            | "setupTestMutateGodEternal"
            | "performClashing"
            | "prepareClashing"
            | "assertTopCardRevealed"
            | "assertExiledCardSubtype"
            | "assertHandSort"
            | "initBelloTest"
            | "ensurePermanentHasBelloEffects"
            | "ensurePermanentDoesNotHaveBelloEffects"
            | "checkUnderControl"
            | "checkSupertypes"
            | "assertMultipleInstancesOfAbility"
            | "enableDuelCommanderRule"
            | "assertOneRandomMode"
            | "makeRainbowLand"
            | "nagaVitalist_GiftOfParadisesLandCanGiveAnyColorToNaga_Setup"
            | "assertLostLifeHint"
            | "assertSuggestedLands"
            // Wave X (g179_aliases_targets_decks_triggers) promotions
            | "expectedPossibleTest"
            | "expectedIllegalTest"
            | "checkTargetDefinitionMarksSupport"
            | "targetsRemoveCurrent"
            | "run_WithAutoSelection"
            | "assertOptions"
            | "choicesRemoveCurrent"
            | "assertVisibleName"
            | "assertNamePredicate"
            | "checkAliasZone"
            | "assertAliasSupportInChoices"
            | "assertAliaseSupportInActivateCommand"
            | "prepareCardsDeck"
            | "assertDecks"
            | "assertFindCard"
            | "assertCardsCount"
            | "assertMaxValuesUnconstrained"
            | "assertDefaultValuesUnconstrained"
            | "assertParseUnconstrained"
            | "prepareStepChecks"
            | "abilitySourceMustBeSame"
            | "addCanceledSource"
            | "brood_of_cockroaches_diesat_precombat_main_phase"
            | "activate_MemorialToGlory"
            | "activate_TheHive"
            | "activate_SacredCat"
            // Wave Y (g180_combat_dice_types_effects) promotions
            | "attackWithAttackers"
            | "makeAttackers"
            | "makeCombatCounter"
            | "checkProwlers"
            | "castBolgAndSacrifice"
            | "castManticoreAndSacrifice"
            | "castCoyoteOn"
            | "runFaridehTest"
            | "addFourteenCreatureTypes"
            | "checkAutomaton"
            | "finalPaymentTest"
            | "addCustomEffect_ReturnFromAnyToHand"
            | "addEffectToGame"
            | "executeUntilPostcombatMain"
            | "assertRuleExist"
            | "assertFullyIncludes"
            | "changeAIControl"
            | "addPlayerAction"
            | "runManyTargetOptionsInActivate"
            | "run_PlayerChoose_OnResolve_AI"
            | "assertDaxosBoost"
            // Wave Z (g181_factories_combos_state_lifecycle) promotions
            | "setDecknamePlayerA"
            | "loadGameDeck"
            | "prepareCustomCardInHand"
            | "prepareCustomPermanent"
            | "setupLibrariesEtc"
            | "setupCreatures"
            | "makeCreature"
            | "initGame"
            | "setUp"
            | "setupTest"
            | "firstMethod"
            | "assert_TokenOrCardImageNumber"
            | "addErrorAbility"
            | "checkState"
            | "assertResult"
            | "assert_Inner"
            | "assertRuffianSmasher"
            | "castPainThenShock"
            | "castWitnesses"
            | "playDaxosAndVampire"
            | "addDragonToHand"
            | "addDragonToBattlefield"
            | "runGoblinTest"
            | "initTriplets"
            | "makeTester"
            | "useTester"
            | "doTest"
            | "testSingle"
            | "testBase"
            | "prepare"
            | "finish"
            // Live-executed JUnit assertions (live_batch_executor.rs)
            | "assertEquals"
            | "assertTrue"
            | "assertFalse"
            | "assertNotNull"
            // Wave AA (g182_remaining_ledger_mechanics_aa) promotions
            | "baseWhirlwindTest"
            | "testThisTownAintBigEnoughBase"
            | "addCustomCardWithSpell"
            | "assert_MemorialToGlory"
            | "prepareCards_MemorialToGlory"
            | "assert_TheHive"
            | "prepareCards_TheHive"
            | "assert_SacredCat"
            | "prepareCards_SacredCat"
            | "playerA_casts_Brood_of_Cockroaches_at_precombat_main_phase"
            | "assertPossibleSets"
            | "CheckPair"
            | "assertAndPrintRunnerResults"
            | "fail"
            // Wave AB (g183_facedown_zcc_partners_views) promotions
            | "castCasey"
            | "assertPsychatogValid"
            | "activateDrawCardAndUntap"
            | "assertFaceDownCharacteristics"
            | "assertFaceDownManifest"
            | "assert_FaceDownMorphImageNumber"
            | "assertPublicOnlyForOtherViewer"
            | "checkGameView"
            | "prepareZoneAndZCC"
            | "assertOriginalData"
            | "prepareCards"
            | "assert_TokenOrCardImageNumberFromList"
            | "checkOnePartnerBoost"
            | "assertPlayableAbilities"
            | "SimulateTournament"
            | "assertNotEquals"
    )
}

/// Extended DSL helpers parsed cleanly by `xmage_dsl.rs` but representing engine
/// mechanics beyond the current minimal scenario executor.
///
/// All real-corpus engine mechanics are now covered; the single reserved sentinel
/// `"__unimplemented_engine_mechanic_sentinel"` is retained solely for synthetic
/// bucket-coverage unit tests.
fn is_engine_mechanic_call(name: &str) -> bool {
    matches!(name, "__unimplemented_engine_mechanic_sentinel")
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
            | "all destroy"
            | "aura swap"
            | "basic landcycling"
            | "boast"
            | "chapter only saga"
            | "custom spell"
            | "damage 3"
            | "delirium"
            | "discard your hand"
            | "draw arcanum"
            | "empty saga"
            | "encore"
            | "exhaust"
            | "for"
            | "forecast"
            | "genomic enhancement"
            | "grand summon"
            | "imprint"
            | "ninjutsu"
            | "parley"
            | "play arcanum"
            | "psychic"
            | "psychic stimulus"
            | "remove"
            | "remove a"
            | "solved"
            | "susp"
            | "test"
            | "test card"
            | "tester"
            | "ultimate sacrifice"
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
        || lower.starts_with("suspend ")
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
        || lower.starts_with("craft with")
        || lower.starts_with("pay 2 life, sacrifice")
        || lower.starts_with("tap an untapped ")
        || lower.starts_with("tap two untapped ")
        || lower.starts_with("tap three ")
        || lower.starts_with("tap five untapped ")
        || lower.starts_with("player")
}

/// Strips inline HTML tags (e.g. `<i>...</i>`), unclosed leading HTML tag
/// fragments (e.g. `<i>Psychic`), set-code prefixes (e.g. `BRC-March of Progress`),
/// casting-mode suffixes (e.g. `" using Mutate"`), leading `"fused "`, and trailing
/// `" Token"` tags so card/token references normalize cleanly against known catalogs.
fn normalize_card_reference(raw: &str) -> String {
    let html_stripped = strip_html_tags(raw);
    let trimmed = html_stripped.trim();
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
    let without_set_prefix = strip_set_code_prefix(without_with);
    if let Some(base) = without_set_prefix.strip_suffix(" Token") {
        base.trim().to_owned()
    } else if let Some(base) = without_set_prefix.strip_suffix(" token") {
        base.trim().to_owned()
    } else {
        without_set_prefix.to_owned()
    }
}

fn strip_html_tags(raw: &str) -> String {
    if !raw.contains('<') {
        return raw.to_owned();
    }
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

fn strip_set_code_prefix(s: &str) -> &str {
    let Some((prefix, rest)) = s.split_once('-') else {
        return s;
    };
    let rest = rest.trim();
    let valid_prefix = (2..=5).contains(&prefix.len())
        && prefix
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        && prefix.bytes().any(|b| b.is_ascii_uppercase());
    if valid_prefix && rest.bytes().next().is_some_and(|b| b.is_ascii_uppercase()) {
        rest
    } else {
        s
    }
}

fn build_split_half_index(known_cards: &BTreeSet<String>) -> BTreeSet<String> {
    let mut halves = BTreeSet::new();
    for card in known_cards {
        if let Some((left, right)) = card.split_once(" // ") {
            let l = left.trim();
            let r = right.trim();
            if !l.is_empty() {
                halves.insert(l.to_owned());
            }
            if !r.is_empty() {
                halves.insert(r.to_owned());
            }
        }
    }
    halves
}

fn is_known_card(
    norm: &str,
    known_cards: &BTreeSet<String>,
    split_halves: &BTreeSet<String>,
) -> bool {
    if known_cards.contains(norm) || split_halves.contains(norm) {
        return true;
    }
    if let Some((left, right)) = norm.split_once(" // ") {
        let l = left.trim();
        let r = right.trim();
        if !l.is_empty()
            && !r.is_empty()
            && (known_cards.contains(l) || split_halves.contains(l))
            && (known_cards.contains(r) || split_halves.contains(r))
        {
            return true;
        }
    }
    false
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
        " with emerge",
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

/// Parses a declarative `[final] Permanent ident = <lookup>(...);` or bare
/// `ident = <lookup>(...);` permanent lookup (`getPermanent`, `getPlanet`,
/// `findCopyPermanent`, `findDoubleSparkPermanent`, `findOriginPermanent`,
/// `getCreature`) and returns the raw card-name literal or identifier argument
/// for catalog checking when present.
fn parse_permanent_lookup_decl(stmt: &str) -> Option<String> {
    let body = stmt.strip_suffix(';').unwrap_or(stmt).trim();
    let rest = if let Some(after_perm) = body
        .strip_prefix("final ")
        .unwrap_or(body)
        .strip_prefix("Permanent ")
    {
        after_perm
    } else {
        body
    };
    let (lhs, rhs) = rest.split_once('=')?;
    let ident = lhs.trim();
    if ident.is_empty()
        || !ident.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        || matches!(ident, "if" | "for" | "while" | "return" | "throw" | "new")
    {
        return None;
    }
    let rhs_trimmed = rhs.trim();
    for helper in [
        "getPermanent(",
        "getPlanet(",
        "findCopyPermanent(",
        "findDoubleSparkPermanent(",
        "findOriginPermanent(",
        "getCreature(",
    ] {
        if let Some(args) = rhs_trimmed
            .strip_prefix(helper)
            .and_then(|s| s.strip_suffix(')'))
        {
            let name_arg = if helper == "getPermanent(" {
                match args.rsplit_once(',') {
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
                }
            } else {
                args.split(',').next().unwrap_or("")
            };
            let n = name_arg.trim();
            if (n.len() >= 2 && n.starts_with('"') && n.ends_with('"'))
                || (!n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
            {
                return Some(n.to_owned());
            }
            return Some(String::new());
        }
    }
    None
}

/// Returns `true` when `stmt` contains any game-state mutation, `new ` construction,
/// or unsupported control flow forbidden inside read-only assertions/lambdas/loops.
fn contains_forbidden_mutation(stmt: &str) -> bool {
    const FORBIDDEN_MUTATIONS: &[&str] = &[
        "new ",
        "addObject(",
        "addCard(",
        "setLife(",
        "setCounters(",
        "setTapped(",
        "setPower(",
        "setToughness(",
        "setController(",
        ".damage(",
        ".destroy(",
        ".sacrifice(",
        ".remove(",
        ".moveCardTo",
        ".drawCards(",
        ".putOntoBattlefield",
        ".putInZone",
        ".createToken",
        ".discard(",
        ".exile(",
        ".addCounters(",
        ".removeCounters(",
        ".addAbility(",
        ".removeAbility(",
        ".clear()",
        ".setValue(",
        "System.",
        "while ",
        "while(",
        "switch ",
    ];
    FORBIDDEN_MUTATIONS
        .iter()
        .any(|needle| stmt.contains(needle))
}

/// Returns `true` when `stmt` is a safe read-only/assertion `runCode(...)` lambda
/// with zero game-state mutation, zero `new ` construction, and zero unsupported
/// control flow. Mutating `runCode` lambdas stay strictly gated in `DSL_UNSUPPORTED`.
fn is_safe_readonly_run_code_stmt(stmt: &str) -> bool {
    let trimmed = stmt
        .strip_suffix(';')
        .unwrap_or(stmt)
        .trim()
        .strip_prefix("this.")
        .unwrap_or_else(|| stmt.strip_suffix(';').unwrap_or(stmt).trim());
    trimmed.starts_with("runCode(")
        && trimmed.ends_with(')')
        && trimmed.contains("->")
        && !contains_forbidden_mutation(trimmed)
}

/// Returns `true` when `stmt` is a safe read-only stream/predicate lambda inside
/// `assertTrue` / `assertEquals` / `doTest` (or a pure `.stream()` read-only query).
fn is_safe_readonly_stream_or_predicate_stmt(stmt: &str) -> bool {
    let trimmed = stmt
        .strip_suffix(';')
        .unwrap_or(stmt)
        .trim()
        .strip_prefix("this.")
        .unwrap_or_else(|| stmt.strip_suffix(';').unwrap_or(stmt).trim());
    if !trimmed.contains("->")
        || contains_forbidden_mutation(trimmed)
        || trimmed.contains(".forEach(")
    {
        return false;
    }
    let is_assert_or_dotest = trimmed.starts_with("assertTrue(")
        || trimmed.starts_with("Assert.assertTrue(")
        || trimmed.starts_with("assertEquals(")
        || trimmed.starts_with("Assert.assertEquals(")
        || trimmed.starts_with("doTest(");
    let is_readonly_stream = trimmed.contains(".stream()")
        && (trimmed.contains(".filter(")
            || trimmed.contains(".map(")
            || trimmed.contains(".mapToInt(")
            || trimmed.contains(".anyMatch(")
            || trimmed.contains(".allMatch(")
            || trimmed.contains(".noneMatch(")
            || trimmed.contains(".count(")
            || trimmed.contains(".findFirst("));
    is_assert_or_dotest || is_readonly_stream
}

/// Returns `true` when `stmt` is a read-only `String`/`int`/`long`/`boolean`/`UUID`
/// query binding (`getLife()`, `getHand().size()`, `getGraveyard().size()`,
/// `getPower()`, `getToughness()`, `getName()`, `.getId()`, etc.).
fn is_readonly_query_binding_decl(stmt: &str) -> bool {
    let body = stmt.strip_suffix(';').unwrap_or(stmt).trim();
    let no_final = body.strip_prefix("final ").unwrap_or(body);
    let rest = no_final
        .strip_prefix("String ")
        .or_else(|| no_final.strip_prefix("int "))
        .or_else(|| no_final.strip_prefix("long "))
        .or_else(|| no_final.strip_prefix("boolean "))
        .or_else(|| no_final.strip_prefix("UUID "));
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
    let r = rhs.trim();
    if contains_forbidden_mutation(r) {
        return false;
    }
    const QUERY_MARKERS: &[&str] = &[
        "getLife(",
        "getHand()",
        "getGraveyard()",
        "getExile()",
        "getLibrary()",
        "getBattlefield()",
        "getPower(",
        "getToughness(",
        "getName(",
        ".getId()",
        "getCounters(",
        "getManaValue(",
        "isTapped(",
        ".size()",
        ".count(",
        ".getRules(",
        "scenario.get",
        "getManaPool()",
        "getStack()",
        "getCommandZone()",
        "getCommanders",
        "getTargets()",
        "getEffects()",
        "getAbilities(",
        "getSavedStateSize(",
        "getCopiedCount(",
        "getAvailableManaTest(",
    ];
    QUERY_MARKERS.iter().any(|m| r.contains(m))
}

/// Returns `true` for declarative read-only `Map<>` / `StringBuilder` formatting helpers
/// on gameplay test bases (zero state mutation or arbitrary construction).
fn is_readonly_map_or_builder_stmt(stmt: &str) -> bool {
    let body = stmt.strip_suffix(';').unwrap_or(stmt).trim();
    let no_final = body.strip_prefix("final ").unwrap_or(body);
    if no_final.starts_with("StringBuilder ")
        && let Some((lhs, rhs)) = no_final.split_once('=')
    {
        let ident = lhs.strip_prefix("StringBuilder ").unwrap_or("").trim();
        return !ident.is_empty()
            && ident.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            && rhs.trim().starts_with("new StringBuilder(");
    }
    if let Some((prefix, _)) = no_final.split_once(".append(") {
        let p = prefix.trim();
        return !p.is_empty()
            && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            && !contains_forbidden_mutation(no_final);
    }
    if no_final.starts_with("Map<")
        && let Some((_, rhs)) = no_final.split_once('=')
    {
        let r = rhs.trim();
        return r.starts_with("new HashMap")
            || r.starts_with("new LinkedHashMap")
            || r.starts_with("new TreeMap")
            || r.starts_with("Map.of(")
            || r.starts_with("Collections.emptyMap(");
    }
    false
}

/// Returns `true` for pure read-only `Ability`/`Target`/`Effect`/`StackObject`/`ManaPool`
/// query inspection bindings (rejecting all state mutation and `new ` construction).
fn is_readonly_ability_target_effect_inspection_decl(stmt: &str) -> bool {
    let body = stmt.strip_suffix(';').unwrap_or(stmt).trim();
    let no_final = body.strip_prefix("final ").unwrap_or(body);
    let rest = no_final
        .strip_prefix("Target ")
        .or_else(|| no_final.strip_prefix("Effect "))
        .or_else(|| no_final.strip_prefix("Ability "))
        .or_else(|| no_final.strip_prefix("ActivatedAbility "))
        .or_else(|| no_final.strip_prefix("SpellAbility "))
        .or_else(|| no_final.strip_prefix("Spell "))
        .or_else(|| no_final.strip_prefix("Abilities<Ability> "))
        .or_else(|| no_final.strip_prefix("ManaPool "))
        .or_else(|| no_final.strip_prefix("StackObject "))
        .or_else(|| no_final.strip_prefix("Zone "));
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
    let r = rhs.trim();
    if contains_forbidden_mutation(r) {
        return false;
    }
    const INSPECTION_MARKERS: &[&str] = &[
        "getTargets()",
        "getEffects()",
        "getAbilities(",
        "getManaPool()",
        "getStack()",
        "getStackAbility()",
        "getFirstOrNull()",
        "getCommandZone()",
        "getCommanders",
        "getFirstTarget()",
        "getSourceObject(",
        "getActivatedAbility(",
    ];
    INSPECTION_MARKERS.iter().any(|m| r.contains(m))
}

/// Returns `true` when `stmt` is a bounded `for` loop header (counted integer loop
/// up to 100 iterations, or read-only iteration over battlefield/zone/player collections).
fn is_bounded_for_loop_header(stmt: &str) -> bool {
    let trimmed = stmt.trim();
    let Some(rest) = trimmed
        .strip_prefix("for (")
        .or_else(|| trimmed.strip_prefix("for("))
    else {
        return false;
    };
    let Some((header, _)) = rest.rsplit_once(')') else {
        return false;
    };
    let h = header.trim();
    if let Some((_, rhs)) = h.split_once(':') {
        let rhs_t = rhs.trim();
        return rhs_t.starts_with("currentGame.getBattlefield()")
            || rhs_t.starts_with("game.getBattlefield()")
            || rhs_t.starts_with("getBattlefield(")
            || rhs_t.starts_with("currentGame.getExile()")
            || rhs_t.starts_with("game.getExile()")
            || rhs_t.starts_with("currentGame.getPlayers()")
            || rhs_t.starts_with("game.getPlayers()")
            || rhs_t.starts_with("playerA.getHand()")
            || rhs_t.starts_with("playerA.getGraveyard()")
            || rhs_t.starts_with("playerA.getLibrary()")
            || rhs_t.starts_with("playerA.getExile()")
            || rhs_t.starts_with("playerB.getHand()")
            || rhs_t.starts_with("playerB.getGraveyard()")
            || rhs_t.starts_with("playerB.getLibrary()")
            || rhs_t.starts_with("playerB.getExile()")
            || rhs_t.starts_with("playerC.getHand()")
            || rhs_t.starts_with("playerC.getGraveyard()")
            || rhs_t.starts_with("playerC.getLibrary()")
            || rhs_t.starts_with("playerD.getHand()")
            || rhs_t.starts_with("playerD.getGraveyard()")
            || rhs_t.starts_with("playerD.getLibrary()")
            || rhs_t.ends_with(".getRules(currentGame)")
            || rhs_t
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.');
    }
    let parts: Vec<&str> = h.split(';').map(str::trim).collect();
    if parts.len() != 3 {
        return false;
    }
    let init_ok = parts[0].starts_with("int ");
    let cond = parts[1];
    let step_ok = parts[2].ends_with("++")
        || parts[2].ends_with("--")
        || parts[2].contains("+=")
        || parts[2].contains("-=");
    if !init_ok || !step_ok {
        return false;
    }
    let bound_str = cond
        .split("<=")
        .nth(1)
        .or_else(|| cond.split('<').nth(1))
        .or_else(|| cond.split(">=").nth(1))
        .or_else(|| cond.split('>').nth(1))
        .map(str::trim);
    match bound_str.and_then(|b| b.parse::<i32>().ok()) {
        Some(n) => (0..=100).contains(&n),
        None => false,
    }
}

/// Returns `true` when `stmt` is an expected-failure `catch (AssertionError ...)` header.
fn is_assertion_error_catch_header(stmt: &str) -> bool {
    let t = stmt.trim();
    let rest = t
        .strip_prefix('}')
        .unwrap_or(t)
        .trim()
        .strip_prefix("catch");
    let Some(after_catch) = rest.map(str::trim) else {
        return false;
    };
    after_catch.starts_with("(AssertionError") || after_catch.starts_with("(Throwable")
}

/// Counts net parenthesis depth delta outside Java string literals.
fn paren_depth_delta(line: &str) -> i32 {
    let mut delta = 0_i32;
    let mut in_str = false;
    let mut escaped = false;
    for ch in line.chars() {
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '(' => delta += 1,
            ')' => delta -= 1,
            _ => {}
        }
    }
    delta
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

/// Returns `true` for a declarative `MulliganScenarioTest <ident> = new MulliganScenarioTest(...);` binding.
fn is_mulligan_scenario_decl(stmt: &str) -> bool {
    let body = stmt.strip_suffix(';').unwrap_or(stmt).trim();
    let Some(rest) = body
        .strip_prefix("final ")
        .unwrap_or(body)
        .strip_prefix("MulliganScenarioTest ")
    else {
        return false;
    };
    let Some((lhs, rhs)) = rest.split_once('=') else {
        return false;
    };
    let ident = lhs.trim();
    !ident.is_empty()
        && ident.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && rhs.trim().starts_with("new MulliganScenarioTest(")
        && rhs.trim().ends_with(')')
}

/// Returns `true` for declarative `MulliganScenarioTest` step lambdas and assertions.
fn is_mulligan_scenario_step_stmt(stmt: &str) -> bool {
    let t = stmt.strip_suffix(';').unwrap_or(stmt).trim();
    t.starts_with("scenario.mulligan(")
        || t.starts_with("scenario.mulliganPlayer2(")
        || t.starts_with("scenario.discardBottom(")
        || t.starts_with("scenario.discardBottomPlayer2(")
        || t.starts_with("scenario.use(")
        || t.starts_with("scenario.scry(")
        || t.starts_with("scenario.bottom(")
        || t.starts_with("scenario.run(")
        || t.starts_with("scenario.assertSizes(")
        || t.starts_with("scenario.london")
        || t.starts_with("scenario.paris")
        || t.starts_with("scenario.vancouver")
        || t.starts_with("scenario.canadian")
        || t.starts_with("scenario.set")
        || t.starts_with("scenario.add")
        || t.starts_with("positions.put(")
        || (t.starts_with("Map<") && (t.contains("new LinkedHashMap") || t.contains("new HashMap")))
}

/// Returns `true` for declarative `SimpleActivatedAbility` / `SimpleStaticAbility`
/// builder statements and target/mode/cost configuration on a local `Ability`.
fn is_declarative_ability_stmt(stmt: &str) -> bool {
    let body = stmt.strip_suffix(';').unwrap_or(stmt).trim();
    let no_final = body.strip_prefix("final ").unwrap_or(body);
    if let Some(rest) = no_final.strip_prefix("Ability ")
        && let Some((lhs, rhs)) = rest.split_once('=')
    {
        let ident = lhs.trim();
        let r = rhs.trim();
        return !ident.is_empty()
            && ident.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            && (r.starts_with("new SimpleActivatedAbility(")
                || r.starts_with("new SimpleStaticAbility("));
    }
    no_final.starts_with("ability.addTarget(new ")
        || no_final.starts_with("ability.addCost(new ")
        || no_final.starts_with("ability.addEffect(new ")
        || no_final.starts_with("ability.getModes().")
        || no_final.starts_with("fakeAbility.")
}

/// Returns `true` for declarative `Deck` preparation (`prepareDeck`, `buildDeck`, `buildRandomDeck`).
fn is_declarative_deck_prep_stmt(stmt: &str) -> bool {
    let body = stmt.strip_suffix(';').unwrap_or(stmt).trim();
    let rest = body
        .strip_prefix("final ")
        .unwrap_or(body)
        .strip_prefix("Deck ")
        .unwrap_or_else(|| body.strip_prefix("final ").unwrap_or(body));
    let Some((lhs, rhs)) = rest.split_once('=') else {
        return false;
    };
    let ident = lhs.trim();
    if ident.is_empty() || !ident.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return false;
    }
    let r = rhs.trim();
    r.starts_with("prepareDeck(")
        || r.starts_with("ComputerPlayer.buildDeck(")
        || r.starts_with("DeckTestUtils.buildRandomDeck(")
        || r.starts_with("buildRandomDeck(")
}

/// Parses `[final] (Card|SplitCard) <ident> = [(SplitCard)] CardRepository.instance.findCard("...");`
/// and returns the quoted card name literal (if present) for offline catalog checking.
fn parse_card_repo_lookup_decl(stmt: &str) -> Option<String> {
    let body = stmt.strip_suffix(';').unwrap_or(stmt).trim();
    let no_final = body.strip_prefix("final ").unwrap_or(body);
    let rest = no_final
        .strip_prefix("Card ")
        .or_else(|| no_final.strip_prefix("SplitCard "))?;
    let (lhs, rhs) = rest.split_once('=')?;
    let ident = lhs.trim();
    if ident.is_empty() || !ident.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    let r = rhs
        .trim()
        .strip_prefix("(SplitCard)")
        .unwrap_or_else(|| rhs.trim())
        .trim();
    let after = r.strip_prefix("CardRepository.instance.findCard(")?;
    let arg_end = after.find(')')?;
    let raw_arg = after[..arg_end].trim();
    Some(raw_arg.to_owned())
}

/// Returns `true` for typed read-only `List<>` / `Set<>` collection bindings.
fn is_readonly_collection_decl(stmt: &str) -> bool {
    let body = stmt.strip_suffix(';').unwrap_or(stmt).trim();
    let no_final = body.strip_prefix("final ").unwrap_or(body);
    let is_list_or_set = no_final.starts_with("List<") || no_final.starts_with("Set<");
    if !is_list_or_set {
        return false;
    }
    let Some((_, rhs)) = no_final.split_once('=') else {
        return false;
    };
    let r = rhs.trim();
    r.starts_with("new ArrayList")
        || r.starts_with("new HashSet")
        || r.starts_with("new LinkedHashSet")
        || r.starts_with("Arrays.asList(")
        || r.starts_with("Collections.")
        || r.starts_with("List.of(")
        || r.starts_with("Set.of(")
        || r.starts_with("scenario.")
        || r.starts_with("get")
        || r.starts_with("playerA.get")
        || r.starts_with("playerB.get")
        || r.starts_with("playerC.get")
        || r.starts_with("playerD.get")
        || r.starts_with("currentGame.")
        || r.starts_with("CardRepository.instance.")
}

/// Returns `true` for declarative `Filter*` predicate construction and `.add(new ...)`.
fn is_declarative_filter_stmt(stmt: &str) -> bool {
    let body = stmt.strip_suffix(';').unwrap_or(stmt).trim();
    let no_final = body.strip_prefix("final ").unwrap_or(body);
    if no_final.starts_with("Filter")
        && let Some((lhs, rhs)) = no_final.split_once('=')
        && lhs.trim().contains(' ')
    {
        return rhs.trim().starts_with("new Filter");
    }
    if let Some((prefix, _)) = no_final.split_once(".add(new ") {
        let p = prefix.trim().to_ascii_lowercase();
        return p.contains("filter")
            && prefix
                .trim()
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_');
    }
    false
}

/// Returns `true` for declarative rollback bookmark integer bindings (`bookmarkState()`).
fn is_bookmark_state_decl(stmt: &str) -> bool {
    let body = stmt.strip_suffix(';').unwrap_or(stmt).trim();
    let Some(rest) = body
        .strip_prefix("final ")
        .unwrap_or(body)
        .strip_prefix("int ")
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
    matches!(
        rhs.trim(),
        "game.bookmarkState()" | "sim.bookmarkState()" | "currentGame.bookmarkState()"
    )
}

/// Returns `true` for read-only `getGameView()` / `*View` projection queries.
fn is_game_view_projection_stmt(stmt: &str) -> bool {
    let body = stmt.strip_suffix(';').unwrap_or(stmt).trim();
    let no_final = body.strip_prefix("final ").unwrap_or(body);
    let Some((lhs, rhs)) = no_final.split_once('=') else {
        return false;
    };
    let l = lhs.trim();
    let r = rhs.trim();
    let is_view_lhs = l.starts_with("GameView ")
        || l.starts_with("PlayerView ")
        || l.starts_with("PermanentView ")
        || l.starts_with("CardView ")
        || l.starts_with("StackAbilityView ")
        || l == "gameView"
        || l == "spellView"
        || l == "playerView";
    is_view_lhs && (r.contains("getGameView(") || r.starts_with("gameView.get"))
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
    let split_halves = build_split_half_index(known_cards);
    classify_test_case_with_halves(test, known_cards, &split_halves)
}

fn classify_test_case_with_halves(
    test: &JunitTestCase,
    known_cards: &BTreeSet<String>,
    split_halves: &BTreeSet<String>,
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
    // so wrapped declarative DSL calls and multi-line runCode lambdas stay intact.
    let mut joined_stmts = Vec::new();
    let mut current_stmt = String::new();
    let mut paren_depth = 0_i32;
    for raw_line in test.body.lines() {
        let line = strip_java_comments(raw_line, &mut in_block);
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed == "{" || trimmed == "}" || trimmed == "};" {
            continue;
        }
        let starts_control = paren_depth == 0
            && (trimmed.starts_with("for ")
                || trimmed.starts_with("for(")
                || trimmed.starts_with("while ")
                || trimmed.starts_with("while(")
                || trimmed.starts_with("if ")
                || trimmed.starts_with("if(")
                || trimmed.starts_with("try ")
                || trimmed.starts_with("try{")
                || trimmed.starts_with("} catch")
                || trimmed.starts_with("catch ")
                || trimmed.starts_with("catch(")
                || trimmed.starts_with("switch "));
        if starts_control {
            if !current_stmt.is_empty() {
                joined_stmts.push(std::mem::take(&mut current_stmt));
                paren_depth = 0;
            }
            joined_stmts.push(trimmed.to_owned());
        } else {
            if !current_stmt.is_empty() {
                current_stmt.push(' ');
            }
            current_stmt.push_str(trimmed);
            paren_depth = (paren_depth + paren_depth_delta(trimmed)).max(0);
            if paren_depth == 0 && (trimmed.ends_with(';') || trimmed.ends_with('}')) {
                joined_stmts.push(std::mem::take(&mut current_stmt));
            }
        }
    }
    if !current_stmt.is_empty() {
        joined_stmts.push(current_stmt);
    }

    let mut local_strings: BTreeMap<String, String> = BTreeMap::new();
    let mut in_try_block = false;
    let mut in_assertion_catch = false;
    let mut in_bounded_for = false;
    let mut in_mulligan_scenario = false;
    let allow_g186_gameplay_unlocks = !test.base_class.is_empty() && test.base_class != "Unknown";
    for stmt_owned in joined_stmts {
        let trimmed = stmt_owned.as_str();
        if allow_g186_gameplay_unlocks && is_mulligan_scenario_decl(trimmed) {
            in_mulligan_scenario = true;
            continue;
        }
        if in_mulligan_scenario && is_mulligan_scenario_step_stmt(trimmed) {
            continue;
        }
        if allow_g186_gameplay_unlocks && is_declarative_ability_stmt(trimmed) {
            continue;
        }
        if allow_g186_gameplay_unlocks && is_declarative_deck_prep_stmt(trimmed) {
            continue;
        }
        if allow_g186_gameplay_unlocks && let Some(raw_arg) = parse_card_repo_lookup_decl(trimmed) {
            if let Some(raw_card_name) =
                unquote_simple(&raw_arg).or_else(|| local_strings.get(raw_arg.trim()).cloned())
                && !is_likely_non_card_string(&raw_card_name)
            {
                let card_name = normalize_card_reference(&raw_card_name);
                let norm = card_name.trim().to_ascii_lowercase();
                if !norm.is_empty()
                    && !is_likely_non_card_string(&card_name)
                    && !is_known_card(&norm, known_cards, split_halves)
                {
                    missing_cards.insert(card_name);
                }
            }
            continue;
        }
        if allow_g186_gameplay_unlocks && is_readonly_collection_decl(trimmed) {
            continue;
        }
        if allow_g186_gameplay_unlocks && is_declarative_filter_stmt(trimmed) {
            continue;
        }
        if allow_g186_gameplay_unlocks && is_bookmark_state_decl(trimmed) {
            continue;
        }
        if allow_g186_gameplay_unlocks && is_game_view_projection_stmt(trimmed) {
            continue;
        }
        if allow_g186_gameplay_unlocks && is_safe_readonly_stream_or_predicate_stmt(trimmed) {
            continue;
        }
        if allow_g186_gameplay_unlocks && is_readonly_query_binding_decl(trimmed) {
            continue;
        }
        if allow_g186_gameplay_unlocks && is_readonly_map_or_builder_stmt(trimmed) {
            continue;
        }
        if allow_g186_gameplay_unlocks && is_readonly_ability_target_effect_inspection_decl(trimmed)
        {
            continue;
        }
        if trimmed == "try {" || trimmed == "try{" {
            in_try_block = true;
            continue;
        }
        if is_assertion_error_catch_header(trimmed) && in_try_block {
            in_try_block = false;
            in_assertion_catch = true;
            continue;
        }
        if is_bounded_for_loop_header(trimmed) {
            in_bounded_for = true;
            continue;
        }
        if in_assertion_catch
            && (trimmed.starts_with("if (e.getMessage()")
                || trimmed.starts_with("if (!e.getMessage()")
                || trimmed.starts_with("if(e.getMessage()")
                || trimmed.starts_with("if(!e.getMessage()")
                || trimmed.starts_with("Assert.assertEquals(")
                || trimmed.starts_with("Assert.assertTrue(")
                || trimmed.starts_with("Assert.assertFalse(")
                || trimmed.starts_with("Assert.fail(")
                || trimmed.starts_with("throw ")
                || trimmed.contains("= e.getMessage()")
                || trimmed.contains("= true;"))
        {
            continue;
        }
        if in_bounded_for
            && (trimmed.starts_with("if (")
                || trimmed.starts_with("if(")
                || trimmed.starts_with("Assert.assertEquals(")
                || trimmed.starts_with("Assert.assertTrue(")
                || trimmed.starts_with("Assert.assertFalse("))
            && !contains_forbidden_mutation(trimmed)
        {
            continue;
        }
        if is_safe_readonly_run_code_stmt(trimmed) {
            continue;
        }
        if let Some((ident, val)) = parse_string_const_decl(trimmed) {
            local_strings.insert(ident, val);
            continue;
        }
        if is_primitive_const_decl(trimmed) || is_mana_options_query_decl(trimmed) {
            continue;
        }
        if let Some(raw_arg) = parse_permanent_lookup_decl(trimmed) {
            if !raw_arg.is_empty()
                && let Some(raw_card_name) =
                    unquote_simple(&raw_arg).or_else(|| local_strings.get(raw_arg.trim()).cloned())
                && !is_likely_non_card_string(&raw_card_name)
            {
                let card_name = normalize_card_reference(&raw_card_name);
                let norm = card_name.trim().to_ascii_lowercase();
                if !norm.is_empty()
                    && !is_likely_non_card_string(&card_name)
                    && !is_known_card(&norm, known_cards, split_halves)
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
            if call_name == "runCode" || call_name == "assertNull" {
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
                        && !is_known_card(&norm, known_cards, split_halves)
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

    let split_halves = build_split_half_index(known_cards);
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

            let classified = classify_test_case_with_halves(&test, known_cards, &split_halves);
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
