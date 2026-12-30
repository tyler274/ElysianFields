//! Wave G151.4 clean-room rules parity module covering:
//! - APNAP 4-player Commander / FFA trigger ordering (CR 603.3b / CR 101.4), controller
//!   sub-ordering permutations, leaving-player stack cleanup (CR 800.4a), and limited
//!   range-of-influence filtering (CR 801).
//! - Target choice legality and scripted selection on activation (CR 601.2c / CR 602.2b)
//!   with explicit rollback hints on illegal selections.
//! - Interactive choice selection on resolution (CR 608.2d) with scripted FIFO queue,
//!   strict missing-choice failure mode, and deterministic tie-breaking AI fallback.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ids::{AbilityId, ObjectId, PlayerId};
use crate::stack::{Stack, StackItem};
use crate::triggers::{PendingTrigger, TriggeredEntry, push_triggers_apnap};
use crate::turn::TurnOrder;

// ---------------------------------------------------------------------------
// 1. APNAP Pod Triggers, Range of Influence, and CR 800.4a Cleanup
// ---------------------------------------------------------------------------

/// Range-of-influence visibility rule for multiplayer formats (CR 801).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RangeOfInfluence {
    /// No distance restriction; every active player is within range.
    #[default]
    All,
    /// Only players within `distance` seats clockwise or counterclockwise among active players.
    Limited(usize),
}

/// Computes shortest circular distance between `origin` and `target` among active players.
/// Returns `None` if either player is eliminated or not seated.
#[must_use]
pub fn active_seat_distance(
    turn_order: &TurnOrder,
    origin: PlayerId,
    target: PlayerId,
) -> Option<usize> {
    let active: Vec<PlayerId> = turn_order
        .seat_order()
        .iter()
        .copied()
        .filter(|p| !turn_order.is_eliminated(*p))
        .collect();
    let len = active.len();
    if len == 0 {
        return None;
    }
    let origin_idx = active.iter().position(|&p| p == origin)?;
    let target_idx = active.iter().position(|&p| p == target)?;
    let cw = (target_idx + len - origin_idx) % len;
    let ccw = (origin_idx + len - target_idx) % len;
    Some(cw.min(ccw))
}

/// Returns `true` when `target` is within `range` of `origin` in `turn_order` (CR 801.3).
#[must_use]
pub fn is_within_range(
    turn_order: &TurnOrder,
    origin: PlayerId,
    target: PlayerId,
    range: RangeOfInfluence,
) -> bool {
    match range {
        RangeOfInfluence::All => {
            !turn_order.is_eliminated(origin) && !turn_order.is_eliminated(target)
        }
        RangeOfInfluence::Limited(max_dist) => {
            active_seat_distance(turn_order, origin, target).is_some_and(|d| d <= max_dist)
        }
    }
}

/// Returns all non-eliminated players within `range` of `origin` in APNAP-relative seat order.
#[must_use]
pub fn players_within_range(
    turn_order: &TurnOrder,
    origin: PlayerId,
    range: RangeOfInfluence,
) -> Vec<PlayerId> {
    let seats = turn_order.seat_order();
    let Some(start) = seats.iter().position(|&p| p == origin) else {
        return Vec::new();
    };
    (0..seats.len())
        .map(|offset| seats[(start + offset) % seats.len()])
        .filter(|&player| is_within_range(turn_order, origin, player, range))
        .collect()
}

/// Configuration for batching simultaneous pod triggers onto the LIFO stack in APNAP order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodTriggerPlan {
    /// Simultaneous triggers waiting to be stacked.
    pub triggers: Vec<PendingTrigger>,
    /// Optional per-controller ability ordering permutation (index 0 pushes bottommost).
    pub controller_order_overrides: BTreeMap<PlayerId, Vec<AbilityId>>,
    /// Optional origin seat for limited range-of-influence filtering (CR 801).
    pub range_origin: Option<PlayerId>,
    /// Range-of-influence rule applied when `range_origin` is set.
    pub range: RangeOfInfluence,
}

impl PodTriggerPlan {
    /// Creates a new plan using `RangeOfInfluence::All` and default trigger hints.
    #[must_use]
    pub fn new(triggers: Vec<PendingTrigger>) -> Self {
        Self {
            triggers,
            controller_order_overrides: BTreeMap::new(),
            range_origin: None,
            range: RangeOfInfluence::All,
        }
    }

    /// Sets a scripted push order for simultaneous triggers controlled by `controller`.
    pub fn set_controller_order(&mut self, controller: PlayerId, order: Vec<AbilityId>) {
        let _ = self.controller_order_overrides.insert(controller, order);
    }

