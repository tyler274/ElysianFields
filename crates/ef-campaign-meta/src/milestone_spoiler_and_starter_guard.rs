#![forbid(unsafe_code)]
//! Monotone HSR campaign milestone progression guard, pure-ASCII Book 1-4B
//! Spoiler Firewall gating for chapter metadata and unlock summaries, and
//! unloseable starter-deck floor / append-only permanent learned GemCAD/Intaglio
//! design enforcement.
//!
//! Pure-Rust, deterministic, `serde`-serializable, `wasm32`-clean, and zero-Bevy.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::lapidary_save_migration::merge_learned_design_mask;
use crate::progression::WorldArc;

/// First campaign book index where gated v4.x entity aliases are permitted.
///
/// Books 1 through 4B map to `0..=4` (strictly blocked); Book 5A+ maps to `>= 5`.
pub const CAMPAIGN_BOOK_5A_UNLOCK_INDEX: u8 = 5;

/// Deterministic pure-ASCII replacement marker for scrubbed chapter summaries.
pub const CAMPAIGN_SPOILER_MARKER: &str = "[REDACTED_SPOILER]";

/// Default hard ceiling on shard rewards granted by a single milestone node.
pub const MAX_REWARD_GRANT_PER_MILESTONE: u64 = 10_000;

/// Errors emitted by milestone DAG, spoiler-firewall, and starter/design guards.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MilestoneGuardError {
    /// Milestone DAG contained zero nodes.
    #[error("campaign milestone DAG must not be empty")]
    EmptyMilestoneDag,
    /// Two milestone nodes shared the same identifier.
    #[error("duplicate campaign milestone id '{milestone_id}'")]
    DuplicateMilestone {
        /// Colliding milestone identifier.
        milestone_id: String,
    },
    /// Referenced milestone identifier does not exist in the DAG.
    #[error("unknown campaign milestone id '{milestone_id}'")]
    UnknownMilestone {
        /// Missing milestone identifier.
        milestone_id: String,
    },
    /// Node referenced a prerequisite ID not present in the DAG.
    #[error("milestone '{milestone_id}' references unknown prerequisite '{prereq_id}'")]
    UnknownPrerequisite {
        /// Dependent milestone identifier.
        milestone_id: String,
        /// Missing prerequisite identifier.
        prereq_id: String,
    },
    /// Prerequisite graph contains a directed cycle.
    #[error("cycle detected in campaign milestone DAG at '{milestone_id}'")]
    CycleDetected {
        /// Node participating in or blocked by the cycle.
        milestone_id: String,
    },
    /// Required prerequisite milestone has not yet been completed.
    #[error("milestone '{milestone_id}' locked; incomplete prerequisite '{prereq_id}'")]
    PrerequisiteIncomplete {
        /// Target milestone identifier.
        milestone_id: String,
        /// Missing prerequisite identifier.
        prereq_id: String,
    },
    /// Attempted transition would regress the campaign book index.
    #[error("campaign chapter regression blocked: current_book={current_book}, next={next_book}")]
    ChapterRegression {
        /// Highest book index already reached.
        current_book: u8,
        /// Attempted regressive book index.
        next_book: u8,
    },
    /// Milestone reward exceeded the configured per-step cap.
    #[error("milestone reward {grant} exceeds max_grant {max_grant}")]
    RewardCapExceeded {
        /// Requested shard reward.
        grant: u64,
        /// Configured hard ceiling.
        max_grant: u64,
    },
    /// Chapter metadata or unlock summary tripped the Book 1-4B Spoiler Firewall.
    ///
    /// Deliberately avoids echoing the gated term.
    #[error("chapter metadata blocked by spoiler firewall (book_index={book_index})")]
    SpoilerBlocked {
        /// Active gated book index (`0..=4`).
        book_index: u8,
    },
    /// Attempted update would drop starter decks below the unloseable floor.
    #[error("starter deck floor violated: required>={required}, attempted={attempted}")]
    StarterFloorViolation {
        /// Minimum starter deck count that must remain owned.
        required: u32,
        /// Attempted post-update starter deck count.
        attempted: u32,
    },
    /// Attempted update would clear at least one permanent learned design bit.
    #[error(
        "permanent learned design registry cannot shrink (before={before:#018x}, after={after:#018x})"
    )]
    DesignShrinkViolation {
        /// Existing bitset mask.
        before: u64,
        /// Rejected bitset mask missing at least one existing bit.
        after: u64,
    },
}

/// Single milestone node inside a validated campaign progression DAG.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MilestoneNode {
    /// Stable unique milestone identifier.
    pub milestone_id: String,
    /// Planetary arc containing this milestone.
    pub world: WorldArc,
    /// Zero-based book index (`0..=4` strictly spoiler-gated; `>= 5` unlocked).
    pub book_index: u8,
    /// Prerequisite milestone identifiers that must be completed first.
    pub prerequisites: Vec<String>,
    /// Bounded shard reward granted once upon completion.
    pub reward_shards: u64,
    /// Reader-facing chapter or unlock summary subject to Spoiler Firewall gating.
    pub summary_text: String,
}

