# Wave G141 Story Campaign & Story Duel QA

Targets: `crates/ef-story-campaign-ux` and `crates/ef-story-duel` (branch `feat/g141-story-qa` off `1de02567`).
Scope: test-only and documentation additions (`#![forbid(unsafe_code)]`, zero `Cargo.toml`/`Cargo.lock` edits, zero runtime code changes).

## Added Test Suites

- `crates/ef-story-campaign-ux/tests/g141_story_campaign_qa.rs` (5 tests)
  - `five_world_story_progression_and_branch_cursor_invariants`: validates all 5 canonical encounters map to `HertaSpaceStation`, `JariloVI`, `XianzhouLuofu`, `Penacony`, and `Amphoreus`, link to valid `ef_campaign_meta::find_chapter` records, have unique encounter/chapter/boss IDs and 15 distinct card unlock IDs, strictly increasing `xp_reward`, non-decreasing `boss_starting_life`, valid `hp_threshold`, monotonic `StoryBranchState` cursor advancement through `(MAX_STORY_BOOK_INDEX, MAX_CHAPTERS_PER_BOOK)`, `MAX_STORY_BRANCH_DEPTH` capping, and `can_unlock_content` gating.
  - `chapter_indexed_spoiler_firewall_blocks_obfuscated_pre_5a_tokens`: verifies `BOOK_5A_UNLOCK_INDEX == 5`, exact boundary predicates (`is_story_entry_visible_pure`, `is_line_spoiler_blocked_pure`), obfuscation folding (`plain`, leetspeak, zero-width split, repeated chars, fullwidth, bidi reversal synthesized via `concat!`), `scrub_lore_line_at_cursor`, `filter_lore_entries_at_cursor` failing closed at `(4, 12)` while unlocking at `(5, 0)`, and clean audits over all 5 encounters' reader-facing text and cue IDs.
  - `commercial_narrator_fallback_uuid_holds_for_all_encounter_cards`: verifies `ef_hsr_sets::HSR_SETS_COMMERCIAL_NARRATOR_UUID` equals `00613a3b-6460-4b4c-81df-13b06418310e`, confirms `resolve_card_narrator_fallback` and `validate_card_voice_fallback` resolve every encounter's `boss_card_id` and `card_unlocks` to that UUID when `non_commercial_only = true` or empty, and confirms mismatched fallback IDs report `preserves_canonical_fallback == false`.
  - `zero_delay_skip_parity_across_guidance_and_phase_jumps`: verifies zero-wait parity between direct `StoryEncounterSession::play_deterministic_showcase()` and `run_story_campaign_showcase()`, verifies `GuidanceLevel::ExpertOff` matches `recommended_guidance` on `winner`, `xp_awarded`, `cards_unlocked`, `boss_phase2_triggered`, `phase2_events`, and `final_boss_life` (while suppressing tips and undo offers to `0`), and verifies single-jump lethal damage produces the same Phase 2 event and rewards as stepped threshold damage.
  - `canonical_encounters_and_report_json_bytes_are_deterministic_and_ascii`: pins byte-identical pure-ASCII JSON serialization across repeated runs, spoiler-free output, and `StoryCampaignReport` round-trip equality.

