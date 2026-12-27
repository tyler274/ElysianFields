# G140 Audit Report: `ef-match-controller`

## Scope

- Crate: `crates/ef-match-controller`
- Branch: `feat/g140-match-controller-audit` (off `236c423a`)
- Source files audited in full (4,401 lines):
  - `src/lib.rs` (24 lines) - `#![forbid(unsafe_code)]`
  - `src/replay.rs` (109 lines)
  - `src/parity.rs` (612 lines)
  - `src/priority_pass_and_turn_clock_bounds.rs` (797 lines)
  - `src/session.rs` (2,859 lines)
- Existing zero-escape `#[cfg(kani)]` harnesses in `src/priority_pass_and_turn_clock_bounds.rs`: preserved untouched (0 `kani::assume` / `sorry` / `axiom` / `admit`).

## Findings and Fixes

1. **Shift-overflow panic / wrap on tampered deserialized `PriorityClockRing` (`src/priority_pass_and_turn_clock_bounds.rs`)**
   - `eliminated_mask()` shifted `1u8 << idx` across `self.clocks.iter().enumerate()` without bounding `idx < MAX_MATCH_SEATS`. Guarded with `if idx >= MAX_MATCH_SEATS { break; }`.
   - `reset_priority_to_active()` shifted `1u8 << self.active_seat` without bounding `self.active_seat < self.seat_count && self.active_seat < MAX_MATCH_SEATS`. Added explicit bounds check before shifting so out-of-range deserialized `active_seat` falls back safely through `next_active_seat_in_ring` and returns `PriorityClockError::NoAliveSeats` if `seat_count > MAX_MATCH_SEATS`.

2. **Unbounded allocation/loop in `synthesize_mana_cost` (`src/session.rs`)**
   - A tampered `CardCatalogSnapshot` with `color_pips` count up to `u32::MAX` triggered an unbounded `for _ in 0..count` loop pushing `ManaSymbol::Colored` entries.
   - Bounded per-color pip synthesis to `MAX_SYNTHESIZED_PIPS_PER_COLOR = 64` (preserving normal MTG cards while preventing OOM/hang).

3. **Pure-ASCII source hygiene (`src/parity.rs`, `src/session.rs`)**
   - Replaced raw `U+2014` em-dashes in `src/parity.rs` (lines 516, 533, 550) and `src/session.rs` (lines 1195, 2561) with ASCII `-`.
   - Escaped the delimiter in `parse_type_tags` (`src/session.rs`) from literal em-dash to `'\u{2014}'` so source files stay pure ASCII while runtime parsing of Unicode em-dash `type_line` strings continues unchanged.

4. **Defensive seat lookup in `replay_transcript` (`src/replay.rs`)**
   - Replaced `transcript.config.seat_order[0]` with `.first().copied().ok_or_else(...)` returning `MatchError::InvalidConfig`.

## Non-Blocking Observations

- `handle_shortcut_stack_cluster` (`src/session.rs`) validates `ensure_seat_exists(player)` and `cluster_index == 0`, then resolves using the current priority holder (`engine.state.game.priority.holder().unwrap_or(player)`). Existing integration test `shortcut_stack_cluster_resolves_consecutive_triggers_and_updates_overlay` calls this command from `PlayerId(1)` regardless of coin-flip priority holder, so behavior was preserved for contract compatibility. For networked multiplayer authority, consider requiring `player == holder` in a dedicated protocol-authority change alongside test updates.
- `tests/integration.rs` contains pre-existing `U+2014` em-dashes in test fixture `type_line` strings; left untouched to keep diff scope minimal (also serves as runtime coverage for `'\u{2014}'` splitting in `parse_type_tags`).

## Regression Tests

- Added `crates/ef-match-controller/tests/g140_match_controller_audit_tests.rs` (`#![forbid(unsafe_code)]`, pure ASCII) covering:
  - Deserialized `PriorityClockRing` with `clocks.len() > MAX_MATCH_SEATS` and `active_seat >= MAX_MATCH_SEATS` (plus invalid `seat_count > MAX_MATCH_SEATS`).
  - Tampered `CardCatalogSnapshot` with `color_pips = u32::MAX` bounded at <= 65 mana symbols without OOM/hang, pure-ASCII summary/tooltips, and Unicode em-dash `type_line` tag parsing.
  - `replay_transcript` rejecting empty `seat_order` without panic.
  - `evaluate_arena_parity_matrix` passing all 6 axes with ASCII catalog type lines.

## Verification

- `cargo fmt -p ef-match-controller -- --check`: PASS
- `cargo clippy -j 2 -p ef-match-controller --lib --tests --offline --locked -- -D warnings`: PASS (0.65s)
- `cargo test -j 2 -p ef-match-controller --lib --tests --offline --locked`: PASS (24/24: 0 lib, 4 audit, 3 qa, 15 integration, 2 priority bounds)
- `python3 scripts/check_wall.py`: PASS (3409 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`merge_candidates=0`, `Direct External Deps=0`)
- Clean-room scan (`src/*.rs` + owned files): PASS (`CLEAN_ROOM_DIFF_OK files=6 src_checked=5 escapes=0`)
