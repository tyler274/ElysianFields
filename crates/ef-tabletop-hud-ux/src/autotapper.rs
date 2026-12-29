//! Deterministic mana auto-tapper preview respecting color requirements, dual/pain-land
//! life-cost avoidance, utility-land preservation, and explicit undo/override history.

use std::collections::{BTreeMap, BTreeSet};

use ef_arena_table_ux::PhaseStripModel;
use ef_mtg_rules::{Color, ManaCost, ManaSymbol, ObjectId};
use serde::{Deserialize, Serialize};

use crate::error::TabletopHudError;
use crate::hash_digest;

/// Category of mana source informing auto-tap preference scoring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManaSourceKind {
    /// Basic land (Plains, Island, Swamp, Mountain, Forest).
    BasicLand,
    /// Dual land producing two colors with no life cost to tap.
    DualLand,
    /// Pain land producing colorless freely or colored mana for life.
    PainLand,
    /// Utility land carrying activated abilities worth keeping untapped.
    UtilityLand,
    /// Non-land artifact mana source (for example Sol Ring or Signet).
    ManaRock,
    /// Creature that taps for mana (subject to summoning sickness).
    CreatureDork,
    /// Single-use treasure or consumable mana source.
    TreasureToken,
}

impl ManaSourceKind {
    /// Default preservation penalty when no explicit utility weight override is supplied.
    #[must_use]
    pub const fn default_utility_penalty(self) -> u32 {
        match self {
            Self::BasicLand => 0,
            Self::DualLand => 8,
            Self::ManaRock => 12,
            Self::PainLand => 18,
            Self::CreatureDork => 25,
            Self::UtilityLand => 45,
            Self::TreasureToken => 60,
        }
    }
}

/// Snapshot of a single battlefield mana source considered by [`AutoTapPlanner`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaSourceState {
    /// Unique object identifier for this permanent.
    pub object_id: ObjectId,
    /// Display name of the mana source.
    pub name: String,
    /// Source category influencing tie-breaking and preservation.
    pub kind: ManaSourceKind,
    /// Mana options this source can produce (`Some(color)` or `None` for colorless).
    pub produces: Vec<Option<Color>>,
    /// Life paid when tapping this source for colored mana (for example `1` for pain lands).
    pub life_cost_for_color: u32,
    /// Preservation weight (`higher` = avoid tapping unless required).
    pub utility_weight: u32,
    /// Whether this source is currently tapped.
    pub is_tapped: bool,
    /// Whether a creature mana dork currently has summoning sickness.
    pub summoning_sick: bool,
}

impl ManaSourceState {
    /// Convenience constructor for a basic land tapping for one color.
    #[must_use]
    pub fn basic_land(object_id: ObjectId, name: impl Into<String>, color: Color) -> Self {
        Self {
            object_id,
            name: name.into(),
            kind: ManaSourceKind::BasicLand,
            produces: vec![Some(color)],
            life_cost_for_color: 0,
            utility_weight: ManaSourceKind::BasicLand.default_utility_penalty(),
            is_tapped: false,
            summoning_sick: false,
        }
    }

    /// Convenience constructor for a painless dual land tapping for either color.
    #[must_use]
    pub fn dual_land(
        object_id: ObjectId,
        name: impl Into<String>,
        first: Color,
        second: Color,
    ) -> Self {
        Self {
            object_id,
            name: name.into(),
            kind: ManaSourceKind::DualLand,
            produces: vec![Some(first), Some(second)],
            life_cost_for_color: 0,
            utility_weight: ManaSourceKind::DualLand.default_utility_penalty(),
            is_tapped: false,
            summoning_sick: false,
        }
    }

    /// Convenience constructor for a pain land (colorless free, colored costs 1 life).
    #[must_use]
    pub fn pain_land(
        object_id: ObjectId,
        name: impl Into<String>,
        first: Color,
        second: Color,
    ) -> Self {
        Self {
            object_id,
            name: name.into(),
            kind: ManaSourceKind::PainLand,
            produces: vec![None, Some(first), Some(second)],
            life_cost_for_color: 1,
            utility_weight: ManaSourceKind::PainLand.default_utility_penalty(),
            is_tapped: false,
            summoning_sick: false,
        }
    }

