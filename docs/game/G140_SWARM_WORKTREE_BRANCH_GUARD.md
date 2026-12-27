# G140 Swarm Worktree Branch Guard

## Root Cause

In `crates/ef-swarm-worktree/src/manifest.rs`, `validate_wave_spec` checked only empty/whitespace
branches, spaces, and `".."`, allowing branch names starting with `'-'` (git option injection)
or ending with `'/'` (invalid git ref name).

## Fix

- `crates/ef-swarm-worktree/src/manifest.rs`: trim `lane.branch` into `trimmed_branch` and
  reject empty strings, leading `'-'`, trailing `'/'`, spaces, and `".."` with
  `WorktreeError::Validation`.
- `crates/ef-swarm-worktree/tests/g140_swarm_worktree_qa_tests.rs`: added regression cases for
  `"-evil"`, `"--upload-pack=sh"`, `" -evil"`, `"feat/trailing/"`, and `"feat/trailing/ "`.
- `docs/game/G140_SWARM_WORKTREE_QA.md`: updated finding note as resolved.

## Verification

Gates run offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-swarm-worktree -- --check`
- `cargo clippy -j 2 -p ef-swarm-worktree --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-swarm-worktree --lib --offline --locked`
- `cargo test -j 2 -p ef-swarm-worktree --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room diff scan (pure ASCII, zero forbidden paths/tokens, zero duplicate hash helpers, zero AI attribution)
