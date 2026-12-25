//! CR 613.8 continuous-effect dependency graph solver across Layers 1–7d.
//!
//! Within each layer, explicit `depends_on` edges are resolved via deterministic
//! Kahn topological sort ordered by `(timestamp, id)`. Cycles (CR 613.8b, such as
//! *Humility* + *Opalescence*) are detected via strongly connected components and
//! broken deterministically in timestamp order with explicit trace entries.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::{
    BaseCharacteristics, ColorIdentity, CounterKind, EffectModification, EffectiveCharacteristics,
    Layer, ObjectId, PtSublayer,
};
use serde::{Deserialize, Serialize};

/// Continuous effect annotated with human label and CR 613.8 dependency edges.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DependentEffect {
    /// Deterministic unique identifier for tie-breaking and dependency references.
    pub id: u64,
    /// Human-readable label for trace inspection.
    pub label: String,
    /// Layer (and optional P/T sublayer) where the effect applies.
    pub layer: Layer,
    /// Monotonic CR 613.7 timestamp assigned when the effect began.
    pub timestamp: u64,
    /// Object targeted by this effect.
    pub target: ObjectId,
    /// IDs of effects that must apply before this effect within the same layer.
    pub depends_on: Vec<u64>,
    /// Characteristic transformation applied by this effect.
    pub modification: EffectModification,
}

/// Reason why an effect occupied its position in the evaluated layer trace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrderReason {
    /// First effect entering a layer (ordered by CR 613.1 layer sequence).
    LayerOrder,
    /// Ordered after its prerequisite via a CR 613.8 dependency edge.
    DependencyEdge,
    /// Participated in a CR 613.8b dependency cycle and fell back to timestamp order.
    TimestampFallbackCycle,
    /// Ordered among independent in-layer effects by CR 613.7 timestamp.
    TimestampOrder,
}

/// Single step recorded during dependency-aware layer evaluation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerTraceEntry {
    /// Zero-based application order index.
    pub step: usize,
    /// Applied effect identifier.
    pub effect_id: u64,
    /// Applied effect label.
    pub label: String,
    /// Layer in which the effect was applied.
    pub layer: Layer,
    /// Timestamp carried by the effect.
    pub timestamp: u64,
    /// Rule rationale determining this step's ordering.
    pub order_reason: OrderReason,
}

/// Full output of [`evaluate_with_dependencies`], including trace and cycles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerEvalReport {
    /// Final computed characteristics after evaluating all applicable layers.
    pub characteristics: EffectiveCharacteristics,
    /// Ordered audit trace of every applied effect.
    pub trace: Vec<LayerTraceEntry>,
    /// Detected CR 613.8b dependency cycles (sorted effect ID lists).
    pub detected_cycles: Vec<Vec<u64>>,
}

