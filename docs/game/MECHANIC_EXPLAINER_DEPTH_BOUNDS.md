# Mechanic Explainer Tooltip Depth & CR Citation Bounds

Module: `crates/ef-mechanic-explainer/src/tooltip_depth_and_cr_citation_bounds.rs`

Pure-integer, zero-float, zero-`unsafe`, `wasm32`-clean bounds for nested
mechanic tooltips, `ExplainDepth` verbosity tiers, Comprehensive Rules citation
formatting, and pure-ASCII summary truncation.

## Guarantees

1. **Bounded Cycle-Proof Recursion**: `expand_tooltip_stack_bounded` enforces
   `max_depth <= 3` (`MAX_TOOLTIP_RECURSION_DEPTH`), node budget `<= 16`, and
   active-path cycle rejection via `BTreeSet`.
2. **Verbosity Tier Selection**: Reuses `crate::types::ExplainDepth`
   (`Beginner`, `Standard`, `ComprehensiveRules`) and seals a deterministic
   16-hex digest reusing `crate::fnv1a_64`.
3. **CR Citation & Truncation Bounds**: `format_cr_citation` validates
   `major in 100..=999`, `minor <= 999`, and lowercase ASCII sub-letters;
   `truncate_ascii_bounded` emits strictly printable ASCII within `<= 240` bytes.

## Formal Proof Harnesses

- `proof_tooltip_depth_cap_never_exceeds_three` (zero escapes)
- `proof_cr_rule_validation_rejects_out_of_range` (zero escapes)
