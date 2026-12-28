//! Complete Book 1-5B (`v1.0`-`v4.8`) story campaign and 51-act stage-play catalog
//! linked directly to all 416 unique HSR planar cards (`ef-hsr-sets` + `ef-hsr-planar-expansion`).

use std::collections::{BTreeMap, BTreeSet};

use ef_audio_director::WorldAlbum;
use ef_hsr_planar_expansion::{TOTAL_EXPANSION_CARDS, build_hsr_planar_expansion};
use ef_hsr_sets::{ALL_HSR_RECORDS_SIZE, CardRarity, all_hsr_card_records};
use ef_stage3d_theater_player::{format_act_id, volume_book_ordinal};
use ef_story_campaign_ux::canonical_story_encounters;
use serde::{Deserialize, Serialize};

use crate::CampaignCompleteError;

/// Number of main narrative books (`book-01`..`book-05b`).
pub const MAIN_BOOK_COUNT: usize = 7;

/// Number of stage-play acts per main narrative book (5-Act Play Cycle).
pub const ACTS_PER_MAIN_BOOK: usize = 5;

/// Number of companion novellas (`n1-1`..`n5-1`, `nc1`..`nc3`).
pub const NOVELLA_COUNT: usize = 16;

/// Number of stage-play acts per novella (1-Act Play).
pub const ACTS_PER_NOVELLA: usize = 1;

/// Total stage-play acts across all 7 main books (`7 * 5 = 35`).
pub const MAIN_PLAY_ACT_COUNT: usize = MAIN_BOOK_COUNT * ACTS_PER_MAIN_BOOK;

/// Total stage-play acts across all 16 novellas (`16 * 1 = 16`).
pub const NOVELLA_PLAY_ACT_COUNT: usize = NOVELLA_COUNT * ACTS_PER_NOVELLA;

/// Total stage-play acts across the complete campaign (`35 + 16 = 51`).
pub const TOTAL_STAGE_PLAY_ACTS: usize = MAIN_PLAY_ACT_COUNT + NOVELLA_PLAY_ACT_COUNT;

/// Exact card count contributed by `ef-hsr-sets::all_hsr_card_records`.
pub const BASE_HSR_CARD_COUNT: usize = ALL_HSR_RECORDS_SIZE;

/// Exact card count contributed by `ef-hsr-planar-expansion::build_hsr_planar_expansion`.
pub const EXPANSION_CARD_COUNT: usize = TOTAL_EXPANSION_CARDS;

/// Exact combined unique HSR planar card count (`356 + 60 = 416`).
pub const TOTAL_PLANAR_CARDS: usize = BASE_HSR_CARD_COUNT + EXPANSION_CARD_COUNT;

/// Classification distinguishing 5-Act main books from 1-Act novellas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VolumeKind {
    /// Main narrative book with a 5-Act stage-play cycle.
    MainBook,
    /// Companion novella with a standalone 1-Act stage play.
    Novella,
}

/// Source catalog contributing a planar card record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanarCardSource {
    /// Base 356-card catalog from `ef-hsr-sets`.
    BaseCatalog,
    /// Extended 60-card expansion catalog from `ef-hsr-planar-expansion`.
    PlanarExpansion,
}

/// Compact deterministic reference to one verified HSR planar card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanarCardRef {
    /// Globally unique lowercase card definition ID.
    pub card_id: String,
    /// Printed display name of the card.
    pub name: String,
    /// Uppercase 3-letter set code (`PEN`, `PE2`, `XLU`, `AMP`, `HSS`, `JVI`, `BLB`, `XZA`, `AMC`, `AEC`).
    pub set_code: String,
    /// Originating catalog crate.
    pub source: PlanarCardSource,
    /// Print rarity tier.
    pub rarity: CardRarity,
    /// Minimum narrative book ordinal required to surface this card (`1..=5`).
    pub spoiler_book_gate: u32,
    /// `true` when the base card carries a multi-phase boss saga or boss role.
    pub is_boss_card: bool,
}

/// Single playable/watchable stage-play act inside a book or novella.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StagePlayActSpec {
    /// Stable act identifier formatted via `ef_stage3d_theater_player::format_act_id`.
    pub act_id: String,
    /// Owning volume identifier.
    pub volume_id: String,
    /// One-based act number (`1..=5` for main books, `1` for novellas).
    pub act_number: u32,
    /// Spoiler-safe display title for this act.
    pub title: String,
    /// Zero-based sequential chapter index within the owning volume.
    pub chapter_index: u16,
    /// Soundtrack world album used by `ef-audio-director`.
    pub world_album: WorldAlbum,
    /// `true` for the volume's climactic boss act.
    pub is_boss_act: bool,
    /// Boss display name when `is_boss_act` is `true`.
    pub boss_name: Option<String>,
    /// Optional canonical `ef-story-campaign-ux` encounter ID linked to this act.
    pub linked_encounter_id: Option<String>,
    /// Canonical offline speaker IDs appearing in this act.
    pub speaker_cast: Vec<String>,
    /// Card IDs featured in this act.
    pub linked_card_ids: Vec<String>,
}