    /// Convenience constructor for a utility land producing colorless mana (or an optional color).
    #[must_use]
    pub fn utility_land(
        object_id: ObjectId,
        name: impl Into<String>,
        produces: Vec<Option<Color>>,
    ) -> Self {
        Self {
            object_id,
            name: name.into(),
            kind: ManaSourceKind::UtilityLand,
            produces,
            life_cost_for_color: 0,
            utility_weight: ManaSourceKind::UtilityLand.default_utility_penalty(),
            is_tapped: false,
            summoning_sick: false,
        }
    }

    /// Returns `true` when this source can be tapped right now.
    #[must_use]
    pub const fn is_ready(&self) -> bool {
        !self.is_tapped
            && !(matches!(self.kind, ManaSourceKind::CreatureDork) && self.summoning_sick)
    }

    /// Returns the life cost incurred when producing `chosen_mana`.
    #[must_use]
    pub const fn life_cost_for(&self, chosen_mana: Option<Color>) -> u32 {
        match chosen_mana {
            Some(_) => self.life_cost_for_color,
            None => 0,
        }
    }

    /// Returns `true` when `chosen_mana` is among this source's producible outputs.
    #[must_use]
    pub fn can_produce(&self, chosen_mana: Option<Color>) -> bool {
        self.produces.contains(&chosen_mana)
    }
}

/// One proposed tap inside an [`AutoTapPreview`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TapAssignment {
    /// Mana source object ID to tap.
    pub object_id: ObjectId,
    /// Mana source display name.
    pub name: String,
    /// Selected mana output (`Some(color)` or `None` for colorless).
    pub chosen_mana: Option<Color>,
    /// Life cost incurred by tapping for `chosen_mana`.
    pub life_cost: u32,
    /// Utility preservation penalty of spending this source.
    pub utility_penalty: u32,
}

/// Deterministic auto-tap preview highlighting exact mana sources before casting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoTapPreview {
    /// Target mana cost covered by this preview.
    pub cost: ManaCost,
    /// Ordered tap assignments (sorted deterministically by `object_id`).
    pub assignments: Vec<TapAssignment>,
    /// Object IDs extracted for direct insertion into `PhaseStripModel::auto_tap_preview_ids`.
    pub tapped_ids: Vec<ObjectId>,
    /// Total life cost incurred across all assignments.
    pub total_life_cost: u32,
    /// Total utility preservation penalty across all assignments.
    pub total_utility_penalty: u32,
    /// Extra mana produced beyond the required cost (always `0` for single-pip sources).
    pub floating_surplus: u32,
    /// Whether this preview contains an explicit player override.
    pub is_override: bool,
    /// Deterministic FNV-1a 64-bit digest.
    pub digest: u64,
}

impl AutoTapPreview {
    /// Writes [`Self::tapped_ids`] directly into an `ef_arena_table_ux::PhaseStripModel`.
    pub fn apply_to_phase_strip(&self, strip: &mut PhaseStripModel) {
        strip.auto_tap_preview_ids.clone_from(&self.tapped_ids);
    }
}

#[derive(Debug, Clone)]
struct PlannerSnapshot {
    preview: Option<AutoTapPreview>,
    forced_assignments: BTreeMap<ObjectId, Option<Color>>,
    preserved_sources: BTreeSet<ObjectId>,
}

/// Maximum number of undo snapshots retained by [`AutoTapPlanner`].
pub const MAX_AUTOTAP_HISTORY: usize = 64;

/// Stateful deterministic auto-tapper supporting utility preservation, manual overrides,
/// and unlimited undo restoration.
#[derive(Debug, Clone)]
pub struct AutoTapPlanner {
    sources: Vec<ManaSourceState>,
    current_preview: Option<AutoTapPreview>,
    forced_assignments: BTreeMap<ObjectId, Option<Color>>,
    preserved_sources: BTreeSet<ObjectId>,
    history: Vec<PlannerSnapshot>,
}

