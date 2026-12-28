# G144.82 Audit: Loom Concurrency, Mana Autotapper, Match Controller, and Match Stats

Scope:
- `crates/ef-loom-concurrency`
- `crates/ef-mana-autotapper-ux`
- `crates/ef-match-controller`
- `crates/ef-match-stats-profile-ux`

## Production Findings and Fixes

1. **`crates/ef-mana-autotapper-ux/src/commander_autotap_solver.rs`** (`evaluate_candidate`, `can_reserve_hold_up`, `hold_up_dfs`, `hold_up_try_color`):
   - **Defect**: Multiple `hold_up_reservations` shared `hold_used` and `hold_floating`, but each reservation received the un-decremented `request.available_life.saturating_sub(total_life_cost)`. Two Phyrexian or pain-land hold-up reservations could double-spend the same remaining life total.
   - **Fix**: Threaded `hold_life_remaining` through `can_reserve_hold_up` and returned `Option<u32>` from `hold_up_dfs` / `hold_up_try_color` so each preserved hold-up consumes life monotonically from the shared remaining budget.

2. **`crates/ef-match-stats-profile-ux/src/lib.rs`** (`ReplayRef::validate`):
   - **Defect**: Rejected literal `..`, single-encoded `%2e%2e`, backslashes, control chars, and whitespace, but did not reject double-encoded dot traversal (`%252e`), percent-encoded backslashes (`%5c`/`%255c`), encoded NUL bytes (`%00`/`%2500`), or Unicode format/bidi characters (`U+00AD`, `U+061C`, `U+180E`, `U+200B..=U+200F`, `U+202A..=U+202E`, `U+2060..=U+2069`, `U+FEFF`).
   - **Fix**: Extended character and substring checks in `ReplayRef::validate` to fail closed on all listed encodings and format/bidi characters.

## Audit-Clean Crates

- **`crates/ef-loom-concurrency`**: Zero `unsafe`, zero formal escapes, bounded `GpuFrameRing` capacity, cancel-safe `StagingPermit` reclamation, FIFO `SeatCommandQueue`, gold-conserving `CurrencyWarsEscrowAuction`, and pre-reveal redaction in `HeelTurnViewPublisher`.
- **`crates/ef-match-controller`**: Zero `unsafe`, strict `MatchPhase` guards across commands, viewer-isolated hand and command-zone projections, deterministic transcript replay verification, and bounded `PriorityClockRing` rotation and time conservation.

## Regression QA Suites Added

- `crates/ef-loom-concurrency/tests/g144_loom_concurrency_audit_qa.rs` (2 tests)
- `crates/ef-mana-autotapper-ux/tests/g144_mana_autotapper_audit_qa.rs` (2 tests)
- `crates/ef-match-controller/tests/g144_match_controller_audit_qa.rs` (2 tests)
- `crates/ef-match-stats-profile-ux/tests/g144_match_stats_audit_qa.rs` (2 tests)
