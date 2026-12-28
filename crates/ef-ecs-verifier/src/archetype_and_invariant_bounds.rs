//! Pure-integer archetype entity-capacity clamping, overflow-safe generation counters,
//! and exact invariant-check accounting conservation for `ef-ecs-verifier`.
//!
//! Crate-root `#![forbid(unsafe_code)]` applies. Zero floats, zero unordered maps,
//! zero clocks, zero randomness, zero local hash helpers, and `wasm32`-clean.

use thiserror::Error;

/// Number of unconditional zero-escape Kani harnesses defined in this module.
pub const ECS_VERIFIER_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Minimum allowed archetype entity capacity.
pub const MIN_ARCHETYPE_ENTITIES: u64 = 1;
/// Default archetype entity capacity cap.
pub const DEFAULT_MAX_ARCHETYPE_ENTITIES: u64 = 65_536;
/// Hard upper bound on archetype entity capacity.
pub const MAX_ARCHETYPE_ENTITIES: u64 = 1_048_576;

/// Initial non-zero entity generation counter.
pub const INITIAL_ENTITY_GENERATION: u32 = 1;

/// Outcome bucket for a single ECS invariant check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvariantOutcome {
    Passed,
    Failed,
    Skipped,
}

/// Fail-closed validation errors for archetype bounds and invariant accounting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum EcsVerifierBoundsError {
    #[error("archetype entity count {entity_count} exceeds cap {max_entities}")]
    ArchetypeCapacityExceeded {
        entity_count: u64,
        max_entities: u64,
    },
    #[error("entity generation counter exhausted at {current}")]
    GenerationExhausted { current: u32 },
    #[error("invariant check total count must be greater than zero")]
    InvariantZeroTotal,
    #[error("invariant check counter overflowed u64")]
    InvariantCounterOverflow,
    #[error(
        "invariant check conservation mismatch: passed={passed} + failed={failed} + skipped={skipped} != total={total}"
    )]
    InvariantConservationMismatch {
        passed: u64,
        failed: u64,
        skipped: u64,
        total: u64,
    },
}

/// Bounded archetype slot state with overflow-safe generation counter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArchetypeSlotState {
    pub entity_count: u64,
    pub max_entities: u64,
    pub generation: u32,
}

impl Default for ArchetypeSlotState {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_ARCHETYPE_ENTITIES)
    }
}

impl ArchetypeSlotState {
    /// Creates an empty archetype slot state with clamped entity capacity.
    #[must_use]
    pub const fn new(requested_max_entities: u64) -> Self {
        Self {
            entity_count: 0,
            max_entities: clamp_archetype_capacity(requested_max_entities),
            generation: INITIAL_ENTITY_GENERATION,
        }
    }

    /// Spawns one entity into the archetype slot, failing closed at capacity.
    pub const fn spawn_entity(self) -> Result<Self, EcsVerifierBoundsError> {
        let cap = clamp_archetype_capacity(self.max_entities);
        let next_count = match self.entity_count.checked_add(1) {
            Some(c) => c,
            None => {
                return Err(EcsVerifierBoundsError::ArchetypeCapacityExceeded {
                    entity_count: self.entity_count,
                    max_entities: cap,
                });
            }
        };
        if next_count > cap {
            return Err(EcsVerifierBoundsError::ArchetypeCapacityExceeded {
                entity_count: next_count,
                max_entities: cap,
            });
        }
        Ok(Self {
            entity_count: next_count,
            max_entities: cap,
            generation: self.generation,
        })
    }

    /// Advances the archetype generation counter without wrapping.
    pub const fn bump_generation(self) -> Result<Self, EcsVerifierBoundsError> {
        let next_gen = match next_entity_generation_checked(self.generation) {
            Ok(g) => g,
            Err(err) => return Err(err),
        };
        Ok(Self {
            entity_count: self.entity_count,
            max_entities: clamp_archetype_capacity(self.max_entities),
            generation: next_gen,
        })
    }
}

/// Conserved invariant-check accounting ledger (`passed + failed + skipped == total > 0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvariantCheckAccounting {
    pub passed: u64,
    pub failed: u64,
    pub skipped: u64,
    pub total: u64,
}

impl InvariantCheckAccounting {
    /// Validates and constructs a conserved invariant-check accounting tuple.
    pub const fn new(
        passed: u64,
        failed: u64,
        skipped: u64,
        total: u64,
    ) -> Result<Self, EcsVerifierBoundsError> {
        validate_invariant_accounting(passed, failed, skipped, total)
    }

    /// Returns `true` when `total > 0` and `passed + failed + skipped == total` without overflow.
    #[must_use]
    pub const fn is_conserved(self) -> bool {
        if self.total == 0 {
            return false;
        }
        match self.passed.checked_add(self.failed) {
            Some(exec) => match exec.checked_add(self.skipped) {
                Some(sum) => sum == self.total,
                None => false,
            },
            None => false,
        }
    }