/// Full specification of one main narrative book or companion novella.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampaignVolumeSpec {
    /// Canonical volume identifier (e.g., `"book-01"`, `"n2-1-high-cloud-quintet"`).
    pub volume_id: String,
    /// Reader-facing spoiler-safe volume title.
    pub title: String,
    /// Covered game version window (e.g., `"v1.0"`, `"v4.5-v4.8"`).
    pub version_range: String,
    /// Main book (5 acts) or companion novella (1 act).
    pub kind: VolumeKind,
    /// Deterministic ordering index (`0..23`).
    pub sequence_index: u8,
    /// One-based book ordinal aligned with `ef_stage3d_theater_player::volume_book_ordinal`.
    pub book_ordinal: u32,
    /// Strict spoiler tier (`1..=4` for Books 1-4B & early novellas; `5` for Books 5A-5B & `n5-1`).
    pub spoiler_tier: u8,
    /// Primary soundtrack world album.
    pub world_album: WorldAlbum,
    /// Volume IDs that must be completed before this volume unlocks.
    pub prerequisite_volumes: Vec<String>,
    /// Boss name heading this volume's finale act.
    pub boss_name: String,
    /// Linked card ID representing this volume's boss (verified against the 416-card catalog).
    pub boss_card_id: String,
    /// Optional canonical `ef-story-campaign-ux` encounter ID linked to the finale act.
    pub linked_encounter_id: Option<String>,
    /// Uppercase set codes mapped to this volume.
    pub associated_set_codes: Vec<String>,
    /// All planar card IDs linked to this volume (every card across all 416 is covered).
    pub linked_card_ids: Vec<String>,
    /// Ordered stage-play acts (5 for main books, 1 for novellas).
    pub acts: Vec<StagePlayActSpec>,
    /// XP awarded upon defeating the volume's boss act.
    pub xp_reward: u32,
    /// Spoiler-safe reader synopsis.
    pub synopsis: String,
}

impl CampaignVolumeSpec {
    /// Returns this volume's finale boss act specification.
    #[must_use]
    pub fn boss_act(&self) -> Option<&StagePlayActSpec> {
        self.acts.iter().find(|act| act.is_boss_act)
    }

    /// Returns `true` when this volume falls in the early spoiler-firewalled band (`1..=4`).
    #[must_use]
    pub const fn is_early_spoiler_firewalled(&self) -> bool {
        self.spoiler_tier <= 4
    }
}

/// Verified complete Book 1-5B (`v1.0`-`v4.8`) campaign catalog covering 51 acts and 416 cards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampaignCatalog {
    /// All 23 volumes in deterministic sequence order (7 main books + 16 novellas).
    pub volumes: Vec<CampaignVolumeSpec>,
    /// All 416 unique verified HSR planar cards in deterministic sorted ID order.
    pub cards: Vec<PlanarCardRef>,
    /// Count of base `ef-hsr-sets` cards (`356`).
    pub base_card_count: usize,
    /// Count of `ef-hsr-planar-expansion` cards (`60`).
    pub expansion_card_count: usize,
    /// Combined unique planar card count (`416`).
    pub total_card_count: usize,
    /// Number of main narrative books (`7`).
    pub main_book_count: usize,
    /// Number of companion novellas (`16`).
    pub novella_count: usize,
    /// Total stage-play acts across all volumes (`51`).
    pub total_act_count: usize,
    /// All canonical `ef-story-campaign-ux` encounter IDs verified as linked.
    pub canonical_encounter_ids: Vec<String>,
}

impl CampaignCatalog {
    /// Looks up a volume by exact `volume_id`.
    #[must_use]
    pub fn find_volume(&self, volume_id: &str) -> Option<&CampaignVolumeSpec> {
        self.volumes.iter().find(|vol| vol.volume_id == volume_id)
    }

    /// Looks up a stage-play act and its owning volume by exact `act_id`.
    #[must_use]
    pub fn find_act(&self, act_id: &str) -> Option<(&CampaignVolumeSpec, &StagePlayActSpec)> {
        for vol in &self.volumes {
            if let Some(act) = vol.acts.iter().find(|act| act.act_id == act_id) {
                return Some((vol, act));
            }
        }
        None
    }

    /// Looks up a planar card reference by exact `card_id`.
    #[must_use]
    pub fn find_card(&self, card_id: &str) -> Option<&PlanarCardRef> {
        self.cards.iter().find(|card| card.card_id == card_id)
    }

    /// Returns all stage-play acts across the campaign in deterministic volume/act order.
    #[must_use]
    pub fn all_acts(&self) -> Vec<&StagePlayActSpec> {
        self.volumes
            .iter()
            .flat_map(|vol| vol.acts.iter())
            .collect()
    }

    /// Returns card IDs whose `spoiler_book_gate <= max_unlocked_book`.
    #[must_use]
    pub fn visible_cards_for_book(&self, max_unlocked_book: u32) -> Vec<&PlanarCardRef> {
        self.cards
            .iter()
            .filter(|card| card.spoiler_book_gate <= max_unlocked_book)
            .collect()
    }
}

struct VolumeBlueprint<'a> {
    volume_id: &'a str,
    title: &'a str,
    version_range: &'a str,
    kind: VolumeKind,
    book_ordinal: u32,
    spoiler_tier: u8,
    world_album: WorldAlbum,
    prerequisites: &'a [&'a str],
    boss_name: &'a str,
    boss_card_id: &'a str,
    linked_encounter_id: Option<&'a str>,
    set_codes: &'a [&'a str],
    act_titles: &'a [&'a str],
    cast: &'a [&'a str],
    xp_reward: u32,
    synopsis: &'a str,
}

