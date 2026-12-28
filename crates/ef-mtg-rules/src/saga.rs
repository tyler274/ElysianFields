//! Saga lore counters, chapter triggers, and CR 704.5s / CR 714.4 sacrifice SBAs (CR 714).
//!
//! Reference rules:
//! - CR 714.2b: A chapter ability triggers when the number of lore counters on the Saga goes
//!   from strictly less than its chapter number to greater than or equal to its chapter number.
//! - CR 714.3a: A Saga enters the battlefield with a lore counter on it.
//! - CR 714.3b: As a player's precombat main phase begins, that player puts a lore counter on
//!   each Saga they control (turn-based action).
//! - CR 714.3 / CR 702.155: A Saga with Read Ahead may enter with `1..=final_chapter` lore
//!   counters, triggering only the chosen chapter and skipping earlier chapters.
//! - CR 704.5s / CR 714.4: Once lore counters meet or exceed the final chapter number and no
//!   chapter ability sourced by the Saga remains on the stack, its controller sacrifices it.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ids::{ObjectId, PlayerId};
use crate::state::GameState;
use crate::turn::Phase;

/// Comprehensive Rules citation for final-chapter Saga sacrifice SBA.
pub const RULE_SAGA_SACRIFICE: &str = "CR 704.5s / CR 714.4";

/// Comprehensive Rules citation for Saga Read Ahead initial-chapter entry.
pub const RULE_SAGA_READ_AHEAD: &str = "CR 714.3 / CR 702.155";

/// Typed validation errors for Saga Read Ahead entry (CR 714.3 / CR 702.155).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Error)]
pub enum SagaError {
    /// Saga definition has zero chapters and cannot enter with Read Ahead.
    #[error("saga has zero chapters and cannot select a read ahead chapter")]
    EmptySagaChapters,
    /// Chosen Read Ahead chapter is outside `1..=chapter_count`.
    #[error("read ahead chapter {chosen} is out of range for saga with {chapter_count} chapters")]
    InvalidReadAheadChapter {
        /// Invalid chapter chosen by the controller.
        chosen: u32,
        /// Final chapter numeral printed on the Saga.
        chapter_count: u32,
    },
    /// Read Ahead may only be chosen as the Saga enters with zero existing lore counters.
    #[error("read ahead requires zero existing lore counters, found {current_lore}")]
    AlreadyEntered {
        /// Existing lore counter count on the Saga.
        current_lore: u32,
    },
}

/// Outcome of entering the battlefield with Read Ahead (CR 714.3 / CR 702.155).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadAheadEntryOutcome {
    /// Single chapter trigger emitted for the chosen initial chapter.
    pub triggered: SagaChapterTrigger,
    /// Earlier chapters strictly less than the chosen chapter that were skipped.
    pub skipped_chapters: Vec<u32>,
    /// Comprehensive Rules citation (`"CR 714.3 / CR 702.155"`).
    pub rule: &'static str,
}

/// Emitted chapter trigger produced when lore counters advance on a Saga (CR 714.2b).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SagaChapterTrigger {
    /// Saga permanent object ID.
    pub object_id: ObjectId,
    /// Controller of the Saga when the chapter triggered.
    pub controller: PlayerId,
    /// 1-based chapter numeral triggered.
    pub chapter: u32,
    /// Human-readable label describing the chapter ability.
    pub label: String,
}

/// Authoritative runtime state for a Saga enchantment permanent (CR 714).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SagaState {
    /// Final (highest) chapter numeral printed on this Saga.
    pub chapter_count: u32,
    /// Current number of lore counters on this Saga.
    pub lore_counters: u32,
    /// Queue of triggered chapters waiting to be flushed/processed.
    pub triggered_chapters: Vec<SagaChapterTrigger>,
    /// Whether the final chapter ability (or a chapter triggered at >= `chapter_count`) is on the stack.
    pub final_chapter_on_stack: bool,
    /// Optional per-chapter labels keyed by 1-based chapter numeral.
    pub chapter_labels: BTreeMap<u32, String>,
}

impl SagaState {
    /// Creates a new Saga with `chapter_count` chapters and optional chapter labels.
    #[must_use]
    pub fn new(
        chapter_count: u32,
        chapter_labels: impl IntoIterator<Item = (u32, impl Into<String>)>,
    ) -> Self {
        let mut labels = BTreeMap::new();
        for (chapter, label) in chapter_labels {
            let _ = labels.insert(chapter, label.into());
        }
        Self {
            chapter_count,
            lore_counters: 0,
            triggered_chapters: Vec::new(),
            final_chapter_on_stack: false,
            chapter_labels: labels,
        }
    }

    /// Creates a new Saga with default `"Chapter {n}"` labels.
    #[must_use]
    pub fn with_chapters(chapter_count: u32) -> Self {
        Self::new(
            chapter_count,
            (1..=chapter_count).map(|c| (c, format!("Chapter {c}"))),
        )
    }

    /// Returns the human-readable label for `chapter` (defaults to `"Chapter {chapter}"`).
    #[must_use]
    pub fn chapter_label(&self, chapter: u32) -> String {
        self.chapter_labels
            .get(&chapter)
            .cloned()
            .unwrap_or_else(|| format!("Chapter {chapter}"))
    }