/// Validated progression state enforcing monotone books, starter floor, and
/// append-only permanent learned GemCAD/Intaglio designs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampaignMilestoneState {
    /// Highest book index ever reached (monotone non-decreasing).
    pub highest_book_index: u8,
    /// Set of completed milestone IDs (append-only).
    pub completed_ids: BTreeSet<String>,
    /// Current owned starter deck count (`>= min_starter_floor`).
    pub starter_deck_count: u32,
    /// Unloseable starter deck floor (`>= 1`).
    pub min_starter_floor: u32,
    /// Append-only bitset of permanent learned GemCAD/Intaglio designs.
    pub learned_design_mask: u64,
    /// Cumulative bounded milestone shard rewards granted.
    pub total_rewards_granted: u64,
}

impl CampaignMilestoneState {
    /// Initializes a new progression state enforcing `min_starter_floor >= 1`.
    #[must_use]
    pub fn new(initial_starter_decks: u32, min_starter_floor: u32) -> Self {
        let floor = if min_starter_floor == 0 {
            1
        } else {
            min_starter_floor
        };
        let starters = if initial_starter_decks < floor {
            floor
        } else {
            initial_starter_decks
        };
        Self {
            highest_book_index: 0,
            completed_ids: BTreeSet::new(),
            starter_deck_count: starters,
            min_starter_floor: floor,
            learned_design_mask: 0,
            total_rewards_granted: 0,
        }
    }

    /// Attempts to advance a single milestone after verifying DAG integrity,
    /// monotone book index, completed prerequisites, reward cap, and Book 1-4B
    /// Spoiler Firewall gating on `summary_text`.
    ///
    /// Completing an already-completed milestone is idempotent and grants `0` shards.
    pub fn advance_milestone(
        &mut self,
        dag: &[MilestoneNode],
        milestone_id: &str,
        max_reward_per_step: u64,
    ) -> Result<u64, MilestoneGuardError> {
        validate_milestone_dag(dag, max_reward_per_step)?;
        let Some(node) = dag.iter().find(|n| n.milestone_id == milestone_id) else {
            return Err(MilestoneGuardError::UnknownMilestone {
                milestone_id: milestone_id.to_owned(),
            });
        };
        if self.completed_ids.contains(milestone_id) {
            return Ok(0);
        }
        if !is_chapter_progression_monotone(self.highest_book_index, node.book_index) {
            return Err(MilestoneGuardError::ChapterRegression {
                current_book: self.highest_book_index,
                next_book: node.book_index,
            });
        }
        for prereq in &node.prerequisites {
            if !self.completed_ids.contains(prereq) {
                return Err(MilestoneGuardError::PrerequisiteIncomplete {
                    milestone_id: node.milestone_id.clone(),
                    prereq_id: prereq.clone(),
                });
            }
        }
        let Some(grant) = bounded_reward_grant(node.reward_shards, max_reward_per_step) else {
            return Err(MilestoneGuardError::RewardCapExceeded {
                grant: node.reward_shards,
                max_grant: max_reward_per_step,
            });
        };
        if chapter_contains_gated_spoiler(&node.summary_text, node.book_index) {
            return Err(MilestoneGuardError::SpoilerBlocked {
                book_index: node.book_index,
            });
        }

        self.highest_book_index = node.book_index;
        let _inserted = self.completed_ids.insert(node.milestone_id.clone());
        self.total_rewards_granted = self.total_rewards_granted.saturating_add(grant);
        Ok(grant)
    }

    /// Applies an append-only learned design acquisition safely.
    pub fn learn_designs(&mut self, incoming_mask: u64) {
        self.learned_design_mask =
            merge_learned_design_mask(self.learned_design_mask, incoming_mask);
    }

    /// Validates and applies a candidate starter-deck count and learned-design mask,
    /// failing closed on any starter-floor drop or learned-design shrinkage.
    pub fn enforce_starter_and_design_update(
        &mut self,
        next_starter_count: u32,
        next_design_mask: u64,
    ) -> Result<(), MilestoneGuardError> {
        if next_starter_count < self.min_starter_floor {
            return Err(MilestoneGuardError::StarterFloorViolation {
                required: self.min_starter_floor,
                attempted: next_starter_count,
            });
        }
        if (next_design_mask & self.learned_design_mask) != self.learned_design_mask {
            return Err(MilestoneGuardError::DesignShrinkViolation {
                before: self.learned_design_mask,
                after: next_design_mask,
            });
        }
        self.starter_deck_count = next_starter_count;
        self.learned_design_mask = next_design_mask;
        Ok(())
    }
}

