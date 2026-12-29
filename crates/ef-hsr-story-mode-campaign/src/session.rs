//! Playable single-player [`StoryCampaignSession`] coordinating all 6 planetary
//! chapters, 18 story nodes, multi-phase boss encounters, progression gating,
//! replay support, spoiler-firewall auditing, and deterministic digests.

use ef_design_workbench::{LintSeverity, MergedDesignSet, SpoilerPolicy, fnv1a_64};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::boss_engine::{BossEncounterState, BossPhaseTransitionEvent};
use crate::catalog::{
    ChapterDefinition, ChapterReward, PlanetaryChapterId, StageBeat, StoryNodeDefinition,
    StoryNodeKind, build_campaign_chapters, merge_all_planetary_packs,
};
use crate::save_state::CampaignSaveState;

/// Errors returned by [`StoryCampaignSession`] and [`CampaignSaveState`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CampaignError {
    /// Merged G58 planetary pack validation or collision check failed.
    #[error(
        "planetary pack merge failed with {collision_count} collision(s) and {error_count} error(s)"
    )]
    PackValidationFailed {
        /// Number of ID/slot collisions detected.
        collision_count: usize,
        /// Total blocking validation errors reported.
        error_count: usize,
    },
    /// Required planetary `DesignPack` was missing from the merged slice.
    #[error("missing planetary design pack `{pack_id}`")]
    MissingPack {
        /// Missing pack identifier.
        pack_id: String,
    },
    /// Required boss `EncounterBlueprint` was missing from its owning pack.
    #[error("missing boss encounter `{encounter_id}`")]
    MissingEncounter {
        /// Missing encounter identifier.
        encounter_id: String,
    },
    /// Required reward `PreconBlueprint` was missing from its owning pack.
    #[error("missing reward precon `{precon_id}`")]
    MissingPrecon {
        /// Missing precon identifier.
        precon_id: String,
    },
    /// Requested story node ID does not exist in the campaign catalog.
    #[error("unknown story node `{node_id}`")]
    UnknownNode {
        /// Invalid node identifier.
        node_id: String,
    },
    /// Player attempted to enter a chapter before clearing its predecessor.
    #[error("chapter {chapter_number} is locked until its prerequisite chapter is cleared")]
    ChapterLocked {
        /// 1-based locked chapter number.
        chapter_number: u8,
    },
    /// Player attempted to skip ahead inside an uncleared chapter.
    #[error("story node `{node_id}` is locked until earlier nodes in the chapter are cleared")]
    NodeLocked {
        /// Locked node identifier.
        node_id: String,
    },
    /// Action required an active story node, but none is currently started.
    #[error("no active story node in session")]
    NoActiveNode,
    /// Action required an active boss encounter.
    #[error("current node `{node_id}` is not an active boss encounter")]
    NoActiveBoss {
        /// Current active node identifier.
        node_id: String,
    },
    /// Player tried to finish a boss node as a non-boss node.
    #[error("boss node `{node_id}` must be resolved via resolve_boss_duel")]
    BossNodeRequiresDuelResolution {
        /// Boss node identifier.
        node_id: String,
    },
    /// Player tried to claim victory before reducing the boss to 0 HP.
    #[error("cannot claim victory while boss still has {remaining_hp} HP")]
    BossStillStanding {
        /// Boss HP left.
        remaining_hp: u32,
    },
    /// Save-state schema or JSON validation failed.
    #[error("invalid campaign save state: {0}")]
    InvalidSave(String),
    /// Save-state FNV-1a checksum did not match its payload.
    #[error("campaign save checksum mismatch: expected {expected:#018x}, got {actual:#018x}")]
    ChecksumMismatch {
        /// Recomputed expected digest.
        expected: u64,
        /// Stored digest in payload.
        actual: u64,
    },
}

/// Outcome recorded when finishing a boss duel encounter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DuelOutcome {
    /// Player reduced the boss to 0 HP and won the encounter.
    Victory,
    /// Player retreated or lost the duel; progression does not advance.
    Defeat,
}