const MAIN_BOOK_SPECS: &[VolumeBlueprint<'static>] = &[
    VolumeBlueprint {
        volume_id: "book-01",
        title: "Book 1: The Silver Rail & Eternal Freeze",
        version_range: "v1.0",
        kind: VolumeKind::MainBook,
        book_ordinal: 1,
        spoiler_tier: 1,
        world_album: WorldAlbum::Jvi,
        prerequisites: &[],
        boss_name: "Cocolia, Supreme Guardian",
        boss_card_id: "jvi-009",
        linked_encounter_id: Some("jarilo-act-01-cocolia"),
        set_codes: &["HSS", "JVI", "BLB"],
        act_titles: &[
            "Act I: Echoes in the Supply Zone",
            "Act II: Descent to Belobog",
            "Act III: Rust and Boulder Town",
            "Act IV: The Pillars of Creation",
            "Act V: Wildfire Above the Frost",
        ],
        cast: &[
            "narrator",
            "stelle",
            "dan_heng",
            "march_7th",
            "bronya",
            "seele",
        ],
        xp_reward: 600,
        synopsis: "Stelle awakens aboard Herta Space Station, survives the Doomsday Beast, and charts the Astral Express course into Jarilo-VI's frozen siege.",
    },
    VolumeBlueprint {
        volume_id: "book-02",
        title: "Book 2: Ambrosial Skies of the Luofu",
        version_range: "v1.1-v1.6",
        kind: VolumeKind::MainBook,
        book_ordinal: 2,
        spoiler_tier: 2,
        world_album: WorldAlbum::Xlu,
        prerequisites: &["book-01"],
        boss_name: "Phantylia, the Undying",
        boss_card_id: "xlu-019",
        linked_encounter_id: Some("xlu-act-02-phantylia"),
        set_codes: &["XLU", "XZA"],
        act_titles: &[
            "Act I: Divination on Silk Currents",
            "Act II: Roots of the Ambrosial Arbor",
            "Act III: Tides of Scalegorge",
            "Act IV: High Elder's Seal",
            "Act V: Demise of Borrowed Immortality",
        ],
        cast: &["narrator", "stelle", "dan_heng", "march_7th"],
        xp_reward: 750,
        synopsis: "The Express arrives at the Xianzhou Luofu as a Stellaron awakens beneath the Ambrosial Arbor and ancient Vidyadhara oaths break open.",
    },
    VolumeBlueprint {
        volume_id: "book-03",
        title: "Book 3: Symphony of the Dreamscape",
        version_range: "v2.0-v2.7",
        kind: VolumeKind::MainBook,
        book_ordinal: 3,
        spoiler_tier: 3,
        world_album: WorldAlbum::Pnc,
        prerequisites: &["book-02"],
        boss_name: "Endless Procession of Sundays",
        boss_card_id: "pen-246",
        linked_encounter_id: Some("pnc-act-03-sunday-choir"),
        set_codes: &["PEN", "PE2"],
        act_titles: &[
            "Act I: Check-In at the Reverie",
            "Act II: Memory Zones and Paper Masks",
            "Act III: The Clockmaker's Watch",
            "Act IV: Grand Theater of Order",
            "Act V: Dawn Chorus Beyond Slumber",
        ],
        cast: &[
            "narrator",
            "stelle",
            "dan_heng",
            "march_7th",
            "firefly",
            "sunday",
        ],
        xp_reward: 900,
        synopsis: "Invitations from the Family draw the Express into Penacony's gilded dreamscape where factions race for the Watchmaker's legacy.",
    },
    VolumeBlueprint {
        volume_id: "book-04a",
        title: "Book 4A: Flame-Chase of Amphoreus",
        version_range: "v3.0-v3.4",
        kind: VolumeKind::MainBook,
        book_ordinal: 4,
        spoiler_tier: 4,
        world_album: WorldAlbum::Amp,
        prerequisites: &["book-03"],
        boss_name: "Nikador, Strife Titan",
        boss_card_id: "amp-014",
        linked_encounter_id: Some("amp-act-04-titan-cycle-guardian"),
        set_codes: &["AMP", "AMC"],
        act_titles: &[
            "Act I: The Uncharted World Beneath the Veil",
            "Act II: Banners of Okhema",
            "Act III: Castrum Kremnos at Dusk",
            "Act IV: Ten Thousand Broken Blades",
            "Act V: First Ember of the Coreflame",
        ],
        cast: &["narrator", "stelle", "dan_heng", "march_7th"],
        xp_reward: 1_000,
        synopsis: "The Express pierces an uncharted veil to reach Amphoreus, joining the Chrysos Heirs in their opening cycle against the Strife Titan.",
    },
    VolumeBlueprint {
        volume_id: "book-04b",
        title: "Book 4B: Reckoning of the Eternal Recurrence",
        version_range: "v3.5-v3.8",
        kind: VolumeKind::MainBook,
        book_ordinal: 4,
        spoiler_tier: 4,
        world_album: WorldAlbum::Amp,
        prerequisites: &["book-04a"],
        boss_name: "Titans' Horizon Sovereign",
        boss_card_id: "amc-015",
        linked_encounter_id: None,
        set_codes: &["AMP", "AMC"],
        act_titles: &[
            "Act I: Ledger of Three Hundred Cycles",
            "Act II: Fractures in the Era Nova",
            "Act III: Silent Libraries of Memos",
            "Act IV: The Last Coreflame Oath",
            "Act V: Unsealing Tomorrow's Sky",
        ],
        cast: &["narrator", "stelle", "dan_heng", "herta"],
        xp_reward: 1_150,
        synopsis: "The final half of the Amphoreus cycle weighs memory against sacrifice as the Flame-Chase confronts the architecture of recurrence.",
    },
    VolumeBlueprint {
        volume_id: "book-05a",
        title: "Book 5A: Lanterns Across the Astral Crossroads",
        version_range: "v4.0-v4.4",
        kind: VolumeKind::MainBook,
        book_ordinal: 5,
        spoiler_tier: 5,
        world_album: WorldAlbum::Pnc,
        prerequisites: &["book-04b"],
        boss_name: "Gilded Ledger Arbiter",
        boss_card_id: "aec-008",
        linked_encounter_id: None,
        set_codes: &["AEC"],
        act_titles: &[
            "Act I: New Tickets on the Observation Car",
            "Act II: Negotiations at the Crossroads",
            "Act III: Aeonic Echoes on the Horizon",
            "Act IV: Shattered Contracts",
            "Act V: Convergence of the Compass",
        ],
        cast: &["narrator", "stelle", "dan_heng", "march_7th", "herta"],
        xp_reward: 1_300,
        synopsis: "Fresh coordinates open across the Astral Express network as Genius Society observers and cosmic factions vie for an emergent frontier.",
    },
    VolumeBlueprint {
        volume_id: "book-05b",
        title: "Book 5B: Finale of the Distant Starlight",
        version_range: "v4.5-v4.8",
        kind: VolumeKind::MainBook,
        book_ordinal: 5,
        spoiler_tier: 5,
        world_album: WorldAlbum::Hss,
        prerequisites: &["book-05a"],
        boss_name: "Crown of the Final Horizon",
        boss_card_id: "aec-015",
        linked_encounter_id: None,
        set_codes: &["AEC"],
        act_titles: &[
            "Act I: Quiet Before the Departure Bell",
            "Act II: Archives of Every World",
            "Act III: Gathering of the Nameless",
            "Act IV: Turning of the Astral Wheel",
            "Act V: The Endless Journey Ahead",
        ],
        cast: &[
            "narrator",
            "stelle",
            "dan_heng",
            "march_7th",
            "herta",
            "bronya",
            "firefly",
        ],
        xp_reward: 1_500,
        synopsis: "The culminating movement of the v4.x arc brings every allied world aboard a single stage play to chart the next starlit horizon.",
    },
];

