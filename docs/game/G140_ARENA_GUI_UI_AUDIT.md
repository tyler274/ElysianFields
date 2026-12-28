# G140.309 Audit Report: `ef-arena-bevy-gui::ui`

Pure-ASCII audit and hardening report for `crates/ef-arena-bevy-gui/src/ui.rs` covering UI spawn/sync paths, `B0004` hierarchy hygiene, `Overflow::clip()` / responsive bounds, UTF-8 slicing safety, non-finite float guards, `u8`/`u16` seat arithmetic, and pure-ASCII labels/diagnostics.

## Scope

- Modified: `crates/ef-arena-bevy-gui/src/ui.rs`
- Added: `crates/ef-arena-bevy-gui/tests/g140_arena_gui_ui_audit_tests.rs` (`#![forbid(unsafe_code)]`, pure ASCII, zero forbidden tokens)
- Zero `Cargo.toml`, `Cargo.lock`, or `assets/rules/` edits.

## Findings and Fixes

1. **`u8::MAX` seat overflow panics**:
   - Upgraded `opp.seat + 1`, `table.priority_seat + 1`, and `summary.winner_seat + 1` formatting expressions to `u16::from(...) + 1` so extreme seat indices never overflow `u8`.
2. **Non-finite color math guards**:
   - Added `clamp_channel_finite(f32) -> f32` and guarded `factor` / `delta` with `.is_finite()` inside `scale_srgb` and `shift_srgb` so `NaN` or infinite inputs cannot emit `Color::srgb(NaN, ...)`.
3. **Bounded mana badge parsing**:
   - Added `MAX_ASCII_MANA_BADGES` (`16`) and capped the loop in `parse_ascii_mana_badges` so oversized mana-cost strings cannot generate unbounded UI badge lists.
4. **Static & runtime hygiene confirmed**:
   - Zero non-ASCII bytes in `ui.rs` (7,010 lines).
   - Zero `.unwrap()`, `.expect()`, or `panic!` calls in `ui.rs`.
   - `parse_mana_pips_from_cost` and `parse_ascii_mana_badges` slice strictly at single-byte ASCII `{` and `}` boundaries (UTF-8 safe).
   - Subtraction expressions `lp.hand.len() - 10` and `db.import_warnings.len() - 4` are guarded by `> 10` and `> 4` checks.
   - `TopToolbarMarker` enforces `Overflow::clip()`, and all spawned parent entities with `Children` carry `Node` (zero `B0004` warnings).

## Regression Coverage

`crates/ef-arena-bevy-gui/tests/g140_arena_gui_ui_audit_tests.rs`:
1. `parse_ascii_mana_badges_bounds_count_and_survives_multibyte_utf8`
2. `hand_card_frame_palette_stays_finite_and_bounded`
3. `ui_survives_u8_max_seats_clips_toolbar_and_has_zero_b0004_gaps`

## Verification Gates

Run offline and locked via `nix develop` with `CARGO_BUILD_JOBS=2 -j 2`:
- `cargo fmt -p ef-arena-bevy-gui -- --check`
- `cargo clippy -j 2 -p ef-arena-bevy-gui --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-arena-bevy-gui --test g140_arena_gui_ui_audit_tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room pure-ASCII, forbidden-path, and gated-token diff scan
