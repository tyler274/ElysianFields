//! Pure-integer AST recursion depth ceiling clamping, node-count budget enforcement,
//! and overflow-safe mana-cost synthesis validation for `ef-oracle-ability-synthesizer`.
//!
//! Crate-root `#![forbid(unsafe_code)]` applies. Zero floats, zero unordered maps,
//! zero clocks, zero randomness, zero local hash helpers, and `wasm32`-clean.
//! Reuses `crate::ir::CompiledAbilityIr`.

use thiserror::Error;

use crate::ir::CompiledAbilityIr;

/// Number of unconditional zero-escape Kani harnesses defined in this module.
pub const ABILITY_SYNTH_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Minimum allowed AST recursion depth ceiling.
pub const MIN_AST_DEPTH: u32 = 1;
/// Default AST recursion depth ceiling.
pub const DEFAULT_MAX_AST_DEPTH: u32 = 32;
/// Hard upper bound on AST recursion depth ceiling.
pub const MAX_AST_DEPTH: u32 = 128;

/// Minimum allowed AST node-count budget.
pub const MIN_AST_NODE_BUDGET: u64 = 1;
/// Default AST node-count budget per synthesized card.
pub const DEFAULT_AST_NODE_BUDGET: u64 = 512;
/// Hard upper bound on AST node-count budget per synthesized card.
pub const MAX_AST_NODE_BUDGET: u64 = 65_536;

/// Hard upper bound on synthesized total mana value.
pub const MAX_SYNTH_MANA_VALUE: u32 = 100;

/// Fail-closed error variants for AST depth, node budgets, and mana-cost synthesis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum AbilitySynthBoundsError {
    #[error("AST recursion depth {depth} exceeds ceiling {max_depth}")]
    AstDepthExceeded { depth: u32, max_depth: u32 },
    #[error("AST node count {nodes} exceeds budget {budget}")]
    AstNodeBudgetExceeded { nodes: u64, budget: u64 },
    #[error("AST node count overflowed u64")]
    AstNodeCountOverflow,
    #[error("synthesized mana cost overflowed u32")]
    ManaCostOverflow,
    #[error("synthesized mana value {mana_value} exceeds ceiling {max_mana_value}")]
    ManaValueExceeded {
        mana_value: u32,
        max_mana_value: u32,
    },
}

/// Pure-integer breakdown of synthesized mana-cost pips.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ManaCostPips {
    pub generic: u32,
    pub white: u32,
    pub blue: u32,
    pub black: u32,
    pub red: u32,
    pub green: u32,
    pub colorless: u32,
}

impl ManaCostPips {
    /// Computes checked colored pip count (`W + U + B + R + G`).
    pub const fn colored_pip_count_checked(self) -> Result<u32, AbilitySynthBoundsError> {
        let mut sum = self.white;
        sum = match sum.checked_add(self.blue) {
            Some(v) => v,
            None => return Err(AbilitySynthBoundsError::ManaCostOverflow),
        };
        sum = match sum.checked_add(self.black) {
            Some(v) => v,
            None => return Err(AbilitySynthBoundsError::ManaCostOverflow),
        };
        sum = match sum.checked_add(self.red) {
            Some(v) => v,
            None => return Err(AbilitySynthBoundsError::ManaCostOverflow),
        };
        match sum.checked_add(self.green) {
            Some(v) => Ok(v),
            None => Err(AbilitySynthBoundsError::ManaCostOverflow),
        }
    }

    /// Computes checked total mana value across generic, colored, and colorless pips.
    pub const fn total_mana_value_checked(self) -> Result<u32, AbilitySynthBoundsError> {
        let colored = match self.colored_pip_count_checked() {
            Ok(v) => v,
            Err(err) => return Err(err),
        };
        let with_generic = match colored.checked_add(self.generic) {
            Some(v) => v,
            None => return Err(AbilitySynthBoundsError::ManaCostOverflow),
        };
        match with_generic.checked_add(self.colorless) {
            Some(v) => Ok(v),
            None => Err(AbilitySynthBoundsError::ManaCostOverflow),
        }
    }
}

