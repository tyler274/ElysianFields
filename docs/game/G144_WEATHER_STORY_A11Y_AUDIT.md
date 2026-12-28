# G144.23 Audit Report: `bevy-weather-core`, `ef-story-campaign-ux`, `ef-tutorial-campaign-coach`, `ef-tabletop-shortcuts-a11y`

- Branch: `feat/g144-weather-story-a11y-audit` (base `c65a5fa1`)
- Zero `Cargo.*`/rules edits.

## Production Fix

1. `crates/ef-story-campaign-ux/src/spoiler_firewall_and_branch_bounds.rs` (`fold_confusable`):
   - Extended invisible/format character stripping before gated-token detection to cover Mongolian vowel separator (`\u{180E}`) and math/invisible format chars (`\u{2061}..=\u{2065}`), matching the hardening already applied in `ef-diff-gui` and `ef-card-renderer-core`.

## Added QA Suites

1. `crates/bevy-weather-core/tests/g144_weather_core_audit_qa.rs` (2 tests): verifies NaN/Inf sanitization across atmosphere and character wetness helpers, thunder delay error/clamp bounds, mass-conserving runoff, and monotonic drying.
2. `crates/ef-story-campaign-ux/tests/g144_story_firewall_audit_qa.rs` (1 test): verifies `\u{180E}` and `\u{2060}..=\u{2065}` disguised gated names are blocked before Book 5A and allowed at Book 5A+.
3. `crates/ef-tutorial-campaign-coach/tests/g144_tutorial_coach_audit_qa.rs` (1 test): verifies sequential step-gate monotonicity, hint cooldown throttling, confirmed skip-all starter vault preservation, and deterministic digest changes.
4. `crates/ef-tabletop-shortcuts-a11y/tests/g144_shortcuts_a11y_audit_qa.rs` (1 test): verifies conflict-free default bindings, polite/assertive ARIA throttle gating, and all 5 colorblind palette parity audits.
