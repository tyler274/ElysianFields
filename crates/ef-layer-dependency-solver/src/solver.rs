//! Full CR 613.1-613.11 continuous-effect evaluation pipeline with CR 613.6
//! multi-layer lock-in, CR 613.3 CDA-first ordering, and CR 613.8 dynamic
//! dependency re-evaluation with deterministic cycle breaking.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::dependency::{
    CycleBreakRecord, DependencyEdge, affected_object_ids, build_dependency_graph, effect_exists,
    pick_next_effect,
};
use crate::error::LayerSolverError;
use crate::types::{
    BASIC_LAND_TYPES, BoardState, Color, ContinuousEffect, CounterKind, EffectGroupId, EffectId,
    GameObject, Layer, ObjectFilter, ObjectId, Timestamp, fnv1a_64_hex,
};

/// Single applied effect recorded in the deterministic evaluation trace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppliedStep {
    /// Zero-based execution order across the entire solve.
    pub sequence_index: usize,
    /// Layer or sublayer in which this effect executed.
    pub layer: Layer,
    /// CR citation for the layer.
    pub cr_citation: String,
    /// Whether this step belonged to the CDA partition (CR 613.3).
    pub is_cda: bool,
    /// Identifier of the applied effect.
    pub effect_id: EffectId,
    /// Group identifier (CR 613.6).
    pub group_id: EffectGroupId,
    /// Human-readable label.
    pub label: String,
    /// Timestamp of the effect.
    pub timestamp: Timestamp,
    /// Sorted IDs of objects affected by this step (empty for player/rule effects).
    pub affected_object_ids: Vec<ObjectId>,
    /// True if this step broke a CR 613.8b dependency cycle.
    pub broke_cycle: bool,
}

/// Effect that did not exist when its turn came to apply (e.g., Urborg stripped by Blood Moon).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkippedEffect {
    /// Layer or sublayer where the effect was scheduled.
    pub layer: Layer,
    /// Identifier of the skipped effect.
    pub effect_id: EffectId,
    /// Human-readable label.
    pub label: String,
    /// Explanation of why it was skipped.
    pub reason: String,
}

/// Complete output of evaluating all CR 613 layers on a board state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SolveResult {
    /// Final board state after Layers 1a-7e, CR 613.10, and CR 613.11.
    pub board: BoardState,
    /// Snapshot of copiable object values immediately after Layer 1 (CR 613.2c).
    pub copiable_snapshots: BTreeMap<ObjectId, GameObject>,
    /// Ordered trace of applied continuous-effect steps.
    pub trace: Vec<AppliedStep>,
    /// Effects skipped because they stopped existing before applying.
    pub skipped_effects: Vec<SkippedEffect>,
    /// All CR 613.8a dependency edges observed during scheduling.
    pub dependency_edges: Vec<DependencyEdge>,
    /// Every CR 613.8b dependency-cycle break performed.
    pub cycle_breaks: Vec<CycleBreakRecord>,
    /// Battlefield creatures with toughness `<= 0` (useful for SBA checks like March + Lattice).
    pub zero_toughness_creatures: Vec<ObjectId>,
    /// Deterministic FNV-1a 64-bit hex digest of final state + trace + cycle breaks.
    pub digest_hex: String,
}

