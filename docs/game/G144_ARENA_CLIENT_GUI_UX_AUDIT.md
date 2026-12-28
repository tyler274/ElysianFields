# G144 Arena Client UX, GUI State, E2E & Accessibility Audit

## Scope

Target crates audited under branch `feat/g144-arena-client-gui-ux-audit` (base `ab05562a`):

1. `crates/ef-arena-client-ux`
2. `crates/ef-arena-gui-e2e`
3. `crates/ef-arena-gui-state`
4. `crates/ef-arena-ux`

All source and test files preserve `#![forbid(unsafe_code)]`, pure ASCII, zero `Cargo.toml`/`Cargo.lock` edits, and zero external network access.

## Findings & Fixes

### `crates/ef-arena-client-ux`
- **`src/state.rs` (`ClientUxInput::PressEscape`)**: Closed open `blocker_order` modal on Escape (after `targeting`, `password_prompt`, and `create_modal_open`, before `zone_drawer` and pinned inspector) while preserving mandatory CR 903.9a `command_zone_prompt` decisions.
- **`src/combat_modal.rs`**: Preserved existing G140-audited `BlockerOrderEntry::remaining_toughness` saturating-subtraction contract (`saturating_sub(self.damage_marked).max(0)`).
- **`src/draw_odds_and_autopass_ux.rs`, `src/inspector.rs`, `src/lobby_browser.rs`, `src/phase_and_cz.rs`, `src/stack_priority.rs`, `src/targeting.rs`, `src/zone_drawer.rs`**: Confirmed clean (exact `u128` hypergeometric math, auto-pass never passes with legal moves or Full Control, strict hidden-library redaction, overflow-safe Bezier milli-unit math).

### `crates/ef-arena-gui-state`
- **`src/state.rs` (`ArenaUiInput::SyncMulligan`)**: Cleared `self.target_mode` to `TargetMode::Inactive` when entering the Mulligan modal so stale targeting prompts cannot leak across screen transitions.
- **`src/state.rs` (`push_toast_internal`)**: Changed `if self.toasts.len() >= MAX_TOASTS` to `while` so oversized deserialized toast queues trim back to `MAX_TOASTS` immediately on the next push.
- **`src/view.rs`, `src/gui_screen_transition_and_focus_bounds.rs`**: Confirmed clean (Kani-proved modal mutual exclusion, bounded nav history stack, and safe keyboard focus-ring wraparound).

### `crates/ef-arena-gui-e2e`
- **`src/e2e_step_and_assertion_bounds.rs`, `src/harness.rs`, `src/projection.rs`**: Confirmed clean (strict monotonic E2E step progression, exact `u128` assertion conservation, validated seat counts `1..=4`, and bounded summary counters).

### `crates/ef-arena-ux`
- **`src/auto_tap.rs`, `src/card_anatomy.rs`, `src/mulligan_and_turn_stop_ux.rs`, `src/preview.rs`, `src/priority_stops.rs`, `src/tooltips.rs`**: Confirmed clean (deterministic auto-tapper respecting manual locks, bounded oracle text-fit solver with UTF-8 safe truncation, Kani-proved London Mulligan/Bo3 conservation and turn-stop precedence).

## New QA Suites

- `crates/ef-arena-client-ux/tests/g144_arena_client_ux_audit_qa.rs`
- `crates/ef-arena-gui-state/tests/g144_arena_gui_state_audit_qa.rs`
- `crates/ef-arena-gui-e2e/tests/g144_arena_gui_e2e_audit_qa.rs`
- `crates/ef-arena-ux/tests/g144_arena_ux_audit_qa.rs`