/// Bounded AST traversal state tracking current depth and node consumption.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AstBudgetState {
    pub depth: u32,
    pub max_depth: u32,
    pub nodes_used: u64,
    pub node_budget: u64,
}

impl Default for AstBudgetState {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_AST_DEPTH, DEFAULT_AST_NODE_BUDGET)
    }
}

impl AstBudgetState {
    /// Creates a new traversal budget state with clamped depth ceiling and node budget.
    #[must_use]
    pub const fn new(requested_max_depth: u32, requested_node_budget: u64) -> Self {
        Self {
            depth: 0,
            max_depth: clamp_max_ast_depth(requested_max_depth),
            nodes_used: 0,
            node_budget: clamp_ast_node_budget(requested_node_budget),
        }
    }

    /// Enters one nested AST node, failing closed on depth or node-budget exhaustion.
    pub const fn enter_node(self) -> Result<Self, AbilitySynthBoundsError> {
        let (next_depth, next_nodes) = match validate_ast_step(
            self.depth,
            self.nodes_used,
            self.max_depth,
            self.node_budget,
        ) {
            Ok(pair) => pair,
            Err(err) => return Err(err),
        };
        Ok(Self {
            depth: next_depth,
            max_depth: self.max_depth,
            nodes_used: next_nodes,
            node_budget: self.node_budget,
        })
    }
}

/// Pure `const fn` clamp for `u32`.
#[must_use]
pub const fn clamp_u32(value: u32, lo: u32, hi: u32) -> u32 {
    if value < lo {
        lo
    } else if value > hi {
        hi
    } else {
        value
    }
}

/// Pure `const fn` clamp for `u64`.
#[must_use]
pub const fn clamp_u64(value: u64, lo: u64, hi: u64) -> u64 {
    if value < lo {
        lo
    } else if value > hi {
        hi
    } else {
        value
    }
}

/// Clamps an AST recursion depth ceiling into `[MIN_AST_DEPTH, MAX_AST_DEPTH]`.
#[must_use]
pub const fn clamp_max_ast_depth(requested: u32) -> u32 {
    clamp_u32(requested, MIN_AST_DEPTH, MAX_AST_DEPTH)
}

/// Clamps a current AST recursion depth into `[0, clamp_max_ast_depth(max_depth)]`.
#[must_use]
pub const fn clamp_ast_depth(depth: u32, max_depth: u32) -> u32 {
    clamp_u32(depth, 0, clamp_max_ast_depth(max_depth))
}

/// Clamps an AST node-count budget into `[MIN_AST_NODE_BUDGET, MAX_AST_NODE_BUDGET]`.
#[must_use]
pub const fn clamp_ast_node_budget(requested: u64) -> u64 {
    clamp_u64(requested, MIN_AST_NODE_BUDGET, MAX_AST_NODE_BUDGET)
}

/// Validates advancing one AST depth level and allocating one AST node against clamped ceilings.
pub const fn validate_ast_step(
    current_depth: u32,
    nodes_used: u64,
    requested_max_depth: u32,
    requested_node_budget: u64,
) -> Result<(u32, u64), AbilitySynthBoundsError> {
    let max_depth = clamp_max_ast_depth(requested_max_depth);
    let node_budget = clamp_ast_node_budget(requested_node_budget);

    let next_depth = match current_depth.checked_add(1) {
        Some(d) => d,
        None => {
            return Err(AbilitySynthBoundsError::AstDepthExceeded {
                depth: current_depth,
                max_depth,
            });
        }
    };
    if next_depth > max_depth {
        return Err(AbilitySynthBoundsError::AstDepthExceeded {
            depth: next_depth,
            max_depth,
        });
    }

    let next_nodes = match nodes_used.checked_add(1) {
        Some(n) => n,
        None => {
            return Err(AbilitySynthBoundsError::AstNodeBudgetExceeded {
                nodes: nodes_used,
                budget: node_budget,
            });
        }
    };
    if next_nodes > node_budget {
        return Err(AbilitySynthBoundsError::AstNodeBudgetExceeded {
            nodes: next_nodes,
            budget: node_budget,
        });
    }

    Ok((next_depth, next_nodes))
}