const NOVELLA_SPECS: &[VolumeBlueprint<'static>] = &[
    VolumeBlueprint {
        volume_id: "n1-1-belobog-chronicles",
        title: "Novella N1.1: Belobog Chronicles",
        version_range: "v1.0",
        kind: VolumeKind::Novella,
        book_ordinal: 1,
        spoiler_tier: 1,
        world_album: WorldAlbum::Jvi,
        prerequisites: &["book-01"],
        boss_name: "Underworld Arena Warden",
        boss_card_id: "blb-015",
        linked_encounter_id: None,
        set_codes: &["JVI", "BLB"],
        act_titles: &["One-Act: Letters Thawed in Boulder Town"],
        cast: &["narrator", "bronya", "seele"],
        xp_reward: 250,
        synopsis: "Reconciliation dispatches travel between Overworld archivists and Underworld couriers after the Eternal Freeze breaks.",
    },
    VolumeBlueprint {
        volume_id: "n2-1-high-cloud-quintet",
        title: "Novella N2.1: High-Cloud Quintet",
        version_range: "v1.2-v1.4",
        kind: VolumeKind::Novella,
        book_ordinal: 2,
        spoiler_tier: 2,
        world_album: WorldAlbum::Xlu,
        prerequisites: &["book-02"],
        boss_name: "Memory of the Cloudblade",
        boss_card_id: "xlu-004",
        linked_encounter_id: None,
        set_codes: &["XLU", "XZA"],
        act_titles: &["One-Act: Five Cups Under Autumn Stars"],
        cast: &["narrator", "dan_heng"],
        xp_reward: 275,
        synopsis: "Fragments of a century-old oath recount how five legends of the Xianzhou stood together before parting ways.",
    },
    VolumeBlueprint {
        volume_id: "n2-2-hunters-and-beauty",
        title: "Novella N2.2: Hunters and Beauty",
        version_range: "v1.3",
        kind: VolumeKind::Novella,
        book_ordinal: 2,
        spoiler_tier: 2,
        world_album: WorldAlbum::Xlu,
        prerequisites: &["book-02"],
        boss_name: "Wandering Duelist of Roses",
        boss_card_id: "xlu-006",
        linked_encounter_id: None,
        set_codes: &["XLU"],
        act_titles: &["One-Act: A Rose Held Against Starfire"],
        cast: &["narrator", "stelle", "march_7th"],
        xp_reward: 250,
        synopsis: "A fleeting interstellar rendezvous pairs Stellaron intrigue with the unshakable chivalry of the Knights of Beauty.",
    },
    VolumeBlueprint {
        volume_id: "n2-3-winter-dream",
        title: "Novella N2.3: Winter Dream",
        version_range: "v1.4",
        kind: VolumeKind::Novella,
        book_ordinal: 2,
        spoiler_tier: 2,
        world_album: WorldAlbum::Jvi,
        prerequisites: &["book-02"],
        boss_name: "Debt Collector's Automaton",
        boss_card_id: "blb-010",
        linked_encounter_id: None,
        set_codes: &["JVI", "BLB"],
        act_titles: &["One-Act: Promissory Notes in the Snow"],
        cast: &["narrator", "stelle", "bronya", "seele"],
        xp_reward: 250,
        synopsis: "Belobog's fledgling restoration negotiates old debts and new industry beneath quiet snowfall.",
    },
    VolumeBlueprint {
        volume_id: "n2-4-foxian-haunted",
        title: "Novella N2.4: Foxian Tale of the Haunted",
        version_range: "v1.5",
        kind: VolumeKind::Novella,
        book_ordinal: 2,
        spoiler_tier: 2,
        world_album: WorldAlbum::Xlu,
        prerequisites: &["book-02"],
        boss_name: "Lanternbound Heliobus",
        boss_card_id: "xza-010",
        linked_encounter_id: None,
        set_codes: &["XLU", "XZA"],
        act_titles: &["One-Act: Night Watch in Fyxestroll Garden"],
        cast: &["narrator", "stelle", "march_7th"],
        xp_reward: 260,
        synopsis: "Ghost-hunting livestreamers seal mischievous heliobi escaping across the lantern-lit courtyards of the Luofu.",
    },
    VolumeBlueprint {
        volume_id: "n2-5-mundane-and-divine",
        title: "Novella N2.5: Crown of the Mundane and Divine",
        version_range: "v1.6",
        kind: VolumeKind::Novella,
        book_ordinal: 2,
        spoiler_tier: 2,
        world_album: WorldAlbum::Hss,
        prerequisites: &["book-02"],
        boss_name: "Doomsday Beast, Star-Eater",
        boss_card_id: "hss-007",
        linked_encounter_id: Some("hss-act-00-doomsday-beast"),
        set_codes: &["HSS"],
        act_titles: &["One-Act: Chalk Marks on the Seclusion Deck"],
        cast: &["narrator", "stelle", "herta"],
        xp_reward: 300,
        synopsis: "A locked-wing incident aboard Herta Space Station tests mortal intellect against echoes of cosmic disaster.",
    },
    VolumeBlueprint {
        volume_id: "n2-6-swarm-disaster",
        title: "Novella N2.6: Swarm Disaster",
        version_range: "v1.3",
        kind: VolumeKind::Novella,
        book_ordinal: 2,
        spoiler_tier: 2,
        world_album: WorldAlbum::Hss,
        prerequisites: &["book-02"],
        boss_name: "Simulated Brood Sovereign",
        boss_card_id: "hss-012",
        linked_encounter_id: None,
        set_codes: &["HSS"],
        act_titles: &["One-Act: Dice Rolls Through Chitin Stars"],
        cast: &["narrator", "herta", "stelle"],
        xp_reward: 280,
        synopsis: "The Simulated Universe reconstructs the lost Amber Eras of Propagation through impossible branching paths.",
    },
    VolumeBlueprint {
        volume_id: "n2-7-gold-and-gears",
        title: "Novella N2.7: Gold and Gears",
        version_range: "v1.6",
        kind: VolumeKind::Novella,
        book_ordinal: 2,
        spoiler_tier: 2,
        world_album: WorldAlbum::Hss,
        prerequisites: &["book-02"],
        boss_name: "Machine Empire Echo",
        boss_card_id: "hss-018",
        linked_encounter_id: None,
        set_codes: &["HSS"],
        act_titles: &["One-Act: Ledger of Brass Orbits"],
        cast: &["narrator", "herta", "dan_heng"],
        xp_reward: 280,
        synopsis: "Custom cognition dials replay the Emperor's War inside Herta's gilded mechanical archive.",
    },
    VolumeBlueprint {
        volume_id: "n3-1-finest-duel",
        title: "Novella N3.1: Finest Duel Under the Pristine Blue",
        version_range: "v2.4-v2.5",
        kind: VolumeKind::Novella,
        book_ordinal: 3,
        spoiler_tier: 3,
        world_album: WorldAlbum::Xlu,
        prerequisites: &["book-03"],
        boss_name: "Wardance Ring Champion",
        boss_card_id: "xlu-007",
        linked_encounter_id: None,
        set_codes: &["XLU", "XZA"],
        act_titles: &["One-Act: Drums of the Skysplitter"],
        cast: &["narrator", "stelle", "march_7th", "dan_heng"],
        xp_reward: 320,
        synopsis: "Generals and apprentices gather for the Luminary Wardance as covert threats shadow the tournament rings.",
    },
    VolumeBlueprint {
        volume_id: "n3-2-banana-outrage",
        title: "Novella N3.2: Banana Outrage",
        version_range: "v2.6",
        kind: VolumeKind::Novella,
        book_ordinal: 3,
        spoiler_tier: 3,
        world_album: WorldAlbum::Pnc,
        prerequisites: &["book-03"],
        boss_name: "Dean of the Slumbernana",
        boss_card_id: "pe2-012",
        linked_encounter_id: None,
        set_codes: &["PEN", "PE2"],
        act_titles: &["One-Act: Lecture Hall of Impossible Fruit"],
        cast: &["narrator", "stelle", "march_7th"],
        xp_reward: 260,
        synopsis: "Paperfold University descends into slapstick meme contagion until rhythm and skepticism break the refrain.",
    },
    VolumeBlueprint {
        volume_id: "n3-3-unknowable-domain",
        title: "Novella N3.3: Unknowable Domain",
        version_range: "v2.6",
        kind: VolumeKind::Novella,
        book_ordinal: 3,
        spoiler_tier: 3,
        world_album: WorldAlbum::Hss,
        prerequisites: &["book-03"],
        boss_name: "Scepter Core Construct",
        boss_card_id: "hss-020",
        linked_encounter_id: None,
        set_codes: &["HSS", "AEC"],
        act_titles: &["One-Act: Axioms Beyond the Scepter"],
        cast: &["narrator", "herta", "stelle"],
        xp_reward: 300,
        synopsis: "Layered computational scepters open a forbidden research wing where curiosity borders on hubris.",
    },
    VolumeBlueprint {
        volume_id: "n4-1-prelude-to-dreams",
        title: "Novella N4.1: Prelude to Dreams",
        version_range: "v3.1",
        kind: VolumeKind::Novella,
        book_ordinal: 4,
        spoiler_tier: 4,
        world_album: WorldAlbum::Pnc,
        prerequisites: &["book-04a"],
        boss_name: "Encore Conductor",
        boss_card_id: "pen-120",
        linked_encounter_id: None,
        set_codes: &["PEN", "PE2"],
        act_titles: &["One-Act: Overture Before the Curtain"],
        cast: &["narrator", "stelle", "firefly", "sunday"],
        xp_reward: 325,
        synopsis: "Quiet after-hours conversations in the Golden Hour bridge old promises with the unfolding mysteries of Amphoreus.",
    },
    VolumeBlueprint {
        volume_id: "n5-1-zero-dollar-strategy",
        title: "Novella N5.1: Zero-Dollar Strategy",
        version_range: "v4.2",
        kind: VolumeKind::Novella,
        book_ordinal: 5,
        spoiler_tier: 5,
        world_album: WorldAlbum::Pnc,
        prerequisites: &["book-05a"],
        boss_name: "Venture Audit Sentinel",
        boss_card_id: "aec-009",
        linked_encounter_id: None,
        set_codes: &["AEC"],
        act_titles: &["One-Act: Balancing Books Without a Credit"],
        cast: &["narrator", "stelle", "dan_heng"],
        xp_reward: 350,
        synopsis: "A razor-thin negotiation turns zero liquid collateral into leverage across a crowded starport exchange.",
    },
    VolumeBlueprint {
        volume_id: "nc1-holy-grail",
        title: "Novella NC1: Interlude of the First Vessel",
        version_range: "v1.0-special",
        kind: VolumeKind::Novella,
        book_ordinal: 1,
        spoiler_tier: 1,
        world_album: WorldAlbum::Pnc,
        prerequisites: &["book-01"],
        boss_name: "Phantom Arbiter of Wishes",
        boss_card_id: "pen-040",
        linked_encounter_id: None,
        set_codes: &["PEN", "AEC"],
        act_titles: &["One-Act: Wishes Cast in Glass Light"],
        cast: &["narrator", "stelle", "march_7th"],
        xp_reward: 240,
        synopsis: "A self-contained festival tournament tests what the Trailblazer would actually ask of a star-forged vessel.",
    },
    VolumeBlueprint {
        volume_id: "nc2-imagenae-grail",
        title: "Novella NC2: Imagenae Cup",
        version_range: "v1.0-special",
        kind: VolumeKind::Novella,
        book_ordinal: 1,
        spoiler_tier: 1,
        world_album: WorldAlbum::Xlu,
        prerequisites: &["book-01"],
        boss_name: "Gilded Clockwork Envoy",
        boss_card_id: "xlu-012",
        linked_encounter_id: None,
        set_codes: &["XLU", "AEC"],
        act_titles: &["One-Act: Mirrors of the Painted Vessel"],
        cast: &["narrator", "stelle", "dan_heng"],
        xp_reward: 240,
        synopsis: "Illusionary constructs stage a parallel duel cycle where wit outlasts raw output.",
    },
    VolumeBlueprint {
        volume_id: "nc3-planarcadia-reverie",
        title: "Novella NC3: Planarcadia Reverie",
        version_range: "v1.0-special",
        kind: VolumeKind::Novella,
        book_ordinal: 1,
        spoiler_tier: 1,
        world_album: WorldAlbum::Amp,
        prerequisites: &["book-01"],
        boss_name: "Dreamstage Puppeteer",
        boss_card_id: "aec-004",
        linked_encounter_id: None,
        set_codes: &["AEC", "PEN"],
        act_titles: &["One-Act: Curtain Call in Paperlight"],
        cast: &["narrator", "stelle", "firefly", "march_7th"],
        xp_reward: 250,
        synopsis: "An off-season carnival stage blends dreamscape motifs with hints of distant realms beyond the Express maps.",
    },
];

