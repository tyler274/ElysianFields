//! Deterministic AI step and APNAP priority-execution helpers honoring phase timing,
//! empty-stack restrictions, auto-pass policies, and strictly public table information.

use std::collections::BTreeMap;

use ef_mtg_rules::{Phase, PlayerId};
use serde::{Deserialize, Serialize};

/// Hard ceiling on priority-cycle rotation steps to guarantee termination.
pub const MAX_AI_PRIORITY_ROUNDS: usize = 64;

/// Minimum score required to override `reserve_mana_for_response` with a sorcery-speed play.
pub const RESPONSE_HOLD_SCORE_THRESHOLD: i64 = 50;

/// Single public candidate action evaluated by [`execute_ai_play_step`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiCandidateAction {
    /// Stable identifier of the spell card or ability source.
    pub id: String,
    /// `true` for a spell cast, `false` for an activated ability.
    pub is_spell: bool,
    /// Optional target seat (public seat ID only).
    pub target: Option<PlayerId>,
    /// Deterministic heuristic priority score (higher wins).
    pub score: i64,
    /// `true` when the action requires an empty stack (e.g., sorcery-speed cast).
    pub requires_empty_stack: bool,
    /// `true` when the action may be taken at instant speed.
    pub is_instant_speed: bool,
}

/// Public-only input bundle for a single seat's AI step evaluation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiPlayStepInput {
    /// Acting seat identifier.
    pub seat: PlayerId,
    /// Current CR 500-514 phase or step.
    pub current_phase: Phase,
    /// Current LIFO stack item count.
    pub stack_len: usize,
    /// Whether to auto-pass immediately when no legal action exists.
    pub auto_pass_when_no_legal: bool,
    /// Whether to hold up instant-speed mana instead of tapping out for low-value sorcery plays.
    pub reserve_mana_for_response: bool,
    /// Publicly known legal candidates for `seat` (no hidden opponent info).
    pub candidates: Vec<AiCandidateAction>,
}

/// Action selected by [`execute_ai_play_step`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiStepAction {
    /// Auto-passed because zero timing-legal candidates were available.
    AutoPassNoLegalMoves,
    /// Passed to preserve mana for an instant-speed response.
    PassPriorityHoldUp,
    /// Passed priority explicitly with no play chosen.
    PassAndYield,
    /// Casts the chosen spell candidate.
    CastSpell {
        /// Spell identifier.
        card_id: String,
        /// Optional target seat.
        target: Option<PlayerId>,
        /// Heuristic score of the chosen play.
        priority_score: i64,
    },
    /// Activates the chosen ability candidate.
    ActivateAbility {
        /// Ability source identifier.
        source_id: String,
        /// Heuristic score of the chosen play.
        priority_score: i64,
    },
}

/// Deterministic outcome emitted by [`execute_ai_play_step`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiPlayStepOutcome {
    /// Seat evaluated.
    pub seat: PlayerId,
    /// Chosen action or pass decision.
    pub action: AiStepAction,
    /// Number of candidates passing phase/stack timing checks.
    pub legal_candidates_considered: usize,
    /// `true` iff the seat passed priority rather than taking an action.
    pub passed_priority: bool,
    /// Concise pure-ASCII explanation of the decision.
    pub reason: String,
}

/// Deterministic outcome emitted by [`execute_ai_play_priority`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiPriorityCycleOutcome {
    /// Per-seat step outcomes in execution order.
    pub actions_taken: Vec<AiPlayStepOutcome>,
    /// Seat that took a non-pass action, stopping the pass cycle (if any).
    pub stopping_seat: Option<PlayerId>,
    /// `true` iff every evaluated seat passed priority cleanly.
    pub all_passed: bool,
    /// Total seat evaluations performed.
    pub rounds_executed: usize,
}

const fn is_main_phase(phase: Phase) -> bool {
    matches!(phase, Phase::PrecombatMain | Phase::PostcombatMain)
}

fn is_timing_legal(candidate: &AiCandidateAction, phase: Phase, stack_len: usize) -> bool {
    if candidate.requires_empty_stack && stack_len > 0 {
        return false;
    }
    if candidate.is_instant_speed {
        true
    } else {
        is_main_phase(phase) && stack_len == 0
    }
}

