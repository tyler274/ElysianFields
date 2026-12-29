//! Canonical 6-planet campaign catalog built directly from the six merged
//! `DesignPack` manifests (`HSS`, `BLB`, `XLF`, `PNC`, `AMP`, `COS`).

use ef_design_workbench::{
    DesignPack, EncounterBlueprint, MergeError, MergedDesignSet, PackValidationReport,
    SpoilerPolicy, merge_design_packs, validate_merged_packs,
};
use ef_format_ruleset_engine::default_extended_catalog;
use ef_hsr_set_amphoreus_cosmos::{
    AMPHOREUS_PACK_ID, AMPHOREUS_PRECON_ID, AMPHOREUS_SET_CODE, COSMIC_PATHS_PACK_ID,
    COSMIC_PATHS_PRECON_ID, COSMIC_PATHS_SET_CODE, amphoreus_flamechase_pack, cosmic_paths_pack,
};
use ef_hsr_set_herta_belobog::{belobog_jarilo_pack, herta_space_station_pack};
use ef_hsr_set_luofu_penacony::{
    PENACONY_PACK_ID, PENACONY_PRECON_ID, PENACONY_SET_CODE, XIANZHOU_LUOFU_PACK_ID,
    XIANZHOU_LUOFU_PRECON_ID, XIANZHOU_LUOFU_SET_CODE, penacony_reverie_pack, xianzhou_luofu_pack,
};
use serde::{Deserialize, Serialize};

use crate::session::CampaignError;

/// Canonical identifier for the Herta Space Station pack.
pub const HSS_PACK_ID: &str = "hss-curio-vault";
/// Canonical identifier for the Jarilo-VI / Belobog pack.
pub const BLB_PACK_ID: &str = "blb-eternal-freeze";
/// Canonical HOYO-MiX Wildfire phase-2 stem cue emitted in Chapter 2.
pub const WILDFIRE_PHASE2_STEM_CUE: &str = "ost.ho_yo_mix.wildfire.phase2";
/// Number of canonical playable planetary chapters.
pub const CAMPAIGN_CHAPTER_COUNT: usize = 6;
/// Number of story nodes per planetary chapter (Briefing, Skirmish, BossEncounter).
pub const NODES_PER_CHAPTER: usize = 3;
/// Total story nodes across all 6 chapters (`6 * 3 = 18`).
pub const TOTAL_STORY_NODES: usize = CAMPAIGN_CHAPTER_COUNT * NODES_PER_CHAPTER;
/// Voice cast profile identifier for the canonical frame narrator.
pub const NARRATOR_VOICE_PROFILE_ID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

/// Returns all 6 planetary `DesignPack` manifests in canonical story order.
#[must_use]
pub fn all_planetary_packs() -> Vec<DesignPack> {
    vec![
        herta_space_station_pack(),
        belobog_jarilo_pack(),
        xianzhou_luofu_pack(),
        penacony_reverie_pack(),
        amphoreus_flamechase_pack(),
        cosmic_paths_pack(),
    ]
}

/// Validates all 6 merged planetary packs against the default extended offline catalog.
#[must_use]
pub fn validate_all_planetary_packs(policy: &SpoilerPolicy) -> PackValidationReport {
    let packs = all_planetary_packs();
    let base_catalog = default_extended_catalog();
    validate_merged_packs(&packs, &base_catalog, policy)
}

/// Merges all 6 planetary packs, failing closed on any ID or collector-slot collision.
pub fn merge_all_planetary_packs(policy: &SpoilerPolicy) -> Result<MergedDesignSet, MergeError> {
    let packs = all_planetary_packs();
    merge_design_packs(&packs, policy)
}

/// Ordered planetary chapters of the single-player HSR story campaign.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanetaryChapterId {
    /// Chapter 1: Herta Space Station - Doomsday Beast (3 phases).
    HertaSpaceStation,
    /// Chapter 2: Jarilo-VI / Belobog - Cocolia, Mother of Deception (2 phases, Wildfire cue).
    JariloBelobog,
    /// Chapter 3: Xianzhou Luofu - Phantylia, the Undying (3 phases).
    XianzhouLuofu,
    /// Chapter 4: Penacony - Sunday, Conductor of Order (3 phases).
    Penacony,
    /// Chapter 5: Amphoreus - Nikador, Lance of Fury (3 phases).
    Amphoreus,
    /// Chapter 6: Cosmic Paths - Swarm: True Sting (3 phases).
    CosmicPaths,
}

