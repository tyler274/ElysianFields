//! Six-world campaign progression DAG, 23 volumes, 51 Stage3D act slots,
//! Trailblazer aspect unlocks, and early-arc Spoiler Firewall validation.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use ef_hsr_sets::HsrSetCode;
use ef_stage3d_core::{
    BeatEntry, BeatKind, CameraShot, DistributionProfile, Mood, Pace, SceneEntry, Stage3dAct,
    StageZone, VocalFx, check_spoiler_firewall,
};
use serde::{Deserialize, Serialize};

use crate::CampaignMetaError;

/// Exact volume count in the canonical campaign catalog.
pub const CANONICAL_VOLUME_COUNT: usize = 23;

/// Exact Stage3D act-slot count across the canonical campaign catalog.
pub const CANONICAL_ACT_SLOT_COUNT: usize = 51;

/// Ordered planetary arcs spanning the full cross-genre campaign.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorldArc {
    /// Prologue arc aboard Herta Space Station.
    HertaSpaceStation,
    /// Book 1 arc across Belobog and Jarilo-VI.
    JariloVI,
    /// Book 2 arc aboard the Xianzhou Luofu.
    XianzhouLuofu,
    /// Book 3 Dreamscape arc on Penacony.
    Penacony,
    /// Books 4A-4B memory-loop arc on Amphoreus.
    Amphoreus,
    /// Books 5A-5B meta-finale arc on Planarcadia.
    Planarcadia,
}

impl WorldArc {
    /// All six planetary arcs in canonical progression order.
    pub const ALL: [Self; 6] = [
        Self::HertaSpaceStation,
        Self::JariloVI,
        Self::XianzhouLuofu,
        Self::Penacony,
        Self::Amphoreus,
        Self::Planarcadia,
    ];

    /// Maps this world arc to its matching `ef-hsr-sets` planetary set code.
    #[must_use]
    pub const fn set_code(self) -> HsrSetCode {
        match self {
            Self::HertaSpaceStation => HsrSetCode::Hss,
            Self::JariloVI => HsrSetCode::Jrl,
            Self::XianzhouLuofu => HsrSetCode::Xlu,
            Self::Penacony => HsrSetCode::Pnc,
            Self::Amphoreus => HsrSetCode::Amp,
            Self::Planarcadia => HsrSetCode::Pln,
        }
    }

    /// Display name for reader-facing hub descriptions.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::HertaSpaceStation => "Herta Space Station",
            Self::JariloVI => "Jarilo-VI",
            Self::XianzhouLuofu => "Xianzhou Luofu",
            Self::Penacony => "Penacony",
            Self::Amphoreus => "Amphoreus",
            Self::Planarcadia => "Planarcadia",
        }
    }

    /// Next planetary arc along the main campaign spine, if any.
    #[must_use]
    pub const fn next_world(self) -> Option<Self> {
        match self {
            Self::HertaSpaceStation => Some(Self::JariloVI),
            Self::JariloVI => Some(Self::XianzhouLuofu),
            Self::XianzhouLuofu => Some(Self::Penacony),
            Self::Penacony => Some(Self::Amphoreus),
            Self::Amphoreus => Some(Self::Planarcadia),
            Self::Planarcadia => None,
        }
    }

    /// Representative built-in `ef-story-duel` encounter ID when present.
    #[must_use]
    pub const fn default_encounter_id(self) -> Option<&'static str> {
        match self {
            Self::HertaSpaceStation => Some("hss-act-00-doomsday-beast"),
            Self::JariloVI => Some("jarilo-act-01-cocolia"),
            Self::XianzhouLuofu | Self::Penacony | Self::Amphoreus | Self::Planarcadia => None,
        }
    }

    /// Compact stable byte tag used for deterministic checksum encoding.
    #[must_use]
    pub(crate) const fn checksum_tag(self) -> u8 {
        match self {
            Self::HertaSpaceStation => 0,
            Self::JariloVI => 1,
            Self::XianzhouLuofu => 2,
            Self::Penacony => 3,
            Self::Amphoreus => 4,
            Self::Planarcadia => 5,
        }
    }
}