/// Evaluates one deterministic AI step strictly from public phase/stack state and
/// `input.candidates` (zero hidden-zone peeking).
#[must_use]
pub fn execute_ai_play_step(input: &AiPlayStepInput) -> AiPlayStepOutcome {
    let mut legal: Vec<&AiCandidateAction> = input
        .candidates
        .iter()
        .filter(|c| is_timing_legal(c, input.current_phase, input.stack_len))
        .collect();
    let legal_candidates_considered = legal.len();

    if legal.is_empty() {
        let action = if input.auto_pass_when_no_legal {
            AiStepAction::AutoPassNoLegalMoves
        } else {
            AiStepAction::PassAndYield
        };
        return AiPlayStepOutcome {
            seat: input.seat,
            action,
            legal_candidates_considered: 0,
            passed_priority: true,
            reason: "no timing-legal plays available".to_owned(),
        };
    }

    // Deterministic order: highest score first, then lexicographically smallest id.
    legal.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.id.cmp(&b.id)));
    let best = legal[0];

    if input.reserve_mana_for_response
        && input.stack_len == 0
        && !best.is_instant_speed
        && best.score < RESPONSE_HOLD_SCORE_THRESHOLD
    {
        return AiPlayStepOutcome {
            seat: input.seat,
            action: AiStepAction::PassPriorityHoldUp,
            legal_candidates_considered,
            passed_priority: true,
            reason: "holding up mana for instant-speed interaction".to_owned(),
        };
    }

    if best.score <= 0 {
        return AiPlayStepOutcome {
            seat: input.seat,
            action: AiStepAction::PassAndYield,
            legal_candidates_considered,
            passed_priority: true,
            reason: "no positive-value play selected".to_owned(),
        };
    }

    let action = if best.is_spell {
        AiStepAction::CastSpell {
            card_id: best.id.clone(),
            target: best.target,
            priority_score: best.score,
        }
    } else {
        AiStepAction::ActivateAbility {
            source_id: best.id.clone(),
            priority_score: best.score,
        }
    };

    AiPlayStepOutcome {
        seat: input.seat,
        action,
        legal_candidates_considered,
        passed_priority: false,
        reason: format!("selected '{}' with score {}", best.id, best.score),
    }
}

/// Runs a bounded APNAP priority-pass cycle across `seat_order` starting at `start_seat`.
///
/// Stops immediately on the first non-pass action (`CastSpell` or `ActivateAbility`)
/// and reports `all_passed = true` when every seat passes cleanly.
#[must_use]
pub fn execute_ai_play_priority(
    seat_order: &[PlayerId],
    start_seat: PlayerId,
    per_seat_inputs: &BTreeMap<PlayerId, AiPlayStepInput>,
    max_rounds: usize,
) -> AiPriorityCycleOutcome {
    if seat_order.is_empty() {
        return AiPriorityCycleOutcome {
            actions_taken: Vec::new(),
            stopping_seat: None,
            all_passed: true,
            rounds_executed: 0,
        };
    }

    let cap = max_rounds.clamp(1, MAX_AI_PRIORITY_ROUNDS);
    let start_idx = seat_order
        .iter()
        .position(|&s| s == start_seat)
        .unwrap_or(0);

    let mut actions_taken = Vec::new();
    let mut stopping_seat = None;
    let total_steps = seat_order.len().min(cap);

    for offset in 0..total_steps {
        let seat = seat_order[(start_idx + offset) % seat_order.len()];
        let outcome = if let Some(input) = per_seat_inputs.get(&seat) {
            execute_ai_play_step(input)
        } else {
            AiPlayStepOutcome {
                seat,
                action: AiStepAction::AutoPassNoLegalMoves,
                legal_candidates_considered: 0,
                passed_priority: true,
                reason: "no seat input registered; auto-passed".to_owned(),
            }
        };
        let acted = !outcome.passed_priority;
        actions_taken.push(outcome);
        if acted {
            stopping_seat = Some(seat);
            break;
        }
    }

    let rounds_executed = actions_taken.len();
    AiPriorityCycleOutcome {
        actions_taken,
        stopping_seat,
        all_passed: stopping_seat.is_none(),
        rounds_executed,
    }
}