    /// Enables range-of-influence filtering centered on `origin`.
    pub fn with_range(mut self, origin: PlayerId, range: RangeOfInfluence) -> Self {
        self.range_origin = Some(origin);
        self.range = range;
        self
    }
}

/// Filters simultaneous pod triggers by range of influence, applies per-controller ordering
/// permutations, and pushes them onto `stack` in exact CR 603.3b APNAP order (reusing
/// [`push_triggers_apnap`]).
pub fn push_pod_triggers_apnap(
    stack: &mut Stack,
    turn_order: &TurnOrder,
    active_player: PlayerId,
    plan: PodTriggerPlan,
    next_object_id: &mut u64,
) -> Vec<TriggeredEntry> {
    let mut prepared = Vec::with_capacity(plan.triggers.len());
    for mut trigger in plan.triggers {
        if let Some(origin) = plan.range_origin
            && !is_within_range(turn_order, origin, trigger.controller, plan.range)
        {
            continue;
        }
        if let Some(order) = plan.controller_order_overrides.get(&trigger.controller)
            && let Some(pos) = order.iter().position(|aid| aid == &trigger.ability_id)
        {
            trigger.order_hint = u32::try_from(pos).unwrap_or(u32::MAX);
        }
        prepared.push(trigger);
    }
    push_triggers_apnap(stack, turn_order, active_player, prepared, next_object_id)
}

/// Marks `player` eliminated in `turn_order` and removes all stack entries controlled by
/// `player` while preserving LIFO order of remaining items (CR 800.4a).
pub fn eliminate_player_and_cleanup_stack(
    stack: &mut Stack,
    turn_order: &mut TurnOrder,
    player: PlayerId,
) -> Vec<StackItem> {
    turn_order.mark_eliminated(player);
    stack.remove_by_player(player)
}

/// Returns a snapshot of `stack` items in exact LIFO resolution order (top resolves first).
#[must_use]
pub fn resolution_order_top_down(stack: &Stack) -> Vec<StackItem> {
    stack.iter_top_down().cloned().collect()
}

// ---------------------------------------------------------------------------
// 2. Player Target Choice on Activation (CR 601.2c / CR 602.2b)
// ---------------------------------------------------------------------------

/// High-level object category used for targeting legality checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetCategory {
    Creature,
    Artifact,
    Enchantment,
    Land,
    Planeswalker,
    Spell,
    Player,
}

/// Target-blocking keywords or protections evaluated during CR 601.2c legality checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TargetProtectionFlags {
    /// Target has hexproof (cannot be targeted by opponents).
    pub hexproof: bool,
    /// Target has shroud (cannot be targeted by any player).
    pub shroud: bool,
    /// Target has protection from the spell or ability's source.
    pub protected_from_source: bool,
}

/// Targetable candidate object or player exposed during activation-time targeting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetCandidate {
    /// Unique identifier for the candidate object or player proxy.
    pub id: ObjectId,
    /// Controller of the candidate (or the player themselves for player targets).
    pub controller: PlayerId,
    /// Category of the candidate.
    pub category: TargetCategory,
    /// Hexproof, shroud, and protection flags.
    pub protections: TargetProtectionFlags,
}

/// Controller restriction applied to a target requirement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ControllerFilter {
    /// Any player may control the target.
    #[default]
    Any,
    /// Only the activating player may control the target.
    You,
    /// Only an opponent of the activating player may control the target.
    Opponent,
}

/// Declarative targeting requirement evaluated when casting or activating an ability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetConstraint {
    /// Legal target categories.
    pub allowed_categories: Vec<TargetCategory>,
    /// Controller relationship required relative to the activating player.
    pub controller_filter: ControllerFilter,
    /// Minimum number of targets required.
    pub min_targets: usize,
    /// Maximum number of targets permitted.
    pub max_targets: usize,
    /// Whether all selected targets must be distinct object IDs.
    pub require_distinct: bool,
}

