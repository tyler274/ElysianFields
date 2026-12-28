# G141 Arena UX and Interactive Duel QA

Wave G141.72 adds targeted QA suites in
`crates/ef-arena-ux/tests/g141_arena_ux_qa.rs` and
`crates/ef-interactive-duel/tests/g141_interactive_duel_qa.rs`
(`#![forbid(unsafe_code)]`) covering auto-tapper locking/priority, combat
keyword previews, London Mulligan and Bo3 atomic rollback, adaptive tooltips,
bounded replay-log eviction, save profile validation, and replay determinism.
No `Cargo.toml`, `Cargo.lock`, or runtime files were modified.

## Verified Invariants

### `ef-arena-ux` (`4` new tests, `28/28` total)

1. `auto_tap_respects_manual_locks_priority_tiers_hybrid_and_empty_cost`:
   - Empty `ManaCost` produces an empty `TapPlan` even with zero sources.
   - All-locked or all-tapped pools fail closed with
     `AutoTapError::NoUnlockedSources`.
   - `auto_tap_for_cost` taps `Basic` before `Dual` before `Utility`, never
     taps manually locked sources, satisfies Phyrexian, hybrid, colorless, and
     generic pips, and reports exact `missing_colored` deficits on shortfall.
2. `combat_preview_models_keywords_commander_damage_and_degenerate_stats`:
   - Unblocked `Commander` with `Lifelink` deals exact defending-player damage,
     commander damage delta, and lifelink gain.
   - `FirstStrike` + `Deathtouch` eliminates two blockers before regular
     damage is dealt back.
   - `Deathtouch` + `Trample` + `Lifelink` assigns `1` damage to each blocker,
     tramples `4` excess damage to the defending player with matching commander
     damage delta, gains `6` lifelink life, and kills both blockers and the
     `6/6` attacker when the two `5/5` blockers deal `10` damage back
     simultaneously.
   - Negative power and zero toughness stay safe without panics or negative
     damage.
3. `london_mulligan_short_deck_duplicates_and_bo3_atomic_rollback`:
   - Short deck (`deck_total == 4`, `mulligan_count == 5`) caps drawn hand and
     required bottoms at `4`.
   - Duplicate card IDs across library/hand and within `bottom_ids` fail closed
     with `MulliganSideboardError::DuplicateCardId`.
   - `Bo3DecklistPool::swap_cards` rolls back atomically on missing swap cards
     and rejects swaps violating `main >= 60` or `side <= 15`.
4. `stack_stop_policy_and_illegal_tooltips_honor_guidance_tiers`:
   - `StackStopPolicy::AlwaysPause` pauses on a non-empty stack with `0` legal
     responses, while `PauseOnlyIfLegalResponse` auto-passes at `0` and pauses
     at `2`.
   - Illegal tooltips (`InsufficientMana`, `NotYourPriority`, `EmptyStack`,
     `SummoningSickness`) emit pure-ASCII text, non-empty CR citations,
     `RewindOffer::Show` iff `guidance.allows_safe_rewind_by_default()`, and
     expected `highlight_kind` keys under `HandHeld`.

### `ef-interactive-duel` (`4` new tests, `41/41` total)

1. `replay_log_cap_eviction_empty_menu_and_turn_ceiling_guards`:
   - `BoundedReplayLog::new` rejects `0`, `MAX_REPLAY_LOG_ENTRIES + 1`, and
     `usize::MAX`.
   - Overflow appends evict oldest entries while preserving
     `invariants_hold()` (`len + total_evicted == total_appended`).
   - Empty action menus fail closed with `EmptyActionMenu`;
     `advance_turn_monotonic_pure` rejects `MAX_INTERACTIVE_TURN_NUMBER` and
     `u32::MAX` with `TurnCeilingReached`; `clamp_turn_number_pure` clamps
     `u32::MAX` cleanly.