/// Finding emitted by [`StoryCampaignSession::lint_campaign_text`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampaignLintFinding {
    /// Blocking error or advisory warning.
    pub severity: LintSeverity,
    /// Stable lint rule code.
    pub code: String,
    /// Owning beat/node/chapter identifier.
    pub entity_id: String,
    /// Diagnostic explanation.
    pub message: String,
}

/// Read-only chapter-select card snapshot for UI menus.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterSelectEntry {
    /// Canonical chapter ID.
    pub chapter_id: PlanetaryChapterId,
    /// 1-based chapter number (`1..=6`).
    pub chapter_number: u8,
    /// Display title.
    pub title: String,
    /// Boss name.
    pub boss_name: String,
    /// Set code of the backing `DesignPack`.
    pub set_code: String,
    /// Progression availability (`locked`, `available`, `cleared_replayable`).
    pub access_state: ChapterAccessState,
    /// Total times cleared (including replays).
    pub clear_count: u32,
    /// Best (lowest) boss victory turn count, if cleared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub best_turns: Option<u32>,
    /// Number of boss phases in this chapter.
    pub phase_count: usize,
    /// Number of story nodes in this chapter (`3`).
    pub node_count: usize,
    /// Commander precon ID unlocked on first clear.
    pub reward_precon_id: String,
}

/// Explicit chapter availability state (avoids excessive booleans in UI structs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChapterAccessState {
    /// Prerequisite chapter has not yet been cleared.
    Locked,
    /// Ready to play for the first time.
    Available,
    /// Cleared at least once and open for replay.
    ClearedReplayable,
}

/// Read-only snapshot of an active boss encounter for HUD and 3D stage rendering.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveEncounterView {
    /// Encounter identifier.
    pub encounter_id: String,
    /// Boss display name.
    pub boss_name: String,
    /// Current HP.
    pub current_hp: u32,
    /// Maximum HP.
    pub max_hp: u32,
    /// Remaining HP in basis points (`0..=10_000`).
    pub hp_bps: u32,
    /// Active 1-based phase number.
    pub active_phase_number: u8,
    /// Total phase count for this boss.
    pub total_phases: usize,
    /// Active emblem label.
    pub active_emblem: String,
    /// Active modifier summary.
    pub active_modifier: String,
    /// Currently playing HOYO-MiX OST stem ID.
    pub active_music_stem_cue: String,
    /// Active 3D arena cue ID.
    pub arena_cue_id: String,
    /// Turn counter elapsed inside this duel.
    pub turn_count: u32,
    /// `true` once boss HP hits `0`.
    pub defeated: bool,
}

/// Summary returned when completing a briefing, skirmish, or boss duel node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeCompletionSummary {
    /// Completed node ID.
    pub node_id: String,
    /// Owning chapter.
    pub chapter_id: PlanetaryChapterId,
    /// Node category.
    pub kind: StoryNodeKind,
    /// `true` if this was the first time clearing the node.
    pub newly_cleared: bool,
    /// Boss duel outcome, when completing a `BossEncounter` node.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<DuelOutcome>,
    /// First-clear reward granted on initial boss victory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reward_granted: Option<ChapterReward>,
    /// Next chapter unlocked by this victory, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chapter_unlocked: Option<PlanetaryChapterId>,
    /// Updated active music stem cue.
    pub music_stem_cue: String,
}

/// Authoritative single-player HSR Story Campaign duel session.
#[derive(Debug, Clone)]
pub struct StoryCampaignSession {
    merged_set: MergedDesignSet,
    chapters: Vec<ChapterDefinition>,
    save_state: CampaignSaveState,
    active_node_id: Option<String>,
    active_boss: Option<BossEncounterState>,
    active_music_stem_cue: String,
    emitted_beats: Vec<StageBeat>,
    event_seq: u64,
}