impl fmt::Display for WorldArc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

/// Unlockable Trailblazer Commander Path aspects across the campaign.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrailblazerAspect {
    /// Starter Destruction aspect unlocked on Herta Space Station.
    Destruction,
    /// Preservation shield-and-counter aspect unlocked on Jarilo-VI.
    Preservation,
    /// Harmony synergy aspect unlocked on Penacony.
    Harmony,
    /// Remembrance memory-loop aspect unlocked on Amphoreus.
    Remembrance,
    /// Full five-color modal Commander aspect unlocked on Planarcadia.
    ModalFiveColor,
}

impl TrailblazerAspect {
    /// All five unlockable Trailblazer Commander aspects.
    pub const ALL: [Self; 5] = [
        Self::Destruction,
        Self::Preservation,
        Self::Harmony,
        Self::Remembrance,
        Self::ModalFiveColor,
    ];

    /// Display label for UI and station notes.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Destruction => "Destruction",
            Self::Preservation => "Preservation",
            Self::Harmony => "Harmony",
            Self::Remembrance => "Remembrance",
            Self::ModalFiveColor => "Modal Five-Color",
        }
    }

    /// Compact stable byte tag used for deterministic checksum encoding.
    #[must_use]
    pub(crate) const fn checksum_tag(self) -> u8 {
        match self {
            Self::Destruction => 0,
            Self::Preservation => 1,
            Self::Harmony => 2,
            Self::Remembrance => 3,
            Self::ModalFiveColor => 4,
        }
    }
}

impl fmt::Display for TrailblazerAspect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

/// Cross-genre gameplay beat associated with a campaign chapter node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GenreBeatKind {
    /// Single-player story duel encounter.
    StoryDuel,
    /// Full-cast acted Stage3D theater sequence.
    Stage3dAct,
    /// Divergent / Simulated Universe roguelike expedition.
    RoguelikeExpedition,
    /// Currency Wars / tactical side-circuit match.
    CurrencyWarsMatch,
    /// Hybrid multi-phase boss Saga duel with dynamic staging shifts.
    BossPhaseSaga,
    /// Meta-layer fourth-wall or memory-loop twist beat.
    MetaTwist,
}

/// Single volume-scoped node inside the 6-world campaign DAG.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampaignChapterNode {
    /// Stable chapter node identifier.
    pub chapter_id: String,
    /// Planetary world arc owning this chapter.
    pub world: WorldArc,
    /// Unique canonical volume index (`1..=23`).
    pub volume_number: u8,
    /// Book arc index (`0` for prologue, `1..=5` for main books).
    pub book_number: u8,
    /// Spoiler-safe display title.
    pub title: String,
    /// Primary cross-genre beat played at this node.
    pub genre_beat: GenreBeatKind,
    /// Stage3D act slot identifiers owned by this volume (5 per main book, 1 per novella).
    pub stage3d_act_slot_ids: Vec<String>,
    /// Optional Trailblazer Commander aspect unlocked upon completion.
    pub unlocks_aspect: Option<TrailblazerAspect>,
    /// Prerequisite worlds that must be fully completed before entering this node.
    pub prerequisite_worlds: Vec<WorldArc>,
    /// Concise spoiler-safe synopsis.
    pub summary: String,
}

/// Persistent progression state for a single campaign save slot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampaignState {
    /// Identifiers of all completed chapter nodes.
    pub completed_chapters: BTreeSet<String>,
    /// Worlds whose entire chapter set has been completed.
    pub completed_worlds: BTreeSet<WorldArc>,
    /// Trailblazer Commander aspects available to the player.
    pub unlocked_aspects: BTreeSet<TrailblazerAspect>,
    /// World arc currently active aboard the Parlor Car.
    pub current_world: WorldArc,
    /// Active Trailblazer Commander aspect equipped for duels.
    pub active_aspect: TrailblazerAspect,
    /// Total count of unlocked Stage3D act slots across completed chapters.
    pub total_stage3d_acts_unlocked: usize,
}