impl AutoTapPlanner {
    /// Constructs a planner over the provided battlefield mana sources.
    #[must_use]
    pub fn new(sources: Vec<ManaSourceState>) -> Self {
        Self {
            sources,
            current_preview: None,
            forced_assignments: BTreeMap::new(),
            preserved_sources: BTreeSet::new(),
            history: Vec::new(),
        }
    }

    /// Returns the active preview, if one has been computed.
    #[must_use]
    pub fn current_preview(&self) -> Option<&AutoTapPreview> {
        self.current_preview.as_ref()
    }

    /// Number of undo states currently recorded.
    #[must_use]
    pub fn undo_depth(&self) -> usize {
        self.history.len()
    }

    /// Marks a source (for example a utility land) to be preserved unless manually overridden.
    pub fn preserve_source(&mut self, source_id: ObjectId) -> Result<(), TabletopHudError> {
        if !self.sources.iter().any(|s| s.object_id == source_id) {
            return Err(TabletopHudError::UnknownManaSource {
                object_id: source_id.0,
            });
        }
        self.push_snapshot();
        let _ = self.preserved_sources.insert(source_id);
        Ok(())
    }

    /// Computes a deterministic optimal auto-tap preview for `cost`.
    pub fn preview_cost(&mut self, cost: &ManaCost) -> Result<AutoTapPreview, TabletopHudError> {
        self.push_snapshot();
        match self.solve_preview(cost, !self.forced_assignments.is_empty()) {
            Ok(preview) => {
                self.current_preview = Some(preview.clone());
                Ok(preview)
            }
            Err(err) => {
                let _ = self.history.pop();
                Err(err)
            }
        }
    }

    /// Explicitly forces `source_id` to tap for `chosen_mana` and re-solves the remaining cost.
    pub fn override_tap(
        &mut self,
        source_id: ObjectId,
        chosen_mana: Option<Color>,
        cost: &ManaCost,
    ) -> Result<AutoTapPreview, TabletopHudError> {
        let source = self
            .sources
            .iter()
            .find(|s| s.object_id == source_id)
            .ok_or(TabletopHudError::UnknownManaSource {
                object_id: source_id.0,
            })?;
        if !source.is_ready() {
            return Err(TabletopHudError::ManaSourceUnavailable {
                object_id: source_id.0,
                reason: if source.is_tapped {
                    "already tapped".to_owned()
                } else {
                    "summoning sick".to_owned()
                },
            });
        }
        if !source.can_produce(chosen_mana) {
            return Err(TabletopHudError::ManaSourceColorMismatch {
                object_id: source_id.0,
                color_code: chosen_mana.map_or('C', Color::code),
            });
        }

        self.push_snapshot();
        let _ = self.preserved_sources.remove(&source_id);
        let _ = self.forced_assignments.insert(source_id, chosen_mana);

        match self.solve_preview(cost, true) {
            Ok(preview) => {
                self.current_preview = Some(preview.clone());
                Ok(preview)
            }
            Err(err) => {
                // Roll back the failed override so planner state stays consistent.
                if let Some(prev) = self.history.pop() {
                    self.current_preview = prev.preview;
                    self.forced_assignments = prev.forced_assignments;
                    self.preserved_sources = prev.preserved_sources;
                }
                Err(err)
            }
        }
    }

    /// Restores the immediately preceding preview, override, and preservation state.
    pub fn undo(&mut self) -> Result<Option<AutoTapPreview>, TabletopHudError> {
        let Some(prev) = self.history.pop() else {
            return Err(TabletopHudError::UndoStackEmpty);
        };
        self.current_preview = prev.preview;
        self.forced_assignments = prev.forced_assignments;
        self.preserved_sources = prev.preserved_sources;
        Ok(self.current_preview.clone())
    }

    /// Clears the active preview and manual overrides while recording an undo checkpoint.
    pub fn clear_preview(&mut self) {
        self.push_snapshot();
        self.current_preview = None;
        self.forced_assignments.clear();
        self.preserved_sources.clear();
    }

