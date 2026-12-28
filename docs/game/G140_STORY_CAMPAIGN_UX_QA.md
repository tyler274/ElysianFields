# G140.182 Story Campaign UX QA (`ef-story-campaign-ux`)

Status: PASS
Crate: `crates/ef-story-campaign-ux`
Test File: `crates/ef-story-campaign-ux/tests/g140_story_campaign_ux_qa_tests.rs`

## Scope Verified

- **Story branch bounds and choice depth caps**: Verifies `STORY_SPOILER_KANI_HARNESS_COUNT == 2`, out-of-bounds book/chapter rejection on `StoryBranchState::new` and `advance_cursor`, filling all `MAX_STORY_BRANCH_DEPTH` (`32`) unique choices and rejecting the 33rd (`BranchDepthExceeded`), `has_flag(64) == false`, `can_unlock_content`, JSON round-trip, and pure-ASCII `SpoilerFirewallError` strings.
- **Spoiler firewall and Stelle canon**: Verifies all 5 canonical encounters are clean of gated names, checks `Stelle` appears in the opening encounter synopsis and `PLAYER_SEAT_ID` displays `"Stelle, Trailblazer"`, confirms `filter_lore_entries_at_cursor` rejects OOB cursors and pre-Book-5A leaks (synthesized at runtime from hex bytes), and verifies `scrub_lore_line_at_cursor` redacts before Book 5A and normalizes non-ASCII bytes to ASCII spaces.
- **Boss Phase 2 single-fire and reward scaling**: Rejects unknown encounter IDs (`StoryCampaignError::UnknownEncounter`), checks HP vs turn-threshold Phase 2 firing (guaranteed at most once), and verifies loss XP (`xp_reward / 4`, zero card unlocks) vs victory XP (`xp_reward`, non-empty unlocks).
- **Deterministic showcase and JSON round-trip**: Verifies repeat equality of `run_story_campaign_showcase()` covering all 5 worlds and Phase 2 triggers, plus lossless pure-ASCII `serde_json` round-trip. Note: `ef-story-campaign-ux` does not expose a standalone hash digest function, so determinism is verified via exact struct/JSON equality.

## Verification Gates

Run offline via `nix develop /home/luluco/code/hsr_by_brando -c` with `CARGO_BUILD_JOBS=2`:

- `cargo fmt -p ef-story-campaign-ux -- --check`
- `cargo clippy -j 2 -p ef-story-campaign-ux --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-story-campaign-ux --offline --locked`
- `cargo test -j 2 -p ef-story-campaign-ux --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Pure-ASCII and clean-room scan on the two owned files.