impl Default for CampaignState {
    fn default() -> Self {
        let mut unlocked_aspects = BTreeSet::new();
        unlocked_aspects.insert(TrailblazerAspect::Destruction);
        Self {
            completed_chapters: BTreeSet::new(),
            completed_worlds: BTreeSet::new(),
            unlocked_aspects,
            current_world: WorldArc::HertaSpaceStation,
            active_aspect: TrailblazerAspect::Destruction,
            total_stage3d_acts_unlocked: 0,
        }
    }
}

/// Summary returned after advancing a chapter node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdvanceOutcome {
    /// Chapter identifier processed.
    pub chapter_id: String,
    /// Whether the chapter had already been completed previously.
    pub already_completed: bool,
    /// Newly completed world arc if this chapter closed its parent world.
    pub world_completed: Option<WorldArc>,
    /// Newly unlocked Trailblazer aspect if this chapter granted one.
    pub unlocked_aspect: Option<TrailblazerAspect>,
    /// Number of Stage3D act slots added by this completion.
    pub stage3d_acts_added: usize,
    /// Updated cumulative Stage3D act-slot count.
    pub total_stage3d_acts_unlocked: usize,
}

/// Builds the canonical 23-volume, 51-act campaign DAG across all 6 worlds.
///
/// Distribution: 7 five-act main-book cycles (35 acts) + 16 one-act novellas (16 acts)
/// = 23 unique volumes and 51 unique Stage3D act slots.
#[must_use]
pub fn canonical_campaign_chapters() -> Vec<CampaignChapterNode> {
    vec![
        // Herta Space Station (Book 0: 2 volumes, 2 acts)
        novella(
            "hss-n0-1-awakening",
            WorldArc::HertaSpaceStation,
            1,
            0,
            "Prologue: The Awakening & Doomsday Beast",
            GenreBeatKind::StoryDuel,
            Some(TrailblazerAspect::Destruction),
            vec![],
            "Stelle awakens aboard the station and holds the breach beside the Astral Express crew.",
        ),
        novella(
            "nc1-curio-vault",
            WorldArc::HertaSpaceStation,
            2,
            0,
            "Novella: Curio Vault Telemetry",
            GenreBeatKind::RoguelikeExpedition,
            None,
            vec![],
            "Initial Simulated Universe calibration run unlocks path blessings and sealed curios.",
        ),
        // Jarilo-VI (Book 1: 4 volumes, 8 acts)
        main_book(
            "book-01-everwinter",
            WorldArc::JariloVI,
            3,
            1,
            "Book 1: Under the Eternal Freeze",
            GenreBeatKind::BossPhaseSaga,
            "book-01",
            Some(TrailblazerAspect::Preservation),
            vec![WorldArc::HertaSpaceStation],
            "Five-act Belobog cycle culminating on Everwinter Hill as the lance ignites.",
        ),
        novella(
            "n1-1-underworld-pact",
            WorldArc::JariloVI,
            4,
            1,
            "Novella: Underworld Pact",
            GenreBeatKind::Stage3dAct,
            None,
            vec![WorldArc::HertaSpaceStation],
            "Wildfire coordinates supply corridors through the frozen Boulder Town tunnels.",
        ),
        novella(
            "n1-2-belobog-ledger",
            WorldArc::JariloVI,
            5,
            1,
            "Novella: The Belobog Ledger",
            GenreBeatKind::StoryDuel,
            None,
            vec![WorldArc::HertaSpaceStation],
            "Restoring historic artifacts inside the museum sharpens preservation tactics.",
        ),
        novella(
            "nc2-aetherium-circuit",
            WorldArc::JariloVI,
            6,
            1,
            "Novella: Aetherium Circuit",
            GenreBeatKind::CurrencyWarsMatch,
            None,
            vec![WorldArc::HertaSpaceStation],
            "Championship bracket testing elemental spirit squads across Belobog's arenas.",
        ),
        // Xianzhou Luofu (Book 2: 4 volumes, 8 acts)
        main_book(
            "book-02-silken-star",
            WorldArc::XianzhouLuofu,
            7,
            2,
            "Book 2: Threads of the Silken Star",
            GenreBeatKind::BossPhaseSaga,
            "book-02",
            None,
            vec![WorldArc::JariloVI],
            "Five-act Luofu cycle confronting the Arbor crisis beneath the Delve's canopy.",
        ),
        novella(
            "n2-1-aurum-alley",
            WorldArc::XianzhouLuofu,
            8,
            2,
            "Novella: Aurum Alley Charter",
            GenreBeatKind::CurrencyWarsMatch,
            None,
            vec![WorldArc::JariloVI],
            "Merchant guild logistics duel balancing shipping routes and dockside alliances.",
        ),
        novella(
            "n2-2-heliobi-vigil",
            WorldArc::XianzhouLuofu,
            9,
            2,
            "Novella: Heliobi Vigil",
            GenreBeatKind::Stage3dAct,
            None,
            vec![WorldArc::JariloVI],
            "Lantern-lit ghost-hunting investigation through Fyxestroll Garden's wards.",
        ),
        novella(
            "n2-3-wardance-bracket",
            WorldArc::XianzhouLuofu,
            10,
            2,
            "Novella: Wardance Bracket",
            GenreBeatKind::StoryDuel,
            None,
            vec![WorldArc::JariloVI],
            "Ceremonial Luminary duel series pitting Cloud Knight champions against visitors.",
        ),
        // Penacony (Book 3: 4 volumes, 8 acts)
        main_book(
            "book-03-watchmaker",
            WorldArc::Penacony,
            11,
            3,
            "Book 3: Ballad of the Watchmaker",
            GenreBeatKind::BossPhaseSaga,
            "book-03",
            Some(TrailblazerAspect::Harmony),
            vec![WorldArc::XianzhouLuofu],
            "Five-act Dreamscape cycle breaking the grand performance over Golden Hour.",
        ),
        novella(
            "n3-1-clockie-reel",
            WorldArc::Penacony,
            12,
            3,
            "Novella: Clockie Studio Reel",
            GenreBeatKind::Stage3dAct,
            None,
            vec![WorldArc::XianzhouLuofu],
            "Behind-the-scenes projection suite where edited cuts shift dreamroom geometry.",
        ),
        novella(
            "n3-2-reverie-tables",
            WorldArc::Penacony,
            13,
            3,
            "Novella: Reverie High Tables",
            GenreBeatKind::CurrencyWarsMatch,
            None,
            vec![WorldArc::XianzhouLuofu],
            "High-stakes dreamscape draft pod across gilded booths in the Reverie lobby.",
        ),
        novella(
            "nc3-paperfold-folio",
            WorldArc::Penacony,
            14,
            3,
            "Novella: Paperfold Folio",
            GenreBeatKind::RoguelikeExpedition,
            None,
            vec![WorldArc::XianzhouLuofu],
            "Campus expedition archiving folded memory charms inside the academy courtyard.",
        ),
        // Amphoreus (Books 4A-4B: 4 volumes, 12 acts)
        main_book(
            "book-04a-flame-chase",
            WorldArc::Amphoreus,
            15,
            4,
            "Book 4A: Overture of the Flame-Chase",
            GenreBeatKind::BossPhaseSaga,
            "book-04a",
            None,
            vec![WorldArc::Penacony],
            "First five-act Amphoreus cycle tracking the Chrysos Heirs through crumbling polises.",
        ),
        novella(
            "n4-1-okhema-chronicles",
            WorldArc::Amphoreus,
            16,
            4,
            "Novella: Okhema Chronicles",
            GenreBeatKind::Stage3dAct,
            None,
            vec![WorldArc::Penacony],
            "Archival bathhouse staging where echoes preserve fallen heroes' final oaths.",
        ),
        main_book(
            "book-04b-memory-cycles",
            WorldArc::Amphoreus,
            17,
            4,
            "Book 4B: Ledger of Returning Cycles",
            GenreBeatKind::MetaTwist,
            "book-04b",
            Some(TrailblazerAspect::Remembrance),
            vec![WorldArc::Penacony],
            "Second five-act Amphoreus cycle where chalk marks survive across looped encounters.",
        ),
        novella(
            "n4-2-golden-blood-boons",
            WorldArc::Amphoreus,
            18,
            4,
            "Novella: Golden Blood Boons",
            GenreBeatKind::RoguelikeExpedition,
            None,
            vec![WorldArc::Penacony],
            "Day-and-night expedition balancing Titan blessings across shifting twilight planes.",
        ),
        // Planarcadia (Books 5A-5B: 5 volumes, 13 acts)
        main_book(
            "book-05a-open-curtain",
            WorldArc::Planarcadia,
            19,
            5,
            "Book 5A: Behind the Velvet Proscenium",
            GenreBeatKind::MetaTwist,
            "book-05a",
            None,
            vec![WorldArc::Amphoreus],
            "First five-act Planarcadia cycle stepping behind the Parlor Car stage curtain.",
        ),
        novella(
            "n5-1-masked-interlude",
            WorldArc::Planarcadia,
            20,
            5,
            "Novella: Masked Interlude",
            GenreBeatKind::Stage3dAct,
            None,
            vec![WorldArc::Amphoreus],
            "Unrehearsed intermission play rearranging seats and prop cards mid-soliloquy.",
        ),
        main_book(
            "book-05b-elation-finale",
            WorldArc::Planarcadia,
            21,
            5,
            "Book 5B: Grand Curtain of Elation",
            GenreBeatKind::BossPhaseSaga,
            "book-05b",
            Some(TrailblazerAspect::ModalFiveColor),
            vec![WorldArc::Amphoreus],
            "Final five-act Planarcadia cycle uniting all five Trailblazer aspects at the table.",
        ),
        novella(
            "n5-2-director-marginalia",
            WorldArc::Planarcadia,
            22,
            5,
            "Novella: Director's Marginalia",
            GenreBeatKind::MetaTwist,
            None,
            vec![WorldArc::Amphoreus],
            "Annotated encore deck inspecting earlier worlds with commentary unlocked.",
        ),
        novella(
            "n5-3-astral-epilogue",
            WorldArc::Planarcadia,
            23,
            5,
            "Novella: Departure Beneath Open Stars",
            GenreBeatKind::StoryDuel,
            None,
            vec![WorldArc::Amphoreus],
            "Quiet closing match across the Parlor Car brass table before the next rail jump.",
        ),
    ]
}