/// Typed errors emitted when target selection fails CR 601.2c legality validation.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TargetSelectionError {
    /// No scripted target selection was queued for the activation.
    #[error("missing queued target choice for actor {actor}")]
    MissingQueuedChoice {
        /// Player whose choice was required.
        actor: PlayerId,
    },
    /// Selected count fell below `min_targets`.
    #[error("too few targets selected: min={min}, actual={actual}")]
    TooFewTargets {
        /// Minimum allowed.
        min: usize,
        /// Actual selected count.
        actual: usize,
    },
    /// Selected count exceeded `max_targets`.
    #[error("too many targets selected: max={max}, actual={actual}")]
    TooManyTargets {
        /// Maximum allowed.
        max: usize,
        /// Actual selected count.
        actual: usize,
    },
    /// Duplicate target chosen when `require_distinct` is `true`.
    #[error("duplicate target {target_id} violates distinctness constraint")]
    DuplicateTarget {
        /// Duplicated target ID.
        target_id: ObjectId,
    },
    /// Chosen ID is not present among candidates.
    #[error("target {target_id} not found among candidates")]
    TargetNotFound {
        /// Missing target ID.
        target_id: ObjectId,
    },
    /// Chosen target category is not allowed.
    #[error("target {target_id} has illegal category {category:?}")]
    IllegalCategory {
        /// Rejected target ID.
        target_id: ObjectId,
        /// Actual category.
        category: TargetCategory,
    },
    /// Chosen target failed controller relationship filter.
    #[error("target {target_id} controlled by {controller} fails {filter:?} filter")]
    IllegalController {
        /// Rejected target ID.
        target_id: ObjectId,
        /// Actual controller.
        controller: PlayerId,
        /// Required filter.
        filter: ControllerFilter,
    },
    /// Target has shroud (CR 702.18).
    #[error("target {target_id} has shroud and cannot be targeted")]
    ShroudBlocked {
        /// Rejected target ID.
        target_id: ObjectId,
    },
    /// Target has hexproof against opponent actor (CR 702.11).
    #[error("target {target_id} has hexproof and cannot be targeted by opponent {actor}")]
    HexproofBlocked {
        /// Rejected target ID.
        target_id: ObjectId,
        /// Opponent actor.
        actor: PlayerId,
    },
    /// Target has protection from source (CR 702.16b).
    #[error("target {target_id} has protection from source")]
    ProtectionBlocked {
        /// Rejected target ID.
        target_id: ObjectId,
    },
}

impl TargetSelectionError {
    /// Returns `true` when the caller should rewind/rollback the illegal activation (CR 728).
    #[must_use]
    pub const fn requires_rollback(&self) -> bool {
        true
    }
}

/// Deterministic FIFO queue of scripted target choices made during activation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetChoiceQueue {
    queued: VecDeque<Vec<ObjectId>>,
}

impl TargetChoiceQueue {
    /// Creates an empty target choice queue.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Enqueues a single target choice list in FIFO order.
    pub fn enqueue(&mut self, targets: Vec<ObjectId>) {
        self.queued.push_back(targets);
    }

    /// Remaining queued target selections.
    #[must_use]
    pub fn len(&self) -> usize {
        self.queued.len()
    }

    /// Returns `true` when no target choices are queued.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.queued.is_empty()
    }

    /// Pops the next queued target selection.
    pub fn pop_next(&mut self) -> Option<Vec<ObjectId>> {
        self.queued.pop_front()
    }
}

fn validate_single_target(
    actor: PlayerId,
    candidate: &TargetCandidate,
    constraint: &TargetConstraint,
) -> Result<(), TargetSelectionError> {
    if !constraint.allowed_categories.contains(&candidate.category) {
        return Err(TargetSelectionError::IllegalCategory {
            target_id: candidate.id,
            category: candidate.category,
        });
    }
    match constraint.controller_filter {
        ControllerFilter::Any => {}
        ControllerFilter::You => {
            if candidate.controller != actor {
                return Err(TargetSelectionError::IllegalController {
                    target_id: candidate.id,
                    controller: candidate.controller,
                    filter: ControllerFilter::You,
                });
            }
        }
        ControllerFilter::Opponent => {
            if candidate.controller == actor {
                return Err(TargetSelectionError::IllegalController {
                    target_id: candidate.id,
                    controller: candidate.controller,
                    filter: ControllerFilter::Opponent,
                });
            }
        }
    }
    if candidate.protections.shroud {
        return Err(TargetSelectionError::ShroudBlocked {
            target_id: candidate.id,
        });
    }
    if candidate.protections.hexproof && candidate.controller != actor {
        return Err(TargetSelectionError::HexproofBlocked {
            target_id: candidate.id,
            actor,
        });
    }
    if candidate.protections.protected_from_source {
        return Err(TargetSelectionError::ProtectionBlocked {
            target_id: candidate.id,
        });
    }
    Ok(())
}

/// Enumerates all legal target IDs for `actor` under `constraint` in candidate order.
#[must_use]
pub fn legal_targets_for(
    actor: PlayerId,
    candidates: &[TargetCandidate],
    constraint: &TargetConstraint,
) -> Vec<ObjectId> {
    candidates
        .iter()
        .filter(|cand| validate_single_target(actor, cand, constraint).is_ok())
        .map(|cand| cand.id)
        .collect()
}