    /// Advances lore counters by `amount`, queueing newly triggered chapters in ascending order.
    ///
    /// Sets `final_chapter_on_stack = true` whenever the final chapter triggers (CR 714.4).
    pub fn advance_lore(
        &mut self,
        object_id: ObjectId,
        controller: PlayerId,
        amount: u32,
    ) -> Vec<SagaChapterTrigger> {
        if amount == 0 {
            return Vec::new();
        }
        let previous = self.lore_counters;
        let next = previous.saturating_add(amount);
        self.lore_counters = next;

        let mut newly_triggered = Vec::new();
        for chapter in 1..=self.chapter_count {
            if previous < chapter && next >= chapter {
                let trigger = SagaChapterTrigger {
                    object_id,
                    controller,
                    chapter,
                    label: self.chapter_label(chapter),
                };
                if chapter >= self.chapter_count {
                    self.final_chapter_on_stack = true;
                }
                self.triggered_chapters.push(trigger.clone());
                newly_triggered.push(trigger);
            }
        }
        newly_triggered
    }

    /// Adds one lore counter as the Saga enters the battlefield (CR 714.3a).
    pub fn advance_on_etb(
        &mut self,
        object_id: ObjectId,
        controller: PlayerId,
    ) -> Vec<SagaChapterTrigger> {
        self.advance_lore(object_id, controller, 1)
    }

    /// Enters the battlefield using Read Ahead (CR 714.3 / CR 702.155), placing
    /// `initial_chapter` lore counters (`1..=chapter_count`), triggering only that
    /// chapter, and skipping earlier chapters `1..initial_chapter`.
    ///
    /// Sets `final_chapter_on_stack = true` when `initial_chapter == chapter_count`
    /// so CR 704.5s / CR 714.4 will not sacrifice the Saga before that final chapter
    /// leaves the stack.
    pub fn enter_with_read_ahead(
        &mut self,
        object_id: ObjectId,
        controller: PlayerId,
        initial_chapter: u32,
    ) -> Result<ReadAheadEntryOutcome, SagaError> {
        if self.chapter_count == 0 {
            return Err(SagaError::EmptySagaChapters);
        }
        if self.lore_counters > 0 {
            return Err(SagaError::AlreadyEntered {
                current_lore: self.lore_counters,
            });
        }
        if initial_chapter == 0 || initial_chapter > self.chapter_count {
            return Err(SagaError::InvalidReadAheadChapter {
                chosen: initial_chapter,
                chapter_count: self.chapter_count,
            });
        }

        self.lore_counters = initial_chapter;
        let triggered = SagaChapterTrigger {
            object_id,
            controller,
            chapter: initial_chapter,
            label: self.chapter_label(initial_chapter),
        };
        if initial_chapter == self.chapter_count {
            self.final_chapter_on_stack = true;
        }
        self.triggered_chapters.push(triggered.clone());
        let skipped_chapters = (1..initial_chapter).collect();

        Ok(ReadAheadEntryOutcome {
            triggered,
            skipped_chapters,
            rule: RULE_SAGA_READ_AHEAD,
        })
    }

    /// Adds one lore counter as the controller's precombat main phase begins (CR 714.3b).
    ///
    /// Returns an empty list for any phase other than [`Phase::PrecombatMain`].
    pub fn advance_on_precombat_main(
        &mut self,
        object_id: ObjectId,
        controller: PlayerId,
        phase: Phase,
    ) -> Vec<SagaChapterTrigger> {
        if phase != Phase::PrecombatMain {
            return Vec::new();
        }
        self.advance_lore(object_id, controller, 1)
    }

    /// Drains and returns all queued chapter triggers in FIFO/ascending order.
    pub fn drain_triggered_chapters(&mut self) -> Vec<SagaChapterTrigger> {
        std::mem::take(&mut self.triggered_chapters)
    }

    /// Marks the final chapter ability as having left the stack (resolved or countered).
    pub const fn mark_final_chapter_resolved(&mut self) {
        self.final_chapter_on_stack = false;
    }

    /// Returns `true` when CR 704.5s / CR 714.4 requires sacrificing this Saga.
    ///
    /// Never sacrifices while `final_chapter_on_stack` is `true`.
    #[must_use]
    pub const fn should_sacrifice_sba(&self) -> bool {
        self.chapter_count > 0
            && self.lore_counters >= self.chapter_count
            && !self.final_chapter_on_stack
    }
}

/// State-based action emitted when a finished Saga must be sacrificed (CR 704.5s / CR 714.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SagaSacrificeSba {
    /// Saga permanent object ID to sacrifice.
    pub object_id: ObjectId,
    /// Controller required to sacrifice the Saga.
    pub controller: PlayerId,
    /// Final chapter numeral of the Saga.
    pub chapter_count: u32,
    /// Current lore counters on the Saga.
    pub lore_counters: u32,
    /// Comprehensive Rules citation (`"CR 704.5s / CR 714.4"`).
    pub rule: &'static str,
}

/// Checks Sagas for CR 704.5s / CR 714.4 sacrifice readiness.
#[must_use]
pub fn check_saga_sacrifice_sbas<'a>(
    sagas: impl IntoIterator<Item = (ObjectId, PlayerId, &'a SagaState)>,
) -> Vec<SagaSacrificeSba> {
    sagas
        .into_iter()
        .filter(|(_, _, saga)| saga.should_sacrifice_sba())
        .map(|(object_id, controller, saga)| SagaSacrificeSba {
            object_id,
            controller,
            chapter_count: saga.chapter_count,
            lore_counters: saga.lore_counters,
            rule: RULE_SAGA_SACRIFICE,
        })
        .collect()
}

/// Applies CR 704.5s / CR 714.4 sacrifice SBAs to a [`GameState`], moving each finished Saga
/// from the battlefield into its owner's graveyard. Returns sacrificed object IDs.
pub fn apply_saga_sacrifice_sbas(
    state: &mut GameState,
    sbas: &[SagaSacrificeSba],
) -> Vec<ObjectId> {
    let mut moved = Vec::new();
    for sba in sbas {
        if state.permanents.contains_key(&sba.object_id) {
            state.move_permanent_to_owner_graveyard(sba.object_id);
            moved.push(sba.object_id);
        }
    }
    moved
}
