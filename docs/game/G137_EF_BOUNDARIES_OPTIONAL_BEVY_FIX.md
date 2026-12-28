# G137 Fix: `ef-boundaries` Optional Non-Default Bevy Dependency Handling

Follow-up implementation of the remediation plan in
`docs/game/G136_HEADLESS_BEVY_BOUNDARY_AUDIT.md`.

## Summary of Change

- Replaced `parse_dependency_names` with `parse_effective_dependencies` in
  `crates/ef-boundaries/src/lib.rs`:
  - Parses `[features]` (single-line and multi-line arrays) and resolves the
    transitive closure of `default` features (`dep:<name>`, nested features, and
    implicit optional crate features).
  - Parses `[dependencies]` / `[build-dependencies]` / target-scoped
    `.dependencies` entries across single-line inline tables, multi-line inline
    tables, and `[dependencies.<name>]` table sections, stripping TOML comments
    outside quotes.
  - Excludes `bevy` and `bevy_*` entries **only** when both `optional = true`
    and not enabled directly or transitively by `default` features.
  - Retains all non-Bevy dependencies (optional or not) so cross-product and
    persistence boundary checks remain unchanged.
  - Unconditional or default-enabled `bevy` / `bevy_*` deps on headless crates
    continue to fail closed with `HeadlessCrateDependsOnBevy`.
- Added regression test
  `optional_non_default_bevy_deps_allowed_but_default_or_unconditional_fail_closed`
  in `crates/ef-boundaries/tests/workspace_boundaries.rs`.
- Zero changes to any other crate's `Cargo.toml` or `Cargo.lock`.
