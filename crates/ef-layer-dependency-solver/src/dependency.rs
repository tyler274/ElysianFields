//! CR 613.8 dependency graph construction, Tarjan SCC cycle detection, and
//! deterministic timestamp-based cycle breaking.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::types::{
    BoardState, ContinuousEffect, EffectGroupId, EffectId, GameObject, Layer, ObjectId, Timestamp,
};

/// Reason a dependency edge `dependent_id -> prerequisite_id` exists per CR 613.8a.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DependencyReason {
    /// Applying the prerequisite would change the dependent effect's text (or source text word).
    ChangesText,
    /// Applying the prerequisite would create or remove the dependent effect.
    ChangesExistence,
    /// Applying the prerequisite would change the set of objects the dependent effect applies to.
    ChangesAffectedSet,
    /// Applying the prerequisite would change what the dependent effect does to at least one object.
    ChangesOutcome,
}

/// Directed edge asserting `dependent_id` depends on `prerequisite_id` (so `prerequisite_id` applies first).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct DependencyEdge {
    /// Layer or sublayer in which both effects compete.
    pub layer: Layer,
    /// Effect that waits.
    pub dependent_id: EffectId,
    /// Effect that must apply first.
    pub prerequisite_id: EffectId,
    /// Concrete CR 613.8a reasons satisfied by counterfactual evaluation.
    pub reasons: Vec<DependencyReason>,
}

/// Record emitted whenever CR 613.8b breaks a dependency cycle via timestamp order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CycleBreakRecord {
    /// Layer or sublayer containing the dependency loop.
    pub layer: Layer,
    /// Sorted IDs of all effects participating in the sink cycle(s).
    pub cycle_member_ids: Vec<EffectId>,
    /// Effect chosen to apply first under timestamp order (with `effect_id` tiebreak).
    pub chosen_effect_id: EffectId,
    /// Timestamp of `chosen_effect_id`.
    pub chosen_timestamp: Timestamp,
    /// CR citation documenting the rule applied.
    pub cr_citation: String,
}

/// Snapshot of the dependency graph for a single scheduling iteration.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DependencyGraph {
    /// Directed dependency edges (`dependent -> prerequisite`).
    pub edges: Vec<DependencyEdge>,
    /// Map from `dependent_id` to sorted prerequisite IDs.
    pub prerequisites: BTreeMap<EffectId, BTreeSet<EffectId>>,
}

/// Computes whether `effect` currently exists on `board`, honoring CR 613.6 lock-in.
#[must_use]
pub fn effect_exists(
    effect: &ContinuousEffect,
    board: &BoardState,
    locked_groups: &BTreeMap<EffectGroupId, BTreeSet<ObjectId>>,
) -> bool {
    if locked_groups.contains_key(&effect.group_id) {
        return true;
    }

    if let Some(required_zone) = effect.required_source_zone {
        let Some(source) = board.objects.get(&effect.source_id) else {
            return false;
        };
        if source.zone != required_zone {
            return false;
        }
        if let Some(required_ability) = &effect.requires_source_ability
            && !source.abilities.contains(required_ability)
        {
            return false;
        }
    } else if let Some(required_ability) = &effect.requires_source_ability {
        let Some(source) = board.objects.get(&effect.source_id) else {
            return false;
        };
        if !source.abilities.contains(required_ability) {
            return false;
        }
    }

    true
}

/// Returns the sorted set of object IDs targeted by `effect` on `board`, honoring CR 613.6 lock-in.
#[must_use]
pub fn affected_object_ids(
    effect: &ContinuousEffect,
    board: &BoardState,
    locked_groups: &BTreeMap<EffectGroupId, BTreeSet<ObjectId>>,
) -> BTreeSet<ObjectId> {
    if !effect.layer.is_object_layer() {
        return BTreeSet::new();
    }
    if let Some(locked) = locked_groups.get(&effect.group_id) {
        return locked
            .iter()
            .copied()
            .filter(|id| board.objects.contains_key(id))
            .collect();
    }
    board
        .objects
        .values()
        .filter(|obj| effect.filter.matches(obj))
        .map(|obj| obj.object_id)
        .collect()
}