impl PlanetaryChapterId {
    /// All 6 chapters in canonical progression order.
    pub const ALL: [Self; CAMPAIGN_CHAPTER_COUNT] = [
        Self::HertaSpaceStation,
        Self::JariloBelobog,
        Self::XianzhouLuofu,
        Self::Penacony,
        Self::Amphoreus,
        Self::CosmicPaths,
    ];

    /// Zero-based chapter index (`0..6`), also used as the `campaign_clear_bitset` bit position.
    #[must_use]
    pub const fn index(self) -> u8 {
        match self {
            Self::HertaSpaceStation => 0,
            Self::JariloBelobog => 1,
            Self::XianzhouLuofu => 2,
            Self::Penacony => 3,
            Self::Amphoreus => 4,
            Self::CosmicPaths => 5,
        }
    }

    /// One-based display chapter number (`1..=6`).
    #[must_use]
    pub const fn chapter_number(self) -> u8 {
        self.index() + 1
    }

    /// Bitmask representing this chapter in `campaign_clear_bitset`.
    #[must_use]
    pub const fn clear_bit(self) -> u32 {
        1_u32 << self.index()
    }

    /// Returns the next chapter in progression order, or `None` after the finale.
    #[must_use]
    pub const fn next(self) -> Option<Self> {
        match self {
            Self::HertaSpaceStation => Some(Self::JariloBelobog),
            Self::JariloBelobog => Some(Self::XianzhouLuofu),
            Self::XianzhouLuofu => Some(Self::Penacony),
            Self::Penacony => Some(Self::Amphoreus),
            Self::Amphoreus => Some(Self::CosmicPaths),
            Self::CosmicPaths => None,
        }
    }

    /// Returns the immediately preceding chapter, or `None` for Chapter 1.
    #[must_use]
    pub const fn previous(self) -> Option<Self> {
        match self {
            Self::HertaSpaceStation => None,
            Self::JariloBelobog => Some(Self::HertaSpaceStation),
            Self::XianzhouLuofu => Some(Self::JariloBelobog),
            Self::Penacony => Some(Self::XianzhouLuofu),
            Self::Amphoreus => Some(Self::Penacony),
            Self::CosmicPaths => Some(Self::Amphoreus),
        }
    }