/// Evaluates all effects targeting `base.object_id` using CR 613.1 layer ordering,
/// CR 613.8 in-layer dependency resolution, and CR 613.8b cycle fallback.
#[must_use]
pub fn evaluate_with_dependencies(
    base: BaseCharacteristics,
    effects: &[DependentEffect],
) -> LayerEvalReport {
    let mut by_layer: BTreeMap<Layer, Vec<&DependentEffect>> = BTreeMap::new();
    for eff in effects {
        if eff.target == base.object_id {
            by_layer.entry(eff.layer).or_default().push(eff);
        }
    }

    let mut name = base.name;
    let mut controller = base.controller;
    let mut types = base.types;
    let mut colors = base.colors;
    let mut keywords = base.keywords;
    let mut power = base.power;
    let mut toughness = base.toughness;
    let mut text_tags = base.text_tags;
    let mut applied_effect_ids = Vec::new();
    let mut trace = Vec::new();
    let mut detected_cycles = Vec::new();

    let mut counters_applied = false;
    let counter_delta = stat_counter_delta(&base.counters);

    for (layer, layer_effects) in by_layer {
        if !counters_applied && layer >= Layer::PowerToughness(PtSublayer::SwitchPt) {
            power = power.saturating_add(counter_delta);
            toughness = toughness.saturating_add(counter_delta);
            counters_applied = true;
        }

        let (ordered, mut cycles) = resolve_layer_order(&layer_effects);
        detected_cycles.append(&mut cycles);

        for (eff, reason) in ordered {
            match &eff.modification {
                EffectModification::CopyFrom {
                    name: copy_name,
                    types: copy_types,
                    colors: copy_colors,
                    keywords: copy_keywords,
                    power: copy_power,
                    toughness: copy_toughness,
                } => {
                    name.clone_from(copy_name);
                    types.clone_from(copy_types);
                    colors = *copy_colors;
                    keywords.clone_from(copy_keywords);
                    power = *copy_power;
                    toughness = *copy_toughness;
                }
                EffectModification::ChangeController(new_controller) => {
                    controller = *new_controller;
                }
                EffectModification::AddTextTag(tag) => {
                    text_tags.push(tag.clone());
                }
                EffectModification::AddType(ty) => {
                    if !types.contains(ty) {
                        types.push(ty.clone());
                    }
                }
                EffectModification::RemoveType(ty) => {
                    types.retain(|existing| existing != ty);
                }
                EffectModification::SetTypes(new_types) => {
                    types.clone_from(new_types);
                }
                EffectModification::AddColor(color) => {
                    colors = colors.union(ColorIdentity::from_color(*color));
                }
                EffectModification::SetColors(new_colors) => {
                    colors = *new_colors;
                }
                EffectModification::GrantKeyword(kw) => {
                    let _ = keywords.insert(*kw);
                }
                EffectModification::RemoveKeyword(kw) => {
                    let _ = keywords.remove(kw);
                }
                EffectModification::RemoveAllKeywords => {
                    keywords.clear();
                }
                EffectModification::SetCharacteristicDefiningPt {
                    power: new_power,
                    toughness: new_toughness,
                }
                | EffectModification::SetBasePt {
                    power: new_power,
                    toughness: new_toughness,
                } => {
                    power = *new_power;
                    toughness = *new_toughness;
                }
                EffectModification::ModifyPt {
                    power_delta,
                    toughness_delta,
                } => {
                    power = power.saturating_add(*power_delta);
                    toughness = toughness.saturating_add(*toughness_delta);
                }
                EffectModification::SwitchPt => {
                    std::mem::swap(&mut power, &mut toughness);
                }
            }

            let step = trace.len();
            trace.push(LayerTraceEntry {
                step,
                effect_id: eff.id,
                label: eff.label.clone(),
                layer,
                timestamp: eff.timestamp,
                order_reason: reason,
            });
            applied_effect_ids.push(eff.id);
        }
    }

    if !counters_applied {
        power = power.saturating_add(counter_delta);
        toughness = toughness.saturating_add(counter_delta);
    }

    LayerEvalReport {
        characteristics: EffectiveCharacteristics {
            object_id: base.object_id,
            name,
            controller,
            types,
            colors,
            keywords,
            power,
            toughness,
            text_tags,
            applied_effect_ids,
        },
        trace,
        detected_cycles,
    }
}

