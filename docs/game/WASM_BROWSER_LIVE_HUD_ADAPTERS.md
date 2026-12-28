# Browser WASM Live HUD Adapters: Settings, HRTF, Privacy & Auto-Pass

This document specifies the pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean
browser HUD adapter layer added to
`crates/ef-wasm-web-client/src/browser_live_hud_adapters.rs`.

## 1. Zero-Restart Live Settings Adapter

`BrowserLiveSettingsAdapter` hot-swaps every setting live with
`restarts_required == 0`:

- `reduced_motion`: when `true`, forces `transition_skip_ms == 0`.
- `listening_mode`: toggles between `HeadphonesBinauralHrtf` and
  `SpeakersStereo`.
- `vram_warning_tier`: classifies `estimated_vram_mb / vram_budget_mb` into
  `Safe` (`<= 75%`), `Amber` (`75%..=90%`), or `Critical` (`> 90%`).

## 2. Rule-0 `DecklistVisibility` Privacy Lock Indicator

`BrowserPrivacyLockIndicator::from_visibility` adapts the authoritative
`ef_format_ruleset_engine::DecklistVisibility` SSOT into clear lock badges
while guaranteeing `host_can_validate == true`:

- `Closed` (`reveal_commanders_only = false`): `LOCKED: HOST VALIDATION ONLY`
- `Closed` (`reveal_commanders_only = true`): `LOCKED: COMMANDERS ONLY`
- `Open`: `OPEN DECKLISTS`

## 3. Smart Auto-Pass Chip & Stack-Interrupt Override

`BrowserAutoPassChip` manages `SmartAutoPassActive`, `YieldUntilEndOfTurn`,
`StackInterrupted`, `HoldFullControl`, and `Disabled` states. Incoming stack
items interrupt active auto-pass strictly when a legal response exists, and
`begin_new_turn()` resets temporary yields cleanly.

## 4. DRY Digest Reuse

`BrowserLiveHudSnapshot::build` computes `digest_fnv1a` by reusing
`ef_arena_deckbuilder_ui::fnv1a_64` (backed by `ef_core::digest`), introducing
zero local hash helpers.

## 5. Formal Kani Verification

Two unconditional (no assumption-escape primitive) harnesses live under
`#[cfg(kani)]` in `browser_live_hud_adapters.rs`:

1. `verify_reduced_motion_forces_zero_ms_skip`: proves `reduced_motion == true`
   always yields `transition_skip_ms == 0`.
2. `verify_live_settings_hotswap_zero_restarts`: proves every live settings
   update yields `restarts_required == 0`.

## 6. Offline Verification Commands

```bash
cargo fmt -p ef-wasm-web-client -- --check
cargo clippy --offline -j 2 -p ef-wasm-web-client --all-targets -- -D warnings
cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-wasm-web-client
cargo test --offline -j 2 -p ef-wasm-web-client
python3 scripts/check_wall.py
python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression
```