    /// Owning `DesignPack` set code.
    #[must_use]
    pub const fn set_code(self) -> &'static str {
        match self {
            Self::HertaSpaceStation => "HSS",
            Self::JariloBelobog => "BLB",
            Self::XianzhouLuofu => XIANZHOU_LUOFU_SET_CODE,
            Self::Penacony => PENACONY_SET_CODE,
            Self::Amphoreus => AMPHOREUS_SET_CODE,
            Self::CosmicPaths => COSMIC_PATHS_SET_CODE,
        }
    }

    /// Owning `DesignPack` pack identifier.
    #[must_use]
    pub const fn pack_id(self) -> &'static str {
        match self {
            Self::HertaSpaceStation => HSS_PACK_ID,
            Self::JariloBelobog => BLB_PACK_ID,
            Self::XianzhouLuofu => XIANZHOU_LUOFU_PACK_ID,
            Self::Penacony => PENACONY_PACK_ID,
            Self::Amphoreus => AMPHOREUS_PACK_ID,
            Self::CosmicPaths => COSMIC_PATHS_PACK_ID,
        }
    }

    /// Expected `EncounterBlueprint` identifier in the owning `DesignPack`.
    #[must_use]
    pub const fn encounter_id(self) -> &'static str {
        match self {
            Self::HertaSpaceStation => "enc-hss-doomsday-beast",
            Self::JariloBelobog => "enc-blb-cocolia-eternal-freeze",
            Self::XianzhouLuofu => "enc-xlf-phantylia",
            Self::Penacony => "enc-pnc-sunday-choir",
            Self::Amphoreus => "enc-amp-nikador-strife-titan",
            Self::CosmicPaths => "enc-cos-swarm-true-sting",
        }
    }

    /// Expected `PreconBlueprint` identifier unlocked upon clearing this chapter.
    #[must_use]
    pub const fn precon_id(self) -> &'static str {
        match self {
            Self::HertaSpaceStation => "precon-hss-curio-vault",
            Self::JariloBelobog => "precon-blb-architects",
            Self::XianzhouLuofu => XIANZHOU_LUOFU_PRECON_ID,
            Self::Penacony => PENACONY_PRECON_ID,
            Self::Amphoreus => AMPHOREUS_PRECON_ID,
            Self::CosmicPaths => COSMIC_PATHS_PRECON_ID,
        }
    }

    /// Stable slug used in node IDs and cosmetic unlock keys.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::HertaSpaceStation => "hss",
            Self::JariloBelobog => "blb",
            Self::XianzhouLuofu => "xlf",
            Self::Penacony => "pnc",
            Self::Amphoreus => "amp",
            Self::CosmicPaths => "cos",
        }
    }

    /// Human-readable chapter title.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::HertaSpaceStation => "Herta Space Station: Orbital Breach",
            Self::JariloBelobog => "Jarilo-VI / Belobog: Everwinter Requiem",
            Self::XianzhouLuofu => "Xianzhou Luofu: Ambrosial Reckoning",
            Self::Penacony => "Penacony: Theater of the Eighth Day",
            Self::Amphoreus => "Amphoreus: Trial of the Strife Titan",
            Self::CosmicPaths => "Cosmic Paths: Swarm Disaster Horizon",
        }
    }

    /// Maximum spoiler book index allowed for this chapter's reader-facing text.
    #[must_use]
    pub const fn spoiler_book_gate(self) -> u8 {
        match self {
            Self::HertaSpaceStation => 1,
            Self::JariloBelobog => 1,
            Self::XianzhouLuofu => 2,
            Self::Penacony => 3,
            Self::Amphoreus => 4,
            Self::CosmicPaths => 4,
        }
    }

    /// Default boss encounter max HP for balanced single-player pacing.
    #[must_use]
    pub const fn default_boss_max_hp(self) -> u32 {
        match self {
            Self::HertaSpaceStation => 40,
            Self::JariloBelobog => 50,
            Self::XianzhouLuofu => 60,
            Self::Penacony => 70,
            Self::Amphoreus => 80,
            Self::CosmicPaths => 90,
        }
    }

    /// Default first-clear Cosmic Fragments reward.
    #[must_use]
    pub const fn cosmic_fragments_reward(self) -> u32 {
        match self {
            Self::HertaSpaceStation => 150,
            Self::JariloBelobog => 250,
            Self::XianzhouLuofu => 350,
            Self::Penacony => 450,
            Self::Amphoreus => 550,
            Self::CosmicPaths => 750,
        }
    }
}

/// Speaker identity for visual-novel briefings and mid-fight stage beats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DialogueSpeaker {
    /// Canonical cosmic frame narrator (Aeon Aha, spoiler-safe in Books 1-4B).
    NarratorAha,
    /// Canonical Trailblazer protagonist (Stelle, she/her).
    Stelle,
    /// Planetary ally or Express crew companion.
    Companion,
    /// Active multi-phase boss opponent.
    Boss,
    /// Scholarly Data Bank annotation voice.
    Scholar,
}

/// Single visual-novel / 3D stage dialogue beat paired with audio/camera cues.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageBeat {
    /// Stable beat identifier.
    pub beat_id: String,
    /// Speaker classification.
    pub speaker: DialogueSpeaker,
    /// Reader-facing speaker label (spoiler-safe).
    pub speaker_label: String,
    /// Optional voice profile or cue tag.
    pub voice_cue: String,
    /// Spoken line rendered in dialogue UI and audio play transcript.
    pub line: String,
    /// 3D stage camera choreography cue identifier.
    pub camera_cue: String,
    /// Active HOYO-MiX OST stem cue identifier.
    pub music_stem_cue: String,
    /// Optional 3D VFX cue identifier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vfx_cue: Option<String>,
    /// Minimum story book index required before exposing this beat.
    pub min_spoiler_book: u8,
}

/// Classification of the 3 story nodes inside each planetary chapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StoryNodeKind {
    /// Pre-duel narrative briefing with Stelle and Aha frame narrator cues.
    Briefing,
    /// Tactical warm-up skirmish introducing planetary mechanics.
    Skirmish,
    /// Multi-phase planetary boss encounter.
    BossEncounter,
}

