# G143.55 Roguelike Screens, Playable Slice, and Onboarding Quests QA

## Scope
Wave `G143.55` audits roguelike screen transition/history bounds, playable
slice turn/legal-action/life/hand clamping, and onboarding quest reward-claim
and non-pay-to-win invariants across `ef-roguelike-bevy-screens`,
`ef-arena-playable-slice`, and `ef-arena-onboarding-quests` with zero
`Cargo.toml` / `Cargo.lock` edits.

## Added Tests
- `crates/ef-roguelike-bevy-screens/tests/g143_roguelike_bevy_screens_qa.rs` (2 tests)
  - Verifies map depth clamping, screen transition matrix fail-closed guards,
    and bounded `ScreenHistoryStack` push/pop symmetry.
- `crates/ef-arena-playable-slice/tests/g143_arena_playable_slice_qa.rs` (2 tests)
  - Verifies turn-cap, legal-action index, saturating life-delta, and hand-size
    bounds plus deterministic pure-ASCII showcase execution.
- `crates/ef-arena-onboarding-quests/tests/g143_arena_onboarding_quests_qa.rs` (2 tests)
  - Verifies idempotent reward claiming, unknown/unearned rejections,
    pure-ASCII non-pay-to-win feature quest specs with commercial frame narrator
    UUID fallback, and 0 ms veteran tutorial skip parity.

## Notes
- No blocking defects uncovered in audited paths.

## Verification
Offline verification (`CARGO_BUILD_JOBS=2 -j 2 --offline --locked`, `nix develop --offline . --no-write-lock-file`):
- `cargo fmt -p ef-roguelike-bevy-screens -p ef-arena-playable-slice -p ef-arena-onboarding-quests -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-roguelike-bevy-screens -p ef-arena-playable-slice -p ef-arena-onboarding-quests --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-roguelike-bevy-screens -p ef-arena-playable-slice -p ef-arena-onboarding-quests --lib --tests`: PASS (`118/118`)
  - `ef-arena-onboarding-quests`: `43/43` (`lib`: 28, `bevy_plugin_tests`: 0, `commander_feature_quests_tests`: 3, `g140_arena_onboarding_quests_audit_tests`: 3, `g140_arena_onboarding_quests_qa_tests`: 3, `g141_onboarding_quests_qa`: 2, `g142_onboarding_quests_qa`: 2, `g143_arena_onboarding_quests_qa`: 2)
  - `ef-arena-playable-slice`: `35/35` (`lib`: 20, `bevy_plugin_tests`: 0, `g140_arena_playable_slice_audit_tests`: 3, `g140_arena_playable_slice_qa_tests`: 4, `g141_playable_slice_qa`: 4, `g143_arena_playable_slice_qa`: 2, `slice_turn_and_legal_action_bounds_tests`: 2)
  - `ef-roguelike-bevy-screens`: `40/40` (`lib`: 0, `ascii_hud_snapshot_tests`: 2, `bevy_plugin_tests`: 0, `g140_roguelike_bevy_screens_audit_tests`: 2, `g140_roguelike_bevy_screens_qa_tests`: 3, `g143_roguelike_bevy_screens_qa`: 2, `qa_roguelike_and_betrayal_gauntlet`: 4, `screen_transition_and_depth_bounds_tests`: 3, `screens_tests`: 24)
- `python3 scripts/check_wall.py`: PASS (`3829 file(s) scanned, 0 violations`)
- Clean-room scan across the 4 new files: `CLEAN-ROOM OK: 4 files` (pure ASCII, zero forbidden paths/tokens/test prefixes).