/// Consumes the next scripted target list from `queue` and validates every CR 601.2c rule.
pub fn choose_targets_on_activate(
    actor: PlayerId,
    candidates: &[TargetCandidate],
    constraint: &TargetConstraint,
    queue: &mut TargetChoiceQueue,
) -> Result<Vec<ObjectId>, TargetSelectionError> {
    let selected = queue
        .pop_next()
        .ok_or(TargetSelectionError::MissingQueuedChoice { actor })?;
    if selected.len() < constraint.min_targets {
        return Err(TargetSelectionError::TooFewTargets {
            min: constraint.min_targets,
            actual: selected.len(),
        });
    }
    if selected.len() > constraint.max_targets {
        return Err(TargetSelectionError::TooManyTargets {
            max: constraint.max_targets,
            actual: selected.len(),
        });
    }
    let mut seen = BTreeSet::new();
    for &target_id in &selected {
        if constraint.require_distinct && !seen.insert(target_id) {
            return Err(TargetSelectionError::DuplicateTarget { target_id });
        }
        let candidate = candidates
            .iter()
            .find(|c| c.id == target_id)
            .ok_or(TargetSelectionError::TargetNotFound { target_id })?;
        validate_single_target(actor, candidate, constraint)?;
    }
    Ok(selected)
}

// ---------------------------------------------------------------------------
// 3. Player Choice on Resolution (CR 608.2d) + Deterministic AI Fallback
// ---------------------------------------------------------------------------

/// Classification of a player decision made during spell or ability resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResolveChoiceKind {
    /// Choose between `min` and `max` distinct options.
    Modal {
        /// Minimum options required.
        min: usize,
        /// Maximum options permitted.
        max: usize,
    },
    /// Optional binary choice (`yes` / `no`).
    OptionalYesNo,
    /// Choose a permanent to sacrifice.
    SacrificePermanent,
    /// Choose a card to discard.
    DiscardCard,
    /// Pick exactly one named option.
    PickOneOption,
}

impl ResolveChoiceKind {
    /// Effective `(min, max)` selection bounds for this choice kind.
    #[must_use]
    pub const fn bounds(self) -> (usize, usize) {
        match self {
            Self::Modal { min, max } => (min, max),
            Self::OptionalYesNo
            | Self::SacrificePermanent
            | Self::DiscardCard
            | Self::PickOneOption => (1, 1),
        }
    }
}

/// Single option offered inside a [`ResolveChoicePrompt`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolveChoiceOption {
    /// Stable option identifier used for scripts and deterministic AI tie-breaking.
    pub id: String,
    /// Human-readable option label.
    pub label: String,
    /// Deterministic heuristic score used by the AI fallback (higher is preferred).
    pub ai_score: i32,
}

/// Interactive decision prompt presented to `chooser` during resolution (CR 608.2d).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolveChoicePrompt {
    /// Prompt identifier for diagnostics and logs.
    pub prompt_id: String,
    /// Player who must make the choice.
    pub chooser: PlayerId,
    /// Choice classification and selection cardinality.
    pub kind: ResolveChoiceKind,
    /// Available choices presented to the player.
    pub options: Vec<ResolveChoiceOption>,
}

/// Policy controlling behavior when no scripted human choice is queued.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResolveChoiceSource {
    /// Require an explicit scripted choice; fail loudly if absent (no silent defaults).
    ScriptedOnly,
    /// Consume a scripted choice if queued; otherwise select deterministically via AI score.
    ScriptedOrAiFallback,
}

/// Resolved choice outcome returned by [`resolve_player_choice`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolveChoiceOutcome {
    /// Prompt identifier resolved.
    pub prompt_id: String,
    /// Player who made the choice.
    pub chooser: PlayerId,
    /// Selected option IDs in chosen order.
    pub selected_ids: Vec<String>,
    /// `true` when selected by the deterministic AI fallback rather than a scripted queue entry.
    pub from_ai_fallback: bool,
}

