# Workspace Boundaries Zone Clamp & Budget Guards

Pure-integer, `wasm32`-clean range clamping, cross-layer permission guards,
and bounded budget accounting in `ef-boundaries::boundary_clamp_and_zone_bounds`.

## Design Invariants

- **Strict range clamping**: `clamp_to_boundary_pure` rejects inverted bounds
  (`min > max`) fail-closed; `clamp_to_boundary_normalized_pure` always returns
  a value inside `[min(a, b), max(a, b)]`.
- **Fail-closed cross-layer isolation**: `LayerZone` isolates `SharedCore`,
  `HeadlessDomain`, `UiClient`, `PersistenceServer`, and `ExternalBridge`,
  forbidding upward imports and mutual UI/persistence/bridge coupling.
- **Bounded budget accounting**: `spend_boundary_budget_pure` preserves
  `spent <= limit` and `spent + remaining == limit`, failing closed on
  overspend or corrupted over-limit states.
- **Formal verification**: Two unconditional `#[cfg(kani)]` harnesses prove
  range clamping soundness, layer isolation, and budget conservation.
