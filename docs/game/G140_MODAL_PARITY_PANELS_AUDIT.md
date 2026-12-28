# G140.301 Audit Report: `modal_parity_panels`

Pure-ASCII audit and hardening report for `crates/ef-arena-bevy-gui/src/modal_parity_panels.rs` covering modal mutual exclusion, keyboard/button routing, truncation/overflow/bounds safety, stale state resets, `B0004` UI hierarchy hygiene, and pure-ASCII diagnostics.

## Scope

- Modified: `crates/ef-arena-bevy-gui/src/modal_parity_panels.rs`
- Added: `crates/ef-arena-bevy-gui/tests/g140_modal_parity_panels_audit_tests.rs` (`#![forbid(unsafe_code)]`, pure ASCII, zero forbidden tokens)
- Zero `Cargo.toml`, `Cargo.lock`, or `assets/rules/` edits.

## Findings and Fixes

1. **Duplicate action firing on simultaneous `Pressed` + `Interaction::Pressed`**:
   - Previously `modal_parity_toggle_button_system` and `modal_parity_inner_button_system` emitted an action once for `Added<Pressed>` and a second time for `Changed<Interaction::Pressed>` in the same frame, causing `ToggleModal` to flicker open-then-closed and inner actions (e.g., `DraftAdvancePick`, `ReplayCycleSpeed`) to double-fire.
   - Fix: deduplicate emitted actions per `Entity` within each system run.
2. **Truthful spoiler-firewall and hidden-info badge states**:
   - `spawn_modes_section` previously rendered `"Spoiler Firewall: Off"` in `COLOR_EMERALD` (green). Fix: use `COLOR_AMBER` when disabled.
   - `spawn_replay_section` previously always rendered `"Hidden Info Redacted"` in `COLOR_EMERALD` even when `hidden_info_redacted == false`. Fix: render `"Hidden Info Exposed"` with `COLOR_AMBER` border and text when disabled.
3. **Thunder distance upper bound**:
   - Added `MAX_THUNDER_DISTANCE_M` (`20_000`) and clamped `thunder_delay_ms_pure` and `ModalParityAction::WeatherSetDistanceMeters` to `[0, MAX_THUNDER_DISTANCE_M]` (`0..=58_309` ms).
4. **Full modal parity reset helper**:
   - Added `DesktopModalParityState::reset_all(&mut self)` to close any open modal and reset all three tabs (`Modes`, `Politics`, `Replay`) to fail-closed defaults with zero stale state.
5. **Pure-ASCII & `B0004` hygiene**:
   - Confirmed zero non-ASCII bytes and zero floating-point arithmetic inside `modal_parity_panels.rs`.
   - Verified every spawned parent entity with `Children` carries `Node` (zero `B0004` warnings).

## Regression Coverage

`crates/ef-arena-bevy-gui/tests/g140_modal_parity_panels_audit_tests.rs`:
1. `simultaneous_pressed_and_interaction_emit_single_action_per_entity`
2. `thunder_distance_clamps_to_max_and_reset_all_clears_stale_state`
3. `badges_reflect_disabled_flags_and_emit_zero_b0004_hierarchy_gaps`

## Verification Gates

Run offline and locked via `nix develop` with `CARGO_BUILD_JOBS=2 -j 2`:
- `cargo fmt -p ef-arena-bevy-gui -- --check`
- `cargo clippy -j 2 -p ef-arena-bevy-gui --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-arena-bevy-gui --test g140_modal_parity_panels_audit_tests --test g138_desktop_modal_parity_tests --test g139_modal_inner_controls_tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room pure-ASCII, forbidden-path, and gated-token diff scan
