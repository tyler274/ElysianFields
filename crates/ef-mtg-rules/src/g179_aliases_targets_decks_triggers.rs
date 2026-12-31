//! Wave X clean-room MTG/Commander mechanics kernel
//! (`g179_aliases_targets_decks_triggers`).
//!
//! Covers 4 CR-cited mechanic pillars:
//! 1. **Target Definition Marks, Illegal Targets & Auto-Selection (CR 115, 601.2c)**.
//! 2. **Choice Lists, Options, Aliases & Visible Name Predicates (CR 115.6, 201.3, 708.2a)**.
//! 3. **Deck Preparation, Card-Count Validation & Unconstrained Value Bounds (CR 100.2, 107.1)**.
//! 4. **Step Checks, Delayed Dies-Return Triggers, Token-Copy Batch Creation & Source Identity
//!    (CR 500, 603.7, 111.10)**.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ids::{ObjectId, PlayerId};
use crate::zones::ZoneKind;

// ============================================================================
// 1. Target Definition Marks, Illegal Targets & Auto-Selection (CR 115, 601.2c)
// ============================================================================

/// Target definition cardinality and uniqueness constraints (CR 115, CR 601.2c).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetDefinitionMark {
    /// Minimum required targets.
    pub min_targets: usize,
    /// Maximum permitted targets.
    pub max_targets: usize,
    /// True when the same object ID may be targeted multiple times.
    pub allow_duplicates: bool,
}

/// Validation result for a candidate target selection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetValidationVerdict {
    /// All chosen targets are legal and cardinality constraints hold.
    Valid(Vec<ObjectId>),
    /// Count outside `min_targets..=max_targets`.
    InvalidCount {
        /// Minimum allowed.
        min: usize,
        /// Maximum allowed.
        max: usize,
        /// Actual count supplied.
        chosen: usize,
    },
    /// Duplicate target rejected when `allow_duplicates` is `false`.
    DuplicateDisallowed(ObjectId),
    /// At least one target failed legality checks.
    IllegalTarget(ObjectId),
}

/// Validates chosen `(object_id, is_legal)` pairs against `def`.
#[must_use]
pub fn validate_target_definition_marks(
    def: TargetDefinitionMark,
    candidates: &[(ObjectId, bool)],
) -> TargetValidationVerdict {
    if candidates.len() < def.min_targets || candidates.len() > def.max_targets {
        return TargetValidationVerdict::InvalidCount {
            min: def.min_targets,
            max: def.max_targets,
            chosen: candidates.len(),
        };
    }
    let mut seen = BTreeSet::new();
    let mut ids = Vec::with_capacity(candidates.len());
    for &(id, is_legal) in candidates {
        if !is_legal {
            return TargetValidationVerdict::IllegalTarget(id);
        }
        if !def.allow_duplicates && !seen.insert(id) {
            return TargetValidationVerdict::DuplicateDisallowed(id);
        }
        ids.push(id);
    }
    TargetValidationVerdict::Valid(ids)
}

/// Removes already-selected targets from the candidate pool (`targetsRemoveCurrent`).
#[must_use]
pub fn remove_current_targets(pool: &[ObjectId], current: &[ObjectId]) -> Vec<ObjectId> {
    let excluded: BTreeSet<ObjectId> = current.iter().copied().collect();
    pool.iter()
        .copied()
        .filter(|id| !excluded.contains(id))
        .collect()
}

/// Auto-selects targets when the legal pool uniquely satisfies `min_targets` (`run_WithAutoSelection`).
#[must_use]
pub fn auto_select_targets(
    def: TargetDefinitionMark,
    legal_pool: &[ObjectId],
) -> Option<Vec<ObjectId>> {
    if def.min_targets > 0 && legal_pool.len() == def.min_targets {
        Some(legal_pool.to_vec())
    } else if def.min_targets == 0 && legal_pool.is_empty() {
        Some(Vec::new())
    } else {
        None
    }
}

// ============================================================================
// 2. Choice Lists, Options, Aliases & Visible Name Predicates (CR 115.6, 201.3)
// ============================================================================