/// Looks up a chapter node by its stable `chapter_id`.
#[must_use]
pub fn find_chapter(chapter_id: &str) -> Option<CampaignChapterNode> {
    canonical_campaign_chapters()
        .into_iter()
        .find(|node| node.chapter_id == chapter_id)
}

/// Returns all canonical chapter nodes belonging to `world`.
#[must_use]
pub fn chapters_for_world(world: WorldArc) -> Vec<CampaignChapterNode> {
    canonical_campaign_chapters()
        .into_iter()
        .filter(|node| node.world == world)
        .collect()
}

/// Validates and records completion of `chapter_id` inside `state`.
///
/// Rejects unknown chapter IDs and chapters whose prerequisite worlds are not
/// yet complete. Re-advancing an already completed chapter is idempotent.
pub fn advance_chapter(
    state: &mut CampaignState,
    chapter_id: &str,
) -> Result<AdvanceOutcome, CampaignMetaError> {
    let chapters = canonical_campaign_chapters();
    let Some(chapter) = chapters.iter().find(|node| node.chapter_id == chapter_id) else {
        return Err(CampaignMetaError::UnknownChapter {
            chapter_id: chapter_id.to_owned(),
        });
    };

    let missing_worlds: Vec<WorldArc> = chapter
        .prerequisite_worlds
        .iter()
        .copied()
        .filter(|world| !state.completed_worlds.contains(world))
        .collect();
    if !missing_worlds.is_empty() {
        return Err(CampaignMetaError::WorldPrerequisiteLocked {
            chapter_id: chapter.chapter_id.clone(),
            missing_worlds,
        });
    }

    if !state.completed_chapters.insert(chapter.chapter_id.clone()) {
        return Ok(AdvanceOutcome {
            chapter_id: chapter.chapter_id.clone(),
            already_completed: true,
            world_completed: None,
            unlocked_aspect: None,
            stage3d_acts_added: 0,
            total_stage3d_acts_unlocked: state.total_stage3d_acts_unlocked,
        });
    }

    let stage3d_acts_added = chapter.stage3d_act_slot_ids.len();
    state.total_stage3d_acts_unlocked = state
        .total_stage3d_acts_unlocked
        .saturating_add(stage3d_acts_added);

    let unlocked_aspect = chapter
        .unlocks_aspect
        .filter(|&aspect| state.unlocked_aspects.insert(aspect));

    let world_is_done = chapters
        .iter()
        .filter(|node| node.world == chapter.world)
        .all(|node| state.completed_chapters.contains(&node.chapter_id));

    let world_completed = if world_is_done && state.completed_worlds.insert(chapter.world) {
        if state.current_world == chapter.world {
            state.current_world = chapter.world.next_world().unwrap_or(chapter.world);
        }
        Some(chapter.world)
    } else {
        None
    };

    Ok(AdvanceOutcome {
        chapter_id: chapter.chapter_id.clone(),
        already_completed: false,
        world_completed,
        unlocked_aspect,
        stage3d_acts_added,
        total_stage3d_acts_unlocked: state.total_stage3d_acts_unlocked,
    })
}

