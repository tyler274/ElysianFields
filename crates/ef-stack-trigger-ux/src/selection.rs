//! Interactive target picker, modal choice selector, X-value slider, and live cost breakdown.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::error::StackUxError;
use crate::types::{SeatId, StackItemId, TargetArrow, TargetZone};

/// A candidate object/player displayed during target selection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetCandidate {
    pub target_id: String,
    pub label: String,
    pub zone: TargetZone,
    pub controller_seat: Option<SeatId>,
    pub is_legal: bool,
    pub illegal_reason: Option<String>,
}

impl TargetCandidate {
    /// Creates a legal target candidate.
    #[must_use]
    pub fn legal(
        target_id: impl Into<String>,
        label: impl Into<String>,
        zone: TargetZone,
        controller_seat: Option<SeatId>,
    ) -> Self {
        Self {
            target_id: target_id.into(),
            label: label.into(),
            zone,
            controller_seat,
            is_legal: true,
            illegal_reason: None,
        }
    }

    /// Creates an illegal target candidate with an explanation (e.g., hexproof, shroud).
    #[must_use]
    pub fn illegal(
        target_id: impl Into<String>,
        label: impl Into<String>,
        zone: TargetZone,
        controller_seat: Option<SeatId>,
        reason: impl Into<String>,
    ) -> Self {
        Self {
            target_id: target_id.into(),
            label: label.into(),
            zone,
            controller_seat,
            is_legal: false,
            illegal_reason: Some(reason.into()),
        }
    }
}

/// Cardinality and duplicate-target rules for a spell/ability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetRequirements {
    pub min_targets: usize,
    pub max_targets: usize,
    pub allow_duplicates: bool,
}

impl TargetRequirements {
    /// No targets required.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            min_targets: 0,
            max_targets: 0,
            allow_duplicates: false,
        }
    }

    /// Exact number of distinct targets (e.g. `1..=1`, `2..=2`).
    #[must_use]
    pub const fn exact(count: usize) -> Self {
        Self {
            min_targets: count,
            max_targets: count,
            allow_duplicates: false,
        }
    }

    /// Range of targets with explicit duplicate flag.
    #[must_use]
    pub const fn range(min_targets: usize, max_targets: usize, allow_duplicates: bool) -> Self {
        Self {
            min_targets,
            max_targets,
            allow_duplicates,
        }
    }
}

/// Single option on a modal spell or ability (CR 700.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModalOption {
    pub index: usize,
    pub label: String,
    pub summary: String,
    pub requires_target: bool,
}

/// Modal choice configuration (supports `choose 1`, `choose 2`, repeat modes, and entwine).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModalRequirements {
    pub min_choices: usize,
    pub max_choices: usize,
    pub allow_repeat_modes: bool,
    /// If `Some(cost)`, player may pay this extra generic cost to choose **all** modes.
    pub entwine_cost_generic: Option<u32>,
    pub options: Vec<ModalOption>,
}

/// Alternative cost option replacing the base mana cost (e.g., Evoke, Overload, Free cast).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlternativeCostOption {
    pub name: String,
    pub generic: u32,
    pub colored_symbols: String,
}

/// Category of line item shown in the live cast cost breakdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CostComponentKind {
    BaseMana,
    AlternativeCost,
    XVariable,
    CommanderTax,
    AdditionalCost,
    EntwineCost,
    CostReduction,
}

/// Single line item inside [`CostBreakdown`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CostLineItem {
    pub kind: CostComponentKind,
    pub label: String,
    /// Signed generic mana adjustment (negative for cost reductions).
    pub generic_delta: i32,
    pub colored_symbols: String,
}

/// Computed live breakdown of total mana cost including commander tax, X, alternatives, and reductions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CostBreakdown {
    pub using_alternative_cost: bool,
    pub alternative_cost_name: Option<String>,
    pub base_generic: u32,
    pub base_colored: String,
    pub commander_casts_so_far: u32,
    pub commander_tax_generic: u32,
    pub x_value: u32,
    pub x_multiplier: u32,
    pub entwine_active: bool,
    pub entwine_generic: u32,
    pub line_items: Vec<CostLineItem>,
    pub total_generic: u32,
    pub total_colored: String,
    pub total_mana_value: u32,
    pub summary_line: String,
}