impl StoryCampaignSession {
    /// Creates a new campaign session, merging and validating all 6 G58 planetary packs.
    pub fn new(player_id: impl Into<String>) -> Result<Self, CampaignError> {
        let save_state = CampaignSaveState::new_default(player_id)?;
        Self::with_save_state(save_state)
    }

    /// Creates a campaign session hydrated from a verified [`CampaignSaveState`].
    pub fn with_save_state(save_state: CampaignSaveState) -> Result<Self, CampaignError> {
        save_state.verify()?;
        let policy = SpoilerPolicy::default();
        let merged_set = merge_all_planetary_packs(&policy).map_err(|err| {
            CampaignError::PackValidationFailed {
                collision_count: err.collision_count,
                error_count: err
                    .report
                    .issues
                    .iter()
                    .filter(|i| i.severity == LintSeverity::Error)
                    .count(),
            }
        })?;
        if !merged_set.report.is_valid {
            let error_count = merged_set
                .report
                .issues
                .iter()
                .filter(|i| i.severity == LintSeverity::Error)
                .count();
            return Err(CampaignError::PackValidationFailed {
                collision_count: 0,
                error_count,
            });
        }

        let packs = crate::catalog::all_planetary_packs();
        let chapters = build_campaign_chapters(&packs)?;
        let initial_stem = chapters
            .first()
            .and_then(|c| c.nodes.first())
            .map(|n| n.music_stem_cue.clone())
            .unwrap_or_default();

        Ok(Self {
            merged_set,
            chapters,
            save_state,
            active_node_id: None,
            active_boss: None,
            active_music_stem_cue: initial_stem,
            emitted_beats: Vec::new(),
            event_seq: 0,
        })
    }

    /// Returns the validated merged set across all 6 G58 planetary packs.
    #[must_use]
    pub const fn merged_design_set(&self) -> &MergedDesignSet {
        &self.merged_set
    }

    /// Returns all 6 playable planetary chapter definitions.
    #[must_use]
    pub fn chapters(&self) -> &[ChapterDefinition] {
        &self.chapters
    }

    /// Returns the current checksummed [`CampaignSaveState`].
    #[must_use]
    pub const fn save_state(&self) -> &CampaignSaveState {
        &self.save_state
    }

    /// Returns the currently active HOYO-MiX music stem cue.
    #[must_use]
    pub fn active_music_stem_cue(&self) -> &str {
        &self.active_music_stem_cue
    }

    /// Returns all dialogue/stage beats emitted during this session.
    #[must_use]
    pub fn emitted_beats(&self) -> &[StageBeat] {
        &self.emitted_beats
    }

    /// Returns the monotonic event sequence counter.
    #[must_use]
    pub const fn event_seq(&self) -> u64 {
        self.event_seq
    }

    /// Returns `true` if `chapter` is unlocked for play or replay.
    #[must_use]
    pub const fn is_chapter_unlocked(&self, chapter: PlanetaryChapterId) -> bool {
        match chapter.previous() {
            None => true,
            Some(prev) => self.save_state.is_chapter_cleared(prev),
        }
    }

    /// Returns deterministic chapter-select menu entries for all 6 planetary chapters.
    #[must_use]
    pub fn chapter_select(&self) -> Vec<ChapterSelectEntry> {
        self.chapters
            .iter()
            .map(|ch| {
                let slug = ch.chapter_id.slug();
                let access_state = if self.save_state.is_chapter_cleared(ch.chapter_id) {
                    ChapterAccessState::ClearedReplayable
                } else if self.is_chapter_unlocked(ch.chapter_id) {
                    ChapterAccessState::Available
                } else {
                    ChapterAccessState::Locked
                };
                ChapterSelectEntry {
                    chapter_id: ch.chapter_id,
                    chapter_number: ch.chapter_id.chapter_number(),
                    title: ch.title.clone(),
                    boss_name: ch.boss_name.clone(),
                    set_code: ch.set_code.clone(),
                    access_state,
                    clear_count: self
                        .save_state
                        .chapter_clear_counts
                        .get(slug)
                        .copied()
                        .unwrap_or(0),
                    best_turns: self.save_state.chapter_best_turns.get(slug).copied(),
                    phase_count: ch.boss_phases.len(),
                    node_count: ch.nodes.len(),
                    reward_precon_id: ch.reward.precon_id.clone(),
                }
            })
            .collect()
    }

