//! Saga lore counters, chapter triggers, and sacrifice SBA (CR 714, CR 704.5s).

use ef_mtg_rules::{ObjectId, Phase, PlayerId};
use serde::{Deserialize, Serialize};

/// Comprehensive Rules citation for final-chapter Saga sacrifice SBA.
pub const RULE_SAGA_SACRIFICE: &str = "CR 704.5s";

/// Definition of one chapter ability on a Saga (CR 714.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SagaChapter {
    /// Chapter numeral threshold (1-based).
    pub chapter: u32,
    /// Human-readable effect label for the chapter trigger.
    pub effect_label: String,
}

/// Authoritative runtime state for a Saga enchantment on the battlefield (CR 714).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SagaState {
    /// Permanent object identifier.
    pub object_id: ObjectId,
    /// Controller of the Saga.
    pub controller: PlayerId,
    /// Current number of lore counters on the Saga.
    pub lore_counters: u32,
    /// Chapter definitions ordered by chapter numeral.
    pub chapters: Vec<SagaChapter>,
    /// Whether this Saga is currently the source of an unresolved chapter ability on the stack.
    pub source_on_stack: bool,
}

impl SagaState {
    /// Returns the highest chapter numeral printed on this Saga (`0` if none).
    #[must_use]
    pub fn max_chapter(&self) -> u32 {
        self.chapters.iter().map(|ch| ch.chapter).max().unwrap_or(0)
    }
}

/// Newly triggered chapter ability produced when lore counters advance (CR 714.2b).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SagaAdvanceTrigger {
    /// Saga permanent object identifier.
    pub object_id: ObjectId,
    /// Controller of the Saga.
    pub controller: PlayerId,
    /// Triggered chapter numeral.
    pub chapter: u32,
    /// Effect label for the triggered chapter.
    pub effect_label: String,
}

/// State-based action emitted when a Saga finishes its final chapter (CR 704.5s).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SagaSbaAction {
    /// CR 704.5s: sacrifice a Saga whose lore counters meet/exceed its final chapter
    /// once none of its chapter abilities remain on the stack.
    Sacrifice {
        /// Saga object identifier.
        object_id: ObjectId,
        /// Controller required to sacrifice the Saga.
        controller: PlayerId,
        /// Final chapter number of the Saga.
        max_chapter: u32,
        /// Rule citation (`CR 704.5s`).
        rule: String,
    },
}

/// Adds `amount` lore counters to a Saga and returns newly triggered chapters in ascending order.
///
/// Per CR 714.2b, each chapter triggers when the lore counter count goes from strictly below
/// its numeral to greater than or equal to its numeral. When any chapter triggers,
/// `state.source_on_stack` is set to `true` until those abilities leave the stack.
pub fn advance_saga_lore(state: &mut SagaState, amount: u32) -> Vec<SagaAdvanceTrigger> {
    if amount == 0 {
        return Vec::new();
    }
    let previous = state.lore_counters;
    let next = previous.saturating_add(amount);
    state.lore_counters = next;

    let mut triggered: Vec<SagaAdvanceTrigger> = state
        .chapters
        .iter()
        .filter(|ch| previous < ch.chapter && next >= ch.chapter)
        .map(|ch| SagaAdvanceTrigger {
            object_id: state.object_id,
            controller: state.controller,
            chapter: ch.chapter,
            effect_label: ch.effect_label.clone(),
        })
        .collect();
    triggered.sort_by_key(|tr| tr.chapter);

    if !triggered.is_empty() {
        state.source_on_stack = true;
    }

    triggered
}

/// Advances a Saga by one lore counter as it enters the battlefield (CR 714.3a).
pub fn advance_saga_on_etb(state: &mut SagaState) -> Vec<SagaAdvanceTrigger> {
    advance_saga_lore(state, 1)
}

/// Advances a Saga by one lore counter at the turn-based action of the precombat main phase (CR 714.3b).
pub fn advance_saga_on_precombat_main(
    state: &mut SagaState,
    phase: Phase,
) -> Vec<SagaAdvanceTrigger> {
    if phase != Phase::PrecombatMain {
        return Vec::new();
    }
    advance_saga_lore(state, 1)
}

/// Marks all chapter triggers sourced by this Saga as having left the stack.
pub fn mark_saga_stack_clear(state: &mut SagaState) {
    state.source_on_stack = false;
}

/// Checks Sagas for completion and emits `CR 704.5s` sacrifice actions.
///
/// A Saga is **not** sacrificed while any of its chapter abilities are still on the stack
/// (`source_on_stack == true`).
#[must_use]
pub fn check_saga_sba(sagas: &[SagaState]) -> Vec<SagaSbaAction> {
    sagas
        .iter()
        .filter_map(|saga| {
            let max_chapter = saga.max_chapter();
            if max_chapter > 0 && saga.lore_counters >= max_chapter && !saga.source_on_stack {
                Some(SagaSbaAction::Sacrifice {
                    object_id: saga.object_id,
                    controller: saga.controller,
                    max_chapter,
                    rule: RULE_SAGA_SACRIFICE.to_owned(),
                })
            } else {
                None
            }
        })
        .collect()
}