fn set_code_prefix(card_id: &str) -> String {
    card_id
        .split('-')
        .next()
        .unwrap_or(card_id)
        .to_ascii_uppercase()
}

fn infer_base_spoiler_gate(set_code: &str) -> u32 {
    match set_code {
        "HSS" | "JVI" => 1,
        "XLU" => 2,
        "PEN" | "PE2" => 3,
        "AMP" => 4,
        _ => 5,
    }
}

fn collect_all_planar_cards() -> Result<(Vec<PlanarCardRef>, usize, usize), CampaignCompleteError> {
    let base_records = all_hsr_card_records();
    let expansion_records = build_hsr_planar_expansion();

    let mut seen = BTreeSet::new();
    let mut cards = Vec::with_capacity(base_records.len().saturating_add(expansion_records.len()));

    for record in &base_records {
        let card_id = record.spec.id.0.clone();
        if !seen.insert(card_id.clone()) {
            return Err(CampaignCompleteError::DuplicateCardId { card_id });
        }
        let set_code = set_code_prefix(&card_id);
        let is_boss_card = record.spec.boss_saga.is_some()
            || matches!(record.spec.role, ef_hsr_sets::CardRole::Boss);
        let spoiler_book_gate = infer_base_spoiler_gate(&set_code);
        cards.push(PlanarCardRef {
            card_id,
            name: record.spec.name.clone(),
            set_code,
            source: PlanarCardSource::BaseCatalog,
            rarity: record.spec.rarity,
            spoiler_book_gate,
            is_boss_card,
        });
    }

    for record in &expansion_records {
        let card_id = record.card_id.clone();
        if !seen.insert(card_id.clone()) {
            return Err(CampaignCompleteError::DuplicateCardId { card_id });
        }
        cards.push(PlanarCardRef {
            card_id,
            name: record.name.clone(),
            set_code: record.set_code.as_code().to_owned(),
            source: PlanarCardSource::PlanarExpansion,
            rarity: record.rarity,
            spoiler_book_gate: u32::from(record.spoiler_book_gate),
            is_boss_card: record.type_line.contains("Elder") || record.type_line.contains("Boss"),
        });
    }

    cards.sort_by(|a, b| a.card_id.cmp(&b.card_id));
    Ok((cards, base_records.len(), expansion_records.len()))
}

