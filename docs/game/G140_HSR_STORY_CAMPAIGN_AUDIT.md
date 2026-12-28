# G140.329 Audit and Hardening: `ef-hsr-story-campaign-complete`

Pure-ASCII audit and hardening of `crates/ef-hsr-story-campaign-complete/src/` covering Book 1-4B Spoiler Firewall gating, atomic volume unlock/reset semantics, replay-counter overflow safety, and source ASCII hygiene.

## Findings & Fixes

1. **Downstream Spoiler Firewall atomicity in `complete_act` (`src/progression_and_spoiler.rs`, FIXED)**:
   - Previously `CampaignProgressionState::complete_act` unlocked newly eligible downstream volumes and raised `max_unlocked_book` without calling `check_volume_metadata_spoiler_safe(candidate, &[])` (unlike `unlock_volume`).
   - Pre-validated every newly eligible downstream volume before mutating `completed_acts`, `defeated_bosses`, `completed_volumes`, `total_xp_awarded`, `unlocked_volumes`, or `max_unlocked_book`, so a tainted downstream volume fails closed atomically with `CampaignCompleteError::SpoilerAliasLeak`.
2. **Atomic save/reset helper (`src/progression_and_spoiler.rs`, ADDED)**:
   - Added `CampaignProgressionState::reset_to_book_one(&mut self, catalog)` which builds `Self::new_book_one(catalog)?` before assigning `*self`, clearing completed acts, bosses, completed volumes, replay counters, XP, and future-book card unlocks while leaving `self` untouched if Book 1 fails spoiler validation.
3. **Replay count overflow guard (`src/progression_and_spoiler.rs`, FIXED)**:
   - Replaced `.sum()` in `inspect_volume` with `.fold(0_u32, u32::saturating_add)` so aggregate replay counts cannot overflow in debug builds near `u32::MAX`.
4. **Pure-ASCII source hygiene (`src/campaign_catalog.rs`, `src/lib.rs`, FIXED)**:
   - Replaced 6 non-ASCII en-dashes (`U+2013`) in doc comments (`4` in `campaign_catalog.rs`, `2` in `lib.rs`) with ASCII `-`. All 5 `src/*.rs` files are now 100% pure ASCII.
5. **Atmosphere, thunder, and Commercial voice gates verified (PASS)**:
   - `compute_stage_thunder_cue` clamps distance to `50_000 m` and enforces reduced-motion caps (`<= 3_500 bps`, `>= 600 ms`), `resolve_stage_narrator_voice_id` routes Commercial clone/blank voices to `CANONICAL_NARRATOR_FALLBACK_ID`, and `text_passes_stage_spoiler_firewall` blocks Books `0..=4` including Unicode confusables.

## Files Changed

- `crates/ef-hsr-story-campaign-complete/src/progression_and_spoiler.rs`: atomic downstream spoiler validation in `complete_act`, `reset_to_book_one`, saturating `replay_count`.
- `crates/ef-hsr-story-campaign-complete/src/campaign_catalog.rs`: ASCII `-` in doc comments.
- `crates/ef-hsr-story-campaign-complete/src/lib.rs`: ASCII `-` in doc comments.
- `crates/ef-hsr-story-campaign-complete/tests/g140_hsr_story_campaign_audit_tests.rs`: 4 regression tests covering saturating replay count, atomic tainted-downstream rejection, atomic reset to Book 1, and pure-ASCII catalog metadata.
- `docs/game/G140_HSR_STORY_CAMPAIGN_AUDIT.md`: this report.

## Gate Results (Offline, Locked, `CARGO_BUILD_JOBS=2`)

- `cargo fmt -p ef-hsr-story-campaign-complete -- --check`: PASS
- `cargo clippy -j 2 -p ef-hsr-story-campaign-complete --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 6.78s)
- `cargo test -j 2 -p ef-hsr-story-campaign-complete --lib --test g140_hsr_story_campaign_audit_tests --test g140_hsr_story_campaign_complete_qa_tests --test stage_atmosphere_director_tests --offline --locked`: PASS (32/32: lib 20/20 [0.07s], `g140_hsr_story_campaign_audit_tests` 4/4 [0.02s], `g140_hsr_story_campaign_complete_qa_tests` 3/3 [0.03s], `stage_atmosphere_director_tests` 5/5 [0.01s]; build 13.29s)
- `python3 scripts/check_wall.py`: PASS (`3272 file(s) scanned, 0 violations`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`merge_candidates=0`, `Direct External Deps=0`, `fnv1a_fn=93`, `sha256_fn=17`, `decklist_visibility_enum=2`)
- Clean-room diff scan: PASS (`CLEAN_ROOM_DIFF_OK added_lines=165 src_all_ascii=True`)