/// Evaluates all continuous effects against `initial_board` according to CR 613.1-613.11.
pub fn solve_layers(
    initial_board: &BoardState,
    effects: &[ContinuousEffect],
) -> Result<SolveResult, LayerSolverError> {
    validate_inputs(initial_board, effects)?;

    let mut board = initial_board.clone();
    let mut locked_groups: BTreeMap<EffectGroupId, BTreeSet<ObjectId>> = BTreeMap::new();
    let mut copiable_snapshots: BTreeMap<ObjectId, GameObject> = BTreeMap::new();
    let mut trace = Vec::new();
    let mut skipped_effects = Vec::new();
    let mut all_edges: BTreeSet<DependencyEdge> = BTreeSet::new();
    let mut cycle_breaks = Vec::new();

    for layer in Layer::all_ordered() {
        let layer_effects: Vec<&ContinuousEffect> =
            effects.iter().filter(|e| e.layer == layer).collect();

        if !layer_effects.is_empty() {
            if layer.partitions_cda_first() {
                let cdas: Vec<&ContinuousEffect> =
                    layer_effects.iter().copied().filter(|e| e.is_cda).collect();
                let non_cdas: Vec<&ContinuousEffect> = layer_effects
                    .iter()
                    .copied()
                    .filter(|e| !e.is_cda)
                    .collect();

                schedule_partition(
                    layer,
                    cdas,
                    &mut board,
                    &mut locked_groups,
                    &mut trace,
                    &mut skipped_effects,
                    &mut all_edges,
                    &mut cycle_breaks,
                );
                schedule_partition(
                    layer,
                    non_cdas,
                    &mut board,
                    &mut locked_groups,
                    &mut trace,
                    &mut skipped_effects,
                    &mut all_edges,
                    &mut cycle_breaks,
                );
            } else {
                schedule_partition(
                    layer,
                    layer_effects,
                    &mut board,
                    &mut locked_groups,
                    &mut trace,
                    &mut skipped_effects,
                    &mut all_edges,
                    &mut cycle_breaks,
                );
            }
        }

        // CR 613.2c: capture copiable values immediately after Layer 1 finishes.
        if layer == Layer::Layer1b {
            copiable_snapshots.clone_from(&board.objects);
        }

        // Automatic implicit Layer 6 keyword-counter and Layer 7d stat-counter phases.
        // Skip objects that already received explicit timestamped counter effects or
        // had all abilities removed (prevents double-application and resurrection after Humility).
        if layer == Layer::Layer6 {
            let explicit_kw_objects: BTreeSet<ObjectId> = trace
                .iter()
                .filter(|s| s.layer == Layer::Layer6)
                .filter_map(|s| {
                    effects
                        .iter()
                        .find(|e| e.effect_id == s.effect_id)
                        .and_then(|e| match &e.operation {
                            crate::types::EffectOperation::ApplyKeywordCounters => {
                                Some(&s.affected_object_ids)
                            }
                            _ => None,
                        })
                })
                .flat_map(|ids| ids.iter().copied())
                .collect();
            let stripped_objects: BTreeSet<ObjectId> = trace
                .iter()
                .filter(|s| s.layer == Layer::Layer6)
                .filter_map(|s| {
                    effects
                        .iter()
                        .find(|e| e.effect_id == s.effect_id)
                        .and_then(|e| match &e.operation {
                            crate::types::EffectOperation::RemoveAllAbilities => {
                                Some(&s.affected_object_ids)
                            }
                            _ => None,
                        })
                })
                .flat_map(|ids| ids.iter().copied())
                .collect();
            apply_implicit_keyword_counters(&mut board, &explicit_kw_objects, &stripped_objects);
        } else if layer == Layer::Layer7d {
            let explicit_stat_objects: BTreeSet<ObjectId> = trace
                .iter()
                .filter(|s| s.layer == Layer::Layer7d || s.layer == Layer::Layer7c)
                .filter_map(|s| {
                    effects
                        .iter()
                        .find(|e| e.effect_id == s.effect_id)
                        .and_then(|e| match &e.operation {
                            crate::types::EffectOperation::ApplyStatCounters => {
                                Some(&s.affected_object_ids)
                            }
                            _ => None,
                        })
                })
                .flat_map(|ids| ids.iter().copied())
                .collect();
            apply_implicit_stat_counters(&mut board, &explicit_stat_objects);
        }
    }

    let zero_toughness_creatures: Vec<ObjectId> = board
        .objects
        .values()
        .filter(|obj| obj.is_creature_on_battlefield() && obj.toughness <= 0)
        .map(|obj| obj.object_id)
        .collect();

    let dependency_edges: Vec<DependencyEdge> = all_edges.into_iter().collect();
    let digest_hex = compute_solve_digest(&board, &trace, &dependency_edges, &cycle_breaks);

    Ok(SolveResult {
        board,
        copiable_snapshots,
        trace,
        skipped_effects,
        dependency_edges,
        cycle_breaks,
        zero_toughness_creatures,
        digest_hex,
    })
}

