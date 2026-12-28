# G140.313 Audit Report: `ef-lapidary-bevy-ui`

Pure-ASCII audit and hardening report for `crates/ef-lapidary-bevy-ui/src/` covering GemCad design/UI state transitions, faceting/index/IOR bounds, non-finite float guards, intaglio/reverse-intaglio preview safety, Ante/extraction retention invariants, `B0004` hierarchy hygiene, and pure-ASCII diagnostics.

## Scope

- Modified:
  - `crates/ef-lapidary-bevy-ui/src/lib.rs`
  - `crates/ef-lapidary-bevy-ui/src/ante.rs`
  - `crates/ef-lapidary-bevy-ui/src/bench.rs`
  - `crates/ef-lapidary-bevy-ui/src/hud.rs`
  - `crates/ef-lapidary-bevy-ui/src/kinetic.rs`
- Added: `crates/ef-lapidary-bevy-ui/tests/g140_lapidary_bevy_ui_audit_tests.rs` (`#![forbid(unsafe_code)]`, pure ASCII, zero forbidden tokens)
- Zero `Cargo.toml`, `Cargo.lock`, or `assets/rules/` edits.

## Findings and Fixes

1. **`u8::MAX` seat overflow panics in `ante.rs`**:
   - Upgraded `format!("Seat {}", seat + 1)` in `add_card_stake` and `add_mineral_stake` to `u16::from(seat) + 1` (since `SeatId = u8`).
2. **Pure-ASCII bounded diagnostics and cue labels**:
   - Added shared `pub(crate) const MAX_LAPIDARY_DIAG_BYTES: usize = 256` and `pub(crate) fn sanitize_ascii_bounded(&str) -> String` in `lib.rs`.
   - Routed `ante.rs` error banners, `bench.rs` mint error banners, `hud.rs` outcome error messages, and `kinetic.rs` SFX cue labels through `sanitize_ascii_bounded`.
3. **Stale error banner & non-finite gem mesh guard in `bench.rs`**:
   - Cleared `last_error` and `last_error_banner` on `LapidaryBenchState::refresh_live_readout` success.
   - Guarded `f64 -> f32` vertex position and normal conversions in `build_bevy_gem_mesh` so non-finite values cannot enter Bevy `Mesh` attributes (fallback `[0.0, 0.0, 0.0]` / `[0.0, 1.0, 0.0]`).
4. **Kinetic `dt` spike clamp & bounded cue queue in `kinetic.rs`**:
   - Added `MAX_KINETIC_DT_SECS` (`0.25` s) and clamped huge finite `dt_secs` inside `LapidaryKineticState::tick`.
   - Added `MAX_PENDING_LAPIDARY_CUES` (`64`) and drained oldest entries on overflow in `LapidaryKineticState::push_cue`.
5. **Verified clean invariants**:
   - All 7 source files under `crates/ef-lapidary-bevy-ui/src/` are pure ASCII with `#![forbid(unsafe_code)]`.
   - `facet_and_ior_bounds.rs` enforces pure-integer Kani-proved bounds on facets (`1..=MAX_BINARY_TIERS`), milli-IOR (`1_000..=3_000`), and gem grade (`0..=10_000` bps).
   - `hud.rs` is resource/message-driven (spawns zero UI hierarchy nodes, zero `B0004` risk).

## Regression Coverage

`crates/ef-lapidary-bevy-ui/tests/g140_lapidary_bevy_ui_audit_tests.rs`:
1. `ante_modal_handles_u8_max_seat_and_scrubs_soulbound_banner_to_ascii`
2. `bench_refresh_clears_stale_error_and_gem_mesh_emits_finite_geometry`
3. `kinetic_state_clamps_huge_dt_scrubs_labels_and_caps_pending_cues`

## Verification Gates

Run offline and locked via `nix develop` with `CARGO_BUILD_JOBS=2 -j 2`:
- `cargo fmt -p ef-lapidary-bevy-ui -- --check`
- `cargo clippy -j 2 -p ef-lapidary-bevy-ui --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-lapidary-bevy-ui --test g140_lapidary_bevy_ui_audit_tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room pure-ASCII, forbidden-path, and gated-token diff scan