/// Snapshot emitted when a [`TargetSelectionSession`] is successfully confirmed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfirmedSelection {
    pub item_id: StackItemId,
    pub source_name: String,
    pub controller_seat: SeatId,
    pub targets: Vec<TargetArrow>,
    pub selected_modes: Vec<usize>,
    pub modal_summary: Option<String>,
    pub entwine_active: bool,
    pub x_value: Option<u32>,
    pub cost_breakdown: CostBreakdown,
}

/// Configuration for base mana, commander tax, X-cost, and extra costs on a cast session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CostConfig {
    pub base_generic: u32,
    pub base_colored: String,
    /// Number of times this commander was previously cast from the command zone (CR 903.8).
    pub commander_casts_so_far: u32,
    /// `None` if no `{X}` in mana cost; `Some(max)` caps the interactive X slider.
    pub max_affordable_x: Option<u32>,
    /// Number of `{X}` pips in the mana cost (`1` for `{X}`, `2` for `{X}{X}`).
    pub x_multiplier: u32,
    pub alternative_costs: Vec<AlternativeCostOption>,
    pub additional_costs: Vec<CostLineItem>,
    pub cost_reductions: Vec<CostLineItem>,
}

/// Interactive pre-stack selection session for targets, modes, X slider, and live cost breakdown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetSelectionSession {
    pub item_id: StackItemId,
    pub source_name: String,
    pub controller_seat: SeatId,
    pub target_req: TargetRequirements,
    pub candidates: Vec<TargetCandidate>,
    pub selected_targets: Vec<String>,
    pub modal_req: Option<ModalRequirements>,
    pub selected_modes: Vec<usize>,
    pub entwine_active: bool,
    pub x_value: u32,
    pub cost_config: CostConfig,
    pub selected_alternative_cost: Option<usize>,
    pub selected_additional_indices: BTreeSet<usize>,
}

impl TargetSelectionSession {
    /// Creates a new selection session for casting or activating an item.
    #[must_use]
    pub fn new(
        item_id: StackItemId,
        source_name: impl Into<String>,
        controller_seat: SeatId,
        target_req: TargetRequirements,
        candidates: Vec<TargetCandidate>,
    ) -> Self {
        Self {
            item_id,
            source_name: source_name.into(),
            controller_seat,
            target_req,
            candidates,
            selected_targets: Vec::new(),
            modal_req: None,
            selected_modes: Vec::new(),
            entwine_active: false,
            x_value: 0,
            cost_config: CostConfig::default(),
            selected_alternative_cost: None,
            selected_additional_indices: BTreeSet::new(),
        }
    }

    /// Attaches modal choice requirements (e.g., choose 1 / choose 2 / entwine).
    #[must_use]
    pub fn with_modal(mut self, modal_req: ModalRequirements) -> Self {
        self.modal_req = Some(modal_req);
        self
    }

    /// Attaches base cost, commander tax, X bounds, alternatives, additional costs, and reductions.
    #[must_use]
    pub fn with_cost_config(mut self, mut cost_config: CostConfig) -> Self {
        if cost_config.max_affordable_x.is_some() && cost_config.x_multiplier == 0 {
            cost_config.x_multiplier = 1;
        }
        self.cost_config = cost_config;
        self
    }

    /// Returns only candidates that are currently legal targets.
    #[must_use]
    pub fn legal_candidates(&self) -> Vec<&TargetCandidate> {
        self.candidates
            .iter()
            .filter(|cand| cand.is_legal)
            .collect()
    }

    /// Selects a legal target candidate, enforcing cardinality and duplicate rules.
    pub fn select_target(&mut self, target_id: &str) -> Result<(), StackUxError> {
        let candidate = self
            .candidates
            .iter()
            .find(|cand| cand.target_id == target_id)
            .ok_or_else(|| StackUxError::UnknownTarget(target_id.to_string()))?;

        if !candidate.is_legal {
            return Err(StackUxError::IllegalTarget {
                target_id: target_id.to_string(),
                reason: candidate
                    .illegal_reason
                    .clone()
                    .unwrap_or_else(|| "not a legal target".to_string()),
            });
        }

        if !self.target_req.allow_duplicates
            && self.selected_targets.iter().any(|id| id == target_id)
        {
            return Err(StackUxError::DuplicateTarget(target_id.to_string()));
        }

        if self.selected_targets.len() >= self.target_req.max_targets {
            return Err(StackUxError::TooManyTargets {
                max: self.target_req.max_targets,
            });
        }

        self.selected_targets.push(target_id.to_string());
        Ok(())
    }

