# G144 Story Duel, Studio CLI Bridge, Swarm Worktree, and Bevy Probe Audit

Deep audit, targeted hardening fixes, and regression QA coverage across four crates:

- `crates/ef-story-duel`
- `crates/ef-studio-cli-bridge`
- `crates/ef-swarm-worktree`
- `crates/elysian-bevy-probe`

## Scope and Security Findings

### Fixed Production Gaps

1. **`crates/elysian-bevy-probe/src/lib.rs` (`is_valid_probe_route`)**
   - Rejects invisible/bidi format characters (`U+00AD`, `U+061C`, `U+180E`, `U+200B..=U+200F`, `U+202A..=U+202E`, `U+2060..=U+2069`, `U+FEFF`).
   - Rejects single `%2e`, `%00`, and double-encoding `%25` alongside existing `%2f`, `%5c`, and `..` segment checks.
2. **`crates/ef-swarm-worktree/src/git.rs` (`validate_git_ref`)**
   - Rejects invisible/bidi format characters alongside option injection, whitespace, control bytes, and `..`.
3. **`crates/ef-swarm-worktree/src/manifest.rs` (`validate_wave_spec`)**
   - Rejects invisible/bidi format characters and control characters across `wave_id`, `lane.branch`, and `lane.owned_paths`.

### Verified Clean Areas

- `crates/ef-story-duel`:
  - Chapter-indexed spoiler gates and Book 5A alias gating across all catalog encounters.
  - Strict monotonic script-step progression and tamper-evident checkpoint seals.
- `crates/ef-studio-cli-bridge`:
  - Overflow-safe IPC header/payload bounds (`MAX_IPC_FRAME_BYTES = 1 MiB`), exact length matching, and request timeout clamping (`50..=120_000` ms).
- `crates/ef-swarm-worktree`:
  - Relative repo path validation blocking absolute paths, Windows drive prefixes, `..` traversal, backslashes, and NUL bytes.
- `crates/elysian-bevy-probe`:
  - Frame delta clamping (`1..=100_000` us), tick-cap bounds, and overflow-safe cumulative runtime accumulation.

## Added QA Suites

All added suites use `#![forbid(unsafe_code)]` and pure ASCII:

- `crates/ef-story-duel/tests/g144_story_duel_audit_qa.rs` (2 tests)
- `crates/ef-studio-cli-bridge/tests/g144_studio_cli_audit_qa.rs` (2 tests)
- `crates/ef-swarm-worktree/tests/g144_swarm_worktree_audit_qa.rs` (2 tests)
- `crates/elysian-bevy-probe/tests/g144_bevy_probe_audit_qa.rs` (2 tests)

## Offline Verification Results

- `cargo fmt -p ef-story-duel -p ef-studio-cli-bridge -p ef-swarm-worktree -p elysian-bevy-probe -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-story-duel -p ef-studio-cli-bridge -p ef-swarm-worktree -p elysian-bevy-probe --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-story-duel -p ef-studio-cli-bridge -p ef-swarm-worktree -p elysian-bevy-probe --lib --tests`: PASS (`109/109`)
  - `ef-story-duel`: `22/22` (`lib` 0, `encounter_script_and_checkpoint_bounds_tests` 2, `g140_story_duel_audit_tests` 3, `g140_story_duel_qa_tests` 3, `g141_story_duel_qa` 4, `g143_story_duel_qa` 2, `g144_story_duel_audit_qa` 2, `story_and_commander_pod` 6)
  - `ef-studio-cli-bridge`: `32/32` (`lib` 0, `g140_studio_cli_bridge_audit_tests` 3, `g140_studio_cli_bridge_qa_tests` 3, `g143_studio_cli_bridge_qa` 2, `g144_studio_cli_audit_qa` 2, `ipc_frame_and_timeout_bounds_tests` 2, `studio_cli_bridge_tests` 20)
  - `ef-swarm-worktree`: `44/44` (`lib` 0, `main` 0, `g140_swarm_worktree_audit_tests` 8, `g140_swarm_worktree_qa_tests` 3, `g144_swarm_worktree_audit_qa` 2, `orchestrator_tests` 25, `qa_parallel_worktree_swarm` 4, `worktree_lease_and_path_bounds_tests` 2)
  - `elysian-bevy-probe`: `11/11` (`lib` 2, `bevy_probe_tick_and_delta_bounds_tests` 2, `g140_elysian_bevy_probe_audit_tests` 2, `g140_elysian_bevy_probe_qa_tests` 3, `g144_bevy_probe_audit_qa` 2)
- `python3 scripts/check_wall.py`: PASS (`4100 file(s) scanned, 0 violations` prior to adding this doc; re-verified after adding this doc before commit).
