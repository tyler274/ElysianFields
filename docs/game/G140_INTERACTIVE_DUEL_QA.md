# G140.118 Interactive Duel QA (`ef-interactive-duel`)

Status: PASS
Crate: `crates/ef-interactive-duel`
Test File: `crates/ef-interactive-duel/tests/g140_interactive_duel_qa_tests.rs`

## Scope Verified

- **All 6 `PlayMode` variants**: `Tutorial`, `Story`, `Commander`, `Roguelike`, `PvPvE`, and `Stage3d` expose unique ASCII slugs and labels, exact `snake_case` serde round-trips, and valid `LaunchModeId` mappings (`Tutorial` and `Story` share `LaunchModeId::StoryCampaign`). Note: `PlayMode::PvPvE` serializes via `#[serde(rename_all = "snake_case")]` as `"pv_pv_e"` while `PlayMode::PvPvE.slug()` returns `"pvpve"`.
- **Legal-action menus and bounds**: Every mode starts incomplete with `1..=MAX_LEGAL_ACTION_MENU_ITEMS` unique legal action IDs, non-empty labels, descriptions, `cr_rule_ref`, and adaptive `UiTooltipCard` headlines. `validate_action_menu_selection` succeeds for every valid index and rejects `actions.len()` with `InteractiveBoundsError::ActionIndexOutOfBounds`.
- **Contiguous replay logs and completion contracts**: Stepping through `default_script_for_mode(mode)` produces contiguous `step_index` values, non-zero per-step `state_digest` matching `session.state_digest()`, turn counts within `MAX_INTERACTIVE_TURN_NUMBER`, and empty `legal_actions()` iff `is_complete()`. Note: `default_script_for_mode(PlayMode::Roguelike)` executes 3 actions (`enter_node:0`, `clear_node`, `pick_draft:0`) and remains mid-run, which the test handles explicitly without assuming completion.
- **Replay determinism and showcase**: Re-running `run_scripted_session_with_seed` produces identical `state_digest`, `replay_log`, `emitted_cues`, and `save_checksum_fnv1a64` for identical `(mode, seed, script)` while diverging across distinct seeds. `run_interactive_duel_showcase()` passes across all 6 modes.
- **Guidance toggle**: Toggling tutorial guidance off and back on switches `GuidanceLevel` (`Experienced` vs `HandHeld`/`ContextualHints`), preserves `replay_log()` length, and deterministically changes `state_digest()`.
- **Save profile round-trip and tamper rejection**: `save_snapshot_bytes()` encodes a checksum-verified `SaveProfileV1` with `player_id == DEFAULT_PLAYER_ID` and `schema_version == SAVE_PROFILE_SCHEMA_V1`; `InteractiveSession::from_saved_profile` restores cleared volume counts and completed tutorial lesson IDs while rejecting corrupted checksums (`ShellError::SaveChecksumMismatch`) and malformed JSON.
- **Serialization and bounded replay log**: `InteractiveSessionReport`, `InteractiveDuelShowcaseReport`, `ScriptedAction`, and `BoundedReplayLog` round-trip cleanly via `serde_json`. Replaying `PvPvE` entries into both `DEFAULT_REPLAY_LOG_CAP` and cap-`2` logs satisfies `invariants_hold()` and oldest-first eviction.
- **One-shot Stage3D actions and ASCII errors**: `probe_spoiler_block` and `instant_skip` are removed from `legal_actions()` after execution; re-invoking `instant_skip` via `apply_action` remains idempotent (`stage3d.skip.0ms`), whereas an unknown action fails closed with an ASCII `InteractiveError::InvalidAction`.

## Verification Gates

Run offline via `nix develop /home/luluco/code/hsr_by_brando -c` with `CARGO_BUILD_JOBS=2`:

- `cargo fmt -p ef-interactive-duel -- --check`
- `cargo clippy -j 2 -p ef-interactive-duel --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-interactive-duel --offline --locked`
- `cargo test -j 2 -p ef-interactive-duel --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Pure-ASCII and clean-room scan on the two owned files.