    /// Removes the last occurrence of `target_id` from selected targets. Returns `true` if removed.
    pub fn deselect_target(&mut self, target_id: &str) -> bool {
        if let Some(pos) = self.selected_targets.iter().rposition(|id| id == target_id) {
            self.selected_targets.remove(pos);
            true
        } else {
            false
        }
    }

    /// Clears all selected targets.
    pub fn clear_targets(&mut self) {
        self.selected_targets.clear();
    }

    /// Selects a modal option index, validating range, repeat policy, and max choices.
    pub fn select_mode(&mut self, mode_index: usize) -> Result<(), StackUxError> {
        let modal = self
            .modal_req
            .as_ref()
            .ok_or(StackUxError::InvalidModalOption(mode_index))?;
        if !modal.options.iter().any(|opt| opt.index == mode_index) {
            return Err(StackUxError::InvalidModalOption(mode_index));
        }
        if self.entwine_active {
            // Entwine already selects all modes; treat redundant selection as a no-op.
            return Ok(());
        }
        if !modal.allow_repeat_modes && self.selected_modes.contains(&mode_index) {
            return Err(StackUxError::DuplicateModalOption(mode_index));
        }
        if self.selected_modes.len() >= modal.max_choices {
            return Err(StackUxError::TooManyModes {
                max: modal.max_choices,
            });
        }
        self.selected_modes.push(mode_index);
        Ok(())
    }

    /// Removes the last occurrence of a selected modal option index. Returns `true` if removed.
    pub fn deselect_mode(&mut self, mode_index: usize) -> bool {
        if let Some(pos) = self
            .selected_modes
            .iter()
            .rposition(|idx| *idx == mode_index)
        {
            self.selected_modes.remove(pos);
            self.entwine_active = false;
            true
        } else {
            false
        }
    }

    /// Enables or disables Entwine (choosing every mode and adding `entwine_cost_generic`).
    pub fn set_entwine(&mut self, active: bool) -> Result<(), StackUxError> {
        let modal = self
            .modal_req
            .as_ref()
            .ok_or(StackUxError::EntwineUnavailable)?;
        if modal.entwine_cost_generic.is_none() {
            return Err(StackUxError::EntwineUnavailable);
        }
        self.entwine_active = active;
        if active {
            self.selected_modes = modal.options.iter().map(|opt| opt.index).collect();
        } else {
            self.selected_modes.clear();
        }
        Ok(())
    }

    /// Sets the interactive X-value slider within `0..=max_affordable_x`.
    pub fn set_x_value(&mut self, value: u32) -> Result<(), StackUxError> {
        let max_affordable = self
            .cost_config
            .max_affordable_x
            .ok_or(StackUxError::NoXCost)?;
        if value > max_affordable {
            return Err(StackUxError::XOutOfRange {
                requested: value,
                max_affordable,
            });
        }
        self.x_value = value;
        Ok(())
    }

    /// Selects an alternative cost option by index.
    pub fn select_alternative_cost(&mut self, index: usize) -> Result<(), StackUxError> {
        if index >= self.cost_config.alternative_costs.len() {
            return Err(StackUxError::InvalidAlternativeCost(index));
        }
        self.selected_alternative_cost = Some(index);
        Ok(())
    }

    /// Clears the selected alternative cost, reverting to the base mana cost.
    pub fn clear_alternative_cost(&mut self) {
        self.selected_alternative_cost = None;
    }

    /// Toggles an optional additional cost line item by index.
    pub fn toggle_additional_cost(&mut self, index: usize) -> Result<bool, StackUxError> {
        if index >= self.cost_config.additional_costs.len() {
            return Err(StackUxError::InvalidAdditionalCost(index));
        }
        if self.selected_additional_indices.contains(&index) {
            self.selected_additional_indices.remove(&index);
            Ok(false)
        } else {
            self.selected_additional_indices.insert(index);
            Ok(true)
        }
    }