    /// Returns a read-only snapshot of the active boss encounter, if one is in progress.
    #[must_use]
    pub fn active_encounter_view(&self) -> Option<ActiveEncounterView> {
        self.active_boss.as_ref().map(|boss| ActiveEncounterView {
            encounter_id: boss.encounter_id.clone(),
            boss_name: boss.boss_name.clone(),
            current_hp: boss.current_hp,
            max_hp: boss.max_hp,
            hp_bps: boss.hp_bps(),
            active_phase_number: boss.active_phase_number,
            total_phases: boss.phases.len(),
            active_emblem: boss.active_emblem.clone(),
            active_modifier: boss.active_modifier.clone(),
            active_music_stem_cue: boss.active_music_stem_cue.clone(),
            arena_cue_id: boss.arena_cue_id.clone(),
            turn_count: boss.turn_count,
            defeated: boss.defeated,
        })
    }

    /// Mutable access to the active boss state for turn/heal choreography.
    pub fn active_boss_mut(&mut self) -> Option<&mut BossEncounterState> {
        self.active_boss.as_mut()
    }

    /// Starts a story node by ID, enforcing chapter and sequential-node progression gates.
    /// Returns the node's pre-duel briefing / stage beats.
    pub fn start_node(&mut self, node_id: &str) -> Result<Vec<StageBeat>, CampaignError> {
        let (chapter_id, node_id_owned, node_stem, beats, boss_state) = {
            let (chapter, node) = self.find_node(node_id)?;
            if !self.is_chapter_unlocked(chapter.chapter_id) {
                return Err(CampaignError::ChapterLocked {
                    chapter_number: chapter.chapter_id.chapter_number(),
                });
            }

            // Within an uncleared chapter, nodes unlock sequentially (`0 -> 1 -> 2`).
            let chapter_already_cleared = self.save_state.is_chapter_cleared(chapter.chapter_id);
            if !chapter_already_cleared && node.node_index > 0 {
                let prev = &chapter.nodes[(node.node_index - 1) as usize];
                if !self.save_state.cleared_node_ids.contains(&prev.node_id) {
                    return Err(CampaignError::NodeLocked {
                        node_id: node.node_id.clone(),
                    });
                }
            }

            let boss_state = if node.kind == StoryNodeKind::BossEncounter {
                Some(BossEncounterState::new(chapter))
            } else {
                None
            };
            (
                chapter.chapter_id,
                node.node_id.clone(),
                node.music_stem_cue.clone(),
                node.briefing_beats.clone(),
                boss_state,
            )
        };

        self.active_node_id = Some(node_id_owned);
        self.active_music_stem_cue = node_stem;
        if self.save_state.active_chapter != chapter_id {
            self.save_state.active_chapter = chapter_id;
            let _ = self.save_state.reseal()?;
        }
        self.emitted_beats.extend(beats.iter().cloned());
        self.event_seq = self.event_seq.saturating_add(1);
        self.active_boss = boss_state;

        Ok(beats)
    }

    /// Convenience helper to replay a previously cleared chapter directly at its boss node.
    pub fn replay_chapter(
        &mut self,
        chapter_id: PlanetaryChapterId,
    ) -> Result<Vec<StageBeat>, CampaignError> {
        if !self.is_chapter_unlocked(chapter_id) {
            return Err(CampaignError::ChapterLocked {
                chapter_number: chapter_id.chapter_number(),
            });
        }
        let boss_node_id = self
            .chapters
            .iter()
            .find(|c| c.chapter_id == chapter_id)
            .and_then(|c| {
                c.nodes
                    .iter()
                    .find(|n| n.kind == StoryNodeKind::BossEncounter)
            })
            .map(|n| n.node_id.clone())
            .ok_or_else(|| CampaignError::MissingEncounter {
                encounter_id: chapter_id.encounter_id().to_owned(),
            })?;
        self.start_node(&boss_node_id)
    }

