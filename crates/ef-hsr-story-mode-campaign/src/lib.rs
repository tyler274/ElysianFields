//! Playable single-player Honkai: Star Rail story campaign duel engine powered
//! directly by all six planetary `DesignPack` manifests across Herta Space
//! Station (`HSS`), Jarilo-VI / Belobog (`BLB`), Xianzhou Luofu (`XLF`),
//! Penacony (`PNC`), Amphoreus (`AMP`), and Cosmic Paths (`COS`).
//!
//! Features:
//! - Cross-pack validation of all 6 planetary packs via `ef-design-workbench`
//!   (172 cards, 6 Commander precons, 6 boss encounters, 26 relics).
//! - 6 playable planetary chapters, 18 story nodes, and 6 multi-phase boss
//!   encounters with deterministic HP-threshold phase transitions (including
//!   Belobog's Wildfire phase-2 stem cue).
//! - Pre-duel briefings, mid-fight dramatic stage-dialogue beats with Stelle
//!   (canonical protagonist) and Aha (frame narrator), strict spoiler firewall.
//! - Post-duel rewards, chapter-select & replay progression, and checksummed
//!   `CampaignSaveState` JSON persistence compatible with `SaveProfileV1`.

#![forbid(unsafe_code)]

pub mod boss_engine;
pub mod catalog;
pub mod save_state;
pub mod session;
pub mod showcase;

pub use boss_engine::{BossEncounterState, BossPhaseTransitionEvent};
pub use catalog::{
    BossPhaseScript, ChapterDefinition, ChapterReward, DialogueSpeaker, PlanetaryChapterId,
    StageBeat, StoryNodeDefinition, StoryNodeKind, all_planetary_packs, build_campaign_chapters,
    merge_all_planetary_packs, validate_all_planetary_packs,
};
pub use save_state::{
    CAMPAIGN_CLEAR_VALID_MASK, CAMPAIGN_SAVE_SCHEMA_V1, CampaignSaveState, MAX_CAMPAIGN_SAVE_BYTES,
};
pub use session::{
    ActiveEncounterView, CampaignError, CampaignLintFinding, ChapterSelectEntry, DuelOutcome,
    NodeCompletionSummary, StoryCampaignSession,
};
pub use showcase::{
    ChapterShowcaseSummary, HsrStoryCampaignShowcase, showcase_hsr_story_campaign,
    showcase_hsr_story_campaign_json,
};