fn resolve_layer_order<'a>(
    layer_effects: &[&'a DependentEffect],
) -> (Vec<(&'a DependentEffect, OrderReason)>, Vec<Vec<u64>>) {
    let by_id: BTreeMap<u64, &'a DependentEffect> =
        layer_effects.iter().map(|&eff| (eff.id, eff)).collect();

    let mut deps_by_node: BTreeMap<u64, BTreeSet<u64>> = BTreeMap::new();
    let mut dependents: BTreeMap<u64, BTreeSet<u64>> = BTreeMap::new();
    let mut self_loops: BTreeSet<u64> = BTreeSet::new();

    for &eff in layer_effects {
        let node_deps = deps_by_node.entry(eff.id).or_default();
        let _ = dependents.entry(eff.id).or_default();
        for &dep_id in &eff.depends_on {
            if !by_id.contains_key(&dep_id) {
                continue;
            }
            if dep_id == eff.id {
                let _ = self_loops.insert(eff.id);
                continue;
            }
            let _ = node_deps.insert(dep_id);
            let _ = dependents.entry(dep_id).or_default().insert(eff.id);
        }
    }

    let mut in_degree: BTreeMap<u64, usize> = deps_by_node
        .iter()
        .map(|(&id, deps)| (id, deps.len()))
        .collect();

    let mut cycle_nodes: BTreeSet<u64> = self_loops.clone();
    let mut detected_cycles: Vec<Vec<u64>> = self_loops.into_iter().map(|id| vec![id]).collect();
    for scc in find_nontrivial_sccs(&deps_by_node, &dependents) {
        for &id in &scc {
            let _ = cycle_nodes.insert(id);
        }
        detected_cycles.push(scc);
    }
    detected_cycles.sort();

    let mut ready: BTreeSet<(u64, u64)> = BTreeSet::new();
    for (&id, &deg) in &in_degree {
        if deg == 0 {
            let ts = by_id[&id].timestamp;
            let _ = ready.insert((ts, id));
        }
    }

    let mut remaining: BTreeSet<u64> = by_id.keys().copied().collect();
    let mut ordered = Vec::with_capacity(by_id.len());

    while !remaining.is_empty() {
        let (chosen_id, from_cycle_fallback) = if let Some(&(_, id)) = ready.iter().next() {
            let ts = by_id[&id].timestamp;
            let _ = ready.remove(&(ts, id));
            (id, false)
        } else {
            let fallback = remaining
                .iter()
                .copied()
                .min_by_key(|&id| (by_id[&id].timestamp, id))
                .expect("remaining is non-empty");
            (fallback, true)
        };

        if !remaining.remove(&chosen_id) {
            continue;
        }

        let eff = by_id[&chosen_id];
        let has_in_layer_dep = deps_by_node
            .get(&chosen_id)
            .is_some_and(|deps| !deps.is_empty());

        let reason = if from_cycle_fallback || cycle_nodes.contains(&chosen_id) {
            OrderReason::TimestampFallbackCycle
        } else if has_in_layer_dep {
            OrderReason::DependencyEdge
        } else if ordered.is_empty() {
            OrderReason::LayerOrder
        } else {
            OrderReason::TimestampOrder
        };

        ordered.push((eff, reason));

        if let Some(children) = dependents.get(&chosen_id) {
            for &child in children {
                if !remaining.contains(&child) {
                    continue;
                }
                if let Some(deg) = in_degree.get_mut(&child) {
                    *deg = deg.saturating_sub(1);
                    if *deg == 0 {
                        let ts = by_id[&child].timestamp;
                        let _ = ready.insert((ts, child));
                    }
                }
            }
        }
    }

    (ordered, detected_cycles)
}

fn find_nontrivial_sccs(
    deps: &BTreeMap<u64, BTreeSet<u64>>,
    dependents: &BTreeMap<u64, BTreeSet<u64>>,
) -> Vec<Vec<u64>> {
    struct Tarjan<'a> {
        index: usize,
        indices: BTreeMap<u64, usize>,
        lowlink: BTreeMap<u64, usize>,
        on_stack: BTreeSet<u64>,
        stack: Vec<u64>,
        adjacency: &'a BTreeMap<u64, BTreeSet<u64>>,
        sccs: Vec<Vec<u64>>,
    }

    impl Tarjan<'_> {
        fn visit(&mut self, node: u64) {
            let current = self.index;
            self.index = self.index.saturating_add(1);
            let _ = self.indices.insert(node, current);
            let _ = self.lowlink.insert(node, current);
            self.stack.push(node);
            let _ = self.on_stack.insert(node);

            if let Some(neighbors) = self.adjacency.get(&node) {
                for &next in neighbors {
                    if !self.indices.contains_key(&next) {
                        self.visit(next);
                        let next_low = self.lowlink[&next];
                        if let Some(node_low) = self.lowlink.get_mut(&node) {
                            *node_low = (*node_low).min(next_low);
                        }
                    } else if self.on_stack.contains(&next) {
                        let next_idx = self.indices[&next];
                        if let Some(node_low) = self.lowlink.get_mut(&node) {
                            *node_low = (*node_low).min(next_idx);
                        }
                    }
                }
            }

            if self.lowlink[&node] == self.indices[&node] {
                let mut component = Vec::new();
                while let Some(member) = self.stack.pop() {
                    let _ = self.on_stack.remove(&member);
                    component.push(member);
                    if member == node {
                        break;
                    }
                }
                if component.len() >= 2 {
                    component.sort_unstable();
                    self.sccs.push(component);
                }
            }
        }
    }

    let mut tarjan = Tarjan {
        index: 0,
        indices: BTreeMap::new(),
        lowlink: BTreeMap::new(),
        on_stack: BTreeSet::new(),
        stack: Vec::new(),
        adjacency: dependents,
        sccs: Vec::new(),
    };

    for &node in deps.keys() {
        if !tarjan.indices.contains_key(&node) {
            tarjan.visit(node);
        }
    }

    tarjan.sccs
}

fn stat_counter_delta(counters: &BTreeMap<CounterKind, u32>) -> i32 {
    let plus = counters
        .get(&CounterKind::PlusOnePlusOne)
        .copied()
        .unwrap_or(0);
    let minus = counters
        .get(&CounterKind::MinusOneMinusOne)
        .copied()
        .unwrap_or(0);
    let plus_i32 = i32::try_from(plus).unwrap_or(i32::MAX);
    let minus_i32 = i32::try_from(minus).unwrap_or(i32::MAX);
    plus_i32.saturating_sub(minus_i32)
}