    /// Applies damage to the active boss and triggers any crossed phase transitions.
    pub fn deal_boss_damage(
        &mut self,
        damage: u32,
    ) -> Result<Vec<BossPhaseTransitionEvent>, CampaignError> {
        let node_id = self
            .active_node_id
            .clone()
            .ok_or(CampaignError::NoActiveNode)?;
        let boss = self
            .active_boss
            .as_mut()
            .ok_or(CampaignError::NoActiveBoss { node_id })?;

        let transitions = boss.apply_damage(damage);
        if let Some(last) = transitions.last() {
            self.active_music_stem_cue = last.new_music_stem_cue.clone();
        }
        for evt in &transitions {
            self.emitted_beats.push(evt.dialogue_beat.clone());
            self.event_seq = self.event_seq.saturating_add(1);
        }
        Ok(transitions)
    }

    /// Completes the active `Briefing` or `Skirmish` node and persists progression.
    pub fn complete_current_non_boss_node(
        &mut self,
    ) -> Result<NodeCompletionSummary, CampaignError> {
        let node_id = self
            .active_node_id
            .clone()
            .ok_or(CampaignError::NoActiveNode)?;
        let (chapter_id, kind, stem) = {
            let (ch, node) = self.find_node(&node_id)?;
            if node.kind == StoryNodeKind::BossEncounter {
                return Err(CampaignError::BossNodeRequiresDuelResolution { node_id });
            }
            (ch.chapter_id, node.kind, node.music_stem_cue.clone())
        };

        let newly_cleared = self.save_state.cleared_node_ids.insert(node_id.clone());
        if newly_cleared {
            self.save_state.revision = self.save_state.revision.saturating_add(1);
        }
        let _ = self.save_state.reseal()?;
        self.active_node_id = None;
        self.event_seq = self.event_seq.saturating_add(1);

        Ok(NodeCompletionSummary {
            node_id,
            chapter_id,
            kind,
            newly_cleared,
            outcome: None,
            reward_granted: None,
            chapter_unlocked: None,
            music_stem_cue: stem,
        })
    }