/// One playable node inside a planetary chapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoryNodeDefinition {
    /// Globally unique node identifier (e.g., `node-blb-03-boss`).
    pub node_id: String,
    /// Owning planetary chapter.
    pub chapter_id: PlanetaryChapterId,
    /// Zero-based index inside the chapter (`0..3`).
    pub node_index: u8,
    /// Node category.
    pub kind: StoryNodeKind,
    /// Display title.
    pub title: String,
    /// Concise objective shown in the chapter-select / HUD card.
    pub objective: String,
    /// Visual-novel and 3D stage beats played when entering this node.
    pub briefing_beats: Vec<StageBeat>,
    /// Active music stem cue at node entry.
    pub music_stem_cue: String,
    /// 3D stage / arena cue identifier.
    pub arena_cue_id: String,
}

/// Enriched phase script wrapping a `DesignPack` `EncounterPhase`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BossPhaseScript {
    /// 1-based strictly increasing phase number.
    pub phase_number: u8,
    /// Phase display title from the owning `DesignPack`.
    pub title: String,
    /// Boss HP threshold in basis points (`0..=10_000`) triggering this phase.
    pub hp_threshold_bps: u32,
    /// Emblem swapped in when this phase becomes active.
    pub active_emblem: String,
    /// Mechanical modifier active during this phase.
    pub modifier_summary: String,
    /// Signature spell or summon cue injected on phase entry.
    pub signature_spell_cue: String,
    /// 3D stage summon VFX cue identifier.
    pub summon_vfx_cue: String,
    /// HOYO-MiX OST stem ID switched in on phase entry.
    pub music_stem_cue: String,
    /// Dramatic mid-fight dialogue beat emitted when entering this phase.
    pub dialogue_beat: StageBeat,
}

/// Rewards unlocked upon clearing a chapter's boss encounter for the first time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterReward {
    /// Unlocked 100-card Commander precon identifier from the chapter's `DesignPack`.
    pub precon_id: String,
    /// Signature card IDs unlocked from the chapter's `DesignPack`.
    pub signature_card_ids: Vec<String>,
    /// Bonus relic ID unlocked from the chapter's `DesignPack`, if present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bonus_relic_id: Option<String>,
    /// Cosmic Fragments currency awarded on first clear.
    pub cosmic_fragments: u32,
    /// Cosmetic card-back / stage emblem unlocked on first clear.
    pub unlock_cosmetic_id: String,
}

/// Complete definition for one playable planetary chapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterDefinition {
    /// Canonical chapter identifier.
    pub chapter_id: PlanetaryChapterId,
    /// Human-readable chapter title.
    pub title: String,
    /// Owning `DesignPack` ID.
    pub pack_id: String,
    /// Owning `DesignPack` set code.
    pub set_code: String,
    /// Backing `EncounterBlueprint` ID.
    pub encounter_id: String,
    /// Boss display name.
    pub boss_name: String,
    /// Starting boss encounter emblems.
    pub starting_emblems: Vec<String>,
    /// Arena stage cue identifier.
    pub arena_cue_id: String,
    /// Default boss max HP for campaign pacing.
    pub boss_max_hp: u32,
    /// Maximum spoiler book index enforced on this chapter.
    pub spoiler_book_gate: u8,
    /// Exactly 3 ordered story nodes (Briefing, Skirmish, BossEncounter).
    pub nodes: Vec<StoryNodeDefinition>,
    /// Multi-phase boss transition scripts mirroring `EncounterBlueprint::phases`.
    pub boss_phases: Vec<BossPhaseScript>,
    /// First-clear rewards unlocked by defeating the boss.
    pub reward: ChapterReward,
}

/// Normalizes user-facing HUD/display strings from upstream packs to strict ASCII
/// so Bevy's embedded bitmap/default font never renders tofu replacement boxes.
#[must_use]
pub(crate) fn sanitize_hud_ascii(input: &str) -> String {
    if input.is_ascii() {
        return input.to_owned();
    }
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch.is_ascii() {
            out.push(ch);
        } else {
            match ch {
                '\u{2010}'..='\u{2015}' | '\u{2212}' => out.push('-'),
                '\u{2022}' | '\u{2023}' | '\u{00B7}' | '\u{25CF}' => out.push('|'),
                '\u{2605}' | '\u{2606}' | '\u{2726}' | '\u{2727}' => out.push('*'),
                '\u{2018}' | '\u{2019}' => out.push('\''),
                '\u{201C}' | '\u{201D}' => out.push('"'),
                '\u{2026}' => out.push_str("..."),
                '\u{00A0}' => out.push(' '),
                '\u{00AD}'
                | '\u{061C}'
                | '\u{180E}'
                | '\u{200B}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2060}'..='\u{2069}'
                | '\u{FEFF}' => {}
                _ => out.push('-'),
            }
        }
    }
    out
}

