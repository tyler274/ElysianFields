# G140 Inscryption Genre Bridge Audit

Audit and hardening of `crates/ef-inscryption-genre-bridge/src/` with focused
regression tests in
`crates/ef-inscryption-genre-bridge/tests/g140_inscryption_genre_bridge_audit_tests.rs`.

## Findings & Fixes

1. **Atomic `restore_snapshot` & stale error clearing (`src/router.rs`)**:
   - Constructed `next_session` via `InteractiveSession::new(...)` before
     mutating `active_node`, `context`, or `history`, preventing partial state
     mutation if session initialization fails.
   - Cleared stale `last_error` on successful restore.
2. **Rollback & ASCII diagnostic scrubbing on transition failure (`src/router.rs`)**:
   - Rolled back `shell` and `active_session` and updated `last_error` if
     `ShellCommand::skip_instant()` returns `Err`.
   - Added `scrub_ascii_diag` for `GenreRouter::last_error`.
3. **Saturating edge count subtraction (`src/report.rs`)**:
   - Switched `matrix.len() - legal_transition_edges` to `saturating_sub`.
4. **Verified clean**:
   - All 5 `src/*.rs` files are 100% pure ASCII with `#![forbid(unsafe_code)]`,
     zero `.unwrap()`/`.expect()`/`panic!`, zero floating-point math, zero
     literal gated tokens, and intact zero-escape formal proofs in
     `cross_genre_handoff_invariants.rs`.
   - Dormant `ClinicMinigame` slot remains strictly unmounted and blocked across
     all incoming/outgoing edges and snapshot restores.