/// Zone-aware object alias table for deterministic choices and activations.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChoiceAliasMap {
    bindings: BTreeMap<String, (ObjectId, ZoneKind)>,
}

impl ChoiceAliasMap {
    /// Creates an empty alias map.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Binds an alias name to an `(ObjectId, ZoneKind)` entry.
    pub fn bind_alias(&mut self, alias: &str, object_id: ObjectId, zone: ZoneKind) {
        self.bindings.insert(alias.to_owned(), (object_id, zone));
    }

    /// Resolves an alias to its bound `(ObjectId, ZoneKind)`.
    #[must_use]
    pub fn resolve_alias(&self, alias: &str) -> Option<(ObjectId, ZoneKind)> {
        self.bindings.get(alias).copied()
    }

    /// Returns `true` when `alias` resolves to `expected_zone` (`checkAliasZone`).
    #[must_use]
    pub fn check_alias_zone(&self, alias: &str, expected_zone: ZoneKind) -> bool {
        self.bindings
            .get(alias)
            .is_some_and(|&(_, z)| z == expected_zone)
    }

    /// Resolves a list of choice/activation aliases to object IDs, failing if any alias is unbound.
    #[must_use]
    pub fn resolve_alias_list(&self, aliases: &[&str]) -> Option<Vec<ObjectId>> {
        let mut out = Vec::with_capacity(aliases.len());
        for &alias in aliases {
            let &(id, _) = self.bindings.get(alias)?;
            out.push(id);
        }
        Some(out)
    }
}

/// Removes already-chosen options from a choice list (`assertOptions`, `choicesRemoveCurrent`).
#[must_use]
pub fn filter_remaining_choices(options: &[&str], current_chosen: &[&str]) -> Vec<String> {
    let excluded: BTreeSet<&str> = current_chosen.iter().copied().collect();
    options
        .iter()
        .copied()
        .filter(|opt| !excluded.contains(opt))
        .map(ToOwned::to_owned)
        .collect()
}

/// Evaluates whether a permanent's visible name satisfies `predicate` (CR 201.3, CR 708.2a).
///
/// Face-down permanents have no visible name, so any name predicate returns `false`.
#[must_use]
pub fn visible_name_matches_predicate(
    visible_name: Option<&str>,
    is_face_down: bool,
    predicate: &str,
) -> bool {
    if is_face_down {
        return false;
    }
    visible_name.is_some_and(|name| name.eq_ignore_ascii_case(predicate))
}

// ============================================================================
// 3. Deck Preparation, Card Counts & Unconstrained Bounds (CR 100.2, 107.1)
// ============================================================================

/// Summary returned after validating a prepared deck (`prepareCardsDeck`, `assertDecks`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckValidationSummary {
    /// Total number of cards in the deck.
    pub total_cards: usize,
    /// Number of distinct card names (case-insensitive).
    pub unique_cards: usize,
    /// True when the deck matches `required_size`.
    pub valid_size: bool,
    /// Maximum copy count observed for any single card name.
    pub max_copies_found: usize,
}

/// Errors emitted during deck preparation checks.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DeckPrepError {
    /// Deck size did not match the required size.
    #[error("deck size {actual} does not match required {required}")]
    InvalidDeckSize {
        /// Required card count.
        required: usize,
        /// Actual card count.
        actual: usize,
    },
    /// A card exceeded `max_copies` (ignoring basic lands supplied in `exempt_basics`).
    #[error("card '{name}' has {copies} copies, exceeding limit {limit}")]
    TooManyCopies {
        /// Card name.
        name: String,
        /// Copies found.
        copies: usize,
        /// Copy limit.
        limit: usize,
    },
}