/// Builds all 6 playable chapters directly from the merged planetary `DesignPack`s.
pub fn build_campaign_chapters(
    packs: &[DesignPack],
) -> Result<Vec<ChapterDefinition>, CampaignError> {
    let mut chapters = Vec::with_capacity(CAMPAIGN_CHAPTER_COUNT);

    for chapter_id in PlanetaryChapterId::ALL {
        let pack = packs
            .iter()
            .find(|p| p.header.pack_id == chapter_id.pack_id())
            .ok_or_else(|| CampaignError::MissingPack {
                pack_id: chapter_id.pack_id().to_owned(),
            })?;
        let enc = pack
            .encounters
            .iter()
            .find(|e| e.encounter_id == chapter_id.encounter_id())
            .ok_or_else(|| CampaignError::MissingEncounter {
                encounter_id: chapter_id.encounter_id().to_owned(),
            })?;
        let precon = pack
            .precons
            .iter()
            .find(|p| p.precon_id == chapter_id.precon_id())
            .ok_or_else(|| CampaignError::MissingPrecon {
                precon_id: chapter_id.precon_id().to_owned(),
            })?;

        let arena_cue_id = enc
            .arena_cue_id
            .clone()
            .unwrap_or_else(|| format!("stage.{}.default", chapter_id.slug()));
        let first_stem = enc
            .phases
            .first()
            .map(|p| p.music_stem_cue.clone())
            .unwrap_or_else(|| format!("ost.{}.phase1", chapter_id.slug()));

        let boss_phases = build_boss_phase_scripts(chapter_id, enc);
        let nodes = build_chapter_nodes(chapter_id, enc, &arena_cue_id, &first_stem);
        let signature_card_ids: Vec<String> = pack
            .cards
            .iter()
            .take(3)
            .map(|c| c.card_id.as_str().to_owned())
            .collect();
        let bonus_relic_id = pack.relics.first().map(|r| r.relic_id.clone());

        let reward = ChapterReward {
            precon_id: precon.precon_id.clone(),
            signature_card_ids,
            bonus_relic_id,
            cosmic_fragments: chapter_id.cosmic_fragments_reward(),
            unlock_cosmetic_id: format!("cosmetic.cardback.{}.clear", chapter_id.slug()),
        };

        chapters.push(ChapterDefinition {
            chapter_id,
            title: sanitize_hud_ascii(chapter_id.title()),
            pack_id: pack.header.pack_id.clone(),
            set_code: pack.header.set_code.clone(),
            encounter_id: enc.encounter_id.clone(),
            boss_name: sanitize_hud_ascii(&enc.boss_name),
            starting_emblems: enc
                .starting_emblems
                .iter()
                .map(|e| sanitize_hud_ascii(e))
                .collect(),
            arena_cue_id,
            boss_max_hp: chapter_id.default_boss_max_hp(),
            spoiler_book_gate: chapter_id.spoiler_book_gate(),
            nodes,
            boss_phases,
            reward,
        });
    }

    Ok(chapters)
}