/// Checks CR 613.8a dependency: does `dependent` depend on `prerequisite`?
///
/// The caller provides `apply_fn` so dependency inspection reuses the exact
/// same execution semantics as the solver pipeline without divergence.
pub fn evaluate_dependency<F>(
    dependent: &ContinuousEffect,
    prerequisite: &ContinuousEffect,
    board: &BoardState,
    locked_groups: &BTreeMap<EffectGroupId, BTreeSet<ObjectId>>,
    apply_fn: F,
) -> Vec<DependencyReason>
where
    F: Fn(&ContinuousEffect, &mut BoardState, &mut BTreeMap<EffectGroupId, BTreeSet<ObjectId>>),
{
    // CR 613.8a(a): must be in the same layer/sublayer.
    // CR 613.8a(c): neither is a CDA or both are CDAs.
    // Self-dependency is excluded.
    if dependent.effect_id == prerequisite.effect_id
        || dependent.layer != prerequisite.layer
        || dependent.is_cda != prerequisite.is_cda
    {
        return Vec::new();
    }

    let before_exists = effect_exists(dependent, board, locked_groups);
    let before_affected = if before_exists {
        affected_object_ids(dependent, board, locked_groups)
    } else {
        BTreeSet::new()
    };
    let before_text = source_text_snapshot(dependent, board);
    let before_outcome = if before_exists {
        evaluate_semantic_outcome(dependent, board, &before_affected)
    } else {
        BTreeMap::new()
    };

    let mut after_board = board.clone();
    let mut after_locks = locked_groups.clone();
    apply_fn(prerequisite, &mut after_board, &mut after_locks);

    let after_exists = effect_exists(dependent, &after_board, &after_locks);
    let after_affected = if after_exists {
        affected_object_ids(dependent, &after_board, &after_locks)
    } else {
        BTreeSet::new()
    };
    let after_text = source_text_snapshot(dependent, &after_board);
    let after_outcome = if after_exists {
        evaluate_semantic_outcome(dependent, &after_board, &after_affected)
    } else {
        BTreeMap::new()
    };

    let mut reasons = Vec::new();
    if before_text != after_text {
        reasons.push(DependencyReason::ChangesText);
    }
    if before_exists != after_exists {
        reasons.push(DependencyReason::ChangesExistence);
    }
    if before_exists && after_exists && before_affected != after_affected {
        reasons.push(DependencyReason::ChangesAffectedSet);
    }
    if before_exists && after_exists {
        let mut outcome_changed = false;
        for id in before_affected.intersection(&after_affected) {
            if before_outcome.get(id) != after_outcome.get(id) {
                outcome_changed = true;
                break;
            }
        }
        if !dependent.layer.is_object_layer() && before_outcome != after_outcome {
            outcome_changed = true;
        }
        if outcome_changed {
            reasons.push(DependencyReason::ChangesOutcome);
        }
    }

    reasons
}

fn source_text_snapshot(
    effect: &ContinuousEffect,
    board: &BoardState,
) -> Option<BTreeMap<String, String>> {
    board
        .objects
        .get(&effect.source_id)
        .map(|obj| obj.text_words.clone())
}

/// Computes the resolved semantic intent of `effect` for each affected object.
///
/// Using semantic intent instead of raw full-field equality ensures CR 613.8a(b)
/// ("changes what it does") does not fabricate false dependencies between
/// independent effects such as Humility ("remove all abilities") and Flight
/// ("grant flying"), while still accurately detecting dynamic changes caused by
/// `Conditional`, `CopyFromObject`, `AddColorFromSourceText`, `CantHaveAbility`,
/// and `SetBasePtToManaValue`.
fn evaluate_semantic_outcome(
    effect: &ContinuousEffect,
    board: &BoardState,
    affected: &BTreeSet<ObjectId>,
) -> BTreeMap<ObjectId, String> {
    let mut outcomes = BTreeMap::new();
    let Some(resolved) = unwrap_conditional(&effect.operation, board) else {
        return outcomes;
    };

    if !effect.layer.is_object_layer() {
        outcomes.insert(0, format!("{resolved:?}"));
        return outcomes;
    }

    for &id in affected {
        let Some(obj) = board.objects.get(&id) else {
            continue;
        };
        let intent = semantic_intent_for_object(resolved, board, obj);
        outcomes.insert(id, intent);
    }
    outcomes
}

/// Hard depth limit for chained `EffectOperation::Conditional` wrappers.
const MAX_CONDITIONAL_DEPTH: usize = 64;

fn unwrap_conditional<'a>(
    mut op: &'a crate::types::EffectOperation,
    board: &BoardState,
) -> Option<&'a crate::types::EffectOperation> {
    let mut depth = 0usize;
    while let crate::types::EffectOperation::Conditional { condition, inner } = op {
        if depth >= MAX_CONDITIONAL_DEPTH || !condition.is_met(board) {
            return None;
        }
        op = inner;
        depth += 1;
    }
    Some(op)
}

