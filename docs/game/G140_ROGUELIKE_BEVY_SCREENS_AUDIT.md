# G140 Deep Audit: `ef-roguelike-bevy-screens`

## Scope
Deep code, logic, security, arithmetic, determinism, and clean-room audit of all 7 source files under `crates/ef-roguelike-bevy-screens/src/`.

## Findings and Fixes

1. **`src/star_map_view.rs`** (Medium - `i32` saturation precision bug):
   - `build_team_bar` computed `(p.hp.max(0).saturating_mul(100)) / p.max_hp` in `i32`, which saturated to `i32::MAX` for large HP pools (e.g. `100_000_000 / 100_000_000` rendered as `21%` instead of `100%`). Widened intermediate multiplication and division to `i64`.

2. **`src/lib.rs`** (Medium - unbounded toast queue):
   - `RoguelikeScreensState::push_toast` appended to `self.toasts` without bound. Added `pub const MAX_TOAST_MESSAGES: usize = 256` with FIFO eviction preserving monotonic `id` values.

3. **`src/blessing_draft.rs`** (Low - arithmetic hygiene):
   - Replaced `+ 1` / `+= 1` increments on Path counts with `saturating_add(1)`.

## Proof & Clean-Room Verification
- Crate root enforces `#![forbid(unsafe_code)]`; all 7 `src/*.rs` files are strictly pure ASCII.
- Both unconditional zero-escape proof harnesses in `src/screen_transition_and_depth_bounds.rs` remain intact.
- Secret agenda redaction in `src/raccoon_hud.rs` delegates strictly to `session.player_view(viewer_seat)`.
- Added regression tests in `crates/ef-roguelike-bevy-screens/tests/g140_roguelike_bevy_screens_audit_tests.rs`.