    /// Resolves the active multi-phase boss duel as Victory or Defeat.
    ///
    /// First-time victories grant the chapter's Commander precon, signature cards,
    /// bonus relic, cosmetic card back, and Cosmic Fragments, flip the chapter's
    /// `campaign_clear_bitset` bit, and unlock the next planetary chapter.
    pub fn resolve_boss_duel(
        &mut self,
        outcome: DuelOutcome,
    ) -> Result<NodeCompletionSummary, CampaignError> {
        let node_id = self
            .active_node_id
            .clone()
            .ok_or(CampaignError::NoActiveNode)?;
        let (chapter_id, reward, stem) = {
            let (ch, node) = self.find_node(&node_id)?;
            if node.kind != StoryNodeKind::BossEncounter {
                return Err(CampaignError::NoActiveBoss { node_id });
            }
            (ch.chapter_id, ch.reward.clone(), ch.arena_cue_id.clone())
        };
        let _ = stem;
        let boss_snapshot = self
            .active_boss
            .take()
            .ok_or_else(|| CampaignError::NoActiveBoss {
                node_id: node_id.clone(),
            })?;

        if outcome == DuelOutcome::Victory && !boss_snapshot.defeated {
            let remaining_hp = boss_snapshot.current_hp;
            self.active_boss = Some(boss_snapshot);
            return Err(CampaignError::BossStillStanding { remaining_hp });
        }

        let music_stem_cue = boss_snapshot.active_music_stem_cue.clone();
        self.active_node_id = None;
        self.event_seq = self.event_seq.saturating_add(1);

        if outcome == DuelOutcome::Defeat {
            return Ok(NodeCompletionSummary {
                node_id,
                chapter_id,
                kind: StoryNodeKind::BossEncounter,
                newly_cleared: false,
                outcome: Some(DuelOutcome::Defeat),
                reward_granted: None,
                chapter_unlocked: None,
                music_stem_cue,
            });
        }

        let slug = chapter_id.slug().to_owned();
        let newly_cleared = !self.save_state.is_chapter_cleared(chapter_id);
        self.save_state.cleared_node_ids.insert(node_id.clone());
        self.save_state.mark_chapter_cleared(chapter_id);
        let clear_count = self
            .save_state
            .chapter_clear_counts
            .entry(slug.clone())
            .or_insert(0);
        *clear_count = clear_count.saturating_add(1);

        let turns = boss_snapshot.turn_count.max(1);
        self.save_state
            .chapter_best_turns
            .entry(slug)
            .and_modify(|best| {
                if turns < *best {
                    *best = turns;
                }
            })
            .or_insert(turns);

        let (reward_granted, chapter_unlocked) = if newly_cleared {
            self.save_state
                .unlocked_decks
                .insert(reward.precon_id.clone());
            for cid in &reward.signature_card_ids {
                self.save_state.unlocked_card_ids.insert(cid.clone());
            }
            if let Some(relic_id) = &reward.bonus_relic_id {
                self.save_state.unlocked_relic_ids.insert(relic_id.clone());
            }
            self.save_state
                .unlocked_cosmetics
                .insert(reward.unlock_cosmetic_id.clone());
            self.save_state.cosmic_fragments = self
                .save_state
                .cosmic_fragments
                .saturating_add(reward.cosmic_fragments);
            (Some(reward), chapter_id.next())
        } else {
            (None, None)
        };

        self.save_state.revision = self.save_state.revision.saturating_add(1);
        let _ = self.save_state.reseal()?;

        Ok(NodeCompletionSummary {
            node_id,
            chapter_id,
            kind: StoryNodeKind::BossEncounter,
            newly_cleared,
            outcome: Some(DuelOutcome::Victory),
            reward_granted,
            chapter_unlocked,
            music_stem_cue,
        })
    }