    /// Computes the live cost breakdown summary (base/alt, X, commander tax, additional, reductions).
    #[must_use]
    pub fn cost_breakdown(&self) -> CostBreakdown {
        let mut line_items = Vec::new();
        let mut generic_acc: i64 = 0;
        let mut colored_acc = String::new();

        let (using_alt, alt_name, base_generic, base_colored) = if let Some(idx) =
            self.selected_alternative_cost
            && let Some(alt) = self.cost_config.alternative_costs.get(idx)
        {
            line_items.push(CostLineItem {
                kind: CostComponentKind::AlternativeCost,
                label: alt.name.clone(),
                generic_delta: u32_to_i32_sat(alt.generic),
                colored_symbols: alt.colored_symbols.clone(),
            });
            (
                true,
                Some(alt.name.clone()),
                alt.generic,
                alt.colored_symbols.clone(),
            )
        } else {
            line_items.push(CostLineItem {
                kind: CostComponentKind::BaseMana,
                label: "Base Mana".to_string(),
                generic_delta: u32_to_i32_sat(self.cost_config.base_generic),
                colored_symbols: self.cost_config.base_colored.clone(),
            });
            (
                false,
                None,
                self.cost_config.base_generic,
                self.cost_config.base_colored.clone(),
            )
        };

        generic_acc = generic_acc.saturating_add(i64::from(base_generic));
        colored_acc.push_str(&base_colored);

        let x_multiplier = if self.cost_config.max_affordable_x.is_some() {
            self.cost_config.x_multiplier.max(1)
        } else {
            0
        };
        let x_total = self.x_value.saturating_mul(x_multiplier);
        if x_multiplier > 0 && self.x_value > 0 {
            line_items.push(CostLineItem {
                kind: CostComponentKind::XVariable,
                label: if x_multiplier > 1 {
                    format!("X={} (x{x_multiplier})", self.x_value)
                } else {
                    format!("X={}", self.x_value)
                },
                generic_delta: u32_to_i32_sat(x_total),
                colored_symbols: String::new(),
            });
            generic_acc = generic_acc.saturating_add(i64::from(x_total));
        }

        // CR 903.8: commander tax is +{2} per previous cast from the command zone.
        let commander_tax_generic = self.cost_config.commander_casts_so_far.saturating_mul(2);
        if commander_tax_generic > 0 {
            line_items.push(CostLineItem {
                kind: CostComponentKind::CommanderTax,
                label: format!(
                    "Commander Tax ({} prior)",
                    self.cost_config.commander_casts_so_far
                ),
                generic_delta: u32_to_i32_sat(commander_tax_generic),
                colored_symbols: String::new(),
            });
            generic_acc = generic_acc.saturating_add(i64::from(commander_tax_generic));
        }

        let entwine_generic = if self.entwine_active {
            self.modal_req
                .as_ref()
                .and_then(|modal| modal.entwine_cost_generic)
                .unwrap_or(0)
        } else {
            0
        };
        if entwine_generic > 0 {
            line_items.push(CostLineItem {
                kind: CostComponentKind::EntwineCost,
                label: "Entwine".to_string(),
                generic_delta: u32_to_i32_sat(entwine_generic),
                colored_symbols: String::new(),
            });
            generic_acc = generic_acc.saturating_add(i64::from(entwine_generic));
        }

        for idx in &self.selected_additional_indices {
            if let Some(extra) = self.cost_config.additional_costs.get(*idx) {
                line_items.push(extra.clone());
                generic_acc = generic_acc.saturating_add(i64::from(extra.generic_delta));
                colored_acc.push_str(&extra.colored_symbols);
            }
        }

        for reduction in &self.cost_config.cost_reductions {
            let delta = if reduction.generic_delta > 0 {
                -reduction.generic_delta
            } else {
                reduction.generic_delta
            };
            line_items.push(CostLineItem {
                kind: CostComponentKind::CostReduction,
                label: reduction.label.clone(),
                generic_delta: delta,
                colored_symbols: String::new(),
            });
            generic_acc = generic_acc.saturating_add(i64::from(delta));
        }

        let total_generic = u32::try_from(generic_acc.max(0)).unwrap_or(u32::MAX);
        let colored_pips = count_colored_pips(&colored_acc);
        let total_mana_value = total_generic.saturating_add(colored_pips);

        let total_mana_text = if total_generic == 0 && colored_acc.is_empty() {
            "{0}".to_string()
        } else if total_generic > 0 {
            format!("{{{total_generic}}}{colored_acc}")
        } else {
            colored_acc.clone()
        };

        let mut parts = Vec::new();
        for item in &line_items {
            if item.kind == CostComponentKind::CostReduction {
                parts.push(format!("{} {}", item.label, item.generic_delta));
            } else if item.generic_delta > 0 || !item.colored_symbols.is_empty() {
                let mut sym = String::new();
                if item.generic_delta > 0 {
                    sym.push_str(&format!("{{{}}}", item.generic_delta));
                }
                sym.push_str(&item.colored_symbols);
                parts.push(format!("{} {sym}", item.label));
            } else {
                parts.push(item.label.clone());
            }
        }
        let summary_line = format!("{total_mana_text} ({})", parts.join(" + "));

        CostBreakdown {
            using_alternative_cost: using_alt,
            alternative_cost_name: alt_name,
            base_generic,
            base_colored,
            commander_casts_so_far: self.cost_config.commander_casts_so_far,
            commander_tax_generic,
            x_value: self.x_value,
            x_multiplier,
            entwine_active: self.entwine_active,
            entwine_generic,
            line_items,
            total_generic,
            total_colored: colored_acc,
            total_mana_value,
            summary_line,
        }
    }