/// Validates deck cardinality and per-card copy limits (`assertDecks`, `assertCardsCount`).
pub fn prepare_and_validate_deck(
    deck_cards: &[&str],
    required_size: usize,
    max_copies: usize,
    exempt_basics: &[&str],
) -> Result<DeckValidationSummary, DeckPrepError> {
    if deck_cards.len() != required_size {
        return Err(DeckPrepError::InvalidDeckSize {
            required: required_size,
            actual: deck_cards.len(),
        });
    }
    let basics: BTreeSet<String> = exempt_basics
        .iter()
        .map(|s| s.to_ascii_lowercase())
        .collect();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for &card in deck_cards {
        let key = card.to_ascii_lowercase();
        let entry = counts.entry(key).or_insert(0);
        *entry += 1;
    }
    let mut max_copies_found = 0_usize;
    for (name, &copies) in &counts {
        max_copies_found = max_copies_found.max(copies);
        if !basics.contains(name) && copies > max_copies {
            return Err(DeckPrepError::TooManyCopies {
                name: name.clone(),
                copies,
                limit: max_copies,
            });
        }
    }
    Ok(DeckValidationSummary {
        total_cards: deck_cards.len(),
        unique_cards: counts.len(),
        valid_size: true,
        max_copies_found,
    })
}

/// Returns `true` when `card_name` appears in `deck_cards` (case-insensitive, `assertFindCard`).
#[must_use]
pub fn find_card_in_deck(deck_cards: &[&str], card_name: &str) -> bool {
    deck_cards.iter().any(|c| c.eq_ignore_ascii_case(card_name))
}

/// Bounds for parsing unconstrained integer choice expressions (CR 107.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnconstrainedBounds {
    /// Minimum permitted integer value.
    pub min: i32,
    /// Maximum permitted integer value.
    pub max: i32,
    /// Default value used when input is empty or `"default"`.
    pub default_value: i32,
}

/// Errors raised when parsing an unconstrained numeric value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum UnconstrainedParseError {
    /// Text could not be parsed as an integer or recognized keyword.
    #[error("invalid unconstrained numeric literal")]
    InvalidSyntax,
    /// Parsed value fell outside `min..=max`.
    #[error("value {value} outside allowed bounds {min}..={max}")]
    OutOfBounds {
        /// Parsed value.
        value: i32,
        /// Lower bound.
        min: i32,
        /// Upper bound.
        max: i32,
    },
}

/// Parses an unconstrained value string (`assertMaxValuesUnconstrained`, `assertDefaultValuesUnconstrained`).
pub fn parse_unconstrained_value(
    raw: &str,
    bounds: UnconstrainedBounds,
) -> Result<i32, UnconstrainedParseError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("default") {
        return Ok(bounds.default_value);
    }
    if trimmed.eq_ignore_ascii_case("max") || trimmed == "*" {
        return Ok(bounds.max);
    }
    let Ok(val) = trimmed.parse::<i32>() else {
        return Err(UnconstrainedParseError::InvalidSyntax);
    };
    if val < bounds.min || val > bounds.max {
        return Err(UnconstrainedParseError::OutOfBounds {
            value: val,
            min: bounds.min,
            max: bounds.max,
        });
    }
    Ok(val)
}

// ============================================================================
// 4. Step Checks, Delayed Dies-Return, Token Batches & Source ID (CR 500, 603.7)
// ============================================================================

/// Lightweight step checkpoint comparing expected vs actual turn/step life snapshots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepCheckpoint {
    /// Turn number.
    pub turn: u32,
    /// Step identifier tag (e.g. `"precombat_main"`, `"end_turn"`).
    pub step_tag: String,
    /// Player A life total at checkpoint.
    pub life_a: i32,
    /// Player B life total at checkpoint.
    pub life_b: i32,
}

/// Verifies ordered step checkpoints (`prepareStepChecks`).
#[must_use]
pub fn verify_step_checkpoints(expected: &[StepCheckpoint], actual: &[StepCheckpoint]) -> bool {
    expected == actual
}

/// Verdict verifying source identity and canceled-source guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceIdentityVerdict {
    /// Source matches expected ID and has not been canceled.
    Accepted,
    /// Source ID did not match the expected ability source (`abilitySourceMustBeSame`).
    Mismatch,
    /// Source was registered as canceled (`addCanceledSource`).
    Canceled,
}

