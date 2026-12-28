# G140 Audit Report: `ef-replay-match-theater`

## Scope
- Crate: `crates/ef-replay-match-theater`
- Base commit: `8f6889f2`
- Files modified:
  - `crates/ef-replay-match-theater/src/schema.rs`
  - `crates/ef-replay-match-theater/src/anti_tamper_and_privacy_guard.rs`
  - `crates/ef-replay-match-theater/src/commander_gauntlet_replay.rs`
  - `crates/ef-replay-match-theater/src/player.rs`
  - `crates/ef-replay-match-theater/src/analytics.rs`
  - `crates/ef-replay-match-theater/src/perspective.rs`
  - `crates/ef-replay-match-theater/tests/g140_replay_match_theater_audit_tests.rs`
  - `docs/game/G140_REPLAY_MATCH_THEATER_AUDIT.md`
- Unchanged: `Cargo.toml`, `Cargo.lock`, rules corpus, `src/lib.rs`, `src/bevy_plugin.rs`, `src/commander_bookmarks_and_fow.rs`, `src/highlights.rs`, `src/replay_scrub_and_fow_perspective.rs`, `src/showcase.rs`.

## Findings & Fixes

### 1. Unbounded `.efreplay` JSONL input and command count (`src/schema.rs`)
- **Severity**: High (DoS / memory exhaustion)
- `parse_efreplay_jsonl` accepted arbitrarily large JSONL strings and command counts without ceiling checks.
- **Fix**: Added `MAX_REPLAY_JSONL_BYTES = 16 * 1024 * 1024` and `MAX_REPLAY_COMMANDS = 50_000`, failing closed with `ReplayTheaterError::Structure`. Switched `line_no` computation to `idx.saturating_add(1)`.

### 2. Panic on tampered deserialized `PlaybackCursor` (`src/anti_tamper_and_privacy_guard.rs`)
- **Severity**: Medium (panic on untrusted deserialized input)
- `PlaybackCursor` derives `Deserialize` with private fields, and `current_tick()` / `current_seq()` indexed `self.ticks[self.current_idx]` / `self.seqs[self.current_idx]` directly.
- **Fix**: Replaced direct indexing with `.get(self.current_idx).copied().unwrap_or(0)`.

### 3. Empty `Some(vec![])` structural redaction gap and truncating casts (`src/commander_gauntlet_replay.rs`)
- **Severity**: Medium (audit strictness / cast hygiene)
- `check_frame_redaction` only flagged unauthorized `library_cards` or `hand_cards` when the vector was non-empty, missing unauthorized `Some(vec![])` fields.
- **Fix**: Flagged any unauthorized `Some` on `library_cards` / `hand_cards` (using `cards.first().map_or(0, |c| c.object_id.0)`), and replaced `actor.0 as u8` and `item.controller.0 as u8` with `u8::try_from(...).unwrap_or(u8::MAX)`.

### 4. Saturating counter arithmetic and pure-ASCII doc comments (`src/player.rs`, `src/analytics.rs`, `src/perspective.rs`)
- **Severity**: Low (hygiene)
- Switched frame index and analytics counter increments to `saturating_add`.
- Replaced 3 literal `U+2014` em-dashes in `src/perspective.rs` doc comments with ASCII `-`, bringing all 12 `src/*.rs` files to 100% pure ASCII.

## Invariants & Non-Findings
- Crate-root `#![forbid(unsafe_code)]` already present in `src/lib.rs`.
- All 8 unconditional zero-escape `#[cfg(kani)]` harnesses across `anti_tamper_and_privacy_guard.rs` (2), `commander_bookmarks_and_fow.rs` (2), `commander_gauntlet_replay.rs` (2), and `replay_scrub_and_fow_perspective.rs` (2) remain intact.
- Zero machine-local absolute paths, zero `DAB-` tokens in `crates/`, zero literal gated v4.x tokens.

## Verification
Run offline inside `nix develop`:
- `cargo fmt -p ef-replay-match-theater -- --check`
- `CARGO_BUILD_JOBS=2 cargo clippy -j 2 -p ef-replay-match-theater --lib --tests --offline --locked -- -D warnings`
- `CARGO_BUILD_JOBS=2 cargo test -j 2 -p ef-replay-match-theater --lib --tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room ASCII and hygiene scan on all crate source, test, and audit doc files.
