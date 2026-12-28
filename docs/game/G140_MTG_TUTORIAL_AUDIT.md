# G140.495 `ef-mtg-tutorial` Audit Report

- **Branch**: `feat/g140-mtg-tutorial-audit` (base `788bc57d` / `feat/g63-unified-desktop-web`)
- **Crate**: `crates/ef-mtg-tutorial` (`#![forbid(unsafe_code)]`, 5 source modules)
- **Scope**: `crates/ef-mtg-tutorial/src/`, `crates/ef-mtg-tutorial/tests/g140_mtg_tutorial_audit_tests.rs`, `docs/game/G140_MTG_TUTORIAL_AUDIT.md`

## Findings & Fixes

1. **Unbounded snapshot JSON and dangling/duplicate lesson state in `GuidanceDirector::from_snapshot_json`** (`src/director.rs`, `src/lib.rs`)
   - `from_snapshot_json` previously passed arbitrary raw JSON directly to `serde_json::from_str` without a byte ceiling or post-decode invariant check, allowing oversized JSON allocations, dangling `current_lesson` IDs absent from `curriculum`, or duplicate entries in `completed_lessons`.
   - Added `MAX_DIRECTOR_SNAPSHOT_BYTES = 1024 * 1024` (re-exported from `lib.rs`) and `DirectorError::SnapshotTooLarge { bytes, max }` failing closed before deserialization.
   - Post-decode validation now returns `DirectorError::UnknownLesson` when `current_lesson` is missing from `curriculum` and deduplicates `completed_lessons` in first-seen order.
2. **Unsanitized control/BiDi/oversized input in `TutorialPrompt::for_gentle_recovery`** (`src/guidance.rs`)
   - `attempted_label` and `reason` were interpolated verbatim into `plain_language_explanation`, exposing UI prompt banners to control-character injection, BiDi/zero-width spoofing, or unbounded strings.
   - Added `sanitize_prompt_fragment` (`MAX_PROMPT_FRAGMENT_CHARS = 256`), mapping `\r`/`\n`/`\t` to spaces and stripping ASCII control chars, zero-width chars (`U+200B..=U+200F`, `U+FEFF`), and BiDi overrides (`U+202A..=U+202E`, `U+2066..=U+2069`).
3. **Regression tests added** (`tests/g140_mtg_tutorial_audit_tests.rs`)
   - `director_snapshot_restore_rejects_oversized_and_dangling_lessons_and_dedups_completed`: verifies `SnapshotTooLarge`, dangling `current_lesson` -> `UnknownLesson`, and `completed_lessons` deduplication.
   - `gentle_recovery_sanitizes_control_bidi_zero_width_and_oversized_inputs`: verifies stripping of control/BiDi/zero-width chars and length bounding.
   - `commander_scenario_rejects_colorless_card_as_positive_subset_drill_and_handles_max_tax`: verifies `active_seat = u8::MAX` normalization, saturating `commander_tax_mana(u32::MAX)`, and rejection of colorless `card_mask = 0` on step 1 of `CommanderTaxAndColorIdentity`.

## Checked & Clean

- `#![forbid(unsafe_code)]` present in `src/lib.rs`; zero `unsafe`, zero `HashMap`/`HashSet`, zero `std::fs`, zero production `.unwrap()`/`.expect()`/`panic!` across all 5 `src/*.rs` modules.
- 100% pure ASCII across all 5 `src/*.rs` modules and test files.
- Both zero-escape `#[cfg(kani)]` harnesses intact (`verify_apnap_order_cycles_four_distinct_seats`, `verify_completion_ratio_bps_clamped`; zero proof assumption escapes).
- Reuses `ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64_update}`.
- Zero `Cargo.toml`/`Cargo.lock` edits, zero early-arc spoiler names, zero `/home/` or `/tmp/` literal paths, zero AI attribution.

## Offline Verification Gates

- `cargo fmt -p ef-mtg-tutorial -- --check`: PASS
- `cargo clippy -j 2 -p ef-mtg-tutorial --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 -p ef-mtg-tutorial --lib --tests --offline --locked`: PASS (`17/17`: `0` unit, `3` `commander_priority_scenarios_tests`, `3` `g140_mtg_tutorial_audit_tests`, `3` `g140_mtg_tutorial_qa_tests`, `8` `tutorial_flow`)
- `python3 scripts/check_wall.py`: PASS (`3439` file(s) scanned, `0` violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `decklist_visibility_enum=2`, `Direct External Deps=0`, `Merge Candidates=0`)
