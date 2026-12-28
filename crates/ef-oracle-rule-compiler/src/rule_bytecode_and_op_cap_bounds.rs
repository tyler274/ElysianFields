//! Pure-integer bytecode instruction-count cap clamping, jump-target offset
//! bounds, and fuel/op execution budget clamping for `ef-oracle-rule-compiler`.
//!
//! All helpers avoid floating-point math, unordered collections, clocks,
//! randomness, and heap allocations so they remain deterministic and
//! `wasm32`-clean.

#![forbid(unsafe_code)]

use crate::ast::CompiledCardRules;

/// Hard upper ceiling on bytecode instructions in a single compiled rule program.
pub const MAX_BYTECODE_INSTRUCTIONS: usize = 4_096;

/// Default instruction cap applied to compiled card rule programs.
pub const DEFAULT_BYTECODE_INSTRUCTION_CAP: usize = 256;

/// Minimum execution fuel/op budget permitted for a bounded evaluation run.
pub const MIN_EXECUTION_FUEL: u32 = 1;

/// Maximum execution fuel/op budget permitted for a bounded evaluation run.
pub const MAX_EXECUTION_FUEL: u32 = 100_000;

/// Default execution fuel budget for deterministic rule evaluation.
pub const DEFAULT_EXECUTION_FUEL: u32 = 1_024;

/// Exact count of unconditional zero-escape Kani harnesses in this module.
pub const RULE_COMPILER_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Validation failures returned by bytecode and execution-budget bound checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BytecodeBoundsError {
    /// Compiled program contained zero instructions or rules.
    EmptyProgram,
    /// Instruction count exceeded the effective clamped cap.
    InstructionCountExceeded { count: usize, cap: usize },
    /// Jump target offset fell at or beyond `program_len`.
    JumpTargetOutOfBounds { target: usize, len: usize },
    /// Requested fuel cost exceeded remaining execution fuel.
    FuelExhausted { remaining: u32, cost: u32 },
    /// Operation count reached the configured op budget cap.
    OpBudgetExceeded { executed: u32, budget: u32 },
}

/// Pure-integer execution fuel and operation-count budget state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExecutionBudgetState {
    /// Remaining fuel units available for subsequent instructions.
    pub fuel_remaining: u32,
    /// Total instructions executed so far in this evaluation.
    pub ops_executed: u32,
    /// Hard maximum instructions permitted in this evaluation.
    pub op_budget: u32,
}

impl ExecutionBudgetState {
    /// Constructs a new bounded execution budget with both limits clamped into
    /// `MIN_EXECUTION_FUEL..=MAX_EXECUTION_FUEL`.
    #[must_use]
    pub const fn new(requested_fuel: u32, requested_op_budget: u32) -> Self {
        Self {
            fuel_remaining: clamp_fuel_budget_pure(requested_fuel),
            ops_executed: 0,
            op_budget: clamp_fuel_budget_pure(requested_op_budget),
        }
    }

    /// Consumes one instruction slot and `fuel_cost` units, failing closed on
    /// fuel exhaustion or op-budget saturation without mutating state.
    pub const fn step_op_pure(self, fuel_cost: u32) -> Result<Self, BytecodeBoundsError> {
        if self.ops_executed >= self.op_budget {
            return Err(BytecodeBoundsError::OpBudgetExceeded {
                executed: self.ops_executed,
                budget: self.op_budget,
            });
        }
        let next_fuel = match consume_fuel_step_pure(self.fuel_remaining, fuel_cost) {
            Ok(val) => val,
            Err(err) => return Err(err),
        };
        Ok(Self {
            fuel_remaining: next_fuel,
            ops_executed: self.ops_executed + 1,
            op_budget: self.op_budget,
        })
    }
}

/// Clamps a requested instruction cap into `1..=MAX_BYTECODE_INSTRUCTIONS`.
#[must_use]
pub const fn clamp_instruction_cap_pure(requested: usize) -> usize {
    if requested == 0 {
        1
    } else if requested > MAX_BYTECODE_INSTRUCTIONS {
        MAX_BYTECODE_INSTRUCTIONS
    } else {
        requested
    }
}

/// Validates that `count` is in `1..=clamp_instruction_cap_pure(requested_cap)`.
pub const fn validate_instruction_count_pure(
    count: usize,
    requested_cap: usize,
) -> Result<usize, BytecodeBoundsError> {
    if count == 0 {
        return Err(BytecodeBoundsError::EmptyProgram);
    }
    let cap = clamp_instruction_cap_pure(requested_cap);
    if count > cap {
        return Err(BytecodeBoundsError::InstructionCountExceeded { count, cap });
    }
    Ok(count)
}

