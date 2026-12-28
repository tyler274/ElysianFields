# G140 Audit Report: `ef-turn-phase-cinema-ux`

## Scope

- Crate: `crates/ef-turn-phase-cinema-ux`
- Branch: `feat/g140-turn-phase-cinema-ux-audit`
- Source files inspected in full:
  - `crates/ef-turn-phase-cinema-ux/src/banner.rs`
  - `crates/ef-turn-phase-cinema-ux/src/bevy_plugin.rs`
  - `crates/ef-turn-phase-cinema-ux/src/digest.rs`
  - `crates/ef-turn-phase-cinema-ux/src/emote.rs`
  - `crates/ef-turn-phase-cinema-ux/src/error.rs`
  - `crates/ef-turn-phase-cinema-ux/src/flight.rs`
  - `crates/ef-turn-phase-cinema-ux/src/lib.rs`
  - `crates/ef-turn-phase-cinema-ux/src/phase_rail.rs`
  - `crates/ef-turn-phase-cinema-ux/src/phase_stops_and_fast_forward.rs`
  - `crates/ef-turn-phase-cinema-ux/src/phase_transition_and_stop_clock_bounds.rs`
  - `crates/ef-turn-phase-cinema-ux/src/showcase.rs`
  - `crates/ef-turn-phase-cinema-ux/src/state.rs`
- Added regression test:
  - `crates/ef-turn-phase-cinema-ux/tests/g140_turn_phase_cinema_ux_audit_tests.rs`

## Baseline Posture

- Crate root enforces `#![forbid(unsafe_code)]`.
- All 12 `src/*.rs` files are pure ASCII, zero production `.unwrap()`/`.expect()`/`panic!`, and reuse `ef_core::digest::fnv1a_64`.
- All four zero-escape `#[cfg(kani)]` harnesses in `phase_stops_and_fast_forward.rs` and `phase_transition_and_stop_clock_bounds.rs` remain intact.

## Findings and Remediations

1. **HIGH - `reduced_motion` did not clear active trigger popouts (`src/flight.rs`)**
   - `FlightAndPopoutTrack::set_reduced_motion(true)` cleared active `flights` immediately but left active `popouts` animating.
   - **Fix**: Clear `self.popouts` as well and accumulate both counts into `completed_flights_count` and `completed_popouts_count` using saturating `u64::try_from`. Added regression test `reduced_motion_clears_both_flights_and_popouts_immediately`.

2. **HIGH - Out-of-bounds panic and `u8` overflow on tampered `TurnFsmState` (`src/phase_transition_and_stop_clock_bounds.rs`)**
   - In `advance_turn_step_pure`, a deserialized `TurnFsmState` with `extra_turn_len > MAX_EXTRA_TURN_QUEUE` panicked indexing `extra_turn_stack`, and `active_seat == u8::MAX` overflowed `state.active_seat + 1`.
   - **Fix**: Clamp `state.extra_turn_len` to `MAX_EXTRA_TURN_QUEUE` before popping, and widen `(state.active_seat as u16 + 1) % state.seat_count as u16` before converting to `u8`. Added regression test `advance_turn_step_handles_tampered_extra_turn_len_and_active_seat`.

3. **MEDIUM - Underflow in `CardFlightTween::sample_at_bps` (`src/flight.rs`)**
   - `base_y - loft` could underflow `i32` when `y_bps` is near `i32::MIN` and `arc_height_bps > 0`.
   - **Fix**: Switched to `base_y.saturating_sub(loft)`. Added regression test `card_flight_sample_saturates_at_i32_min_y_without_underflow`.

4. **LOW - Direct `usize as u64` casts in `FlightAndPopoutTrack::tick` (`src/flight.rs`)**
   - Switched `completed_flights.len() as u64` and `completed_popouts.len() as u64` to `u64::try_from(...).unwrap_or(u64::MAX)`.

## Verification

Offline gates executed inside `nix develop`:
- `cargo fmt -p ef-turn-phase-cinema-ux -- --check`
- `cargo clippy -j 2 -p ef-turn-phase-cinema-ux --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-turn-phase-cinema-ux --lib --tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room and pure-ASCII scan across all scoped source, test, and doc files.