    /// Formats a concise summary string of currently selected modes (if any).
    #[must_use]
    pub fn modal_summary(&self) -> Option<String> {
        let modal = self.modal_req.as_ref()?;
        if self.selected_modes.is_empty() {
            return None;
        }
        let labels: Vec<String> = self
            .selected_modes
            .iter()
            .filter_map(|idx| modal.options.iter().find(|opt| opt.index == *idx))
            .map(|opt| opt.label.clone())
            .collect();
        if self.entwine_active {
            Some(format!("Entwine: {}", labels.join(" + ")))
        } else {
            Some(labels.join(" + "))
        }
    }

    /// Returns all current validation errors preventing confirmation.
    #[must_use]
    pub fn validation_errors(&self) -> Vec<StackUxError> {
        let mut errors = Vec::new();
        if self.selected_targets.len() < self.target_req.min_targets {
            errors.push(StackUxError::TooFewTargets {
                selected: self.selected_targets.len(),
                min: self.target_req.min_targets,
            });
        }
        if let Some(modal) = &self.modal_req
            && !self.entwine_active
            && self.selected_modes.len() < modal.min_choices
        {
            errors.push(StackUxError::TooFewModes {
                selected: self.selected_modes.len(),
                min: modal.min_choices,
            });
        }
        errors
    }

    /// Returns `true` when targets, modes, and X value all satisfy validation rules.
    #[must_use]
    pub fn is_ready_to_confirm(&self) -> bool {
        self.validation_errors().is_empty()
    }

    /// Validates and locks in the player's choices into a [`ConfirmedSelection`].
    pub fn confirm(&self) -> Result<ConfirmedSelection, StackUxError> {
        if let Some(first_error) = self.validation_errors().into_iter().next() {
            return Err(first_error);
        }

        let mut targets = Vec::with_capacity(self.selected_targets.len());
        for target_id in &self.selected_targets {
            let cand = self
                .candidates
                .iter()
                .find(|c| c.target_id == *target_id)
                .ok_or_else(|| StackUxError::UnknownTarget(target_id.clone()))?;
            targets.push(TargetArrow {
                target_id: cand.target_id.clone(),
                label: cand.label.clone(),
                zone: cand.zone,
                controller_seat: cand.controller_seat,
                is_legal: cand.is_legal,
            });
        }

        let x_value = self.cost_config.max_affordable_x.map(|_| self.x_value);
        Ok(ConfirmedSelection {
            item_id: self.item_id,
            source_name: self.source_name.clone(),
            controller_seat: self.controller_seat,
            targets,
            selected_modes: self.selected_modes.clone(),
            modal_summary: self.modal_summary(),
            entwine_active: self.entwine_active,
            x_value,
            cost_breakdown: self.cost_breakdown(),
        })
    }
}

fn u32_to_i32_sat(value: u32) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

fn count_colored_pips(symbols: &str) -> u32 {
    u32::try_from(symbols.chars().filter(|ch| *ch == '{').count()).unwrap_or(u32::MAX)
}
