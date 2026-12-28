# `ef-ecs-verifier` Archetype and Invariant Bounds

Pure-integer, crate-root `#![forbid(unsafe_code)]`, `wasm32`-clean bounds module at
`crates/ef-ecs-verifier/src/archetype_and_invariant_bounds.rs`.

## Guarantees

1. **Archetype Entity-Capacity Clamping**: `clamp_archetype_capacity` clamps limits
   into `[1, 1_048_576]` (default `65_536`). `ArchetypeSlotState::spawn_entity` and
   `validate_archetype_entity_count` fail closed on capacity exhaustion.
2. **Generation-Counter Wrap Safety**: `next_entity_generation_checked` and
   `ArchetypeSlotState::bump_generation` use checked `u32` addition and fail closed at
   `u32::MAX` with `GenerationExhausted` instead of wrapping.
3. **Invariant Check Conservation**: `validate_invariant_accounting` and
   `InvariantCheckAccounting::record_checked` reject `total == 0`, checked-add overflow,
   and `passed + failed + skipped != total`.

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`ECS_VERIFIER_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_archetype_capacity_and_generation_wrap_safety`
- `kani_invariant_check_accounting_exact_conservation`