    /// Records one check outcome while preserving exact conservation.
    pub const fn record_checked(
        self,
        outcome: InvariantOutcome,
    ) -> Result<Self, EcsVerifierBoundsError> {
        let valid =
            match validate_invariant_accounting(self.passed, self.failed, self.skipped, self.total)
            {
                Ok(v) => v,
                Err(err) => return Err(err),
            };
        let next_total = match valid.total.checked_add(1) {
            Some(t) => t,
            None => return Err(EcsVerifierBoundsError::InvariantCounterOverflow),
        };
        let (passed, failed, skipped) = match outcome {
            InvariantOutcome::Passed => match valid.passed.checked_add(1) {
                Some(p) => (p, valid.failed, valid.skipped),
                None => return Err(EcsVerifierBoundsError::InvariantCounterOverflow),
            },
            InvariantOutcome::Failed => match valid.failed.checked_add(1) {
                Some(f) => (valid.passed, f, valid.skipped),
                None => return Err(EcsVerifierBoundsError::InvariantCounterOverflow),
            },
            InvariantOutcome::Skipped => match valid.skipped.checked_add(1) {
                Some(s) => (valid.passed, valid.failed, s),
                None => return Err(EcsVerifierBoundsError::InvariantCounterOverflow),
            },
        };
        Ok(Self {
            passed,
            failed,
            skipped,
            total: next_total,
        })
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

/// Clamps an archetype entity-capacity limit into `[MIN_ARCHETYPE_ENTITIES, MAX_ARCHETYPE_ENTITIES]`.
#[must_use]
pub const fn clamp_archetype_capacity(requested: u64) -> u64 {
    clamp_u64(requested, MIN_ARCHETYPE_ENTITIES, MAX_ARCHETYPE_ENTITIES)
}

/// Validates `entity_count <= clamp_archetype_capacity(requested_max_entities)`.
pub const fn validate_archetype_entity_count(
    entity_count: u64,
    requested_max_entities: u64,
) -> Result<u64, EcsVerifierBoundsError> {
    let max_entities = clamp_archetype_capacity(requested_max_entities);
    if entity_count > max_entities {
        return Err(EcsVerifierBoundsError::ArchetypeCapacityExceeded {
            entity_count,
            max_entities,
        });
    }
    Ok(entity_count)
}

/// Checked increment for entity generation counters, failing closed at `u32::MAX` without wrapping.
pub const fn next_entity_generation_checked(current: u32) -> Result<u32, EcsVerifierBoundsError> {
    match current.checked_add(1) {
        Some(next) => Ok(next),
        None => Err(EcsVerifierBoundsError::GenerationExhausted { current }),
    }
}

/// Validates exact conservation `passed + failed + skipped == total > 0`.
pub const fn validate_invariant_accounting(
    passed: u64,
    failed: u64,
    skipped: u64,
    total: u64,
) -> Result<InvariantCheckAccounting, EcsVerifierBoundsError> {
    if total == 0 {
        return Err(EcsVerifierBoundsError::InvariantZeroTotal);
    }
    let exec = match passed.checked_add(failed) {
        Some(e) => e,
        None => return Err(EcsVerifierBoundsError::InvariantCounterOverflow),
    };
    let sum = match exec.checked_add(skipped) {
        Some(s) => s,
        None => return Err(EcsVerifierBoundsError::InvariantCounterOverflow),
    };
    if sum != total {
        return Err(EcsVerifierBoundsError::InvariantConservationMismatch {
            passed,
            failed,
            skipped,
            total,
        });
    }
    Ok(InvariantCheckAccounting {
        passed,
        failed,
        skipped,
        total,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_archetype_capacity_and_generation_wrap_safety() {
        let raw_cap: u64 = kani::any();
        let entity_count: u64 = kani::any();
        let generation: u32 = kani::any();

        let eff_cap = clamp_archetype_capacity(raw_cap);
        assert!(eff_cap >= MIN_ARCHETYPE_ENTITIES && eff_cap <= MAX_ARCHETYPE_ENTITIES);
        assert!(clamp_archetype_capacity(eff_cap) == eff_cap);

        match validate_archetype_entity_count(entity_count, raw_cap) {
            Ok(count) => {
                assert!(count == entity_count && count <= eff_cap);
            }
            Err(EcsVerifierBoundsError::ArchetypeCapacityExceeded {
                entity_count: err_count,
                max_entities,
            }) => {
                assert!(err_count == entity_count && max_entities == eff_cap);
                assert!(entity_count > eff_cap);
            }
            Err(_) => unreachable!(),
        }

        match next_entity_generation_checked(generation) {
            Ok(next) => {
                assert!(generation < u32::MAX);
                assert!(next == generation + 1 && next > generation);
            }
            Err(EcsVerifierBoundsError::GenerationExhausted { current }) => {
                assert!(generation == u32::MAX && current == generation);
            }
            Err(_) => unreachable!(),
        }
    }

    #[kani::proof]
    fn kani_invariant_check_accounting_exact_conservation() {
        let passed: u64 = kani::any();
        let failed: u64 = kani::any();
        let skipped: u64 = kani::any();
        let total: u64 = kani::any();

        let sum_opt = passed
            .checked_add(failed)
            .and_then(|e| e.checked_add(skipped));
        match validate_invariant_accounting(passed, failed, skipped, total) {
            Ok(acc) => {
                assert!(acc.is_conserved());
                assert!(acc.total > 0 && sum_opt == Some(total));
            }
            Err(EcsVerifierBoundsError::InvariantZeroTotal) => {
                assert!(total == 0);
            }
            Err(EcsVerifierBoundsError::InvariantCounterOverflow) => {
                assert!(total > 0 && sum_opt.is_none());
            }
            Err(EcsVerifierBoundsError::InvariantConservationMismatch { .. }) => {
                assert!(total > 0 && sum_opt.is_some() && sum_opt != Some(total));
            }
            Err(_) => unreachable!(),
        }
    }
}