2. `malformed_oversized_and_schema_mismatched_saved_profiles_fail_closed`:
   - `InteractiveSession::from_saved_profile` rejects empty, `null`, `[]`, and
     invalid UTF-8 payloads with `ShellError::SaveSerialization`.
   - Exact `MAX_SAVE_PAYLOAD_BYTES + 1` fails with
     `ShellError::SavePayloadTooLarge`; `schema_version = 99` fails with
     `ShellError::SaveSchemaMismatch`; un-resealed `campaign_clear_bitset`
     tampering fails with `ShellError::SaveChecksumMismatch`.
3. `invalid_action_inputs_and_post_completion_calls_leave_replay_log_untouched`:
   - `""`, `"   "`, `"enter_node:abc"`, and `"pick_draft:999"` fail closed
     with `InteractiveError::InvalidAction`; `"enter_node:999"` fails closed
     with `InteractiveError::Roguelike`.
   - All five terminal default scripts (`Tutorial`, `Story`, `Commander`,
     `PvPvE`, `Stage3d`) reject subsequent actions with
     `InteractiveError::SessionComplete` without mutating `replay_log`.
4. `step_by_step_digest_matches_script_runner_and_sessions_stay_isolated`:
   - Manual `InteractiveSession::apply_action` loops produce the exact final
     `state_digest` returned by `run_scripted_session_with_seed` across all
     five terminal modes.
   - Fresh sessions initialized with the same seed start clean, incomplete, and
     isolated from completed profiles.

## Roguelike Investigation and Resolutions (G141.88)

Both G141.72 observations were inspected in `ef-interactive-duel/src/lib.rs` and
`ef-interactive-duel/src/modes.rs` and confirmed to be intentional, fail-closed
API behavior rather than runtime bugs (zero runtime edits required):

1. `default_script_for_mode(PlayMode::Roguelike)` intentionally runs a
   3-step single-node preview (`enter_node:0`, `clear_node`, `pick_draft:0`)
   leaving `session_complete == false`. Because subsequent DAG node IDs depend
   on the seeded map topology, completing the full run requires walking legal
   transitions dynamically (`skip_draft` / `clear_node` / `enter_node:*`), which
   now has multi-seed regression coverage (`42`, `777`, `12_345`) reaching
   `phase_label() == "run_complete"` within `32` steps.
2. `enter_node:<id>` preserves the distinction between syntax/state errors and
   domain errors: unparseable syntax (`enter_node:`, `enter_node:abc`,
   `enter_node:-1`) and out-of-state calls while a draft offer is pending return
   `InteractiveError::InvalidAction`, whereas syntactically valid numeric IDs
   rejected by `map.advance_to(node_id)` (`enter_node:999`,
   `enter_node:4294967295`) return `InteractiveError::Roguelike(...)`. Rejected
   `pick_draft:*` inputs also restore `pending_offer` so a valid follow-up
   `pick_draft:0` still succeeds.

Added `crates/ef-interactive-duel/tests/g141_duel_roguelike_qa.rs` (3 tests,
`#![forbid(unsafe_code)]`).

## Offline Verification Results

- `cargo fmt -p ef-arena-ux -p ef-interactive-duel -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-arena-ux -p ef-interactive-duel --all-targets -- -D warnings`: PASS (0 warnings, 0.50s on final incremental run)
- `cargo test -j 2 --offline --locked -p ef-arena-ux -p ef-interactive-duel --lib --tests`: PASS (`69/69`: `ef-arena-ux` `28/28` [lib 0, `arena_ux` 9, `bevy_plugin_tests` 0, `card_anatomy_tests` 5, `g140_arena_ux_audit_tests` 4, `g140_arena_ux_qa_tests` 3, `g141_arena_ux_qa` 4, `mulligan_and_turn_stop_ux_tests` 3]; `ef-interactive-duel` `41/41` [lib 24, `g140_interactive_duel_audit_tests` 3, `g140_interactive_duel_qa_tests` 8, `g141_interactive_duel_qa` 4, `interactive_turn_and_action_menu_bounds_tests` 2])
- `python3 scripts/check_wall.py`: PASS (`3601 file(s) scanned, 0 violations`)
