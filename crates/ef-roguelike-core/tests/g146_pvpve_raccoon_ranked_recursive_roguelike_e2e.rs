//! G146 E2E coverage for `ef-roguelike-core`: HP delta conservation,
//! boss-gate key checks, and relic stack ceiling invariants.

#![forbid(unsafe_code)]

use ef_roguelike_core::{
    MAX_RELIC_STACKS_PER_TYPE, apply_hp_delta_pure, can_add_relic_stack_pure,
    can_enter_boss_gate_pure,
};

#[test]
fn roguelike_core_hp_keys_and_relic_stack_bounds_hold() {
    assert_eq!(apply_hp_delta_pure(40, 50, i32::MAX), 50);
    assert_eq!(apply_hp_delta_pure(40, 50, i32::MIN), 0);
    assert_eq!(apply_hp_delta_pure(999, 50, 0), 50);
    assert!(can_enter_boss_gate_pure(3, 3));
    assert!(!can_enter_boss_gate_pure(3, 2));
    assert!(can_add_relic_stack_pure(2, 3, MAX_RELIC_STACKS_PER_TYPE));
    assert!(!can_add_relic_stack_pure(3, 3, MAX_RELIC_STACKS_PER_TYPE));
}