- `crates/ef-story-duel/tests/g141_story_duel_qa.rs` (4 tests)
  - `script_walk_checkpoint_tamper_matrix_and_defeat_cue_progression`: walks `0..=MAX_ENCOUNTER_SCRIPT_STEPS` (`256`) strictly one step at a time, rejects step overflow, confirms `EncounterCheckpoint` rejects single-bit flips across all 8 fields (`encounter_id`, `book_index`, `chapter_index`, `script_step`, `total_steps`, `player_life`, `boss_phase`, `integrity_seal`), and verifies eliminating lead seat `PlayerId(0)` triggers `hss-00-defeat` and not `hss-00-victory`.
  - `chapter_indexed_spoiler_firewall_and_early_volume_prefixes`: verifies `SPOILER_BOOK_5A_GATE == 5`, `is_dialogue_gate_unlocked_pure`, `is_book_5a_restricted_alias_allowed_pure`, `check_dialogue_line_allowed` across books `0..=5`, `validate_spoiler_firewall` rejection of zero-width obfuscated gated tokens on `book-01`, `book-04b`, `n1-1`, and `nc1`, unlock on `book-05a`, and cross-volume early-hook rejection (`n4-1` hook on a `book-05a` encounter).
  - `commercial_narrator_fallback_uuid_enforced_by_stage3d_validator`: validates `DistributionProfile::Commercial` Stage3D projections across all 3 `story_catalog()` encounters using `ef_stage3d_core::validate_act` with `00613a3b-6460-4b4c-81df-13b06418310e`, confirming non-cloned narrator passes and `non_commercial_only = true` fails closed with `CommercialVoiceLicenseViolation`.
  - `zero_ms_cue_skip_parity_and_deterministic_digests`: verifies `0ms` `StageCueWindow` durations pass `validate_cue_window_pure`, `validate_cue_pair_monotonic_pure`, and `validate_cue_timeline_slice`; verifies repeated `run_pod_turn_loop` and explicit `BossPhaseShift` runs match on `total_turns`, `total_priority_passes`, `fired_cue_hooks`, `final_active_players`, and `reached_turn_limit`; pins pure-ASCII JSON round-trip equality and `compute_checkpoint_seal` determinism/sensitivity.

## Real Non-Blocking Gaps Observed

1. **`ef-story-campaign-ux` has no narrator voice UUID field or explicit skip toggle**:
   - `StoryEncounterSpec`, `BossPhaseTrigger`, and `EncounterOutcome` do not carry `narrator_voice_id` or `fallback_narrator_uuid`. Commercial fallback UUID verification currently runs through dependency `ef-hsr-sets` (`HSR_SETS_COMMERCIAL_NARRATOR_UUID`).
   - There is no explicit `0ms` animation-skip config flag on `StoryEncounterSession`; showcase execution runs synchronously with zero waits.
2. **`ef-story-duel::encounter::build_firewall_projection_for_hooks` uses placeholder voice ID**:
   - `crates/ef-story-duel/src/encounter.rs` populates `narrator_voice_id` and `cast[].voice_id` with `"narrator-default"` and `distribution_profile: DistributionProfile::NonCommercial` for spoiler-firewall projection, rather than `00613a3b-6460-4b4c-81df-13b06418310e`. Production Commercial enforcement is delegated to `ef-stage3d-core::validate_act`.
   - Beats in that projection set `pause_ms: 0`; there is no separate story-duel skip-mode API.

## Verification Results

Commands executed inside `nix develop <flake-dir> -c env CARGO_BUILD_JOBS=2 ...`:

- `cargo fmt -p ef-story-campaign-ux -p ef-story-duel -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-story-campaign-ux -p ef-story-duel --all-targets -- -D warnings`: PASS (0 warnings, `11.78s`)
- `cargo test -j 2 --offline --locked -p ef-story-campaign-ux -p ef-story-duel --lib --tests`: PASS (`42/42`)
  - `ef-story-campaign-ux`: `24/24` (`lib`: 0, `bevy_plugin_tests`: 0, `g140_story_campaign_ux_audit_tests`: 3, `g140_story_campaign_ux_qa_tests`: 4, `g141_story_campaign_qa`: 5, `spoiler_firewall_and_branch_bounds_tests`: 2, `story_campaign_ux`: 10)
  - `ef-story-duel`: `18/18` (`lib`: 0, `encounter_script_and_checkpoint_bounds_tests`: 2, `g140_story_duel_audit_tests`: 3, `g140_story_duel_qa_tests`: 3, `g141_story_duel_qa`: 4, `story_and_commander_pod`: 6)
