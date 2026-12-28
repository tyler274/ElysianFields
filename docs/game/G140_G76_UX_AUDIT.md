# G140 G76 UX Audit

Audit and hardening of `crates/ef-arena-bevy-gui/src/g76_ux.rs` with focused
regression tests in `crates/ef-arena-bevy-gui/tests/g140_g76_ux_audit_tests.rs`.

## Findings & Fixes

1. **Silent failure / false success in `G76UxResource::complete_lesson`**:
   - Previously `complete_lesson` discarded the `Result` from
     `OnboardingProgress::record_lesson_completion` and always set
     `status_message = Some("Completed onboarding lesson: <id>")`, even on
     invalid or unknown lesson IDs.
   - Now fails closed on `Err(err)` without claiming a reward or reporting
     completion, setting `Onboarding lesson rejected: <err>`.
2. **ASCII sanitization & bounded status length**:
   - Added `MAX_G76_STATUS_BYTES` (`256`) and `sanitize_ascii_status(&str)`
     (maps control/non-ASCII chars to `?` and caps length at `256` bytes),
     applied to `complete_lesson` status messages.
3. **Transient overlay reset helper**:
   - Added `G76UxResource::reset_transient_state(&mut self)` clearing
     `full_control`, `arrows_enabled`, `targeting_overlay` (via
     `clear_overlay`), and `status_message` while preserving
     `onboarding_progress` and `veteran_skipped`.
4. **Targeting SVG audit & `B0004` hygiene**: PASS
   - Verified zero duplicate SVG IDs and zero dangling `url(#...)` references.
   - Verified zero `VIS_B0004` / `NODE_B0004` violations and pure-ASCII `Text`
     nodes across `spawn_g76_tabletop_strip` (with arrows ON) and
     `spawn_color_challenge_panel`.
5. **External-crate note (not edited here)**:
   - `crates/ef-arena-onboarding-quests/src/bevy_plugin.rs:358,459` emits
     `Narrator Fallback: Aha <U+00B7> Calibre narrator (...)` outside
     `g76_ux.rs`.
