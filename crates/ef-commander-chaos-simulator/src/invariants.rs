//! Strict runtime invariant checker for multiplayer Commander chaos pods.
//!
//! Audits every simulated pod for:
//! - Zero card loss and zero `ObjectId` duplication across zones (including CR 800.4a departure)
//! - Zero negative mana values in any seat's mana pool
//! - Zero orphaned stack items belonging to eliminated seats or remaining after normal exit
//! - Exact monotonic, duplicate-free elimination ordering
//! - Bounded CR 104.4b loop exits, CR 727 subgame depth caps, and exact CR 903.8 commander tax

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::sim::{ChaosSimConfig, PodOutcomeKind, PodResult, PodState};

/// Classification of a strict invariant check enforced on each simulated pod.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InvariantKind {
    /// Total card count drifted below the initial registered deck size.
    CardLoss,
    /// Same card `ObjectId` appeared in multiple zones or total count exceeded initial size.
    CardDuplication,
    /// A player's mana pool dropped below zero.
    NegativeMana,
    /// A stack item remained orphaned under an eliminated controller or after normal termination.
    OrphanedStackItem,
    /// Elimination records were out of chronological order, duplicated, or inconsistent with state.
    EliminationOrdering,
    /// Loop step count, CR 104.4b draw handling, or subgame depth exceeded configured bounds.
    UnboundedLoop,
    /// Commander tax drifted away from `2 * command_zone_casts` (CR 903.8).
    CommanderTaxDrift,
    /// Commander damage threshold exceeded or decreased unexpectedly (CR 903.10a).
    CommanderDamageInvariant,
}

/// Concrete invariant violation record pinpointing the failing pod and cause.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvariantViolation {
    /// Zero-based pod index where the check failed.
    pub pod_index: usize,
    /// Invariant category that failed.
    pub kind: InvariantKind,
    /// Deterministic explanation suitable for logs and JSON reports.
    pub detail: String,
}

/// Aggregate pass/fail counts across all invariant categories for a chaos run.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct InvariantAuditSummary {
    /// Total pods verified.
    pub pods_checked: usize,
    /// Card loss violations detected.
    pub card_loss_violations: usize,
    /// Card duplication violations detected.
    pub card_duplication_violations: usize,
    /// Negative mana violations detected.
    pub negative_mana_violations: usize,
    /// Orphaned stack item violations detected.
    pub orphaned_stack_violations: usize,
    /// Elimination ordering/consistency violations detected.
    pub elimination_ordering_violations: usize,
    /// Unbounded loop or subgame depth cap violations detected.
    pub unbounded_loop_violations: usize,
    /// Commander tax drift violations detected.
    pub commander_tax_violations: usize,
    /// Commander damage tracking violations detected.
    pub commander_damage_violations: usize,
    /// Total violations across every category.
    pub total_violations: usize,
}

impl InvariantAuditSummary {
    /// Records every violation from a single pod into the aggregate summary.
    pub fn record_pod(&mut self, violations: &[InvariantViolation]) {
        self.pods_checked = self.pods_checked.saturating_add(1);
        for v in violations {
            match v.kind {
                InvariantKind::CardLoss => {
                    self.card_loss_violations = self.card_loss_violations.saturating_add(1);
                }
                InvariantKind::CardDuplication => {
                    self.card_duplication_violations =
                        self.card_duplication_violations.saturating_add(1);
                }
                InvariantKind::NegativeMana => {
                    self.negative_mana_violations = self.negative_mana_violations.saturating_add(1);
                }
                InvariantKind::OrphanedStackItem => {
                    self.orphaned_stack_violations =
                        self.orphaned_stack_violations.saturating_add(1);
                }
                InvariantKind::EliminationOrdering => {
                    self.elimination_ordering_violations =
                        self.elimination_ordering_violations.saturating_add(1);
                }
                InvariantKind::UnboundedLoop => {
                    self.unbounded_loop_violations =
                        self.unbounded_loop_violations.saturating_add(1);
                }
                InvariantKind::CommanderTaxDrift => {
                    self.commander_tax_violations = self.commander_tax_violations.saturating_add(1);
                }
                InvariantKind::CommanderDamageInvariant => {
                    self.commander_damage_violations =
                        self.commander_damage_violations.saturating_add(1);
                }
            }
            self.total_violations = self.total_violations.saturating_add(1);
        }
    }

    /// Returns `true` when zero invariant violations occurred across all checked pods.
    #[must_use]
    pub const fn is_clean(&self) -> bool {
        self.total_violations == 0
    }
}

