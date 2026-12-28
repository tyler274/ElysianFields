# G143.36 Ranked, Genre Bridge, and Campaign Coach QA

## Scope
Wave `G143.36` audits MMR/season reset/tier bounds, genre transition
isolation and ASCII safety, and campaign coach curriculum/hint invariants
across `ef-ranked-season-ops`, `ef-inscryption-genre-bridge`, and
`ef-tutorial-campaign-coach` with zero `Cargo.toml` / `Cargo.lock` edits.

## Added Tests
- `crates/ef-ranked-season-ops/tests/g143_ranked_season_qa.rs`
  - Verifies `soft_reset_tier` never promotes, `reward_for_tier` shards are
    monotonic, empty Mythic cohorts stay empty, `effective_rating_band` caps
    cleanly, and repeated Glicko-2 updates stay deterministic within
    `[MIN_RATING_FLOOR, MAX_RATING_CEIL]`.
- `crates/ef-inscryption-genre-bridge/tests/g143_genre_bridge_qa.rs`
  - Verifies dormant `ClinicMinigame` isolation across all live `GenreNode`s,
    pure-ASCII `transition_matrix`, blank-player/dormant `GenreRouter::new`
    rejections, and deterministic showcase output.
- `crates/ef-tutorial-campaign-coach/tests/g143_campaign_coach_qa.rs`
  - Verifies `canonical_coach_lessons()` matches `ordered_tutorial_curriculum()`,
    all 4 hint ladder tiers (`nudge`, `highlight`, `explain`,
    `auto_demonstrate`) are pure ASCII and spoiler-free, and showcase output
    is deterministic.

## Notes
- No blocking defects uncovered in audited paths.

## Verification
- Offline verification results (`CARGO_BUILD_JOBS=2 -j 2 --offline --locked`):
  - `cargo fmt -p ef-ranked-season-ops -p ef-inscryption-genre-bridge -p ef-tutorial-campaign-coach -- --check`: PASS
  - `cargo clippy -j 2 --offline --locked -p ef-ranked-season-ops -p ef-inscryption-genre-bridge -p ef-tutorial-campaign-coach --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo test -j 2 --offline --locked -p ef-ranked-season-ops -p ef-inscryption-genre-bridge -p ef-tutorial-campaign-coach --lib --tests`: PASS (97/97)
    - `ef-inscryption-genre-bridge`: 31/31 (lib 0, `cross_genre_handoff_invariants_tests` 2, `g140_inscryption_genre_bridge_audit_tests` 3, `g140_inscryption_genre_bridge_qa_tests` 4, `g143_genre_bridge_qa` 2, `inscryption_genre_bridge_tests` 20)
    - `ef-ranked-season-ops`: 30/30 (lib 0, `g140_ranked_season_ops_audit_tests` 3, `g140_ranked_season_ops_qa_tests` 3, `g142_ranked_season_qa` 3, `g143_ranked_season_qa` 2, `rank_tier_decay_and_reward_bounds_tests` 2, `ranked_season_ops_tests` 17)
    - `ef-tutorial-campaign-coach`: 36/36 (lib 0, `ascii_hud_snapshot_tests` 2, `g140_tutorial_campaign_coach_audit_tests` 2, `g140_tutorial_campaign_coach_qa_tests` 3, `g141_tutorial_coach_qa` 3, `g143_campaign_coach_qa` 2, `step_gate_and_skip_unlock_bounds_tests` 2, `story_to_commander_tactics_tests` 3, `tutorial_coach_tests` 19)
  - `python3 scripts/check_wall.py`: PASS (3781 files scanned, 0 violations)
  - Clean-room scan: PASS (0 violations across all 4 added files)