/// Checks whether two objects share at least one color after Layer 5 (e.g., Grindstone + Painter's Servant).
#[must_use]
pub fn objects_share_color(board: &BoardState, obj_a: ObjectId, obj_b: ObjectId) -> bool {
    match (board.objects.get(&obj_a), board.objects.get(&obj_b)) {
        (Some(a), Some(b)) => a.colors.shares_color_with(&b.colors),
        _ => false,
    }
}

fn validate_inputs(
    board: &BoardState,
    effects: &[ContinuousEffect],
) -> Result<(), LayerSolverError> {
    let mut seen_objects = BTreeSet::new();
    for (&key, obj) in &board.objects {
        if !seen_objects.insert(key)
            || (obj.object_id != key && !seen_objects.insert(obj.object_id))
        {
            return Err(LayerSolverError::DuplicateObjectId {
                object_id: obj.object_id,
            });
        }
    }

    let mut seen_effects = BTreeSet::new();
    for effect in effects {
        if !seen_effects.insert(effect.effect_id) {
            return Err(LayerSolverError::DuplicateEffectId {
                effect_id: effect.effect_id,
            });
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn schedule_partition(
    layer: Layer,
    mut remaining: Vec<&ContinuousEffect>,
    board: &mut BoardState,
    locked_groups: &mut BTreeMap<EffectGroupId, BTreeSet<ObjectId>>,
    trace: &mut Vec<AppliedStep>,
    skipped_effects: &mut Vec<SkippedEffect>,
    all_edges: &mut BTreeSet<DependencyEdge>,
    cycle_breaks: &mut Vec<CycleBreakRecord>,
) {
    while !remaining.is_empty() {
        // First prune effects that no longer exist on the live board (CR 613.8c).
        let mut alive = Vec::with_capacity(remaining.len());
        for eff in remaining {
            if effect_exists(eff, board, locked_groups) {
                alive.push(eff);
            } else {
                skipped_effects.push(SkippedEffect {
                    layer,
                    effect_id: eff.effect_id,
                    label: eff.label.clone(),
                    reason: "effect no longer exists (source zone or ability removed)".to_owned(),
                });
            }
        }
        remaining = alive;
        if remaining.is_empty() {
            break;
        }

        // Re-evaluate dependency graph after every single application (CR 613.8c).
        let graph = build_dependency_graph(&remaining, board, locked_groups, apply_effect);
        for edge in &graph.edges {
            let _ = all_edges.insert(edge.clone());
        }

        let Some((chosen_id, cycle_record)) = pick_next_effect(layer, &remaining, &graph) else {
            break;
        };

        let Some(pos) = remaining.iter().position(|e| e.effect_id == chosen_id) else {
            break;
        };
        let eff = remaining.remove(pos);
        let affected: Vec<ObjectId> = affected_object_ids(eff, board, locked_groups)
            .into_iter()
            .collect();

        apply_effect(eff, board, locked_groups);

        let broke_cycle = if let Some(record) = cycle_record {
            cycle_breaks.push(record);
            true
        } else {
            false
        };

        trace.push(AppliedStep {
            sequence_index: trace.len(),
            layer,
            cr_citation: layer.cr_citation().to_owned(),
            is_cda: eff.is_cda,
            effect_id: eff.effect_id,
            group_id: eff.group_id,
            label: eff.label.clone(),
            timestamp: eff.timestamp,
            affected_object_ids: affected,
            broke_cycle,
        });
    }
}

/// Applies a single continuous effect to `board`, recording CR 613.6 group lock-in.
pub fn apply_effect(
    effect: &ContinuousEffect,
    board: &mut BoardState,
    locked_groups: &mut BTreeMap<EffectGroupId, BTreeSet<ObjectId>>,
) {
    if !effect_exists(effect, board, locked_groups) {
        return;
    }

    if !effect.layer.is_object_layer() {
        apply_operation_non_object(&effect.operation, board);
        return;
    }

    let targets = affected_object_ids(effect, board, locked_groups);
    locked_groups
        .entry(effect.group_id)
        .or_insert_with(|| targets.clone());

    // Pre-resolve dynamic source reads before mutating target objects.
    let copy_source = match &effect.operation {
        crate::types::EffectOperation::CopyFromObject { source_object_id } => {
            board.objects.get(source_object_id).cloned()
        }
        _ => None,
    };
    let dynamic_color = match &effect.operation {
        crate::types::EffectOperation::AddColorFromSourceText {
            source_object_id,
            text_key,
            fallback,
        } => {
            let word = board
                .objects
                .get(source_object_id)
                .and_then(|o| o.text_words.get(text_key))
                .map(String::as_str);
            Some(parse_color_word(word, *fallback))
        }
        _ => None,
    };

    // Unwrap conditional operations against the live board before mutating targets.
    let resolved_op = resolve_conditional(&effect.operation, board);
    let Some(op) = resolved_op else {
        return;
    };

    for id in targets {
        if let Some(obj) = board.objects.get_mut(&id) {
            apply_operation_to_object(op, obj, copy_source.as_ref(), dynamic_color);
        }
    }
}

/// Hard depth limit for chained `EffectOperation::Conditional` wrappers.
const MAX_CONDITIONAL_DEPTH: usize = 64;

fn resolve_conditional<'a>(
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

fn apply_operation_non_object(op: &crate::types::EffectOperation, board: &mut BoardState) {
    let Some(resolved) = resolve_conditional(op, board) else {
        return;
    };
    match resolved {
        crate::types::EffectOperation::AddPlayerTrait {
            player_id,
            trait_name,
        } => {
            if let Some(player) = board.players.get_mut(player_id) {
                let _ = player.traits.insert(trait_name.clone());
            }
        }
        crate::types::EffectOperation::AddGameRule {
            rule_name,
            cost_modifier,
            parameter,
            max_hand_size_override,
        } => {
            let _ = board.rules.active_rules.insert(rule_name.clone());
            if let Some(cost) = cost_modifier {
                board.rules.cost_modifiers.push(cost.clone());
            }
            if let Some((k, v)) = parameter {
                board.rules.parameters.insert(k.clone(), v.clone());
            }
            if let Some((player_id, limit)) = max_hand_size_override
                && let Some(player) = board.players.get_mut(player_id)
            {
                player.max_hand_size = *limit;
            }
        }
        _ => {}
    }
}

fn apply_operation_to_object(
    op: &crate::types::EffectOperation,
    obj: &mut GameObject,
    copy_source: Option<&GameObject>,
    dynamic_color: Option<Color>,
) {
    use crate::types::EffectOperation;

    match op {
        EffectOperation::CopyFromObject { .. } => {
            if let Some(src) = copy_source {
                obj.name.clone_from(&src.name);
                obj.mana_value = src.mana_value;
                obj.supertypes.clone_from(&src.supertypes);
                obj.card_types.clone_from(&src.card_types);
                obj.subtypes.clone_from(&src.subtypes);
                obj.colors.clone_from(&src.colors);
                obj.abilities.clone_from(&src.abilities);
                obj.power = src.power;
                obj.toughness = src.toughness;
            }
        }
        EffectOperation::CopyLiteral {
            name,
            mana_value,
            supertypes,
            card_types,
            subtypes,
            colors,
            abilities,
            power,
            toughness,
        } => {
            obj.name.clone_from(name);
            obj.mana_value = *mana_value;
            obj.supertypes.clone_from(supertypes);
            obj.card_types.clone_from(card_types);
            obj.subtypes.clone_from(subtypes);
            obj.colors.clone_from(colors);
            obj.abilities.clone_from(abilities);
            obj.power = *power;
            obj.toughness = *toughness;
        }
        EffectOperation::FaceDown2x2 => {
            obj.name.clear();
            obj.mana_value = 0;
            obj.supertypes.clear();
            obj.card_types = BTreeSet::from(["Creature".to_owned()]);
            obj.subtypes.clear();
            obj.colors.colors.clear();
            obj.abilities.clear();
            obj.power = 2;
            obj.toughness = 2;
            let _ = obj.status_tags.insert("face_down".to_owned());
        }
        EffectOperation::ChangeController(new_controller) => {
            obj.controller = *new_controller;
        }
        EffectOperation::ReplaceText(rep) => {
            let should_replace = match &rep.from {
                Some(expected) => obj.text_words.get(&rep.key).is_some_and(|v| v == expected),
                None => true,
            };
            if should_replace {
                obj.text_words.insert(rep.key.clone(), rep.to.clone());
            }
        }
        EffectOperation::AddSupertype(st) => {
            let _ = obj.supertypes.insert(st.clone());
        }
        EffectOperation::AddCardType(ty) => {
            let _ = obj.card_types.insert(ty.clone());
        }
        EffectOperation::RemoveCardType(ty) => {
            let _ = obj.card_types.remove(ty);
        }
        EffectOperation::SetCardTypes(types) => {
            obj.card_types.clone_from(types);
        }
        EffectOperation::AddSubtype(sub) => {
            let _ = obj.subtypes.insert(sub.clone());
        }
        EffectOperation::RemoveSubtype(sub) => {
            let _ = obj.subtypes.remove(sub);
        }
        EffectOperation::SetSubtypes(subtypes) => {
            obj.subtypes.clone_from(subtypes);
        }
        EffectOperation::SetLandSubtypesAndStripAbilities {
            subtypes,
            granted_ability,
        } => {
            // Preserve non-land subtypes? Per CR 305.7, setting land subtypes replaces existing land subtypes
            // and removes abilities generated from rules text.
            obj.subtypes.clone_from(subtypes);
            obj.abilities.clear();
            let _ = obj
                .status_tags
                .insert("has_lost_printed_abilities".to_owned());
            if let Some(mana_ability) = granted_ability {
                let _ = obj.abilities.insert(mana_ability.clone());
            }
        }
        EffectOperation::AddAllBasicLandTypes => {
            for basic in BASIC_LAND_TYPES {
                let _ = obj.subtypes.insert(basic.to_owned());
            }
        }
        EffectOperation::AddColor(color) => {
            obj.colors.insert(*color);
        }
        EffectOperation::AddColorFromSourceText { .. } => {
            if let Some(color) = dynamic_color {
                obj.colors.insert(color);
            }
        }
        EffectOperation::SetColors(colors) => {
            obj.colors.clone_from(colors);
        }
        EffectOperation::GrantAbility(ability) => {
            if !obj.cant_have_abilities.contains(ability) {
                let _ = obj.abilities.insert(ability.clone());
            }
        }
        EffectOperation::ApplyKeywordCounters => {
            apply_keyword_counters_to_object(obj);
        }
        EffectOperation::RemoveAbility(ability) => {
            let _ = obj.abilities.remove(ability);
        }
        EffectOperation::RemoveAllAbilities => {
            obj.abilities.clear();
        }
        EffectOperation::CantHaveAbility(ability) => {
            let _ = obj.cant_have_abilities.insert(ability.clone());
            let _ = obj.abilities.remove(ability);
        }
        EffectOperation::SetCdaPt { power, toughness }
        | EffectOperation::SetBasePt { power, toughness } => {
            obj.power = *power;
            obj.toughness = *toughness;
        }
        EffectOperation::SetBasePtToManaValue => {
            obj.power = obj.mana_value;
            obj.toughness = obj.mana_value;
        }
        EffectOperation::ModifyPt {
            power_delta,
            toughness_delta,
        } => {
            obj.power = obj.power.saturating_add(*power_delta);
            obj.toughness = obj.toughness.saturating_add(*toughness_delta);
        }
        EffectOperation::ApplyStatCounters => {
            apply_stat_counters_to_object(obj);
        }
        EffectOperation::SwitchPt => {
            std::mem::swap(&mut obj.power, &mut obj.toughness);
        }
        EffectOperation::AddPlayerTrait { .. }
        | EffectOperation::AddGameRule { .. }
        | EffectOperation::Conditional { .. } => {}
    }
}

fn apply_implicit_keyword_counters(
    board: &mut BoardState,
    explicit_kw_objects: &BTreeSet<ObjectId>,
    stripped_objects: &BTreeSet<ObjectId>,
) {
    let ids: Vec<ObjectId> = board.objects.keys().copied().collect();
    for id in ids {
        if explicit_kw_objects.contains(&id) || stripped_objects.contains(&id) {
            continue;
        }
        if let Some(obj) = board.objects.get_mut(&id) {
            apply_keyword_counters_to_object(obj);
        }
    }
}

fn apply_keyword_counters_to_object(obj: &mut GameObject) {
    let kws: Vec<String> = obj
        .counters
        .iter()
        .filter_map(|(kind, &count)| match kind {
            CounterKind::Keyword(kw) if count > 0 => Some(kw.clone()),
            _ => None,
        })
        .collect();
    for kw in kws {
        if !obj.cant_have_abilities.contains(&kw) {
            let _ = obj.abilities.insert(kw);
        }
    }
}

fn apply_implicit_stat_counters(
    board: &mut BoardState,
    explicit_stat_objects: &BTreeSet<ObjectId>,
) {
    let ids: Vec<ObjectId> = board.objects.keys().copied().collect();
    for id in ids {
        if explicit_stat_objects.contains(&id) {
            continue;
        }
        if let Some(obj) = board.objects.get_mut(&id)
            && obj.is_creature_on_battlefield()
        {
            apply_stat_counters_to_object(obj);
        }
    }
}

fn apply_stat_counters_to_object(obj: &mut GameObject) {
    let plus = obj
        .counters
        .get(&CounterKind::PlusOnePlusOne)
        .copied()
        .unwrap_or(0);
    let minus = obj
        .counters
        .get(&CounterKind::MinusOneMinusOne)
        .copied()
        .unwrap_or(0);
    let diff = i64::from(plus) - i64::from(minus);
    let delta = i32::try_from(diff.clamp(i64::from(i32::MIN), i64::from(i32::MAX))).unwrap_or(0);
    obj.power = obj.power.saturating_add(delta);
    obj.toughness = obj.toughness.saturating_add(delta);
}

fn parse_color_word(word: Option<&str>, fallback: Color) -> Color {
    match word.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("white") => Color::White,
        Some("blue") => Color::Blue,
        Some("black") => Color::Black,
        Some("red") => Color::Red,
        Some("green") => Color::Green,
        _ => fallback,
    }
}

fn compute_solve_digest(
    board: &BoardState,
    trace: &[AppliedStep],
    edges: &[DependencyEdge],
    cycle_breaks: &[CycleBreakRecord],
) -> String {
    let payload = serde_json::to_vec(&(board, trace, edges, cycle_breaks)).unwrap_or_default();
    fnv1a_64_hex(&payload)
}

/// Convenience helper checking whether `filter` matches any object inside `board`.
#[must_use]
pub fn board_matching_ids(board: &BoardState, filter: &ObjectFilter) -> Vec<ObjectId> {
    board
        .objects
        .values()
        .filter(|obj| filter.matches(obj))
        .map(|obj| obj.object_id)
        .collect()
}