/// Checks every strict invariant against the final state and result of a single pod.
#[must_use]
pub fn check_pod_invariants(
    state: &PodState,
    result: &PodResult,
    config: &ChaosSimConfig,
) -> Vec<InvariantViolation> {
    let mut violations = Vec::new();
    let pod_index = result.pod_index;

    check_card_conservation(pod_index, state, &mut violations);
    check_mana_non_negative(pod_index, state, &mut violations);
    check_stack_integrity(pod_index, state, result, &mut violations);
    check_elimination_ordering(pod_index, state, result, &mut violations);
    check_bounded_loops_and_subgames(pod_index, state, result, config, &mut violations);
    check_commander_invariants(pod_index, state, &mut violations);

    violations
}

fn check_card_conservation(
    pod_index: usize,
    state: &PodState,
    violations: &mut Vec<InvariantViolation>,
) {
    let mut seen: BTreeMap<u64, &'static str> = BTreeMap::new();
    let mut total_observed = 0usize;

    let mut visit_slice = |zone_name: &'static str, ids: &[u64]| {
        for &id in ids {
            total_observed = total_observed.saturating_add(1);
            if let Some(prev_zone) = seen.insert(id, zone_name) {
                violations.push(InvariantViolation {
                    pod_index,
                    kind: InvariantKind::CardDuplication,
                    detail: format!(
                        "card ObjectId({id}) duplicated across `{prev_zone}` and `{zone_name}`"
                    ),
                });
            }
        }
    };

    for seat in &state.seats {
        visit_slice("library", &seat.library);
        visit_slice("hand", &seat.hand);
        visit_slice("battlefield", &seat.battlefield);
        visit_slice("graveyard", &seat.graveyard);
        visit_slice("command", &seat.command_zone);
        visit_slice("departed_exile", &seat.departed_exile);
    }

    let stack_ids: Vec<u64> = state.stack.iter().map(|item| item.object_id).collect();
    visit_slice("stack", &stack_ids);

    if total_observed < state.initial_card_count || seen.len() < state.initial_card_count {
        violations.push(InvariantViolation {
            pod_index,
            kind: InvariantKind::CardLoss,
            detail: format!(
                "card loss detected: initial={}, observed_slots={total_observed}, unique_ids={}",
                state.initial_card_count,
                seen.len()
            ),
        });
    } else if total_observed > state.initial_card_count || seen.len() > state.initial_card_count {
        violations.push(InvariantViolation {
            pod_index,
            kind: InvariantKind::CardDuplication,
            detail: format!(
                "card count grew unexpectedly: initial={}, observed_slots={total_observed}, unique_ids={}",
                state.initial_card_count,
                seen.len()
            ),
        });
    }
}

fn check_mana_non_negative(
    pod_index: usize,
    state: &PodState,
    violations: &mut Vec<InvariantViolation>,
) {
    for seat in &state.seats {
        if seat.mana_pool < 0 {
            violations.push(InvariantViolation {
                pod_index,
                kind: InvariantKind::NegativeMana,
                detail: format!(
                    "seat {} (player {}) has negative mana pool {}",
                    seat.seat_index, seat.player_id, seat.mana_pool
                ),
            });
        }
    }
}

fn check_stack_integrity(
    pod_index: usize,
    state: &PodState,
    result: &PodResult,
    violations: &mut Vec<InvariantViolation>,
) {
    let eliminated: BTreeSet<u32> = state
        .seats
        .iter()
        .filter(|s| !s.alive)
        .map(|s| s.player_id)
        .collect();
    let valid_players: BTreeSet<u32> = state.seats.iter().map(|s| s.player_id).collect();

    for item in &state.stack {
        if !valid_players.contains(&item.controller_id) {
            violations.push(InvariantViolation {
                pod_index,
                kind: InvariantKind::OrphanedStackItem,
                detail: format!(
                    "stack item {} has unknown controller player {}",
                    item.object_id, item.controller_id
                ),
            });
        } else if eliminated.contains(&item.controller_id) {
            violations.push(InvariantViolation {
                pod_index,
                kind: InvariantKind::OrphanedStackItem,
                detail: format!(
                    "stack item {} orphaned under eliminated player {}",
                    item.object_id, item.controller_id
                ),
            });
        }
    }

    // Only a CR 104.4b loop draw may intentionally leave pending spells on the stack on exit.
    if result.outcome != PodOutcomeKind::MandatoryLoopDraw && !state.stack.is_empty() {
        violations.push(InvariantViolation {
            pod_index,
            kind: InvariantKind::OrphanedStackItem,
            detail: format!(
                "{} unresolved stack item(s) remained after {:?} termination",
                state.stack.len(),
                result.outcome
            ),
        });
    }
}