fn build_chapter_nodes(
    chapter_id: PlanetaryChapterId,
    enc: &EncounterBlueprint,
    arena_cue_id: &str,
    first_stem: &str,
) -> Vec<StoryNodeDefinition> {
    let slug = chapter_id.slug();
    let gate = chapter_id.spoiler_book_gate();
    let (
        brief_title,
        skirmish_title,
        skirmish_obj,
        narrator_line,
        stelle_line,
        companion_name,
        companion_line,
    ) = chapter_narrative(chapter_id);

    let briefing_beats = vec![
        StageBeat {
            beat_id: format!("beat-{slug}-brief-01-narrator"),
            speaker: DialogueSpeaker::NarratorAha,
            speaker_label: "The Laughing Narrator".to_owned(),
            voice_cue: format!("voice.narrator.{NARRATOR_VOICE_PROFILE_ID}"),
            line: narrator_line.to_owned(),
            camera_cue: format!("cam.{slug}.establishing_sweep"),
            music_stem_cue: first_stem.to_owned(),
            vfx_cue: Some(format!("vfx.{slug}.chapter_title_card")),
            min_spoiler_book: gate,
        },
        StageBeat {
            beat_id: format!("beat-{slug}-brief-02-stelle"),
            speaker: DialogueSpeaker::Stelle,
            speaker_label: "Stelle".to_owned(),
            voice_cue: "voice.stelle.deadpan".to_owned(),
            line: stelle_line.to_owned(),
            camera_cue: format!("cam.{slug}.pov_over_shoulder"),
            music_stem_cue: first_stem.to_owned(),
            vfx_cue: None,
            min_spoiler_book: gate,
        },
        StageBeat {
            beat_id: format!("beat-{slug}-brief-03-companion"),
            speaker: DialogueSpeaker::Companion,
            speaker_label: companion_name.to_owned(),
            voice_cue: format!("voice.companion.{slug}"),
            line: companion_line.to_owned(),
            camera_cue: format!("cam.{slug}.companion_two_shot"),
            music_stem_cue: first_stem.to_owned(),
            vfx_cue: None,
            min_spoiler_book: gate,
        },
    ];

    let skirmish_beats = vec![StageBeat {
        beat_id: format!("beat-{slug}-skirmish-01-stelle"),
        speaker: DialogueSpeaker::Stelle,
        speaker_label: "Stelle".to_owned(),
        voice_cue: "voice.stelle.battle_ready".to_owned(),
        line: format!(
            "Warm-up first. Save the big speech for {}.",
            sanitize_hud_ascii(&enc.boss_name)
        ),
        camera_cue: format!("cam.{slug}.skirmish_dolly_in"),
        music_stem_cue: first_stem.to_owned(),
        vfx_cue: Some(format!("vfx.{slug}.deck_materialize")),
        min_spoiler_book: gate,
    }];

    let boss_beats = vec![
        StageBeat {
            beat_id: format!("beat-{slug}-boss-01-narrator"),
            speaker: DialogueSpeaker::NarratorAha,
            speaker_label: "The Laughing Narrator".to_owned(),
            voice_cue: format!("voice.narrator.{NARRATOR_VOICE_PROFILE_ID}"),
            line: format!(
                "Curtains up on {}! Try not to drop your hand in the dramatic wind.",
                sanitize_hud_ascii(&enc.boss_name)
            ),
            camera_cue: format!("cam.{slug}.boss_hero_low"),
            music_stem_cue: first_stem.to_owned(),
            vfx_cue: Some(format!("vfx.{slug}.boss_emblem_ignite")),
            min_spoiler_book: gate,
        },
        StageBeat {
            beat_id: format!("beat-{slug}-boss-02-stelle"),
            speaker: DialogueSpeaker::Stelle,
            speaker_label: "Stelle".to_owned(),
            voice_cue: "voice.stelle.focused".to_owned(),
            line: "Draw step. Let's see how many phases this thing brought.".to_owned(),
            camera_cue: format!("cam.{slug}.duel_table_lock"),
            music_stem_cue: first_stem.to_owned(),
            vfx_cue: None,
            min_spoiler_book: gate,
        },
    ];

    vec![
        StoryNodeDefinition {
            node_id: format!("node-{slug}-01-briefing"),
            chapter_id,
            node_index: 0,
            kind: StoryNodeKind::Briefing,
            title: brief_title.to_owned(),
            objective: "Complete the pre-duel Astral Express briefing.".to_owned(),
            briefing_beats,
            music_stem_cue: first_stem.to_owned(),
            arena_cue_id: arena_cue_id.to_owned(),
        },
        StoryNodeDefinition {
            node_id: format!("node-{slug}-02-skirmish"),
            chapter_id,
            node_index: 1,
            kind: StoryNodeKind::Skirmish,
            title: skirmish_title.to_owned(),
            objective: skirmish_obj.to_owned(),
            briefing_beats: skirmish_beats,
            music_stem_cue: first_stem.to_owned(),
            arena_cue_id: arena_cue_id.to_owned(),
        },
        StoryNodeDefinition {
            node_id: format!("node-{slug}-03-boss"),
            chapter_id,
            node_index: 2,
            kind: StoryNodeKind::BossEncounter,
            title: sanitize_hud_ascii(&enc.title),
            objective: format!(
                "Defeat {} across all {} phases.",
                sanitize_hud_ascii(&enc.boss_name),
                enc.phases.len()
            ),
            briefing_beats: boss_beats,
            music_stem_cue: first_stem.to_owned(),
            arena_cue_id: arena_cue_id.to_owned(),
        },
    ]
}