/// Validates every chapter node against `ef_stage3d_core::check_spoiler_firewall`.
///
/// Books 0-4B (`HertaSpaceStation`, `JariloVI`, `XianzhouLuofu`, `Penacony`,
/// `Amphoreus`, and any node tagged `book_number <= 4`) are mapped to strict
/// early volume identifiers so late-arc identity reveals fail closed.
pub fn verify_campaign_spoiler_firewall(
    chapters: &[CampaignChapterNode],
) -> Result<(), CampaignMetaError> {
    for chapter in chapters {
        let volume_id = firewall_volume_id(chapter);
        let probe_act = build_firewall_probe_act(chapter, volume_id);
        if let Err(errors) = check_spoiler_firewall(&probe_act) {
            let detail = errors
                .into_iter()
                .map(|err| err.to_string())
                .collect::<Vec<_>>()
                .join("; ");
            return Err(CampaignMetaError::SpoilerFirewallViolation {
                chapter_id: chapter.chapter_id.clone(),
                volume_id: volume_id.to_owned(),
                detail,
            });
        }
    }
    Ok(())
}

fn firewall_volume_id(chapter: &CampaignChapterNode) -> &'static str {
    if chapter.book_number <= 4 {
        match chapter.world {
            WorldArc::HertaSpaceStation | WorldArc::JariloVI => "book-01",
            WorldArc::XianzhouLuofu => "book-02",
            WorldArc::Penacony => "book-03",
            WorldArc::Amphoreus => {
                if chapter.volume_number <= 16 {
                    "book-04a"
                } else {
                    "book-04b"
                }
            }
            WorldArc::Planarcadia => "book-04b",
        }
    } else {
        match chapter.world {
            WorldArc::Planarcadia => {
                if chapter.volume_number <= 20 {
                    "book-05a"
                } else {
                    "book-05b"
                }
            }
            WorldArc::HertaSpaceStation | WorldArc::JariloVI => "book-01",
            WorldArc::XianzhouLuofu => "book-02",
            WorldArc::Penacony => "book-03",
            WorldArc::Amphoreus => "book-04b",
        }
    }
}