    /// Audits every chapter title, node briefing, boss phase script, and stage beat
    /// against clean-room hygiene and the late-arc spoiler firewall.
    #[must_use]
    pub fn lint_campaign_text(&self, policy: &SpoilerPolicy) -> Vec<CampaignLintFinding> {
        let mut findings = Vec::new();
        let clean_needles = if policy.enforce_clean_room {
            clean_room_needles()
        } else {
            Vec::new()
        };
        let spoiler_needles = if policy.max_allowed_book > 0 && policy.max_allowed_book < 5 {
            late_arc_spoiler_needles()
        } else {
            Vec::new()
        };
        let custom_needles: Vec<String> = policy
            .custom_blocked_terms
            .iter()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();

        let check_text = |entity_id: &str, text: &str, findings: &mut Vec<CampaignLintFinding>| {
            let lower: String = text
                .chars()
                .filter(|c| {
                    !matches!(
                        *c,
                        '\u{00AD}'
                            | '\u{061C}'
                            | '\u{180E}'
                            | '\u{200B}'..='\u{200F}'
                            | '\u{202A}'..='\u{202E}'
                            | '\u{2060}'..='\u{2069}'
                            | '\u{FEFF}'
                    )
                })
                .flat_map(char::to_lowercase)
                .collect();
            for needle in &clean_needles {
                if lower.contains(needle) {
                    findings.push(CampaignLintFinding {
                        severity: LintSeverity::Error,
                        code: "clean_room_violation".to_owned(),
                        entity_id: entity_id.to_owned(),
                        message: "campaign text contains a forbidden clean-room token".to_owned(),
                    });
                    break;
                }
            }
            for needle in &spoiler_needles {
                if lower.contains(needle) {
                    findings.push(CampaignLintFinding {
                        severity: LintSeverity::Error,
                        code: "spoiler_firewall_leak".to_owned(),
                        entity_id: entity_id.to_owned(),
                        message: format!(
                            "campaign text leaks a late-arc spoiler term under book gate <= {}",
                            policy.max_allowed_book
                        ),
                    });
                    break;
                }
            }
            for needle in &custom_needles {
                if lower.contains(needle) {
                    findings.push(CampaignLintFinding {
                        severity: LintSeverity::Error,
                        code: "custom_spoiler_blocked".to_owned(),
                        entity_id: entity_id.to_owned(),
                        message: format!("campaign text contains blocked term `{needle}`"),
                    });
                }
            }
        };

        for ch in &self.chapters {
            check_text(&ch.encounter_id, &ch.title, &mut findings);
            check_text(&ch.encounter_id, &ch.boss_name, &mut findings);
            check_text(&ch.encounter_id, &ch.arena_cue_id, &mut findings);
            for emblem in &ch.starting_emblems {
                check_text(&ch.encounter_id, emblem, &mut findings);
            }
            for node in &ch.nodes {
                check_text(&node.node_id, &node.title, &mut findings);
                check_text(&node.node_id, &node.objective, &mut findings);
                for beat in &node.briefing_beats {
                    check_text(&beat.beat_id, &beat.speaker_label, &mut findings);
                    check_text(&beat.beat_id, &beat.line, &mut findings);
                    check_text(&beat.beat_id, &beat.music_stem_cue, &mut findings);
                }
            }
            for phase in &ch.boss_phases {
                check_text(&ch.encounter_id, &phase.title, &mut findings);
                check_text(&ch.encounter_id, &phase.active_emblem, &mut findings);
                check_text(&ch.encounter_id, &phase.modifier_summary, &mut findings);
                check_text(&ch.encounter_id, &phase.music_stem_cue, &mut findings);
                check_text(
                    &phase.dialogue_beat.beat_id,
                    &phase.dialogue_beat.speaker_label,
                    &mut findings,
                );
                check_text(
                    &phase.dialogue_beat.beat_id,
                    &phase.dialogue_beat.line,
                    &mut findings,
                );
            }
        }

        findings
    }

    /// Computes a deterministic FNV-1a 64-bit digest covering the merged pack balance
    /// hash, chapter catalog, and current save-state checksum.
    #[must_use]
    pub fn determinism_digest(&self) -> u64 {
        let mut buf = Vec::with_capacity(256);
        buf.extend_from_slice(
            &self
                .merged_set
                .report
                .balance
                .determinism_hash
                .to_le_bytes(),
        );
        buf.extend_from_slice(&self.save_state.campaign_clear_bitset.to_le_bytes());
        buf.extend_from_slice(&self.save_state.cosmic_fragments.to_le_bytes());
        buf.extend_from_slice(&self.save_state.revision.to_le_bytes());
        for ch in &self.chapters {
            buf.extend_from_slice(ch.pack_id.as_bytes());
            buf.push(ch.chapter_id.chapter_number());
            buf.push(ch.nodes.len() as u8);
            buf.push(ch.boss_phases.len() as u8);
        }
        buf.extend_from_slice(self.active_music_stem_cue.as_bytes());
        fnv1a_64(&buf)
    }

    fn find_node(
        &self,
        node_id: &str,
    ) -> Result<(&ChapterDefinition, &StoryNodeDefinition), CampaignError> {
        for ch in &self.chapters {
            if let Some(node) = ch.nodes.iter().find(|n| n.node_id == node_id) {
                return Ok((ch, node));
            }
        }
        Err(CampaignError::UnknownNode {
            node_id: node_id.to_owned(),
        })
    }
}

fn clean_room_needles() -> Vec<String> {
    vec![
        ["x", "ma", "ge"].concat(),
        ["ty", "ler", "274"].concat(),
        ["/ho", "me/", "lulu", "co"].concat(),
        ["~/", "co", "de"].concat(),
        ["d", "ab", "-"].concat(),
        ["p-", "d", "ab", "-"].concat(),
    ]
}

fn late_arc_spoiler_needles() -> Vec<String> {
    vec![["ni", "hi", "lux"].concat()]
}