/// Typed errors emitted when a resolution-time choice fails validation or is missing.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ResolveChoiceError {
    /// Prompt presented zero selectable options when at least one was required.
    #[error("choice prompt '{prompt_id}' has no available options")]
    EmptyOptions {
        /// Prompt identifier.
        prompt_id: String,
    },
    /// No scripted choice was queued under [`ResolveChoiceSource::ScriptedOnly`].
    #[error("missing scripted choice for prompt '{prompt_id}' (chooser {chooser})")]
    MissingScriptedChoice {
        /// Prompt identifier.
        prompt_id: String,
        /// Player whose choice was missing.
        chooser: PlayerId,
    },
    /// Selected option count fell outside `[min, max]`.
    #[error(
        "invalid selection count for prompt '{prompt_id}': expected {min}..={max}, got {actual}"
    )]
    InvalidSelectionCount {
        /// Prompt identifier.
        prompt_id: String,
        /// Minimum allowed.
        min: usize,
        /// Maximum allowed.
        max: usize,
        /// Actual selected count.
        actual: usize,
    },
    /// Duplicate option ID selected in a single prompt.
    #[error("duplicate option '{option_id}' selected for prompt '{prompt_id}'")]
    DuplicateOption {
        /// Prompt identifier.
        prompt_id: String,
        /// Duplicated option ID.
        option_id: String,
    },
    /// Selected option ID was not offered in the prompt.
    #[error("unknown option '{option_id}' for prompt '{prompt_id}'")]
    UnknownOption {
        /// Prompt identifier.
        prompt_id: String,
        /// Invalid option ID.
        option_id: String,
    },
}

/// Deterministic FIFO queue of scripted resolution-time player choices.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolveChoiceQueue {
    queued: VecDeque<Vec<String>>,
}

impl ResolveChoiceQueue {
    /// Creates an empty resolution choice queue.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Enqueues a single choice response (list of option IDs).
    pub fn enqueue(&mut self, option_ids: impl IntoIterator<Item = impl Into<String>>) {
        self.queued
            .push_back(option_ids.into_iter().map(Into::into).collect());
    }

    /// Remaining queued responses.
    #[must_use]
    pub fn len(&self) -> usize {
        self.queued.len()
    }

    /// Returns `true` when no responses are queued.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.queued.is_empty()
    }

    /// Pops the next queued response.
    pub fn pop_next(&mut self) -> Option<Vec<String>> {
        self.queued.pop_front()
    }
}

/// Resolves a player choice prompt using either a scripted FIFO response or the deterministic
/// tie-breaking AI selector (`ai_score` descending, then `id` ascending).
pub fn resolve_player_choice(
    prompt: &ResolveChoicePrompt,
    source: ResolveChoiceSource,
    queue: &mut ResolveChoiceQueue,
) -> Result<ResolveChoiceOutcome, ResolveChoiceError> {
    let (min, max) = prompt.kind.bounds();
    if prompt.options.len() < min {
        return Err(ResolveChoiceError::EmptyOptions {
            prompt_id: prompt.prompt_id.clone(),
        });
    }

    if let Some(selected_ids) = queue.pop_next() {
        validate_choice_selection(prompt, &selected_ids, min, max)?;
        return Ok(ResolveChoiceOutcome {
            prompt_id: prompt.prompt_id.clone(),
            chooser: prompt.chooser,
            selected_ids,
            from_ai_fallback: false,
        });
    }

    match source {
        ResolveChoiceSource::ScriptedOnly => Err(ResolveChoiceError::MissingScriptedChoice {
            prompt_id: prompt.prompt_id.clone(),
            chooser: prompt.chooser,
        }),
        ResolveChoiceSource::ScriptedOrAiFallback => {
            let mut ranked: Vec<&ResolveChoiceOption> = prompt.options.iter().collect();
            ranked.sort_by(|a, b| b.ai_score.cmp(&a.ai_score).then_with(|| a.id.cmp(&b.id)));
            let pick_count = min.max(1).min(max).min(ranked.len());
            let selected_ids: Vec<String> = ranked
                .into_iter()
                .take(pick_count)
                .map(|o| o.id.clone())
                .collect();
            Ok(ResolveChoiceOutcome {
                prompt_id: prompt.prompt_id.clone(),
                chooser: prompt.chooser,
                selected_ids,
                from_ai_fallback: true,
            })
        }
    }
}

fn validate_choice_selection(
    prompt: &ResolveChoicePrompt,
    selected_ids: &[String],
    min: usize,
    max: usize,
) -> Result<(), ResolveChoiceError> {
    if selected_ids.len() < min || selected_ids.len() > max {
        return Err(ResolveChoiceError::InvalidSelectionCount {
            prompt_id: prompt.prompt_id.clone(),
            min,
            max,
            actual: selected_ids.len(),
        });
    }
    let mut seen = BTreeSet::new();
    for option_id in selected_ids {
        if !seen.insert(option_id.as_str()) {
            return Err(ResolveChoiceError::DuplicateOption {
                prompt_id: prompt.prompt_id.clone(),
                option_id: option_id.clone(),
            });
        }
        if !prompt.options.iter().any(|o| &o.id == option_id) {
            return Err(ResolveChoiceError::UnknownOption {
                prompt_id: prompt.prompt_id.clone(),
                option_id: option_id.clone(),
            });
        }
    }
    Ok(())
}