/// Validates ability source identity against expected ID and canceled source list.
#[must_use]
pub fn verify_ability_source_identity(
    expected_source: ObjectId,
    actual_source: ObjectId,
    canceled_sources: &[ObjectId],
) -> SourceIdentityVerdict {
    if canceled_sources.contains(&actual_source) {
        return SourceIdentityVerdict::Canceled;
    }
    if expected_source != actual_source {
        return SourceIdentityVerdict::Mismatch;
    }
    SourceIdentityVerdict::Accepted
}

/// Pending delayed dies-return entry (e.g. Brood of Cockroaches pattern, CR 603.7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DelayedDiesReturn {
    /// Card returning from graveyard to owner's hand.
    pub object_id: ObjectId,
    /// Owner player ID.
    pub owner: PlayerId,
    /// Scheduled return step tag (e.g. `"upkeep"`).
    pub trigger_step: String,
    /// Life lost by owner when the delayed trigger resolves.
    pub life_loss: u32,
}

/// Queue managing delayed dies-return triggers (CR 603.7).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DelayedDiesReturnQueue {
    entries: Vec<DelayedDiesReturn>,
}

impl DelayedDiesReturnQueue {
    /// Creates an empty delayed dies-return queue.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Schedules a delayed return-to-hand trigger with optional life loss.
    pub fn schedule(&mut self, entry: DelayedDiesReturn) {
        self.entries.push(entry);
    }

    /// Resolves all delayed entries matching `step_tag`, returning `(object_id, owner, life_loss)`.
    pub fn resolve_for_step(&mut self, step_tag: &str) -> Vec<(ObjectId, PlayerId, u32)> {
        let mut resolved = Vec::new();
        let mut remaining = Vec::new();
        for entry in self.entries.drain(..) {
            if entry.trigger_step == step_tag {
                resolved.push((entry.object_id, entry.owner, entry.life_loss));
            } else {
                remaining.push(entry);
            }
        }
        self.entries = remaining;
        resolved
    }

    /// Returns number of pending delayed triggers.
    #[must_use]
    pub fn pending_len(&self) -> usize {
        self.entries.len()
    }
}

/// Named token-batch activation patterns (CR 111.10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TokenBatchKind {
    /// Memorial to Glory: `{4}`, sacrifice -> create two 1/1 White Soldier tokens.
    MemorialToGlory,
    /// The Hive: `{5}`, `{T}` -> create one 1/1 colorless Wasp artifact creature token with flying.
    TheHive,
    /// Sacred Cat Embalm: `{W}` -> create one 1/1 White Zombie Cat token with lifelink.
    SacredCatEmbalm,
}

/// Errors emitted when activating a token batch without sufficient mana.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum TokenBatchError {
    /// Available mana was below the activation cost.
    #[error("token batch requires {required} mana, got {available}")]
    InsufficientMana {
        /// Required mana cost.
        required: u32,
        /// Available mana.
        available: u32,
    },
}

/// Result of activating a token batch ability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenBatchOutcome {
    /// Number of tokens created.
    pub count: u32,
    /// Power/toughness of each token.
    pub token_pt: (i32, i32),
    /// Token label tag.
    pub token_tag: &'static str,
    /// Mana cost consumed.
    pub mana_spent: u32,
}

/// Executes a token batch activation (`activate_MemorialToGlory`, `activate_TheHive`, `activate_SacredCat`).
pub fn activate_token_batch(
    kind: TokenBatchKind,
    available_mana: u32,
) -> Result<TokenBatchOutcome, TokenBatchError> {
    let (cost, count, token_pt, token_tag) = match kind {
        TokenBatchKind::MemorialToGlory => (4, 2, (1, 1), "white_soldier"),
        TokenBatchKind::TheHive => (5, 1, (1, 1), "flying_wasp"),
        TokenBatchKind::SacredCatEmbalm => (1, 1, (1, 1), "lifelink_zombie_cat"),
    };
    if available_mana < cost {
        return Err(TokenBatchError::InsufficientMana {
            required: cost,
            available: available_mana,
        });
    }
    Ok(TokenBatchOutcome {
        count,
        token_pt,
        token_tag,
        mana_spent: cost,
    })
}