fn semantic_intent_for_object(
    op: &crate::types::EffectOperation,
    board: &BoardState,
    obj: &GameObject,
) -> String {
    use crate::types::EffectOperation;

    match op {
        EffectOperation::CopyFromObject { source_object_id } => {
            format!("copy_from({:?})", board.objects.get(source_object_id))
        }
        EffectOperation::AddColorFromSourceText {
            source_object_id,
            text_key,
            fallback,
        } => {
            let word = board
                .objects
                .get(source_object_id)
                .and_then(|o| o.text_words.get(text_key))
                .cloned();
            format!("add_color_text({word:?},{fallback:?})")
        }
        EffectOperation::GrantAbility(ability) => {
            if obj.cant_have_abilities.contains(ability) {
                format!("grant_blocked({ability})")
            } else {
                format!("grant({ability})")
            }
        }
        EffectOperation::ApplyKeywordCounters => {
            let allowed: Vec<String> = obj
                .counters
                .iter()
                .filter_map(|(k, &c)| match k {
                    crate::types::CounterKind::Keyword(kw)
                        if c > 0 && !obj.cant_have_abilities.contains(kw) =>
                    {
                        Some(kw.clone())
                    }
                    _ => None,
                })
                .collect();
            format!("kw_counters({allowed:?})")
        }
        EffectOperation::SetBasePtToManaValue => {
            format!("set_base_pt({},{})", obj.mana_value, obj.mana_value)
        }
        EffectOperation::ApplyStatCounters => {
            let plus = obj
                .counters
                .get(&crate::types::CounterKind::PlusOnePlusOne)
                .copied()
                .unwrap_or(0);
            let minus = obj
                .counters
                .get(&crate::types::CounterKind::MinusOneMinusOne)
                .copied()
                .unwrap_or(0);
            format!("stat_counters({plus},{minus})")
        }
        other => format!("{other:?}"),
    }
}

/// Builds the full directed dependency graph among `effects` on `board`.
pub fn build_dependency_graph<F>(
    effects: &[&ContinuousEffect],
    board: &BoardState,
    locked_groups: &BTreeMap<EffectGroupId, BTreeSet<ObjectId>>,
    apply_fn: F,
) -> DependencyGraph
where
    F: Fn(&ContinuousEffect, &mut BoardState, &mut BTreeMap<EffectGroupId, BTreeSet<ObjectId>>),
{
    let mut edges = Vec::new();
    let mut prerequisites: BTreeMap<EffectId, BTreeSet<EffectId>> = effects
        .iter()
        .map(|eff| (eff.effect_id, BTreeSet::new()))
        .collect();

    for dep in effects {
        for pre in effects {
            let reasons = evaluate_dependency(dep, pre, board, locked_groups, &apply_fn);
            if !reasons.is_empty() {
                if let Some(set) = prerequisites.get_mut(&dep.effect_id) {
                    let _ = set.insert(pre.effect_id);
                }
                edges.push(DependencyEdge {
                    layer: dep.layer,
                    dependent_id: dep.effect_id,
                    prerequisite_id: pre.effect_id,
                    reasons,
                });
            }
        }
    }

    edges.sort();
    DependencyGraph {
        edges,
        prerequisites,
    }
}

