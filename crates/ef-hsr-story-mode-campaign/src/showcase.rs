//! Deterministic showcase summary helper for MCP and CLI consumers.

use ef_design_workbench::SpoilerPolicy;
use serde::{Deserialize, Serialize};

use crate::catalog::{PlanetaryChapterId, WILDFIRE_PHASE2_STEM_CUE};
use crate::session::StoryCampaignSession;

/// Compact per-chapter summary inside [`HsrStoryCampaignShowcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterShowcaseSummary {
    /// 1-based chapter number (`1..=6`).
    pub chapter_number: u8,
    /// Chapter title.
    pub title: String,
    /// Backing set code.
    pub set_code: String,
    /// Boss encounter name.
    pub boss_name: String,
    /// Number of playable nodes in this chapter.
    pub node_count: usize,
    /// Number of boss phases in this chapter.
    pub phase_count: usize,
    /// Precon unlocked upon first clear.
    pub reward_precon_id: String,
}

/// Complete deterministic summary of the 6-planet HSR Story Campaign engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HsrStoryCampaignShowcase {
    /// Sorted list of all 6 merged G58 planetary pack IDs.
    pub pack_ids: Vec<String>,
    /// Total distinct cards validated across all 6 packs (`172`).
    pub total_cards: usize,
    /// Total Commander precon decks validated (`6`).
    pub total_precons: usize,
    /// Total boss encounters validated (`6`).
    pub total_encounters: usize,
    /// Total Roguelike relics validated (`26`).
    pub total_relics: usize,
    /// Number of playable planetary chapters (`6`).
    pub chapter_count: usize,
    /// Total story nodes (`18`).
    pub story_node_count: usize,
    /// Sum of boss phases across all 6 encounters (`17`).
    pub total_boss_phases: usize,
    /// `true` iff merged pack validation passed with zero blocking errors.
    pub validation_passed: bool,
    /// Number of spoiler/clean-room findings emitted by campaign text lint.
    pub spoiler_findings_count: usize,
    /// Belobog Wildfire phase-2 stem cue confirmed present.
    pub wildfire_phase2_cue: String,
    /// Ordered per-chapter summaries.
    pub chapter_summaries: Vec<ChapterShowcaseSummary>,
    /// Rendered Markdown balance summary from `ef-design-workbench`.
    pub balance_markdown: String,
    /// Deterministic FNV-1a 64-bit campaign digest.
    pub determinism_digest: u64,
}

/// Runs cross-pack validation and returns the deterministic showcase snapshot.
#[must_use]
pub fn showcase_hsr_story_campaign() -> HsrStoryCampaignShowcase {
    let session = StoryCampaignSession::new("showcase-trailblazer")
        .expect("all 6 planetary packs must merge and validate cleanly");
    let merged = session.merged_design_set();
    let policy = SpoilerPolicy::default();
    let lint_findings = session.lint_campaign_text(&policy);

    let chapter_summaries: Vec<ChapterShowcaseSummary> = session
        .chapters()
        .iter()
        .map(|ch| ChapterShowcaseSummary {
            chapter_number: ch.chapter_id.chapter_number(),
            title: ch.title.clone(),
            set_code: ch.set_code.clone(),
            boss_name: ch.boss_name.clone(),
            node_count: ch.nodes.len(),
            phase_count: ch.boss_phases.len(),
            reward_precon_id: ch.reward.precon_id.clone(),
        })
        .collect();

    let story_node_count: usize = session.chapters().iter().map(|c| c.nodes.len()).sum();
    let total_boss_phases: usize = session.chapters().iter().map(|c| c.boss_phases.len()).sum();

    let wildfire_present = session
        .chapters()
        .iter()
        .find(|c| c.chapter_id == PlanetaryChapterId::JariloBelobog)
        .is_some_and(|ch| {
            ch.boss_phases
                .iter()
                .any(|p| p.music_stem_cue == WILDFIRE_PHASE2_STEM_CUE)
        });
    assert!(
        wildfire_present,
        "Belobog chapter must carry the Wildfire phase-2 stem cue"
    );

    HsrStoryCampaignShowcase {
        pack_ids: merged.pack_ids.clone(),
        total_cards: merged.cards.len(),
        total_precons: merged.precons.len(),
        total_encounters: merged.encounters.len(),
        total_relics: merged.relics.len(),
        chapter_count: session.chapters().len(),
        story_node_count,
        total_boss_phases,
        validation_passed: merged.report.is_valid,
        spoiler_findings_count: lint_findings.len(),
        wildfire_phase2_cue: WILDFIRE_PHASE2_STEM_CUE.to_owned(),
        chapter_summaries,
        balance_markdown: merged.report.balance.to_markdown(),
        determinism_digest: session.determinism_digest(),
    }
}

/// Serializes [`showcase_hsr_story_campaign`] to deterministic pretty JSON.
#[must_use]
pub fn showcase_hsr_story_campaign_json() -> String {
    serde_json::to_string_pretty(&showcase_hsr_story_campaign())
        .expect("campaign showcase must serialize cleanly")
}