/// Validates that a jump target offset is strictly less than `program_len`.
pub const fn validate_jump_target_pure(
    target: usize,
    program_len: usize,
) -> Result<usize, BytecodeBoundsError> {
    if program_len == 0 {
        return Err(BytecodeBoundsError::EmptyProgram);
    }
    if target >= program_len {
        return Err(BytecodeBoundsError::JumpTargetOutOfBounds {
            target,
            len: program_len,
        });
    }
    Ok(target)
}

/// Validates every jump target offset in `targets` against `program_len`,
/// returning the total validated target count.
pub fn validate_jump_targets_slice(
    targets: &[usize],
    program_len: usize,
) -> Result<usize, BytecodeBoundsError> {
    if program_len == 0 {
        return Err(BytecodeBoundsError::EmptyProgram);
    }
    for &target in targets {
        validate_jump_target_pure(target, program_len)?;
    }
    Ok(targets.len())
}

/// Clamps a requested execution fuel or op budget into
/// `MIN_EXECUTION_FUEL..=MAX_EXECUTION_FUEL`.
#[must_use]
pub const fn clamp_fuel_budget_pure(requested: u32) -> u32 {
    if requested < MIN_EXECUTION_FUEL {
        MIN_EXECUTION_FUEL
    } else if requested > MAX_EXECUTION_FUEL {
        MAX_EXECUTION_FUEL
    } else {
        requested
    }
}

/// Subtracts `cost` from `remaining`, failing closed with
/// [`BytecodeBoundsError::FuelExhausted`] when `cost > remaining`.
pub const fn consume_fuel_step_pure(remaining: u32, cost: u32) -> Result<u32, BytecodeBoundsError> {
    if cost > remaining {
        return Err(BytecodeBoundsError::FuelExhausted { remaining, cost });
    }
    Ok(remaining - cost)
}

/// Validates the rule count of a [`CompiledCardRules`] IR bundle against the
/// clamped instruction cap.
pub fn validate_compiled_card_rule_count(
    card: &CompiledCardRules,
    requested_cap: usize,
) -> Result<usize, BytecodeBoundsError> {
    validate_instruction_count_pure(card.rules.len(), requested_cap)
}

#[cfg(kani)]
mod kani_proofs {
    use super::{
        ExecutionBudgetState, MAX_BYTECODE_INSTRUCTIONS, MAX_EXECUTION_FUEL, MIN_EXECUTION_FUEL,
        clamp_fuel_budget_pure, clamp_instruction_cap_pure, consume_fuel_step_pure,
        validate_instruction_count_pure, validate_jump_target_pure,
    };

    #[kani::proof]
    fn kani_instruction_cap_and_jump_target_bounds() {
        let requested_cap: usize = kani::any();
        let count: usize = kani::any();
        let target: usize = kani::any();
        let program_len: usize = kani::any();

        let eff_cap = clamp_instruction_cap_pure(requested_cap);
        assert!(eff_cap >= 1 && eff_cap <= MAX_BYTECODE_INSTRUCTIONS);
        assert_eq!(clamp_instruction_cap_pure(eff_cap), eff_cap);

        let count_ok = validate_instruction_count_pure(count, requested_cap).is_ok();
        assert_eq!(count_ok, count >= 1 && count <= eff_cap);

        let jump_ok = validate_jump_target_pure(target, program_len).is_ok();
        assert_eq!(jump_ok, program_len > 0 && target < program_len);
    }

    #[kani::proof]
    fn kani_fuel_budget_clamp_and_step_conservation() {
        let requested_fuel: u32 = kani::any();
        let requested_ops: u32 = kani::any();
        let remaining: u32 = kani::any();
        let cost: u32 = kani::any();

        let clamped = clamp_fuel_budget_pure(requested_fuel);
        assert!(clamped >= MIN_EXECUTION_FUEL && clamped <= MAX_EXECUTION_FUEL);
        assert_eq!(clamp_fuel_budget_pure(clamped), clamped);

        let step = consume_fuel_step_pure(remaining, cost);
        assert_eq!(step.is_ok(), cost <= remaining);
        if let Ok(next) = step {
            assert!(next <= remaining);
            assert_eq!(next + cost, remaining);
        }

        let state = ExecutionBudgetState::new(requested_fuel, requested_ops);
        assert!(state.op_budget >= MIN_EXECUTION_FUEL && state.op_budget <= MAX_EXECUTION_FUEL);
        if let Ok(after) = state.step_op_pure(cost) {
            assert_eq!(after.ops_executed, 1);
            assert!(after.ops_executed <= after.op_budget);
            assert_eq!(after.fuel_remaining + cost, state.fuel_remaining);
        }
    }
}