fn build_volume(
    bp: &VolumeBlueprint<'_>,
    sequence_index: u8,
    cards_by_set: &BTreeMap<String, Vec<String>>,
    card_ids: &BTreeSet<String>,
    encounter_ids: &BTreeSet<String>,
) -> Result<CampaignVolumeSpec, CampaignCompleteError> {
    let expected_acts = match bp.kind {
        VolumeKind::MainBook => ACTS_PER_MAIN_BOOK,
        VolumeKind::Novella => ACTS_PER_NOVELLA,
    };
    if bp.act_titles.len() != expected_acts {
        return Err(CampaignCompleteError::CatalogInvariantViolation {
            reason: format!(
                "volume `{}` expected {expected_acts} acts, found {}",
                bp.volume_id,
                bp.act_titles.len()
            ),
        });
    }

    let derived_ordinal = volume_book_ordinal(bp.volume_id);
    if derived_ordinal != bp.book_ordinal {
        return Err(CampaignCompleteError::CatalogInvariantViolation {
            reason: format!(
                "volume `{}` book_ordinal {} disagrees with theater ordinal {derived_ordinal}",
                bp.volume_id, bp.book_ordinal
            ),
        });
    }

    if !card_ids.contains(bp.boss_card_id) {
        return Err(CampaignCompleteError::MissingLinkedCard {
            volume_id: bp.volume_id.to_owned(),
            card_id: bp.boss_card_id.to_owned(),
        });
    }

    if let Some(enc_id) = bp.linked_encounter_id
        && !encounter_ids.contains(enc_id)
    {
        return Err(CampaignCompleteError::CatalogInvariantViolation {
            reason: format!(
                "volume `{}` links unknown story encounter `{enc_id}`",
                bp.volume_id
            ),
        });
    }

    let mut linked_cards_set = BTreeSet::new();
    for &set_code in bp.set_codes {
        if let Some(list) = cards_by_set.get(set_code) {
            for cid in list {
                linked_cards_set.insert(cid.clone());
            }
        }
    }
    linked_cards_set.insert(bp.boss_card_id.to_owned());
    let linked_card_ids: Vec<String> = linked_cards_set.into_iter().collect();

    let mut acts = Vec::with_capacity(bp.act_titles.len());
    for (idx, &act_title) in bp.act_titles.iter().enumerate() {
        let act_number = u32::try_from(idx + 1).unwrap_or(u32::MAX);
        let is_boss_act = idx + 1 == bp.act_titles.len();
        let chapter_index = u16::try_from(idx).unwrap_or(u16::MAX);
        let act_cards: Vec<String> = linked_card_ids
            .iter()
            .enumerate()
            .filter(|(c_idx, _)| c_idx % bp.act_titles.len() == idx)
            .map(|(_, cid)| cid.clone())
            .collect();

        acts.push(StagePlayActSpec {
            act_id: format_act_id(bp.volume_id, act_number),
            volume_id: bp.volume_id.to_owned(),
            act_number,
            title: act_title.to_owned(),
            chapter_index,
            world_album: bp.world_album,
            is_boss_act,
            boss_name: is_boss_act.then(|| bp.boss_name.to_owned()),
            linked_encounter_id: if is_boss_act {
                bp.linked_encounter_id.map(str::to_owned)
            } else {
                None
            },
            speaker_cast: bp.cast.iter().map(|s| (*s).to_owned()).collect(),
            linked_card_ids: act_cards,
        });
    }

    Ok(CampaignVolumeSpec {
        volume_id: bp.volume_id.to_owned(),
        title: bp.title.to_owned(),
        version_range: bp.version_range.to_owned(),
        kind: bp.kind,
        sequence_index,
        book_ordinal: bp.book_ordinal,
        spoiler_tier: bp.spoiler_tier,
        world_album: bp.world_album,
        prerequisite_volumes: bp.prerequisites.iter().map(|p| (*p).to_owned()).collect(),
        boss_name: bp.boss_name.to_owned(),
        boss_card_id: bp.boss_card_id.to_owned(),
        linked_encounter_id: bp.linked_encounter_id.map(str::to_owned),
        associated_set_codes: bp.set_codes.iter().map(|s| (*s).to_owned()).collect(),
        linked_card_ids,
        acts,
        xp_reward: bp.xp_reward,
        synopsis: bp.synopsis.to_owned(),
    })
}