/// Overflow-safe mana-cost synthesis validation against `min(max_mana_value, MAX_SYNTH_MANA_VALUE)`.
pub const fn validate_mana_cost_synthesis(
    pips: ManaCostPips,
    requested_max_mana_value: u32,
) -> Result<u32, AbilitySynthBoundsError> {
    let max_mana_value = if requested_max_mana_value > MAX_SYNTH_MANA_VALUE {
        MAX_SYNTH_MANA_VALUE
    } else {
        requested_max_mana_value
    };
    let mana_value = match pips.total_mana_value_checked() {
        Ok(mv) => mv,
        Err(err) => return Err(err),
    };
    if mana_value > max_mana_value {
        return Err(AbilitySynthBoundsError::ManaValueExceeded {
            mana_value,
            max_mana_value,
        });
    }
    Ok(mana_value)
}

fn count_atomic_effects(
    effects: &[crate::ir::AtomicEffect],
) -> Result<u64, AbilitySynthBoundsError> {
    let mut total: u64 = 0;
    for eff in effects {
        total = total
            .checked_add(1)
            .ok_or(AbilitySynthBoundsError::AstNodeCountOverflow)?;
        if let crate::ir::AtomicEffect::Conditional {
            then_effects,
            else_effects,
            ..
        } = eff
        {
            let nested_then = count_atomic_effects(then_effects)?;
            let nested_else = count_atomic_effects(else_effects)?;
            total = total
                .checked_add(nested_then)
                .and_then(|v| v.checked_add(nested_else))
                .ok_or(AbilitySynthBoundsError::AstNodeCountOverflow)?;
        }
    }
    Ok(total)
}

/// Counts structured AST nodes inside a [`CompiledAbilityIr`] using checked `u64` arithmetic.
pub fn count_compiled_ir_nodes(ir: &CompiledAbilityIr) -> Result<u64, AbilitySynthBoundsError> {
    let mut total: u64 = 1; // root card node
    let add = |acc: &mut u64, delta: usize| -> Result<(), AbilitySynthBoundsError> {
        *acc = acc
            .checked_add(delta as u64)
            .ok_or(AbilitySynthBoundsError::AstNodeCountOverflow)?;
        Ok(())
    };
    let add_u64 = |acc: &mut u64, delta: u64| -> Result<(), AbilitySynthBoundsError> {
        *acc = acc
            .checked_add(delta)
            .ok_or(AbilitySynthBoundsError::AstNodeCountOverflow)?;
        Ok(())
    };
    add(&mut total, ir.keywords.len())?;
    add(&mut total, ir.triggers.len())?;
    for trigger in &ir.triggers {
        add_u64(&mut total, count_atomic_effects(&trigger.effects)?)?;
    }
    add(&mut total, ir.activated.len())?;
    for act in &ir.activated {
        add(&mut total, act.costs.len())?;
        add_u64(&mut total, count_atomic_effects(&act.effects)?)?;
    }
    add(&mut total, ir.modals.len())?;
    for modal in &ir.modals {
        add(&mut total, modal.modes.len())?;
        for mode in &modal.modes {
            add_u64(&mut total, count_atomic_effects(&mode.effects)?)?;
        }
    }
    add(&mut total, ir.saga_chapters.len())?;
    for chapter in &ir.saga_chapters {
        add_u64(&mut total, count_atomic_effects(&chapter.effects)?)?;
    }
    add(&mut total, ir.replacements.len())?;
    add(&mut total, ir.static_effects.len())?;
    add_u64(&mut total, count_atomic_effects(&ir.spell_effects)?)?;
    add(&mut total, ir.unsupported_clauses.len())?;
    Ok(total)
}