/// Pure monotone chapter progression predicate shared with Kani proofs.
#[must_use]
pub const fn is_chapter_progression_monotone(current_book: u8, next_book: u8) -> bool {
    next_book >= current_book
}

/// Pure reward cap predicate shared with Kani proofs.
#[must_use]
pub const fn bounded_reward_grant(grant: u64, max_grant: u64) -> Option<u64> {
    if grant <= max_grant {
        Some(grant)
    } else {
        None
    }
}

/// Pure starter-floor and append-only design retention predicate shared with Kani proofs.
#[must_use]
pub const fn is_starter_and_design_safe(
    starters_after: u32,
    min_starter_floor: u32,
    designs_before_mask: u64,
    designs_after_mask: u64,
) -> bool {
    starters_after >= min_starter_floor
        && (designs_after_mask & designs_before_mask) == designs_before_mask
}

/// Validates a campaign milestone DAG for non-emptiness, unique IDs, known
/// prerequisites, bounded reward grants, and acyclicity (deterministic DFS).
pub fn validate_milestone_dag(
    nodes: &[MilestoneNode],
    max_reward_per_step: u64,
) -> Result<(), MilestoneGuardError> {
    if nodes.is_empty() {
        return Err(MilestoneGuardError::EmptyMilestoneDag);
    }

    let mut by_id: BTreeMap<&str, &MilestoneNode> = BTreeMap::new();
    for node in nodes {
        if by_id.contains_key(node.milestone_id.as_str()) {
            return Err(MilestoneGuardError::DuplicateMilestone {
                milestone_id: node.milestone_id.clone(),
            });
        }
        if node.reward_shards > max_reward_per_step {
            return Err(MilestoneGuardError::RewardCapExceeded {
                grant: node.reward_shards,
                max_grant: max_reward_per_step,
            });
        }
        let _prev = by_id.insert(node.milestone_id.as_str(), node);
    }

    for node in nodes {
        for prereq in &node.prerequisites {
            if !by_id.contains_key(prereq.as_str()) {
                return Err(MilestoneGuardError::UnknownPrerequisite {
                    milestone_id: node.milestone_id.clone(),
                    prereq_id: prereq.clone(),
                });
            }
        }
    }

    // 0 = unvisited, 1 = visiting, 2 = visited.
    let mut color: BTreeMap<&str, u8> = BTreeMap::new();
    for node in nodes {
        let id = node.milestone_id.as_str();
        if color.get(id).copied().unwrap_or(0) == 0 {
            dfs_check_cycle(id, &by_id, &mut color)?;
        }
    }
    Ok(())
}

fn dfs_check_cycle<'a>(
    node_id: &'a str,
    by_id: &BTreeMap<&'a str, &'a MilestoneNode>,
    color: &mut BTreeMap<&'a str, u8>,
) -> Result<(), MilestoneGuardError> {
    let _prev = color.insert(node_id, 1);
    if let Some(node) = by_id.get(node_id) {
        for prereq in &node.prerequisites {
            let prereq_id = prereq.as_str();
            let state = color.get(prereq_id).copied().unwrap_or(0);
            if state == 1 {
                return Err(MilestoneGuardError::CycleDetected {
                    milestone_id: prereq_id.to_owned(),
                });
            }
            if state == 0 {
                dfs_check_cycle(prereq_id, by_id, color)?;
            }
        }
    }
    let _prev = color.insert(node_id, 2);
    Ok(())
}

// ---------------------------------------------------------------------------
// Pure-ASCII Book 1-4B Spoiler Firewall scanner (zero extra crate deps)
// ---------------------------------------------------------------------------

