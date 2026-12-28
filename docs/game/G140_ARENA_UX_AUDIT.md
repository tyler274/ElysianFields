# G140 `ef-arena-ux` Audit

Deep code, logic, bounds, and clean-room audit of `crates/ef-arena-ux/src/` (default features).

## Findings and Fixes

1. **`crates/ef-arena-ux/src/auto_tap.rs`**
   - Short-circuited the colored, colorless, and generic pip loops in `auto_tap_for_cost` as soon as no matching unlocked source remains, adding the remaining shortfall with `saturating_sub` / `saturating_add` in O(1). Eliminates O(`u32::MAX`) hangs on extreme `ManaCost` values.
2. **`crates/ef-arena-ux/src/card_anatomy.rs`**
   - Capped `base_font_px` to `MAX_ORACLE_FONT_PX = 1_024` inside `fit_oracle_text` so deserialized extreme font sizes cannot hang the font-scaling loop.
   - Fixed a potential UTF-8 char-boundary panic when truncating the final overflowing line with `"..."` by stepping back to the nearest valid char boundary.
   - Switched atom width calculation in `build_wrap_atoms` and `wrap_tokens` from byte length (`.len()`) to character count (`.chars().count()` / `end - offset`).
3. **`crates/ef-arena-ux/src/tooltips.rs`**
   - Replaced the literal `U+2014` em-dash in the `GuidanceLevel::HandHeld` illegal-action headline with ASCII `-` so all 8 `src/*.rs` files are strictly pure ASCII.
4. **`crates/ef-arena-ux/src/mulligan_and_turn_stop_ux.rs`**
   - Made `Bo3DecklistPool::swap_cards` fail closed with `MulliganSideboardError::InvalidBo3Swap` if any pool or swap slice exceeds `u16::MAX` instead of silently saturating counts to `u16::MAX`.
5. **`crates/ef-arena-ux/src/preview.rs`**
   - Updated `assign_attacker_damage` to identify the last surviving blocker (`blocker_dead.iter().rposition(|&dead| !dead)`) and use `saturating_sub` so remaining non-trample damage (and `Lifelink` gain) is assigned cleanly when a later blocker is already marked for lethal damage.

## Verification Summary

- Confirmed `#![forbid(unsafe_code)]`, zero `.unwrap()` / `.expect()` / `panic!` / `unsafe` in `src/*.rs`, zero new duplicate hash/PRNG helpers, and strictly pure ASCII across all `src/*.rs` files.
- Left all zero-escape `#[cfg(kani)]` harnesses in `card_anatomy.rs` (3) and `mulligan_and_turn_stop_ux.rs` (2) untouched.
- Optional `--features bevy-plugin` (`src/bevy_plugin.rs`) left untouched to keep verification focused on default features.
- Added focused regression coverage in `crates/ef-arena-ux/tests/g140_arena_ux_audit_tests.rs`.