fn build_firewall_probe_act(chapter: &CampaignChapterNode, volume_id: &str) -> Stage3dAct {
    let scenes: Vec<SceneEntry> = chapter
        .stage3d_act_slot_ids
        .iter()
        .enumerate()
        .map(|(idx, slot_id)| SceneEntry {
            scene_id: format!("probe-scene-{idx}"),
            chapter_id: chapter.chapter_id.clone(),
            title: slot_id.clone(),
            pov: "narrator".to_owned(),
            location: chapter.world.display_name().to_owned(),
            lighting_mood: "neutral".to_owned(),
            participants: vec![],
        })
        .collect();

    let probe_scene_id = scenes
        .first()
        .map_or_else(|| "probe-scene-0".to_owned(), |s| s.scene_id.clone());

    Stage3dAct {
        schema_version: ef_stage3d_core::STAGE3D_SCHEMA_VERSION.to_owned(),
        volume_id: volume_id.to_owned(),
        book_title: chapter.chapter_id.clone(),
        act_number: u32::from(chapter.volume_number),
        act_title: chapter.title.clone(),
        narrator_persona: "frame_narrator".to_owned(),
        narrator_voice_id: "frame-narrator-default".to_owned(),
        distribution_profile: DistributionProfile::NonCommercial,
        cast: vec![],
        scenes,
        beats: vec![BeatEntry {
            audio_cue_id: "probe-beat-0".to_owned(),
            chapter_id: chapter.chapter_id.clone(),
            scene_id: probe_scene_id,
            speaker: "narrator".to_owned(),
            is_frame_narrator: true,
            kind: BeatKind::Narration,
            stage_zone: StageZone::OffstageNarrator,
            stereo_pan: 0.0,
            camera_shot: CameraShot::NarratorOverlook,
            lighting_mood: "neutral".to_owned(),
            mood: Mood::Neutral,
            intensity: 0,
            pace: Pace::Normal,
            pause_ms: 0,
            nv_tags: vec![],
            facial_expression: "neutral".to_owned(),
            blendshape_hint: BTreeMap::new(),
            vocal_fx: VocalFx::None,
            text: chapter.summary.clone(),
            omnivoice_performance_text: None,
            qwen_performance_text: None,
            qwen_instruct: None,
        }],
        sound_events: vec![],
    }
}