fn build_boss_phase_scripts(
    chapter_id: PlanetaryChapterId,
    enc: &EncounterBlueprint,
) -> Vec<BossPhaseScript> {
    let slug = chapter_id.slug();
    let gate = chapter_id.spoiler_book_gate();

    enc.phases
        .iter()
        .map(|phase| {
            let boss_name = sanitize_hud_ascii(&enc.boss_name);
            let phase_title = sanitize_hud_ascii(&phase.title);
            let (speaker, speaker_label, voice_cue, line, camera_cue, vfx_cue) =
                phase_stage_beat(chapter_id, phase.phase_number, &boss_name, &phase_title);
            BossPhaseScript {
                phase_number: phase.phase_number,
                title: phase_title.clone(),
                hp_threshold_bps: phase.trigger_hp_bps,
                active_emblem: format!("Emblem - {phase_title}"),
                modifier_summary: sanitize_hud_ascii(&phase.modifier_summary),
                signature_spell_cue: format!("spell.{slug}.boss.phase{}", phase.phase_number),
                summon_vfx_cue: vfx_cue.to_owned(),
                music_stem_cue: phase.music_stem_cue.clone(),
                dialogue_beat: StageBeat {
                    beat_id: format!("beat-{slug}-boss-phase-{}", phase.phase_number),
                    speaker,
                    speaker_label: speaker_label.to_owned(),
                    voice_cue: voice_cue.to_owned(),
                    line,
                    camera_cue: camera_cue.to_owned(),
                    music_stem_cue: phase.music_stem_cue.clone(),
                    vfx_cue: Some(vfx_cue.to_owned()),
                    min_spoiler_book: gate,
                },
            }
        })
        .collect()
}

fn chapter_narrative(
    chapter_id: PlanetaryChapterId,
) -> (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
) {
    match chapter_id {
        PlanetaryChapterId::HertaSpaceStation => (
            "Station Arrival Briefing",
            "Supply Zone Perimeter",
            "Clear the Voidranger vanguard guarding the boarding platform.",
            "Every great cosmic comedy opens with a flashing red siren and somebody touching a glowing relic.",
            "If there's a spare trash can near the docking bay, I'm checking it first.",
            "March 7th",
            "Focus, Stelle! The Legion is punching right through the outer shutter!",
        ),
        PlanetaryChapterId::JariloBelobog => (
            "Everwinter Summit Council",
            "Silvermane Barricade",
            "Break the frozen patrol blocking the ascent to Everwinter Hill.",
            "A city kept warm by stubborn iron and hotter melodies - watch what happens when the chord drops.",
            "I brought a bat, a lance, and zero patience for eternal winter.",
            "Bronya",
            "Hold the line beside us! We won't let Belobog freeze in silence!",
        ),
        PlanetaryChapterId::XianzhouLuofu => (
            "Scalegorge Descent Briefing",
            "Ambrosial Root Crossing",
            "Disrupt the Disciples' sap conduits before reaching the Arbor core.",
            "Immortal timber, borrowed lightning, and a plot wearing someone else's polite smile.",
            "So we trim the giant glowing tree and leave before the paperwork arrives.",
            "Jing Yuan",
            "Keep your footing on the bridge. The Lightning-Lord stands ready at my call.",
        ),
        PlanetaryChapterId::Penacony => (
            "Grand Theater Curtain Call",
            "Harmony Rehearsal Hall",
            "Silence the echoing Choir scouts holding the theater lobby.",
            "A gilded stage where everybody sleeps happily ever after - except the folks who actually want to wake up.",
            "Seven days in a week is plenty. Nobody asked for an eighth.",
            "Himeko",
            "Stay anchored to the Express crew, Stelle. We answer his symphony together.",
        ),
        PlanetaryChapterId::Amphoreus => (
            "Kremnos War-Gate Briefing",
            "Titan Processional",
            "Weather the vanguard's bronze spears inside the outer colosseum.",
            "Twelve vows forged in old fire, and one lance that refuses to rust quietly.",
            "Heavy armor just means louder clanking when we break through.",
            "Dan Heng",
            "Measure its guard before swinging. Non-combat damage blunts against that armor.",
        ),
        PlanetaryChapterId::CosmicPaths => (
            "Simulated Horizon Briefing",
            "Propagation Outskirts",
            "Contain the chitinous scouts swarming the outer rift gate.",
            "One last joke at the edge of the star chart - count the bugs before they count you.",
            "Good news: target-rich environment. Bad news: they just split again.",
            "Screwllum",
            "Telemetry locked, Trailblazer. Clear the brood tokens before the wave multiplies.",
        ),
    }
}