fn fold_confusable_ascii(ch: char) -> Option<char> {
    let code = ch as u32;
    if matches!(
        code,
        0x00AD
            | 0x0300..=0x036F
            | 0x061C
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2069
            | 0xFEFF
    ) {
        return None;
    }

    let base = if (0xFF01..=0xFF5E).contains(&code) {
        char::from_u32(code - 0xFEE0).unwrap_or(ch)
    } else {
        ch
    };
    if base.is_ascii() {
        let lower = base.to_ascii_lowercase();
        return match lower {
            'a'..='z' => Some(lower),
            '!' | '|' | '1' => Some('i'),
            '$' | '5' => Some('s'),
            '@' | '4' => Some('a'),
            '0' => Some('o'),
            '3' => Some('e'),
            '7' => Some('t'),
            _ => None,
        };
    }

    let bc = base as u32;
    if (0x1D400..=0x1D6A3).contains(&bc) {
        return Some((b'a' + ((bc - 0x1D400) % 26) as u8) as char);
    }
    if (0x24B6..=0x24CF).contains(&bc) {
        return Some((b'a' + (bc - 0x24B6) as u8) as char);
    }
    if (0x24D0..=0x24E9).contains(&bc) {
        return Some((b'a' + (bc - 0x24D0) as u8) as char);
    }

    match base {
        '\u{0430}' | '\u{0410}' | '\u{03B1}' | '\u{0391}' => Some('a'),
        '\u{0435}' | '\u{0415}' | '\u{03B5}' | '\u{0395}' => Some('e'),
        '\u{0456}' | '\u{0406}' | '\u{03B9}' | '\u{0399}' | '\u{0131}' | '\u{026A}' => Some('i'),
        '\u{043E}' | '\u{041E}' | '\u{03BF}' | '\u{039F}' => Some('o'),
        '\u{043F}' | '\u{041F}' | '\u{03BD}' | '\u{039D}' | '\u{00F1}' | '\u{00D1}' => Some('n'),
        '\u{0445}' | '\u{0425}' | '\u{03C7}' | '\u{03A7}' | '\u{2169}' | '\u{2179}' => Some('x'),
        '\u{04BB}' | '\u{04BA}' | '\u{03B7}' | '\u{0397}' | '\u{029C}' | '\u{210E}' => Some('h'),
        '\u{04CF}' | '\u{04C0}' | '\u{0142}' | '\u{0141}' | '\u{029F}' => Some('l'),
        '\u{0438}' | '\u{0418}' | '\u{03C5}' | '\u{03A5}' | '\u{1D1C}' => Some('u'),
        _ => None,
    }
}

fn collapse_repeats(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev: Option<char> = None;
    for ch in input.chars() {
        if prev != Some(ch) {
            out.push(ch);
            prev = Some(ch);
        }
    }
    out
}

/// Returns `true` if `text` exposes the gated v4.x entity alias while `book_index < 5`.
///
/// Pure-ASCII `\u{...}` confusable normalizer with repeat collapse and bidi override
/// (`U+202E`/`U+2067`) reversed scanning.
#[must_use]
pub fn chapter_contains_gated_spoiler(text: &str, book_index: u8) -> bool {
    if book_index >= CAMPAIGN_BOOK_5A_UNLOCK_INDEX {
        return false;
    }
    let needle = concat!("ni", "hilux");
    let mut key = String::with_capacity(text.len());
    let mut has_bidi = false;
    for ch in text.chars() {
        if matches!(ch as u32, 0x061C | 0x200F | 0x202B | 0x202E | 0x2067) {
            has_bidi = true;
        }
        if let Some(folded) = fold_confusable_ascii(ch) {
            key.push(folded);
        }
    }
    if key.contains(needle) || collapse_repeats(&key).contains(needle) {
        return true;
    }
    if has_bidi {
        let rev: String = key.chars().rev().collect();
        if rev.contains(needle) || collapse_repeats(&rev).contains(needle) {
            return true;
        }
    }
    false
}

/// Scrubs chapter metadata or unlock summary text with [`CAMPAIGN_SPOILER_MARKER`]
/// when gated by Books 1-4B.
#[must_use]
pub fn scrub_chapter_summary(text: &str, book_index: u8) -> (String, bool) {
    if chapter_contains_gated_spoiler(text, book_index) {
        (CAMPAIGN_SPOILER_MARKER.to_owned(), true)
    } else {
        (text.to_owned(), false)
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves milestone progression never regresses book index and reward grants
    /// strictly obey `max_grant`. Unconditional proof (zero escapes).
    #[kani::proof]
    fn prove_milestone_monotone_and_reward_bounded() {
        let current_book: u8 = kani::any();
        let next_book: u8 = kani::any();
        let grant: u64 = kani::any();
        let max_grant: u64 = kani::any();

        let mono = is_chapter_progression_monotone(current_book, next_book);
        assert!(mono == (next_book >= current_book));

        match bounded_reward_grant(grant, max_grant) {
            Some(accepted) => {
                assert!(accepted == grant);
                assert!(accepted <= max_grant);
            }
            None => {
                assert!(grant > max_grant);
            }
        }
    }

    /// Proves starter-deck floor preservation and strictly append-only learned
    /// GemCAD/Intaglio design retention across all symbolic inputs.
    /// Unconditional proof (zero escapes).
    #[kani::proof]
    fn prove_starter_floor_and_append_only_designs() {
        let starters_after: u32 = kani::any();
        let min_floor: u32 = kani::any();
        let before_mask: u64 = kani::any();
        let after_mask: u64 = kani::any();

        let ok = is_starter_and_design_safe(starters_after, min_floor, before_mask, after_mask);
        if ok {
            assert!(starters_after >= min_floor);
            assert!((after_mask & before_mask) == before_mask);
            assert!(after_mask.count_ones() >= before_mask.count_ones());
        } else {
            assert!(starters_after < min_floor || (after_mask & before_mask) != before_mask);
        }
    }
}