/// Validates that a compiled [`CompiledAbilityIr`] stays within a clamped node budget.
pub fn validate_compiled_ir_node_budget(
    ir: &CompiledAbilityIr,
    requested_budget: u64,
) -> Result<u64, AbilitySynthBoundsError> {
    let budget = clamp_ast_node_budget(requested_budget);
    let nodes = count_compiled_ir_nodes(ir)?;
    if nodes > budget {
        return Err(AbilitySynthBoundsError::AstNodeBudgetExceeded { nodes, budget });
    }
    Ok(nodes)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_ast_depth_and_node_budget_clamping() {
        let raw_max_depth: u32 = kani::any();
        let raw_depth: u32 = kani::any();
        let raw_budget: u64 = kani::any();
        let nodes_used: u64 = kani::any();

        let eff_max_depth = clamp_max_ast_depth(raw_max_depth);
        let eff_budget = clamp_ast_node_budget(raw_budget);
        assert!(eff_max_depth >= MIN_AST_DEPTH && eff_max_depth <= MAX_AST_DEPTH);
        assert!(clamp_max_ast_depth(eff_max_depth) == eff_max_depth);
        assert!(eff_budget >= MIN_AST_NODE_BUDGET && eff_budget <= MAX_AST_NODE_BUDGET);
        assert!(clamp_ast_node_budget(eff_budget) == eff_budget);
        assert!(clamp_ast_depth(raw_depth, raw_max_depth) <= eff_max_depth);

        match validate_ast_step(raw_depth, nodes_used, raw_max_depth, raw_budget) {
            Ok((next_depth, next_nodes)) => {
                assert!(next_depth > raw_depth && next_depth <= eff_max_depth);
                assert!(next_nodes > nodes_used && next_nodes <= eff_budget);
            }
            Err(AbilitySynthBoundsError::AstDepthExceeded { depth, max_depth }) => {
                assert!(max_depth == eff_max_depth);
                assert!(depth > eff_max_depth || raw_depth == u32::MAX);
            }
            Err(AbilitySynthBoundsError::AstNodeBudgetExceeded { nodes, budget }) => {
                assert!(budget == eff_budget);
                assert!(nodes > eff_budget || nodes_used == u64::MAX);
            }
            Err(_) => unreachable!(),
        }
    }

    #[kani::proof]
    fn kani_mana_cost_synthesis_overflow_safe_and_bounded() {
        let pips = ManaCostPips {
            generic: kani::any(),
            white: kani::any(),
            blue: kani::any(),
            black: kani::any(),
            red: kani::any(),
            green: kani::any(),
            colorless: kani::any(),
        };
        let raw_cap: u32 = kani::any();
        let eff_cap = if raw_cap > MAX_SYNTH_MANA_VALUE {
            MAX_SYNTH_MANA_VALUE
        } else {
            raw_cap
        };

        let exact_sum = (pips.generic as u128)
            + (pips.white as u128)
            + (pips.blue as u128)
            + (pips.black as u128)
            + (pips.red as u128)
            + (pips.green as u128)
            + (pips.colorless as u128);

        match validate_mana_cost_synthesis(pips, raw_cap) {
            Ok(mv) => {
                assert!((mv as u128) == exact_sum);
                assert!(mv <= eff_cap && mv <= MAX_SYNTH_MANA_VALUE);
            }
            Err(AbilitySynthBoundsError::ManaCostOverflow) => {
                assert!(exact_sum > u32::MAX as u128);
            }
            Err(AbilitySynthBoundsError::ManaValueExceeded {
                mana_value,
                max_mana_value,
            }) => {
                assert!(max_mana_value == eff_cap);
                assert!((mana_value as u128) == exact_sum);
                assert!(mana_value > eff_cap);
            }
            Err(_) => unreachable!(),
        }
    }
}
