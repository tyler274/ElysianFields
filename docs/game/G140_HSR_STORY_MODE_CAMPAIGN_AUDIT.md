# G140 ef-hsr-story-mode-campaign Deep Audit

## Scope

Deep code, logic, security, spoiler-firewall, and clean-room audit of all 7
source files under `crates/ef-hsr-story-mode-campaign/src/` (2,578 lines total):
- `src/lib.rs` (48 lines)
- `src/boss_engine.rs` (205 lines)
- `src/catalog.rs` (859 lines)
- `src/chapter_unlock_and_firewall_bounds.rs` (276 lines)
- `src/save_state.rs` (281 lines)
- `src/session.rs` (785 lines)
- `src/showcase.rs` (124 lines)

Baseline checks:
- `#![forbid(unsafe_code)]` already present at crate root.
- Pure ASCII across all 7 `src/*.rs` files.
- Zero gated v4.x spoiler tokens anywhere in the crate.
- Reuses `ef_design_workbench::fnv1a_64` with zero duplicate hash/PRNG helpers.
- Both zero-escape `#[cfg(kani)]` harnesses in `src/chapter_unlock_and_firewall_bounds.rs` left untouched.

## Findings and Fixes

1. **Unmasked `campaign_clear_bitset` and unbounded `profile_json` in save-profile interop (`src/save_state.rs`)**:
   - `merge_into_save_profile_json` cast `campaign_clear_bitset` with `as u32` without masking against `CAMPAIGN_CLEAR_VALID_MASK`, allowing reserved high bits or `> u32::MAX` values to persist/wrap into the merged profile.
   - Neither `merge_into_save_profile_json` nor `import_from_save_profile_json` enforced `MAX_CAMPAIGN_SAVE_BYTES` (`64 KiB`), unlike `from_json_verified` and `to_json_pretty`.
   - Fix: enforce `profile_json.len() <= MAX_CAMPAIGN_SAVE_BYTES`, use `u32::try_from(...).unwrap_or(0)`, and mask merged bits with `CAMPAIGN_CLEAR_VALID_MASK`.

2. **Zero-width/BiDi stripping and `starting_emblems` coverage in `lint_campaign_text` (`src/session.rs`)**:
   - `lint_campaign_text` did not strip zero-width/BiDi formatting characters before matching clean-room and late-arc spoiler needles, and skipped `chapter.starting_emblems`.
   - Fix: strip `U+200B..=U+200F`, `U+202A..=U+202E`, `U+2066..=U+2069`, and `U+FEFF` inside `check_text` (zero new dependencies) and scan `chapter.starting_emblems`.

3. **Saturating replay clear counter (`src/session.rs`)**:
   - Switched `chapter_clear_counts` increment in `resolve_boss_duel` to `saturating_add(1)`.

## Tests Added

- `crates/ef-hsr-story-mode-campaign/tests/g140_story_mode_campaign_audit_tests.rs` (2 tests covering reserved high-bit masking, `> u32::MAX` non-wrapping handling, and `MAX_CAMPAIGN_SAVE_BYTES` enforcement on merge and import).