fn phase_stage_beat(
    chapter_id: PlanetaryChapterId,
    phase_number: u8,
    boss_name: &str,
    phase_title: &str,
) -> (
    DialogueSpeaker,
    &'static str,
    &'static str,
    String,
    &'static str,
    &'static str,
) {
    match (chapter_id, phase_number) {
        (PlanetaryChapterId::JariloBelobog, 2) => (
            DialogueSpeaker::Stelle,
            "Stelle",
            "voice.stelle.wildfire_surge",
            "We've made a choice - go fight against your fate! Queue the guitars!".to_owned(),
            "cam.blb.wildfire_engine_rise",
            "vfx.blb.engine_of_creation_fist",
        ),
        (PlanetaryChapterId::HertaSpaceStation, 2) => (
            DialogueSpeaker::Boss,
            "Doomsday Beast",
            "voice.boss.hss.roar",
            "Both antimatter limbs unfold across the docking ring, shielding the core.".to_owned(),
            "cam.hss.limbs_reveal",
            "vfx.hss.antimatter_limbs",
        ),
        (PlanetaryChapterId::HertaSpaceStation, 3) => (
            DialogueSpeaker::NarratorAha,
            "The Laughing Narrator",
            "voice.narrator.00613a3b-6460-4b4c-81df-13b06418310e",
            "Shell cracked, core glaring, alarm screaming - go ahead and finish the encore!"
                .to_owned(),
            "cam.hss.core_exposed_zoom",
            "vfx.hss.doom_core_flare",
        ),
        (PlanetaryChapterId::XianzhouLuofu, 2) => (
            DialogueSpeaker::Boss,
            "Phantylia, the Undying",
            "voice.boss.xlf.black_flame",
            "Abundance blooms, Destruction consumes - let your board choose which burns first."
                .to_owned(),
            "cam.xlf.black_flame_orbit",
            "vfx.xlf.black_flame_severance",
        ),
        (PlanetaryChapterId::Penacony, 2) => (
            DialogueSpeaker::Boss,
            "Sunday, Conductor of Order",
            "voice.boss.pnc.choir_swell",
            "Raise your voices! Let every discordant spell pay the tribute of Order.".to_owned(),
            "cam.pnc.embryo_ascent",
            "vfx.pnc.order_halos",
        ),
        (PlanetaryChapterId::Penacony, 3) => (
            DialogueSpeaker::Stelle,
            "Stelle",
            "voice.stelle.trailblaze_answer",
            "Wake up, everyone - the Express just crashed the eighth day's finale.".to_owned(),
            "cam.pnc.express_rail_smash",
            "vfx.pnc.hope_with_feathers",
        ),
        (PlanetaryChapterId::Amphoreus, 2) => (
            DialogueSpeaker::Boss,
            "Nikador, Lance of Fury",
            "voice.boss.amp.iron_choir",
            "Strike truer, heirs! Steel forged in oath will not yield to coward fire.".to_owned(),
            "cam.amp.aegis_ring",
            "vfx.amp.broken_honor_aegis",
        ),
        (PlanetaryChapterId::CosmicPaths, 3) => (
            DialogueSpeaker::Scholar,
            "Dan Heng - Data Bank",
            "voice.scholar.dan_heng",
            "Warning: propagation cadence critical. Break the True Sting before the hive closes."
                .to_owned(),
            "cam.cos.swarm_horizon_pullback",
            "vfx.cos.swarm_cataclysm",
        ),
        (_, 1) => (
            DialogueSpeaker::Boss,
            "Planetary Boss",
            "voice.boss.phase1_intro",
            format!("{boss_name} enters Phase {phase_number}: {phase_title}."),
            "cam.boss.phase1_intro",
            "vfx.boss.phase1_aura",
        ),
        _ => (
            DialogueSpeaker::NarratorAha,
            "The Laughing Narrator",
            "voice.narrator.00613a3b-6460-4b4c-81df-13b06418310e",
            format!("{boss_name} shifts into Phase {phase_number}: {phase_title}!"),
            "cam.boss.phase_shift_whip",
            "vfx.boss.phase_transition_burst",
        ),
    }
}