/// Builds and validates the complete Book 1-5B (`v1.0`-`v4.8`) campaign catalog
/// uniting 7 main books (35 acts), 16 novellas (16 acts), all 416 unique HSR planar cards,
/// and all 5 canonical `ef-story-campaign-ux` encounters.
///
/// # Errors
/// Returns [`CampaignCompleteError`] if any catalog count, ID uniqueness, encounter link,
/// or Spoiler Firewall invariant fails.
pub fn build_campaign_catalog() -> Result<CampaignCatalog, CampaignCompleteError> {
    let (cards, base_card_count, expansion_card_count) = collect_all_planar_cards()?;
    let total_card_count = cards.len();
    if base_card_count != BASE_HSR_CARD_COUNT
        || expansion_card_count != EXPANSION_CARD_COUNT
        || total_card_count != TOTAL_PLANAR_CARDS
    {
        return Err(CampaignCompleteError::CatalogInvariantViolation {
            reason: format!(
                "expected 356+60=416 planar cards, got {base_card_count}+{expansion_card_count}={total_card_count}"
            ),
        });
    }

    let mut cards_by_set: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut all_card_ids = BTreeSet::new();
    for card in &cards {
        cards_by_set
            .entry(card.set_code.clone())
            .or_default()
            .push(card.card_id.clone());
        all_card_ids.insert(card.card_id.clone());
    }

    let canonical_encounters = canonical_story_encounters();
    let encounter_ids: BTreeSet<String> = canonical_encounters
        .iter()
        .map(|enc| enc.encounter_id.clone())
        .collect();

    let mut volumes = Vec::with_capacity(MAIN_BOOK_COUNT + NOVELLA_COUNT);
    let mut seen_volumes = BTreeSet::new();
    let mut seen_acts = BTreeSet::new();
    let mut linked_encounters = BTreeSet::new();
    let mut covered_cards = BTreeSet::new();

    for (idx, bp) in MAIN_BOOK_SPECS
        .iter()
        .chain(NOVELLA_SPECS.iter())
        .enumerate()
    {
        let seq = u8::try_from(idx).unwrap_or(u8::MAX);
        let volume = build_volume(bp, seq, &cards_by_set, &all_card_ids, &encounter_ids)?;

        if !seen_volumes.insert(volume.volume_id.clone()) {
            return Err(CampaignCompleteError::CatalogInvariantViolation {
                reason: format!("duplicate volume_id `{}`", volume.volume_id),
            });
        }
        for act in &volume.acts {
            if !seen_acts.insert(act.act_id.clone()) {
                return Err(CampaignCompleteError::CatalogInvariantViolation {
                    reason: format!("duplicate act_id `{}`", act.act_id),
                });
            }
            if let Some(enc_id) = &act.linked_encounter_id {
                linked_encounters.insert(enc_id.clone());
            }
        }
        for cid in &volume.linked_card_ids {
            covered_cards.insert(cid.clone());
        }

        volumes.push(volume);
    }

    // Validate prerequisite references exist.
    for vol in &volumes {
        for prereq in &vol.prerequisite_volumes {
            if !seen_volumes.contains(prereq) {
                return Err(CampaignCompleteError::CatalogInvariantViolation {
                    reason: format!(
                        "volume `{}` cites missing prerequisite `{prereq}`",
                        vol.volume_id
                    ),
                });
            }
        }
    }

    // Ensure every single one of the 416 cards is linked to at least one volume.
    if covered_cards.len() != total_card_count {
        return Err(CampaignCompleteError::CatalogInvariantViolation {
            reason: format!(
                "only {}/{total_card_count} planar cards are linked across campaign volumes",
                covered_cards.len()
            ),
        });
    }

    // Ensure every canonical story encounter is mapped across the campaign.
    for enc_id in &encounter_ids {
        if !linked_encounters.contains(enc_id) {
            return Err(CampaignCompleteError::CatalogInvariantViolation {
                reason: format!("canonical story encounter `{enc_id}` is unmapped"),
            });
        }
    }

    let main_book_count = volumes
        .iter()
        .filter(|vol| vol.kind == VolumeKind::MainBook)
        .count();
    let novella_count = volumes
        .iter()
        .filter(|vol| vol.kind == VolumeKind::Novella)
        .count();
    let total_act_count: usize = volumes
        .iter()
        .map(|vol| vol.acts.len())
        .fold(0_usize, usize::saturating_add);

    if main_book_count != MAIN_BOOK_COUNT
        || novella_count != NOVELLA_COUNT
        || total_act_count != TOTAL_STAGE_PLAY_ACTS
    {
        return Err(CampaignCompleteError::CatalogInvariantViolation {
            reason: format!(
                "expected 7 books / 16 novellas / 51 acts, got {main_book_count}/{novella_count}/{total_act_count}"
            ),
        });
    }

    Ok(CampaignCatalog {
        volumes,
        cards,
        base_card_count,
        expansion_card_count,
        total_card_count,
        main_book_count,
        novella_count,
        total_act_count,
        canonical_encounter_ids: encounter_ids.into_iter().collect(),
    })
}