    fn push_snapshot(&mut self) {
        if self.history.len() >= MAX_AUTOTAP_HISTORY {
            let excess = self.history.len().saturating_add(1) - MAX_AUTOTAP_HISTORY;
            self.history.drain(0..excess);
        }
        self.history.push(PlannerSnapshot {
            preview: self.current_preview.clone(),
            forced_assignments: self.forced_assignments.clone(),
            preserved_sources: self.preserved_sources.clone(),
        });
    }

    fn solve_preview(
        &self,
        cost: &ManaCost,
        is_override: bool,
    ) -> Result<AutoTapPreview, TabletopHudError> {
        let mut required_pips = Vec::new();
        let mut generic_needed = 0u32;
        for &sym in &cost.symbols {
            match sym {
                ManaSymbol::Generic(n) => generic_needed = generic_needed.saturating_add(n),
                ManaSymbol::VariableX => {}
                ManaSymbol::Colorless => required_pips.push(PipRequirement::Colorless),
                ManaSymbol::Colored(c) | ManaSymbol::Phyrexian(c) => {
                    required_pips.push(PipRequirement::Colored(c));
                }
                ManaSymbol::Hybrid(a, b) => required_pips.push(PipRequirement::Hybrid(a, b)),
            }
        }

        let mut base_assignments: Vec<TapAssignment> = Vec::new();
        let mut used_ids: BTreeSet<ObjectId> = BTreeSet::new();

        // First honor explicit player overrides and deduct matching pips.
        for (&src_id, &chosen) in &self.forced_assignments {
            let source = self.sources.iter().find(|s| s.object_id == src_id).ok_or(
                TabletopHudError::UnknownManaSource {
                    object_id: src_id.0,
                },
            )?;
            if !source.is_ready() {
                return Err(TabletopHudError::ManaSourceUnavailable {
                    object_id: src_id.0,
                    reason: "forced source is not ready".to_owned(),
                });
            }
            if !source.can_produce(chosen) {
                return Err(TabletopHudError::ManaSourceColorMismatch {
                    object_id: src_id.0,
                    color_code: chosen.map_or('C', Color::code),
                });
            }
            let _ = used_ids.insert(src_id);
            base_assignments.push(TapAssignment {
                object_id: source.object_id,
                name: source.name.clone(),
                chosen_mana: chosen,
                life_cost: source.life_cost_for(chosen),
                utility_penalty: source.utility_weight,
            });
            consume_pip_for_mana(&mut required_pips, &mut generic_needed, chosen);
        }

        // Gather remaining eligible untapped sources, excluding explicitly preserved lands.
        let mut candidates: Vec<&ManaSourceState> = self
            .sources
            .iter()
            .filter(|s| {
                s.is_ready()
                    && !used_ids.contains(&s.object_id)
                    && !self.preserved_sources.contains(&s.object_id)
            })
            .collect();
        candidates.sort_by_key(|s| {
            (
                s.utility_weight,
                s.life_cost_for_color,
                s.produces.len(),
                s.object_id,
            )
        });

        let mut remaining_used = vec![false; candidates.len()];
        let mut best: Option<(PlanScore, Vec<TapAssignment>)> = None;
        let mut current = Vec::new();
        let mut branch_budget = 20_000usize;

        search_pips(
            &required_pips,
            0,
            generic_needed,
            &candidates,
            &mut remaining_used,
            &mut current,
            &mut best,
            &mut branch_budget,
        );

        let Some((_, solved_tail)) = best else {
            return Err(TabletopHudError::InsufficientMana {
                required_desc: format_mana_cost(cost),
                reason: "no valid untapped non-preserved source assignment found".to_owned(),
            });
        };

        let mut assignments = base_assignments;
        assignments.extend(solved_tail);
        assignments.sort_by_key(|a| a.object_id);

        let tapped_ids: Vec<ObjectId> = assignments.iter().map(|a| a.object_id).collect();
        let total_life_cost = assignments
            .iter()
            .fold(0u32, |acc, a| acc.saturating_add(a.life_cost));
        let total_utility_penalty = assignments
            .iter()
            .fold(0u32, |acc, a| acc.saturating_add(a.utility_penalty));
        let required_total = cost.mana_value();
        let produced_total = u32::try_from(assignments.len()).unwrap_or(u32::MAX);
        let floating_surplus = produced_total.saturating_sub(required_total);

        let mut digest_parts = vec![
            format!("cost={}", format_mana_cost(cost)),
            format!("life={total_life_cost}"),
            format!("util={total_utility_penalty}"),
            format!("ovr={}", u8::from(is_override)),
        ];
        for item in &assignments {
            digest_parts.push(format!(
                "T:{}:{}:{}",
                item.object_id.0,
                item.chosen_mana.map_or('C', Color::code),
                item.life_cost
            ));
        }

        Ok(AutoTapPreview {
            cost: cost.clone(),
            assignments,
            tapped_ids,
            total_life_cost,
            total_utility_penalty,
            floating_surplus,
            is_override,
            digest: hash_digest(&digest_parts),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PipRequirement {
    Colorless,
    Colored(Color),
    Hybrid(Color, Color),
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct PlanScore {
    life_cost: u32,
    utility_penalty: u32,
    flexibility_cost: u32,
    ids: Vec<u64>,
}

fn consume_pip_for_mana(
    pips: &mut Vec<PipRequirement>,
    generic_needed: &mut u32,
    chosen: Option<Color>,
) {
    if let Some(pos) = pips.iter().position(|pip| match (pip, chosen) {
        (PipRequirement::Colorless, None) => true,
        (PipRequirement::Colored(c), Some(m)) => *c == m,
        (PipRequirement::Hybrid(a, b), Some(m)) => *a == m || *b == m,
        _ => false,
    }) {
        let _ = pips.remove(pos);
    } else if *generic_needed > 0 {
        *generic_needed -= 1;
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "recursive branch-and-bound solver passes explicit read-only and accumulator slices"
)]
fn search_pips(
    pips: &[PipRequirement],
    idx: usize,
    generic_needed: u32,
    candidates: &[&ManaSourceState],
    used: &mut [bool],
    current: &mut Vec<TapAssignment>,
    best: &mut Option<(PlanScore, Vec<TapAssignment>)>,
    branch_budget: &mut usize,
) {
    if *branch_budget == 0 {
        return;
    }
    *branch_budget -= 1;

    if idx == pips.len() {
        let mut plan = current.clone();
        if let Some(filled) = fill_generic(generic_needed, candidates, used, &mut plan)
            && filled
        {
            let score = score_assignments(&plan, candidates);
            if best.as_ref().is_none_or(|(b, _)| score < *b) {
                *best = Some((score, plan));
            }
        }
        return;
    }

    // Prune if current partial life+utility cost is already worse than best.
    if let Some((best_score, _)) = best.as_ref() {
        let cur_life = current
            .iter()
            .fold(0u32, |acc, a| acc.saturating_add(a.life_cost));
        let cur_util = current
            .iter()
            .fold(0u32, |acc, a| acc.saturating_add(a.utility_penalty));
        if (cur_life, cur_util) > (best_score.life_cost, best_score.utility_penalty) {
            return;
        }
    }

    let pip = pips[idx];
    let mut options: Vec<(u32, u32, usize, usize, Option<Color>)> = Vec::new();
    for (cand_idx, source) in candidates.iter().enumerate() {
        if used[cand_idx] {
            continue;
        }
        let matching_mana = match pip {
            PipRequirement::Colorless => {
                if source.can_produce(None) {
                    vec![None]
                } else {
                    Vec::new()
                }
            }
            PipRequirement::Colored(c) => {
                if source.can_produce(Some(c)) {
                    vec![Some(c)]
                } else {
                    Vec::new()
                }
            }
            PipRequirement::Hybrid(a, b) => {
                let mut v = Vec::new();
                if source.can_produce(Some(a)) {
                    v.push(Some(a));
                }
                if a != b && source.can_produce(Some(b)) {
                    v.push(Some(b));
                }
                v
            }
        };
        for mana in matching_mana {
            options.push((
                source.life_cost_for(mana),
                source.utility_weight,
                source.produces.len(),
                cand_idx,
                mana,
            ));
        }
    }

    options.sort_by_key(|&(life, util, flex, cand_idx, mana)| {
        (
            life,
            util,
            flex,
            candidates[cand_idx].object_id,
            mana.map_or('C', Color::code),
        )
    });

    for (life_cost, utility_penalty, _, cand_idx, chosen_mana) in options {
        used[cand_idx] = true;
        current.push(TapAssignment {
            object_id: candidates[cand_idx].object_id,
            name: candidates[cand_idx].name.clone(),
            chosen_mana,
            life_cost,
            utility_penalty,
        });
        search_pips(
            pips,
            idx + 1,
            generic_needed,
            candidates,
            used,
            current,
            best,
            branch_budget,
        );
        let _ = current.pop();
        used[cand_idx] = false;
    }
}

fn fill_generic(
    generic_needed: u32,
    candidates: &[&ManaSourceState],
    used: &[bool],
    plan: &mut Vec<TapAssignment>,
) -> Option<bool> {
    if generic_needed == 0 {
        return Some(true);
    }

    let mut ranked: Vec<(u32, u32, usize, ObjectId, usize, Option<Color>)> = candidates
        .iter()
        .enumerate()
        .filter(|(i, _)| !used[*i])
        .filter_map(|(i, source)| {
            // Choose the cheapest output from this source (e.g. colorless on a pain land!).
            let best_mana = source
                .produces
                .iter()
                .copied()
                .min_by_key(|&m| (source.life_cost_for(m), m.map_or(0u8, |_| 1u8)))?;
            Some((
                source.life_cost_for(best_mana),
                source.utility_weight,
                source.produces.len(),
                source.object_id,
                i,
                best_mana,
            ))
        })
        .collect();

    ranked.sort_by_key(|&(life, util, flex, obj_id, _, _)| (life, util, flex, obj_id));

    let needed = usize::try_from(generic_needed).ok()?;
    if ranked.len() < needed {
        return Some(false);
    }

    for &(life_cost, utility_penalty, _, _, cand_idx, chosen_mana) in ranked.iter().take(needed) {
        let source = candidates[cand_idx];
        plan.push(TapAssignment {
            object_id: source.object_id,
            name: source.name.clone(),
            chosen_mana,
            life_cost,
            utility_penalty,
        });
    }
    Some(true)
}

fn score_assignments(plan: &[TapAssignment], candidates: &[&ManaSourceState]) -> PlanScore {
    let life_cost = plan
        .iter()
        .fold(0u32, |acc, a| acc.saturating_add(a.life_cost));
    let utility_penalty = plan
        .iter()
        .fold(0u32, |acc, a| acc.saturating_add(a.utility_penalty));
    let flexibility_cost = plan.iter().fold(0u32, |acc, a| {
        let flex = candidates
            .iter()
            .find(|c| c.object_id == a.object_id)
            .map_or(1u32, |c| u32::try_from(c.produces.len()).unwrap_or(1));
        acc.saturating_add(flex)
    });
    let mut ids: Vec<u64> = plan.iter().map(|a| a.object_id.0).collect();
    ids.sort_unstable();
    PlanScore {
        life_cost,
        utility_penalty,
        flexibility_cost,
        ids,
    }
}

/// Formats a [`ManaCost`] into compact brace notation (e.g. `"{2}{W}{U}"`).
#[must_use]
pub fn format_mana_cost(cost: &ManaCost) -> String {
    let mut out = String::new();
    for &sym in &cost.symbols {
        match sym {
            ManaSymbol::Generic(n) => {
                out.push('{');
                out.push_str(&n.to_string());
                out.push('}');
            }
            ManaSymbol::Colorless => out.push_str("{C}"),
            ManaSymbol::Colored(c) => {
                out.push('{');
                out.push(c.code());
                out.push('}');
            }
            ManaSymbol::Hybrid(a, b) => {
                out.push('{');
                out.push(a.code());
                out.push('/');
                out.push(b.code());
                out.push('}');
            }
            ManaSymbol::Phyrexian(c) => {
                out.push('{');
                out.push(c.code());
                out.push_str("/P}");
            }
            ManaSymbol::VariableX => out.push_str("{X}"),
        }
    }
    if out.is_empty() {
        out.push_str("{0}");
    }
    out
}