/// Selects the next effect to apply from `remaining` according to CR 613.8b.
///
/// - If one or more effects have no unapplied prerequisites, returns the one
///   with the earliest `(timestamp, effect_id)`.
/// - Otherwise every remaining effect is blocked on a cycle. Uses Tarjan's SCC
///   algorithm to isolate sink SCCs (those with no outgoing dependencies to
///   another SCC), breaks the dependency loop inside those sink SCCs by
///   choosing the earliest `(timestamp, effect_id)`, and returns a
///   [`CycleBreakRecord`].
#[must_use]
pub fn pick_next_effect(
    layer: Layer,
    remaining: &[&ContinuousEffect],
    graph: &DependencyGraph,
) -> Option<(EffectId, Option<CycleBreakRecord>)> {
    if remaining.is_empty() {
        return None;
    }

    let remaining_map: BTreeMap<EffectId, &ContinuousEffect> =
        remaining.iter().map(|e| (e.effect_id, *e)).collect();

    let mut ready: Vec<&ContinuousEffect> = remaining
        .iter()
        .copied()
        .filter(|eff| {
            graph.prerequisites.get(&eff.effect_id).is_none_or(|deps| {
                deps.iter()
                    .all(|dep_id| !remaining_map.contains_key(dep_id))
            })
        })
        .collect();

    if !ready.is_empty() {
        ready.sort_by_key(|e| (e.timestamp, e.effect_id));
        return ready.first().map(|e| (e.effect_id, None));
    }

    // No effect has zero remaining prerequisites: compute sink SCCs via Tarjan.
    let sccs = tarjan_sccs(&remaining_map, graph);
    let mut node_to_scc: BTreeMap<EffectId, usize> = BTreeMap::new();
    for (idx, scc) in sccs.iter().enumerate() {
        for &id in scc {
            node_to_scc.insert(id, idx);
        }
    }

    let mut sink_members = BTreeSet::new();
    for (idx, scc) in sccs.iter().enumerate() {
        let has_external_edge = scc.iter().any(|node| {
            graph.prerequisites.get(node).is_some_and(|deps| {
                deps.iter().any(|pre| {
                    remaining_map.contains_key(pre)
                        && node_to_scc
                            .get(pre)
                            .is_some_and(|&target_idx| target_idx != idx)
                })
            })
        });
        if !has_external_edge {
            for &id in scc {
                let _ = sink_members.insert(id);
            }
        }
    }

    let mut candidates: Vec<&ContinuousEffect> = sink_members
        .iter()
        .filter_map(|id| remaining_map.get(id).copied())
        .collect();
    candidates.sort_by_key(|e| (e.timestamp, e.effect_id));
    let chosen = *candidates.first()?;

    let record = CycleBreakRecord {
        layer,
        cycle_member_ids: sink_members.into_iter().collect(),
        chosen_effect_id: chosen.effect_id,
        chosen_timestamp: chosen.timestamp,
        cr_citation: "CR 613.8b".to_owned(),
    };
    Some((chosen.effect_id, Some(record)))
}

/// Deterministic Tarjan strongly connected components algorithm over `nodes`.
fn tarjan_sccs(
    nodes: &BTreeMap<EffectId, &ContinuousEffect>,
    graph: &DependencyGraph,
) -> Vec<Vec<EffectId>> {
    struct State<'a> {
        nodes: &'a BTreeMap<EffectId, &'a ContinuousEffect>,
        graph: &'a DependencyGraph,
        next_index: usize,
        indices: BTreeMap<EffectId, usize>,
        lowlinks: BTreeMap<EffectId, usize>,
        on_stack: BTreeSet<EffectId>,
        stack: Vec<EffectId>,
        sccs: Vec<Vec<EffectId>>,
    }

    impl State<'_> {
        fn strongconnect(&mut self, v: EffectId) {
            let v_index = self.next_index;
            self.next_index += 1;
            self.indices.insert(v, v_index);
            self.lowlinks.insert(v, v_index);
            self.stack.push(v);
            let _ = self.on_stack.insert(v);

            let neighbors: Vec<EffectId> = self
                .graph
                .prerequisites
                .get(&v)
                .map(|set| {
                    set.iter()
                        .copied()
                        .filter(|id| self.nodes.contains_key(id))
                        .collect()
                })
                .unwrap_or_default();

            for w in neighbors {
                if !self.indices.contains_key(&w) {
                    self.strongconnect(w);
                    if let Some(&w_low) = self.lowlinks.get(&w)
                        && let Some(v_low) = self.lowlinks.get_mut(&v)
                    {
                        *v_low = (*v_low).min(w_low);
                    }
                } else if self.on_stack.contains(&w)
                    && let Some(&w_idx) = self.indices.get(&w)
                    && let Some(v_low) = self.lowlinks.get_mut(&v)
                {
                    *v_low = (*v_low).min(w_idx);
                }
            }

            if self.lowlinks.get(&v) == self.indices.get(&v) {
                let mut scc = Vec::new();
                while let Some(w) = self.stack.pop() {
                    let _ = self.on_stack.remove(&w);
                    scc.push(w);
                    if w == v {
                        break;
                    }
                }
                scc.sort_unstable();
                self.sccs.push(scc);
            }
        }
    }

    let mut state = State {
        nodes,
        graph,
        next_index: 0,
        indices: BTreeMap::new(),
        lowlinks: BTreeMap::new(),
        on_stack: BTreeSet::new(),
        stack: Vec::new(),
        sccs: Vec::new(),
    };

    for &node_id in nodes.keys() {
        if !state.indices.contains_key(&node_id) {
            state.strongconnect(node_id);
        }
    }

    state.sccs
}