#[allow(clippy::too_many_arguments)]
fn main_book(
    chapter_id: &str,
    world: WorldArc,
    volume_number: u8,
    book_number: u8,
    title: &str,
    genre_beat: GenreBeatKind,
    slot_prefix: &str,
    unlocks_aspect: Option<TrailblazerAspect>,
    prerequisite_worlds: Vec<WorldArc>,
    summary: &str,
) -> CampaignChapterNode {
    let stage3d_act_slot_ids = (1..=5)
        .map(|act| format!("{slot_prefix}-act-{act:02}"))
        .collect();
    CampaignChapterNode {
        chapter_id: chapter_id.to_owned(),
        world,
        volume_number,
        book_number,
        title: title.to_owned(),
        genre_beat,
        stage3d_act_slot_ids,
        unlocks_aspect,
        prerequisite_worlds,
        summary: summary.to_owned(),
    }
}

#[allow(clippy::too_many_arguments)]
fn novella(
    chapter_id: &str,
    world: WorldArc,
    volume_number: u8,
    book_number: u8,
    title: &str,
    genre_beat: GenreBeatKind,
    unlocks_aspect: Option<TrailblazerAspect>,
    prerequisite_worlds: Vec<WorldArc>,
    summary: &str,
) -> CampaignChapterNode {
    CampaignChapterNode {
        chapter_id: chapter_id.to_owned(),
        world,
        volume_number,
        book_number,
        title: title.to_owned(),
        genre_beat,
        stage3d_act_slot_ids: vec![format!("{chapter_id}-act-01")],
        unlocks_aspect,
        prerequisite_worlds,
        summary: summary.to_owned(),
    }
}