fn check_elimination_ordering(
    pod_index: usize,
    state: &PodState,
    result: &PodResult,
    violations: &mut Vec<InvariantViolation>,
) {
    let mut seen_players = BTreeSet::new();
    let mut prev_key: Option<(u32, u32, u32)> = None;
    let valid_players: BTreeSet<u32> = state.seats.iter().map(|s| s.player_id).collect();
    let alive_players: BTreeSet<u32> = state
        .seats
        .iter()
        .filter(|s| s.alive)
        .map(|s| s.player_id)
        .collect();

    for rec in &result.eliminations {
        if !valid_players.contains(&rec.player_id) {
            violations.push(InvariantViolation {
                pod_index,
                kind: InvariantKind::EliminationOrdering,
                detail: format!("elimination references unknown player {}", rec.player_id),
            });
            continue;
        }
        if alive_players.contains(&rec.player_id) {
            violations.push(InvariantViolation {
                pod_index,
                kind: InvariantKind::EliminationOrdering,
                detail: format!(
                    "player {} appears in eliminations but is still marked alive",
                    rec.player_id
                ),
            });
        }
        if !seen_players.insert(rec.player_id) {
            violations.push(InvariantViolation {
                pod_index,
                kind: InvariantKind::EliminationOrdering,
                detail: format!("player {} eliminated more than once", rec.player_id),
            });
        }

        let key = (rec.turn, rec.step, rec.player_id);
        if let Some(prev) = prev_key
            && key < prev
        {
            violations.push(InvariantViolation {
                pod_index,
                kind: InvariantKind::EliminationOrdering,
                detail: format!("elimination order regressed: {key:?} preceded by {prev:?}"),
            });
        }
        prev_key = Some(key);
    }

    let dead_count = state.seats.iter().filter(|s| !s.alive).count();
    if dead_count != seen_players.len() {
        violations.push(InvariantViolation {
            pod_index,
            kind: InvariantKind::EliminationOrdering,
            detail: format!(
                "dead seat count ({dead_count}) does not match unique elimination records ({})",
                seen_players.len()
            ),
        });
    }

    if let Some(winner_id) = result.winner_player_id
        && (!alive_players.contains(&winner_id) || alive_players.len() != 1)
    {
        violations.push(InvariantViolation {
            pod_index,
            kind: InvariantKind::EliminationOrdering,
            detail: format!(
                "winner player {winner_id} inconsistent with alive set {alive_players:?}"
            ),
        });
    }
}

fn check_bounded_loops_and_subgames(
    pod_index: usize,
    state: &PodState,
    result: &PodResult,
    config: &ChaosSimConfig,
    violations: &mut Vec<InvariantViolation>,
) {
    if result.loop_steps_executed > config.max_loop_steps {
        violations.push(InvariantViolation {
            pod_index,
            kind: InvariantKind::UnboundedLoop,
            detail: format!(
                "loop steps executed ({}) exceeded cap ({})",
                result.loop_steps_executed, config.max_loop_steps
            ),
        });
    }

    if result.turns_played > config.max_turns_per_pod {
        violations.push(InvariantViolation {
            pod_index,
            kind: InvariantKind::UnboundedLoop,
            detail: format!(
                "turns played ({}) exceeded cap ({})",
                result.turns_played, config.max_turns_per_pod
            ),
        });
    }

    if result.max_subgame_depth_reached > config.max_subgame_depth {
        violations.push(InvariantViolation {
            pod_index,
            kind: InvariantKind::UnboundedLoop,
            detail: format!(
                "subgame depth ({}) exceeded cap ({})",
                result.max_subgame_depth_reached, config.max_subgame_depth
            ),
        });
    }

    if state.active_subgame_depth != 0 {
        violations.push(InvariantViolation {
            pod_index,
            kind: InvariantKind::UnboundedLoop,
            detail: format!(
                "subgame stack failed to unwind cleanly: depth={} remaining",
                state.active_subgame_depth
            ),
        });
    }
}

fn check_commander_invariants(
    pod_index: usize,
    state: &PodState,
    violations: &mut Vec<InvariantViolation>,
) {
    for seat in &state.seats {
        let expected_tax = seat.command_zone_casts.saturating_mul(2);
        if seat.commander_tax != expected_tax {
            violations.push(InvariantViolation {
                pod_index,
                kind: InvariantKind::CommanderTaxDrift,
                detail: format!(
                    "player {} commander tax {} != 2 * casts ({expected_tax})",
                    seat.player_id, seat.commander_tax
                ),
            });
        }
        if seat
            .commander_damage_taken
            .iter()
            .any(|(&src, _)| src == seat.player_id)
        {
            // Self-commander damage is permitted by CR 903.10a only if redirected/stolen;
            // in our simulator seats only deal combat damage to opponents.
            violations.push(InvariantViolation {
                pod_index,
                kind: InvariantKind::CommanderDamageInvariant,
                detail: format!(
                    "player {} recorded unexpected self-commander damage",
                    seat.player_id
                ),
            });
        }
    }
}
